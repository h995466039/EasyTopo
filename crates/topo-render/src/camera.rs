use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::Serialize;
use topo_core::{Direction, LayerMask, LinkIndex, NodeIndex, Point};

use crate::aggregate::{
    grid_cell_world_size, grid_tier_for_zoom, AggregateEdge, AggregateView, PrimaryRepresentation,
};
use crate::error::RenderError;
use crate::geometry::{
    fnv1a_init, fnv1a_str, fnv1a_u64, polyline_intersects_rect, segment_intersects_rect,
    LogicalPoint, LogicalRect, LogicalSize, WorldRect, NODE_WORLD_RADIUS, TILE_SIZE_PX,
};
use crate::render::{aggregate_radius_logical, RENDER_MARGIN_PX};
use crate::scene::{direction_rank, layer_bit, layer_rank, link_plane_matches, Scene};

const MAX_VISIBLE_TILES: usize = 16_384;
// Mirrors the Overview arrow geometry in render::draw_arrow.
const OVERVIEW_ARROW_CLEARANCE_LOGICAL: f64 = 2.0;
const OVERVIEW_ARROW_LENGTH_LOGICAL: f64 = 8.0;
const OVERVIEW_ARROW_HALF_WIDTH_LOGICAL: f64 = 4.0;
const REDUCED_PARALLEL_QUERY_MARGIN_WORLD: f64 = 128.0;
const MANUAL_FOLD_SIMPLIFICATION_BIT: u32 = 1 << 1;
const DRAG_EXCLUSION_SIMPLIFICATION_BIT: u32 = 1 << 5;
pub const AGGREGATE_MAX_RADIUS_LOGICAL: f64 = 18.0;
pub const LINK_WIDTH_LOGICAL: f64 = 1.5;
pub(crate) const AGGREGATE_MARKER_STROKE_LOGICAL: f64 = 2.0;
pub(crate) const FOLDED_GROUP_RING_OFFSET_LOGICAL: f64 = 3.5;
pub(crate) const FOLDED_GROUP_RING_STROKE_LOGICAL: f64 = 1.2;
pub(crate) const AGGREGATE_INTERNAL_EDGE_OFFSET_LOGICAL: f64 = 4.0;
pub(crate) const AGGREGATE_SELECTED_OUTLINE_OFFSET_LOGICAL: f64 = 5.0;
pub(crate) const AGGREGATE_SELECTED_OUTLINE_STROKE_LOGICAL: f64 = 2.5;
pub(crate) const AGGREGATE_OVERVIEW_MARGIN_LOGICAL: f64 = AGGREGATE_MAX_RADIUS_LOGICAL
    + AGGREGATE_SELECTED_OUTLINE_OFFSET_LOGICAL
    + AGGREGATE_SELECTED_OUTLINE_STROKE_LOGICAL * 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum NodeShape {
    Hexagon,
    RoundedSquare,
    Circle,
    Diamond,
}

pub fn node_shape_for_tier(tier: topo_core::Tier) -> NodeShape {
    match tier {
        topo_core::Tier::Core => NodeShape::Hexagon,
        topo_core::Tier::Aggregation => NodeShape::RoundedSquare,
        topo_core::Tier::Access => NodeShape::Circle,
        topo_core::Tier::Unknown => NodeShape::Diamond,
    }
}

/// Returns the shared unit-radius outline vertices for a node tier.
///
/// The vertices are ordered around the closed polygon and are the canonical
/// geometry used by rasterization and hit-testing.
pub fn node_shape_unit_points(tier: topo_core::Tier) -> &'static [(f64, f64)] {
    crate::geometry::shape_unit_points(tier)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum LinkLineStyle {
    Solid,
    LongDash,
    Dotted,
}

