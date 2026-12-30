mod aggregate;
mod camera;
mod error;
mod geometry;
mod labels;
mod metrics;
mod pick;
mod render;
mod scene;

pub use aggregate::{
    AggregateEdge, AggregateView, GridCellKey, PrimaryKind, PrimaryRepresentation, StatusHistogram,
};
pub use camera::{
    link_line_style_for_layer, node_radius_logical_for_zoom, node_shape_for_tier,
    node_shape_unit_points, Camera, DetailLevel, LinkLineStyle, NodeShape, Projection,
    ProjectionConfig, ProjectionStats, SimplificationReason, TileContentKey, TileCoord, TileRegion,
    Viewport,
};
pub use error::RenderError;
pub use geometry::{LogicalPoint, LogicalRect, LogicalSize, WorldRect};
pub use labels::{
    layout_labels, layout_labels_with_cancel, LabelBudget, LabelBudgetTier, LabelLayout,
    LabelPriority, LabelStats, ScreenLabel, LABEL_BUDGET_180, LABEL_BUDGET_400, LABEL_BUDGET_650,
    LABEL_BUDGET_80,
};
pub use metrics::RenderMetrics;
pub use pick::{
    pick_at, pick_at_default, pick_at_default_with_cancel, pick_at_with_cancel, pick_candidates,
    pick_candidates_with_cancel, AggregatePick, LinkPick, NodePick, PickHit, PortPick,
    DEFAULT_PICK_TOLERANCE_LOGICAL,
};
pub use render::{
    aggregate_radius_logical, rasterize_full, rasterize_full_with_stats, rasterize_overlay,
    rasterize_tile, rasterize_tile_with_stats, CacheInsertOutcome, CacheStatus, CachedTile,
    FullRasterOutput, RasterStats, RenderedImage, RenderedTile, TileCache, TileCacheStats,
    TileRasterOutput, DEFAULT_TILE_CACHE_LIMIT_BYTES, TILE_BYTES, TILE_PADDING, TILE_SIZE,
};
pub use scene::{LinkGeometry, PositionUpdateReport, Scene, SceneMetadata, SceneStats};

pub type WorldPoint = topo_core::Point;
