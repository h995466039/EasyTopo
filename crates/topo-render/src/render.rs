use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::Serialize;
use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap};
use topo_core::{Direction, Layer, LinkIndex, NodeIndex, Point, PortIndex, Status, Tier};

use crate::aggregate::{AggregateEdge, AggregateView, PrimaryKind, PrimaryRepresentation};
use crate::camera::{
    medium_merge_key, DetailLevel, Projection, TileCoord, TileRegion,
    AGGREGATE_INTERNAL_EDGE_OFFSET_LOGICAL, AGGREGATE_MARKER_STROKE_LOGICAL,
    AGGREGATE_MAX_RADIUS_LOGICAL, AGGREGATE_OVERVIEW_MARGIN_LOGICAL,
    AGGREGATE_SELECTED_OUTLINE_OFFSET_LOGICAL, AGGREGATE_SELECTED_OUTLINE_STROKE_LOGICAL,
    FOLDED_GROUP_RING_OFFSET_LOGICAL, FOLDED_GROUP_RING_STROKE_LOGICAL, LINK_WIDTH_LOGICAL,
};
use crate::error::RenderError;
use crate::geometry::{
    polyline_intersects_rect, shape_radius_at_angle, shape_unit_points, WorldRect, TILE_PADDING_PX,
    TILE_SIZE_PX,
};
use crate::scene::{layer_rank, Scene};

pub const TILE_SIZE: u32 = TILE_SIZE_PX;
pub const TILE_PADDING: u32 = TILE_PADDING_PX;
pub const TILE_BYTES: usize = (TILE_SIZE * TILE_SIZE * 4) as usize;
pub const DEFAULT_TILE_CACHE_LIMIT_BYTES: usize = 96 * 1024 * 1024;

