use std::collections::HashMap;

use serde::Serialize;
use topo_core::{NodeIndex, Status};

use crate::camera::{DetailLevel, Projection, AGGREGATE_OVERVIEW_MARGIN_LOGICAL};
use crate::error::RenderError;
use crate::geometry::{LogicalPoint, LogicalRect};
use crate::scene::Scene;

const REFERENCE_AREA_LOGICAL: f64 = 904.0 * 820.0;
const LABEL_HEIGHT_LOGICAL: f64 = 18.0;
const LABEL_CELL_LOGICAL: f64 = 64.0;
const LABEL_GAP_LOGICAL: f64 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LabelBudgetTier {
    Compact,
    Standard,
    Expanded,
    Full,
}

impl LabelBudgetTier {
    pub const fn base_budget(self) -> usize {
        match self {
            Self::Compact => 80,
            Self::Standard => 180,
            Self::Expanded => 400,
            Self::Full => 650,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LabelBudget {
    pub tier: LabelBudgetTier,
    pub base_budget: usize,
    pub effective_budget: usize,
    pub area_scale: f64,
}

impl LabelBudget {
    pub const fn from_tier(tier: LabelBudgetTier) -> Self {
        let budget = tier.base_budget();
        Self {
            tier,
            base_budget: budget,
            effective_budget: budget,
            area_scale: 1.0,
        }
    }

    pub fn scaled(tier: LabelBudgetTier, viewport_area_logical: f64) -> Self {
        let base = tier.base_budget();
        if !viewport_area_logical.is_finite() || viewport_area_logical <= 0.0 {
            return Self::from_tier(tier);
        }
        let area_scale = (viewport_area_logical / REFERENCE_AREA_LOGICAL).clamp(0.5, 1.5);
        let effective_budget = ((base as f64 * area_scale).round() as usize).max(1);
        Self {
            tier,
            base_budget: base,
            effective_budget,
            area_scale,
        }
    }

    pub const fn with_effective_budget(tier: LabelBudgetTier, effective_budget: usize) -> Self {
        Self {
            tier,
            base_budget: tier.base_budget(),
            effective_budget,
            area_scale: effective_budget as f64 / tier.base_budget() as f64,
        }
    }
}

pub const LABEL_BUDGET_80: LabelBudget = LabelBudget::from_tier(LabelBudgetTier::Compact);
pub const LABEL_BUDGET_180: LabelBudget = LabelBudget::from_tier(LabelBudgetTier::Standard);
pub const LABEL_BUDGET_400: LabelBudget = LabelBudget::from_tier(LabelBudgetTier::Expanded);
pub const LABEL_BUDGET_650: LabelBudget = LabelBudget::from_tier(LabelBudgetTier::Full);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum LabelPriority {
    Focused,
    Selected,
    Hovered,
    Abnormal,
    Normal,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScreenLabel {
    pub node_id: String,
    pub text: String,
    pub priority: LabelPriority,
    pub anchor_logical: LogicalPoint,
    pub rect_logical: LogicalRect,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LabelStats {
    pub tier: LabelBudgetTier,
    pub base_budget: usize,
    pub effective_budget: usize,
    pub actual: usize,
    pub candidates: usize,
    pub skipped_overlap: usize,
    pub skipped_budget: usize,
    pub area_scale: f64,
    pub detail_level: DetailLevel,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LabelLayout {
    pub labels: Vec<ScreenLabel>,
    pub stats: LabelStats,
}

pub fn layout_labels(
    scene: &Scene,
    projection: &Projection,
    focus_node: Option<&str>,
    budget: LabelBudget,
) -> LabelLayout {
    layout_labels_with_cancel(scene, projection, focus_node, budget, &|| false)
        .expect("non-cancellable label layout cannot be cancelled")
}

pub fn layout_labels_with_cancel(
    scene: &Scene,
    projection: &Projection,
    focus_node: Option<&str>,
    budget: LabelBudget,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<LabelLayout, RenderError> {
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    let viewport = LogicalRect::new(
        0.0,
        0.0,
        projection.viewport().logical_width,
        projection.viewport().logical_height,
    );
    let mut candidates = HashMap::<NodeIndex, LabelPriority>::new();
    if projection.detail_level() == DetailLevel::Overview {
        let view = scene.aggregate_view(
            projection.layer_mask_bits(),
            projection.camera().zoom,
            projection.folded_groups(),
            projection.excluded_node_indices(),
            cancel,
        )?;
        let viewport_world = world_rect_for_viewport_logical(projection, viewport);
        let query = viewport_world
            .expand((AGGREGATE_OVERVIEW_MARGIN_LOGICAL + 8.0) / projection.camera().zoom);
        for (offset, candidate) in view
            .representation_grid
            .query_rect(query)
            .into_iter()
            .enumerate()
        {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let Some(representation) = view.representations.get(candidate as usize) else {
                continue;
            };
            let anchor = projection.world_to_logical(representation.center_world);
            if !viewport
                .expand(AGGREGATE_OVERVIEW_MARGIN_LOGICAL)
                .contain_point(anchor)
            {
                continue;
            }
            if !representation.is_aggregate() {
                if let crate::aggregate::PrimaryKind::Node { node_index } = &representation.kind {
                    let node_index = *node_index;
                    candidates.entry(node_index).or_insert_with(|| {
                        label_priority(scene, projection, node_index, focus_node)
                    });
                }
            } else {
                for &node_index in &representation.member_indices {
                    let priority = label_priority(scene, projection, node_index, focus_node);
                    if priority <= LabelPriority::Abnormal {
                        candidates.entry(node_index).or_insert(priority);
                    }
                }
            }
        }
    } else {
        let viewport_world = world_rect_for_viewport_logical(projection, viewport);
        let query = viewport_world.expand(24.0 / projection.camera().zoom);
        for (offset, candidate) in scene
            .dynamic
            .node_grid
            .query_rect(query)
            .into_iter()
            .enumerate()
        {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            if !projection.node_draw_visible(candidate) {
                continue;
            }
            let Some(position) = scene.dynamic.positions.get(candidate as usize) else {
                continue;
            };
            let anchor = projection.world_to_logical(*position);
            if viewport.expand(24.0).contain_point(anchor) {
                candidates.insert(
                    candidate,
                    label_priority(scene, projection, candidate, focus_node),
                );
            }
        }
    }

    if let Some(focus_id) = focus_node {
        if let Some(node_index) = scene.node_index(focus_id) {
            if projection.node_draw_visible(node_index) {
                if let Some(position) = scene.node_position(node_index) {
                    let anchor = projection.world_to_logical(position);
                    if viewport.expand(24.0).contain_point(anchor) {
                        candidates.insert(node_index, LabelPriority::Focused);
                    }
                }
            }
        }
    }

    let candidate_count = candidates.len();
    let mut ordered: Vec<(NodeIndex, LabelPriority)> = candidates.into_iter().collect();
    ordered.sort_by(
        |(left_index, left_priority), (right_index, right_priority)| {
            left_priority
                .cmp(right_priority)
                .then_with(|| {
                    scene.snapshot().nodes[*left_index as usize]
                        .id
                        .cmp(&scene.snapshot().nodes[*right_index as usize].id)
                })
                .then(left_index.cmp(right_index))
        },
    );

    let mut labels = Vec::new();
    let mut occupied = OccupiedRects::default();
    let mut skipped_overlap = 0usize;
    let mut skipped_budget = 0usize;
    let node_radius = projection.node_radius_logical();
    for (position_in_order, (node_index, priority)) in ordered.into_iter().enumerate() {
        if position_in_order % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if labels.len() >= budget.effective_budget {
            skipped_budget = candidate_count.saturating_sub(position_in_order);
            break;
        }
        let Some(node) = scene.snapshot().nodes.get(node_index as usize) else {
            continue;
        };
        let Some(world_position) = scene.dynamic.positions.get(node_index as usize) else {
            continue;
        };
        let anchor = projection.world_to_logical(*world_position);
        let width = estimate_label_width(&node.name);
        let height = LABEL_HEIGHT_LOGICAL;
        let placements = label_placements(anchor, node_radius, width, height, viewport);
        let chosen = placements
            .into_iter()
            .find(|rect| !occupied.intersects(*rect, LABEL_GAP_LOGICAL));
        let Some(rect) = chosen else {
            skipped_overlap += 1;
            continue;
        };
        occupied.insert(rect, LABEL_GAP_LOGICAL);
        labels.push(ScreenLabel {
            node_id: node.id.clone(),
            text: node.name.clone(),
            priority,
            anchor_logical: anchor,
            rect_logical: rect,
        });
    }

    let actual = labels.len();
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    Ok(LabelLayout {
        labels,
        stats: LabelStats {
            tier: budget.tier,
            base_budget: budget.base_budget,
            effective_budget: budget.effective_budget,
            actual,
            candidates: candidate_count,
            skipped_overlap,
            skipped_budget,
            area_scale: budget.area_scale,
            detail_level: projection.detail_level(),
        },
    })
}

fn label_priority(
    scene: &Scene,
    projection: &Projection,
    node_index: NodeIndex,
    focus_node: Option<&str>,
) -> LabelPriority {
    let node = &scene.snapshot().nodes[node_index as usize];
    if focus_node == Some(node.id.as_str()) {
        LabelPriority::Focused
    } else if projection.node_selected(node_index) {
        LabelPriority::Selected
    } else if projection.node_hovered(node_index) {
        LabelPriority::Hovered
    } else if matches!(node.status, Status::Down | Status::Degraded) {
        LabelPriority::Abnormal
    } else {
        LabelPriority::Normal
    }
}

fn estimate_label_width(text: &str) -> f64 {
    let units: f64 = text
        .chars()
        .map(|character| if character.is_ascii() { 6.8 } else { 12.0 })
        .sum();
    (units + 8.0).ceil().max(24.0)
}

fn label_placements(
    anchor: LogicalPoint,
    node_radius: f64,
    width: f64,
    height: f64,
    viewport: LogicalRect,
) -> Vec<LogicalRect> {
    let gap = 6.0;
    let raw = [
        LogicalRect::new(
            anchor.x + node_radius + gap,
            anchor.y - height * 0.5,
            width,
            height,
        ),
        LogicalRect::new(
            anchor.x - node_radius - gap - width,
            anchor.y - height * 0.5,
            width,
            height,
        ),
        LogicalRect::new(
            anchor.x - width * 0.5,
            anchor.y - node_radius - gap - height,
            width,
            height,
        ),
        LogicalRect::new(
            anchor.x - width * 0.5,
            anchor.y + node_radius + gap,
            width,
            height,
        ),
    ];
    raw.into_iter()
        .filter_map(|rect| clamp_to_viewport(rect, viewport))
        .collect()
}

fn clamp_to_viewport(rect: LogicalRect, viewport: LogicalRect) -> Option<LogicalRect> {
    if rect.width > viewport.width || rect.height > viewport.height {
        return None;
    }
    let x = rect
        .x
        .clamp(viewport.min_x(), viewport.max_x() - rect.width);
    let y = rect
        .y
        .clamp(viewport.min_y(), viewport.max_y() - rect.height);
    Some(LogicalRect::new(x, y, rect.width, rect.height))
}

#[derive(Default)]
struct OccupiedRects {
    cells: HashMap<(i32, i32), Vec<LogicalRect>>,
}

impl OccupiedRects {
    fn intersects(&self, rect: LogicalRect, gap: f64) -> bool {
        let expanded = rect.expand(gap);
        for (x, y) in cell_range(expanded) {
            if let Some(rects) = self.cells.get(&(x, y)) {
                if rects.iter().any(|existing| existing.intersects(expanded)) {
                    return true;
                }
            }
        }
        false
    }

    fn insert(&mut self, rect: LogicalRect, gap: f64) {
        let expanded = rect.expand(gap);
        for (x, y) in cell_range(expanded) {
            self.cells.entry((x, y)).or_default().push(expanded);
        }
    }
}

fn cell_range(rect: LogicalRect) -> Vec<(i32, i32)> {
    let min_x = (rect.min_x() / LABEL_CELL_LOGICAL).floor() as i32;
    let max_x = (rect.max_x() / LABEL_CELL_LOGICAL).floor() as i32;
    let min_y = (rect.min_y() / LABEL_CELL_LOGICAL).floor() as i32;
    let max_y = (rect.max_y() / LABEL_CELL_LOGICAL).floor() as i32;
    let mut cells =
        Vec::with_capacity(((max_x - min_x + 1).max(1) * (max_y - min_y + 1).max(1)) as usize);
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            cells.push((x, y));
        }
    }
    cells
}

fn world_rect_for_viewport_logical(
    projection: &Projection,
    viewport: LogicalRect,
) -> crate::geometry::WorldRect {
    let min = projection.logical_to_world(LogicalPoint::new(viewport.min_x(), viewport.min_y()));
    let max = projection.logical_to_world(LogicalPoint::new(viewport.max_x(), viewport.max_y()));
    crate::geometry::WorldRect::new(min.x, min.y, max.x, max.y)
}
