use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use serde::Serialize;
use topo_core::{Direction, Layer, LinkIndex, NodeIndex, Point, Status};

use crate::error::RenderError;
use crate::geometry::{GridIndex, WorldRect, LINK_GRID_NEIGHBOR_CELLS, WORLD_GRID_CELL_SIZE};
use crate::scene::{
    direction_rank, layer_bit, layer_rank, link_plane_matches, node_bounds_for, Scene,
};

const AGGREGATE_CACHE_CAPACITY: usize = 8;
const AGGREGATE_GRID_BASE_WORLD: f64 = 512.0;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct GridCellKey {
    pub tier: u8,
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum PrimaryKind {
    Node {
        node_index: NodeIndex,
    },
    Aggregate {
        grid: Option<GridCellKey>,
        folded_group: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct PrimaryRepresentation {
    pub key: String,
    pub kind: PrimaryKind,
    pub center_world: Point,
    pub world_bounds: WorldRect,
    pub member_ids: Vec<String>,
    pub member_indices: Vec<NodeIndex>,
    pub abnormal_count: usize,
    pub down_count: usize,
    pub degraded_count: usize,
    pub unknown_count: usize,
}

impl PrimaryRepresentation {
    pub fn is_aggregate(&self) -> bool {
        matches!(self.kind, PrimaryKind::Aggregate { .. })
    }

    pub fn count(&self) -> usize {
        self.member_indices.len()
    }

    pub fn grid_key(&self) -> Option<&GridCellKey> {
        match &self.kind {
            PrimaryKind::Aggregate {
                grid: Some(grid), ..
            } => Some(grid),
            _ => None,
        }
    }

    pub fn folded_group_id(&self) -> Option<&str> {
        match &self.kind {
            PrimaryKind::Aggregate {
                folded_group: Some(group),
                ..
            } => Some(group),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct StatusHistogram {
    pub up: usize,
    pub down: usize,
    pub degraded: usize,
    pub unknown: usize,
}

impl StatusHistogram {
    pub fn record(&mut self, status: Status) {
        match status {
            Status::Up => self.up += 1,
            Status::Down => self.down += 1,
            Status::Degraded => self.degraded += 1,
            Status::Unknown => self.unknown += 1,
        }
    }

    pub fn total(self) -> usize {
        self.up + self.down + self.degraded + self.unknown
    }

    pub fn worst_status(self) -> Status {
        if self.down > 0 {
            Status::Down
        } else if self.degraded > 0 {
            Status::Degraded
        } else if self.unknown > 0 {
            Status::Unknown
        } else {
            Status::Up
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AggregateEdge {
    pub key: String,
    pub source_key: String,
    pub target_key: String,
    pub source_center: Point,
    pub target_center: Point,
    pub layer: Layer,
    pub direction: Direction,
    pub status_counts: StatusHistogram,
    pub total_count: usize,
    pub member_link_ids: Vec<String>,
    pub member_link_indices: Vec<LinkIndex>,
    pub internal: bool,
    pub bounds: WorldRect,
}

impl AggregateEdge {
    pub fn worst_status(&self) -> Status {
        self.status_counts.worst_status()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AggregateView {
    pub grid_tier: u8,
    pub grid_cell_world: f64,
    pub layer_mask: u8,
    pub folded_groups: Vec<String>,
    pub excluded_nodes: Vec<NodeIndex>,
    pub representations: Vec<PrimaryRepresentation>,
    pub aggregate_edges: Vec<AggregateEdge>,
    #[serde(skip)]
    pub(crate) representation_grid: GridIndex,
    #[serde(skip)]
    pub(crate) edge_grid: GridIndex,
    #[serde(skip)]
    pub(crate) representation_by_node: Vec<Option<u32>>,
    #[serde(skip)]
    pub(crate) representation_by_key: HashMap<String, u32>,
}

impl AggregateView {
    pub fn representation_for_node(&self, node: NodeIndex) -> Option<&PrimaryRepresentation> {
        self.representation_by_node
            .get(node as usize)
            .and_then(|slot| *slot)
            .and_then(|index| self.representations.get(index as usize))
    }

    pub fn representation_by_key(&self, key: &str) -> Option<&PrimaryRepresentation> {
        self.representation_by_key
            .get(key)
            .and_then(|index| self.representations.get(*index as usize))
    }

    pub fn aggregate_points(&self) -> impl Iterator<Item = &PrimaryRepresentation> {
        self.representations
            .iter()
            .filter(|representation| representation.is_aggregate())
    }

    pub fn member_node_ids(&self) -> Vec<String> {
        let mut members = Vec::new();
        for representation in &self.representations {
            members.extend(representation.member_ids.iter().cloned());
        }
        members.sort();
        members.dedup();
        members
    }

    pub fn member_link_ids(&self) -> Vec<String> {
        let mut members = Vec::new();
        for edge in &self.aggregate_edges {
            members.extend(edge.member_link_ids.iter().cloned());
        }
        members.sort();
        members.dedup();
        members
    }
}

pub(crate) fn grid_tier_for_zoom(zoom: f64) -> u8 {
    if !zoom.is_finite() || zoom <= 0.0 {
        return 0;
    }
    let ratio = (0.25 / zoom).max(1.0);
    ratio.log2().floor().clamp(0.0, 31.0) as u8
}

pub(crate) fn grid_cell_world_size(tier: u8) -> f64 {
    AGGREGATE_GRID_BASE_WORLD * 2.0_f64.powi(i32::from(tier.min(31)))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct AggregateCacheKey {
    position_generation: u64,
    layer_mask: u8,
    grid_tier: u8,
    link_plane: Option<String>,
    folded_groups: Vec<String>,
    excluded_nodes: Vec<NodeIndex>,
}

pub(crate) fn aggregate_cache_key(
    position_generation: u64,
    layer_mask: u8,
    grid_tier: u8,
    link_plane: Option<&str>,
    folded_groups: &[String],
    excluded_nodes: &[NodeIndex],
) -> AggregateCacheKey {
    let mut folded_groups = folded_groups.to_vec();
    folded_groups.sort();
    folded_groups.dedup();
    let mut excluded_nodes = excluded_nodes.to_vec();
    excluded_nodes.sort_unstable();
    excluded_nodes.dedup();
    AggregateCacheKey {
        position_generation,
        layer_mask,
        grid_tier,
        link_plane: link_plane.map(str::to_owned),
        folded_groups,
        excluded_nodes,
    }
}

impl AggregateCacheKey {
    pub(crate) fn layer_mask(&self) -> u8 {
        self.layer_mask
    }

    pub(crate) fn grid_tier(&self) -> u8 {
        self.grid_tier
    }

    pub(crate) fn link_plane(&self) -> Option<&str> {
        self.link_plane.as_deref()
    }

    pub(crate) fn folded_groups(&self) -> &[String] {
        &self.folded_groups
    }

    pub(crate) fn excluded_nodes(&self) -> &[NodeIndex] {
        &self.excluded_nodes
    }
}

#[derive(Debug)]
pub(crate) struct AggregateCache {
    entries: HashMap<AggregateCacheKey, Arc<AggregateView>>,
    order: VecDeque<AggregateCacheKey>,
}

impl AggregateCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn get(&mut self, key: &AggregateCacheKey) -> Option<Arc<AggregateView>> {
        let value = self.entries.get(key).cloned()?;
        self.order.retain(|candidate| candidate != key);
        self.order.push_back(key.clone());
        Some(value)
    }

    pub fn insert(&mut self, key: AggregateCacheKey, value: Arc<AggregateView>) {
        if self.entries.contains_key(&key) {
            self.entries.insert(key.clone(), value);
            self.order.retain(|candidate| candidate != &key);
            self.order.push_back(key);
            return;
        }
        while self.entries.len() >= AGGREGATE_CACHE_CAPACITY {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            } else {
                break;
            }
        }
        self.entries.insert(key.clone(), value);
        self.order.push_back(key);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    pub(crate) fn views(&self) -> Vec<(AggregateCacheKey, Arc<AggregateView>)> {
        self.entries
            .iter()
            .map(|(key, view)| (key.clone(), Arc::clone(view)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum EntityKey {
    Grid(GridCellKey),
    FoldedGroup(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct EdgeBucketKey {
    source_key: String,
    target_key: String,
    layer_rank: u8,
    direction_rank: u8,
}

pub(crate) fn build_aggregate_view(
    scene: &Scene,
    layer_mask: u8,
    grid_tier: u8,
    link_plane: Option<&str>,
    folded_groups: &[String],
    excluded_nodes: &[NodeIndex],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<AggregateView, RenderError> {
    let grid_cell_world = grid_cell_world_size(grid_tier);
    let snapshot = &scene.shared.snapshot;
    let groups_by_id: HashMap<&str, &topo_core::Group> = snapshot
        .groups
        .iter()
        .map(|group| (group.id.as_str(), group))
        .collect();
    let folded_set: BTreeSet<&str> = folded_groups.iter().map(String::as_str).collect();
    let excluded_set: BTreeSet<NodeIndex> = excluded_nodes.iter().copied().collect();

    let mut grouped_nodes = BTreeMap::<EntityKey, Vec<NodeIndex>>::new();
    for (node_offset, node) in snapshot.nodes.iter().enumerate() {
        if node_offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let node_index = node_offset as NodeIndex;
        if node.layers.bits() & layer_mask == 0 || excluded_set.contains(&node_index) {
            continue;
        }
        let folded_group =
            outermost_folded_group(node.group_id.as_deref(), &folded_set, &groups_by_id);
        let key = if let Some(group_id) = folded_group {
            EntityKey::FoldedGroup(group_id.to_owned())
        } else {
            let position = scene.dynamic.positions[node_offset];
            EntityKey::Grid(GridCellKey {
                tier: grid_tier,
                x: (position.x / grid_cell_world).floor() as i64,
                y: (position.y / grid_cell_world).floor() as i64,
            })
        };
        grouped_nodes.entry(key).or_default().push(node_index);
    }

    let mut representations = Vec::with_capacity(grouped_nodes.len());
    for (entity_key, mut members) in grouped_nodes {
        members.sort_by(|&left, &right| {
            snapshot.nodes[left as usize]
                .id
                .cmp(&snapshot.nodes[right as usize].id)
                .then(left.cmp(&right))
        });
        let (key, kind) = match &entity_key {
            EntityKey::Grid(_) if members.len() == 1 => (
                format!("node:{}", snapshot.nodes[members[0] as usize].id),
                PrimaryKind::Node {
                    node_index: members[0],
                },
            ),
            EntityKey::Grid(grid) => (
                format!("agg:grid:{}:{}:{}", grid.tier, grid.x, grid.y),
                PrimaryKind::Aggregate {
                    grid: Some(grid.clone()),
                    folded_group: None,
                },
            ),
            EntityKey::FoldedGroup(group) => (
                format!("agg:fold:{group}"),
                PrimaryKind::Aggregate {
                    grid: None,
                    folded_group: Some(group.clone()),
                },
            ),
        };
        let mut center_x = 0.0;
        let mut center_y = 0.0;
        let mut world_bounds = WorldRect::empty();
        let mut down_count = 0usize;
        let mut degraded_count = 0usize;
        let mut unknown_count = 0usize;
        let mut member_ids = Vec::with_capacity(members.len());
        for &member in &members {
            let position = scene.dynamic.positions[member as usize];
            center_x += position.x;
            center_y += position.y;
            world_bounds = world_bounds.union(node_bounds_for(position));
            match snapshot.nodes[member as usize].status {
                Status::Down => down_count += 1,
                Status::Degraded => degraded_count += 1,
                Status::Unknown => unknown_count += 1,
                Status::Up => {}
            }
            member_ids.push(snapshot.nodes[member as usize].id.clone());
        }
        let divisor = members.len().max(1) as f64;
        representations.push(PrimaryRepresentation {
            key,
            kind,
            center_world: Point::new(center_x / divisor, center_y / divisor),
            world_bounds,
            member_ids,
            member_indices: members,
            abnormal_count: down_count + degraded_count,
            down_count,
            degraded_count,
            unknown_count,
        });
    }
    representations.sort_by(|left, right| left.key.cmp(&right.key));
    if cancel() {
        return Err(RenderError::Cancelled);
    }

    let mut representation_by_node = vec![None; snapshot.nodes.len()];
    let mut representation_by_key = HashMap::with_capacity(representations.len());
    let mut representation_grid = GridIndex::new(grid_cell_world.max(WORLD_GRID_CELL_SIZE));
    for (index, representation) in representations.iter().enumerate() {
        let index_u32 = index as u32;
        representation_by_key.insert(representation.key.clone(), index_u32);
        for &member in &representation.member_indices {
            representation_by_node[member as usize] = Some(index_u32);
        }
        representation_grid.insert_rect(
            index_u32,
            WorldRect::new(
                representation.center_world.x - 1.0,
                representation.center_world.y - 1.0,
                representation.center_world.x + 1.0,
                representation.center_world.y + 1.0,
            ),
        );
    }

    let mut edge_buckets = BTreeMap::<EdgeBucketKey, Vec<LinkIndex>>::new();
    for (link_offset, link) in snapshot.links.iter().enumerate() {
        if link_offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if link.layer_check_mask(layer_mask)
            && link_plane
                .is_none_or(|plane| link_plane_matches(scene, link_offset as LinkIndex, plane))
        {
            let edge = &scene.shared.index.link_edges[link_offset];
            let source_rep = representation_by_node
                .get(edge.source_node as usize)
                .and_then(|slot| *slot);
            let target_rep = representation_by_node
                .get(edge.target_node as usize)
                .and_then(|slot| *slot);
            if let (Some(source_rep), Some(target_rep)) = (source_rep, target_rep) {
                let source_key = representations[source_rep as usize].key.clone();
                let target_key = representations[target_rep as usize].key.clone();
                let (source_key, target_key) =
                    if link.direction == Direction::Both && source_key > target_key {
                        (target_key, source_key)
                    } else {
                        (source_key, target_key)
                    };
                let bucket_key = EdgeBucketKey {
                    source_key,
                    target_key,
                    layer_rank: layer_rank(link.layer),
                    direction_rank: direction_rank(link.direction),
                };
                edge_buckets
                    .entry(bucket_key)
                    .or_default()
                    .push(link_offset as LinkIndex);
            }
        }
    }

    let mut aggregate_edges = Vec::with_capacity(edge_buckets.len());
    for (bucket, mut links) in edge_buckets {
        links.sort_by(|&left, &right| {
            snapshot.links[left as usize]
                .id
                .cmp(&snapshot.links[right as usize].id)
                .then(left.cmp(&right))
        });
        let first = &snapshot.links[links[0] as usize];
        let source_rep = representation_by_key[&bucket.source_key];
        let target_rep = representation_by_key[&bucket.target_key];
        let source_center = representations[source_rep as usize].center_world;
        let target_center = representations[target_rep as usize].center_world;
        let mut status_counts = StatusHistogram::default();
        let mut member_link_ids = Vec::with_capacity(links.len());
        for &link_index in &links {
            let link = &snapshot.links[link_index as usize];
            status_counts.record(link.status);
            member_link_ids.push(link.id.clone());
        }
        let internal = bucket.source_key == bucket.target_key;
        let bounds = if internal {
            WorldRect::point(source_center)
        } else {
            WorldRect::from_points(&[source_center, target_center])
        };
        let key = format!(
            "agg-edge:{}:{}:{}:{}",
            bucket.source_key, bucket.target_key, bucket.layer_rank, bucket.direction_rank
        );
        aggregate_edges.push(AggregateEdge {
            key,
            source_key: bucket.source_key,
            target_key: bucket.target_key,
            source_center,
            target_center,
            layer: first.layer,
            direction: first.direction,
            status_counts,
            total_count: links.len(),
            member_link_ids,
            member_link_indices: links,
            internal,
            bounds,
        });
    }

    let mut edge_grid = GridIndex::new(grid_cell_world.max(WORLD_GRID_CELL_SIZE));
    for (index, edge) in aggregate_edges.iter().enumerate() {
        if edge.internal {
            edge_grid.insert_rect(
                index as u32,
                WorldRect::new(
                    edge.source_center.x - 1.0,
                    edge.source_center.y - 1.0,
                    edge.source_center.x + 1.0,
                    edge.source_center.y + 1.0,
                ),
            );
        } else {
            edge_grid.insert_polyline(
                index as u32,
                &[edge.source_center, edge.target_center],
                LINK_GRID_NEIGHBOR_CELLS,
            );
        }
    }
    if cancel() {
        return Err(RenderError::Cancelled);
    }

    Ok(AggregateView {
        grid_tier,
        grid_cell_world,
        layer_mask,
        folded_groups: folded_groups.to_vec(),
        excluded_nodes: excluded_nodes.to_vec(),
        representations,
        aggregate_edges,
        representation_grid,
        edge_grid,
        representation_by_node,
        representation_by_key,
    })
}

fn outermost_folded_group<'a>(
    mut group_id: Option<&'a str>,
    folded: &BTreeSet<&str>,
    groups_by_id: &HashMap<&'a str, &'a topo_core::Group>,
) -> Option<&'a str> {
    let mut result = None;
    while let Some(current) = group_id {
        if folded.contains(current) {
            result = Some(current);
        }
        group_id = groups_by_id
            .get(current)
            .and_then(|group| group.parent_id.as_deref());
    }
    result
}

trait LinkLayerMask {
    fn layer_check_mask(&self, mask: u8) -> bool;
}

impl LinkLayerMask for topo_core::Link {
    fn layer_check_mask(&self, mask: u8) -> bool {
        mask & layer_bit(self.layer) != 0
    }
}