const BACKGROUND_RGBA: (u8, u8, u8, u8) = (244, 246, 248, 255);
const INK_RGBA: (u8, u8, u8, u8) = (23, 35, 51, 255);
const SELECTED_RGBA: (u8, u8, u8, u8) = (19, 93, 193, 255);
const HOVERED_RGBA: (u8, u8, u8, u8) = (47, 122, 214, 220);
const PARALLEL_QUERY_MARGIN_WORLD: f64 = 128.0;
const GLOBAL_PATH_QUANTUM: f64 = 64.0;
const STROKE_CHUNK_PX: f64 = 16.0;
const PATH_CULL_MARGIN_PX: f64 = 8.0;
const STROKE_CIRCLE_SEGMENTS: usize = 16;
const MAX_EXACT_STROKE_CHUNKS: f64 = 9_007_199_254_740_992.0;
const MAX_RELATIVE_STROKE_CHUNKS: usize = 1_048_576;
const MAX_EXACT_DASH_STEPS: f64 = 4_503_599_627_370_496.0;
const MAX_RELATIVE_DASH_ITERATIONS: usize = 2_097_152;
const RENDER_GUARD_PX: u32 = 40;
pub(crate) const RENDER_MARGIN_PX: u32 = TILE_PADDING + RENDER_GUARD_PX;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedTile {
    pub coord: TileCoord,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RenderedTile {
    pub fn new(coord: TileCoord, rgba: Vec<u8>) -> Result<Self, RenderError> {
        if rgba.len() != TILE_BYTES {
            return Err(RenderError::AllocationFailed {
                width: TILE_SIZE,
                height: TILE_SIZE,
            });
        }
        Ok(Self {
            coord,
            width: TILE_SIZE,
            height: TILE_SIZE,
            rgba,
        })
    }

    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }

    pub fn alpha_all_opaque(&self) -> bool {
        self.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedImage {
    pub origin_tile: TileCoord,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RenderedImage {
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }

    pub fn alpha_all_opaque(&self) -> bool {
        self.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RasterStats {
    pub tiles: usize,
    pub queried_nodes: usize,
    pub queried_links: usize,
    pub queried_representations: usize,
    pub queried_aggregate_edges: usize,
    pub culled_nodes: usize,
    pub culled_links: usize,
    pub drawn_nodes: usize,
    pub drawn_links: usize,
    pub drawn_aggregates: usize,
    pub drawn_aggregate_edges: usize,
}

impl RasterStats {
    pub fn merge_from(&mut self, other: &Self) {
        self.tiles += other.tiles;
        self.queried_nodes += other.queried_nodes;
        self.queried_links += other.queried_links;
        self.queried_representations += other.queried_representations;
        self.queried_aggregate_edges += other.queried_aggregate_edges;
        self.culled_nodes += other.culled_nodes;
        self.culled_links += other.culled_links;
        self.drawn_nodes += other.drawn_nodes;
        self.drawn_links += other.drawn_links;
        self.drawn_aggregates += other.drawn_aggregates;
        self.drawn_aggregate_edges += other.drawn_aggregate_edges;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileRasterOutput {
    pub tile: RenderedTile,
    pub stats: RasterStats,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullRasterOutput {
    pub image: RenderedImage,
    pub stats: RasterStats,
}

pub fn rasterize_tile(
    scene: &Scene,
    projection: &Projection,
    coord: TileCoord,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<RenderedTile, RenderError> {
    Ok(rasterize_tile_with_stats(scene, projection, coord, cancel)?.tile)
}

pub fn rasterize_tile_with_stats(
    scene: &Scene,
    projection: &Projection,
    coord: TileCoord,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<TileRasterOutput, RenderError> {
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    let width = TILE_SIZE + RENDER_MARGIN_PX * 2;
    let height = TILE_SIZE + RENDER_MARGIN_PX * 2;
    let [origin_x, origin_y] = tile_origin_with_margin(coord, RENDER_MARGIN_PX)?;
    let (padded, mut stats) =
        render_content_region(scene, projection, origin_x, origin_y, width, height, cancel)?;
    stats.tiles = 1;
    let rgba = crop_rgba(
        &padded,
        width,
        RENDER_MARGIN_PX,
        RENDER_MARGIN_PX,
        TILE_SIZE,
        TILE_SIZE,
    );
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    Ok(TileRasterOutput {
        tile: RenderedTile {
            coord,
            width: TILE_SIZE,
            height: TILE_SIZE,
            rgba,
        },
        stats,
    })
}

pub fn rasterize_full(
    scene: &Scene,
    projection: &Projection,
    region: TileRegion,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<RenderedImage, RenderError> {
    Ok(rasterize_full_with_stats(scene, projection, region, cancel)?.image)
}

pub fn rasterize_full_with_stats(
    scene: &Scene,
    projection: &Projection,
    region: TileRegion,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<FullRasterOutput, RenderError> {
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    if !region.is_valid() {
        return Err(RenderError::InvalidTileRegion);
    }
    let width = region.pixel_width().ok_or(RenderError::InvalidTileRegion)?;
    let height = region
        .pixel_height()
        .ok_or(RenderError::InvalidTileRegion)?;
    let region_x = i64::from(region.min.x)
        .checked_mul(i64::from(TILE_SIZE))
        .ok_or(RenderError::InvalidCoordinate)?;
    let region_y = i64::from(region.min.y)
        .checked_mul(i64::from(TILE_SIZE))
        .ok_or(RenderError::InvalidCoordinate)?;
    let padded_width = width
        .checked_add(RENDER_MARGIN_PX * 2)
        .ok_or(RenderError::AllocationFailed { width, height })?;
    let padded_height = height
        .checked_add(RENDER_MARGIN_PX * 2)
        .ok_or(RenderError::AllocationFailed { width, height })?;
    let padded_origin_x = region_x
        .checked_sub(i64::from(RENDER_MARGIN_PX))
        .ok_or(RenderError::InvalidCoordinate)?;
    let padded_origin_y = region_y
        .checked_sub(i64::from(RENDER_MARGIN_PX))
        .ok_or(RenderError::InvalidCoordinate)?;
    let (padded, mut stats) = render_content_region(
        scene,
        projection,
        padded_origin_x,
        padded_origin_y,
        padded_width,
        padded_height,
        cancel,
    )?;
    stats.tiles = 1;
    let rgba = crop_rgba(
        &padded,
        padded_width,
        RENDER_MARGIN_PX,
        RENDER_MARGIN_PX,
        width,
        height,
    );
    Ok(FullRasterOutput {
        image: RenderedImage {
            origin_tile: region.min,
            width,
            height,
            rgba,
        },
        stats,
    })
}

pub fn rasterize_overlay(
    scene: &Scene,
    projection: &Projection,
    region: TileRegion,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<RenderedImage, RenderError> {
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    if !region.is_valid() {
        return Err(RenderError::InvalidTileRegion);
    }
    let width = region.pixel_width().ok_or(RenderError::InvalidTileRegion)?;
    let height = region
        .pixel_height()
        .ok_or(RenderError::InvalidTileRegion)?;
    let padded_width = width
        .checked_add(RENDER_MARGIN_PX * 2)
        .ok_or(RenderError::AllocationFailed { width, height })?;
    let padded_height = height
        .checked_add(RENDER_MARGIN_PX * 2)
        .ok_or(RenderError::AllocationFailed { width, height })?;
    let [padded_origin_x, padded_origin_y] = tile_origin_with_margin(region.min, RENDER_MARGIN_PX)?;
    let padded = render_overlay_region(
        scene,
        projection,
        padded_origin_x,
        padded_origin_y,
        padded_width,
        padded_height,
        cancel,
    )?;
    let rgba = crop_rgba(
        &padded,
        padded_width,
        RENDER_MARGIN_PX,
        RENDER_MARGIN_PX,
        width,
        height,
    );
    Ok(RenderedImage {
        origin_tile: region.min,
        width,
        height,
        rgba,
    })
}

fn tile_origin_with_margin(coord: TileCoord, margin: u32) -> Result<[i64; 2], RenderError> {
    let tile = i64::from(TILE_SIZE);
    let origin_x = i64::from(coord.x)
        .checked_mul(tile)
        .and_then(|value| value.checked_sub(i64::from(margin)))
        .ok_or(RenderError::InvalidCoordinate)?;
    let origin_y = i64::from(coord.y)
        .checked_mul(tile)
        .and_then(|value| value.checked_sub(i64::from(margin)))
        .ok_or(RenderError::InvalidCoordinate)?;
    Ok([origin_x, origin_y])
}

fn render_content_region(
    scene: &Scene,
    projection: &Projection,
    origin_x: i64,
    origin_y: i64,
    width: u32,
    height: u32,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(Vec<u8>, RasterStats), RenderError> {
    if width == 0 || height == 0 {
        return Err(RenderError::InvalidTileRegion);
    }
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    let mut pixmap =
        Pixmap::new(width, height).ok_or(RenderError::AllocationFailed { width, height })?;
    pixmap.fill(Color::from_rgba8(
        BACKGROUND_RGBA.0,
        BACKGROUND_RGBA.1,
        BACKGROUND_RGBA.2,
        BACKGROUND_RGBA.3,
    ));

    let scale = projection.scale();
    let content_world = WorldRect::new(
        origin_x as f64 / scale,
        origin_y as f64 / scale,
        (origin_x as f64 + f64::from(width)) / scale,
        (origin_y as f64 + f64::from(height)) / scale,
    );
    let context = CanvasContext {
        scene,
        projection,
        content_origin_px: [origin_x, origin_y],
        canvas_width: width,
        canvas_height: height,
        content_world,
    };

    let mut stats = RasterStats::default();
    if projection.detail_level() == DetailLevel::Overview {
        draw_overview(&mut pixmap, &context, &mut stats, cancel)?;
    } else {
        draw_individual(&mut pixmap, &context, &mut stats, cancel)?;
    }
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    let data = pixmap.take();
    debug_assert_eq!(data.len(), (width as usize) * (height as usize) * 4);
    Ok((data, stats))
}

fn render_overlay_region(
    scene: &Scene,
    projection: &Projection,
    origin_x: i64,
    origin_y: i64,
    width: u32,
    height: u32,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<u8>, RenderError> {
    if width == 0 || height == 0 {
        return Err(RenderError::InvalidTileRegion);
    }
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    let mut pixmap =
        Pixmap::new(width, height).ok_or(RenderError::AllocationFailed { width, height })?;
    let scale = projection.scale();
    let content_world = WorldRect::new(
        origin_x as f64 / scale,
        origin_y as f64 / scale,
        (origin_x as f64 + f64::from(width)) / scale,
        (origin_y as f64 + f64::from(height)) / scale,
    );
    let context = CanvasContext {
        scene,
        projection,
        content_origin_px: [origin_x, origin_y],
        canvas_width: width,
        canvas_height: height,
        content_world,
    };

    let mut stats = RasterStats::default();
    if projection.detail_level() == DetailLevel::Overview {
        draw_overview_overlay(&mut pixmap, &context, &mut stats, cancel)?;
    } else {
        draw_individual_overlay(&mut pixmap, &context, &mut stats, cancel)?;
    }
    if cancel() {
        return Err(RenderError::Cancelled);
    }

    let mut rgba = pixmap.take();
    for bytes in rgba.as_chunks_mut::<4>().0 {
        let color =
            tiny_skia::PremultipliedColorU8::from_rgba(bytes[0], bytes[1], bytes[2], bytes[3])
                .expect("tiny-skia pixmap pixels are premultiplied")
                .demultiply();
        bytes.copy_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    Ok(rgba)
}

#[derive(Clone, Copy)]
struct CanvasContext<'a> {
    scene: &'a Scene,
    projection: &'a Projection,
    content_origin_px: [i64; 2],
    canvas_width: u32,
    canvas_height: u32,
    content_world: WorldRect,
}

type GlobalPoint = (f64, f64);

#[derive(Debug, Clone, Copy)]
struct GlobalRect {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl GlobalRect {
    fn from_canvas(context: &CanvasContext<'_>) -> Self {
        Self {
            min_x: context.content_origin_px[0] as f64,
            min_y: context.content_origin_px[1] as f64,
            max_x: context.content_origin_px[0] as f64 + f64::from(context.canvas_width),
            max_y: context.content_origin_px[1] as f64 + f64::from(context.canvas_height),
        }
    }

    fn from_output(context: &CanvasContext<'_>) -> Self {
        let margin = f64::from(RENDER_MARGIN_PX);
        Self {
            min_x: context.content_origin_px[0] as f64 + margin,
            min_y: context.content_origin_px[1] as f64 + margin,
            max_x: context.content_origin_px[0] as f64 + f64::from(context.canvas_width) - margin,
            max_y: context.content_origin_px[1] as f64 + f64::from(context.canvas_height) - margin,
        }
    }

    fn expand(self, margin: f64) -> Self {
        Self {
            min_x: self.min_x - margin,
            min_y: self.min_y - margin,
            max_x: self.max_x + margin,
            max_y: self.max_y + margin,
        }
    }

    fn contains_point(self, point: GlobalPoint) -> bool {
        point.0 >= self.min_x
            && point.0 <= self.max_x
            && point.1 >= self.min_y
            && point.1 <= self.max_y
    }

    fn intersects_segment_bounds(self, start: GlobalPoint, end: GlobalPoint, margin: f64) -> bool {
        start.0.min(end.0) - margin <= self.max_x
            && start.0.max(end.0) + margin >= self.min_x
            && start.1.min(end.1) - margin <= self.max_y
            && start.1.max(end.1) + margin >= self.min_y
    }

    fn intersects_bounds(self, min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> bool {
        max_x >= self.min_x && min_x <= self.max_x && max_y >= self.min_y && min_y <= self.max_y
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StrokeCap {
    Butt,
    Round,
}

#[derive(Clone, Copy)]
struct StrokeStyle {
    closed: bool,
    width_px: f64,
    cap: StrokeCap,
    color: (u8, u8, u8, u8),
}

impl StrokeStyle {
    fn new(closed: bool, width_px: f64, cap: StrokeCap, color: (u8, u8, u8, u8)) -> Self {
        Self {
            closed,
            width_px,
            cap,
            color,
        }
    }
}

impl CanvasContext<'_> {
    fn global_point(self, world: Point) -> GlobalPoint {
        let scale = self.projection.scale();
        (world.x * scale, world.y * scale)
    }

    fn logical_to_global(self, logical: crate::geometry::LogicalPoint) -> GlobalPoint {
        let dpi = self.projection.viewport().dpi_scale;
        let origin = self.projection.content_origin_px();
        (
            logical.x * dpi + origin[0] as f64,
            logical.y * dpi + origin[1] as f64,
        )
    }

    fn local_from_global(self, point: GlobalPoint) -> (f32, f32) {
        let x = quantize_global(point.0) - self.content_origin_px[0] as f64;
        let y = quantize_global(point.1) - self.content_origin_px[1] as f64;
        (x as f32, y as f32)
    }

    fn global_canvas_rect(self) -> GlobalRect {
        GlobalRect::from_canvas(&self)
    }

    fn output_global_rect(self) -> GlobalRect {
        GlobalRect::from_output(&self)
    }

    fn point_visible_global(self, point: GlobalPoint, radius_px: f64) -> bool {
        self.global_canvas_rect()
            .expand(radius_px + PATH_CULL_MARGIN_PX)
            .contains_point(point)
    }
}

fn quantize_global(value: f64) -> f64 {
    (value * GLOBAL_PATH_QUANTUM).round() / GLOBAL_PATH_QUANTUM
}

fn draw_overview(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    let view = context
        .projection
        .aggregate_view(context.scene, cancel)?
        .expect("overview projection must provide an aggregate view");
    let visible_representations =
        collect_visible_overview_representations(context, &view, stats, cancel)?;
    let visible_edges = collect_visible_overview_edges(context, &view, stats, cancel)?;
    for (offset, edge_index) in visible_edges.into_iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let edge = &view.aggregate_edges[edge_index];
        draw_aggregate_edge(pixmap, context, &view, edge, cancel)?;
        stats.drawn_aggregate_edges += 1;
        stats.drawn_links += 1;
    }

    for (offset, representation_index) in visible_representations.into_iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let representation = &view.representations[representation_index];
        if representation.is_aggregate() {
            draw_aggregate_marker(pixmap, context, representation, cancel)?;
            stats.drawn_aggregates += 1;
        } else if let PrimaryKind::Node { node_index } = representation.kind {
            draw_node(pixmap, context, node_index, DetailLevel::Overview, cancel)?;
            stats.drawn_nodes += 1;
        }
    }
    Ok(())
}

fn draw_overview_overlay(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let view = context
        .projection
        .aggregate_view(context.scene, cancel)?
        .expect("overview projection must provide an aggregate view");
    let mut query_stats = RasterStats::default();
    let visible_representations =
        collect_visible_overview_representations(context, &view, &mut query_stats, cancel)?;
    let visible_edges = collect_visible_overview_edges(context, &view, &mut query_stats, cancel)?;

    for (offset, edge_index) in visible_edges.into_iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let edge = &view.aggregate_edges[edge_index];
        if !edge.member_link_indices.iter().any(|link| {
            context.projection.link_selected(*link) || context.projection.link_hovered(*link)
        }) {
            continue;
        }
        draw_aggregate_edge_overlay(pixmap, context, &view, edge, cancel)?;
        stats.drawn_aggregate_edges += 1;
        stats.drawn_links += 1;
    }

    for (offset, representation_index) in visible_representations.into_iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let representation = &view.representations[representation_index];
        let selected = representation
            .member_indices
            .iter()
            .any(|node| context.projection.node_selected(*node));
        let hovered = representation
            .member_indices
            .iter()
            .any(|node| context.projection.node_hovered(*node));
        if selected || hovered {
            draw_representation_overlay(pixmap, context, representation, selected, cancel)?;
            stats.drawn_nodes += 1;
        }
    }
    Ok(())
}

fn draw_individual(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let detail = context.projection.detail_level();
    if detail == DetailLevel::Reduced {
        draw_reduced_links(pixmap, context, stats, cancel)?;
    } else {
        draw_exact_links(pixmap, context, stats, cancel)?;
    }
    let nodes = collect_nodes(context, stats, cancel)?;
    for (offset, &node_index) in nodes.iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        draw_node(pixmap, context, node_index, detail, cancel)?;
        stats.drawn_nodes += 1;
    }
    if detail == DetailLevel::Inspection {
        for &node_index in &nodes {
            draw_ports(pixmap, context, node_index, cancel)?;
        }
    }
    Ok(())
}

fn draw_individual_overlay(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let detail = context.projection.detail_level();
    if detail == DetailLevel::Reduced {
        draw_reduced_overlay(pixmap, context, stats, cancel)?;
    } else {
        draw_exact_overlay(pixmap, context, stats, cancel)?;
    }
    let mut query_stats = RasterStats::default();
    let nodes = collect_nodes(context, &mut query_stats, cancel)?;
    for (offset, &node_index) in nodes.iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let selected = context.projection.node_selected(node_index);
        let hovered = context.projection.node_hovered(node_index);
        if selected || hovered {
            draw_node_outline(pixmap, context, node_index, selected, cancel)?;
            stats.drawn_nodes += 1;
        }
    }
    Ok(())
}

fn collect_visible_overview_representations(
    context: &CanvasContext<'_>,
    view: &AggregateView,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<usize>, RenderError> {
    let marker_margin = AGGREGATE_OVERVIEW_MARGIN_LOGICAL / context.projection.camera().zoom;
    let query_rect = context.content_world.expand(marker_margin);
    let representation_candidates = view.representation_grid.query_rect(query_rect);
    stats.queried_representations += representation_candidates.len();
    stats.queried_nodes += representation_candidates.len();
    let mut visible_representations = Vec::with_capacity(representation_candidates.len());
    for (offset, candidate) in representation_candidates.into_iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let Some(representation) = view.representations.get(candidate as usize) else {
            continue;
        };
        let center = context.global_point(representation.center_world);
        let radius_px = representation_radius_px(representation, context.projection) + 8.0;
        if !context.point_visible_global(center, radius_px) {
            continue;
        }
        visible_representations.push(candidate as usize);
    }
    visible_representations.sort_by(|&left, &right| {
        view.representations[left]
            .key
            .cmp(&view.representations[right].key)
    });
    Ok(visible_representations)
}

fn collect_visible_overview_edges(
    context: &CanvasContext<'_>,
    view: &AggregateView,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<usize>, RenderError> {
    let marker_margin = AGGREGATE_OVERVIEW_MARGIN_LOGICAL / context.projection.camera().zoom;
    let edge_query = context
        .content_world
        .expand(marker_margin + 8.0 / context.projection.camera().zoom);
    let edge_candidates = view.edge_grid.query_rect(edge_query);
    stats.queried_aggregate_edges += edge_candidates.len();
    let mut visible_edges = Vec::with_capacity(edge_candidates.len());
    for (offset, candidate) in edge_candidates.into_iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let Some(edge) = view.aggregate_edges.get(candidate as usize) else {
            continue;
        };
        if !aggregate_edge_visible(context, view, edge) {
            continue;
        }
        visible_edges.push(candidate as usize);
    }
    visible_edges.sort_by(|&left, &right| {
        view.aggregate_edges[left]
            .key
            .cmp(&view.aggregate_edges[right].key)
    });
    Ok(visible_edges)
}

fn collect_nodes(
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<NodeIndex>, RenderError> {
    let candidates = context
        .scene
        .dynamic
        .node_grid
        .query_rect(context.content_world);
    stats.queried_nodes += candidates.len();
    let margin = 10.0 / context.projection.camera().zoom;
    let mut nodes = Vec::with_capacity(candidates.len());
    for (offset, candidate) in candidates.into_iter().enumerate() {
        if offset % 256 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if !context.projection.node_draw_visible(candidate) {
            continue;
        }
        let Some(bounds) = context.scene.dynamic.node_bounds.get(candidate as usize) else {
            continue;
        };
        if !bounds.expand(margin).intersects(context.content_world) {
            stats.culled_nodes += 1;
            continue;
        }
        nodes.push(candidate);
    }
    nodes.sort_by(|&left, &right| {
        context.scene.shared.snapshot.nodes[left as usize]
            .id
            .cmp(&context.scene.shared.snapshot.nodes[right as usize].id)
    });
    Ok(nodes)
}

fn collect_links(
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
    query_margin_world: f64,
) -> Result<Vec<LinkIndex>, RenderError> {
    let query_rect = context.content_world.expand(query_margin_world);
    let candidates = context.scene.dynamic.link_grid.query_rect(query_rect);
    stats.queried_links += candidates.len();
    let geometry_margin = 14.0 / context.projection.camera().zoom;
    let mut links = Vec::with_capacity(candidates.len());
    for (offset, candidate) in candidates.into_iter().enumerate() {
        if offset % 256 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if !context
            .projection
            .link_draw_visible(context.scene, candidate)
        {
            continue;
        }
        let Some(geometry) = context
            .scene
            .dynamic
            .link_geometries
            .get(candidate as usize)
        else {
            continue;
        };
        if !polyline_intersects_rect(
            &geometry.points,
            context.content_world.expand(geometry_margin),
        ) {
            stats.culled_links += 1;
            continue;
        }
        links.push(candidate);
    }
    links.sort_by(|&left, &right| {
        let left_link = &context.scene.shared.snapshot.links[left as usize];
        let right_link = &context.scene.shared.snapshot.links[right as usize];
        (layer_rank(left_link.layer), left_link.id.as_str())
            .cmp(&(layer_rank(right_link.layer), right_link.id.as_str()))
    });
    Ok(links)
}

fn draw_exact_links(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let links = collect_links(context, stats, cancel, 0.0)?;
    for (offset, &link_index) in links.iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let link = &context.scene.shared.snapshot.links[link_index as usize];
        let geometry = &context.scene.dynamic.link_geometries[link_index as usize];
        let points = global_points_from_world(context, &geometry.points, cancel)?;
        let color = status_color(link.status);
        let dpi = context.projection.viewport().dpi_scale;
        draw_global_polyline(
            pixmap,
            context,
            &points,
            PolylineStyle::new(color, link.layer, LINK_WIDTH_LOGICAL, dpi, true, false),
            cancel,
        )?;
        if link.direction == Direction::Forward {
            let target_node = geometry.target_node;
            let target_radius_px = context.projection.node_radius_logical() * dpi;
            let target_center = context
                .scene
                .dynamic
                .positions
                .get(target_node as usize)
                .copied()
                .map(|point| context.global_point(point));
            if let Some(target_center) = target_center {
                draw_arrow(
                    pixmap,
                    context,
                    &points,
                    target_center,
                    color,
                    target_radius_px + 2.0 * dpi,
                    dpi,
                );
            }
        }
        stats.drawn_links += 1;
    }
    Ok(())
}

fn draw_exact_overlay(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let mut query_stats = RasterStats::default();
    let links = collect_links(context, &mut query_stats, cancel, 0.0)?;
    let dpi = context.projection.viewport().dpi_scale;
    for (offset, &link_index) in links.iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let selected = context.projection.link_selected(link_index);
        let hovered = context.projection.link_hovered(link_index);
        if !selected && !hovered {
            continue;
        }
        let geometry = &context.scene.dynamic.link_geometries[link_index as usize];
        let (color, width) = if selected {
            (SELECTED_RGBA, 3.0)
        } else {
            (HOVERED_RGBA, 2.25)
        };
        draw_world_polyline(
            pixmap,
            context,
            &geometry.points,
            PolylineStyle::new(color, Layer::Physical, width, dpi, false, false),
            cancel,
        )?;
        stats.drawn_links += 1;
    }
    Ok(())
}

#[derive(Debug)]
struct ReducedGroup {
    members: Vec<LinkIndex>,
    points: Vec<Point>,
    layer: Layer,
    direction: Direction,
    status: Status,
    target_node: NodeIndex,
}

fn collect_reduced_groups(
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<ReducedGroup>, RenderError> {
    let query_margin = PARALLEL_QUERY_MARGIN_WORLD + 14.0 / context.projection.camera().zoom;
    let query_rect = context.content_world.expand(query_margin);
    let candidates = context.scene.dynamic.link_grid.query_rect(query_rect);
    stats.queried_links += candidates.len();
    let mut links = Vec::with_capacity(candidates.len());
    for (offset, candidate) in candidates.into_iter().enumerate() {
        if offset % 256 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if context
            .projection
            .link_draw_visible(context.scene, candidate)
        {
            links.push(candidate);
        }
    }
    let mut grouped = BTreeMap::new();
    for (offset, link) in links.into_iter().enumerate() {
        if offset % 256 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        grouped
            .entry(medium_merge_key(context.scene, link))
            .or_insert_with(Vec::new)
            .push(link);
    }

    let mut groups = Vec::with_capacity(grouped.len());
    for (offset, (_, mut members)) in grouped.into_iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        members.sort_by(|&left, &right| {
            context.scene.shared.snapshot.links[left as usize]
                .id
                .cmp(&context.scene.shared.snapshot.links[right as usize].id)
        });
        let first = &context.scene.shared.snapshot.links[members[0] as usize];
        let edge = &context.scene.shared.index.link_edges[members[0] as usize];
        let source_position = context.scene.dynamic.positions[edge.source_node as usize];
        let target_position = context.scene.dynamic.positions[edge.target_node as usize];
        let points = if edge.source_node == edge.target_node
            || context.scene.link_has_horizontal_route(members[0])
        {
            context.scene.dynamic.link_geometries[members[0] as usize]
                .points
                .clone()
        } else {
            vec![source_position, target_position]
        };
        if !polyline_intersects_rect(
            &points,
            context
                .content_world
                .expand(14.0 / context.projection.camera().zoom),
        ) {
            continue;
        }
        let mut status = Status::Up;
        for (member_offset, &member) in members.iter().enumerate() {
            if member_offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let member_link = &context.scene.shared.snapshot.links[member as usize];
            status = worse_status(status, member_link.status);
        }
        groups.push(ReducedGroup {
            members,
            points,
            layer: first.layer,
            direction: first.direction,
            status,
            target_node: edge.target_node,
        });
    }
    groups.sort_by(|left, right| {
        let left_id = &context.scene.shared.snapshot.links[left.members[0] as usize].id;
        let right_id = &context.scene.shared.snapshot.links[right.members[0] as usize].id;
        (layer_rank(left.layer), left_id).cmp(&(layer_rank(right.layer), right_id))
    });
    Ok(groups)
}

fn draw_reduced_links(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let groups = collect_reduced_groups(context, stats, cancel)?;

    let dpi = context.projection.viewport().dpi_scale;
    for (offset, group) in groups.iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let points = global_points_from_world(context, &group.points, cancel)?;
        let color = status_color(group.status);
        draw_global_polyline(
            pixmap,
            context,
            &points,
            PolylineStyle::new(color, group.layer, LINK_WIDTH_LOGICAL, dpi, true, false),
            cancel,
        )?;
        if group.direction == Direction::Forward {
            let target_center =
                context.global_point(context.scene.dynamic.positions[group.target_node as usize]);
            let target_radius_px = context.projection.node_radius_logical() * dpi;
            draw_arrow(
                pixmap,
                context,
                &points,
                target_center,
                color,
                target_radius_px + 2.0 * dpi,
                dpi,
            );
        }
        if group.members.len() > 1 {
            draw_count_pips(pixmap, context, &points, group.members.len(), color, dpi);
        }
        stats.drawn_links += 1;
    }
    Ok(())
}

fn draw_reduced_overlay(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    stats: &mut RasterStats,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let mut query_stats = RasterStats::default();
    let groups = collect_reduced_groups(context, &mut query_stats, cancel)?;
    let dpi = context.projection.viewport().dpi_scale;
    for (offset, group) in groups.iter().enumerate() {
        if offset % 64 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let selected = group
            .members
            .iter()
            .any(|member| context.projection.link_selected(*member));
        let hovered = group
            .members
            .iter()
            .any(|member| context.projection.link_hovered(*member));
        if !selected && !hovered {
            continue;
        }
        let (color, width) = if selected {
            (SELECTED_RGBA, 3.0)
        } else {
            (HOVERED_RGBA, 2.25)
        };
        draw_world_polyline(
            pixmap,
            context,
            &group.points,
            PolylineStyle::new(color, Layer::Physical, width, dpi, false, false),
            cancel,
        )?;
        stats.drawn_links += 1;
    }
    Ok(())
}

fn draw_node(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    node_index: NodeIndex,
    detail: DetailLevel,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let snapshot = &context.scene.shared.snapshot;
    let Some(node) = snapshot.nodes.get(node_index as usize) else {
        return Ok(());
    };
    let Some(position) = context.scene.dynamic.positions.get(node_index as usize) else {
        return Ok(());
    };
    let center = context.global_point(*position);
    let dpi = context.projection.viewport().dpi_scale;
    let radius_logical = context.projection.node_radius_logical();
    let radius_px = radius_logical * dpi;
    if !context.point_visible_global(center, radius_px + 10.0) {
        return Ok(());
    }
    let color = status_color(node.status);
    let polygon = node_polygon_global(
        center,
        radius_px,
        context.scene.node_outline_tier(node_index),
    );

    let fill = match detail {
        DetailLevel::Overview => Some(status_tint(node.status)),
        DetailLevel::Reduced => Some(BACKGROUND_RGBA),
        DetailLevel::Detailed | DetailLevel::Inspection => Some(status_tint(node.status)),
    };
    if let Some(fill) = fill {
        fill_global_polygon(pixmap, context, &polygon, fill);
    }
    let stroke_width = match detail {
        DetailLevel::Reduced => 1.8,
        _ => 2.0,
    };
    stroke_global_polyline(
        pixmap,
        context,
        &polygon,
        StrokeStyle::new(true, stroke_width * dpi, StrokeCap::Butt, color),
        cancel,
    )?;

    if matches!(detail, DetailLevel::Detailed | DetailLevel::Inspection) && radius_px >= 8.0 * dpi {
        draw_status_glyph(pixmap, context, center, radius_px, node.status, dpi, cancel)?;
    } else if detail == DetailLevel::Overview
        && matches!(node.status, Status::Down | Status::Degraded)
    {
        draw_abnormal_dot(
            pixmap,
            context,
            (center.0 + radius_px * 0.72, center.1 - radius_px * 0.72),
            2.2 * dpi,
            color,
        );
    }
    Ok(())
}

fn draw_node_outline(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    node_index: NodeIndex,
    selected: bool,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let snapshot = &context.scene.shared.snapshot;
    if snapshot.nodes.get(node_index as usize).is_none() {
        return Ok(());
    }
    let Some(position) = context.scene.dynamic.positions.get(node_index as usize) else {
        return Ok(());
    };
    let center = context.global_point(*position);
    let dpi = context.projection.viewport().dpi_scale;
    let expand = if selected { 5.0 } else { 3.5 } * dpi;
    let radius_px = context.projection.node_radius_logical() * dpi + expand;
    let polygon = node_polygon_global(
        center,
        radius_px,
        context.scene.node_outline_tier(node_index),
    );
    let color = if selected {
        SELECTED_RGBA
    } else {
        HOVERED_RGBA
    };
    let width = if selected { 2.5 } else { 1.8 } * dpi;
    stroke_global_polyline(
        pixmap,
        context,
        &polygon,
        StrokeStyle::new(true, width, StrokeCap::Butt, color),
        cancel,
    )
}

fn draw_ports(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    node_index: NodeIndex,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let dpi = context.projection.viewport().dpi_scale;
    let positions = port_logical_positions(context.scene, context.projection, node_index);
    for (port_index, logical) in positions {
        let center = context.logical_to_global(logical);
        let polygon = circle_global(center, 2.4 * dpi, 24);
        fill_global_polygon(pixmap, context, &polygon, BACKGROUND_RGBA);
        stroke_global_polyline(
            pixmap,
            context,
            &polygon,
            StrokeStyle::new(
                true,
                1.3 * dpi,
                StrokeCap::Butt,
                status_color(
                    context
                        .scene
                        .shared
                        .snapshot
                        .ports
                        .get(port_index as usize)
                        .map_or(Status::Unknown, |port| port.status),
                ),
            ),
            cancel,
        )?;
    }
    Ok(())
}

fn draw_aggregate_marker(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    representation: &PrimaryRepresentation,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let center = context.global_point(representation.center_world);
    let dpi = context.projection.viewport().dpi_scale;
    let radius_px = aggregate_radius_px(representation, context.projection);
    let polygon = circle_global(center, radius_px, 24);
    let status = if representation.down_count > 0 {
        Status::Down
    } else if representation.degraded_count > 0 {
        Status::Degraded
    } else if representation.unknown_count > 0 {
        Status::Unknown
    } else {
        Status::Up
    };
    fill_global_polygon(pixmap, context, &polygon, INK_RGBA);
    stroke_global_polyline(
        pixmap,
        context,
        &polygon,
        StrokeStyle::new(
            true,
            AGGREGATE_MARKER_STROKE_LOGICAL * dpi,
            StrokeCap::Butt,
            status_color(status),
        ),
        cancel,
    )?;

    let pips = representation.count().clamp(1, 4);
    for pip in 0..pips {
        let offset = if pips == 1 {
            0.0
        } else {
            (pip as f64 / (pips - 1) as f64 - 0.5) * radius_px * 0.95
        };
        let pip_polygon = circle_global(
            (center.0 + offset, center.1),
            (radius_px * 0.13).max(1.4 * dpi),
            16,
        );
        fill_global_polygon(pixmap, context, &pip_polygon, BACKGROUND_RGBA);
    }
    if representation.abnormal_count > 0 {
        let color = if representation.down_count > 0 {
            status_color(Status::Down)
        } else {
            status_color(Status::Degraded)
        };
        draw_abnormal_dot(
            pixmap,
            context,
            (center.0 + radius_px * 0.72, center.1 - radius_px * 0.72),
            3.0 * dpi,
            color,
        );
    }
    if representation.folded_group_id().is_some() {
        let outer = circle_global(
            center,
            radius_px + FOLDED_GROUP_RING_OFFSET_LOGICAL * dpi,
            24,
        );
        stroke_global_polyline(
            pixmap,
            context,
            &outer,
            StrokeStyle::new(
                true,
                FOLDED_GROUP_RING_STROKE_LOGICAL * dpi,
                StrokeCap::Butt,
                INK_RGBA,
            ),
            cancel,
        )?;
    }
    Ok(())
}

fn draw_representation_overlay(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    representation: &PrimaryRepresentation,
    selected: bool,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    if let PrimaryKind::Node { node_index } = representation.kind {
        return draw_node_outline(pixmap, context, node_index, selected, cancel);
    }
    let center = context.global_point(representation.center_world);
    let dpi = context.projection.viewport().dpi_scale;
    let outline_offset = if selected {
        AGGREGATE_SELECTED_OUTLINE_OFFSET_LOGICAL
    } else {
        FOLDED_GROUP_RING_OFFSET_LOGICAL
    };
    let radius_px = aggregate_radius_px(representation, context.projection) + outline_offset * dpi;
    let outline = circle_global(center, radius_px, 24);
    let color = if selected {
        SELECTED_RGBA
    } else {
        HOVERED_RGBA
    };
    let width = if selected {
        AGGREGATE_SELECTED_OUTLINE_STROKE_LOGICAL
    } else {
        1.8
    } * dpi;
    stroke_global_polyline(
        pixmap,
        context,
        &outline,
        StrokeStyle::new(true, width, StrokeCap::Butt, color),
        cancel,
    )
}

fn draw_aggregate_edge(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    view: &AggregateView,
    edge: &AggregateEdge,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let dpi = context.projection.viewport().dpi_scale;
    let color = status_color(edge.worst_status());
    if edge.internal {
        let Some(source) = view.representation_by_key(&edge.source_key) else {
            return Ok(());
        };
        let center = context.global_point(source.center_world);
        let radius_px = aggregate_radius_px(source, context.projection)
            + AGGREGATE_INTERNAL_EDGE_OFFSET_LOGICAL * dpi;
        let ring = circle_global(center, radius_px, 24);
        draw_global_polyline(
            pixmap,
            context,
            &ring,
            PolylineStyle::new(color, edge.layer, LINK_WIDTH_LOGICAL, dpi, true, true),
            cancel,
        )?;
        return Ok(());
    }
    let world_points = [edge.source_center, edge.target_center];
    let points = global_points_from_world(context, &world_points, cancel)?;
    draw_global_polyline(
        pixmap,
        context,
        &points,
        PolylineStyle::new(color, edge.layer, LINK_WIDTH_LOGICAL, dpi, true, false),
        cancel,
    )?;
    if edge.direction == Direction::Forward {
        let target_rep = view.representation_by_key(&edge.target_key);
        let target_radius = target_rep
            .map(|representation| aggregate_radius_px(representation, context.projection))
            .unwrap_or(AGGREGATE_MAX_RADIUS_LOGICAL * dpi);
        draw_arrow(
            pixmap,
            context,
            &points,
            context.global_point(edge.target_center),
            color,
            target_radius + 2.0 * dpi,
            dpi,
        );
    }
    if edge.total_count > 1 {
        draw_count_pips(pixmap, context, &points, edge.total_count, color, dpi);
    }
    Ok(())
}

fn draw_aggregate_edge_overlay(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    view: &AggregateView,
    edge: &AggregateEdge,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let selected = edge
        .member_link_indices
        .iter()
        .any(|link| context.projection.link_selected(*link));
    let hovered = edge
        .member_link_indices
        .iter()
        .any(|link| context.projection.link_hovered(*link));
    if !selected && !hovered {
        return Ok(());
    }
    let dpi = context.projection.viewport().dpi_scale;
    let (color, width) = if selected {
        (SELECTED_RGBA, 3.0)
    } else {
        (HOVERED_RGBA, 2.25)
    };
    if edge.internal {
        let Some(source) = view.representation_by_key(&edge.source_key) else {
            return Ok(());
        };
        let center = context.global_point(source.center_world);
        let radius_px = aggregate_radius_px(source, context.projection)
            + AGGREGATE_INTERNAL_EDGE_OFFSET_LOGICAL * dpi;
        let ring = circle_global(center, radius_px, 24);
        return draw_global_polyline(
            pixmap,
            context,
            &ring,
            PolylineStyle::new(color, Layer::Physical, width, dpi, false, true),
            cancel,
        );
    }
    let world_points = [edge.source_center, edge.target_center];
    let points = global_points_from_world(context, &world_points, cancel)?;
    draw_global_polyline(
        pixmap,
        context,
        &points,
        PolylineStyle::new(color, Layer::Physical, width, dpi, false, false),
        cancel,
    )
}

fn aggregate_edge_visible(
    context: &CanvasContext<'_>,
    view: &AggregateView,
    edge: &AggregateEdge,
) -> bool {
    let dpi = context.projection.viewport().dpi_scale;
    if edge.internal {
        let Some(source) = view.representation_by_key(&edge.source_key) else {
            return false;
        };
        let center = context.global_point(source.center_world);
        return context.point_visible_global(
            center,
            aggregate_radius_px(source, context.projection) + 12.0 * dpi,
        );
    }
    let start = context.global_point(edge.source_center);
    let end = context.global_point(edge.target_center);
    context
        .global_canvas_rect()
        .intersects_segment_bounds(start, end, 16.0 * dpi)
}

fn representation_radius_px(
    representation: &PrimaryRepresentation,
    projection: &Projection,
) -> f64 {
    if representation.is_aggregate() {
        aggregate_radius_px(representation, projection)
    } else {
        projection.node_radius_logical() * projection.viewport().dpi_scale
    }
}

fn aggregate_radius_px(representation: &PrimaryRepresentation, projection: &Projection) -> f64 {
    aggregate_radius_logical(representation.count()) * projection.viewport().dpi_scale
}

/// Returns the logical radius used by rasterization and picking for an
/// aggregate containing `count` nodes.
pub fn aggregate_radius_logical(count: usize) -> f64 {
    (6.0 + (count as f64).sqrt() * 0.8).clamp(6.0, AGGREGATE_MAX_RADIUS_LOGICAL)
}

fn node_polygon_global(center: GlobalPoint, radius: f64, tier: Tier) -> Vec<GlobalPoint> {
    shape_unit_points(tier)
        .iter()
        .map(|(x, y)| (center.0 + x * radius, center.1 + y * radius))
        .collect()
}

fn circle_global(center: GlobalPoint, radius: f64, segments: usize) -> Vec<GlobalPoint> {
    (0..segments)
        .map(|index| {
            let angle = std::f64::consts::TAU * index as f64 / segments as f64;
            (
                center.0 + angle.cos() * radius,
                center.1 + angle.sin() * radius,
            )
        })
        .collect()
}

fn global_points_from_world(
    context: &CanvasContext<'_>,
    points: &[Point],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<GlobalPoint>, RenderError> {
    let mut global = Vec::with_capacity(points.len());
    for (offset, &point) in points.iter().enumerate() {
        if offset % 256 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        global.push(context.global_point(point));
    }
    Ok(global)
}

fn global_polygon_path(
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    close: bool,
) -> Option<Path> {
    let mut builder = PathBuilder::new();
    if !append_global_polygon(&mut builder, context, points, close) {
        return None;
    }
    builder.finish()
}

fn append_global_polygon(
    builder: &mut PathBuilder,
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    close: bool,
) -> bool {
    let mut first = None;
    let mut last = None;
    for &point in points {
        let local = context.local_from_global(point);
        if last == Some(local) {
            continue;
        }
        if first.is_none() {
            first = Some(local);
            builder.move_to(local.0, local.1);
        } else {
            builder.line_to(local.0, local.1);
        }
        last = Some(local);
    }
    if close && first.is_some() && last != first {
        builder.close();
    }
    first.is_some()
}

fn fill_global_polygon(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    color: (u8, u8, u8, u8),
) {
    let Some(path) = global_polygon_path(context, points, true) else {
        return;
    };
    fill_path(pixmap, &path, color);
}

fn fill_path(pixmap: &mut Pixmap, path: &Path, color: (u8, u8, u8, u8)) {
    let paint = colored_paint(color);
    pixmap.fill_path(
        path,
        &paint,
        FillRule::Winding,
        tiny_skia::Transform::identity(),
        None,
    );
}

fn colored_paint(color: (u8, u8, u8, u8)) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color_rgba8(color.0, color.1, color.2, color.3);
    paint
}

#[derive(Clone, Copy)]
struct PolylineStyle {
    color: (u8, u8, u8, u8),
    layer: Layer,
    width_logical: f64,
    dpi: f64,
    use_layer_dash: bool,
    closed: bool,
}

impl PolylineStyle {
    fn new(
        color: (u8, u8, u8, u8),
        layer: Layer,
        width_logical: f64,
        dpi: f64,
        use_layer_dash: bool,
        closed: bool,
    ) -> Self {
        Self {
            color,
            layer,
            width_logical,
            dpi,
            use_layer_dash,
            closed,
        }
    }
}

fn draw_world_polyline(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    world_points: &[Point],
    style: PolylineStyle,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let points = global_points_from_world(context, world_points, cancel)?;
    draw_global_polyline(pixmap, context, &points, style, cancel)
}

fn draw_global_polyline(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    style: PolylineStyle,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    if points.len() < 2 {
        return Ok(());
    }
    let width_px = style.width_logical * style.dpi;
    let stroke = StrokeStyle::new(style.closed, width_px, StrokeCap::Round, style.color);
    if style.use_layer_dash {
        if let Some(pattern) = layer_dash_pattern(style.layer, style.dpi) {
            return draw_dashed_global_polyline(pixmap, context, points, stroke, pattern, cancel);
        }
    }
    stroke_global_polyline(pixmap, context, points, stroke, cancel)
}

fn layer_dash_pattern(layer: Layer, dpi: f64) -> Option<(f64, f64)> {
    match layer {
        Layer::Physical => None,
        Layer::L2 => Some((14.0 * dpi, 6.0 * dpi)),
        Layer::L3 => Some((0.1 * dpi, 4.0 * dpi)),
    }
}

fn stroke_global_polyline(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    style: StrokeStyle,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    if points.len() < 2 || style.width_px <= 0.0 {
        return Ok(());
    }
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    let radius = style.width_px * 0.5;
    let clip_rect = context
        .output_global_rect()
        .expand(radius + PATH_CULL_MARGIN_PX);
    let mut builder = PathBuilder::new();
    let mut has_geometry = false;
    let segment_count = points.len() - 1 + usize::from(style.closed);
    for segment_index in 0..segment_count {
        if segment_index % 16 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let start = points[segment_index];
        let end = if segment_index + 1 < points.len() {
            points[segment_index + 1]
        } else {
            points[0]
        };
        has_geometry |=
            append_stroked_segment(&mut builder, context, start, end, radius, clip_rect, cancel)?;
    }

    for (index, &vertex) in points.iter().enumerate() {
        if index % 32 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let endpoint = !style.closed && (index == 0 || index + 1 == points.len());
        if endpoint && style.cap == StrokeCap::Butt {
            continue;
        }
        if !circle_intersects_rect(vertex, radius, clip_rect) {
            continue;
        }
        let circle = circle_global(vertex, radius, STROKE_CIRCLE_SEGMENTS);
        has_geometry |= append_global_polygon(&mut builder, context, &circle, true);
    }

    if cancel() {
        return Err(RenderError::Cancelled);
    }
    if has_geometry {
        if let Some(path) = builder.finish() {
            fill_path(pixmap, &path, style.color);
        }
    }
    Ok(())
}

fn append_stroked_segment(
    builder: &mut PathBuilder,
    context: &CanvasContext<'_>,
    start: GlobalPoint,
    end: GlobalPoint,
    radius: f64,
    clip_rect: GlobalRect,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<bool, RenderError> {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let length = dx.hypot(dy);
    if length <= 1e-9 || !clip_rect.intersects_segment_bounds(start, end, radius) {
        return Ok(false);
    }
    let steps = (length / STROKE_CHUNK_PX).ceil().max(1.0);
    if !steps.is_finite() || steps >= MAX_EXACT_STROKE_CHUNKS {
        return append_relative_stroked_segment(
            builder, context, start, end, radius, clip_rect, cancel,
        );
    }
    let Some((visible_start, visible_end)) = clip_segment_to_rect(start, end, clip_rect) else {
        return Ok(false);
    };
    let normal_x = -dy / length * radius;
    let normal_y = dx / length * radius;

    let first_chunk = (visible_start * steps).floor().clamp(0.0, steps - 1.0) as u64;
    let last_chunk = (visible_end * steps)
        .ceil()
        .clamp(first_chunk as f64, steps) as u64;
    let mut appended = false;
    for (iteration, chunk_index) in (first_chunk..last_chunk).enumerate() {
        if iteration % 8 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let chunk = chunk_index as f64;
        let start_t = chunk / steps;
        let end_t = ((chunk + 1.0) / steps).min(1.0);
        let p0 = (start.0 + dx * start_t, start.1 + dy * start_t);
        let p1 = (start.0 + dx * end_t, start.1 + dy * end_t);
        let quad = [
            (p0.0 - normal_x, p0.1 - normal_y),
            (p1.0 - normal_x, p1.1 - normal_y),
            (p1.0 + normal_x, p1.1 + normal_y),
            (p0.0 + normal_x, p0.1 + normal_y),
        ];
        appended |= append_global_polygon(builder, context, &quad, true);
    }
    Ok(appended)
}

#[allow(clippy::too_many_arguments)]
fn append_relative_stroked_segment(
    builder: &mut PathBuilder,
    context: &CanvasContext<'_>,
    start: GlobalPoint,
    end: GlobalPoint,
    radius: f64,
    clip_rect: GlobalRect,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<bool, RenderError> {
    let Some((visible_a, visible_b)) = clip_segment_to_rect_stable(start, end, clip_rect) else {
        return Ok(false);
    };
    let visible_dx = visible_b.0 - visible_a.0;
    let visible_dy = visible_b.1 - visible_a.1;
    let visible_length = visible_dx.hypot(visible_dy);
    if visible_length <= 1e-9 {
        return Ok(false);
    }
    let original_dx = end.0 - start.0;
    let original_dy = end.1 - start.1;
    let original_length = original_dx.hypot(original_dy);
    if !original_length.is_finite() || original_length <= 1e-9 {
        return Ok(false);
    }
    let normal_x = -original_dy / original_length * radius;
    let normal_y = original_dx / original_length * radius;
    let requested_chunks = (visible_length / STROKE_CHUNK_PX).ceil().max(1.0);
    let chunk_count = if requested_chunks.is_finite() {
        (requested_chunks as usize).clamp(1, MAX_RELATIVE_STROKE_CHUNKS)
    } else {
        1
    };
    let mut appended = false;
    for chunk_index in 0..chunk_count {
        if chunk_index % 8 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let start_t = chunk_index as f64 / chunk_count as f64;
        let end_t = (chunk_index + 1) as f64 / chunk_count as f64;
        let p0 = (
            visible_a.0 + visible_dx * start_t,
            visible_a.1 + visible_dy * start_t,
        );
        let p1 = (
            visible_a.0 + visible_dx * end_t,
            visible_a.1 + visible_dy * end_t,
        );
        let quad = [
            (p0.0 - normal_x, p0.1 - normal_y),
            (p1.0 - normal_x, p1.1 - normal_y),
            (p1.0 + normal_x, p1.1 + normal_y),
            (p0.0 + normal_x, p0.1 + normal_y),
        ];
        appended |= append_global_polygon(builder, context, &quad, true);
    }
    Ok(appended)
}

fn circle_intersects_rect(center: GlobalPoint, radius: f64, rect: GlobalRect) -> bool {
    rect.intersects_bounds(
        center.0 - radius,
        center.1 - radius,
        center.0 + radius,
        center.1 + radius,
    )
}

fn clip_segment_to_rect(
    start: GlobalPoint,
    end: GlobalPoint,
    rect: GlobalRect,
) -> Option<(f64, f64)> {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for (p, q) in [
        (-dx, start.0 - rect.min_x),
        (dx, rect.max_x - start.0),
        (-dy, start.1 - rect.min_y),
        (dy, rect.max_y - start.1),
    ] {
        if p.abs() <= f64::EPSILON {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            if r > t1 {
                return None;
            }
            t0 = t0.max(r);
        } else {
            if r < t0 {
                return None;
            }
            t1 = t1.min(r);
        }
    }
    (t0 <= t1).then_some((t0, t1))
}

fn clip_segment_to_rect_stable(
    start: GlobalPoint,
    end: GlobalPoint,
    rect: GlobalRect,
) -> Option<(GlobalPoint, GlobalPoint)> {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    if !dx.is_finite() || !dy.is_finite() {
        return None;
    }
    if dx.abs() >= dy.abs() {
        clip_segment_x_major(start, end, dx, dy, rect)
    } else {
        clip_segment_y_major(start, end, dx, dy, rect)
    }
}

fn clip_segment_x_major(
    start: GlobalPoint,
    end: GlobalPoint,
    dx: f64,
    dy: f64,
    rect: GlobalRect,
) -> Option<(GlobalPoint, GlobalPoint)> {
    if dx == 0.0 {
        return None;
    }
    let slope = dy / dx;
    let mid_x = start.0 + dx * 0.5;
    let mid_y = start.1 + dy * 0.5;
    let anchor_y = mid_y + (rect.min_x - mid_x) * slope;
    let start_u = start.0 - rect.min_x;
    let end_u = end.0 - rect.min_x;
    let width = rect.max_x - rect.min_x;
    let height = rect.max_y - rect.min_y;
    let mut visible_min = start_u.min(end_u).max(0.0);
    let mut visible_max = start_u.max(end_u).min(width);
    if visible_min > visible_max {
        return None;
    }
    let anchor_v = anchor_y - rect.min_y;
    if slope == 0.0 {
        if !(0.0..=height).contains(&anchor_v) {
            return None;
        }
    } else {
        let y_min = -anchor_v / slope;
        let y_max = (height - anchor_v) / slope;
        visible_min = visible_min.max(y_min.min(y_max));
        visible_max = visible_max.min(y_min.max(y_max));
        if visible_min > visible_max {
            return None;
        }
    }
    let (visible_start, visible_end) = if start_u <= end_u {
        (visible_min, visible_max)
    } else {
        (visible_max, visible_min)
    };
    let first = (rect.min_x + visible_start, anchor_y + slope * visible_start);
    let second = (rect.min_x + visible_end, anchor_y + slope * visible_end);
    if first.0.is_finite() && first.1.is_finite() && second.0.is_finite() && second.1.is_finite() {
        Some((first, second))
    } else {
        None
    }
}

fn clip_segment_y_major(
    start: GlobalPoint,
    end: GlobalPoint,
    dx: f64,
    dy: f64,
    rect: GlobalRect,
) -> Option<(GlobalPoint, GlobalPoint)> {
    if dy == 0.0 {
        return None;
    }
    let slope = dx / dy;
    let mid_x = start.0 + dx * 0.5;
    let mid_y = start.1 + dy * 0.5;
    let anchor_x = mid_x + (rect.min_y - mid_y) * slope;
    let start_v = start.1 - rect.min_y;
    let end_v = end.1 - rect.min_y;
    let width = rect.max_x - rect.min_x;
    let height = rect.max_y - rect.min_y;
    let mut visible_min = start_v.min(end_v).max(0.0);
    let mut visible_max = start_v.max(end_v).min(height);
    if visible_min > visible_max {
        return None;
    }
    let anchor_u = anchor_x - rect.min_x;
    if slope == 0.0 {
        if !(0.0..=width).contains(&anchor_u) {
            return None;
        }
    } else {
        let x_min = -anchor_u / slope;
        let x_max = (width - anchor_u) / slope;
        visible_min = visible_min.max(x_min.min(x_max));
        visible_max = visible_max.min(x_min.max(x_max));
        if visible_min > visible_max {
            return None;
        }
    }
    let (visible_start, visible_end) = if start_v <= end_v {
        (visible_min, visible_max)
    } else {
        (visible_max, visible_min)
    };
    let first = (anchor_x + slope * visible_start, rect.min_y + visible_start);
    let second = (anchor_x + slope * visible_end, rect.min_y + visible_end);
    if first.0.is_finite() && first.1.is_finite() && second.0.is_finite() && second.1.is_finite() {
        Some((first, second))
    } else {
        None
    }
}

fn draw_dashed_global_polyline(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    style: StrokeStyle,
    (dash, gap): (f64, f64),
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let mut points = points.to_vec();
    if style.closed && points.len() > 1 && points.first() != points.last() {
        points.push(points[0]);
    }
    if points.len() < 2 {
        return Ok(());
    }

    let mut cumulative = Vec::with_capacity(points.len());
    cumulative.push(0.0);
    for (index, segment) in points.windows(2).enumerate() {
        if index % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let dx = segment[1].0 - segment[0].0;
        let dy = segment[1].1 - segment[0].1;
        let next = cumulative.last().copied().unwrap_or(0.0) + dx.hypot(dy);
        cumulative.push(next);
    }
    let total_length = cumulative.last().copied().unwrap_or(0.0);
    let period = dash + gap;
    if total_length <= f64::EPSILON || period <= f64::EPSILON {
        return Ok(());
    }

    let radius = style.width_px * 0.5;
    let clip_rect = context
        .output_global_rect()
        .expand(radius + PATH_CULL_MARGIN_PX);
    let approximate_dash_steps = total_length / period;
    if !approximate_dash_steps.is_finite() || approximate_dash_steps >= MAX_EXACT_DASH_STEPS {
        return draw_relative_dashed_polyline(
            pixmap, context, &points, style, dash, period, clip_rect, cancel,
        );
    }

    let mut intervals = Vec::<(f64, f64)>::new();
    for (index, segment) in points.windows(2).enumerate() {
        if index % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let Some((t0, t1)) = clip_segment_to_rect(segment[0], segment[1], clip_rect) else {
            continue;
        };
        let length = cumulative[index + 1] - cumulative[index];
        let start = cumulative[index] + length * t0;
        let end = cumulative[index] + length * t1;
        if end < start {
            continue;
        }
        let merge_gap = dash + 2.0 * radius + 2.0 * PATH_CULL_MARGIN_PX;
        if let Some(last) = intervals.last_mut() {
            if start <= last.1 + merge_gap {
                last.1 = last.1.max(end);
                continue;
            }
        }
        intervals.push((start, end));
    }

    let mut dash_iterations = 0usize;
    for (visible_start, visible_end) in intervals {
        let first_dash_index = (visible_start / period).floor().max(0.0);
        let requested_iterations = ((visible_end - visible_start) / period).ceil().max(1.0);
        if !first_dash_index.is_finite() || !requested_iterations.is_finite() {
            return Ok(());
        }
        let max_iterations = (requested_iterations as usize)
            .saturating_add(2)
            .min(MAX_RELATIVE_DASH_ITERATIONS.saturating_add(2));
        for step in 0..max_iterations {
            if dash_iterations % 32 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let dash_index = first_dash_index + step as f64;
            let dash_start = dash_index * period;
            if dash_start >= visible_end {
                break;
            }
            let dash_end = (dash_start + dash).min(total_length);
            if dash_end > dash_start {
                let dash_points =
                    dash_interval_points(&points, &cumulative, dash_start, dash_end, cancel)?;
                if dash_points.len() >= 2
                    && polyline_bounds_intersects_rect(&dash_points, clip_rect, radius)
                {
                    stroke_global_polyline(
                        pixmap,
                        context,
                        &dash_points,
                        StrokeStyle::new(false, style.width_px, StrokeCap::Round, style.color),
                        cancel,
                    )?;
                }
            }
            dash_iterations += 1;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_relative_dashed_polyline(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    style: StrokeStyle,
    dash: f64,
    period: f64,
    clip_rect: GlobalRect,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let mut prefix_phase = 0.0;
    let mut dash_iterations = 0usize;
    for (index, segment) in points.windows(2).enumerate() {
        if index % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let segment_dx = segment[1].0 - segment[0].0;
        let segment_dy = segment[1].1 - segment[0].1;
        let segment_length = segment_dx.hypot(segment_dy);
        if segment_length.is_finite() && segment_length > f64::EPSILON {
            let unit = (segment_dx / segment_length, segment_dy / segment_length);
            if let Some((p0, p1)) = clip_segment_to_rect_stable(segment[0], segment[1], clip_rect) {
                let visible_dx = p1.0 - p0.0;
                let visible_dy = p1.1 - p0.1;
                let visible_length = visible_dx.hypot(visible_dy);
                if visible_length > f64::EPSILON {
                    let segment_phase = distance_phase_mod(segment[0], p0, unit, period);
                    let phase = (prefix_phase + segment_phase).rem_euclid(period);

                    if phase < dash {
                        let end = (dash - phase).min(visible_length);
                        if end > 0.0 {
                            stroke_relative_dash(
                                pixmap, context, p0, unit, 0.0, end, style, cancel,
                            )?;
                        }
                    }
                    let first_start = period - phase;
                    let requested_iterations = (visible_length / period).ceil().max(1.0);
                    let max_iterations = if requested_iterations.is_finite() {
                        (requested_iterations as usize)
                            .saturating_add(1)
                            .min(MAX_RELATIVE_DASH_ITERATIONS)
                    } else {
                        1
                    };
                    for step in 0..max_iterations {
                        if dash_iterations % 32 == 0 && cancel() {
                            return Err(RenderError::Cancelled);
                        }
                        let start = first_start + step as f64 * period;
                        if start >= visible_length {
                            break;
                        }
                        let end = (start + dash).min(visible_length);
                        if end > start {
                            stroke_relative_dash(
                                pixmap, context, p0, unit, start, end, style, cancel,
                            )?;
                        }
                        dash_iterations += 1;
                    }
                }
            }
            prefix_phase = (prefix_phase + segment_length.rem_euclid(period)).rem_euclid(period);
        }
    }
    if dash_iterations == 0 {
        return Ok(());
    }
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    Ok(())
}

fn distance_phase_mod(
    origin: GlobalPoint,
    point: GlobalPoint,
    unit: GlobalPoint,
    period: f64,
) -> f64 {
    let use_x = unit.0.abs() >= unit.1.abs();
    let (origin_major, point_major, unit_major) = if use_x {
        (origin.0, point.0, unit.0)
    } else {
        (origin.1, point.1, unit.1)
    };
    let modulus = period * unit_major.abs();
    if !modulus.is_finite() || modulus <= 0.0 {
        return 0.0;
    }
    let delta = if unit_major >= 0.0 {
        (point_major.rem_euclid(modulus) - origin_major.rem_euclid(modulus)).rem_euclid(modulus)
    } else {
        (origin_major.rem_euclid(modulus) - point_major.rem_euclid(modulus)).rem_euclid(modulus)
    };
    (delta / unit_major.abs()).rem_euclid(period)
}

#[allow(clippy::too_many_arguments)]
fn stroke_relative_dash(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    origin: GlobalPoint,
    unit: GlobalPoint,
    start: f64,
    end: f64,
    style: StrokeStyle,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let dash_points = [
        (origin.0 + unit.0 * start, origin.1 + unit.1 * start),
        (origin.0 + unit.0 * end, origin.1 + unit.1 * end),
    ];
    stroke_global_polyline(
        pixmap,
        context,
        &dash_points,
        StrokeStyle::new(false, style.width_px, StrokeCap::Round, style.color),
        cancel,
    )
}

fn dash_interval_points(
    points: &[GlobalPoint],
    cumulative: &[f64],
    dash_start: f64,
    dash_end: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<GlobalPoint>, RenderError> {
    let segment_count = points.len() - 1;
    let mut segment = cumulative
        .partition_point(|&distance| distance <= dash_start)
        .saturating_sub(1)
        .min(segment_count - 1);
    let start_point = interpolate_segment(
        points[segment],
        points[segment + 1],
        cumulative[segment],
        cumulative[segment + 1],
        dash_start,
    );
    let mut dash_points = vec![start_point];

    let mut current = dash_start;
    let mut iterations = 0usize;
    while current < dash_end - f64::EPSILON {
        if iterations % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let segment_end = cumulative[segment + 1];
        let target = dash_end.min(segment_end);
        let point = interpolate_segment(
            points[segment],
            points[segment + 1],
            cumulative[segment],
            segment_end,
            target,
        );
        dash_points.push(point);
        current = target;
        if target >= dash_end - f64::EPSILON || segment + 1 >= segment_count {
            break;
        }
        segment += 1;
        iterations += 1;
    }
    Ok(dash_points)
}

fn interpolate_segment(
    start: GlobalPoint,
    end: GlobalPoint,
    start_distance: f64,
    end_distance: f64,
    distance: f64,
) -> GlobalPoint {
    if distance <= start_distance {
        return start;
    }
    if distance >= end_distance {
        return end;
    }
    let length = end_distance - start_distance;
    if length <= f64::EPSILON {
        return start;
    }
    let t = (distance - start_distance) / length;
    (
        start.0 + (end.0 - start.0) * t,
        start.1 + (end.1 - start.1) * t,
    )
}

fn polyline_bounds_intersects_rect(points: &[GlobalPoint], rect: GlobalRect, margin: f64) -> bool {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &(x, y) in points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    rect.intersects_bounds(
        min_x - margin,
        min_y - margin,
        max_x + margin,
        max_y + margin,
    )
}

fn draw_arrow(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    target_center: GlobalPoint,
    color: (u8, u8, u8, u8),
    clearance_px: f64,
    dpi: f64,
) {
    if points.len() < 2 {
        return;
    }
    let end = points[points.len() - 1];
    let mut direction = (target_center.0 - end.0, target_center.1 - end.1);
    let mut length = (direction.0 * direction.0 + direction.1 * direction.1).sqrt();
    if length <= 1e-3 {
        let previous = points[points.len() - 2];
        direction = (end.0 - previous.0, end.1 - previous.1);
        length = (direction.0 * direction.0 + direction.1 * direction.1).sqrt();
    }
    if length <= 1e-3 {
        return;
    }
    let dx = direction.0 / length;
    let dy = direction.1 / length;
    let tip = (
        target_center.0 - dx * clearance_px,
        target_center.1 - dy * clearance_px,
    );
    let previous = points[points.len() - 2];
    if (tip.0 - previous.0).powi(2) + (tip.1 - previous.1).powi(2) < 1.0 {
        return;
    }
    let arrow_length = 8.0 * dpi;
    let half_width = 4.0 * dpi;
    let base = (tip.0 - dx * arrow_length, tip.1 - dy * arrow_length);
    let normal = (-dy, dx);
    let triangle = [
        tip,
        (
            base.0 + normal.0 * half_width,
            base.1 + normal.1 * half_width,
        ),
        (
            base.0 - normal.0 * half_width,
            base.1 - normal.1 * half_width,
        ),
    ];
    fill_global_polygon(pixmap, context, &triangle, color);
}

fn draw_count_pips(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    points: &[GlobalPoint],
    count: usize,
    color: (u8, u8, u8, u8),
    dpi: f64,
) {
    if points.len() < 2 {
        return;
    }
    let start = points[0];
    let end = points[points.len() - 1];
    let mid_x = (start.0 + end.0) * 0.5;
    let mid_y = (start.1 + end.1) * 0.5;
    let pips = count.clamp(2, 4);
    let spacing = 4.0 * dpi;
    let radius = 1.4 * dpi;
    for pip in 0..pips {
        let offset = (pip as f64 - (pips - 1) as f64 * 0.5) * spacing;
        let polygon = circle_global((mid_x + offset, mid_y), radius, 16);
        fill_global_polygon(pixmap, context, &polygon, color);
    }
}

fn draw_status_glyph(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    center: GlobalPoint,
    radius: f64,
    status: Status,
    dpi: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), RenderError> {
    let color = status_color(status);
    let stroke_width = 1.6 * dpi;

    let draw = |pixmap: &mut Pixmap, points: &[GlobalPoint]| -> Result<(), RenderError> {
        stroke_global_polyline(
            pixmap,
            context,
            points,
            StrokeStyle::new(false, stroke_width, StrokeCap::Round, color),
            cancel,
        )
    };
    match status {
        Status::Up => draw(
            pixmap,
            &[
                (center.0 - radius * 0.34, center.1 + radius * 0.02),
                (center.0 - radius * 0.1, center.1 + radius * 0.28),
                (center.0 + radius * 0.38, center.1 - radius * 0.28),
            ],
        )?,
        Status::Down => {
            draw(
                pixmap,
                &[
                    (center.0 - radius * 0.3, center.1 - radius * 0.3),
                    (center.0 + radius * 0.3, center.1 + radius * 0.3),
                ],
            )?;
            draw(
                pixmap,
                &[
                    (center.0 + radius * 0.3, center.1 - radius * 0.3),
                    (center.0 - radius * 0.3, center.1 + radius * 0.3),
                ],
            )?;
        }
        Status::Degraded => {
            draw(
                pixmap,
                &[
                    (center.0, center.1 - radius * 0.38),
                    (center.0, center.1 + radius * 0.12),
                ],
            )?;
            let dot = circle_global((center.0, center.1 + radius * 0.32), 1.1 * dpi, 16);
            fill_global_polygon(pixmap, context, &dot, color);
        }
        Status::Unknown => {
            draw(
                pixmap,
                &[
                    (center.0 - radius * 0.26, center.1 - radius * 0.22),
                    (center.0 - radius * 0.08, center.1 - radius * 0.38),
                    (center.0 + radius * 0.2, center.1 - radius * 0.3),
                    (center.0 + radius * 0.22, center.1 - radius * 0.08),
                    (center.0, center.1 + radius * 0.04),
                    (center.0, center.1 + radius * 0.16),
                ],
            )?;
            let dot = circle_global((center.0, center.1 + radius * 0.34), 1.1 * dpi, 16);
            fill_global_polygon(pixmap, context, &dot, color);
        }
    }
    Ok(())
}

fn draw_abnormal_dot(
    pixmap: &mut Pixmap,
    context: &CanvasContext<'_>,
    center: GlobalPoint,
    radius: f64,
    color: (u8, u8, u8, u8),
) {
    let polygon = circle_global(center, radius, 16);
    fill_global_polygon(pixmap, context, &polygon, BACKGROUND_RGBA);
    fill_global_polygon(pixmap, context, &polygon, color);
}

fn status_color(status: Status) -> (u8, u8, u8, u8) {
    match status {
        Status::Up => (25, 113, 79, 255),
        Status::Down => (179, 36, 50, 255),
        Status::Degraded => (148, 84, 0, 255),
        Status::Unknown => (82, 98, 117, 255),
    }
}

fn status_tint(status: Status) -> (u8, u8, u8, u8) {
    let (red, green, blue, _) = status_color(status);
    let mix = |channel: u8| ((u16::from(channel) * 18 + 255 * 82) / 100) as u8;
    (mix(red), mix(green), mix(blue), 255)
}

fn worse_status(left: Status, right: Status) -> Status {
    let rank = |status| match status {
        Status::Up => 0,
        Status::Unknown => 1,
        Status::Degraded => 2,
        Status::Down => 3,
    };
    if rank(right) > rank(left) {
        right
    } else {
        left
    }
}

pub(crate) fn port_logical_positions(
    scene: &Scene,
    projection: &Projection,
    node_index: NodeIndex,
) -> Vec<(PortIndex, crate::geometry::LogicalPoint)> {
    if scene
        .shared
        .snapshot
        .nodes
        .get(node_index as usize)
        .is_none()
    {
        return Vec::new();
    }
    let Some(position) = scene.dynamic.positions.get(node_index as usize) else {
        return Vec::new();
    };
    let ports = &scene.shared.ports_by_node[node_index as usize];
    if ports.is_empty() {
        return Vec::new();
    }
    let center = projection.world_to_logical(*position);
    let radius = projection.node_radius_logical();
    let mut markers = Vec::with_capacity(ports.len());
    for (offset, &port) in ports.iter().enumerate() {
        let angle = -std::f64::consts::FRAC_PI_2
            + std::f64::consts::TAU * offset as f64 / ports.len() as f64;
        let boundary_radius =
            shape_radius_at_angle(scene.node_outline_tier(node_index), angle, radius);
        markers.push((
            port,
            crate::geometry::LogicalPoint::new(
                center.x + angle.cos() * boundary_radius,
                center.y + angle.sin() * boundary_radius,
            ),
        ));
    }
    markers
}

fn crop_rgba(
    source: &[u8],
    source_width: u32,
    x_offset: u32,
    y_offset: u32,
    target_width: u32,
    target_height: u32,
) -> Vec<u8> {
    let source_stride = source_width as usize * 4;
    let target_stride = target_width as usize * 4;
    let mut output = vec![0u8; target_stride * target_height as usize];
    for row in 0..target_height as usize {
        let source_start = (y_offset as usize + row) * source_stride + x_offset as usize * 4;
        let source_end = source_start + target_stride;
        let target_start = row * target_stride;
        output[target_start..target_start + target_stride]
            .copy_from_slice(&source[source_start..source_end]);
    }
    output
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CacheStatus {
    Hit,
    Miss,
}

#[derive(Debug, Clone)]
pub struct CachedTile {
    pub tile: Arc<RenderedTile>,
    pub status: CacheStatus,
    pub raster_stats: Option<RasterStats>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CacheInsertOutcome {
    Inserted,
    Replaced,
    RejectedTooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TileCacheStats {
    pub bytes: usize,
    pub limit_bytes: usize,
    pub entries: usize,
    pub hits: usize,
    pub misses: usize,
    pub evictions: usize,
    pub invalidations: usize,
    pub rasterizations: usize,
    pub insertions: usize,
}

#[derive(Debug)]
struct CacheEntry {
    tile: Arc<RenderedTile>,
    last_used: u64,
}

#[derive(Debug)]
pub struct TileCache {
    limit_bytes: usize,
    entries: HashMap<crate::camera::TileContentKey, CacheEntry>,
    bytes: usize,
    next_tick: u64,
    hits: usize,
    misses: usize,
    evictions: usize,
    invalidations: usize,
    rasterizations: usize,
    insertions: usize,
}

impl Default for TileCache {
    fn default() -> Self {
        Self::new()
    }
}

impl TileCache {
    pub fn new() -> Self {
        Self::with_limit_bytes(DEFAULT_TILE_CACHE_LIMIT_BYTES)
    }

    pub fn with_limit_bytes(limit_bytes: usize) -> Self {
        Self {
            limit_bytes,
            entries: HashMap::new(),
            bytes: 0,
            next_tick: 1,
            hits: 0,
            misses: 0,
            evictions: 0,
            invalidations: 0,
            rasterizations: 0,
            insertions: 0,
        }
    }

    pub fn limit_bytes(&self) -> usize {
        self.limit_bytes
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn stats(&self) -> TileCacheStats {
        TileCacheStats {
            bytes: self.bytes,
            limit_bytes: self.limit_bytes,
            entries: self.entries.len(),
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
            invalidations: self.invalidations,
            rasterizations: self.rasterizations,
            insertions: self.insertions,
        }
    }

    pub fn get(&mut self, key: &crate::camera::TileContentKey) -> Option<Arc<RenderedTile>> {
        let tick = self.next_tick;
        self.next_tick = self.next_tick.wrapping_add(1);
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_used = tick;
            self.hits += 1;
            Some(Arc::clone(&entry.tile))
        } else {
            self.misses += 1;
            None
        }
    }

    pub fn get_or_rasterize(
        &mut self,
        scene: &Scene,
        projection: &Projection,
        coord: TileCoord,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<CachedTile, RenderError> {
        if cancel() {
            return Err(RenderError::Cancelled);
        }
        let key = projection.tile_key_with_cancel(scene, coord, cancel)?;
        if let Some(tile) = self.get(&key) {
            return Ok(CachedTile {
                tile,
                status: CacheStatus::Hit,
                raster_stats: None,
            });
        }
        let output = rasterize_tile_with_stats(scene, projection, coord, cancel)?;
        if cancel() {
            return Err(RenderError::Cancelled);
        }
        self.rasterizations += 1;
        let tile = Arc::new(output.tile);
        self.insert(key, Arc::clone(&tile))?;
        Ok(CachedTile {
            tile,
            status: CacheStatus::Miss,
            raster_stats: Some(output.stats),
        })
    }

    pub fn insert(
        &mut self,
        key: crate::camera::TileContentKey,
        tile: Arc<RenderedTile>,
    ) -> Result<CacheInsertOutcome, RenderError> {
        if key.coord != tile.coord {
            return Err(RenderError::CacheKeyMismatch);
        }
        let tile_bytes = tile.byte_len();
        let tick = self.next_tick;
        self.next_tick = self.next_tick.wrapping_add(1);

        if tile_bytes > self.limit_bytes {
            return Ok(CacheInsertOutcome::RejectedTooLarge);
        }
        let replaced = if let Some(previous) = self.entries.remove(&key) {
            self.bytes = self.bytes.saturating_sub(previous.tile.byte_len());
            true
        } else {
            false
        };
        while self.bytes.saturating_add(tile_bytes) > self.limit_bytes {
            let Some(evicted_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&evicted_key) {
                self.bytes = self.bytes.saturating_sub(evicted.tile.byte_len());
                self.evictions += 1;
            }
        }
        self.bytes += tile_bytes;
        self.entries.insert(
            key,
            CacheEntry {
                tile,
                last_used: tick,
            },
        );
        self.insertions += 1;
        Ok(if replaced {
            CacheInsertOutcome::Replaced
        } else {
            CacheInsertOutcome::Inserted
        })
    }

    pub fn invalidate_world_rects(
        &mut self,
        projection: &Projection,
        dirty_rects: &[WorldRect],
    ) -> usize {
        if dirty_rects.is_empty() || self.entries.is_empty() {
            return 0;
        }
        let zoom_bits = projection.camera().zoom.to_bits();
        let dpi_bits = projection.viewport().dpi_scale.to_bits();
        let margin = 12.0 / projection.camera().zoom;
        let expanded: Vec<WorldRect> = dirty_rects
            .iter()
            .filter(|rect| !rect.is_empty())
            .map(|rect| rect.expand(margin))
            .collect();
        let stale_keys: Vec<_> = self
            .entries
            .keys()
            .filter(|key| {
                key.zoom_bits == zoom_bits
                    && key.dpi_bits == dpi_bits
                    && expanded.iter().any(|rect| {
                        projection
                            .tile_content_bounds_world(key.coord)
                            .intersects(*rect)
                    })
            })
            .cloned()
            .collect();
        let mut removed = 0usize;
        for key in stale_keys {
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(entry.tile.byte_len());
                removed += 1;
            }
        }
        self.invalidations += removed;
        removed
    }

    pub fn invalidate_tile_coords(&mut self, coords: &[TileCoord]) -> usize {
        let mut removed = 0usize;
        let stale: Vec<_> = self
            .entries
            .keys()
            .filter(|key| coords.contains(&key.coord))
            .cloned()
            .collect();
        for key in stale {
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes = self.bytes.saturating_sub(entry.tile.byte_len());
                removed += 1;
            }
        }
        self.invalidations += removed;
        removed
    }

    pub fn clear(&mut self) {
        self.invalidations += self.entries.len();
        self.entries.clear();
        self.bytes = 0;
    }
}
