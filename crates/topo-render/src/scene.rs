use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use topo_core::{
    datacom::{canonical_device_type, Datacom, LinkFacts},
    Direction, Layer, LinkIndex, NetworkIndex, NodeIndex, Point, PortIndex, Snapshot, Status, Tier,
    ValidatedPackage,
};

use crate::aggregate::{
    aggregate_cache_key, build_aggregate_view, grid_cell_world_size, grid_tier_for_zoom,
    AggregateCache, AggregateCacheKey, AggregateView,
};
use crate::error::RenderError;
use crate::geometry::{
    distance_to_segment, fnv1a_bytes, fnv1a_init, fnv1a_str, fnv1a_u64, GridIndex, LogicalPoint,
    WorldRect, LINK_GRID_NEIGHBOR_CELLS, NODE_GRID_MARGIN, NODE_WORLD_BOUNDS_RADIUS,
    WORLD_GRID_CELL_SIZE,
};

const PARALLEL_LINK_STEP_WORLD: f64 = 7.0;
const CURVE_SEGMENTS: usize = 32;
const SELF_LOOP_RADIUS_WORLD: f64 = 38.0;
const HORIZONTAL_ROUTE_MIN_SPAN_WORLD: f64 = 160.0;
const HORIZONTAL_ROUTE_MAX_SPAN_WORLD: f64 = 16_384.0;
const HORIZONTAL_ROUTE_MAX_SLOPE: f64 = 0.35;
const HORIZONTAL_ROUTE_CLEARANCE_WORLD: f64 = 40.0;
const HORIZONTAL_ROUTE_MIN_HEIGHT_WORLD: f64 = 56.0;
const HORIZONTAL_ROUTE_LANE_STEP_WORLD: f64 = 12.0;
const HORIZONTAL_ROUTE_LANE_COUNT: u32 = 6;
const HORIZONTAL_ROUTE_COLLISION_SHIFT_WORLD: f64 =
    HORIZONTAL_ROUTE_CLEARANCE_WORLD * 2.0 + HORIZONTAL_ROUTE_LANE_STEP_WORLD;
const HORIZONTAL_ROUTE_HEIGHT_ATTEMPTS: u32 = 3;
const HORIZONTAL_ROUTE_END_INSET_WORLD: f64 = 16.0;
const HORIZONTAL_ROUTE_MAX_NODES: usize = 4_096;
const HORIZONTAL_ROUTE_MAX_LINKS: usize = 4_096;
const HORIZONTAL_ROUTE_MAX_TARGET_LINKS: usize = 256;
const HORIZONTAL_ROUTE_MAX_PARALLEL_LINKS: u32 = 64;
const HORIZONTAL_ROUTE_MAX_INDEX_CELLS: usize = 2_048;
const HORIZONTAL_ROUTE_MAX_CANDIDATES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SceneMetadata {
    pub snapshot_generation: u64,
    pub scene_generation: u64,
    pub position_generation: u64,
    pub layout_generation: u64,
    pub style_revision: u64,
}