pub fn link_line_style_for_layer(layer: topo_core::Layer) -> LinkLineStyle {
    match layer {
        topo_core::Layer::Physical => LinkLineStyle::Solid,
        topo_core::Layer::L2 => LinkLineStyle::LongDash,
        topo_core::Layer::L3 => LinkLineStyle::Dotted,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Camera {
    pub center_world: Point,
    pub zoom: f64,
}

impl Camera {
    pub fn new(center_world: Point, zoom: f64) -> Result<Self, RenderError> {
        if !center_world.is_finite() {
            return Err(RenderError::NonFiniteCamera);
        }
        if !zoom.is_finite() || zoom <= 0.0 {
            return Err(RenderError::InvalidZoom(zoom));
        }
        Ok(Self { center_world, zoom })
    }

    pub fn fit_all(
        bounds: WorldRect,
        viewport_logical_size: LogicalSize,
        padding_logical: f64,
    ) -> Result<Self, RenderError> {
        if !viewport_logical_size.is_valid() {
            return Err(RenderError::InvalidViewport);
        }
        if !padding_logical.is_finite() || padding_logical < 32.0 {
            return Err(RenderError::InvalidPadding(padding_logical));
        }
        let available_width = viewport_logical_size.width - padding_logical * 2.0;
        let available_height = viewport_logical_size.height - padding_logical * 2.0;
        if available_width <= 0.0 || available_height <= 0.0 {
            return Err(RenderError::InvalidViewport);
        }
        if bounds.is_empty() {
            return Ok(Self {
                center_world: Point::new(0.0, 0.0),
                zoom: 1.0,
            });
        }

        let width = bounds.width();
        let height = bounds.height();
        let zoom_x = if width > f64::EPSILON {
            available_width / width
        } else {
            f64::INFINITY
        };
        let zoom_y = if height > f64::EPSILON {
            available_height / height
        } else {
            f64::INFINITY
        };
        let zoom = zoom_x.min(zoom_y);
        let zoom = if zoom.is_finite() && zoom > 0.0 {
            zoom
        } else {
            1.0
        };
        Ok(Self {
            center_world: bounds.center(),
            zoom,
        })
    }

    pub fn pan(&mut self, delta_world: Point) {
        self.center_world.x += delta_world.x;
        self.center_world.y += delta_world.y;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Viewport {
    pub logical_width: f64,
    pub logical_height: f64,
    pub dpi_scale: f64,
}

impl Viewport {
    pub fn new(
        logical_width: f64,
        logical_height: f64,
        dpi_scale: f64,
    ) -> Result<Self, RenderError> {
        if !logical_width.is_finite()
            || !logical_height.is_finite()
            || logical_width <= 0.0
            || logical_height <= 0.0
        {
            return Err(RenderError::InvalidViewport);
        }
        if !dpi_scale.is_finite() || dpi_scale <= 0.0 {
            return Err(RenderError::InvalidDpi(dpi_scale));
        }
        Ok(Self {
            logical_width,
            logical_height,
            dpi_scale,
        })
    }

    pub fn logical_size(self) -> LogicalSize {
        LogicalSize::new(self.logical_width, self.logical_height)
    }

    pub fn physical_width(self) -> f64 {
        self.logical_width * self.dpi_scale
    }

    pub fn physical_height(self) -> f64 {
        self.logical_height * self.dpi_scale
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectionConfig {
    pub layers: LayerMask,
    pub link_plane: Option<String>,
    pub selected_nodes: Vec<String>,
    pub hovered_node: Option<String>,
    pub selected_links: Vec<String>,
    pub hovered_link: Option<String>,
    pub folded_groups: Vec<String>,
    pub drag_excluded_nodes: Vec<String>,
    pub filter_hash: u64,
    pub view_generation: u64,
    pub projection_sequence: u64,
}

impl Default for ProjectionConfig {
    fn default() -> Self {
        let mut layers = LayerMask::empty();
        layers.insert(topo_core::Layer::Physical);
        layers.insert(topo_core::Layer::L2);
        layers.insert(topo_core::Layer::L3);
        Self {
            layers,
            link_plane: None,
            selected_nodes: Vec::new(),
            hovered_node: None,
            selected_links: Vec::new(),
            hovered_link: None,
            folded_groups: Vec::new(),
            drag_excluded_nodes: Vec::new(),
            filter_hash: 0,
            view_generation: 0,
            projection_sequence: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum DetailLevel {
    Overview,
    Reduced,
    Detailed,
    Inspection,
}

impl DetailLevel {
    pub fn from_zoom(zoom: f64) -> Self {
        if zoom < 0.25 {
            Self::Overview
        } else if zoom < 0.65 {
            Self::Reduced
        } else if zoom < 1.5 {
            Self::Detailed
        } else {
            Self::Inspection
        }
    }
}

/// Returns the logical node radius used by rendering and picking at `zoom`.
///
/// Overview and reduced detail levels keep nodes visible by applying the same
/// minimum radii used by [`Projection::node_radius_logical`].
pub fn node_radius_logical_for_zoom(zoom: f64) -> f64 {
    let scaled = NODE_WORLD_RADIUS * zoom;
    match DetailLevel::from_zoom(zoom) {
        DetailLevel::Overview => scaled.max(4.5),
        DetailLevel::Reduced => scaled.max(5.5),
        DetailLevel::Detailed | DetailLevel::Inspection => scaled,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum SimplificationReason {
    OverviewSpatialAggregation,
    OverviewManualFold,
    ReducedNodeOutline,
    ReducedStraightLinks,
    ReducedParallelMerge,
    DragExclusion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct TileCoord {
    pub x: i32,
    pub y: i32,
}

impl TileCoord {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct TileRegion {
    pub min: TileCoord,
    pub columns: u32,
    pub rows: u32,
}

impl TileRegion {
    pub const fn single(coord: TileCoord) -> Self {
        Self {
            min: coord,
            columns: 1,
            rows: 1,
        }
    }

    pub fn from_tiles(tiles: &[TileCoord]) -> Option<Self> {
        let first = *tiles.first()?;
        let mut min_x = first.x;
        let mut min_y = first.y;
        let mut max_x = first.x;
        let mut max_y = first.y;
        for tile in &tiles[1..] {
            min_x = min_x.min(tile.x);
            min_y = min_y.min(tile.y);
            max_x = max_x.max(tile.x);
            max_y = max_y.max(tile.y);
        }
        Some(Self {
            min: TileCoord::new(min_x, min_y),
            columns: (max_x as i64 - min_x as i64 + 1).try_into().ok()?,
            rows: (max_y as i64 - min_y as i64 + 1).try_into().ok()?,
        })
    }

    pub fn pixel_width(self) -> Option<u32> {
        self.columns.checked_mul(TILE_SIZE_PX)
    }

    pub fn pixel_height(self) -> Option<u32> {
        self.rows.checked_mul(TILE_SIZE_PX)
    }

    pub fn is_valid(self) -> bool {
        self.columns > 0
            && self.rows > 0
            && self
                .columns
                .checked_mul(self.rows)
                .is_some_and(|count| count <= MAX_VISIBLE_TILES as u32)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct TileContentKey {
    pub snapshot_digest: u64,
    pub snapshot_generation: u64,
    pub scene_generation: u64,
    pub tile_position_signature: u64,
    pub tile_layout_signature: u64,
    pub layer_mask: u8,
    pub link_plane_hash: u64,
    pub zoom_bits: u64,
    pub dpi_bits: u64,
    pub detail_level: DetailLevel,
    pub simplification_bits: u32,
    pub style_revision: u64,
    pub folded_groups_hash: u64,
    pub drag_exclusion_hash: u64,
    pub filter_hash: u64,
    pub coord: TileCoord,
}

#[derive(Debug, Clone, Copy)]
struct TileGeometrySignature {
    tile_position_signature: u64,
    tile_layout_signature: u64,
    simplification_bits: u32,
    folded_groups_hash: u64,
    drag_exclusion_hash: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectionStats {
    pub snapshot_digest: u64,
    pub snapshot_generation: u64,
    pub scene_generation: u64,
    pub position_generation: u64,
    pub layout_generation: u64,
    pub view_generation: u64,
    pub projection_sequence: u64,
    pub detail_level: DetailLevel,
    pub simplification_reasons: Vec<SimplificationReason>,
    pub zoom: f64,
    pub dpi_scale: f64,
    pub logical_width: f64,
    pub logical_height: f64,
    pub content_origin_px: [i64; 2],
    pub visible_tiles: usize,
    pub filtered_real_nodes: usize,
    pub filtered_real_links: usize,
    pub visible_real_nodes: usize,
    pub visible_real_links: usize,
    pub visible_representations: usize,
    pub visible_aggregates: usize,
    pub visible_aggregate_members: usize,
    pub visible_aggregate_edges: usize,
    pub visible_draw_links: usize,
    pub aggregate_grid_tier: Option<u8>,
    pub aggregate_grid_world: Option<f64>,
    pub drag_excluded_nodes: usize,
}

#[derive(Debug, Clone)]
pub struct Projection {
    camera: Camera,
    viewport: Viewport,
    config: ProjectionConfig,
    layer_mask: u8,
    link_plane_hash: u64,
    scale: f64,
    origin_content_px: [i64; 2],
    detail_level: DetailLevel,
    visible_tiles: Vec<TileCoord>,
    stats: ProjectionStats,
    node_layer_visible: Vec<bool>,
    link_layer_visible: Vec<bool>,
    selected_node_flags: Vec<bool>,
    hovered_node_index: Option<NodeIndex>,
    selected_link_flags: Vec<bool>,
    hovered_link_index: Option<LinkIndex>,
    excluded_node_flags: Vec<bool>,
    excluded_node_indices: Vec<NodeIndex>,
    simplification_bits: u32,
}

impl Projection {
    pub fn new(
        scene: &Scene,
        camera: Camera,
        viewport: Viewport,
        mut config: ProjectionConfig,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, RenderError> {
        if !camera.center_world.is_finite() {
            return Err(RenderError::NonFiniteCamera);
        }
        if !camera.zoom.is_finite() || camera.zoom <= 0.0 {
            return Err(RenderError::InvalidZoom(camera.zoom));
        }
        if !viewport.dpi_scale.is_finite() || viewport.dpi_scale <= 0.0 {
            return Err(RenderError::InvalidDpi(viewport.dpi_scale));
        }
        if !viewport.logical_width.is_finite()
            || !viewport.logical_height.is_finite()
            || viewport.logical_width <= 0.0
            || viewport.logical_height <= 0.0
        {
            return Err(RenderError::InvalidViewport);
        }
        if cancel() {
            return Err(RenderError::Cancelled);
        }

        normalize_config(&mut config);
        let layer_mask = config.layers.bits() & 0b111;
        config.layers = LayerMask::from_bits(layer_mask);
        let link_plane_hash = link_plane_hash(config.link_plane.as_deref());
        let link_plane = config.link_plane.as_deref();
        let scale = camera.zoom * viewport.dpi_scale;
        if !scale.is_finite() || scale <= 0.0 {
            return Err(RenderError::InvalidZoom(camera.zoom));
        }
        let raw_origin_x =
            camera.center_world.x * scale - viewport.logical_width * viewport.dpi_scale * 0.5;
        let raw_origin_y =
            camera.center_world.y * scale - viewport.logical_height * viewport.dpi_scale * 0.5;
        let origin_content_px = [round_to_i64(raw_origin_x)?, round_to_i64(raw_origin_y)?];
        let visible_tiles = compute_visible_tiles(
            origin_content_px,
            viewport.physical_width(),
            viewport.physical_height(),
        )?;
        let detail_level = DetailLevel::from_zoom(camera.zoom);

        let snapshot = &scene.shared.snapshot;
        let mut node_layer_visible = vec![false; snapshot.nodes.len()];
        let mut filtered_real_nodes = 0usize;
        for (index, node) in snapshot.nodes.iter().enumerate() {
            if index % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let visible = node.layers.bits() & layer_mask != 0;
            node_layer_visible[index] = visible;
            if visible {
                filtered_real_nodes += 1;
            }
        }

        let link_count = snapshot.links.len();
        let mut link_layer_visible = vec![false; link_count];
        let mut filtered_real_links = 0usize;
        for (index, link) in snapshot.links.iter().enumerate() {
            if index % 256 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let edge = &scene.shared.index.link_edges[index];
            let visible = layer_mask & layer_bit(link.layer) != 0
                && node_layer_visible[edge.source_node as usize]
                && node_layer_visible[edge.target_node as usize]
                && link_plane
                    .is_none_or(|plane| link_plane_matches(scene, index as LinkIndex, plane));
            link_layer_visible[index] = visible;
            if visible {
                filtered_real_links += 1;
            }
        }

        let mut selected_node_flags = vec![false; snapshot.nodes.len()];
        for id in &config.selected_nodes {
            if let Some(index) = scene.node_index(id) {
                selected_node_flags[index as usize] = true;
            }
        }
        let hovered_node_index = config
            .hovered_node
            .as_deref()
            .and_then(|id| scene.node_index(id));
        let mut selected_link_flags = vec![false; link_count];
        for id in &config.selected_links {
            if let Some(index) = scene.link_index(id) {
                selected_link_flags[index as usize] = true;
            }
        }
        let hovered_link_index = config
            .hovered_link
            .as_deref()
            .and_then(|id| scene.link_index(id));

        let mut excluded_node_flags = vec![false; snapshot.nodes.len()];
        let mut excluded_node_indices = Vec::new();
        for (offset, id) in config.drag_excluded_nodes.iter().enumerate() {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            if let Some(index) = scene.node_index(id) {
                if !excluded_node_flags[index as usize] {
                    excluded_node_flags[index as usize] = true;
                    excluded_node_indices.push(index);
                }
            }
        }
        excluded_node_indices.sort_unstable();

        let mut simplification_reasons = Vec::new();
        let mut simplification_bits = 0u32;
        match detail_level {
            DetailLevel::Overview => {
                push_simplification(
                    &mut simplification_reasons,
                    &mut simplification_bits,
                    0,
                    SimplificationReason::OverviewSpatialAggregation,
                );
                if !config.folded_groups.is_empty() {
                    push_simplification(
                        &mut simplification_reasons,
                        &mut simplification_bits,
                        1,
                        SimplificationReason::OverviewManualFold,
                    );
                }
            }
            DetailLevel::Reduced => {
                push_simplification(
                    &mut simplification_reasons,
                    &mut simplification_bits,
                    2,
                    SimplificationReason::ReducedNodeOutline,
                );
                push_simplification(
                    &mut simplification_reasons,
                    &mut simplification_bits,
                    3,
                    SimplificationReason::ReducedStraightLinks,
                );
                push_simplification(
                    &mut simplification_reasons,
                    &mut simplification_bits,
                    4,
                    SimplificationReason::ReducedParallelMerge,
                );
            }
            DetailLevel::Detailed | DetailLevel::Inspection => {}
        }
        if !config.drag_excluded_nodes.is_empty() {
            push_simplification(
                &mut simplification_reasons,
                &mut simplification_bits,
                5,
                SimplificationReason::DragExclusion,
            );
        }

        let physical_width = viewport.physical_width();
        let physical_height = viewport.physical_height();
        let viewport_world = content_rect_world(
            origin_content_px[0],
            origin_content_px[1],
            physical_width,
            physical_height,
            scale,
        );

        let visible_real_nodes = count_visible_nodes(
            scene,
            &node_layer_visible,
            viewport_world,
            camera.zoom,
            cancel,
        )?;
        let visible_real_links = count_visible_links(
            scene,
            &link_layer_visible,
            viewport_world,
            camera.zoom,
            cancel,
        )?;

        let (
            visible_representations,
            visible_aggregates,
            visible_aggregate_members,
            visible_aggregate_edges,
            aggregate_grid_tier,
            aggregate_grid_world,
        ) = if detail_level == DetailLevel::Overview {
            let view = scene.aggregate_view_with_plane(
                layer_mask,
                camera.zoom,
                &config.folded_groups,
                &excluded_node_indices,
                config.link_plane.as_deref(),
                cancel,
            )?;
            let marker_margin = AGGREGATE_OVERVIEW_MARGIN_LOGICAL / camera.zoom;
            let representation_rect = viewport_world.expand(marker_margin);
            let representation_candidates =
                view.representation_grid.query_rect(representation_rect);
            let mut visible_representations = 0usize;
            let mut visible_aggregates = 0usize;
            let mut visible_aggregate_members = 0usize;
            for (offset, candidate) in representation_candidates.iter().copied().enumerate() {
                if offset % 256 == 0 && cancel() {
                    return Err(RenderError::Cancelled);
                }
                let Some(representation) = view.representations.get(candidate as usize) else {
                    continue;
                };
                if !representation_rect.contains_point(representation.center_world) {
                    continue;
                }
                visible_representations += 1;
                if representation.is_aggregate() {
                    visible_aggregates += 1;
                    visible_aggregate_members += representation.count();
                }
            }
            let edge_rect = viewport_world.expand(marker_margin + 8.0 / camera.zoom);
            let edge_candidates = view.edge_grid.query_rect(edge_rect);
            let mut visible_aggregate_edges = 0usize;
            for (offset, candidate) in edge_candidates.iter().copied().enumerate() {
                if offset % 256 == 0 && cancel() {
                    return Err(RenderError::Cancelled);
                }
                let Some(edge) = view.aggregate_edges.get(candidate as usize) else {
                    continue;
                };
                if edge.bounds.expand(8.0 / camera.zoom).intersects(edge_rect) {
                    visible_aggregate_edges += 1;
                }
            }
            (
                visible_representations,
                visible_aggregates,
                visible_aggregate_members,
                visible_aggregate_edges,
                Some(view.grid_tier),
                Some(view.grid_cell_world),
            )
        } else {
            (visible_real_nodes, 0, 0, 0, None, None)
        };

        let visible_draw_links = compute_visible_draw_links(
            scene,
            &link_layer_visible,
            &excluded_node_flags,
            viewport_world,
            camera.zoom,
            detail_level,
            cancel,
        )?;

        if cancel() {
            return Err(RenderError::Cancelled);
        }

        let stats = ProjectionStats {
            snapshot_digest: scene.shared.snapshot_digest,
            snapshot_generation: scene.metadata.snapshot_generation,
            scene_generation: scene.metadata.scene_generation,
            position_generation: scene.metadata.position_generation,
            layout_generation: scene.metadata.layout_generation,
            view_generation: config.view_generation,
            projection_sequence: config.projection_sequence,
            detail_level,
            simplification_reasons,
            zoom: camera.zoom,
            dpi_scale: viewport.dpi_scale,
            logical_width: viewport.logical_width,
            logical_height: viewport.logical_height,
            content_origin_px: origin_content_px,
            visible_tiles: visible_tiles.len(),
            filtered_real_nodes,
            filtered_real_links,
            visible_real_nodes,
            visible_real_links,
            visible_representations,
            visible_aggregates,
            visible_aggregate_members,
            visible_aggregate_edges,
            visible_draw_links,
            aggregate_grid_tier,
            aggregate_grid_world,
            drag_excluded_nodes: excluded_node_indices.len(),
        };

        Ok(Self {
            camera,
            viewport,
            config,
            layer_mask,
            link_plane_hash,
            scale,
            origin_content_px,
            detail_level,
            visible_tiles,
            stats,
            node_layer_visible,
            link_layer_visible,
            selected_node_flags,
            hovered_node_index,
            selected_link_flags,
            hovered_link_index,
            excluded_node_flags,
            excluded_node_indices,
            simplification_bits,
        })
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    pub fn config(&self) -> &ProjectionConfig {
        &self.config
    }

    pub fn detail_level(&self) -> DetailLevel {
        self.detail_level
    }

    pub fn visible_tiles(&self) -> &[TileCoord] {
        &self.visible_tiles
    }

    pub fn visible_tile_region(&self) -> Option<TileRegion> {
        TileRegion::from_tiles(&self.visible_tiles)
    }

    pub fn stats(&self) -> ProjectionStats {
        self.stats.clone()
    }

    pub fn aggregate_view(
        &self,
        scene: &Scene,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Option<Arc<AggregateView>>, RenderError> {
        if self.detail_level != DetailLevel::Overview {
            return Ok(None);
        }
        if cancel() {
            return Err(RenderError::Cancelled);
        }
        let view = scene.aggregate_view_with_plane(
            self.layer_mask,
            self.camera.zoom,
            &self.config.folded_groups,
            &self.excluded_node_indices,
            self.config.link_plane.as_deref(),
            cancel,
        )?;
        Ok(Some(view))
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    pub fn content_origin_px(&self) -> [i64; 2] {
        self.origin_content_px
    }

    pub fn content_origin_content_pixel(&self) -> [i64; 2] {
        self.origin_content_px
    }

    pub fn tile_screen_bounds_logical(&self, coord: TileCoord) -> LogicalRect {
        let screen_x_px = coord.x as i64 * i64::from(TILE_SIZE_PX) - self.origin_content_px[0];
        let screen_y_px = coord.y as i64 * i64::from(TILE_SIZE_PX) - self.origin_content_px[1];
        let inv_dpi = 1.0 / self.viewport.dpi_scale;
        LogicalRect::new(
            screen_x_px as f64 * inv_dpi,
            screen_y_px as f64 * inv_dpi,
            f64::from(TILE_SIZE_PX) * inv_dpi,
            f64::from(TILE_SIZE_PX) * inv_dpi,
        )
    }

    pub fn tile_content_bounds_world(&self, coord: TileCoord) -> WorldRect {
        let tile_px = i64::from(TILE_SIZE_PX);
        let x0 = i64::from(coord.x) * tile_px;
        let y0 = i64::from(coord.y) * tile_px;
        WorldRect::new(
            x0 as f64 / self.scale,
            y0 as f64 / self.scale,
            (x0 + tile_px) as f64 / self.scale,
            (y0 + tile_px) as f64 / self.scale,
        )
    }

    pub fn tiles_for_world_rect(&self, rect: WorldRect) -> Vec<TileCoord> {
        if rect.is_empty() || !rect.min_x.is_finite() || !rect.max_x.is_finite() {
            return Vec::new();
        }
        let margin = 12.0 / self.camera.zoom;
        let expanded = rect.expand(margin);
        let min_x = (expanded.min_x * self.scale / f64::from(TILE_SIZE_PX)).floor() as i64;
        let max_x = (expanded.max_x * self.scale / f64::from(TILE_SIZE_PX)).floor() as i64;
        let min_y = (expanded.min_y * self.scale / f64::from(TILE_SIZE_PX)).floor() as i64;
        let max_y = (expanded.max_y * self.scale / f64::from(TILE_SIZE_PX)).floor() as i64;
        let count_x = max_x.saturating_sub(min_x).saturating_add(1).max(0);
        let count_y = max_y.saturating_sub(min_y).saturating_add(1).max(0);
        if count_x == 0
            || count_y == 0
            || count_x.saturating_mul(count_y) > MAX_VISIBLE_TILES as i64
        {
            return Vec::new();
        }
        let mut tiles = Vec::with_capacity((count_x * count_y) as usize);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) {
                    tiles.push(TileCoord::new(x, y));
                }
            }
        }
        tiles
    }

    pub fn world_to_logical(&self, world: Point) -> LogicalPoint {
        LogicalPoint::new(
            (world.x * self.scale - self.origin_content_px[0] as f64) / self.viewport.dpi_scale,
            (world.y * self.scale - self.origin_content_px[1] as f64) / self.viewport.dpi_scale,
        )
    }

    pub fn logical_to_world(&self, logical: LogicalPoint) -> Point {
        Point::new(
            (logical.x * self.viewport.dpi_scale + self.origin_content_px[0] as f64) / self.scale,
            (logical.y * self.viewport.dpi_scale + self.origin_content_px[1] as f64) / self.scale,
        )
    }

    pub fn world_rect_to_logical(&self, rect: WorldRect) -> LogicalRect {
        let min = self.world_to_logical(Point::new(rect.min_x, rect.min_y));
        let max = self.world_to_logical(Point::new(rect.max_x, rect.max_y));
        LogicalRect::new(
            min.x,
            min.y,
            (max.x - min.x).max(0.0),
            (max.y - min.y).max(0.0),
        )
    }

    pub fn tile_key(&self, scene: &Scene, coord: TileCoord) -> TileContentKey {
        self.tile_key_with_cancel(scene, coord, &|| false)
            .expect("non-cancellable tile key construction cannot fail")
    }

    pub fn tile_key_with_cancel(
        &self,
        scene: &Scene,
        coord: TileCoord,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<TileContentKey, RenderError> {
        let signature = self.tile_geometry_signatures(scene, coord, cancel)?;
        Ok(TileContentKey {
            snapshot_digest: scene.shared.snapshot_digest,
            snapshot_generation: scene.metadata.snapshot_generation,
            scene_generation: scene.metadata.scene_generation,
            tile_position_signature: signature.tile_position_signature,
            tile_layout_signature: signature.tile_layout_signature,
            layer_mask: self.layer_mask,
            link_plane_hash: self.link_plane_hash,
            zoom_bits: self.camera.zoom.to_bits(),
            dpi_bits: self.viewport.dpi_scale.to_bits(),
            detail_level: self.detail_level,
            simplification_bits: signature.simplification_bits,
            style_revision: scene.metadata.style_revision,
            folded_groups_hash: signature.folded_groups_hash,
            drag_exclusion_hash: signature.drag_exclusion_hash,
            filter_hash: self.config.filter_hash,
            coord,
        })
    }

    fn tile_geometry_signatures(
        &self,
        scene: &Scene,
        coord: TileCoord,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<TileGeometrySignature, RenderError> {
        if cancel() {
            return Err(RenderError::Cancelled);
        }
        let tile_px = i64::from(TILE_SIZE_PX);
        let tile_x0 = i64::from(coord.x)
            .checked_mul(tile_px)
            .ok_or(RenderError::InvalidCoordinate)?;
        let tile_y0 = i64::from(coord.y)
            .checked_mul(tile_px)
            .ok_or(RenderError::InvalidCoordinate)?;
        let tile_x1 = tile_x0
            .checked_add(tile_px)
            .ok_or(RenderError::InvalidCoordinate)?;
        let tile_y1 = tile_y0
            .checked_add(tile_px)
            .ok_or(RenderError::InvalidCoordinate)?;
        let tile_rect = WorldRect::new(
            tile_x0 as f64 / self.scale,
            tile_y0 as f64 / self.scale,
            tile_x1 as f64 / self.scale,
            tile_y1 as f64 / self.scale,
        );

        if self.detail_level == DetailLevel::Overview {
            self.overview_geometry_signature(scene, tile_rect, cancel)
        } else {
            self.individual_geometry_signature(scene, tile_rect, cancel)
        }
    }

    fn overview_geometry_signature(
        &self,
        scene: &Scene,
        tile_rect: WorldRect,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<TileGeometrySignature, RenderError> {
        let view = self
            .aggregate_view(scene, cancel)?
            .expect("overview projection must provide an aggregate view");
        let antialias_margin = 2.0 / self.scale;
        let representation_query_rect = tile_rect
            .expand(AGGREGATE_OVERVIEW_MARGIN_LOGICAL / self.camera.zoom + antialias_margin);
        let grid_tier = grid_tier_for_zoom(self.camera.zoom);
        let grid_cell_world = grid_cell_world_size(grid_tier);
        let mut node_hash = fnv1a_u64(fnv1a_init(), 0x11);
        let mut link_hash = fnv1a_u64(fnv1a_init(), 0x22);
        let mut relevant_grid_cells = BTreeSet::new();
        let mut relevant_folded_groups = BTreeSet::new();

        let representation_candidates = view
            .representation_grid
            .query_rect(representation_query_rect);
        for (offset, candidate) in representation_candidates.into_iter().enumerate() {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let Some(representation) = view.representations.get(candidate as usize) else {
                continue;
            };
            let margin = self.overview_representation_margin_world(representation);
            if !point_is_within_rect(representation.center_world, tile_rect, margin) {
                continue;
            }
            record_overview_representation_group(
                representation,
                grid_cell_world,
                &mut relevant_grid_cells,
                &mut relevant_folded_groups,
            );
            node_hash = hash_overview_representation(node_hash, scene, representation, cancel)?;
        }

        let edge_query_rect = tile_rect.expand(
            (AGGREGATE_OVERVIEW_MARGIN_LOGICAL + 8.0) / self.camera.zoom + antialias_margin,
        );
        let edge_candidates = view.edge_grid.query_rect(edge_query_rect);
        for (offset, candidate) in edge_candidates.into_iter().enumerate() {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let Some(edge) = view.aggregate_edges.get(candidate as usize) else {
                continue;
            };
            if !self.overview_edge_intersects_tile(&view, edge, tile_rect) {
                continue;
            }
            for key in [edge.source_key.as_str(), edge.target_key.as_str()] {
                if let Some(representation) = view.representation_by_key(key) {
                    record_overview_representation_group(
                        representation,
                        grid_cell_world,
                        &mut relevant_grid_cells,
                        &mut relevant_folded_groups,
                    );
                }
            }
            let radius_logical = self.overview_edge_radius_relevant_to_tile(&view, edge, tile_rect);
            link_hash = hash_overview_edge(link_hash, scene, edge, radius_logical, cancel)?;
        }

        let mut folded_groups = BTreeSet::new();
        for (offset, group_id) in self.config.folded_groups.iter().enumerate() {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            folded_groups.insert(group_id.as_str());
        }
        let mut affected_excluded_nodes = BTreeSet::new();
        for (offset, &node_index) in self.excluded_node_indices.iter().enumerate() {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            if !self
                .node_layer_visible
                .get(node_index as usize)
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            let folded_group = folded_group_for_node(scene, node_index, &folded_groups, cancel)?;
            let candidate_key =
                overview_aggregate_key(scene, node_index, folded_group, grid_tier, grid_cell_world);
            let representation_is_relevant = if let Some(group_id) = folded_group {
                relevant_folded_groups.contains(group_id)
            } else {
                let position = scene.dynamic.positions[node_index as usize];
                let grid_cell = (
                    (position.x / grid_cell_world).floor() as i64,
                    (position.y / grid_cell_world).floor() as i64,
                );
                relevant_grid_cells.contains(&grid_cell)
            };
            let would_draw_as_node = folded_group.is_none()
                && view.representation_by_key(&candidate_key).is_none()
                && point_is_within_rect(
                    scene.dynamic.positions[node_index as usize],
                    tile_rect,
                    self.overview_node_margin_world(),
                );
            if representation_is_relevant || would_draw_as_node {
                affected_excluded_nodes.insert(node_index);
            }
        }

        let folded_groups_hash = hash_string_set(&relevant_folded_groups, cancel)?;
        let drag_exclusion_hash = hash_excluded_nodes(scene, &affected_excluded_nodes, cancel)?;
        let mut simplification_bits = self.simplification_bits
            & !(MANUAL_FOLD_SIMPLIFICATION_BIT | DRAG_EXCLUSION_SIMPLIFICATION_BIT);
        if !relevant_folded_groups.is_empty() {
            simplification_bits |= MANUAL_FOLD_SIMPLIFICATION_BIT;
        }
        if !affected_excluded_nodes.is_empty() {
            simplification_bits |= DRAG_EXCLUSION_SIMPLIFICATION_BIT;
        }
        Ok(TileGeometrySignature {
            tile_position_signature: node_hash,
            tile_layout_signature: link_hash,
            simplification_bits,
            folded_groups_hash,
            drag_exclusion_hash,
        })
    }

    fn individual_geometry_signature(
        &self,
        scene: &Scene,
        tile_rect: WorldRect,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<TileGeometrySignature, RenderError> {
        let mut node_hash = fnv1a_u64(fnv1a_init(), 0x11);
        let mut link_hash = fnv1a_u64(fnv1a_init(), 0x22);
        let mut affected_excluded_nodes = BTreeSet::new();
        let node_margin = self.individual_node_margin_world();
        let node_candidates = scene
            .dynamic
            .node_grid
            .query_rect(tile_rect.expand(node_margin));
        for (offset, candidate) in node_candidates.into_iter().enumerate() {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            if !self
                .node_layer_visible
                .get(candidate as usize)
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            let Some(position) = scene.dynamic.positions.get(candidate as usize).copied() else {
                continue;
            };
            if !point_is_within_rect(position, tile_rect, node_margin) {
                continue;
            }
            if self
                .excluded_node_flags
                .get(candidate as usize)
                .copied()
                .unwrap_or(false)
            {
                affected_excluded_nodes.insert(candidate);
            } else {
                node_hash = hash_node_geometry(node_hash, scene, candidate);
            }
        }

        let link_margin = self.link_paint_margin_world();
        if self.detail_level == DetailLevel::Reduced {
            let query_rect = tile_rect.expand(
                f64::from(RENDER_MARGIN_PX) / self.scale
                    + REDUCED_PARALLEL_QUERY_MARGIN_WORLD
                    + link_margin,
            );
            let candidates = scene.dynamic.link_grid.query_rect(query_rect);
            let mut groups = BTreeMap::<MediumMergeKey, Vec<LinkIndex>>::new();
            for (offset, candidate) in candidates.into_iter().enumerate() {
                if offset % 128 == 0 && cancel() {
                    return Err(RenderError::Cancelled);
                }
                if !self
                    .link_layer_visible
                    .get(candidate as usize)
                    .copied()
                    .unwrap_or(false)
                {
                    continue;
                }
                groups
                    .entry(medium_merge_key(scene, candidate))
                    .or_default()
                    .push(candidate);
            }
            for (offset, (key, mut members)) in groups.into_iter().enumerate() {
                if offset % 128 == 0 && cancel() {
                    return Err(RenderError::Cancelled);
                }
                members.sort_by(|&left, &right| {
                    scene.shared.snapshot.links[left as usize]
                        .id
                        .cmp(&scene.shared.snapshot.links[right as usize].id)
                });
                let Some(raw_points) = reduced_group_points(scene, &members) else {
                    continue;
                };
                let group_rect = tile_rect.expand(link_margin);
                if !polyline_intersects_rect(&raw_points, group_rect) {
                    continue;
                }
                let mut active_members = Vec::with_capacity(members.len());
                for &member in &members {
                    let edge = &scene.shared.index.link_edges[member as usize];
                    let source_excluded = self
                        .excluded_node_flags
                        .get(edge.source_node as usize)
                        .copied()
                        .unwrap_or(false);
                    let target_excluded = self
                        .excluded_node_flags
                        .get(edge.target_node as usize)
                        .copied()
                        .unwrap_or(false);
                    if source_excluded {
                        affected_excluded_nodes.insert(edge.source_node);
                    }
                    if target_excluded {
                        affected_excluded_nodes.insert(edge.target_node);
                    }
                    if !source_excluded && !target_excluded {
                        active_members.push(member);
                    }
                }
                if active_members.is_empty() {
                    continue;
                }
                let Some(active_points) = reduced_group_points(scene, &active_members) else {
                    continue;
                };
                if polyline_intersects_rect(&active_points, group_rect) {
                    link_hash = hash_reduced_group(link_hash, scene, key, &active_members, cancel)?;
                }
            }
        } else {
            let query_rect = tile_rect.expand(link_margin);
            let candidates = scene.dynamic.link_grid.query_rect(query_rect);
            for (offset, candidate) in candidates.into_iter().enumerate() {
                if offset % 128 == 0 && cancel() {
                    return Err(RenderError::Cancelled);
                }
                if !self
                    .link_layer_visible
                    .get(candidate as usize)
                    .copied()
                    .unwrap_or(false)
                {
                    continue;
                }
                let Some(geometry) = scene.dynamic.link_geometries.get(candidate as usize) else {
                    continue;
                };
                if !polyline_intersects_rect(&geometry.points, query_rect) {
                    continue;
                }
                let edge = &scene.shared.index.link_edges[candidate as usize];
                let source_excluded = self
                    .excluded_node_flags
                    .get(edge.source_node as usize)
                    .copied()
                    .unwrap_or(false);
                let target_excluded = self
                    .excluded_node_flags
                    .get(edge.target_node as usize)
                    .copied()
                    .unwrap_or(false);
                if source_excluded || target_excluded {
                    if source_excluded {
                        affected_excluded_nodes.insert(edge.source_node);
                    }
                    if target_excluded {
                        affected_excluded_nodes.insert(edge.target_node);
                    }
                } else {
                    link_hash = hash_link_geometry(link_hash, scene, candidate);
                }
            }
        }

        let drag_exclusion_hash = hash_excluded_nodes(scene, &affected_excluded_nodes, cancel)?;
        let mut simplification_bits = self.simplification_bits
            & !(MANUAL_FOLD_SIMPLIFICATION_BIT | DRAG_EXCLUSION_SIMPLIFICATION_BIT);
        if !affected_excluded_nodes.is_empty() {
            simplification_bits |= DRAG_EXCLUSION_SIMPLIFICATION_BIT;
        }
        Ok(TileGeometrySignature {
            tile_position_signature: node_hash,
            tile_layout_signature: link_hash,
            simplification_bits,
            folded_groups_hash: 0,
            drag_exclusion_hash,
        })
    }

    fn individual_node_margin_world(&self) -> f64 {
        let detail_margin = if self.detail_level == DetailLevel::Inspection {
            4.0
        } else {
            2.0
        };
        (self.node_radius_logical() + detail_margin) / self.camera.zoom + 2.0 / self.scale
    }

    fn overview_node_margin_world(&self) -> f64 {
        (self.node_radius_logical() + 2.0) / self.camera.zoom + 2.0 / self.scale
    }

    fn overview_representation_margin_world(&self, representation: &PrimaryRepresentation) -> f64 {
        let logical_margin = if representation.is_aggregate() {
            aggregate_radius_logical(representation.count())
                + FOLDED_GROUP_RING_OFFSET_LOGICAL
                + FOLDED_GROUP_RING_STROKE_LOGICAL * 0.5
                + 1.0
        } else {
            self.node_radius_logical() + 2.0
        };
        logical_margin / self.camera.zoom + 2.0 / self.scale
    }

    fn overview_edge_intersects_tile(
        &self,
        view: &AggregateView,
        edge: &AggregateEdge,
        tile_rect: WorldRect,
    ) -> bool {
        if edge.internal {
            let Some(source) = view.representation_by_key(&edge.source_key) else {
                return false;
            };
            let margin = (aggregate_radius_logical(source.count())
                + AGGREGATE_INTERNAL_EDGE_OFFSET_LOGICAL
                + LINK_WIDTH_LOGICAL * 0.5)
                / self.camera.zoom
                + 2.0 / self.scale;
            return point_is_within_rect(source.center_world, tile_rect, margin);
        }
        let margin = (LINK_WIDTH_LOGICAL * 0.5 + 8.0) / self.camera.zoom + 2.0 / self.scale;
        if polyline_intersects_rect(
            &[edge.source_center, edge.target_center],
            tile_rect.expand(margin),
        ) {
            return true;
        }
        edge.direction == Direction::Forward
            && self.overview_arrow_intersects_tile(
                edge,
                self.overview_edge_target_radius_logical(view, edge),
                tile_rect,
            )
    }

    fn overview_edge_radius_relevant_to_tile(
        &self,
        view: &AggregateView,
        edge: &AggregateEdge,
        tile_rect: WorldRect,
    ) -> Option<f64> {
        if edge.internal {
            let source = view.representation_by_key(&edge.source_key)?;
            return Some(aggregate_radius_logical(source.count()));
        }
        if edge.direction != Direction::Forward {
            return None;
        }
        let target_radius_logical = self.overview_edge_target_radius_logical(view, edge);
        self.overview_arrow_intersects_tile(edge, target_radius_logical, tile_rect)
            .then_some(target_radius_logical)
    }

    fn overview_edge_target_radius_logical(
        &self,
        view: &AggregateView,
        edge: &AggregateEdge,
    ) -> f64 {
        view.representation_by_key(&edge.target_key)
            .map(|representation| aggregate_radius_logical(representation.count()))
            .unwrap_or(AGGREGATE_MAX_RADIUS_LOGICAL)
    }

    fn overview_arrow_intersects_tile(
        &self,
        edge: &AggregateEdge,
        target_radius_logical: f64,
        tile_rect: WorldRect,
    ) -> bool {
        let dx_px = (edge.target_center.x - edge.source_center.x) * self.scale;
        let dy_px = (edge.target_center.y - edge.source_center.y) * self.scale;
        let length_px = dx_px.hypot(dy_px);
        if length_px <= 1e-3 {
            return false;
        }
        let clearance_px =
            (target_radius_logical + OVERVIEW_ARROW_CLEARANCE_LOGICAL) * self.viewport.dpi_scale;
        if (length_px - clearance_px).powi(2) < 1.0 {
            return false;
        }

        let unit_x = dx_px / length_px;
        let unit_y = dy_px / length_px;
        let clearance_world =
            (target_radius_logical + OVERVIEW_ARROW_CLEARANCE_LOGICAL) / self.camera.zoom;
        let arrow_length_world = OVERVIEW_ARROW_LENGTH_LOGICAL / self.camera.zoom;
        let half_width_world = OVERVIEW_ARROW_HALF_WIDTH_LOGICAL / self.camera.zoom;
        let tip = Point::new(
            edge.target_center.x - unit_x * clearance_world,
            edge.target_center.y - unit_y * clearance_world,
        );
        let base = Point::new(
            tip.x - unit_x * arrow_length_world,
            tip.y - unit_y * arrow_length_world,
        );
        let normal_x = -unit_y;
        let normal_y = unit_x;
        let triangle = [
            tip,
            Point::new(
                base.x + normal_x * half_width_world,
                base.y + normal_y * half_width_world,
            ),
            Point::new(
                base.x - normal_x * half_width_world,
                base.y - normal_y * half_width_world,
            ),
        ];
        triangle_intersects_rect(triangle, tile_rect.expand(2.0 / self.scale))
    }

    fn link_paint_margin_world(&self) -> f64 {
        14.0 / self.camera.zoom + 2.0 / self.scale
    }

    /// Returns whether this projection's filters include the given real node.
    ///
    /// Visibility reflects the projection's layer mask. Temporary drag exclusion
    /// is reported separately by [`Self::node_draw_visible`].
    pub fn node_filter_visible(&self, node: NodeIndex) -> bool {
        self.node_layer_visible
            .get(node as usize)
            .copied()
            .unwrap_or(false)
    }

    /// Returns whether this projection should draw the given real node.
    ///
    /// Visibility reflects the projection's layer mask and drag-excluded node set.
    pub fn node_draw_visible(&self, node: NodeIndex) -> bool {
        self.node_filter_visible(node)
            && !self
                .excluded_node_flags
                .get(node as usize)
                .copied()
                .unwrap_or(false)
    }

    /// Returns whether this projection's filters include the given real link.
    ///
    /// Visibility reflects link and endpoint-node layers and the configured link
    /// plane. Temporary drag exclusion is reported separately by
    /// [`Self::link_draw_visible`].
    pub fn link_filter_visible(&self, link: LinkIndex) -> bool {
        self.link_layer_visible
            .get(link as usize)
            .copied()
            .unwrap_or(false)
    }

    /// Returns whether this projection should draw the given real link.
    ///
    /// Visibility reflects all static link filters plus exclusion of either
    /// endpoint during a drag.
    pub fn link_draw_visible(&self, scene: &Scene, link: LinkIndex) -> bool {
        if !self.link_filter_visible(link) {
            return false;
        }
        let Some(edge) = scene.shared.index.link_edges.get(link as usize) else {
            return false;
        };
        !self
            .excluded_node_flags
            .get(edge.source_node as usize)
            .copied()
            .unwrap_or(true)
            && !self
                .excluded_node_flags
                .get(edge.target_node as usize)
                .copied()
                .unwrap_or(true)
    }

    pub(crate) fn node_selected(&self, node: NodeIndex) -> bool {
        self.selected_node_flags
            .get(node as usize)
            .copied()
            .unwrap_or(false)
    }

    pub(crate) fn node_hovered(&self, node: NodeIndex) -> bool {
        self.hovered_node_index == Some(node)
    }

    pub(crate) fn link_selected(&self, link: LinkIndex) -> bool {
        self.selected_link_flags
            .get(link as usize)
            .copied()
            .unwrap_or(false)
    }

    pub(crate) fn link_hovered(&self, link: LinkIndex) -> bool {
        self.hovered_link_index == Some(link)
    }

    /// Logical node radius used by rasterization and hit-testing.
    pub fn node_radius_logical(&self) -> f64 {
        node_radius_logical_for_zoom(self.camera.zoom)
    }

    pub(crate) fn layer_mask_bits(&self) -> u8 {
        self.layer_mask
    }

    pub(crate) fn excluded_node_indices(&self) -> &[NodeIndex] {
        &self.excluded_node_indices
    }

    pub(crate) fn folded_groups(&self) -> &[String] {
        &self.config.folded_groups
    }
}

fn normalize_config(config: &mut ProjectionConfig) {
    config.selected_nodes.sort();
    config.selected_nodes.dedup();
    config.selected_links.sort();
    config.selected_links.dedup();
    config.folded_groups.sort();
    config.folded_groups.dedup();
    config.drag_excluded_nodes.sort();
    config.drag_excluded_nodes.dedup();
}

fn link_plane_hash(link_plane: Option<&str>) -> u64 {
    match link_plane {
        Some(plane) => {
            let hash = fnv1a_str(fnv1a_u64(fnv1a_init(), 0x61), plane);
            if hash == 0 {
                1
            } else {
                hash
            }
        }
        None => 0,
    }
}

fn round_to_i64(value: f64) -> Result<i64, RenderError> {
    if !value.is_finite() || value.abs() > (i64::MAX as f64) * 0.5 {
        return Err(RenderError::InvalidCoordinate);
    }
    Ok(value.round() as i64)
}

fn compute_visible_tiles(
    origin_content_px: [i64; 2],
    physical_width: f64,
    physical_height: f64,
) -> Result<Vec<TileCoord>, RenderError> {
    let left = origin_content_px[0] as f64;
    let top = origin_content_px[1] as f64;
    let right = left + physical_width;
    let bottom = top + physical_height;
    if !right.is_finite() || !bottom.is_finite() {
        return Err(RenderError::InvalidViewport);
    }
    let tile = f64::from(TILE_SIZE_PX);
    let min_x = (left / tile).floor() as i64;
    let max_x_exclusive = (right / tile).ceil() as i64;
    let min_y = (top / tile).floor() as i64;
    let max_y_exclusive = (bottom / tile).ceil() as i64;
    let columns = max_x_exclusive
        .checked_sub(min_x)
        .ok_or(RenderError::InvalidViewport)?;
    let rows = max_y_exclusive
        .checked_sub(min_y)
        .ok_or(RenderError::InvalidViewport)?;
    if columns <= 0 || rows <= 0 || columns.saturating_mul(rows) > MAX_VISIBLE_TILES as i64 {
        return Err(RenderError::InvalidViewport);
    }
    let mut tiles = Vec::with_capacity((columns * rows) as usize);
    for y in min_y..max_y_exclusive {
        for x in min_x..max_x_exclusive {
            let x = i32::try_from(x).map_err(|_| RenderError::InvalidCoordinate)?;
            let y = i32::try_from(y).map_err(|_| RenderError::InvalidCoordinate)?;
            tiles.push(TileCoord::new(x, y));
        }
    }
    Ok(tiles)
}

fn content_rect_world(
    origin_x_px: i64,
    origin_y_px: i64,
    physical_width: f64,
    physical_height: f64,
    scale: f64,
) -> WorldRect {
    WorldRect::new(
        origin_x_px as f64 / scale,
        origin_y_px as f64 / scale,
        (origin_x_px as f64 + physical_width) / scale,
        (origin_y_px as f64 + physical_height) / scale,
    )
}

fn count_visible_nodes(
    scene: &Scene,
    node_layer_visible: &[bool],
    viewport_world: WorldRect,
    zoom: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<usize, RenderError> {
    let margin = 8.0 / zoom;
    let candidates = scene.dynamic.node_grid.query_rect(viewport_world);
    let mut count = 0usize;
    for (offset, candidate) in candidates.into_iter().enumerate() {
        if offset % 256 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if node_layer_visible
            .get(candidate as usize)
            .copied()
            .unwrap_or(false)
            && scene
                .dynamic
                .node_bounds
                .get(candidate as usize)
                .is_some_and(|bounds| bounds.expand(margin).intersects(viewport_world))
        {
            count += 1;
        }
    }
    Ok(count)
}

fn count_visible_links(
    scene: &Scene,
    link_layer_visible: &[bool],
    viewport_world: WorldRect,
    zoom: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<usize, RenderError> {
    let margin = 8.0 / zoom;
    let expanded_viewport = viewport_world.expand(margin);
    let candidates = scene.dynamic.link_grid.query_rect(viewport_world);
    let mut count = 0usize;
    for (offset, candidate) in candidates.into_iter().enumerate() {
        if offset % 256 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if !link_layer_visible
            .get(candidate as usize)
            .copied()
            .unwrap_or(false)
        {
            continue;
        }
        if scene
            .dynamic
            .link_geometries
            .get(candidate as usize)
            .is_some_and(|geometry| polyline_intersects_rect(&geometry.points, expanded_viewport))
        {
            count += 1;
        }
    }
    Ok(count)
}

fn compute_visible_draw_links(
    scene: &Scene,
    link_layer_visible: &[bool],
    excluded_node_flags: &[bool],
    viewport_world: WorldRect,
    zoom: f64,
    detail_level: DetailLevel,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<usize, RenderError> {
    if detail_level == DetailLevel::Overview {
        return Ok(0);
    }
    let margin = 8.0 / zoom;
    let expanded_viewport = viewport_world.expand(margin);
    let candidates = scene.dynamic.link_grid.query_rect(viewport_world);
    let mut direct = 0usize;
    let mut merged = BTreeSet::new();
    for (offset, candidate) in candidates.into_iter().enumerate() {
        if offset % 256 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if !link_layer_visible
            .get(candidate as usize)
            .copied()
            .unwrap_or(false)
        {
            continue;
        }
        let edge = &scene.shared.index.link_edges[candidate as usize];
        if excluded_node_flags[edge.source_node as usize]
            || excluded_node_flags[edge.target_node as usize]
        {
            continue;
        }
        let Some(geometry) = scene.dynamic.link_geometries.get(candidate as usize) else {
            continue;
        };
        if !polyline_intersects_rect(&geometry.points, expanded_viewport) {
            continue;
        }
        if detail_level == DetailLevel::Reduced {
            merged.insert(medium_merge_key(scene, candidate));
        } else {
            direct += 1;
        }
    }
    Ok(if detail_level == DetailLevel::Reduced {
        merged.len()
    } else {
        direct
    })
}

fn point_is_within_rect(point: Point, rect: WorldRect, margin: f64) -> bool {
    point.x >= rect.min_x - margin
        && point.x <= rect.max_x + margin
        && point.y >= rect.min_y - margin
        && point.y <= rect.max_y + margin
}

fn triangle_intersects_rect(triangle: [Point; 3], rect: WorldRect) -> bool {
    if rect.is_empty() {
        return false;
    }
    if triangle.iter().any(|&point| rect.contains_point(point)) {
        return true;
    }
    let corners = [
        Point::new(rect.min_x, rect.min_y),
        Point::new(rect.max_x, rect.min_y),
        Point::new(rect.min_x, rect.max_y),
        Point::new(rect.max_x, rect.max_y),
    ];
    if corners
        .iter()
        .any(|&corner| point_in_triangle(corner, triangle))
    {
        return true;
    }
    (0..3).any(|index| segment_intersects_rect(triangle[index], triangle[(index + 1) % 3], rect))
}

fn point_in_triangle(point: Point, triangle: [Point; 3]) -> bool {
    let cross = |start: Point, end: Point| {
        (end.x - start.x) * (point.y - start.y) - (end.y - start.y) * (point.x - start.x)
    };
    let edges = [
        cross(triangle[0], triangle[1]),
        cross(triangle[1], triangle[2]),
        cross(triangle[2], triangle[0]),
    ];
    let has_negative = edges.iter().any(|&value| value < 0.0);
    let has_positive = edges.iter().any(|&value| value > 0.0);
    !(has_negative && has_positive)
}

fn folded_group_for_node<'a>(
    scene: &'a Scene,
    node_index: NodeIndex,
    folded_groups: &BTreeSet<&str>,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<&'a str>, RenderError> {
    if folded_groups.is_empty() {
        return Ok(None);
    }
    let mut group_id = scene
        .shared
        .snapshot
        .nodes
        .get(node_index as usize)
        .and_then(|node| node.group_id.as_deref());
    let mut outermost = None;
    let mut depth = 0usize;
    while let Some(current_group_id) = group_id {
        if depth % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if folded_groups.contains(current_group_id) {
            outermost = Some(current_group_id);
        }
        group_id = scene
            .shared
            .index
            .groups_by_id
            .get(current_group_id)
            .and_then(|&group_index| scene.shared.snapshot.groups.get(group_index as usize))
            .and_then(|group| group.parent_id.as_deref());
        depth += 1;
    }
    Ok(outermost)
}

fn overview_aggregate_key(
    scene: &Scene,
    node_index: NodeIndex,
    folded_group: Option<&str>,
    grid_tier: u8,
    grid_cell_world: f64,
) -> String {
    if let Some(group_id) = folded_group {
        return format!("agg:fold:{group_id}");
    }
    let position = scene.dynamic.positions[node_index as usize];
    let x = (position.x / grid_cell_world).floor() as i64;
    let y = (position.y / grid_cell_world).floor() as i64;
    format!("agg:grid:{grid_tier}:{x}:{y}")
}

fn record_overview_representation_group(
    representation: &PrimaryRepresentation,
    grid_cell_world: f64,
    grid_cells: &mut BTreeSet<(i64, i64)>,
    folded_groups: &mut BTreeSet<String>,
) {
    if let Some(group_id) = representation.folded_group_id() {
        folded_groups.insert(group_id.to_owned());
    } else if let Some(grid_key) = representation.grid_key() {
        grid_cells.insert((grid_key.x, grid_key.y));
    } else {
        let position = representation.center_world;
        grid_cells.insert((
            (position.x / grid_cell_world).floor() as i64,
            (position.y / grid_cell_world).floor() as i64,
        ));
    }
}

fn reduced_group_points(scene: &Scene, members: &[LinkIndex]) -> Option<Vec<Point>> {
    let first = *members.first()?;
    let edge = &scene.shared.index.link_edges[first as usize];
    if edge.source_node == edge.target_node || scene.link_has_horizontal_route(first) {
        return Some(scene.dynamic.link_geometries[first as usize].points.clone());
    }
    Some(vec![
        scene.dynamic.positions[edge.source_node as usize],
        scene.dynamic.positions[edge.target_node as usize],
    ])
}

fn hash_f64(mut hash: u64, value: f64) -> u64 {
    hash = fnv1a_u64(hash, value.to_bits());
    hash
}

fn hash_point(mut hash: u64, point: Point) -> u64 {
    hash = hash_f64(hash, point.x);
    hash_f64(hash, point.y)
}

fn hash_rect(mut hash: u64, rect: WorldRect) -> u64 {
    hash = hash_f64(hash, rect.min_x);
    hash = hash_f64(hash, rect.min_y);
    hash = hash_f64(hash, rect.max_x);
    hash_f64(hash, rect.max_y)
}

fn hash_node_geometry(mut hash: u64, scene: &Scene, node_index: NodeIndex) -> u64 {
    hash = fnv1a_u64(hash, u64::from(node_index));
    hash = fnv1a_u64(hash, scene.node_content_version(node_index));
    let position = scene.dynamic.positions[node_index as usize];
    hash_point(hash, position)
}

fn hash_link_geometry(mut hash: u64, scene: &Scene, link_index: LinkIndex) -> u64 {
    let edge = &scene.shared.index.link_edges[link_index as usize];
    let geometry = &scene.dynamic.link_geometries[link_index as usize];
    hash = fnv1a_u64(hash, u64::from(link_index));
    hash = fnv1a_u64(hash, scene.link_content_version(link_index));
    hash = fnv1a_u64(hash, u64::from(edge.source_node));
    hash = fnv1a_u64(hash, u64::from(edge.target_node));
    hash = fnv1a_u64(hash, u64::from(geometry.slot_index));
    hash = fnv1a_u64(hash, u64::from(geometry.slot_count));
    hash = fnv1a_u64(hash, u64::from(geometry.self_loop));
    hash = hash_point(hash, scene.dynamic.positions[edge.source_node as usize]);
    hash = hash_point(hash, scene.dynamic.positions[edge.target_node as usize]);
    hash = hash_rect(hash, geometry.bounds);
    if scene.link_has_horizontal_route(link_index) {
        hash = fnv1a_u64(hash, geometry.points.len() as u64);
        for point in &geometry.points {
            hash = hash_point(hash, *point);
        }
    }
    hash
}

fn hash_reduced_group(
    mut hash: u64,
    scene: &Scene,
    key: MediumMergeKey,
    members: &[LinkIndex],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<u64, RenderError> {
    hash = fnv1a_u64(hash, u64::from(key.source_node));
    hash = fnv1a_u64(hash, u64::from(key.target_node));
    hash = fnv1a_u64(hash, u64::from(key.layer_rank));
    hash = fnv1a_u64(hash, u64::from(key.direction_rank));
    match key.self_loop_link {
        Some(link) => {
            hash = fnv1a_u64(hash, 1);
            hash = fnv1a_u64(hash, u64::from(link));
        }
        None => hash = fnv1a_u64(hash, 0),
    }
    match key.routed_link {
        Some(link) => {
            hash = fnv1a_u64(hash, 1);
            hash = fnv1a_u64(hash, u64::from(link));
        }
        None => hash = fnv1a_u64(hash, 0),
    }
    hash = fnv1a_u64(hash, members.len() as u64);
    for (offset, &member) in members.iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        hash = hash_link_geometry(hash, scene, member);
    }
    Ok(hash)
}

fn hash_overview_representation(
    mut hash: u64,
    scene: &Scene,
    representation: &PrimaryRepresentation,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<u64, RenderError> {
    hash = fnv1a_str(hash, &representation.key);
    hash = fnv1a_u64(hash, u64::from(representation.is_aggregate()));
    if let Some(group_id) = representation.folded_group_id() {
        hash = fnv1a_u64(hash, 1);
        hash = fnv1a_str(hash, group_id);
    } else {
        hash = fnv1a_u64(hash, 0);
    }
    hash = hash_point(hash, representation.center_world);
    hash = hash_rect(hash, representation.world_bounds);
    hash = fnv1a_u64(hash, representation.count() as u64);
    hash = fnv1a_u64(hash, representation.abnormal_count as u64);
    hash = fnv1a_u64(hash, representation.down_count as u64);
    hash = fnv1a_u64(hash, representation.degraded_count as u64);
    hash = fnv1a_u64(hash, representation.unknown_count as u64);
    for (offset, &member) in representation.member_indices.iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        hash = hash_node_geometry(hash, scene, member);
    }
    Ok(hash)
}

fn hash_overview_edge(
    mut hash: u64,
    scene: &Scene,
    edge: &AggregateEdge,
    radius_logical: Option<f64>,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<u64, RenderError> {
    hash = fnv1a_str(hash, &edge.key);
    hash = fnv1a_str(hash, &edge.source_key);
    hash = fnv1a_str(hash, &edge.target_key);
    hash = hash_point(hash, edge.source_center);
    hash = hash_point(hash, edge.target_center);
    hash = hash_rect(hash, edge.bounds);
    hash = fnv1a_u64(hash, u64::from(layer_rank(edge.layer)));
    hash = fnv1a_u64(hash, u64::from(direction_rank(edge.direction)));
    hash = fnv1a_u64(hash, u64::from(edge.internal));
    hash = fnv1a_u64(hash, u64::from(radius_logical.is_some()));
    if let Some(radius_logical) = radius_logical {
        hash = hash_f64(hash, radius_logical);
    }
    hash = fnv1a_u64(hash, edge.total_count as u64);
    hash = fnv1a_u64(hash, edge.status_counts.up as u64);
    hash = fnv1a_u64(hash, edge.status_counts.down as u64);
    hash = fnv1a_u64(hash, edge.status_counts.degraded as u64);
    hash = fnv1a_u64(hash, edge.status_counts.unknown as u64);
    for (offset, &member) in edge.member_link_indices.iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        hash = fnv1a_u64(hash, u64::from(member));
        hash = fnv1a_u64(hash, scene.link_content_version(member));
    }
    Ok(hash)
}

fn hash_string_set(
    values: &BTreeSet<String>,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<u64, RenderError> {
    if values.is_empty() {
        return Ok(0);
    }
    let mut hash = fnv1a_u64(fnv1a_init(), 0x44);
    hash = fnv1a_u64(hash, values.len() as u64);
    for (offset, value) in values.iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        hash = fnv1a_str(hash, value);
    }
    Ok(hash)
}

fn hash_excluded_nodes(
    scene: &Scene,
    nodes: &BTreeSet<NodeIndex>,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<u64, RenderError> {
    if nodes.is_empty() {
        return Ok(0);
    }
    let mut hash = fnv1a_u64(fnv1a_init(), 0x33);
    hash = fnv1a_u64(hash, nodes.len() as u64);
    for (offset, &node_index) in nodes.iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        hash = fnv1a_u64(hash, u64::from(node_index));
        hash = fnv1a_str(hash, &scene.shared.snapshot.nodes[node_index as usize].id);
    }
    Ok(hash)
}

fn push_simplification(
    reasons: &mut Vec<SimplificationReason>,
    bits: &mut u32,
    bit: u32,
    reason: SimplificationReason,
) {
    reasons.push(reason);
    *bits |= 1u32 << bit;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct MediumMergeKey {
    pub source_node: NodeIndex,
    pub target_node: NodeIndex,
    pub layer_rank: u8,
    pub direction_rank: u8,
    pub self_loop_link: Option<LinkIndex>,
    pub routed_link: Option<LinkIndex>,
}

pub(crate) fn medium_merge_key(scene: &Scene, link: LinkIndex) -> MediumMergeKey {
    let edge = &scene.shared.index.link_edges[link as usize];
    let snapshot_link = &scene.shared.snapshot.links[link as usize];
    let (source_node, target_node) = if snapshot_link.direction == topo_core::Direction::Both {
        (
            edge.source_node.min(edge.target_node),
            edge.source_node.max(edge.target_node),
        )
    } else {
        (edge.source_node, edge.target_node)
    };
    MediumMergeKey {
        source_node,
        target_node,
        layer_rank: layer_rank(snapshot_link.layer),
        direction_rank: direction_rank(snapshot_link.direction),
        self_loop_link: (edge.source_node == edge.target_node).then_some(link),
        routed_link: scene.link_has_horizontal_route(link).then_some(link),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn folded_group_hash_respects_cancellation() {
        let values: BTreeSet<String> = (0..320).map(|index| format!("group-{index:03}")).collect();
        let calls = AtomicUsize::new(0);
        let cancel = || calls.fetch_add(1, Ordering::Relaxed) >= 2;

        assert_eq!(
            hash_string_set(&values, &cancel).unwrap_err(),
            RenderError::Cancelled
        );
        assert!(calls.load(Ordering::Relaxed) >= 3);
    }
}
