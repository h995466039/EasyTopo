use serde::Serialize;

use crate::camera::{Projection, ProjectionStats};
use crate::labels::{LabelLayout, LabelStats};
use crate::render::{RasterStats, TileCache, TileCacheStats};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RenderMetrics {
    pub projection: ProjectionStats,
    pub raster: RasterStats,
    pub labels: Option<LabelStats>,
    pub cache: Option<TileCacheStats>,
    pub label_count: usize,
    pub label_budget: usize,
}

impl RenderMetrics {
    pub fn new(
        projection: &Projection,
        raster: RasterStats,
        labels: Option<&LabelLayout>,
        cache: Option<&TileCache>,
    ) -> Self {
        let label_count = labels.map_or(0, |layout| layout.labels.len());
        let label_budget = labels.map_or(0, |layout| layout.stats.effective_budget);
        Self {
            projection: projection.stats(),
            raster,
            labels: labels.map(|layout| layout.stats.clone()),
            cache: cache.map(TileCache::stats),
            label_count,
            label_budget,
        }
    }
}