impl SceneMetadata {
    pub fn for_package(package: &ValidatedPackage) -> Self {
        Self {
            snapshot_generation: snapshot_digest(package),
            scene_generation: 1,
            position_generation: 1,
            layout_generation: 1,
            style_revision: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PositionUpdateReport {
    pub changed: bool,
    pub moved_nodes: usize,
    pub moved_links: usize,
    pub dirty_node_cell_entries: usize,
    pub dirty_link_cell_entries: usize,
    pub dirty_world_bounds: Vec<WorldRect>,
    pub dirty_aggregate_world_bounds: Vec<WorldRect>,
    pub position_generation: u64,
    pub layout_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SceneStats {
    pub groups: usize,
    pub nodes: usize,
    pub ports: usize,
    pub links: usize,
    pub parallel_link_groups: usize,
    pub self_loop_groups: usize,
    pub max_parallel_links: usize,
    pub node_grid_cells: usize,
    pub link_grid_cells: usize,
    pub node_grid_entries: usize,
    pub link_grid_entries: usize,
    pub metadata: SceneMetadata,
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkGeometry {
    pub link_index: LinkIndex,
    pub source_node: NodeIndex,
    pub target_node: NodeIndex,
    pub slot_index: u32,
    pub slot_count: u32,
    pub self_loop: bool,
    pub points: Vec<Point>,
    pub bounds: WorldRect,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LinkTopology {
    pub link_index: LinkIndex,
    pub source_node: NodeIndex,
    pub target_node: NodeIndex,
    pub source_is_canonical: bool,
    pub slot_index: u32,
    pub slot_count: u32,
    pub self_loop: bool,
    pub loop_angle: f64,
    pub horizontal_route_slot: Option<u32>,
}

#[derive(Debug)]
pub(crate) struct SceneShared {
    pub snapshot: Arc<Snapshot>,
    pub index: Arc<NetworkIndex>,
    pub datacom: Arc<Datacom>,
    pub topology: Vec<LinkTopology>,
    pub links_by_node: Vec<Vec<LinkIndex>>,
    pub ports_by_node: Vec<Vec<PortIndex>>,
    pub snapshot_digest: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct SceneDynamic {
    pub positions: Vec<Point>,
    pub node_bounds: Vec<WorldRect>,
    pub link_geometries: Vec<LinkGeometry>,
    pub node_versions: Vec<u64>,
    pub link_versions: Vec<u64>,
    pub node_grid: GridIndex,
    pub link_grid: GridIndex,
    pub horizontal_route_flags: Vec<bool>,
    pub horizontal_route_grid: GridIndex,
    pub horizontal_route_bounds: Vec<Option<WorldRect>>,
}

pub struct Scene {
    pub(crate) shared: Arc<SceneShared>,
    pub(crate) dynamic: SceneDynamic,
    pub(crate) metadata: SceneMetadata,
    aggregate_cache: Mutex<AggregateCache>,
}

impl fmt::Debug for Scene {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scene")
            .field("network_id", &self.shared.snapshot.network_id)
            .field("nodes", &self.shared.snapshot.nodes.len())
            .field("links", &self.shared.snapshot.links.len())
            .field("metadata", &self.metadata)
            .finish()
    }
}

impl Clone for Scene {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
            dynamic: self.dynamic.clone(),
            metadata: self.metadata,
            aggregate_cache: Mutex::new(AggregateCache::new()),
        }
    }
}

impl Scene {
    pub fn from_validated(
        package: &ValidatedPackage,
        positions: &[Point],
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, RenderError> {
        let metadata = SceneMetadata::for_package(package);
        Self::from_validated_with_metadata(package, positions, metadata, cancel)
    }

    pub fn from_validated_with_metadata(
        package: &ValidatedPackage,
        positions: &[Point],
        metadata: SceneMetadata,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, RenderError> {
        if positions.len() != package.snapshot.nodes.len() {
            return Err(RenderError::InvalidPositionCount {
                expected: package.snapshot.nodes.len(),
                actual: positions.len(),
            });
        }
        for (index, position) in positions.iter().enumerate() {
            if !position.is_finite() {
                return Err(RenderError::NonFinitePosition { node_index: index });
            }
        }
        if cancel() {
            return Err(RenderError::Cancelled);
        }

        let snapshot = Arc::clone(&package.snapshot);
        let index = Arc::clone(&package.index);
        let datacom = Arc::clone(&package.datacom);
        let topology = build_link_topology(&snapshot, &index, &datacom);

        let mut links_by_node = vec![Vec::new(); snapshot.nodes.len()];
        for link in &topology {
            links_by_node[link.source_node as usize].push(link.link_index);
            if link.target_node != link.source_node {
                links_by_node[link.target_node as usize].push(link.link_index);
            }
        }
        for links in &mut links_by_node {
            links.sort_unstable();
            links.dedup();
        }

        let mut ports_by_node = vec![Vec::new(); snapshot.nodes.len()];
        for (port_index, port) in snapshot.ports.iter().enumerate() {
            if let Some(node_index) = index.node_index(&port.node_id) {
                ports_by_node[node_index as usize].push(port_index as PortIndex);
            }
        }
        for ports in &mut ports_by_node {
            ports.sort_by(|&left, &right| {
                snapshot.ports[left as usize]
                    .id
                    .cmp(&snapshot.ports[right as usize].id)
            });
        }

        let snapshot_digest = snapshot_digest(package);
        let shared = Arc::new(SceneShared {
            snapshot,
            index,
            datacom,
            topology,
            links_by_node,
            ports_by_node,
            snapshot_digest,
        });

        let mut node_grid = GridIndex::new(WORLD_GRID_CELL_SIZE);
        let mut link_grid = GridIndex::new(WORLD_GRID_CELL_SIZE);
        let mut horizontal_route_grid = GridIndex::new(WORLD_GRID_CELL_SIZE);
        let mut node_bounds = Vec::with_capacity(positions.len());
        for (node_index, position) in positions.iter().enumerate() {
            if node_index % 64 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let bounds = node_bounds_for(*position);
            node_grid.insert_rect(node_index as u32, bounds.expand(NODE_GRID_MARGIN));
            node_bounds.push(bounds);
        }

        let mut link_geometries = Vec::with_capacity(shared.topology.len());
        let mut horizontal_route_flags = Vec::with_capacity(shared.topology.len());
        let mut horizontal_route_bounds = Vec::with_capacity(shared.topology.len());
        let link_count = shared.topology.len();
        for (link_offset, link) in shared.topology.iter().enumerate() {
            if link_offset % 64 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let built = build_link_geometry(link, positions, &node_grid);
            let geometry = built.geometry;
            link_grid.insert_polyline(
                geometry.link_index,
                &geometry.points,
                LINK_GRID_NEIGHBOR_CELLS,
            );
            if let Some(bounds) = built.horizontal_route_bounds {
                horizontal_route_grid.insert_rect(geometry.link_index, bounds);
            }
            horizontal_route_flags.push(built.horizontal_route);
            horizontal_route_bounds.push(built.horizontal_route_bounds);
            link_geometries.push(geometry);
        }
        if cancel() {
            return Err(RenderError::Cancelled);
        }

        Ok(Self {
            shared,
            dynamic: SceneDynamic {
                positions: positions.to_vec(),
                node_bounds,
                link_geometries,
                node_versions: vec![1; positions.len()],
                link_versions: vec![1; link_count],
                node_grid,
                link_grid,
                horizontal_route_flags,
                horizontal_route_grid,
                horizontal_route_bounds,
            },
            metadata,
            aggregate_cache: Mutex::new(AggregateCache::new()),
        })
    }

    pub fn snapshot(&self) -> &Arc<Snapshot> {
        &self.shared.snapshot
    }

    pub fn network_index(&self) -> &Arc<NetworkIndex> {
        &self.shared.index
    }

    pub fn datacom(&self) -> &Datacom {
        &self.shared.datacom
    }

    /// Returns the tier used solely to choose a node's rendered outline.
    ///
    /// Explicit snapshot tiers are preserved. Unknown-tier nodes may inherit an
    /// outline from a declared datacom device type without changing the
    /// snapshot or pick facts.
    #[must_use]
    pub fn node_outline_tier(&self, node: NodeIndex) -> Tier {
        let Some(snapshot_node) = self.shared.snapshot.nodes.get(node as usize) else {
            return Tier::Unknown;
        };
        if snapshot_node.tier != Tier::Unknown {
            return snapshot_node.tier;
        }
        self.shared
            .datacom
            .node(node)
            .and_then(|facts| facts.device_type.as_deref())
            .map_or(Tier::Unknown, outline_tier_for_device_type)
    }

    pub fn metadata(&self) -> SceneMetadata {
        self.metadata
    }

    pub fn snapshot_digest(&self) -> u64 {
        self.shared.snapshot_digest
    }

    pub fn node_count(&self) -> usize {
        self.dynamic.positions.len()
    }

    pub fn port_count(&self) -> usize {
        self.shared.snapshot.ports.len()
    }

    pub fn link_count(&self) -> usize {
        self.dynamic.link_geometries.len()
    }

    pub fn node_index(&self, stable_id: &str) -> Option<NodeIndex> {
        self.shared.index.node_index(stable_id)
    }

    pub fn port_index(&self, stable_id: &str) -> Option<PortIndex> {
        self.shared.index.port_index(stable_id)
    }

    pub fn link_index(&self, stable_id: &str) -> Option<LinkIndex> {
        self.shared.index.link_index(stable_id)
    }

    pub fn node_position(&self, node: NodeIndex) -> Option<Point> {
        self.dynamic.positions.get(node as usize).copied()
    }

    pub fn positions(&self) -> &[Point] {
        &self.dynamic.positions
    }

    pub fn node_bounds(&self, node: NodeIndex) -> Option<WorldRect> {
        self.dynamic.node_bounds.get(node as usize).copied()
    }

    /// Returns node indices whose padded bounds intersect `world_rect`.
    pub fn nodes_in_world_rect(&self, world_rect: WorldRect) -> Vec<NodeIndex> {
        self.dynamic.node_grid.query_rect(world_rect)
    }

    /// Returns node indices whose padded bounds may intersect `world_rect`.
    ///
    /// Returns `None` when the bounded spatial query would exceed its result or
    /// traversal budget.
    pub fn nodes_in_world_rect_bounded(
        &self,
        world_rect: WorldRect,
        limit: usize,
    ) -> Option<Vec<NodeIndex>> {
        self.dynamic.node_grid.query_rect_bounded(world_rect, limit)
    }

    /// Returns link indices whose padded geometry may intersect `world_rect`.
    ///
    /// Returns `None` when the bounded spatial query would exceed its result or
    /// traversal budget.
    pub fn links_in_world_rect_bounded(
        &self,
        world_rect: WorldRect,
        limit: usize,
    ) -> Option<Vec<LinkIndex>> {
        self.dynamic.link_grid.query_rect_bounded(world_rect, limit)
    }

    pub fn link_geometry(&self, link: LinkIndex) -> Option<&LinkGeometry> {
        self.dynamic.link_geometries.get(link as usize)
    }

    pub fn link_geometry_by_id(&self, stable_id: &str) -> Option<&LinkGeometry> {
        let link = self.link_index(stable_id)?;
        self.link_geometry(link)
    }

    pub(crate) fn link_has_horizontal_route(&self, link: LinkIndex) -> bool {
        self.dynamic
            .horizontal_route_flags
            .get(link as usize)
            .copied()
            .unwrap_or(false)
    }

    pub fn world_bounds(&self) -> WorldRect {
        self.dynamic
            .node_bounds
            .iter()
            .copied()
            .fold(WorldRect::empty(), WorldRect::union)
    }

    pub fn bounds(&self) -> WorldRect {
        self.world_bounds()
    }

    pub fn positions_for_node_ids(&self, node_ids: &[String]) -> Vec<Option<Point>> {
        node_ids
            .iter()
            .map(|id| {
                self.node_index(id)
                    .and_then(|index| self.node_position(index))
            })
            .collect()
    }

    pub fn update_positions(
        &mut self,
        updates: &[(NodeIndex, Point)],
    ) -> Result<PositionUpdateReport, RenderError> {
        self.update_positions_inner(updates, None)
    }

    pub fn update_positions_with_layout(
        &mut self,
        updates: &[(NodeIndex, Point)],
        layout_generation: u64,
    ) -> Result<PositionUpdateReport, RenderError> {
        self.update_positions_inner(updates, Some(layout_generation))
    }

    pub fn set_layout_generation(&mut self, layout_generation: u64) {
        if self.metadata.layout_generation != layout_generation {
            self.metadata.layout_generation = layout_generation;
            self.clear_aggregate_cache();
        }
    }

    fn update_positions_inner(
        &mut self,
        updates: &[(NodeIndex, Point)],
        layout_generation: Option<u64>,
    ) -> Result<PositionUpdateReport, RenderError> {
        let mut changes = BTreeMap::<NodeIndex, Point>::new();
        for &(node_index, position) in updates {
            if node_index as usize >= self.node_count() {
                return Err(RenderError::NodeIndexOutOfRange {
                    node_index: node_index as usize,
                    node_count: self.node_count(),
                });
            }
            if !position.is_finite() {
                return Err(RenderError::NonFinitePosition {
                    node_index: node_index as usize,
                });
            }
            if changes.insert(node_index, position).is_some() {
                return Err(RenderError::DuplicateNodeIndex(node_index));
            }
        }

        changes.retain(|&node_index, position| {
            self.dynamic.positions[node_index as usize] != *position
        });

        if changes.is_empty() {
            if let Some(generation) = layout_generation {
                self.metadata.layout_generation = generation;
                self.clear_aggregate_cache();
            }
            return Ok(PositionUpdateReport {
                changed: false,
                moved_nodes: 0,
                moved_links: 0,
                dirty_node_cell_entries: 0,
                dirty_link_cell_entries: 0,
                dirty_world_bounds: Vec::new(),
                dirty_aggregate_world_bounds: Vec::new(),
                position_generation: self.metadata.position_generation,
                layout_generation: self.metadata.layout_generation,
            });
        }

        let changed_node_indices: Vec<NodeIndex> = changes.keys().copied().collect();
        let mut affected_links = Vec::<LinkIndex>::new();
        for (&node_index, &position) in &changes {
            affected_links.extend_from_slice(&self.shared.links_by_node[node_index as usize]);
            if self.shared.datacom.has_data() {
                let old_bounds = self.dynamic.node_bounds[node_index as usize];
                affected_links.extend(self.dynamic.horizontal_route_grid.query_rect(old_bounds));
                affected_links.extend(
                    self.dynamic
                        .horizontal_route_grid
                        .query_rect(node_bounds_for(position)),
                );
            }
        }
        affected_links.sort_unstable();
        affected_links.dedup();

        let cached_aggregate_views = self.cached_aggregate_views();
        let mut dirty_aggregate_world_bounds = Vec::new();
        for (_, view) in &cached_aggregate_views {
            dirty_aggregate_world_bounds.extend(affected_aggregate_world_bounds(
                view,
                &changed_node_indices,
                &affected_links,
            ));
        }

        let next_generation = self.metadata.position_generation.wrapping_add(1).max(1);
        let mut dirty_node_cells = 0usize;
        let mut dirty_world_bounds = Vec::new();
        for (&node_index, &position) in &changes {
            let old_bounds = self.dynamic.node_bounds[node_index as usize];
            let old_cells = self
                .dynamic
                .node_grid
                .cells_for_rect(old_bounds.expand(NODE_GRID_MARGIN));
            self.dynamic.node_grid.remove_cells(node_index, &old_cells);

            let new_bounds = node_bounds_for(position);
            let new_cells = self
                .dynamic
                .node_grid
                .cells_for_rect(new_bounds.expand(NODE_GRID_MARGIN));
            self.dynamic.node_grid.insert_cells(node_index, &new_cells);
            dirty_node_cells += old_cells.len().max(new_cells.len());

            self.dynamic.positions[node_index as usize] = position;
            self.dynamic.node_bounds[node_index as usize] = new_bounds;
            self.dynamic.node_versions[node_index as usize] = next_generation;
            dirty_world_bounds.push(old_bounds.union(new_bounds));
        }

        let mut dirty_link_cells = 0usize;
        for &link_index in &affected_links {
            let old_geometry = &self.dynamic.link_geometries[link_index as usize];
            let old_bounds = old_geometry.bounds;
            let old_points = old_geometry.points.clone();
            let old_cell_entries = self
                .dynamic
                .link_grid
                .polyline_entry_count(&old_points, LINK_GRID_NEIGHBOR_CELLS);
            self.dynamic.link_grid.remove_polyline(
                link_index,
                &old_points,
                LINK_GRID_NEIGHBOR_CELLS,
            );
            if let Some(route_bounds) =
                self.dynamic.horizontal_route_bounds[link_index as usize].take()
            {
                let route_cells = self
                    .dynamic
                    .horizontal_route_grid
                    .cells_for_rect(route_bounds);
                self.dynamic
                    .horizontal_route_grid
                    .remove_cells(link_index, &route_cells);
            }

            let topology = self.shared.topology[link_index as usize];
            let built =
                build_link_geometry(&topology, &self.dynamic.positions, &self.dynamic.node_grid);
            let geometry = built.geometry;
            let new_cell_entries = self
                .dynamic
                .link_grid
                .polyline_entry_count(&geometry.points, LINK_GRID_NEIGHBOR_CELLS);
            self.dynamic.link_grid.insert_polyline(
                link_index,
                &geometry.points,
                LINK_GRID_NEIGHBOR_CELLS,
            );
            if let Some(route_bounds) = built.horizontal_route_bounds {
                self.dynamic
                    .horizontal_route_grid
                    .insert_rect(link_index, route_bounds);
            }
            dirty_link_cells += old_cell_entries.max(new_cell_entries);
            dirty_world_bounds.push(old_bounds.union(geometry.bounds));
            self.dynamic.link_versions[link_index as usize] = next_generation;
            self.dynamic.horizontal_route_flags[link_index as usize] = built.horizontal_route;
            self.dynamic.horizontal_route_bounds[link_index as usize] =
                built.horizontal_route_bounds;
            self.dynamic.link_geometries[link_index as usize] = geometry;
        }

        self.metadata.position_generation = next_generation;
        if let Some(generation) = layout_generation {
            self.metadata.layout_generation = generation;
        }
        for (key, _) in &cached_aggregate_views {
            let new_view = build_aggregate_view(
                self,
                key.layer_mask(),
                key.grid_tier(),
                key.link_plane(),
                key.folded_groups(),
                key.excluded_nodes(),
                &|| false,
            )
            .expect("non-cancellable aggregate rebuild cannot be cancelled");
            dirty_aggregate_world_bounds.extend(affected_aggregate_world_bounds(
                &new_view,
                &changed_node_indices,
                &affected_links,
            ));
        }
        dirty_world_bounds.extend_from_slice(&dirty_aggregate_world_bounds);
        self.clear_aggregate_cache();

        Ok(PositionUpdateReport {
            changed: true,
            moved_nodes: changes.len(),
            moved_links: affected_links.len(),
            dirty_node_cell_entries: dirty_node_cells,
            dirty_link_cell_entries: dirty_link_cells,
            dirty_world_bounds,
            dirty_aggregate_world_bounds,
            position_generation: self.metadata.position_generation,
            layout_generation: self.metadata.layout_generation,
        })
    }

    pub fn stats(&self) -> SceneStats {
        let mut parallel_groups = 0usize;
        let mut self_loop_groups = 0usize;
        let mut max_parallel = 1usize;
        for topology in &self.shared.topology {
            if topology.slot_index != 0 {
                continue;
            }
            max_parallel = max_parallel.max(topology.slot_count as usize);
            if topology.self_loop {
                self_loop_groups += 1;
            } else if topology.slot_count > 1 {
                parallel_groups += 1;
            }
        }

        SceneStats {
            groups: self.shared.snapshot.groups.len(),
            nodes: self.shared.snapshot.nodes.len(),
            ports: self.shared.snapshot.ports.len(),
            links: self.shared.snapshot.links.len(),
            parallel_link_groups: parallel_groups,
            self_loop_groups,
            max_parallel_links: max_parallel,
            node_grid_cells: self.dynamic.node_grid.cell_count(),
            link_grid_cells: self.dynamic.link_grid.cell_count(),
            node_grid_entries: self.dynamic.node_grid.entry_count(),
            link_grid_entries: self.dynamic.link_grid.entry_count(),
            metadata: self.metadata,
        }
    }

    pub(crate) fn aggregate_view(
        &self,
        layer_bits: u8,
        zoom: f64,
        folded_groups: &[String],
        excluded_nodes: &[NodeIndex],
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<AggregateView>, RenderError> {
        self.aggregate_view_with_plane(
            layer_bits,
            zoom,
            folded_groups,
            excluded_nodes,
            None,
            cancel,
        )
    }

    pub(crate) fn aggregate_view_with_plane(
        &self,
        layer_bits: u8,
        zoom: f64,
        folded_groups: &[String],
        excluded_nodes: &[NodeIndex],
        link_plane: Option<&str>,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Arc<AggregateView>, RenderError> {
        if cancel() {
            return Err(RenderError::Cancelled);
        }
        let tier = grid_tier_for_zoom(zoom);
        let key = aggregate_cache_key(
            self.metadata.position_generation,
            layer_bits,
            tier,
            link_plane,
            folded_groups,
            excluded_nodes,
        );
        {
            let mut cache = self
                .aggregate_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(view) = cache.get(&key) {
                return Ok(view);
            }
        }

        let view = Arc::new(build_aggregate_view(
            self,
            layer_bits,
            tier,
            link_plane,
            folded_groups,
            excluded_nodes,
            cancel,
        )?);
        if cancel() {
            return Err(RenderError::Cancelled);
        }

        let mut cache = self
            .aggregate_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.insert(key, Arc::clone(&view));
        Ok(view)
    }

    pub(crate) fn node_content_version(&self, node: NodeIndex) -> u64 {
        self.dynamic
            .node_versions
            .get(node as usize)
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn link_content_version(&self, link: LinkIndex) -> u64 {
        self.dynamic
            .link_versions
            .get(link as usize)
            .copied()
            .unwrap_or(0)
    }

    pub fn grid_cell_world_size(zoom: f64) -> f64 {
        grid_cell_world_size(grid_tier_for_zoom(zoom))
    }

    fn clear_aggregate_cache(&self) {
        let mut cache = self
            .aggregate_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.clear();
    }

    fn cached_aggregate_views(&self) -> Vec<(AggregateCacheKey, Arc<AggregateView>)> {
        self.aggregate_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .views()
    }
}

pub(crate) fn link_plane_matches(scene: &Scene, link: LinkIndex, plane: &str) -> bool {
    scene
        .datacom()
        .link(link)
        .and_then(|facts| facts.plane.as_deref())
        == Some(plane)
}

fn affected_aggregate_world_bounds(
    view: &AggregateView,
    changed_nodes: &[NodeIndex],
    affected_links: &[LinkIndex],
) -> Vec<WorldRect> {
    let mut affected_representations = BTreeSet::new();
    let mut bounds = Vec::new();
    for &node_index in changed_nodes {
        if let Some(representation) = view.representation_for_node(node_index) {
            affected_representations.insert(representation.key.as_str());
            bounds.push(representation.world_bounds);
        }
    }
    for edge in &view.aggregate_edges {
        let incident = affected_representations.contains(edge.source_key.as_str())
            || affected_representations.contains(edge.target_key.as_str());
        let contains_changed_link = edge
            .member_link_indices
            .iter()
            .any(|link| affected_links.binary_search(link).is_ok());
        if incident || contains_changed_link {
            bounds.push(edge.bounds);
        }
    }
    let margin = view.grid_cell_world * 0.5;
    bounds
        .into_iter()
        .filter(|bounds| !bounds.is_empty())
        .map(|bounds| bounds.expand(margin))
        .collect()
}

pub(crate) fn node_bounds_for(position: Point) -> WorldRect {
    WorldRect::new(
        position.x - NODE_WORLD_BOUNDS_RADIUS,
        position.y - NODE_WORLD_BOUNDS_RADIUS,
        position.x + NODE_WORLD_BOUNDS_RADIUS,
        position.y + NODE_WORLD_BOUNDS_RADIUS,
    )
}

fn build_link_topology(
    snapshot: &Snapshot,
    index: &NetworkIndex,
    datacom: &Datacom,
) -> Vec<LinkTopology> {
    let mut groups =
        BTreeMap::<(String, String, bool), Vec<(LinkIndex, NodeIndex, NodeIndex)>>::new();
    for (link_offset, edge) in index.link_edges.iter().enumerate() {
        let source_node = edge.source_node as usize;
        let target_node = edge.target_node as usize;
        let source_id = &snapshot.nodes[source_node].id;
        let target_id = &snapshot.nodes[target_node].id;
        let (first_id, second_id, self_loop) = if source_node == target_node {
            (source_id.clone(), source_id.clone(), true)
        } else if source_id <= target_id {
            (source_id.clone(), target_id.clone(), false)
        } else {
            (target_id.clone(), source_id.clone(), false)
        };
        groups
            .entry((first_id, second_id, self_loop))
            .or_default()
            .push((link_offset as LinkIndex, edge.source_node, edge.target_node));
    }

    let mut topology = vec![
        LinkTopology {
            link_index: 0,
            source_node: 0,
            target_node: 0,
            source_is_canonical: true,
            slot_index: 0,
            slot_count: 1,
            self_loop: false,
            loop_angle: 0.0,
            horizontal_route_slot: None,
        };
        snapshot.links.len()
    ];

    for ((_, _, self_loop), mut links) in groups {
        links.sort_by(|&(left_link, _, _), &(right_link, _, _)| {
            let left = &snapshot.links[left_link as usize];
            let right = &snapshot.links[right_link as usize];
            (
                direction_rank(left.direction),
                layer_rank(left.layer),
                left.id.as_str(),
            )
                .cmp(&(
                    direction_rank(right.direction),
                    layer_rank(right.layer),
                    right.id.as_str(),
                ))
        });
        let count = links.len() as u32;
        for (slot_index, (link_index, source_node, target_node)) in links.into_iter().enumerate() {
            let source_is_canonical = if self_loop {
                true
            } else {
                snapshot.nodes[source_node as usize].id <= snapshot.nodes[target_node as usize].id
            };
            let loop_angle = if self_loop {
                -std::f64::consts::FRAC_PI_4
                    + std::f64::consts::TAU * slot_index as f64 / count.max(1) as f64
            } else {
                0.0
            };
            topology[link_index as usize] = LinkTopology {
                link_index,
                source_node,
                target_node,
                source_is_canonical,
                slot_index: slot_index as u32,
                slot_count: count,
                self_loop,
                loop_angle,
                horizontal_route_slot: None,
            };
        }
    }
    if datacom.has_data()
        && snapshot.nodes.len() <= HORIZONTAL_ROUTE_MAX_NODES
        && snapshot.links.len() <= HORIZONTAL_ROUTE_MAX_LINKS
    {
        let mut horizontal_links = Vec::<(u8, &str, LinkIndex)>::new();
        for (link_offset, link) in snapshot.links.iter().enumerate() {
            if link.layer == Layer::Physical {
                continue;
            }
            let Some(kind_rank) = datacom
                .link(link_offset as LinkIndex)
                .and_then(horizontal_route_kind_rank)
            else {
                continue;
            };
            if topology[link_offset].slot_count > HORIZONTAL_ROUTE_MAX_PARALLEL_LINKS {
                continue;
            }
            horizontal_links.push((kind_rank, link.id.as_str(), link_offset as LinkIndex));
        }
        if horizontal_links.len() <= HORIZONTAL_ROUTE_MAX_TARGET_LINKS {
            horizontal_links
                .sort_by(|left, right| (left.0, left.1, left.2).cmp(&(right.0, right.1, right.2)));
            for (slot, &(_, _, link_index)) in horizontal_links.iter().enumerate() {
                topology[link_index as usize].horizontal_route_slot = Some(slot as u32);
            }
        }
    }
    topology
}

struct BuiltLinkGeometry {
    geometry: LinkGeometry,
    horizontal_route: bool,
    horizontal_route_bounds: Option<WorldRect>,
}

fn horizontal_route_kind_rank(facts: &LinkFacts) -> Option<u8> {
    if facts.plane.as_deref() == Some("overlay") {
        Some(0)
    } else if facts.is_control_only() {
        Some(1)
    } else {
        None
    }
}

fn build_link_geometry(
    topology: &LinkTopology,
    positions: &[Point],
    node_grid: &GridIndex,
) -> BuiltLinkGeometry {
    let mut geometry = build_nominal_link_geometry(topology, positions);
    let source = positions[topology.source_node as usize];
    let target = positions[topology.target_node as usize];
    if topology.self_loop
        || topology.horizontal_route_slot.is_none()
        || !is_long_horizontal(source, target)
    {
        return BuiltLinkGeometry {
            geometry,
            horizontal_route: false,
            horizontal_route_bounds: None,
        };
    }

    let slot = topology
        .horizontal_route_slot
        .expect("horizontal route slot checked above");
    let route_bounds = geometry
        .bounds
        .expand(horizontal_route_search_reach(topology, slot));
    if !horizontal_route_bounds_are_bounded(route_bounds) {
        return BuiltLinkGeometry {
            geometry,
            horizontal_route: false,
            horizontal_route_bounds: None,
        };
    }
    let initial_clearance =
        horizontal_intermediate_clearance(node_grid, positions, topology, &geometry.points);
    let RouteClearance::Measured(clearance) = initial_clearance else {
        return BuiltLinkGeometry {
            geometry,
            horizontal_route: false,
            horizontal_route_bounds: None,
        };
    };
    if clearance
        .is_none_or(|clearance| clearance + f64::EPSILON >= HORIZONTAL_ROUTE_CLEARANCE_WORLD)
    {
        return BuiltLinkGeometry {
            geometry,
            horizontal_route: false,
            horizontal_route_bounds: Some(route_bounds),
        };
    }

    let dx = target.x - source.x;
    let dy = target.y - source.y;
    let length = (dx * dx + dy * dy).sqrt();
    let normal_y = if length <= f64::EPSILON {
        1.0
    } else {
        dx / length
    };
    let parallel_offset = (topology.slot_index as f64 - (topology.slot_count as f64 - 1.0) * 0.5)
        * PARALLEL_LINK_STEP_WORLD;
    let midpoint_y = (source.y + target.y) * 0.5 + normal_y * parallel_offset;
    let (preferred_side, base_height) = horizontal_route_lane(slot);
    let mut fallback: Option<(f64, Vec<Point>)> = None;
    let mut selected = None;
    for side in [preferred_side, -preferred_side] {
        for attempt in 0..HORIZONTAL_ROUTE_HEIGHT_ATTEMPTS {
            let height = base_height + f64::from(attempt) * HORIZONTAL_ROUTE_COLLISION_SHIFT_WORLD;
            let shelf_y = midpoint_y + side * height;
            let points = sample_horizontal_route(source, target, shelf_y);
            let clearance =
                match horizontal_intermediate_clearance(node_grid, positions, topology, &points) {
                    RouteClearance::Measured(clearance) => clearance.unwrap_or(f64::INFINITY),
                    RouteClearance::BoundedOut => {
                        return BuiltLinkGeometry {
                            geometry,
                            horizontal_route: false,
                            horizontal_route_bounds: None,
                        };
                    }
                };
            if fallback
                .as_ref()
                .is_none_or(|(best_clearance, _)| clearance > *best_clearance)
            {
                fallback = Some((clearance, points.clone()));
            }
            if clearance + f64::EPSILON >= HORIZONTAL_ROUTE_CLEARANCE_WORLD {
                selected = Some(points);
                break;
            }
        }
        if selected.is_some() {
            break;
        }
    }

    let points = selected
        .or_else(|| fallback.map(|(_, points)| points))
        .expect("horizontal route attempts are non-empty");
    geometry.points = points;
    geometry.bounds = WorldRect::from_points(&geometry.points);
    BuiltLinkGeometry {
        geometry,
        horizontal_route: true,
        horizontal_route_bounds: Some(route_bounds),
    }
}

fn build_nominal_link_geometry(topology: &LinkTopology, positions: &[Point]) -> LinkGeometry {
    let source = positions[topology.source_node as usize];
    let target = positions[topology.target_node as usize];
    let points = if topology.self_loop {
        sample_self_loop(source, topology.loop_angle)
    } else if topology.slot_count == 1 {
        let delta = Point::new(target.x - source.x, target.y - source.y);
        let length = (delta.x * delta.x + delta.y * delta.y).sqrt();
        if length <= f64::EPSILON {
            let control = Point::new(source.x + 24.0, source.y);
            sample_quadratic(source, control, target)
        } else {
            vec![source, target]
        }
    } else {
        let canonical_start = if topology.source_is_canonical {
            source
        } else {
            target
        };
        let canonical_end = if topology.source_is_canonical {
            target
        } else {
            source
        };
        let dx = canonical_end.x - canonical_start.x;
        let dy = canonical_end.y - canonical_start.y;
        let length = (dx * dx + dy * dy).sqrt();
        let midpoint = Point::new(
            (canonical_start.x + canonical_end.x) * 0.5,
            (canonical_start.y + canonical_end.y) * 0.5,
        );
        let normal = if length <= f64::EPSILON {
            Point::new(0.0, 1.0)
        } else {
            Point::new(-dy / length, dx / length)
        };
        let offset = (topology.slot_index as f64 - (topology.slot_count as f64 - 1.0) * 0.5)
            * PARALLEL_LINK_STEP_WORLD;
        let control = Point::new(
            midpoint.x + normal.x * offset * 2.0,
            midpoint.y + normal.y * offset * 2.0,
        );
        let mut points = sample_quadratic(canonical_start, control, canonical_end);
        if !topology.source_is_canonical {
            points.reverse();
        }
        points
    };
    let bounds = WorldRect::from_points(&points);
    LinkGeometry {
        link_index: topology.link_index,
        source_node: topology.source_node,
        target_node: topology.target_node,
        slot_index: topology.slot_index,
        slot_count: topology.slot_count,
        self_loop: topology.self_loop,
        points,
        bounds,
    }
}

fn is_long_horizontal(source: Point, target: Point) -> bool {
    let dx = (target.x - source.x).abs();
    let dy = (target.y - source.y).abs();
    dx.is_finite()
        && dy.is_finite()
        && (HORIZONTAL_ROUTE_MIN_SPAN_WORLD..=HORIZONTAL_ROUTE_MAX_SPAN_WORLD).contains(&dx)
        && dy <= dx * HORIZONTAL_ROUTE_MAX_SLOPE
}

fn horizontal_route_lane(slot: u32) -> (f64, f64) {
    let lane = slot % HORIZONTAL_ROUTE_LANE_COUNT;
    let side = if lane % 2 == 0 { -1.0 } else { 1.0 };
    let height =
        HORIZONTAL_ROUTE_MIN_HEIGHT_WORLD + f64::from(lane / 2) * HORIZONTAL_ROUTE_LANE_STEP_WORLD;
    (side, height)
}

fn horizontal_route_search_reach(topology: &LinkTopology, slot: u32) -> f64 {
    let (_, base_height) = horizontal_route_lane(slot);
    let parallel_padding =
        f64::from(topology.slot_count.saturating_sub(1)) * 0.5 * PARALLEL_LINK_STEP_WORLD;
    base_height
        + f64::from(HORIZONTAL_ROUTE_HEIGHT_ATTEMPTS.saturating_sub(1))
            * HORIZONTAL_ROUTE_COLLISION_SHIFT_WORLD
        + parallel_padding
        + HORIZONTAL_ROUTE_CLEARANCE_WORLD
}

fn sample_horizontal_route(source: Point, target: Point, shelf_y: f64) -> Vec<Point> {
    let direction = if target.x >= source.x { 1.0 } else { -1.0 };
    let inset = HORIZONTAL_ROUTE_END_INSET_WORLD.min((target.x - source.x).abs() * 0.25);
    vec![
        source,
        Point::new(source.x + direction * inset, shelf_y),
        Point::new(target.x - direction * inset, shelf_y),
        target,
    ]
}

enum RouteClearance {
    Measured(Option<f64>),
    BoundedOut,
}

fn horizontal_intermediate_clearance(
    node_grid: &GridIndex,
    positions: &[Point],
    topology: &LinkTopology,
    points: &[Point],
) -> RouteClearance {
    let source = positions[topology.source_node as usize];
    let target = positions[topology.target_node as usize];
    let min_x = source.x.min(target.x);
    let max_x = source.x.max(target.x);
    let query_rect = WorldRect::from_points(points).expand(HORIZONTAL_ROUTE_CLEARANCE_WORLD);
    if !horizontal_route_bounds_are_bounded(query_rect) {
        return RouteClearance::BoundedOut;
    }
    let mut minimum = None;
    let mut candidates = 0usize;
    for node_index in node_grid.query_rect(query_rect) {
        if node_index == topology.source_node || node_index == topology.target_node {
            continue;
        }
        let Some(position) = positions.get(node_index as usize).copied() else {
            continue;
        };
        if position.x < min_x || position.x > max_x {
            continue;
        }
        candidates += 1;
        if candidates > HORIZONTAL_ROUTE_MAX_CANDIDATES {
            return RouteClearance::BoundedOut;
        }
        let clearance = distance_to_point_polyline(position, points);
        minimum = Some(minimum.map_or(clearance, |current: f64| current.min(clearance)));
    }
    RouteClearance::Measured(minimum)
}

fn horizontal_route_bounds_are_bounded(bounds: WorldRect) -> bool {
    if bounds.is_empty()
        || !bounds.min_x.is_finite()
        || !bounds.min_y.is_finite()
        || !bounds.max_x.is_finite()
        || !bounds.max_y.is_finite()
    {
        return false;
    }
    let min_x = (bounds.min_x / WORLD_GRID_CELL_SIZE).floor();
    let max_x = (bounds.max_x / WORLD_GRID_CELL_SIZE).floor();
    let min_y = (bounds.min_y / WORLD_GRID_CELL_SIZE).floor();
    let max_y = (bounds.max_y / WORLD_GRID_CELL_SIZE).floor();
    if min_x < i64::MIN as f64
        || max_x > i64::MAX as f64
        || min_y < i64::MIN as f64
        || max_y > i64::MAX as f64
    {
        return false;
    }
    let columns = (max_x - min_x).max(0.0) + 1.0;
    let rows = (max_y - min_y).max(0.0) + 1.0;
    columns * rows <= HORIZONTAL_ROUTE_MAX_INDEX_CELLS as f64
}

fn distance_to_point_polyline(point: Point, points: &[Point]) -> f64 {
    if points.is_empty() {
        return f64::INFINITY;
    }
    let point = LogicalPoint::new(point.x, point.y);
    if points.len() == 1 {
        return (point.x - points[0].x).hypot(point.y - points[0].y);
    }
    points
        .windows(2)
        .map(|segment| {
            distance_to_segment(
                point,
                LogicalPoint::new(segment[0].x, segment[0].y),
                LogicalPoint::new(segment[1].x, segment[1].y),
            )
        })
        .fold(f64::INFINITY, f64::min)
}

fn sample_quadratic(start: Point, control: Point, end: Point) -> Vec<Point> {
    let mut points = Vec::with_capacity(CURVE_SEGMENTS + 1);
    for step in 0..=CURVE_SEGMENTS {
        let t = step as f64 / CURVE_SEGMENTS as f64;
        let one_minus = 1.0 - t;
        let x = one_minus * one_minus * start.x + 2.0 * one_minus * t * control.x + t * t * end.x;
        let y = one_minus * one_minus * start.y + 2.0 * one_minus * t * control.y + t * t * end.y;
        points.push(Point::new(x, y));
    }
    points
}

fn sample_self_loop(center: Point, angle: f64) -> Vec<Point> {
    let direction = Point::new(angle.cos(), angle.sin());
    let normal = Point::new(-direction.y, direction.x);
    let radius = SELF_LOOP_RADIUS_WORLD;
    let control_one = Point::new(
        center.x + direction.x * radius * 0.8 + normal.x * radius * 0.95,
        center.y + direction.y * radius * 0.8 + normal.y * radius * 0.95,
    );
    let control_two = Point::new(
        center.x + direction.x * radius * 0.8 - normal.x * radius * 0.95,
        center.y + direction.y * radius * 0.8 - normal.y * radius * 0.95,
    );
    let mut points = Vec::with_capacity(CURVE_SEGMENTS + 1);
    for step in 0..=CURVE_SEGMENTS {
        let t = step as f64 / CURVE_SEGMENTS as f64;
        let one_minus = 1.0 - t;
        let x = one_minus.powi(3) * center.x
            + 3.0 * one_minus.powi(2) * t * control_one.x
            + 3.0 * one_minus * t.powi(2) * control_two.x
            + t.powi(3) * center.x;
        let y = one_minus.powi(3) * center.y
            + 3.0 * one_minus.powi(2) * t * control_one.y
            + 3.0 * one_minus * t.powi(2) * control_two.y
            + t.powi(3) * center.y;
        points.push(Point::new(x, y));
    }
    points
}

fn snapshot_digest(package: &ValidatedPackage) -> u64 {
    let snapshot = &package.snapshot;
    let mut hash = fnv1a_u64(fnv1a_init(), 1);
    hash = fnv1a_str(hash, &snapshot.network_id);
    hash = fnv1a_str(hash, &snapshot.name);
    for group in snapshot.groups.iter() {
        hash = fnv1a_str(hash, &group.id);
        hash = fnv1a_str(hash, &group.name);
        if let Some(parent) = &group.parent_id {
            hash = fnv1a_u64(hash, 1);
            hash = fnv1a_str(hash, parent);
        } else {
            hash = fnv1a_u64(hash, 0);
        }
    }
    for node in snapshot.nodes.iter() {
        hash = fnv1a_str(hash, &node.id);
        hash = fnv1a_str(hash, &node.name);
        hash = fnv1a_u64(hash, tier_rank(node.tier) as u64);
        hash = fnv1a_u64(hash, status_rank(node.status) as u64);
        hash = fnv1a_u64(hash, u64::from(node.layers.bits()));
        if let Some(group) = &node.group_id {
            hash = fnv1a_u64(hash, 1);
            hash = fnv1a_str(hash, group);
        } else {
            hash = fnv1a_u64(hash, 0);
        }
    }
    for port in snapshot.ports.iter() {
        hash = fnv1a_str(hash, &port.id);
        hash = fnv1a_str(hash, &port.node_id);
        hash = fnv1a_str(hash, &port.name);
        hash = fnv1a_u64(hash, status_rank(port.status) as u64);
    }
    for link in snapshot.links.iter() {
        hash = fnv1a_str(hash, &link.id);
        hash = fnv1a_str(hash, &link.name);
        hash = fnv1a_u64(hash, layer_rank(link.layer) as u64);
        hash = fnv1a_u64(hash, direction_rank(link.direction) as u64);
        hash = fnv1a_u64(hash, status_rank(link.status) as u64);
        hash = fnv1a_str(hash, &link.source_port);
        hash = fnv1a_str(hash, &link.target_port);
        for support in &link.supports {
            hash = fnv1a_str(hash, support);
        }
    }
    hash = fnv1a_u64(hash, snapshot.ports.len() as u64);
    hash = fnv1a_u64(hash, snapshot.links.len() as u64);
    hash = fnv1a_bytes(hash, snapshot.schema_version.as_bytes());
    if package.datacom.has_data() {
        hash = fnv1a_u64(hash, 1);
        hash_datacom_declarations(hash, snapshot, &package.datacom)
    } else {
        hash
    }
}

fn hash_datacom_declarations(mut hash: u64, snapshot: &Snapshot, datacom: &Datacom) -> u64 {
    hash = hash_option_str(hash, datacom.solution.as_deref());
    hash = hash_option_str(hash, datacom.topology.as_deref());
    hash = hash_option_str(hash, datacom.domain.as_deref());
    hash = fnv1a_u64(hash, datacom.levels.len() as u64);
    for level in datacom.levels.iter() {
        hash = fnv1a_str(hash, &level.id);
        hash = fnv1a_str(hash, &level.name);
        hash = fnv1a_u64(hash, level.order);
        hash = fnv1a_u64(hash, level.roles.len() as u64);
        for role in &level.roles {
            hash = fnv1a_str(hash, role);
        }
    }
    for (offset, _) in snapshot.nodes.iter().enumerate() {
        hash = fnv1a_u64(hash, offset as u64);
        if let Some(facts) = datacom.node(offset as NodeIndex) {
            hash = fnv1a_u64(hash, 1);
            hash = hash_option_str(hash, facts.device_type.as_deref());
            hash = hash_option_str(hash, facts.role.as_deref());
            hash = hash_option_str(hash, facts.level.as_deref());
            hash = hash_option_str(hash, facts.domain.as_deref());
            hash = hash_option_str(hash, facts.site.as_deref());
            hash = hash_option_str(hash, facts.model.as_deref());
            hash = fnv1a_u64(hash, facts.roles.len() as u64);
            for role in &facts.roles {
                hash = fnv1a_str(hash, role);
            }
            hash = fnv1a_u64(hash, facts.redundancy.len() as u64);
            for membership in &facts.redundancy {
                hash = fnv1a_str(hash, &membership.group_id);
                hash = hash_option_str(hash, membership.scope.as_deref());
                hash = hash_option_str(hash, membership.protocol.as_deref());
                hash = fnv1a_str(hash, &membership.mode);
                hash = hash_option_str(hash, membership.state.as_deref());
                hash = hash_option_str(hash, membership.control_role.as_deref());
            }
        } else {
            hash = fnv1a_u64(hash, 0);
        }
    }
    for (offset, _) in snapshot.ports.iter().enumerate() {
        hash = fnv1a_u64(hash, offset as u64);
        if let Some(facts) = datacom.port(offset as PortIndex) {
            hash = fnv1a_u64(hash, 1);
            hash = hash_option_str(hash, facts.kind.as_deref());
            hash = hash_option_str(hash, facts.mode.as_deref());
            hash = hash_option_f64(hash, facts.speed_mbps);
            hash = hash_option_str(hash, facts.description.as_deref());
        } else {
            hash = fnv1a_u64(hash, 0);
        }
    }
    for (offset, _) in snapshot.links.iter().enumerate() {
        hash = fnv1a_u64(hash, offset as u64);
        if let Some(facts) = datacom.link(offset as LinkIndex) {
            hash = fnv1a_u64(hash, 1);
            hash = hash_option_str(hash, facts.kind.as_deref());
            hash = hash_option_str(hash, facts.plane.as_deref());
            hash = hash_option_str(hash, facts.protocol.as_deref());
            hash = hash_option_str(hash, facts.protection.as_deref());
            hash = hash_option_str(hash, facts.bundle_id.as_deref());
            hash = hash_option_f64(hash, facts.bandwidth_mbps);
            hash = hash_option_u64(hash, facts.vlan_id.map(u64::from));
            hash = hash_option_u64(hash, facts.vni.map(u64::from));
            hash = hash_option_str(hash, facts.vrf.as_deref());
        } else {
            hash = fnv1a_u64(hash, 0);
        }
    }
    hash = fnv1a_u64(hash, datacom.redundancy_groups().len() as u64);
    for group in datacom.redundancy_groups() {
        hash = fnv1a_str(hash, &group.group_id);
        hash = hash_option_str(hash, group.scope.as_deref());
        hash = fnv1a_u64(hash, group.members.len() as u64);
        for member in &group.members {
            hash = fnv1a_u64(hash, u64::from(*member));
        }
        hash = hash_option_str(hash, group.mode.as_deref());
        hash = fnv1a_u64(hash, u64::from(group.ambiguous));
    }
    hash
}

fn hash_option_str(mut hash: u64, value: Option<&str>) -> u64 {
    if let Some(value) = value {
        hash = fnv1a_u64(hash, 1);
        fnv1a_str(hash, value)
    } else {
        fnv1a_u64(hash, 0)
    }
}

fn hash_option_u64(mut hash: u64, value: Option<u64>) -> u64 {
    if let Some(value) = value {
        hash = fnv1a_u64(hash, 1);
        fnv1a_u64(hash, value)
    } else {
        fnv1a_u64(hash, 0)
    }
}

fn hash_option_f64(mut hash: u64, value: Option<f64>) -> u64 {
    if let Some(value) = value {
        hash = fnv1a_u64(hash, 1);
        fnv1a_u64(hash, value.to_bits())
    } else {
        fnv1a_u64(hash, 0)
    }
}

fn outline_tier_for_device_type(device_type: &str) -> Tier {
    match canonical_device_type(device_type) {
        Some("router" | "ar") => Tier::Core,
        Some("switch" | "s_switch" | "ce_switch" | "firewall" | "server") => Tier::Aggregation,
        Some("wlan" | "ac" | "ap" | "cloud") => Tier::Access,
        _ => Tier::Unknown,
    }
}

pub(crate) fn layer_rank(layer: Layer) -> u8 {
    match layer {
        Layer::Physical => 0,
        Layer::L2 => 1,
        Layer::L3 => 2,
    }
}

pub(crate) fn direction_rank(direction: Direction) -> u8 {
    match direction {
        Direction::Forward => 0,
        Direction::Both => 1,
    }
}

pub(crate) fn status_rank(status: Status) -> u8 {
    match status {
        Status::Up => 0,
        Status::Down => 1,
        Status::Degraded => 2,
        Status::Unknown => 3,
    }
}

pub(crate) fn tier_rank(tier: Tier) -> u8 {
    match tier {
        Tier::Core => 0,
        Tier::Aggregation => 1,
        Tier::Access => 2,
        Tier::Unknown => 3,
    }
}

pub(crate) fn layer_bit(layer: Layer) -> u8 {
    match layer {
        Layer::Physical => topo_core::LayerMask::PHYSICAL_BIT,
        Layer::L2 => topo_core::LayerMask::L2_BIT,
        Layer::L3 => topo_core::LayerMask::L3_BIT,
    }
}
