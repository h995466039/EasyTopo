use std::collections::HashSet;

use iced::widget::canvas;
use iced::{Color, Point, Size};
use topo_core::datacom::{
    canonical_control_role, canonical_link_kind, canonical_plane, canonical_protection,
    canonical_protocol, canonical_redundancy_mode, canonical_redundancy_state, link_kind_label,
    plane_label, protection_label, protocol_label, redundancy_mode_label, redundancy_state_label,
    role_label, Datacom, LinkFacts, Membership,
};
use topo_core::{LinkIndex, NodeIndex, Point as WorldPoint};
use topo_render::{DetailLevel, Projection, Scene, WorldRect};

use super::datacom::{DATACOM_NAVY, DATACOM_NODE_BORDER};
use super::drag_overlay::PreparedDragLinks;
use super::{
    clipped_logical_segments, drag_delta_for_node, group_screen_rect, incident_source_badge_rect,
    moved_node_world_position, text, DragOverlay, GroupTitlePlacement, Hover, NodeLabelPlacement,
    ScreenRect, Selection, ViewTransform, CANVAS_BACKGROUND, HOVERED, INK, SECONDARY_INK, SELECTED,
};
use crate::analysis::IncidentAnalysis;
use crate::pipeline::GroupBox;

const FOCUS_ANNOTATION_MIN_ZOOM: f64 = 0.50;
const CORPUS_ANNOTATION_MIN_ZOOM: f64 = 0.65;
const SMALL_GRAPH_MAX_NODES: usize = 32;
const SMALL_GRAPH_MAX_LINKS: usize = 64;
const MAX_CORPUS_NODE_ANNOTATIONS: usize = 24;
const MAX_CORPUS_ROLE_ANNOTATIONS: usize = 16;
const MAX_FOCUS_NODE_ANNOTATIONS: usize = 6;
const MAX_LINK_ANNOTATIONS: usize = 24;
const MAX_REDUNDANCY_ROWS_PER_NODE: usize = 2;
const MAX_ROLE_CHARS: usize = 24;
const MAX_SCOPE_CHARS: usize = 24;
const NODE_ANNOTATION_FONT_SIZE: f32 = 10.5;
const LINK_ANNOTATION_FONT_SIZE: f32 = 10.0;
const NODE_ROW_HEIGHT: f64 = 17.0;
const LINK_HEIGHT: f64 = 18.0;
const ROW_GAP: f64 = 2.0;
const HORIZONTAL_PADDING: f64 = 8.0;
const CANVAS_MARGIN: f64 = 4.0;
const COLLISION_PADDING: f64 = 3.0;
const NODE_ANNOTATION_GAP: f64 = 4.0;
const NODE_LABEL_GAP: f64 = 4.0;
const ASCII_WIDTH_FACTOR: f64 = 0.64;
const NARROW_ASCII_WIDTH_FACTOR: f64 = 0.36;
const WIDE_ASCII_WIDTH_FACTOR: f64 = 0.90;
const SPACE_WIDTH_FACTOR: f64 = 0.32;
const SYMBOL_WIDTH_FACTOR: f64 = 0.52;
const PARALLEL_LINK_LANE_SPACING: f64 = LINK_HEIGHT + COLLISION_PADDING * 2.0;
const PARALLEL_LINK_MAX_LEADER_LENGTH: f64 = PARALLEL_LINK_LANE_SPACING * 1.5;
const LINK_LEADER_HALO_WIDTH: f32 = 4.0;
const LINK_LEADER_STROKE_WIDTH: f32 = 1.2;
const LINK_LEADER_DOT_HALO_RADIUS: f32 = 3.4;
const LINK_LEADER_DOT_RADIUS: f32 = 2.0;
const LINK_ARROW_FRACTION: f64 = 0.58;
const LINK_ARROW_CLEARANCE: f64 = 7.0;
const FOCUS_OCCUPANCY_RADIUS: f64 = 260.0;
const LARGE_GRAPH_NODE_OCCUPANCY_BUDGET: usize = 96;
const LARGE_GRAPH_LINK_NEIGHBOR_BUDGET: usize = 128;
const ZOOM_CONTROLS_SAFE_WIDTH: f64 = 160.0;
const ZOOM_CONTROLS_SAFE_HEIGHT: f64 = 34.0;
const ZOOM_CONTROLS_SAFE_MARGIN: f64 = 12.0;
const LINK_ANCHOR_FRACTIONS: [f64; 11] = [
    0.28, 0.72, 0.20, 0.80, 0.34, 0.66, 0.42, 0.58, 0.46, 0.54, 0.50,
];

pub(super) struct AnnotationContext<'a> {
    pub frame: &'a mut canvas::Frame<iced::Renderer>,
    pub scene: &'a Scene,
    pub projection: &'a Projection,
    pub transform: ViewTransform,
    pub groups: &'a [GroupBox],
    pub title_placements: &'a [GroupTitlePlacement],
    pub label_placements: &'a [NodeLabelPlacement],
    pub visible_nodes: &'a [NodeIndex],
    pub selection: &'a Selection,
    pub hover: &'a Hover,
    pub drag: Option<&'a DragOverlay>,
    pub prepared_drag_links: Option<&'a PreparedDragLinks>,
    pub incident: Option<&'a IncidentAnalysis>,
    pub simplify_gesture: bool,
    pub aggregate_view_active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AnnotationTone {
    Role,
    Redundancy,
    Ambiguous,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AnnotationRow {
    text: String,
    tone: AnnotationTone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LinkAnnotationSpec {
    text: String,
    priority: u8,
}

#[derive(Clone, Debug)]
struct LinkCandidate {
    link_index: LinkIndex,
    selected: bool,
    hovered: bool,
    spec: LinkAnnotationSpec,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ParallelLinkLane {
    ordinal: usize,
    count: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct PlacedNodeAnnotation {
    node_index: NodeIndex,
    texts: Vec<String>,
    rect: ScreenRect,
}

#[derive(Clone, Debug, PartialEq)]
struct PlacedLinkAnnotation {
    link_index: LinkIndex,
    text: String,
    rect: ScreenRect,
    anchor: Point,
    leader: Option<[Point; 2]>,
    bridges_paths: bool,
}

#[derive(Default)]
struct AnnotationReport {
    nodes: Vec<PlacedNodeAnnotation>,
    links: Vec<PlacedLinkAnnotation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NodeAnnotationPhase {
    Redundancy,
    Role,
}

#[derive(Default)]
struct OccupiedRects {
    rects: Vec<ScreenRect>,
    fixed_rects: Vec<ScreenRect>,
    leader_rects: Vec<ScreenRect>,
    segments: Vec<[Point; 2]>,
}

impl OccupiedRects {
    fn insert(&mut self, rect: ScreenRect) {
        self.rects.push(rect);
        self.leader_rects.push(rect);
    }

    fn insert_badge_only(&mut self, rect: ScreenRect) {
        self.rects.push(rect);
    }

    fn insert_fixed_obstacle(&mut self, rect: ScreenRect) {
        self.fixed_rects.push(rect);
    }

    fn insert_segment(&mut self, segment: [Point; 2]) {
        self.segments.push(segment);
    }

    fn intersects(&self, rect: ScreenRect, padding: f64) -> bool {
        self.rects
            .iter()
            .chain(self.fixed_rects.iter())
            .any(|existing| existing.intersects_padded(rect, padding))
            || self
                .segments
                .iter()
                .any(|existing| segment_intersects_rect(*existing, rect, padding))
    }

    fn intersects_segment(&self, segment: [Point; 2], padding: f64) -> bool {
        self.leader_rects
            .iter()
            .chain(self.fixed_rects.iter())
            .any(|existing| segment_intersects_rect(segment, *existing, padding))
            || self
                .segments
                .iter()
                .any(|existing| segment_distance(segment, *existing) <= padding)
    }
}

#[derive(Clone, Debug)]
struct RenderedLinkPath {
    link_index: LinkIndex,
    endpoint_pair: (NodeIndex, NodeIndex),
    annotated: bool,
    bounds: ScreenRect,
    segments: Vec<[Point; 2]>,
}

pub(super) fn draw_annotations_with_source_marker(
    context: AnnotationContext<'_>,
    source_marker: Option<ScreenRect>,
) {
    let _ = draw_annotations_report_impl(context, Some(source_marker));
}

#[cfg(test)]
fn draw_annotations_report(context: AnnotationContext<'_>) -> AnnotationReport {
    draw_annotations_report_impl(context, None)
}

fn draw_annotations_report_impl(
    mut context: AnnotationContext<'_>,
    cached_source_marker: Option<Option<ScreenRect>>,
) -> AnnotationReport {
    let mut report = AnnotationReport::default();
    if !context.scene.datacom().has_data()
        || context.aggregate_view_active
        || !context.frame.width().is_finite()
        || !context.frame.height().is_finite()
        || context.frame.width() <= 0.0
        || context.frame.height() <= 0.0
    {
        return report;
    }
    let zoom = context.transform.camera.zoom;
    if zoom < FOCUS_ANNOTATION_MIN_ZOOM {
        return report;
    }

    let snapshot = context.scene.snapshot();
    let small_graph = snapshot.nodes.len() <= SMALL_GRAPH_MAX_NODES
        && snapshot.links.len() <= SMALL_GRAPH_MAX_LINKS;
    let corpus_enabled =
        small_graph && zoom >= CORPUS_ANNOTATION_MIN_ZOOM && !context.simplify_gesture;
    let focus_nodes = focused_node_indices(&context);
    let focus_links = focused_link_indices(&context);
    if !annotations_need_occupied_rects(corpus_enabled, &focus_nodes, &focus_links) {
        return report;
    }
    let source_marker = if let Some(rect) = cached_source_marker {
        rect
    } else {
        context.incident.and_then(|incident| {
            incident_source_badge_rect(
                context.scene,
                context.projection,
                context.transform,
                incident,
                context.frame.width(),
                context.frame.height(),
                context.title_placements,
                context.drag,
            )
        })
    };
    let mut occupied = base_occupied_rects_with_source(
        &context,
        small_graph,
        &focus_nodes,
        &focus_links,
        source_marker,
    );

    if context.drag.is_none() {
        draw_node_annotations(
            &mut context,
            corpus_enabled,
            NodeAnnotationPhase::Redundancy,
            &focus_nodes,
            &mut occupied,
            &mut report.nodes,
        );
    }
    report.links = draw_link_annotations(&mut context, corpus_enabled, small_graph, &mut occupied);
    if context.drag.is_none() {
        draw_node_annotations(
            &mut context,
            corpus_enabled,
            NodeAnnotationPhase::Role,
            &focus_nodes,
            &mut occupied,
            &mut report.nodes,
        );
    }
    report
}

fn annotations_need_occupied_rects(
    corpus_enabled: bool,
    focus_nodes: &[NodeIndex],
    focus_links: &[LinkIndex],
) -> bool {
    corpus_enabled || !focus_nodes.is_empty() || !focus_links.is_empty()
}

#[cfg(test)]
fn base_occupied_rects(
    context: &AnnotationContext<'_>,
    small_graph: bool,
    focus_nodes: &[NodeIndex],
    focus_links: &[LinkIndex],
) -> OccupiedRects {
    let source_marker = context.incident.and_then(|incident| {
        incident_source_badge_rect(
            context.scene,
            context.projection,
            context.transform,
            incident,
            context.frame.width(),
            context.frame.height(),
            context.title_placements,
            context.drag,
        )
    });
    base_occupied_rects_with_source(
        context,
        small_graph,
        focus_nodes,
        focus_links,
        source_marker,
    )
}

fn base_occupied_rects_with_source(
    context: &AnnotationContext<'_>,
    small_graph: bool,
    focus_nodes: &[NodeIndex],
    focus_links: &[LinkIndex],
    source_marker: Option<ScreenRect>,
) -> OccupiedRects {
    let mut occupied = OccupiedRects::default();
    for placement in context.label_placements {
        occupied.insert(placement.rect);
    }
    for placement in context.title_placements {
        occupied.insert(placement.rect);
    }
    if let Some(rect) = source_marker {
        occupied.insert(rect);
    }
    occupied.insert_fixed_obstacle(zoom_controls_safe_rect(
        context.frame.width(),
        context.frame.height(),
    ));

    let style = super::NodeRenderStyle::from_zoom(context.transform.camera.zoom);
    let port_clearance = if context.projection.detail_level() == DetailLevel::Inspection {
        12.0
    } else {
        8.0
    };
    let node_reserve = f64::from(style.radius) + port_clearance;
    let focus_anchors = if small_graph {
        Vec::new()
    } else {
        annotation_focus_anchors(context, focus_nodes, focus_links)
    };
    let mut local_node_obstacles = 0_usize;
    for &node_index in context.visible_nodes {
        if !small_graph && local_node_obstacles >= LARGE_GRAPH_NODE_OCCUPANCY_BUDGET {
            break;
        }
        let Some(position) = context.scene.node_position(node_index) else {
            continue;
        };
        let center = context.transform.world_to_logical(position);
        if !center.x.is_finite() || !center.y.is_finite() {
            continue;
        }
        if !small_graph
            && !focus_anchors
                .iter()
                .any(|&anchor| point_within_radius(center, anchor, FOCUS_OCCUPANCY_RADIUS))
        {
            continue;
        }
        occupied.insert(ScreenRect {
            min_x: center.x - node_reserve,
            min_y: center.y - node_reserve,
            max_x: center.x + node_reserve,
            max_y: center.y + node_reserve,
        });
        if !small_graph {
            local_node_obstacles += 1;
        }
    }
    if let Some(drag) = context.drag {
        for &node_index in &drag.moving_nodes {
            if !context.projection.node_filter_visible(node_index) {
                continue;
            }
            let Some(position) = context.scene.node_position(node_index) else {
                continue;
            };
            let moved = WorldPoint::new(
                position.x + drag.delta_world.x,
                position.y + drag.delta_world.y,
            );
            let center = context.transform.world_to_logical(moved);
            if !center.x.is_finite() || !center.y.is_finite() {
                continue;
            }
            occupied.insert(ScreenRect {
                min_x: center.x - node_reserve,
                min_y: center.y - node_reserve,
                max_x: center.x + node_reserve,
                max_y: center.y + node_reserve,
            });
        }
    }
    let snapshot = context.scene.snapshot();
    let arrow_links = if small_graph {
        (0..snapshot.links.len() as LinkIndex).collect::<Vec<_>>()
    } else {
        focus_links.to_vec()
    };
    for link_index in arrow_links {
        let Some(link) = snapshot.links.get(link_index as usize) else {
            continue;
        };
        if link.direction != topo_core::Direction::Forward {
            continue;
        }
        let segments = link_annotation_segments(context, link_index);
        let Some(anchor) = point_along_segments(&segments, LINK_ARROW_FRACTION) else {
            continue;
        };
        occupied.insert_badge_only(ScreenRect {
            min_x: f64::from(anchor.x) - LINK_ARROW_CLEARANCE,
            min_y: f64::from(anchor.y) - LINK_ARROW_CLEARANCE,
            max_x: f64::from(anchor.x) + LINK_ARROW_CLEARANCE,
            max_y: f64::from(anchor.y) + LINK_ARROW_CLEARANCE,
        });
    }
    occupied
}

fn zoom_controls_safe_rect(frame_width: f32, frame_height: f32) -> ScreenRect {
    let width = f64::from(frame_width);
    let height = f64::from(frame_height);
    ScreenRect {
        min_x: (width - ZOOM_CONTROLS_SAFE_MARGIN - ZOOM_CONTROLS_SAFE_WIDTH).max(0.0),
        min_y: (height - ZOOM_CONTROLS_SAFE_MARGIN - ZOOM_CONTROLS_SAFE_HEIGHT).max(0.0),
        max_x: width,
        max_y: height,
    }
}

fn annotation_focus_anchors(
    context: &AnnotationContext<'_>,
    focus_nodes: &[NodeIndex],
    focus_links: &[LinkIndex],
) -> Vec<Point> {
    let mut anchors = Vec::new();
    for &node_index in focus_nodes {
        if !context.projection.node_filter_visible(node_index)
            || (!context.projection.node_draw_visible(node_index)
                && drag_delta_for_node(context.drag, node_index).is_none())
        {
            continue;
        }
        let Some(position) = moved_node_world_position(context.scene, node_index, context.drag)
        else {
            continue;
        };
        let center = context.transform.world_to_logical(position);
        if center.x.is_finite() && center.y.is_finite() {
            anchors.push(Point::new(center.x as f32, center.y as f32));
        }
    }
    for &link_index in focus_links {
        let segments = link_annotation_segments(context, link_index);
        for fraction in [0.28, 0.5, 0.72] {
            if let Some(anchor) = segment_anchor_along(&segments, fraction) {
                anchors.push(anchor.point);
            }
        }
    }
    anchors
}

fn point_within_radius(left: topo_render::LogicalPoint, right: Point, radius: f64) -> bool {
    let delta_x = left.x - f64::from(right.x);
    let delta_y = left.y - f64::from(right.y);
    delta_x * delta_x + delta_y * delta_y <= radius * radius
}

fn draw_node_annotations(
    context: &mut AnnotationContext<'_>,
    corpus_enabled: bool,
    phase: NodeAnnotationPhase,
    focus: &[NodeIndex],
    occupied: &mut OccupiedRects,
    placed: &mut Vec<PlacedNodeAnnotation>,
) {
    let datacom = context.scene.datacom();
    let mut candidates = Vec::<(NodeIndex, Vec<AnnotationRow>)>::new();

    for &node_index in focus {
        if !node_annotation_allowed(context, node_index, true) {
            continue;
        }
        let Some(rows) = node_annotation_rows_for_phase(datacom, node_index, phase) else {
            continue;
        };
        candidates.push((node_index, rows));
    }

    if corpus_enabled && context.incident.is_none() {
        let focus_set = focus.iter().copied().collect::<HashSet<_>>();
        let mut corpus_candidates = Vec::new();
        for &node_index in context.visible_nodes {
            if focus_set.contains(&node_index)
                || !node_annotation_allowed(context, node_index, false)
            {
                continue;
            }
            if phase == NodeAnnotationPhase::Role
                && placed
                    .iter()
                    .any(|annotation| annotation.node_index == node_index)
            {
                continue;
            }
            let Some(rows) = node_annotation_rows_for_phase(datacom, node_index, phase) else {
                continue;
            };
            corpus_candidates.push((node_index, rows));
        }
        let snapshot = context.scene.snapshot();
        corpus_candidates.sort_by(|left, right| {
            snapshot.nodes[left.0 as usize]
                .id
                .cmp(&snapshot.nodes[right.0 as usize].id)
        });
        candidates.extend(corpus_candidates);
    }

    let limit = if corpus_enabled {
        match phase {
            NodeAnnotationPhase::Redundancy => MAX_CORPUS_NODE_ANNOTATIONS,
            NodeAnnotationPhase::Role => MAX_CORPUS_ROLE_ANNOTATIONS,
        }
    } else {
        MAX_FOCUS_NODE_ANNOTATIONS
    };
    for (node_index, rows) in candidates.into_iter().take(limit) {
        if let Some(annotation) = draw_node_annotation(context, node_index, &rows, phase, occupied)
        {
            placed.push(annotation);
        }
    }
}

fn node_annotation_rows_for_phase(
    datacom: &Datacom,
    node_index: NodeIndex,
    phase: NodeAnnotationPhase,
) -> Option<Vec<AnnotationRow>> {
    let rows = node_annotation_rows(datacom, node_index)?;
    let filtered = rows
        .into_iter()
        .filter(|row| match phase {
            NodeAnnotationPhase::Redundancy => row.tone != AnnotationTone::Role,
            NodeAnnotationPhase::Role => row.tone == AnnotationTone::Role,
        })
        .collect::<Vec<_>>();
    (!filtered.is_empty()).then_some(filtered)
}

fn focused_node_indices(context: &AnnotationContext<'_>) -> Vec<NodeIndex> {
    let mut indices = Vec::with_capacity(MAX_FOCUS_NODE_ANNOTATIONS);
    let mut seen = HashSet::with_capacity(MAX_FOCUS_NODE_ANNOTATIONS);
    if let Hover::Node { id } = context.hover {
        push_focused_node_index(context.scene, id, &mut indices, &mut seen);
    }
    let selection_scan_limit = MAX_FOCUS_NODE_ANNOTATIONS + 1;
    match context.selection {
        Selection::Node { id } => {
            push_focused_node_index(context.scene, id, &mut indices, &mut seen);
        }
        Selection::Nodes { ids: selected } => {
            for id in selected.iter().take(selection_scan_limit) {
                if indices.len() >= MAX_FOCUS_NODE_ANNOTATIONS {
                    break;
                }
                push_focused_node_index(context.scene, id, &mut indices, &mut seen);
            }
        }
        Selection::Group { member_ids, .. } => {
            for id in member_ids.iter().take(selection_scan_limit) {
                if indices.len() >= MAX_FOCUS_NODE_ANNOTATIONS {
                    break;
                }
                push_focused_node_index(context.scene, id, &mut indices, &mut seen);
            }
        }
        Selection::Aggregate { member_ids, .. } => {
            for id in member_ids.iter().take(selection_scan_limit) {
                if indices.len() >= MAX_FOCUS_NODE_ANNOTATIONS {
                    break;
                }
                push_focused_node_index(context.scene, id, &mut indices, &mut seen);
            }
        }
        Selection::None | Selection::Link { .. } | Selection::Port { .. } => {}
    }
    indices
}

fn push_focused_node_index(
    scene: &Scene,
    id: &str,
    indices: &mut Vec<NodeIndex>,
    seen: &mut HashSet<NodeIndex>,
) {
    if indices.len() >= MAX_FOCUS_NODE_ANNOTATIONS {
        return;
    }
    let Some(index) = scene.node_index(id) else {
        return;
    };
    if seen.insert(index) {
        indices.push(index);
    }
}

fn focused_link_indices(context: &AnnotationContext<'_>) -> Vec<LinkIndex> {
    let mut indices = Vec::with_capacity(2);
    for id in [
        match context.selection {
            Selection::Link { id } => Some(id.as_str()),
            _ => None,
        },
        match context.hover {
            Hover::Link { id } => Some(id.as_str()),
            _ => None,
        },
    ]
    .into_iter()
    .flatten()
    {
        let Some(index) = context.scene.link_index(id) else {
            continue;
        };
        if !indices.contains(&index) {
            indices.push(index);
        }
    }
    indices
}

fn node_annotation_allowed(
    context: &AnnotationContext<'_>,
    node_index: NodeIndex,
    focused: bool,
) -> bool {
    if context.drag.is_some()
        || !context.projection.node_draw_visible(node_index)
        || !focused && context.simplify_gesture
    {
        return false;
    }
    let Some(incident) = context.incident else {
        return true;
    };
    let Some(node) = context.scene.snapshot().nodes.get(node_index as usize) else {
        return false;
    };
    node.layers.bits() & incident.layers.bits() != 0
        && incident.affected_nodes.contains(&node_index)
}

fn draw_node_annotation(
    context: &mut AnnotationContext<'_>,
    node_index: NodeIndex,
    rows: &[AnnotationRow],
    phase: NodeAnnotationPhase,
    occupied: &mut OccupiedRects,
) -> Option<PlacedNodeAnnotation> {
    if rows.is_empty() {
        return None;
    }
    let position = context.scene.node_position(node_index)?;
    let anchor = context.transform.world_to_logical(position);
    let anchor = Point::new(anchor.x as f32, anchor.y as f32);
    let style = super::NodeRenderStyle::from_zoom(context.transform.camera.zoom);
    let node_reserve = match context.projection.detail_level() {
        DetailLevel::Inspection => style.radius + 12.0,
        _ => style.radius + 8.0,
    };
    let row_widths = rows
        .iter()
        .map(|row| annotation_badge_width(&row.text, NODE_ANNOTATION_FONT_SIZE))
        .collect::<Vec<_>>();
    let width = row_widths.iter().copied().fold(0.0_f64, f64::max);
    let height =
        rows.len() as f64 * NODE_ROW_HEIGHT + rows.len().saturating_sub(1) as f64 * ROW_GAP;
    let canvas_bounds = canvas_bounds(context.frame);
    let preferred =
        preferred_group_bounds(context.groups, context.transform, anchor, canvas_bounds);
    let label_rect = context
        .label_placements
        .iter()
        .find(|placement| placement.node_index == node_index)
        .map(|placement| placement.rect);
    let rect = choose_node_annotation_rect(
        anchor,
        width,
        height,
        f64::from(node_reserve),
        label_rect,
        preferred,
        canvas_bounds,
        occupied,
        phase == NodeAnnotationPhase::Redundancy,
    )?;

    let node_id = context.scene.snapshot().nodes[node_index as usize]
        .id
        .as_str();
    let selected = matches!(
        context.selection,
        Selection::Node { id } if id.as_str() == node_id
    ) || matches!(
        context.selection,
        Selection::Nodes { ids } if ids.iter().any(|id| id == node_id)
    );
    let hovered = matches!(
        context.hover,
        Hover::Node { id } if id.as_str() == node_id
    );

    for (row_index, (row, row_width)) in rows.iter().zip(row_widths).enumerate() {
        let row_rect = node_annotation_row_rect(rect, row_width, row_index);
        let (fill, border, text_color) = annotation_palette(row.tone, selected, hovered);
        draw_badge(
            &mut *context.frame,
            row_rect,
            &row.text,
            NODE_ANNOTATION_FONT_SIZE,
            fill,
            border,
            text_color,
            if selected { 1.2 } else { 0.85 },
        );
    }
    occupied.insert(rect);
    Some(PlacedNodeAnnotation {
        node_index,
        texts: rows.iter().map(|row| row.text.clone()).collect(),
        rect,
    })
}

fn node_annotation_row_rect(rect: ScreenRect, row_width: f64, row_index: usize) -> ScreenRect {
    let row_min_x = (rect.min_x + rect.max_x - row_width) * 0.5;
    let row_min_y = rect.min_y + row_index as f64 * (NODE_ROW_HEIGHT + ROW_GAP);
    ScreenRect {
        min_x: row_min_x,
        min_y: row_min_y,
        max_x: row_min_x + row_width,
        max_y: row_min_y + NODE_ROW_HEIGHT,
    }
}

#[allow(clippy::too_many_arguments)]
fn choose_node_annotation_rect(
    anchor: Point,
    width: f64,
    height: f64,
    node_reserve: f64,
    label_rect: Option<ScreenRect>,
    preferred_bounds: Option<ScreenRect>,
    canvas_bounds: ScreenRect,
    occupied: &OccupiedRects,
    name_axis_only: bool,
) -> Option<ScreenRect> {
    if let Some(label) = label_rect {
        let centered_x = (label.min_x + label.max_x) * 0.5 - width * 0.5;
        let centered_y = (label.min_y + label.max_y) * 0.5 - height * 0.5;
        let candidates = [
            ScreenRect {
                min_x: centered_x,
                min_y: label.min_y - NODE_LABEL_GAP - height,
                max_x: centered_x + width,
                max_y: label.min_y - NODE_LABEL_GAP,
            },
            ScreenRect {
                min_x: centered_x,
                min_y: label.max_y + NODE_LABEL_GAP,
                max_x: centered_x + width,
                max_y: label.max_y + NODE_LABEL_GAP + height,
            },
            ScreenRect {
                min_x: label.min_x,
                min_y: label.min_y - NODE_LABEL_GAP - height,
                max_x: label.min_x + width,
                max_y: label.min_y - NODE_LABEL_GAP,
            },
            ScreenRect {
                min_x: label.min_x,
                min_y: label.max_y + NODE_LABEL_GAP,
                max_x: label.min_x + width,
                max_y: label.max_y + NODE_LABEL_GAP + height,
            },
            ScreenRect {
                min_x: label.min_x - NODE_LABEL_GAP - width,
                min_y: centered_y,
                max_x: label.min_x - NODE_LABEL_GAP,
                max_y: centered_y + height,
            },
            ScreenRect {
                min_x: label.max_x + NODE_LABEL_GAP,
                min_y: centered_y,
                max_x: label.max_x + NODE_LABEL_GAP + width,
                max_y: centered_y + height,
            },
        ];
        let candidate_count = if name_axis_only { 2 } else { candidates.len() };
        let mut allowed_scopes = Vec::new();
        if let Some(preferred) = preferred_bounds {
            allowed_scopes.push(preferred);
        }
        allowed_scopes.push(canvas_bounds);
        for allowed in allowed_scopes {
            for candidate in candidates.into_iter().take(candidate_count) {
                if allowed.contains_rect(candidate)
                    && !occupied.intersects(candidate, COLLISION_PADDING)
                {
                    return Some(candidate);
                }
            }
        }
        if name_axis_only {
            return None;
        }
    }
    choose_annotation_rect(
        anchor,
        width,
        height,
        node_reserve,
        preferred_bounds,
        canvas_bounds,
        occupied,
    )
}

fn preferred_group_bounds(
    groups: &[GroupBox],
    transform: ViewTransform,
    anchor: Point,
    canvas_bounds: ScreenRect,
) -> Option<ScreenRect> {
    groups
        .iter()
        .filter(|group| !group.member_ids.is_empty())
        .filter_map(|group| group_screen_rect(group, transform, topo_core::Point::new(0.0, 0.0)))
        .filter(|rect| rect.contains(anchor))
        .filter_map(|rect| rect.inset(5.0))
        .filter_map(|rect| rect.intersection(canvas_bounds))
        .min_by(|left, right| {
            let left_area = (left.max_x - left.min_x) * (left.max_y - left.min_y);
            let right_area = (right.max_x - right.min_x) * (right.max_y - right.min_y);
            left_area.total_cmp(&right_area)
        })
}

fn choose_annotation_rect(
    anchor: Point,
    width: f64,
    height: f64,
    node_reserve: f64,
    preferred_bounds: Option<ScreenRect>,
    canvas_bounds: ScreenRect,
    occupied: &OccupiedRects,
) -> Option<ScreenRect> {
    let distance = node_reserve + NODE_ANNOTATION_GAP;
    let anchor_x = f64::from(anchor.x);
    let anchor_y = f64::from(anchor.y);
    let candidates = [
        centered_rect(anchor_x + distance, anchor_y - height * 0.5, width, height),
        centered_rect(
            anchor_x - distance - width,
            anchor_y - height * 0.5,
            width,
            height,
        ),
        centered_rect(anchor_x - width * 0.5, anchor_y + distance, width, height),
        centered_rect(
            anchor_x - width * 0.5,
            anchor_y - distance - height,
            width,
            height,
        ),
        centered_rect(anchor_x + distance, anchor_y + distance, width, height),
        centered_rect(
            anchor_x - distance - width,
            anchor_y + distance,
            width,
            height,
        ),
        centered_rect(
            anchor_x + distance,
            anchor_y - distance - height,
            width,
            height,
        ),
        centered_rect(
            anchor_x - distance - width,
            anchor_y - distance - height,
            width,
            height,
        ),
    ];
    let mut allowed_scopes = Vec::new();
    if let Some(preferred) = preferred_bounds {
        allowed_scopes.push(preferred);
    }
    allowed_scopes.push(canvas_bounds);
    for allowed in allowed_scopes {
        for candidate in candidates {
            if allowed.contains_rect(candidate)
                && !occupied.intersects(candidate, COLLISION_PADDING)
            {
                return Some(candidate);
            }
        }
    }
    None
}

fn centered_rect(min_x: f64, min_y: f64, width: f64, height: f64) -> ScreenRect {
    ScreenRect {
        min_x,
        min_y,
        max_x: min_x + width,
        max_y: min_y + height,
    }
}

fn draw_link_annotations(
    context: &mut AnnotationContext<'_>,
    corpus_enabled: bool,
    small_graph: bool,
    occupied: &mut OccupiedRects,
) -> Vec<PlacedLinkAnnotation> {
    let candidates = link_candidates(context, corpus_enabled);
    if candidates.is_empty() {
        return Vec::new();
    }
    let link_paths = rendered_link_paths(context, &candidates, small_graph);
    let endpoint_pairs = candidates
        .iter()
        .map(|candidate| link_endpoint_pair(context.scene, candidate.link_index))
        .collect::<Vec<_>>();
    let parallel_bundles = parallel_bundles(&link_paths);
    let lanes = candidates
        .iter()
        .enumerate()
        .map(|(candidate_index, candidate)| {
            let bundle_indices = endpoint_pairs[candidate_index]
                .and_then(|pair| {
                    parallel_bundles
                        .iter()
                        .find(|(bundled_pair, _)| *bundled_pair == pair)
                        .map(|(_, indices)| indices.as_slice())
                })
                .unwrap_or(&[]);
            parallel_link_lane(&link_paths, bundle_indices, candidate.link_index)
        })
        .collect::<Vec<_>>();
    let canvas_bounds = canvas_bounds(context.frame);
    let mut drawn = 0;
    let mut drawn_summaries = Vec::<(String, Point)>::new();
    let mut seen_pairs = HashSet::<(NodeIndex, NodeIndex, String)>::new();
    let mut placed_annotations = Vec::new();

    for (candidate_index, candidate) in candidates.iter().enumerate() {
        if drawn >= MAX_LINK_ANNOTATIONS {
            break;
        }
        let lane = lanes[candidate_index];
        let Some(geometry) = context.scene.link_geometry(candidate.link_index) else {
            continue;
        };
        let Some(link) = context
            .scene
            .snapshot()
            .links
            .get(candidate.link_index as usize)
        else {
            continue;
        };
        if let Some(incident) = context.incident {
            if !incident.layers.contains(link.layer)
                || !incident.affected_links.contains(&candidate.link_index)
            {
                continue;
            }
        }

        let endpoint_pair = endpoint_pairs[candidate_index].unwrap_or((
            geometry.source_node.min(geometry.target_node),
            geometry.source_node.max(geometry.target_node),
        ));
        let bundle_indices = parallel_bundles
            .iter()
            .find(|(bundled_pair, _)| *bundled_pair == endpoint_pair)
            .map(|(_, indices)| indices.as_slice())
            .unwrap_or(&[]);
        let Some(path_index) = link_paths
            .iter()
            .position(|path| path.link_index == candidate.link_index)
        else {
            continue;
        };
        let segments = link_paths[path_index].segments.as_slice();
        if segments.is_empty() {
            continue;
        }

        let pair = (
            endpoint_pair.0,
            endpoint_pair.1,
            candidate.spec.text.clone(),
        );
        if !candidate.selected && seen_pairs.contains(&pair) {
            continue;
        }
        seen_pairs.insert(pair);

        let width = annotation_badge_width(&candidate.spec.text, LINK_ANNOTATION_FONT_SIZE);
        let mut placed = None;
        let orientation = segment_path_orientation(segments);
        'placement: for pass in LINK_PLACEMENT_PASSES {
            for offset in link_annotation_offsets(lane) {
                for fraction in LINK_ANCHOR_FRACTIONS {
                    let Some(segment_anchor) = segment_anchor_along(segments, fraction) else {
                        continue;
                    };
                    let normal_offset = offset * orientation;
                    let anchor = Point::new(
                        (f64::from(segment_anchor.point.x)
                            + segment_anchor.normal_x * normal_offset)
                            as f32,
                        (f64::from(segment_anchor.point.y)
                            + segment_anchor.normal_y * normal_offset)
                            as f32,
                    );
                    let rect = centered_rect(
                        f64::from(anchor.x) - width * 0.5,
                        f64::from(anchor.y) - LINK_HEIGHT * 0.5,
                        width,
                        LINK_HEIGHT,
                    );
                    if !canvas_bounds.contains_rect(rect)
                        || occupied.intersects(rect, COLLISION_PADDING)
                        || drawn_summaries.iter().any(|(existing, existing_anchor)| {
                            existing == &candidate.spec.text
                                && f64::from(existing_anchor.x - anchor.x)
                                    .hypot(f64::from(existing_anchor.y - anchor.y))
                                    < 64.0
                        })
                    {
                        continue;
                    }
                    let rect_crosses_parallel = bundle_indices.iter().any(|&index| {
                        index != path_index
                            && path_intersects_rect(&link_paths[index], rect, COLLISION_PADDING)
                    });
                    if rect_crosses_parallel {
                        continue;
                    }
                    let rect_crosses_unrelated =
                        link_paths.iter().enumerate().any(|(index, path)| {
                            index != path_index
                                && !bundle_indices.contains(&index)
                                && path_intersects_rect(path, rect, COLLISION_PADDING)
                        });
                    let leader = link_annotation_leader(segment_anchor.point, rect);
                    if leader.is_some_and(|leader| {
                        segment_length(leader) > PARALLEL_LINK_MAX_LEADER_LENGTH
                            || occupied.intersects_segment(leader, 1.0)
                    }) {
                        continue;
                    }
                    let leader_crosses_parallel = leader.is_some_and(|leader| {
                        bundle_indices.iter().any(|&index| {
                            index != path_index
                                && path_intersects_segment(
                                    &link_paths[index],
                                    leader,
                                    COLLISION_PADDING,
                                )
                        })
                    });
                    let leader_crosses_unrelated = leader.is_some_and(|leader| {
                        link_paths.iter().enumerate().any(|(index, path)| {
                            index != path_index
                                && !bundle_indices.contains(&index)
                                && path_intersects_segment(path, leader, COLLISION_PADDING)
                        })
                    });
                    let allowed = match pass {
                        LinkPlacementPass::Clean => {
                            !rect_crosses_unrelated
                                && !leader_crosses_parallel
                                && !leader_crosses_unrelated
                        }
                        LinkPlacementPass::BridgeParallel => {
                            !rect_crosses_unrelated && !leader_crosses_unrelated
                        }
                        LinkPlacementPass::BridgeAny => !rect_crosses_unrelated,
                        LinkPlacementPass::AllowUnrelatedOverlap => true,
                    };
                    if !allowed {
                        continue;
                    }
                    placed = Some((
                        anchor,
                        segment_anchor.point,
                        rect,
                        leader,
                        leader_crosses_parallel || leader_crosses_unrelated,
                    ));
                    break 'placement;
                }
            }
        }
        let Some((anchor, path_anchor, rect, leader, bridges_paths)) = placed else {
            continue;
        };
        let (fill, border, text_color) = link_badge_palette(candidate.selected, candidate.hovered);
        if let Some(leader) = leader {
            draw_link_leader(&mut *context.frame, leader, border, bridges_paths);
        }
        draw_badge(
            &mut *context.frame,
            rect,
            &candidate.spec.text,
            LINK_ANNOTATION_FONT_SIZE,
            fill,
            border,
            text_color,
            if candidate.selected { 1.2 } else { 0.85 },
        );
        occupied.insert(rect);
        if let Some(leader) = leader {
            occupied.insert_segment(leader);
        }
        drawn_summaries.push((candidate.spec.text.clone(), anchor));
        placed_annotations.push(PlacedLinkAnnotation {
            link_index: candidate.link_index,
            text: candidate.spec.text.clone(),
            rect,
            anchor: path_anchor,
            leader,
            bridges_paths,
        });
        drawn += 1;
    }
    placed_annotations
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkPlacementPass {
    Clean,
    BridgeParallel,
    BridgeAny,
    AllowUnrelatedOverlap,
}

const LINK_PLACEMENT_PASSES: [LinkPlacementPass; 4] = [
    LinkPlacementPass::Clean,
    LinkPlacementPass::BridgeParallel,
    LinkPlacementPass::BridgeAny,
    LinkPlacementPass::AllowUnrelatedOverlap,
];

fn rendered_link_paths(
    context: &AnnotationContext<'_>,
    candidates: &[LinkCandidate],
    small_graph: bool,
) -> Vec<RenderedLinkPath> {
    let mut link_indices = if small_graph {
        (0..context.scene.snapshot().links.len() as LinkIndex).collect::<Vec<_>>()
    } else {
        let Some(indices) = bounded_large_graph_link_neighbors(context, candidates) else {
            return Vec::new();
        };
        indices
    };
    link_indices.sort_unstable();
    link_indices.dedup();
    link_indices
        .into_iter()
        .filter_map(|link_index| {
            let endpoint_pair = link_endpoint_pair(context.scene, link_index)?;
            let segments = link_annotation_segments(context, link_index);
            let bounds = path_bounds(&segments)?;
            Some(RenderedLinkPath {
                link_index,
                endpoint_pair,
                annotated: candidates
                    .iter()
                    .any(|candidate| candidate.link_index == link_index),
                bounds,
                segments,
            })
        })
        .collect()
}

fn bounded_large_graph_link_neighbors(
    context: &AnnotationContext<'_>,
    candidates: &[LinkCandidate],
) -> Option<Vec<LinkIndex>> {
    let screen_bounds = large_graph_link_query_bounds(context, candidates)?;
    let world_bounds = screen_bounds_to_world(context, screen_bounds)?;
    let mut link_indices = context
        .scene
        .links_in_world_rect_bounded(world_bounds, LARGE_GRAPH_LINK_NEIGHBOR_BUDGET)?;
    if let Some(prepared) = context.prepared_drag_links {
        let mut scanned = 0usize;
        for link_index in prepared.link_indices() {
            scanned += 1;
            if scanned > LARGE_GRAPH_LINK_NEIGHBOR_BUDGET {
                return None;
            }
            let Some(runs) = prepared.runs_for(link_index) else {
                continue;
            };
            let Some(bounds) = prepared_runs_bounds(runs) else {
                continue;
            };
            if bounds.intersects_padded(screen_bounds, COLLISION_PADDING) {
                link_indices.push(link_index);
            }
        }
    }
    link_indices.extend(candidates.iter().map(|candidate| candidate.link_index));
    link_indices.sort_unstable();
    link_indices.dedup();
    (link_indices.len() <= LARGE_GRAPH_LINK_NEIGHBOR_BUDGET).then_some(link_indices)
}

fn large_graph_link_query_bounds(
    context: &AnnotationContext<'_>,
    candidates: &[LinkCandidate],
) -> Option<ScreenRect> {
    // Large graphs annotate at most the selected and hovered links, so reserve
    // the two-lane placement envelope while discovering nearby peers.
    let max_offset = link_annotation_offsets(ParallelLinkLane {
        ordinal: 0,
        count: 2,
    })
    .into_iter()
    .map(f64::abs)
    .fold(0.0_f64, f64::max);
    let canvas_bounds = canvas_bounds(context.frame);
    let mut query_bounds = None;
    for candidate in candidates {
        let segments = link_annotation_segments(context, candidate.link_index);
        let Some(path_bounds) = path_bounds(&segments) else {
            continue;
        };
        let width = annotation_badge_width(&candidate.spec.text, LINK_ANNOTATION_FONT_SIZE);
        let margin = max_offset + width * 0.5 + COLLISION_PADDING;
        let expanded = expand_screen_rect(path_bounds, margin);
        let Some(clipped) = expanded.intersection(canvas_bounds) else {
            continue;
        };
        query_bounds = Some(match query_bounds {
            Some(existing) => union_screen_rect(existing, clipped),
            None => clipped,
        });
    }
    query_bounds
}

fn screen_bounds_to_world(
    context: &AnnotationContext<'_>,
    bounds: ScreenRect,
) -> Option<WorldRect> {
    let zoom = context.transform.camera.zoom;
    let viewport = context.transform.viewport;
    let center = context.transform.camera.center_world;
    let world = WorldRect::new(
        (bounds.min_x - viewport.logical_width * 0.5) / zoom + center.x,
        (bounds.min_y - viewport.logical_height * 0.5) / zoom + center.y,
        (bounds.max_x - viewport.logical_width * 0.5) / zoom + center.x,
        (bounds.max_y - viewport.logical_height * 0.5) / zoom + center.y,
    );
    (world.min_x.is_finite()
        && world.min_y.is_finite()
        && world.max_x.is_finite()
        && world.max_y.is_finite()
        && !world.is_empty())
    .then_some(world)
}

fn prepared_runs_bounds(runs: &[Vec<Point>]) -> Option<ScreenRect> {
    let mut bounds = None;
    for point in runs.iter().flatten() {
        let point_bounds = ScreenRect {
            min_x: f64::from(point.x),
            min_y: f64::from(point.y),
            max_x: f64::from(point.x),
            max_y: f64::from(point.y),
        };
        bounds = Some(match bounds {
            Some(existing) => union_screen_rect(existing, point_bounds),
            None => point_bounds,
        });
    }
    bounds
}

fn expand_screen_rect(rect: ScreenRect, margin: f64) -> ScreenRect {
    ScreenRect {
        min_x: rect.min_x - margin,
        min_y: rect.min_y - margin,
        max_x: rect.max_x + margin,
        max_y: rect.max_y + margin,
    }
}

fn union_screen_rect(left: ScreenRect, right: ScreenRect) -> ScreenRect {
    ScreenRect {
        min_x: left.min_x.min(right.min_x),
        min_y: left.min_y.min(right.min_y),
        max_x: left.max_x.max(right.max_x),
        max_y: left.max_y.max(right.max_y),
    }
}

fn parallel_bundles(paths: &[RenderedLinkPath]) -> Vec<((NodeIndex, NodeIndex), Vec<usize>)> {
    let mut seen_pairs = HashSet::new();
    let mut bundles = Vec::new();
    for path in paths {
        if !seen_pairs.insert(path.endpoint_pair) {
            continue;
        }
        let indices = paths
            .iter()
            .enumerate()
            .filter(|(_, candidate)| candidate.endpoint_pair == path.endpoint_pair)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if indices.len() > 1 && indices.iter().any(|&index| paths[index].annotated) {
            bundles.push((path.endpoint_pair, indices));
        }
    }
    bundles
}

fn parallel_link_lane(
    paths: &[RenderedLinkPath],
    path_indices: &[usize],
    link_index: LinkIndex,
) -> ParallelLinkLane {
    let mut peers = path_indices
        .iter()
        .map(|&index| &paths[index])
        .filter(|path| path.annotated)
        .collect::<Vec<_>>();
    if peers.len() <= 1 {
        return ParallelLinkLane {
            ordinal: 0,
            count: 1,
        };
    }
    let placement_normal = peers
        .iter()
        .find_map(|path| parallel_segment_normal(&path.segments))
        .unwrap_or((0.0, 1.0));
    peers.sort_by(|left, right| {
        let left_coordinate = parallel_path_coordinate(&left.segments, placement_normal);
        let right_coordinate = parallel_path_coordinate(&right.segments, placement_normal);
        match (left_coordinate, right_coordinate) {
            (Some(left), Some(right)) => left.total_cmp(&right),
            _ => std::cmp::Ordering::Equal,
        }
        .then_with(|| left.link_index.cmp(&right.link_index))
    });
    let Some(ordinal) = peers.iter().position(|path| path.link_index == link_index) else {
        return ParallelLinkLane {
            ordinal: 0,
            count: 1,
        };
    };
    ParallelLinkLane {
        ordinal,
        count: peers.len(),
    }
}

fn parallel_segment_normal(segments: &[[Point; 2]]) -> Option<(f64, f64)> {
    let anchor = segment_anchor_along(segments, 0.5)?;
    let orientation = segment_path_orientation(segments);
    Some((anchor.normal_x * orientation, anchor.normal_y * orientation))
}

fn parallel_path_coordinate(segments: &[[Point; 2]], placement_normal: (f64, f64)) -> Option<f64> {
    let anchor = segment_anchor_along(segments, 0.5)?;
    let (normal_x, normal_y) = placement_normal;
    Some(f64::from(anchor.point.x) * normal_x + f64::from(anchor.point.y) * normal_y)
}

fn link_endpoint_pair(scene: &Scene, link_index: LinkIndex) -> Option<(NodeIndex, NodeIndex)> {
    let geometry = scene.link_geometry(link_index)?;
    Some((
        geometry.source_node.min(geometry.target_node),
        geometry.source_node.max(geometry.target_node),
    ))
}

fn link_annotation_segments(
    context: &AnnotationContext<'_>,
    link_index: LinkIndex,
) -> Vec<[Point; 2]> {
    let Some(geometry) = context.scene.link_geometry(link_index) else {
        return Vec::new();
    };
    let moving_runs = context
        .prepared_drag_links
        .and_then(|prepared| prepared.runs_for(link_index))
        .filter(|_| context.projection.link_filter_visible(link_index));
    if let Some(runs) = moving_runs {
        return segments_from_runs(runs);
    }
    if !context
        .projection
        .link_draw_visible(context.scene, link_index)
    {
        return Vec::new();
    }
    clipped_logical_segments(
        &geometry.points,
        context.transform,
        context.frame.width(),
        context.frame.height(),
        false,
    )
}

fn segment_path_orientation(segments: &[[Point; 2]]) -> f64 {
    let Some(first) = segments.first() else {
        return 1.0;
    };
    let Some(last) = segments.last() else {
        return 1.0;
    };
    let start = first[0];
    let end = last[1];
    if end.x < start.x || (end.x == start.x && end.y < start.y) {
        -1.0
    } else {
        1.0
    }
}

fn link_annotation_offsets(lane: ParallelLinkLane) -> Vec<f64> {
    if lane.count <= 1 {
        return vec![0.0, -12.0, 12.0, -24.0, 24.0, -36.0, 36.0];
    }
    let centered = (lane.ordinal as f64 - (lane.count.saturating_sub(1) as f64) * 0.5)
        * PARALLEL_LINK_LANE_SPACING;
    let outward = if centered < 0.0 { -1.0 } else { 1.0 };
    let mut offsets = vec![centered, 0.0];
    let step = PARALLEL_LINK_LANE_SPACING * 0.5;
    for distance_index in 1..=4 {
        let distance = step * f64::from(distance_index);
        for direction in [outward, -outward] {
            let offset = centered + direction * distance;
            if !offsets
                .iter()
                .any(|existing| (existing - offset).abs() < 1.0e-6)
            {
                offsets.push(offset);
            }
        }
    }
    offsets
}

fn link_candidates(context: &AnnotationContext<'_>, corpus_enabled: bool) -> Vec<LinkCandidate> {
    let datacom = context.scene.datacom();
    let selected_id = match context.selection {
        Selection::Link { id } => Some(id.as_str()),
        _ => None,
    };
    let hovered_id = match context.hover {
        Hover::Link { id } => Some(id.as_str()),
        _ => None,
    };
    let focus_ids = [selected_id, hovered_id];
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();

    for id in focus_ids.into_iter().flatten() {
        let Some(link_index) = context.scene.link_index(id) else {
            continue;
        };
        if !seen.insert(link_index) || !link_candidate_visible(context, link_index) {
            continue;
        }
        let selected = selected_id == Some(id);
        let hovered = hovered_id == Some(id);
        let Some(spec) = link_annotation_spec(datacom.link(link_index), selected) else {
            continue;
        };
        candidates.push(LinkCandidate {
            link_index,
            selected,
            hovered,
            spec,
        });
    }

    if corpus_enabled && context.transform.camera.zoom >= CORPUS_ANNOTATION_MIN_ZOOM {
        if let Some(incident) = context.incident {
            for &link_index in incident.affected_links.iter().take(64) {
                if !seen.insert(link_index) || !link_candidate_visible(context, link_index) {
                    continue;
                }
                let Some(spec) = link_annotation_spec(datacom.link(link_index), false) else {
                    continue;
                };
                candidates.push(LinkCandidate {
                    link_index,
                    selected: false,
                    hovered: false,
                    spec,
                });
            }
        } else {
            let snapshot = context.scene.snapshot();
            if snapshot.links.len() <= SMALL_GRAPH_MAX_LINKS {
                for link_index in 0..snapshot.links.len() as LinkIndex {
                    if !seen.insert(link_index) || !link_candidate_visible(context, link_index) {
                        continue;
                    }
                    let Some(spec) = link_annotation_spec(datacom.link(link_index), false) else {
                        continue;
                    };
                    candidates.push(LinkCandidate {
                        link_index,
                        selected: false,
                        hovered: false,
                        spec,
                    });
                }
            }
        }
    }

    let snapshot = context.scene.snapshot();
    candidates.sort_by(|left, right| {
        right
            .selected
            .cmp(&left.selected)
            .then_with(|| right.hovered.cmp(&left.hovered))
            .then_with(|| left.spec.priority.cmp(&right.spec.priority))
            .then_with(|| {
                snapshot.links[left.link_index as usize]
                    .id
                    .cmp(&snapshot.links[right.link_index as usize].id)
            })
    });
    candidates
}

fn link_candidate_visible(context: &AnnotationContext<'_>, link_index: LinkIndex) -> bool {
    if context
        .prepared_drag_links
        .and_then(|prepared| prepared.runs_for(link_index))
        .is_some()
    {
        context.projection.link_filter_visible(link_index)
    } else {
        context
            .projection
            .link_draw_visible(context.scene, link_index)
    }
}

fn node_annotation_rows(datacom: &Datacom, node_index: NodeIndex) -> Option<Vec<AnnotationRow>> {
    let facts = datacom.node(node_index)?;
    let mut rows = Vec::new();
    if let Some(role) = facts
        .role
        .as_deref()
        .or_else(|| facts.roles.first().map(String::as_str))
    {
        let label = shorten_chars(&role_label(role), MAX_ROLE_CHARS);
        if !label.is_empty() {
            rows.push(AnnotationRow {
                text: label,
                tone: AnnotationTone::Role,
            });
        }
    }

    let vrrp_memberships = facts
        .redundancy
        .iter()
        .filter(|membership| {
            canonical_protocol(membership.protocol.as_deref().unwrap_or("")) == Some("vrrp")
        })
        .collect::<Vec<_>>();
    let vrrp_contexts = vrrp_memberships
        .iter()
        .map(|membership| (membership.group_id.as_str(), membership.scope.as_deref()))
        .collect::<HashSet<_>>();
    let vrrp_conflict = vrrp_memberships
        .iter()
        .any(|membership| membership_group_ambiguous(datacom, membership));
    let vrrp_multi_instance = !vrrp_conflict && vrrp_contexts.len() > 1;
    let mut added_redundancy = 0;

    if vrrp_conflict {
        let text = if vrrp_contexts.len() == 1 {
            format!(
                "VRRP 待核 · {}",
                vrrp_scope_label(
                    vrrp_memberships
                        .first()
                        .expect("a VRRP conflict has at least one membership")
                )
            )
        } else {
            "VRRP 待核".to_owned()
        };
        rows.push(AnnotationRow {
            text,
            tone: AnnotationTone::Ambiguous,
        });
        added_redundancy += 1;
    } else if vrrp_multi_instance {
        rows.push(AnnotationRow {
            text: "VRRP 多实例".to_owned(),
            tone: AnnotationTone::Redundancy,
        });
        added_redundancy += 1;
    }

    for membership in &facts.redundancy {
        if added_redundancy >= MAX_REDUNDANCY_ROWS_PER_NODE {
            break;
        }
        let protocol = canonical_protocol(membership.protocol.as_deref().unwrap_or(""));
        if protocol == Some("vrrp") && (vrrp_conflict || vrrp_multi_instance) {
            continue;
        }
        let ambiguous = membership_group_ambiguous(datacom, membership);
        let Some(text) = redundancy_annotation(protocol, membership, ambiguous) else {
            continue;
        };
        if rows.iter().any(|existing| existing.text == text) {
            continue;
        }
        rows.push(AnnotationRow {
            tone: if ambiguous {
                AnnotationTone::Ambiguous
            } else {
                AnnotationTone::Redundancy
            },
            text,
        });
        added_redundancy += 1;
    }

    (!rows.is_empty()).then_some(rows)
}

fn membership_group_ambiguous(datacom: &Datacom, membership: &Membership) -> bool {
    datacom
        .redundancy_group(&membership.group_id, membership.scope.as_deref())
        .is_some_and(|group| group.ambiguous)
}

fn redundancy_annotation(
    protocol: Option<&'static str>,
    membership: &Membership,
    ambiguous: bool,
) -> Option<String> {
    let mode = canonical_redundancy_mode(&membership.mode);
    let state = canonical_redundancy_state(membership.state.as_deref().unwrap_or(""));
    let control = canonical_control_role(membership.control_role.as_deref().unwrap_or(""));
    let prefix = membership_protocol_prefix(protocol, membership);

    if ambiguous {
        return Some(match prefix {
            Some(_) if protocol == Some("vrrp") => {
                format!("VRRP 待核 · {}", vrrp_scope_label(membership))
            }
            Some(prefix) => format!("{prefix} 待核"),
            None => "待核".to_owned(),
        });
    }

    match protocol {
        Some("hrp") => Some(hrp_annotation(mode, state, control)),
        Some("vrrp") => Some(vrrp_annotation(mode, state, control, membership)),
        Some("mlag") => Some(mlag_annotation(mode, control)),
        _ => generic_redundancy_annotation(prefix, mode, state, control),
    }
}

fn membership_protocol_prefix(
    protocol: Option<&'static str>,
    membership: &Membership,
) -> Option<String> {
    match protocol {
        Some("hrp") => Some("HRP".to_owned()),
        Some("vrrp") => Some("VRRP".to_owned()),
        Some("mlag") => Some("M-LAG".to_owned()),
        Some(value) => Some(protocol_label(value)),
        None => membership
            .protocol
            .as_deref()
            .map(protocol_label)
            .filter(|value| !value.trim().is_empty()),
    }
}

fn hrp_annotation(
    mode: Option<&'static str>,
    state: Option<&'static str>,
    control: Option<&'static str>,
) -> String {
    if mode == Some("active_active") {
        return "HRP 双活".to_owned();
    }
    match state {
        Some("active") => "HRP 主".to_owned(),
        Some("standby") => "HRP 备".to_owned(),
        _ => match control {
            Some("primary") => "HRP 主控".to_owned(),
            Some("secondary") => "HRP 备控".to_owned(),
            _ => match mode {
                Some("active_standby") => "HRP 主备".to_owned(),
                Some(value) if value != "unknown" => {
                    format!("HRP {}", redundancy_mode_label(value))
                }
                _ => "HRP".to_owned(),
            },
        },
    }
}

fn vrrp_annotation(
    mode: Option<&'static str>,
    state: Option<&'static str>,
    control: Option<&'static str>,
    membership: &Membership,
) -> String {
    let scope = vrrp_scope_label(membership);
    if mode == Some("active_active") {
        return format!("VRRP 双活 · {scope}");
    }
    match state {
        Some("active") => format!("VRRP 主 · {scope}"),
        Some("standby") => format!("VRRP 备 · {scope}"),
        _ => match control {
            Some("primary") => format!("VRRP 主控 · {scope}"),
            Some("secondary") => format!("VRRP 备控 · {scope}"),
            _ => match mode {
                Some("active_standby") => format!("VRRP 主备 · {scope}"),
                Some(value) if value != "unknown" => {
                    format!("VRRP {} · {scope}", redundancy_mode_label(value))
                }
                _ => format!("VRRP · {scope}"),
            },
        },
    }
}

fn mlag_annotation(mode: Option<&'static str>, control: Option<&'static str>) -> String {
    match mode {
        Some("active_active") => "M-LAG 双活".to_owned(),
        Some(value) if value != "unknown" => {
            format!("M-LAG {}", redundancy_mode_label(value))
        }
        _ => match control {
            Some("primary") => "M-LAG 主控".to_owned(),
            Some("secondary") => "M-LAG 备控".to_owned(),
            _ => "M-LAG".to_owned(),
        },
    }
}

fn generic_redundancy_annotation(
    prefix: Option<String>,
    mode: Option<&'static str>,
    state: Option<&'static str>,
    control: Option<&'static str>,
) -> Option<String> {
    let suffix = if mode == Some("active_active") {
        Some("双活".to_owned())
    } else {
        match (state, control, mode) {
            (Some("active"), _, _) => Some("主".to_owned()),
            (Some("standby"), _, _) => Some("备".to_owned()),
            (_, Some("primary"), _) => Some("主控".to_owned()),
            (_, Some("secondary"), _) => Some("备控".to_owned()),
            (_, _, Some(mode @ ("active_standby" | "cluster" | "stack"))) => {
                Some(redundancy_mode_label(mode))
            }
            (Some(value), _, _) => Some(redundancy_state_label(value)),
            _ => None,
        }
    };
    match (prefix, suffix) {
        (Some(prefix), Some(suffix)) => Some(format!("{prefix} {suffix}")),
        (Some(prefix), None) => Some(prefix),
        (None, Some(suffix)) => Some(suffix),
        (None, None) => None,
    }
}

fn vrrp_scope_label(membership: &Membership) -> String {
    let raw_scope = membership
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .unwrap_or(membership.group_id.as_str());
    let lowered = raw_scope.to_ascii_lowercase();
    let scope = if let Some(index) = lowered.find("vrid") {
        raw_scope[index..]
            .split(['·', '/', '|'])
            .next()
            .unwrap_or(&raw_scope[index..])
            .trim()
    } else {
        raw_scope.rsplit('·').next().unwrap_or(raw_scope).trim()
    };
    shorten_chars(scope, MAX_SCOPE_CHARS)
}

fn link_annotation_spec(facts: Option<&LinkFacts>, selected: bool) -> Option<LinkAnnotationSpec> {
    let facts = facts?;
    let kind = canonical_link_kind(facts.kind.as_deref().unwrap_or(""));
    let protocol = canonical_protocol(facts.protocol.as_deref().unwrap_or(""));
    let plane = canonical_plane(facts.plane.as_deref().unwrap_or(""));
    let protection = canonical_protection(facts.protection.as_deref().unwrap_or(""));

    if kind == Some("heartbeat") {
        return Some(LinkAnnotationSpec {
            text: if protocol == Some("hrp") {
                "HRP 心跳".to_owned()
            } else {
                "心跳".to_owned()
            },
            priority: 0,
        });
    }
    if kind == Some("peer_link") {
        return Some(LinkAnnotationSpec {
            text: "Peer-Link".to_owned(),
            priority: 1,
        });
    }
    if kind == Some("keepalive") {
        return Some(LinkAnnotationSpec {
            text: "Keepalive".to_owned(),
            priority: 2,
        });
    }
    if let Some(vni) = facts.vni {
        return Some(LinkAnnotationSpec {
            text: if plane == Some("overlay") {
                format!("Overlay · VNI {vni}")
            } else {
                format!("VNI {vni}")
            },
            priority: 3,
        });
    }
    if kind == Some("stack") {
        return Some(LinkAnnotationSpec {
            text: "堆叠".to_owned(),
            priority: 3,
        });
    }
    if selected
        && (facts.bundle_id.is_some()
            || kind == Some("lag")
            || protocol == Some("lacp")
            || kind == Some("member") && protocol == Some("lacp"))
    {
        return Some(LinkAnnotationSpec {
            text: "聚合".to_owned(),
            priority: 4,
        });
    }
    if selected {
        if let Some(protection) = protection {
            match protection {
                "primary" => {
                    return Some(LinkAnnotationSpec {
                        text: "主用".to_owned(),
                        priority: 5,
                    });
                }
                "backup" => {
                    return Some(LinkAnnotationSpec {
                        text: "备用".to_owned(),
                        priority: 5,
                    });
                }
                _ => {}
            }
        }
        if let Some(kind) = kind {
            match kind {
                "primary" => {
                    return Some(LinkAnnotationSpec {
                        text: "主用".to_owned(),
                        priority: 5,
                    });
                }
                "backup" => {
                    return Some(LinkAnnotationSpec {
                        text: "备用".to_owned(),
                        priority: 5,
                    });
                }
                _ => {}
            }
        }
    }
    if plane == Some("overlay") {
        let explicit_protocol = facts
            .protocol
            .as_deref()
            .map(protocol_label)
            .filter(|value| !value.trim().is_empty());
        return Some(LinkAnnotationSpec {
            text: explicit_protocol.unwrap_or_else(|| "Overlay".to_owned()),
            priority: 6,
        });
    }
    if matches!(kind, Some("evpn" | "vxlan" | "vpn")) {
        return Some(LinkAnnotationSpec {
            text: match kind {
                Some("evpn") => "EVPN".to_owned(),
                Some("vxlan") => "VXLAN".to_owned(),
                Some("vpn") => "VPN".to_owned(),
                _ => unreachable!(),
            },
            priority: 6,
        });
    }
    if kind == Some("tunnel") {
        let protocol_label = facts
            .protocol
            .as_deref()
            .map(protocol_label)
            .filter(|value| !value.trim().is_empty());
        if protocol_label.as_deref() == Some("CAPWAP") {
            return Some(LinkAnnotationSpec {
                text: "CAPWAP".to_owned(),
                priority: 7,
            });
        }
    }

    if !selected {
        return None;
    }
    let fallback = facts
        .protocol
        .as_deref()
        .map(protocol_label)
        .filter(|value| !value.trim().is_empty())
        .or_else(|| facts.kind.as_deref().map(link_kind_label))
        .or_else(|| facts.plane.as_deref().map(plane_label))
        .or_else(|| facts.protection.as_deref().map(protection_label));
    let fallback = shorten_chars(&fallback?, 18);
    Some(LinkAnnotationSpec {
        text: fallback,
        priority: 8,
    })
}

fn segments_from_runs(runs: &[Vec<Point>]) -> Vec<[Point; 2]> {
    let mut segments = Vec::new();
    for run in runs {
        segments.extend(run.windows(2).map(|pair| [pair[0], pair[1]]));
    }
    segments
}

#[derive(Clone, Copy, Debug)]
struct SegmentAnchor {
    point: Point,
    normal_x: f64,
    normal_y: f64,
}

fn segment_anchor_along(segments: &[[Point; 2]], fraction: f64) -> Option<SegmentAnchor> {
    if segments.is_empty() || !fraction.is_finite() {
        return None;
    }
    let total = segments
        .iter()
        .map(|[start, end]| f64::from(end.x - start.x).hypot(f64::from(end.y - start.y)))
        .sum::<f64>();
    if total <= 1.0e-6 {
        return None;
    }
    let target = total * fraction.clamp(0.0, 1.0);
    let mut travelled = 0.0;
    let mut last_segment = None;
    for [start, end] in segments {
        let delta_x = f64::from(end.x - start.x);
        let delta_y = f64::from(end.y - start.y);
        let length = delta_x.hypot(delta_y);
        if length <= f64::EPSILON {
            continue;
        }
        last_segment = Some((*start, *end, delta_x, delta_y, length));
        if travelled + length >= target {
            let local = ((target - travelled) / length).clamp(0.0, 1.0);
            return Some(segment_anchor(
                Point::new(
                    (f64::from(start.x) + delta_x * local) as f32,
                    (f64::from(start.y) + delta_y * local) as f32,
                ),
                delta_x,
                delta_y,
                length,
            ));
        }
        travelled += length;
    }
    last_segment
        .map(|(_, end, delta_x, delta_y, length)| segment_anchor(end, delta_x, delta_y, length))
}

fn segment_anchor(point: Point, delta_x: f64, delta_y: f64, length: f64) -> SegmentAnchor {
    SegmentAnchor {
        point,
        normal_x: -delta_y / length,
        normal_y: delta_x / length,
    }
}

fn point_along_segments(segments: &[[Point; 2]], fraction: f64) -> Option<Point> {
    segment_anchor_along(segments, fraction).map(|anchor| anchor.point)
}

fn link_annotation_leader(path_point: Point, rect: ScreenRect) -> Option<[Point; 2]> {
    if rect.contains(path_point) {
        return None;
    }
    let center_x = (rect.min_x + rect.max_x) * 0.5;
    let center_y = (rect.min_y + rect.max_y) * 0.5;
    let direction_x = f64::from(path_point.x) - center_x;
    let direction_y = f64::from(path_point.y) - center_y;
    let length = direction_x.hypot(direction_y);
    if length <= 1.0e-6 {
        return None;
    }
    let direction_x = direction_x / length;
    let direction_y = direction_y / length;
    let horizontal_edge = if direction_x.abs() > f64::EPSILON {
        (rect.max_x - rect.min_x) * 0.5 / direction_x.abs()
    } else {
        f64::INFINITY
    };
    let vertical_edge = if direction_y.abs() > f64::EPSILON {
        (rect.max_y - rect.min_y) * 0.5 / direction_y.abs()
    } else {
        f64::INFINITY
    };
    let edge_distance = horizontal_edge.min(vertical_edge);
    if !edge_distance.is_finite() || edge_distance + 0.5 >= length {
        return None;
    }
    let edge = Point::new(
        (center_x + direction_x * edge_distance) as f32,
        (center_y + direction_y * edge_distance) as f32,
    );
    Some([path_point, edge])
}

fn draw_link_leader(
    frame: &mut canvas::Frame<iced::Renderer>,
    leader: [Point; 2],
    color: Color,
    bridges_paths: bool,
) {
    let path = canvas::Path::line(leader[0], leader[1]);
    if bridges_paths {
        frame.stroke(
            &path,
            canvas::Stroke::default()
                .with_color(CANVAS_BACKGROUND)
                .with_width(LINK_LEADER_HALO_WIDTH)
                .with_line_cap(canvas::LineCap::Round),
        );
    }
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(color)
            .with_width(if bridges_paths {
                LINK_LEADER_STROKE_WIDTH
            } else {
                1.0
            })
            .with_line_cap(canvas::LineCap::Round),
    );
    if bridges_paths {
        frame.fill(
            &canvas::Path::circle(leader[0], LINK_LEADER_DOT_HALO_RADIUS),
            CANVAS_BACKGROUND,
        );
        frame.fill(
            &canvas::Path::circle(leader[0], LINK_LEADER_DOT_RADIUS),
            DATACOM_NAVY,
        );
    } else {
        frame.fill(&canvas::Path::circle(leader[0], 1.5), color);
    }
}

fn path_bounds(segments: &[[Point; 2]]) -> Option<ScreenRect> {
    let first = segments.first()?;
    let mut bounds = segment_bounds(*first);
    for segment in segments.iter().skip(1) {
        let segment_bounds = segment_bounds(*segment);
        bounds.min_x = bounds.min_x.min(segment_bounds.min_x);
        bounds.min_y = bounds.min_y.min(segment_bounds.min_y);
        bounds.max_x = bounds.max_x.max(segment_bounds.max_x);
        bounds.max_y = bounds.max_y.max(segment_bounds.max_y);
    }
    Some(bounds)
}

fn path_intersects_rect(path: &RenderedLinkPath, rect: ScreenRect, padding: f64) -> bool {
    if !path.bounds.intersects_padded(rect, padding) {
        return false;
    }
    path.segments
        .iter()
        .any(|segment| segment_intersects_rect(*segment, rect, padding))
}

fn path_intersects_segment(path: &RenderedLinkPath, segment: [Point; 2], padding: f64) -> bool {
    let bounds = segment_bounds(segment);
    if !path.bounds.intersects_padded(bounds, padding) {
        return false;
    }
    path.segments
        .iter()
        .any(|candidate| segment_distance(segment, *candidate) <= padding)
}

fn segment_bounds(segment: [Point; 2]) -> ScreenRect {
    let start_x = f64::from(segment[0].x);
    let start_y = f64::from(segment[0].y);
    let end_x = f64::from(segment[1].x);
    let end_y = f64::from(segment[1].y);
    ScreenRect {
        min_x: start_x.min(end_x),
        min_y: start_y.min(end_y),
        max_x: start_x.max(end_x),
        max_y: start_y.max(end_y),
    }
}

fn segment_length(segment: [Point; 2]) -> f64 {
    f64::from(segment[1].x - segment[0].x).hypot(f64::from(segment[1].y - segment[0].y))
}

fn segment_distance(left: [Point; 2], right: [Point; 2]) -> f64 {
    let left_start = (f64::from(left[0].x), f64::from(left[0].y));
    let left_end = (f64::from(left[1].x), f64::from(left[1].y));
    let right_start = (f64::from(right[0].x), f64::from(right[0].y));
    let right_end = (f64::from(right[1].x), f64::from(right[1].y));
    if segments_intersect(left_start, left_end, right_start, right_end) {
        return 0.0;
    }
    [
        point_segment_distance(left_start, right_start, right_end),
        point_segment_distance(left_end, right_start, right_end),
        point_segment_distance(right_start, left_start, left_end),
        point_segment_distance(right_end, left_start, left_end),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

fn point_segment_distance(point: (f64, f64), start: (f64, f64), end: (f64, f64)) -> f64 {
    let delta_x = end.0 - start.0;
    let delta_y = end.1 - start.1;
    let length_squared = delta_x * delta_x + delta_y * delta_y;
    if length_squared <= f64::EPSILON {
        return (point.0 - start.0).hypot(point.1 - start.1);
    }
    let local = (((point.0 - start.0) * delta_x + (point.1 - start.1) * delta_y) / length_squared)
        .clamp(0.0, 1.0);
    let nearest_x = start.0 + delta_x * local;
    let nearest_y = start.1 + delta_y * local;
    (point.0 - nearest_x).hypot(point.1 - nearest_y)
}

fn segments_intersect(
    left_start: (f64, f64),
    left_end: (f64, f64),
    right_start: (f64, f64),
    right_end: (f64, f64),
) -> bool {
    let left_side_right_start = segment_side(left_start, left_end, right_start);
    let left_side_right_end = segment_side(left_start, left_end, right_end);
    let right_side_left_start = segment_side(right_start, right_end, left_start);
    let right_side_left_end = segment_side(right_start, right_end, left_end);
    if left_side_right_start == 0 && point_on_segment(right_start, left_start, left_end) {
        return true;
    }
    if left_side_right_end == 0 && point_on_segment(right_end, left_start, left_end) {
        return true;
    }
    if right_side_left_start == 0 && point_on_segment(left_start, right_start, right_end) {
        return true;
    }
    if right_side_left_end == 0 && point_on_segment(left_end, right_start, right_end) {
        return true;
    }
    left_side_right_start != 0
        && left_side_right_end != 0
        && right_side_left_start != 0
        && right_side_left_end != 0
        && left_side_right_start != left_side_right_end
        && right_side_left_start != right_side_left_end
}

fn segment_side(start: (f64, f64), end: (f64, f64), point: (f64, f64)) -> i8 {
    let cross = (end.0 - start.0) * (point.1 - start.1) - (end.1 - start.1) * (point.0 - start.0);
    if cross > f64::EPSILON {
        1
    } else if cross < -f64::EPSILON {
        -1
    } else {
        0
    }
}

fn point_on_segment(point: (f64, f64), start: (f64, f64), end: (f64, f64)) -> bool {
    let tolerance = f64::EPSILON * 16.0;
    point.0 >= start.0.min(end.0) - tolerance
        && point.0 <= start.0.max(end.0) + tolerance
        && point.1 >= start.1.min(end.1) - tolerance
        && point.1 <= start.1.max(end.1) + tolerance
}

pub(super) fn segment_intersects_rect(segment: [Point; 2], rect: ScreenRect, padding: f64) -> bool {
    let start_x = f64::from(segment[0].x);
    let start_y = f64::from(segment[0].y);
    let delta_x = f64::from(segment[1].x) - start_x;
    let delta_y = f64::from(segment[1].y) - start_y;
    let min_x = rect.min_x - padding;
    let min_y = rect.min_y - padding;
    let max_x = rect.max_x + padding;
    let max_y = rect.max_y + padding;
    let mut lower = 0.0_f64;
    let mut upper = 1.0_f64;
    for (direction, distance) in [
        (-delta_x, start_x - min_x),
        (delta_x, max_x - start_x),
        (-delta_y, start_y - min_y),
        (delta_y, max_y - start_y),
    ] {
        if direction.abs() <= f64::EPSILON {
            if distance < 0.0 {
                return false;
            }
            continue;
        }
        let intersection = distance / direction;
        if direction < 0.0 {
            lower = lower.max(intersection);
        } else {
            upper = upper.min(intersection);
        }
        if lower > upper {
            return false;
        }
    }
    true
}

fn annotation_badge_width(text: &str, font_size: f32) -> f64 {
    (annotation_text_width(text, font_size) + HORIZONTAL_PADDING * 2.0)
        .ceil()
        .max(24.0)
}

fn annotation_text_width(text: &str, font_size: f32) -> f64 {
    text.chars()
        .map(|character| annotation_character_width(character) * f64::from(font_size))
        .sum()
}

fn annotation_character_width(character: char) -> f64 {
    match character {
        ' ' => SPACE_WIDTH_FACTOR,
        '·' | '•' | '・' => SYMBOL_WIDTH_FACTOR,
        'i' | 'I' | 'l' | '-' => NARROW_ASCII_WIDTH_FACTOR,
        'm' | 'M' | 'w' | 'W' => WIDE_ASCII_WIDTH_FACTOR,
        character if character.is_ascii() => ASCII_WIDTH_FACTOR,
        _ => 1.0,
    }
}

fn canvas_bounds(frame: &canvas::Frame<iced::Renderer>) -> ScreenRect {
    ScreenRect {
        min_x: CANVAS_MARGIN,
        min_y: CANVAS_MARGIN,
        max_x: f64::from(frame.width()) - CANVAS_MARGIN,
        max_y: f64::from(frame.height()) - CANVAS_MARGIN,
    }
}

fn annotation_palette(
    tone: AnnotationTone,
    selected: bool,
    hovered: bool,
) -> (Color, Color, Color) {
    let (fill, border, text_color) = match tone {
        AnnotationTone::Role => (
            Color::from_rgba8(232, 242, 253, 247.0 / 255.0),
            Color::from_rgba8(143, 180, 216, 230.0 / 255.0),
            DATACOM_NAVY,
        ),
        AnnotationTone::Redundancy => (
            Color::from_rgba8(255, 255, 255, 246.0 / 255.0),
            Color::from_rgba8(166, 190, 215, 235.0 / 255.0),
            Color::from_rgb8(31, 72, 111),
        ),
        AnnotationTone::Ambiguous => (
            Color::from_rgba8(244, 246, 249, 248.0 / 255.0),
            Color::from_rgba8(161, 173, 188, 235.0 / 255.0),
            SECONDARY_INK,
        ),
    };
    if selected {
        (fill, SELECTED, SELECTED)
    } else if hovered {
        (fill, HOVERED, INK)
    } else {
        (fill, border, text_color)
    }
}

fn link_badge_palette(selected: bool, hovered: bool) -> (Color, Color, Color) {
    if selected {
        (
            Color::from_rgba8(232, 241, 255, 250.0 / 255.0),
            SELECTED,
            SELECTED,
        )
    } else if hovered {
        (
            Color::from_rgba8(248, 252, 255, 248.0 / 255.0),
            HOVERED,
            DATACOM_NAVY,
        )
    } else {
        (
            Color::from_rgba8(250, 252, 255, 246.0 / 255.0),
            DATACOM_NODE_BORDER,
            DATACOM_NAVY,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_badge(
    frame: &mut canvas::Frame<iced::Renderer>,
    rect: ScreenRect,
    content: &str,
    font_size: f32,
    fill: Color,
    border: Color,
    text_color: Color,
    border_width: f32,
) {
    let path = canvas::Path::rounded_rectangle(
        Point::new(rect.min_x as f32, rect.min_y as f32),
        Size::new(
            (rect.max_x - rect.min_x) as f32,
            (rect.max_y - rect.min_y) as f32,
        ),
        4.0.into(),
    );
    frame.fill(&path, fill);
    frame.stroke(
        &path,
        canvas::Stroke::default()
            .with_color(border)
            .with_width(border_width),
    );
    let mut label = text(content, font_size, text_color);
    label.position = badge_text_position(rect, content, font_size);
    frame.fill_text(label);
}

fn badge_text_position(rect: ScreenRect, content: &str, font_size: f32) -> Point {
    let content_width = annotation_text_width(content, font_size);
    Point::new(
        ((rect.min_x + rect.max_x - content_width) * 0.5) as f32,
        (rect.min_y + 2.0) as f32,
    )
}

fn shorten_chars(value: &str, limit: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= limit {
        return trimmed.to_owned();
    }
    if limit <= 1 {
        return "…".to_owned();
    }
    let mut output = trimmed.chars().take(limit - 1).collect::<String>();
    output.push('…');
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{IncidentDirection, IncidentSource};
    use serde_json::json;
    use topo_core::{LayerMask, Limits, Point as WorldPoint};
    use topo_render::{Camera, ProjectionConfig, Viewport};

    fn scene_from_json(value: serde_json::Value, positions: &[WorldPoint]) -> Scene {
        let bytes = serde_json::to_vec(&value).expect("test graph serializes");
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false)
            .expect("graph validates");
        Scene::from_validated(&package, positions, &|| false).expect("scene builds")
    }

    fn multi_plane_annotation_scene() -> Scene {
        scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "datacom-link-planes",
                "name": "Datacom link plane fixture",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2", "l3"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2", "l3"]
                    },
                    {
                        "id": "n2",
                        "name": "N2",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2", "l3"]
                    },
                    {
                        "id": "n3",
                        "name": "N3",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l2", "l3"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"},
                    {"id": "p2", "node_id": "n2", "name": "P2", "status": "up"},
                    {"id": "p3", "node_id": "n3", "name": "P3", "status": "up"}
                ],
                "links": [
                    {
                        "id": "underlay",
                        "name": "Underlay",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "forward",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "heartbeat",
                                "plane": "underlay"
                            }
                        }
                    },
                    {
                        "id": "overlay",
                        "name": "Overlay",
                        "layer": "physical",
                        "source_port": "p1",
                        "target_port": "p2",
                        "direction": "forward",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "peer_link",
                                "plane": "overlay"
                            }
                        }
                    },
                    {
                        "id": "control",
                        "name": "Control",
                        "layer": "physical",
                        "source_port": "p2",
                        "target_port": "p3",
                        "direction": "forward",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "keepalive",
                                "plane": "control"
                            }
                        }
                    }
                ]
            }),
            &[
                WorldPoint::new(10.0, 10.0),
                WorldPoint::new(20.0, 10.0),
                WorldPoint::new(30.0, 10.0),
                WorldPoint::new(40.0, 10.0),
            ],
        )
    }

    fn row_texts(datacom: &Datacom, node_index: NodeIndex) -> Vec<String> {
        node_annotation_rows(datacom, node_index)
            .unwrap_or_default()
            .into_iter()
            .map(|row| row.text)
            .collect()
    }

    #[test]
    fn node_annotations_distinguish_hrp_vrrp_and_mlag() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "datacom-node-annotations",
                "name": "Datacom node annotations",
                "nodes": [
                    {
                        "id": "hrp-primary",
                        "name": "FW-1",
                        "tier": "unknown",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "firewall",
                                "role": "firewall",
                                "redundancy": {
                                    "group_id": "hrp-pair",
                                    "scope": "branch-gateway",
                                    "protocol": "HRP",
                                    "mode": "active_standby",
                                    "state": "active",
                                    "control_role": "primary"
                                }
                            }
                        }
                    },
                    {
                        "id": "hrp-standby",
                        "name": "FW-2",
                        "tier": "unknown",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "firewall",
                                "role": "firewall",
                                "redundancy": {
                                    "group_id": "hrp-pair",
                                    "scope": "branch-gateway",
                                    "protocol": "HRP",
                                    "mode": "active_standby",
                                    "state": "standby",
                                    "control_role": "secondary"
                                }
                            }
                        }
                    },
                    {
                        "id": "vrrp-primary",
                        "name": "R-1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "router",
                                "role": "core",
                                "redundancy": {
                                    "group_id": "vrrp-10",
                                    "scope": "核心互联 IPv4 · VRID 10",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active"
                                }
                            }
                        }
                    },
                    {
                        "id": "vrrp-standby",
                        "name": "R-2",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "router",
                                "role": "core",
                                "redundancy": {
                                    "group_id": "vrrp-10",
                                    "scope": "核心互联 IPv4 · VRID 10",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "standby"
                                }
                            }
                        }
                    },
                    {
                        "id": "vrrp-multi",
                        "name": "R-3",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "router",
                                "role": "core",
                                "redundancy": [
                                    {
                                        "group_id": "vrrp-10",
                                        "scope": "办公 VLAN 10",
                                        "protocol": "VRRP",
                                        "mode": "active_standby",
                                        "state": "active"
                                    },
                                    {
                                        "group_id": "vrrp-20",
                                        "scope": "办公 VLAN 20",
                                        "protocol": "VRRP",
                                        "mode": "active_standby",
                                        "state": "standby"
                                    }
                                ]
                            }
                        }
                    },
                    {
                        "id": "mlag-a",
                        "name": "Leaf-1",
                        "tier": "unknown",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "ce_switch",
                                "role": "leaf",
                                "redundancy": {
                                    "group_id": "mlag-pair",
                                    "scope": "server-leaf",
                                    "protocol": "M-LAG",
                                    "mode": "active_active",
                                    "state": "active",
                                    "control_role": "primary"
                                }
                            }
                        }
                    },
                    {
                        "id": "mlag-b",
                        "name": "Leaf-2",
                        "tier": "unknown",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "ce_switch",
                                "role": "leaf",
                                "redundancy": {
                                    "group_id": "mlag-pair",
                                    "scope": "server-leaf",
                                    "protocol": "M-LAG",
                                    "mode": "active_active",
                                    "state": "active",
                                    "control_role": "secondary"
                                }
                            }
                        }
                    },
                    {
                        "id": "vrrp-10-peer",
                        "name": "R-4",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "router",
                                "role": "core",
                                "redundancy": {
                                    "group_id": "vrrp-10",
                                    "scope": "办公 VLAN 10",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "standby"
                                }
                            }
                        }
                    },
                    {
                        "id": "vrrp-20-peer",
                        "name": "R-5",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "router",
                                "role": "core",
                                "redundancy": {
                                    "group_id": "vrrp-20",
                                    "scope": "办公 VLAN 20",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active"
                                }
                            }
                        }
                    }
                ],
                "ports": [],
                "links": []
            }),
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(20.0, 0.0),
                WorldPoint::new(40.0, 0.0),
                WorldPoint::new(60.0, 0.0),
                WorldPoint::new(80.0, 0.0),
                WorldPoint::new(100.0, 0.0),
                WorldPoint::new(120.0, 0.0),
                WorldPoint::new(140.0, 0.0),
                WorldPoint::new(160.0, 0.0),
            ],
        );
        let datacom = scene.datacom();

        assert!(row_texts(datacom, 0).contains(&"HRP 主".to_owned()));
        assert!(row_texts(datacom, 1).contains(&"HRP 备".to_owned()));
        assert!(row_texts(datacom, 2).contains(&"VRRP 主 · VRID 10".to_owned()));
        assert!(row_texts(datacom, 3).contains(&"VRRP 备 · VRID 10".to_owned()));
        let multi = row_texts(datacom, 4);
        assert!(
            multi.contains(&"VRRP 多实例".to_owned()),
            "multi-instance VRRP rows: {multi:?}"
        );
        assert!(!multi
            .iter()
            .any(|row| row.contains("主 ·") || row.contains("备 ·")));
        assert!(row_texts(datacom, 5).contains(&"M-LAG 双活".to_owned()));
        assert!(row_texts(datacom, 6).contains(&"M-LAG 双活".to_owned()));
    }

    #[test]
    fn active_active_precedes_forwarding_state_and_vrrp_scope_uses_vrid() {
        assert_eq!(
            hrp_annotation(Some("active_active"), Some("active"), Some("primary")),
            "HRP 双活"
        );
        assert_eq!(
            generic_redundancy_annotation(
                Some("STP".to_owned()),
                Some("active_active"),
                Some("active"),
                Some("primary"),
            ),
            Some("STP 双活".to_owned())
        );

        let mut membership = Membership {
            group_id: "vrrp-10".to_owned(),
            scope: Some("核心互联 IPv4 · VRID 10".to_owned()),
            protocol: Some("VRRP".to_owned()),
            mode: "active_standby".to_owned(),
            state: Some("active".to_owned()),
            control_role: None,
        };
        assert_eq!(vrrp_scope_label(&membership), "VRID 10");
        assert_eq!(
            vrrp_annotation(Some("active_standby"), Some("active"), None, &membership,),
            "VRRP 主 · VRID 10"
        );

        membership.mode = "active_active".to_owned();
        membership.state = Some("active".to_owned());
        membership.control_role = Some("primary".to_owned());
        assert_eq!(
            vrrp_annotation(
                Some("active_active"),
                Some("active"),
                Some("primary"),
                &membership,
            ),
            "VRRP 双活 · VRID 10"
        );
    }

    #[test]
    fn ambiguous_and_undeclared_redundancy_never_invent_forwarding_roles() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "datacom-ambiguous",
                "name": "Datacom ambiguous",
                "nodes": [
                    {
                        "id": "a",
                        "name": "A",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "router",
                                "role": "core",
                                "redundancy": {
                                    "group_id": "ambiguous-vrrp",
                                    "scope": "VLAN 10",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active"
                                }
                            }
                        }
                    },
                    {
                        "id": "b",
                        "name": "B",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "router",
                                "role": "core",
                                "redundancy": {
                                    "group_id": "ambiguous-vrrp",
                                    "scope": "VLAN 10",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active"
                                }
                            }
                        }
                    },
                    {
                        "id": "c",
                        "name": "C",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "device_type": "router",
                                "role": "core",
                                "redundancy": {
                                    "group_id": "no-state-vrrp",
                                    "scope": "VLAN 20",
                                    "protocol": "VRRP",
                                    "mode": "active_standby"
                                }
                            }
                        }
                    }
                ],
                "ports": [],
                "links": []
            }),
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(20.0, 0.0),
                WorldPoint::new(40.0, 0.0),
            ],
        );

        let ambiguous = row_texts(scene.datacom(), 0);
        assert!(ambiguous.iter().any(|row| row.contains("待核")));
        assert!(!ambiguous.iter().any(|row| row == "VRRP 主 · VLAN 10"));
        let no_state = row_texts(scene.datacom(), 2);
        assert!(no_state
            .iter()
            .any(|row| row.contains("待核") || row == "VRRP · VLAN 20"));
        assert!(!no_state
            .iter()
            .any(|row| row == "VRRP 主 · VLAN 20" || row == "VRRP 备 · VLAN 20"));
    }

    #[test]
    fn conflicting_vrrp_contexts_are_not_reported_as_multi_instance() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "datacom-vrrp-conflict-contexts",
                "name": "Datacom VRRP conflict contexts",
                "nodes": [
                    {
                        "id": "a",
                        "name": "A",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "role": "core",
                                "redundancy": [
                                    {
                                        "group_id": "vrrp-10",
                                        "scope": "VLAN 10",
                                        "protocol": "VRRP",
                                        "mode": "active_standby",
                                        "state": "active"
                                    },
                                    {
                                        "group_id": "vrrp-20",
                                        "scope": "VLAN 20",
                                        "protocol": "VRRP",
                                        "mode": "active_standby",
                                        "state": "active"
                                    }
                                ]
                            }
                        }
                    },
                    {
                        "id": "b",
                        "name": "B",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "role": "core",
                                "redundancy": {
                                    "group_id": "vrrp-10",
                                    "scope": "VLAN 10",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active"
                                }
                            }
                        }
                    },
                    {
                        "id": "c",
                        "name": "C",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"],
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "role": "core",
                                "redundancy": {
                                    "group_id": "vrrp-20",
                                    "scope": "VLAN 20",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active"
                                }
                            }
                        }
                    }
                ],
                "ports": [],
                "links": []
            }),
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(30.0, 0.0),
                WorldPoint::new(60.0, 0.0),
            ],
        );

        let rows = row_texts(scene.datacom(), 0);
        assert!(rows.contains(&"VRRP 待核".to_owned()), "rows: {rows:?}");
        assert!(!rows.contains(&"VRRP 多实例".to_owned()), "rows: {rows:?}");
        assert!(!rows
            .iter()
            .any(|row| row.contains("主 ·") || row.contains("备 ·")));
    }

    #[test]
    fn link_annotations_cover_key_fabric_semantics() {
        assert_eq!(
            link_annotation_spec(
                Some(&LinkFacts {
                    kind: Some("heartbeat".to_owned()),
                    protocol: Some("hrp".to_owned()),
                    ..Default::default()
                }),
                false,
            )
            .map(|spec| spec.text),
            Some("HRP 心跳".to_owned())
        );
        assert_eq!(
            link_annotation_spec(
                Some(&LinkFacts {
                    kind: Some("peer_link".to_owned()),
                    ..Default::default()
                }),
                false,
            )
            .map(|spec| spec.text),
            Some("Peer-Link".to_owned())
        );
        assert_eq!(
            link_annotation_spec(
                Some(&LinkFacts {
                    kind: Some("keepalive".to_owned()),
                    ..Default::default()
                }),
                false,
            )
            .map(|spec| spec.text),
            Some("Keepalive".to_owned())
        );
        assert_eq!(
            link_annotation_spec(
                Some(&LinkFacts {
                    kind: Some("member".to_owned()),
                    protocol: Some("lacp".to_owned()),
                    bundle_id: Some("bundle-1".to_owned()),
                    ..Default::default()
                }),
                false,
            )
            .map(|spec| spec.text),
            None
        );
        assert_eq!(
            link_annotation_spec(
                Some(&LinkFacts {
                    kind: Some("member".to_owned()),
                    protocol: Some("lacp".to_owned()),
                    bundle_id: Some("bundle-1".to_owned()),
                    ..Default::default()
                }),
                true,
            )
            .map(|spec| spec.text),
            Some("聚合".to_owned())
        );
        assert_eq!(
            link_annotation_spec(
                Some(&LinkFacts {
                    kind: Some("vxlan".to_owned()),
                    plane: Some("overlay".to_owned()),
                    protocol: Some("BGP EVPN".to_owned()),
                    vni: Some(10010),
                    ..Default::default()
                }),
                false,
            )
            .map(|spec| spec.text),
            Some("Overlay · VNI 10010".to_owned())
        );
        assert_eq!(
            link_annotation_spec(
                Some(&LinkFacts {
                    protection: Some("backup".to_owned()),
                    ..Default::default()
                }),
                false,
            )
            .map(|spec| spec.text),
            None
        );
        assert_eq!(
            link_annotation_spec(
                Some(&LinkFacts {
                    protection: Some("backup".to_owned()),
                    ..Default::default()
                }),
                true,
            )
            .map(|spec| spec.text),
            Some("备用".to_owned())
        );
    }

    #[test]
    fn link_anchor_follows_actual_polyline_segments() {
        let segments = [
            [Point::new(0.0, 0.0), Point::new(100.0, 0.0)],
            [Point::new(100.0, 0.0), Point::new(100.0, 100.0)],
        ];
        let quarter = point_along_segments(&segments, 0.25).expect("quarter point");
        let three_quarters = point_along_segments(&segments, 0.75).expect("three-quarter point");

        assert!((quarter.x - 50.0).abs() < 1.0e-4);
        assert!(quarter.y.abs() < 1.0e-4);
        assert!((three_quarters.x - 100.0).abs() < 1.0e-4);
        assert!((three_quarters.y - 50.0).abs() < 1.0e-4);
    }

    #[test]
    fn annotation_placement_avoids_occupied_rect_and_clamps_inside_group() {
        let anchor = Point::new(200.0, 150.0);
        let canvas = ScreenRect {
            min_x: 4.0,
            min_y: 4.0,
            max_x: 796.0,
            max_y: 596.0,
        };
        let preferred = ScreenRect {
            min_x: 60.0,
            min_y: 60.0,
            max_x: 560.0,
            max_y: 400.0,
        };
        let mut occupied = OccupiedRects::default();
        occupied.insert(ScreenRect {
            min_x: 222.0,
            min_y: 139.0,
            max_x: 320.0,
            max_y: 161.0,
        });

        let placed =
            choose_annotation_rect(anchor, 96.0, 36.0, 18.0, Some(preferred), canvas, &occupied)
                .expect("an unoccupied candidate exists");

        assert!(preferred.contains_rect(placed));
        assert!(!placed.intersects_padded(
            ScreenRect {
                min_x: 222.0,
                min_y: 139.0,
                max_x: 320.0,
                max_y: 161.0,
            },
            COLLISION_PADDING,
        ));
    }

    #[test]
    fn large_selection_focus_is_bounded_hover_first_and_occupancy_is_local() {
        let nodes = (0..40)
            .map(|index| {
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"]
                })
            })
            .collect::<Vec<_>>();
        let positions = (0..40)
            .map(|index| {
                if index == 0 {
                    WorldPoint::new(0.0, 0.0)
                } else if index <= 4 {
                    WorldPoint::new(f64::from(index) * 80.0, 0.0)
                } else {
                    WorldPoint::new(2_000.0 + f64::from(index) * 10.0, 2_000.0)
                }
            })
            .collect::<Vec<_>>();
        let links = (0..65)
            .map(|index| {
                json!({
                    "id": format!("l{index}"),
                    "name": format!("L{index}"),
                    "layer": "physical",
                    "source_port": "p0",
                    "target_port": "p1",
                    "direction": "forward",
                    "status": "up"
                })
            })
            .collect::<Vec<_>>();
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "large-focus-occupancy",
                "name": "Large focus occupancy",
                "nodes": nodes,
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                ],
                "links": links
            }),
            &positions,
        );
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(0.0, 0.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig::default(),
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let visible_nodes = (0..scene.snapshot().nodes.len() as NodeIndex).collect::<Vec<_>>();
        let selected_ids = (0..40).map(|index| format!("n{index}")).collect::<Vec<_>>();
        let selection = Selection::Nodes {
            ids: selected_ids.into(),
        };
        let hover = Hover::Node {
            id: "n39".to_owned(),
        };
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("l0".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(0b111),
        )
        .expect("incident analysis builds");
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let context = AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &visible_nodes,
            selection: &selection,
            hover: &hover,
            drag: None,
            prepared_drag_links: None,
            incident: Some(&incident),
            simplify_gesture: false,
            aggregate_view_active: false,
        };
        let focus = focused_node_indices(&context);
        assert_eq!(focus.len(), MAX_FOCUS_NODE_ANNOTATIONS);
        assert_eq!(
            focus[0],
            scene.node_index("n39").expect("hovered node exists")
        );
        let expected_selected = ["n0", "n1", "n2", "n3", "n4"]
            .into_iter()
            .map(|id| scene.node_index(id).expect("selected node exists"))
            .collect::<Vec<_>>();
        assert_eq!(&focus[1..], expected_selected.as_slice());
        assert!(!annotations_need_occupied_rects(false, &[], &[]));
        assert!(annotations_need_occupied_rects(false, &focus, &[]));

        let focus_node = scene.node_index("n0").expect("focus node exists");
        let occupied = base_occupied_rects(&context, false, &[focus_node], &[]);
        let far_center = transform.world_to_logical(positions[39]);
        assert!(!occupied
            .rects
            .iter()
            .any(|rect| rect.contains(Point::new(far_center.x as f32, far_center.y as f32,))));
        assert!(occupied.rects.len() < 12);

        let focused_link = scene.link_index("l0").expect("focus link exists");
        let link_selection = Selection::Link {
            id: "l0".to_owned(),
        };
        let link_context = AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &visible_nodes,
            selection: &link_selection,
            hover: &Hover::None,
            drag: None,
            prepared_drag_links: None,
            incident: Some(&incident),
            simplify_gesture: false,
            aggregate_view_active: false,
        };
        let arrow_occupied = base_occupied_rects(&link_context, false, &[], &[focused_link]);
        let arrow_rects = arrow_occupied
            .rects
            .iter()
            .filter(|rect| {
                ((rect.max_x - rect.min_x) - LINK_ARROW_CLEARANCE * 2.0).abs() < 1.0e-6
                    && ((rect.max_y - rect.min_y) - LINK_ARROW_CLEARANCE * 2.0).abs() < 1.0e-6
            })
            .count();
        assert_eq!(arrow_rects, 1);
    }

    #[test]
    fn large_focus_anchors_follow_filtered_and_moved_visible_nodes() {
        let nodes = (0..40)
            .map(|index| {
                let layers = if matches!(index, 0 | 4) {
                    json!(["l2"])
                } else {
                    json!(["physical"])
                };
                let mut node = json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "tier": "core",
                    "status": "up",
                    "layers": layers
                });
                if matches!(index, 0 | 2) {
                    node["extensions"] = json!({
                        "cn.easytopo.datacom": {"role": "router"}
                    });
                }
                node
            })
            .collect::<Vec<_>>();
        let positions = (0..40)
            .map(|index| match index {
                0 => WorldPoint::new(-300.0, 0.0),
                1 => WorldPoint::new(-200.0, 0.0),
                2 => WorldPoint::new(350.0, -250.0),
                3 => WorldPoint::new(-350.0, 150.0),
                4 => WorldPoint::new(-300.0, 150.0),
                5 => WorldPoint::new(-350.0, -250.0),
                6 => WorldPoint::new(-250.0, 150.0),
                7 => WorldPoint::new(-350.0, -170.0),
                _ => WorldPoint::new(2_000.0 + f64::from(index) * 10.0, 2_000.0),
            })
            .collect::<Vec<_>>();
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "large-focus-planes",
                "name": "Large focus planes",
                "nodes": nodes,
                "ports": [],
                "links": []
            }),
            &positions,
        );
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(0.0, 0.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig {
                layers: LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
                drag_excluded_nodes: vec!["n3".to_owned(), "n5".to_owned()],
                ..ProjectionConfig::default()
            },
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let hidden_source = scene.node_index("n0").expect("hidden source exists");
        let visible_focus = scene.node_index("n2").expect("visible focus exists");
        let moving_visible = scene.node_index("n3").expect("moving visible node exists");
        let moving_hidden = scene.node_index("n4").expect("moving hidden node exists");
        let excluded_visible = scene
            .node_index("n5")
            .expect("excluded visible node exists");
        let visible_nodes = ["n1", "n2", "n6", "n7"]
            .into_iter()
            .map(|id| scene.node_index(id).expect("visible node exists"))
            .collect::<Vec<_>>();
        assert!(!projection.node_filter_visible(hidden_source));
        assert!(projection.node_draw_visible(visible_focus));
        assert!(!projection.node_draw_visible(moving_visible));
        assert!(!projection.node_draw_visible(excluded_visible));
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let selection = Selection::Nodes {
            ids: vec!["n0".to_owned(), "n2".to_owned()].into(),
        };
        {
            let context = AnnotationContext {
                frame: &mut frame,
                scene: &scene,
                projection: &projection,
                transform,
                groups: &[],
                title_placements: &[],
                label_placements: &[],
                visible_nodes: &visible_nodes,
                selection: &selection,
                hover: &Hover::None,
                drag: None,
                prepared_drag_links: None,
                incident: None,
                simplify_gesture: false,
                aggregate_view_active: false,
            };
            let anchors = annotation_focus_anchors(&context, &[hidden_source, visible_focus], &[]);
            assert_eq!(anchors.len(), 1);
            let expected_focus =
                transform.world_to_logical(scene.node_position(visible_focus).expect("position"));
            assert!((f64::from(anchors[0].x) - expected_focus.x).abs() < 1.0e-3);
            assert!((f64::from(anchors[0].y) - expected_focus.y).abs() < 1.0e-3);

            let occupied =
                base_occupied_rects(&context, false, &[hidden_source, visible_focus], &[]);
            assert_eq!(occupied.rects.len(), 1);
            assert!(occupied.rects[0]
                .contains(Point::new(expected_focus.x as f32, expected_focus.y as f32,)));
        }
        let report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &visible_nodes,
            selection: &selection,
            hover: &Hover::None,
            drag: None,
            prepared_drag_links: None,
            incident: None,
            simplify_gesture: false,
            aggregate_view_active: false,
        });
        assert_eq!(report.nodes.len(), 1);
        assert_eq!(report.nodes[0].node_index, visible_focus);

        let drag = DragOverlay {
            group_id: None,
            moving_nodes: vec![moving_visible, moving_hidden],
            moving_links: Vec::new(),
            delta_world: WorldPoint::new(550.0, 0.0),
        };
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let drag_context = AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &visible_nodes,
            selection: &Selection::None,
            hover: &Hover::None,
            drag: Some(&drag),
            prepared_drag_links: None,
            incident: None,
            simplify_gesture: false,
            aggregate_view_active: false,
        };
        let moving_anchors = annotation_focus_anchors(
            &drag_context,
            &[moving_visible, moving_hidden, excluded_visible],
            &[],
        );
        assert_eq!(moving_anchors.len(), 1);
        let moved_position = scene.node_position(moving_visible).expect("position");
        let moved_position = WorldPoint::new(
            moved_position.x + drag.delta_world.x,
            moved_position.y + drag.delta_world.y,
        );
        let expected_moved = transform.world_to_logical(moved_position);
        assert!((f64::from(moving_anchors[0].x) - expected_moved.x).abs() < 1.0e-3);
        assert!((f64::from(moving_anchors[0].y) - expected_moved.y).abs() < 1.0e-3);

        let occupied = base_occupied_rects(
            &drag_context,
            false,
            &[moving_visible, moving_hidden, excluded_visible],
            &[],
        );
        assert_eq!(occupied.rects.len(), 1);
        assert!(occupied.rects[0]
            .contains(Point::new(expected_moved.x as f32, expected_moved.y as f32,)));
    }

    #[test]
    fn moving_incident_source_badge_reservation_tracks_excluded_member_delta() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "moving-incident-reservation",
                "name": "Moving incident reservation",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                ],
                "links": [{
                    "id": "l0",
                    "name": "L0",
                    "layer": "physical",
                    "source_port": "p0",
                    "target_port": "p1",
                    "direction": "both",
                    "status": "up"
                }]
            }),
            &[WorldPoint::new(300.0, 300.0), WorldPoint::new(500.0, 300.0)],
        );
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(400.0, 300.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig {
                drag_excluded_nodes: vec!["n0".to_owned()],
                ..ProjectionConfig::default()
            },
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(0b111),
        )
        .expect("incident analysis builds");
        let drag = DragOverlay {
            group_id: None,
            moving_nodes: vec![0],
            moving_links: vec![0],
            delta_world: WorldPoint::new(80.0, 20.0),
        };
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let context = AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &[],
            selection: &Selection::None,
            hover: &Hover::None,
            drag: Some(&drag),
            prepared_drag_links: None,
            incident: Some(&incident),
            simplify_gesture: false,
            aggregate_view_active: false,
        };
        let occupied = base_occupied_rects(&context, true, &[], &[]);
        let static_projection = Projection::new(
            &scene,
            projection.camera(),
            projection.viewport(),
            ProjectionConfig::default(),
            &|| false,
        )
        .expect("static projection builds");
        let static_source = incident_source_badge_rect(
            &scene,
            &static_projection,
            ViewTransform::from_projection(&static_projection),
            &incident,
            800.0,
            600.0,
            &[],
            None,
        )
        .expect("static source reservation exists");
        let moved_source = incident_source_badge_rect(
            &scene,
            &projection,
            transform,
            &incident,
            800.0,
            600.0,
            &[],
            Some(&drag),
        )
        .expect("moving source reservation exists");
        assert!(occupied.rects.contains(&moved_source));
        assert!(!occupied.rects.contains(&static_source));
        assert!((moved_source.min_x - static_source.min_x - 80.0).abs() < 1.0e-3);
        assert!((moved_source.min_y - static_source.min_y - 20.0).abs() < 1.0e-3);
    }

    #[test]
    fn annotation_badges_and_node_labels_leave_horizontal_text_padding() {
        let badge_width = annotation_badge_width("CAPWAP", LINK_ANNOTATION_FONT_SIZE);
        let badge_text_width = annotation_text_width("CAPWAP", LINK_ANNOTATION_FONT_SIZE);
        assert!(badge_width - badge_text_width >= HORIZONTAL_PADDING * 2.0 - f64::EPSILON);

        let vni_text = "Overlay · VNI 10010";
        let compact_vni_width = annotation_badge_width(vni_text, LINK_ANNOTATION_FONT_SIZE);
        let legacy_vni_width = (vni_text
            .chars()
            .map(|character| {
                if character.is_ascii() {
                    f64::from(LINK_ANNOTATION_FONT_SIZE) * 0.68
                } else {
                    f64::from(LINK_ANNOTATION_FONT_SIZE)
                }
            })
            .sum::<f64>()
            + HORIZONTAL_PADDING * 2.0)
            .ceil();
        assert!(compact_vni_width + 24.0 <= legacy_vni_width);

        let badge_rect = ScreenRect {
            min_x: 120.0,
            min_y: 80.0,
            max_x: 120.0 + compact_vni_width,
            max_y: 98.0,
        };
        let text_position = badge_text_position(badge_rect, vni_text, LINK_ANNOTATION_FONT_SIZE);
        let rendered_center = f64::from(text_position.x)
            + annotation_text_width(vni_text, LINK_ANNOTATION_FONT_SIZE) * 0.5;
        let badge_center = (badge_rect.min_x + badge_rect.max_x) * 0.5;
        assert!(f64::from(text_position.x) >= badge_rect.min_x + HORIZONTAL_PADDING);
        assert!((rendered_center - badge_center).abs() < 1.0e-4);
        let left_padding = f64::from(text_position.x) - badge_rect.min_x;
        let right_padding = badge_rect.max_x
            - f64::from(text_position.x)
            - annotation_text_width(vni_text, LINK_ANNOTATION_FONT_SIZE);
        assert!(left_padding + right_padding >= 16.0);

        let label_text_width = super::super::label_text_width("接入 S-01", 12.0);
        let label_text_estimate =
            2.0 * 12.0 + 5.0 * 12.0 * f64::from(super::super::LABEL_ASCII_WIDTH_FACTOR);
        assert!(
            f64::from(label_text_width) - label_text_estimate
                >= f64::from(super::super::LABEL_HORIZONTAL_PADDING) * 2.0 - 1.0e-4
        );
    }

    #[test]
    fn node_annotations_center_on_the_name_axis_and_keep_role_pills_compact() {
        let canvas = ScreenRect {
            min_x: 4.0,
            min_y: 4.0,
            max_x: 796.0,
            max_y: 596.0,
        };
        let label = ScreenRect {
            min_x: 240.0,
            min_y: 260.0,
            max_x: 326.8,
            max_y: 279.0,
        };
        let anchor = Point::new(280.0, 360.0);
        let mut occupied = OccupiedRects::default();
        occupied.insert(label);

        let redundancy_width =
            annotation_badge_width("VRRP 主 · VRID 10", NODE_ANNOTATION_FONT_SIZE);
        let role_width = annotation_badge_width("P", NODE_ANNOTATION_FONT_SIZE);
        assert!(role_width < redundancy_width);
        let redundancy = choose_node_annotation_rect(
            anchor,
            redundancy_width,
            NODE_ROW_HEIGHT,
            22.0,
            Some(label),
            None,
            canvas,
            &occupied,
            false,
        )
        .expect("redundancy annotation fits directly above the name");
        let label_center = (label.min_x + label.max_x) * 0.5;
        assert!(((redundancy.min_x + redundancy.max_x) * 0.5 - label_center).abs() < 1.0e-6);
        assert_eq!(redundancy.max_y, label.min_y - NODE_LABEL_GAP);
        occupied.insert(redundancy);

        let role = choose_node_annotation_rect(
            anchor,
            role_width,
            NODE_ROW_HEIGHT,
            22.0,
            Some(label),
            None,
            canvas,
            &occupied,
            false,
        )
        .expect("role annotation moves below the name when the upper slot is used");
        let role_row = node_annotation_row_rect(role, role_width, 0);
        assert!(((role_row.min_x + role_row.max_x) * 0.5 - label_center).abs() < 1.0e-6);
        assert_eq!(role.min_y, label.max_y + NODE_LABEL_GAP);
        assert!((role_row.max_x - role_row.min_x - role_width).abs() < 1.0e-6);
    }

    #[test]
    fn redundancy_annotation_never_drifts_off_the_name_axis() {
        let canvas = ScreenRect {
            min_x: 4.0,
            min_y: 4.0,
            max_x: 796.0,
            max_y: 596.0,
        };
        let label = ScreenRect {
            min_x: 240.0,
            min_y: 260.0,
            max_x: 326.8,
            max_y: 279.0,
        };
        let width = annotation_badge_width("HRP 主", NODE_ANNOTATION_FONT_SIZE);
        let mut occupied = OccupiedRects::default();
        occupied.insert(ScreenRect {
            min_x: label.min_x - 40.0,
            min_y: label.min_y - NODE_LABEL_GAP - NODE_ROW_HEIGHT - 4.0,
            max_x: label.max_x + 40.0,
            max_y: label.min_y - NODE_LABEL_GAP + 4.0,
        });
        occupied.insert(ScreenRect {
            min_x: label.min_x - 40.0,
            min_y: label.max_y + NODE_LABEL_GAP - 4.0,
            max_x: label.max_x + 40.0,
            max_y: label.max_y + NODE_LABEL_GAP + NODE_ROW_HEIGHT + 4.0,
        });

        assert!(
            choose_node_annotation_rect(
                Point::new(280.0, 360.0),
                width,
                NODE_ROW_HEIGHT,
                22.0,
                Some(label),
                None,
                canvas,
                &occupied,
                true,
            )
            .is_none(),
            "redundancy must disappear instead of drifting to a side slot"
        );
        let role = choose_node_annotation_rect(
            Point::new(280.0, 360.0),
            width,
            NODE_ROW_HEIGHT,
            22.0,
            Some(label),
            None,
            canvas,
            &occupied,
            false,
        )
        .expect("non-redundancy annotations may still use side slots");
        let label_center = (label.min_x + label.max_x) * 0.5;
        let role_center = (role.min_x + role.max_x) * 0.5;
        assert!((role_center - label_center).abs() > 1.0);
    }

    struct FixtureAnnotations {
        scene: Scene,
        transform: ViewTransform,
        label_placements: Vec<NodeLabelPlacement>,
        report: AnnotationReport,
    }

    fn fixture_annotations(entry: crate::pipeline::BuiltinNetwork) -> FixtureAnnotations {
        fixture_annotations_with_focus(entry, &Selection::None, &Hover::None)
    }

    fn fixture_annotations_with_focus(
        entry: crate::pipeline::BuiltinNetwork,
        selection: &Selection,
        hover: &Hover,
    ) -> FixtureAnnotations {
        use crate::pipeline::{compute_group_boxes, load_builtin};
        use topo_render::{layout_labels, LABEL_BUDGET_180};

        let loaded = load_builtin(entry).expect("builtin fixture loads");
        let scene = loaded.scene;
        let positions = scene.positions();
        let canvas_size = topo_render::LogicalSize::new(904.0, 820.0);
        let camera = topo_render::Camera::fit_all(scene.bounds(), canvas_size, 72.0)
            .expect("fixture camera fits");
        let projection = Projection::new(
            &scene,
            camera,
            topo_render::Viewport::new(canvas_size.width, canvas_size.height, 1.0)
                .expect("fixture viewport builds"),
            topo_render::ProjectionConfig::default(),
            &|| false,
        )
        .expect("fixture projection builds");
        let groups = compute_group_boxes(scene.snapshot(), positions, false);
        let labels = layout_labels(&scene, &projection, None, LABEL_BUDGET_180);
        let transform = ViewTransform::from_projection(&projection);
        let title_placements = super::super::group_title_placements(
            &scene,
            &projection,
            &groups,
            transform,
            1.0,
            &Selection::None,
            None,
            canvas_size.width as f32,
            canvas_size.height as f32,
        );
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(
            &renderer,
            Size::new(canvas_size.width as f32, canvas_size.height as f32),
        );
        let label_placements = super::super::draw_labels(
            &mut frame,
            Some(&labels),
            &scene,
            &projection,
            &groups,
            transform,
            None,
            None,
            &title_placements,
            None,
        );
        let visible_nodes = (0..scene.snapshot().nodes.len() as NodeIndex)
            .filter(|&node_index| projection.node_draw_visible(node_index))
            .collect::<Vec<_>>();
        let report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &groups,
            title_placements: &title_placements,
            label_placements: &label_placements,
            visible_nodes: &visible_nodes,
            selection,
            hover,
            drag: None,
            prepared_drag_links: None,
            incident: None,
            simplify_gesture: false,
            aggregate_view_active: false,
        });
        FixtureAnnotations {
            scene,
            transform,
            label_placements,
            report,
        }
    }

    fn assert_annotation_layout_is_disjoint(fixture: &FixtureAnnotations) {
        let style = super::super::NodeRenderStyle::from_zoom(fixture.transform.camera.zoom);
        let port_clearance = if topo_render::DetailLevel::from_zoom(fixture.transform.camera.zoom)
            == topo_render::DetailLevel::Inspection
        {
            12.0
        } else {
            8.0
        };
        let node_reserve = f64::from(style.radius) + port_clearance;
        let node_obstacles = (0..fixture.scene.snapshot().nodes.len() as NodeIndex)
            .filter_map(|node_index| {
                let position = fixture.scene.node_position(node_index)?;
                let center = fixture.transform.world_to_logical(position);
                Some(ScreenRect {
                    min_x: center.x - node_reserve,
                    min_y: center.y - node_reserve,
                    max_x: center.x + node_reserve,
                    max_y: center.y + node_reserve,
                })
            })
            .collect::<Vec<_>>();
        let arrow_obstacles = fixture
            .scene
            .snapshot()
            .links
            .iter()
            .enumerate()
            .filter(|(_, link)| link.direction == topo_core::Direction::Forward)
            .filter_map(|(link_index, _)| {
                let geometry = fixture.scene.link_geometry(link_index as LinkIndex)?;
                let segments = clipped_logical_segments(
                    &geometry.points,
                    fixture.transform,
                    904.0,
                    820.0,
                    false,
                );
                let arrow = point_along_segments(&segments, LINK_ARROW_FRACTION)?;
                Some(centered_rect(
                    f64::from(arrow.x) - LINK_ARROW_CLEARANCE,
                    f64::from(arrow.y) - LINK_ARROW_CLEARANCE,
                    LINK_ARROW_CLEARANCE * 2.0,
                    LINK_ARROW_CLEARANCE * 2.0,
                ))
            })
            .collect::<Vec<_>>();
        for (left_index, left) in fixture.report.nodes.iter().enumerate() {
            assert!(!fixture
                .label_placements
                .iter()
                .any(|placement| placement.rect.intersects_padded(left.rect, 0.0)));
            assert!(!node_obstacles
                .iter()
                .any(|obstacle| obstacle.intersects_padded(left.rect, 0.0)));
            assert!(!arrow_obstacles
                .iter()
                .any(|obstacle| obstacle.intersects_padded(left.rect, 0.0)));
            for right in fixture.report.nodes.iter().skip(left_index + 1) {
                assert!(
                    !left.rect.intersects_padded(right.rect, 0.0),
                    "node annotations overlap: {left:?} vs {right:?}"
                );
            }
            for link in &fixture.report.links {
                assert!(
                    !left.rect.intersects_padded(link.rect, 0.0),
                    "node and link annotations overlap: {left:?} vs {link:?}"
                );
            }
        }
        for (left_index, left) in fixture.report.links.iter().enumerate() {
            assert!(!fixture
                .label_placements
                .iter()
                .any(|placement| placement.rect.intersects_padded(left.rect, 0.0)));
            assert!(!node_obstacles
                .iter()
                .any(|obstacle| obstacle.intersects_padded(left.rect, 0.0)));
            assert!(!arrow_obstacles
                .iter()
                .any(|obstacle| obstacle.intersects_padded(left.rect, 0.0)));
            if let Some(leader) = left.leader {
                assert!(!fixture
                    .label_placements
                    .iter()
                    .any(|placement| segment_intersects_rect(leader, placement.rect, 0.0)));
                assert!(!node_obstacles
                    .iter()
                    .any(|obstacle| segment_intersects_rect(leader, *obstacle, 0.0)));
                assert!(!arrow_obstacles
                    .iter()
                    .any(|obstacle| segment_intersects_rect(leader, *obstacle, 0.0)));
            }
            for right in fixture.report.links.iter().skip(left_index + 1) {
                assert!(
                    !left.rect.intersects_padded(right.rect, 0.0),
                    "link annotations overlap: {left:?} vs {right:?}"
                );
            }
        }
    }

    fn node_annotation_texts<'a>(fixture: &'a FixtureAnnotations, node_id: &str) -> Vec<&'a str> {
        let node_index = fixture
            .scene
            .node_index(node_id)
            .unwrap_or_else(|| panic!("fixture node {node_id} exists"));
        fixture
            .report
            .nodes
            .iter()
            .filter(|annotation| annotation.node_index == node_index)
            .flat_map(|annotation| annotation.texts.iter().map(String::as_str))
            .collect()
    }

    fn assert_redundancy_on_name_axis(fixture: &FixtureAnnotations, node_id: &str, text: &str) {
        let node_index = fixture
            .scene
            .node_index(node_id)
            .unwrap_or_else(|| panic!("fixture node {node_id} exists"));
        let name = fixture
            .label_placements
            .iter()
            .find(|placement| placement.node_index == node_index)
            .expect("node name is placed");
        let annotation = fixture
            .report
            .nodes
            .iter()
            .find(|annotation| annotation.node_index == node_index && annotation.texts == [text])
            .unwrap_or_else(|| panic!("{text} annotation is visible for {node_id}"));
        let name_center = (name.rect.min_x + name.rect.max_x) * 0.5;
        let annotation_center = (annotation.rect.min_x + annotation.rect.max_x) * 0.5;
        assert!(
            (name_center - annotation_center).abs() < 1.0e-6,
            "redundancy must stay centered on the name axis: name={name:?}, annotation={annotation:?}"
        );
    }

    #[test]
    fn branch_ha_fixture_places_requested_names_heartbeat_and_padded_capwap() {
        let fixture = fixture_annotations(crate::pipeline::BuiltinNetwork::BranchHa);
        assert_annotation_layout_is_disjoint(&fixture);
        let access_switch = fixture
            .scene
            .node_index("n06")
            .expect("branch-ha access switch exists");
        let name = fixture
            .label_placements
            .iter()
            .find(|placement| placement.node_index == access_switch)
            .expect("接入 S-01 must receive a visible name placement");
        assert!(name.rect.max_x > name.rect.min_x);
        assert!(name.rect.max_y > name.rect.min_y);

        assert!(
            fixture
                .report
                .links
                .iter()
                .any(|annotation| annotation.text == "HRP 心跳"),
            "link annotations: {:?}",
            fixture.report.links
        );
        let capwap = fixture
            .report
            .links
            .iter()
            .find(|annotation| annotation.text == "CAPWAP")
            .expect("CAPWAP annotation is visible");
        let capwap_width = capwap.rect.max_x - capwap.rect.min_x;
        assert!(capwap_width >= 6.0 * 10.0 * ASCII_WIDTH_FACTOR + HORIZONTAL_PADDING * 2.0);
        assert!(fixture
            .report
            .nodes
            .iter()
            .flat_map(|annotation| annotation.texts.iter())
            .any(|text| text == "HRP 主"));
        assert!(fixture
            .report
            .nodes
            .iter()
            .flat_map(|annotation| annotation.texts.iter())
            .any(|text| text == "HRP 备"));
        assert!(
            !fixture
                .report
                .links
                .iter()
                .any(|annotation| matches!(annotation.text.as_str(), "主用" | "备用" | "聚合")),
            "unfocused generic primary/backup labels must not drift onto crossing links: {:?}",
            fixture.report.links
        );
        let zoom_controls = zoom_controls_safe_rect(904.0, 820.0);
        assert!(fixture
            .report
            .nodes
            .iter()
            .all(|annotation| !annotation.rect.intersects_padded(zoom_controls, 0.0)));
        let server = fixture.scene.node_index("n11").expect("server exists");
        assert!(fixture.report.nodes.iter().any(|annotation| {
            annotation.node_index == server
                && annotation.texts.iter().any(|text| text == "服务器")
                && !annotation.rect.intersects_padded(zoom_controls, 0.0)
        }));
    }

    #[test]
    fn dual_node_role_badges_yield_to_redundancy_until_focused() {
        let branch = fixture_annotations(crate::pipeline::BuiltinNetwork::BranchHa);
        assert_eq!(node_annotation_texts(&branch, "n03"), vec!["HRP 主"]);
        assert_eq!(node_annotation_texts(&branch, "n07"), vec!["HRP 备"]);
        assert_redundancy_on_name_axis(&branch, "n03", "HRP 主");
        assert_redundancy_on_name_axis(&branch, "n07", "HRP 备");
        assert!(node_annotation_texts(&branch, "n06").contains(&"接入"));
        assert!(branch
            .report
            .nodes
            .iter()
            .flat_map(|annotation| annotation.texts.iter())
            .all(|text| text != "防火墙"));
        let focused_branch = fixture_annotations_with_focus(
            crate::pipeline::BuiltinNetwork::BranchHa,
            &Selection::Node {
                id: "n03".to_owned(),
            },
            &Hover::None,
        );
        let focused_branch_texts = node_annotation_texts(&focused_branch, "n03");
        assert!(focused_branch_texts.contains(&"HRP 主"));
        assert!(focused_branch_texts.contains(&"防火墙"));

        let evpn = fixture_annotations(crate::pipeline::BuiltinNetwork::EvpnFabric);
        assert_eq!(node_annotation_texts(&evpn, "e05"), vec!["M-LAG 双活"]);
        assert_eq!(node_annotation_texts(&evpn, "e06"), vec!["M-LAG 双活"]);
        assert_redundancy_on_name_axis(&evpn, "e05", "M-LAG 双活");
        assert_redundancy_on_name_axis(&evpn, "e06", "M-LAG 双活");
        assert!(node_annotation_texts(&evpn, "e03").contains(&"Spine"));
        assert!(node_annotation_texts(&evpn, "e01").contains(&"边界 Leaf"));
        assert!(node_annotation_texts(&evpn, "e02").contains(&"服务器"));
        assert!(evpn
            .report
            .nodes
            .iter()
            .flat_map(|annotation| annotation.texts.iter())
            .all(|text| text != "Leaf"));
        let focused_evpn = fixture_annotations_with_focus(
            crate::pipeline::BuiltinNetwork::EvpnFabric,
            &Selection::Node {
                id: "e05".to_owned(),
            },
            &Hover::None,
        );
        let focused_evpn_texts = node_annotation_texts(&focused_evpn, "e05");
        assert!(focused_evpn_texts.contains(&"M-LAG 双活"));
        assert!(focused_evpn_texts.contains(&"Leaf"));
    }

    #[test]
    fn evpn_fixture_separates_parallel_links_and_keeps_vni_visible() {
        let fixture = fixture_annotations(crate::pipeline::BuiltinNetwork::EvpnFabric);
        assert_annotation_layout_is_disjoint(&fixture);
        let peer = fixture
            .report
            .links
            .iter()
            .find(|annotation| annotation.text == "Peer-Link")
            .expect("Peer-Link annotation is visible");
        let keepalive = fixture
            .report
            .links
            .iter()
            .find(|annotation| annotation.text == "Keepalive")
            .unwrap_or_else(|| {
                panic!(
                    "Keepalive annotation is visible; placed links: {:?}",
                    fixture.report.links
                )
            });
        assert!(
            !peer.rect.intersects_padded(keepalive.rect, 0.0),
            "parallel link labels overlap: Peer-Link={:?}, Keepalive={:?}",
            peer.rect,
            keepalive.rect
        );

        let vni = fixture
            .report
            .links
            .iter()
            .find(|annotation| annotation.text == "Overlay · VNI 10010")
            .expect("overlay VNI annotation is visible");
        let vni_width = vni.rect.max_x - vni.rect.min_x;
        assert_eq!(
            vni_width,
            annotation_badge_width("Overlay · VNI 10010", LINK_ANNOTATION_FONT_SIZE)
        );
        assert!(vni_width <= 122.0);
        assert!(!fixture
            .label_placements
            .iter()
            .any(|placement| placement.rect.intersects_padded(vni.rect, 0.0)));
        assert!(fixture
            .report
            .nodes
            .iter()
            .flat_map(|annotation| annotation.texts.iter())
            .any(|text| text == "M-LAG 双活"));
    }

    #[test]
    fn parallel_protocol_labels_clear_bundle_and_keep_short_leaders() {
        let fixture = fixture_annotations(crate::pipeline::BuiltinNetwork::EvpnFabric);
        assert_annotation_layout_is_disjoint(&fixture);
        let peer = fixture
            .report
            .links
            .iter()
            .find(|annotation| annotation.text == "Peer-Link")
            .expect("Peer-Link annotation is visible");
        let keepalive = fixture
            .report
            .links
            .iter()
            .find(|annotation| annotation.text == "Keepalive")
            .expect("Keepalive annotation is visible");
        let peer_link = fixture
            .scene
            .link_index("dc-peer-link")
            .expect("Peer-Link exists");
        let keepalive_link = fixture
            .scene
            .link_index("dc-keepalive")
            .expect("Keepalive exists");
        assert_eq!(peer.link_index, peer_link);
        assert_eq!(keepalive.link_index, keepalive_link);

        let pair = link_endpoint_pair(&fixture.scene, peer_link).expect("Peer-Link endpoints");
        let visible_paths = (0..fixture.scene.snapshot().links.len() as LinkIndex)
            .map(|link_index| {
                let geometry = fixture
                    .scene
                    .link_geometry(link_index)
                    .expect("parallel link geometry exists");
                let segments = clipped_logical_segments(
                    &geometry.points,
                    fixture.transform,
                    904.0,
                    820.0,
                    false,
                );
                let bounds = path_bounds(&segments).expect("parallel path has bounds");
                (
                    link_index,
                    RenderedLinkPath {
                        link_index,
                        endpoint_pair: link_endpoint_pair(&fixture.scene, link_index)
                            .expect("rendered link endpoints"),
                        annotated: link_index == peer_link || link_index == keepalive_link,
                        bounds,
                        segments,
                    },
                )
            })
            .collect::<Vec<_>>();
        let parallel_paths = visible_paths
            .iter()
            .filter(|(_, path)| path.endpoint_pair == pair)
            .collect::<Vec<_>>();
        for &(link_index, ref path) in parallel_paths.iter().copied() {
            if link_index != peer_link {
                assert!(
                    !path_intersects_rect(path, peer.rect, 0.0),
                    "Peer-Link badge touches another parallel path: {peer:?}"
                );
            }
            if link_index != keepalive_link {
                assert!(
                    !path_intersects_rect(path, keepalive.rect, 0.0),
                    "Keepalive badge touches another parallel path: {keepalive:?}"
                );
            }
        }

        let peer_leader = peer.leader.expect("interior Peer-Link label uses a leader");
        let keepalive_leader = keepalive
            .leader
            .expect("close parallel Keepalive label uses a leader");
        for leader in [peer_leader, keepalive_leader] {
            let length = segment_length(leader);
            assert!(
                (1.0..=PARALLEL_LINK_MAX_LEADER_LENGTH).contains(&length),
                "parallel label leader must stay short: {leader:?}"
            );
        }
        assert_eq!(peer_leader[0], peer.anchor);
        assert_eq!(keepalive_leader[0], keepalive.anchor);
        for (annotation, link_index, leader, name) in [
            (peer, peer_link, peer_leader, "Peer-Link"),
            (keepalive, keepalive_link, keepalive_leader, "Keepalive"),
        ] {
            let crosses_other_path = parallel_paths.iter().any(|(path_link, path)| {
                *path_link != link_index && path_intersects_segment(path, leader, 0.0)
            });
            assert_eq!(
                annotation.bridges_paths, crosses_other_path,
                "{name} must mark exactly the bridging leaders"
            );
            assert!(
                !visible_paths
                    .iter()
                    .filter(|(_, path)| path.endpoint_pair != pair)
                    .any(|(_, path)| path_intersects_segment(path, leader, 0.0)),
                "{name} leader must avoid unrelated links"
            );
            assert!(
                !visible_paths
                    .iter()
                    .filter(|(path_link, _)| *path_link != link_index)
                    .any(|(_, path)| path_intersects_rect(path, annotation.rect, 0.0)),
                "{name} badge must avoid every other rendered link: {annotation:?}"
            );
        }
        assert!(
            peer.bridges_paths,
            "Peer-Link is an interior edge and must use a visibly bridged leader"
        );

        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "parallel-forward-arrows",
                "name": "Parallel forward arrows",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                ],
                "links": [
                    {
                        "id": "heartbeat-a",
                        "name": "Heartbeat",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "forward",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "heartbeat",
                                "protocol": "HRP"
                            }
                        }
                    },
                    {
                        "id": "peer-member",
                        "name": "Peer member",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "forward",
                        "status": "up"
                    },
                    {
                        "id": "keepalive-a",
                        "name": "Keepalive",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "forward",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "keepalive"
                            }
                        }
                    }
                ]
            }),
            &[WorldPoint::new(200.0, 300.0), WorldPoint::new(600.0, 300.0)],
        );
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(400.0, 300.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig::default(),
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &[0, 1],
            selection: &Selection::None,
            hover: &Hover::None,
            drag: None,
            prepared_drag_links: None,
            incident: None,
            simplify_gesture: false,
            aggregate_view_active: false,
        });
        assert_eq!(report.links.len(), 2);
        let arrows = (0..scene.snapshot().links.len() as LinkIndex)
            .filter_map(|link_index| {
                let geometry = scene.link_geometry(link_index)?;
                let segments =
                    clipped_logical_segments(&geometry.points, transform, 800.0, 600.0, false);
                let arrow = point_along_segments(&segments, LINK_ARROW_FRACTION)?;
                Some(centered_rect(
                    f64::from(arrow.x) - LINK_ARROW_CLEARANCE,
                    f64::from(arrow.y) - LINK_ARROW_CLEARANCE,
                    LINK_ARROW_CLEARANCE * 2.0,
                    LINK_ARROW_CLEARANCE * 2.0,
                ))
            })
            .collect::<Vec<_>>();
        assert_eq!(arrows.len(), 3);
        for annotation in &report.links {
            assert!(
                !arrows
                    .iter()
                    .any(|arrow| annotation.rect.intersects_padded(*arrow, 0.0)),
                "parallel annotation obscures an arrow: {annotation:?}"
            );
            if let Some(leader) = annotation.leader {
                assert!(
                    !arrows
                        .iter()
                        .any(|arrow| segment_intersects_rect(leader, *arrow, 0.0)),
                    "parallel annotation leader obscures an arrow: {leader:?}"
                );
            }
        }
    }

    #[test]
    fn single_small_graph_candidate_detects_only_visible_parallel_peers() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "single-parallel-candidate",
                "name": "Single parallel candidate",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l3"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical", "l3"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                ],
                "links": [
                    {
                        "id": "keepalive",
                        "name": "Keepalive",
                        "layer": "l3",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "both",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "keepalive",
                                "plane": "management"
                            }
                        }
                    },
                    {
                        "id": "member",
                        "name": "Member",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "both",
                        "status": "up",
                        "extensions": {
                            "cn.easytopo.datacom": {
                                "kind": "member",
                                "plane": "underlay"
                            }
                        }
                    }
                ]
            }),
            &[WorldPoint::new(200.0, 300.0), WorldPoint::new(600.0, 300.0)],
        );
        let selection = Selection::Link {
            id: "keepalive".to_owned(),
        };
        let render = |link_plane: Option<&str>, layers: Option<LayerMask>| {
            let projection = Projection::new(
                &scene,
                Camera::new(WorldPoint::new(400.0, 300.0), 1.0).expect("camera builds"),
                Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
                ProjectionConfig {
                    link_plane: link_plane.map(str::to_owned),
                    layers: layers.unwrap_or_else(|| ProjectionConfig::default().layers),
                    ..ProjectionConfig::default()
                },
                &|| false,
            )
            .expect("projection builds");
            let transform = ViewTransform::from_projection(&projection);
            let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
            let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
            let report = draw_annotations_report(AnnotationContext {
                frame: &mut frame,
                scene: &scene,
                projection: &projection,
                transform,
                groups: &[],
                title_placements: &[],
                label_placements: &[],
                visible_nodes: &[0, 1],
                selection: &selection,
                hover: &Hover::None,
                drag: None,
                prepared_drag_links: None,
                incident: None,
                simplify_gesture: false,
                aggregate_view_active: false,
            });
            (report, transform)
        };

        let (report, transform) = render(None, None);
        assert_eq!(report.links.len(), 1);
        let annotation = &report.links[0];
        assert_eq!(annotation.text, "Keepalive");
        assert!(
            annotation.leader.is_some(),
            "single visible candidate must still recognize its unannotated parallel peer"
        );
        let member_index = scene.link_index("member").expect("member link exists");
        let member_geometry = scene
            .link_geometry(member_index)
            .expect("member geometry exists");
        let member_segments =
            clipped_logical_segments(&member_geometry.points, transform, 800.0, 600.0, false);
        assert!(
            !member_segments
                .iter()
                .any(|segment| segment_intersects_rect(*segment, annotation.rect, 0.0)),
            "single candidate badge must avoid the unannotated visible peer"
        );
        let member_path = RenderedLinkPath {
            link_index: member_index,
            endpoint_pair: link_endpoint_pair(&scene, member_index).expect("member endpoints"),
            annotated: false,
            bounds: path_bounds(&member_segments).expect("member path has bounds"),
            segments: member_segments,
        };
        let leader = annotation.leader.expect("parallel label has a leader");
        assert_eq!(
            annotation.bridges_paths,
            path_intersects_segment(&member_path, leader, 0.0),
            "bridging state must reflect the unannotated visible peer"
        );

        for (label, filtered_report) in [
            ("plane", render(Some("management"), None).0),
            (
                "layer",
                render(None, Some(LayerMask::from_bits(LayerMask::L3_BIT))).0,
            ),
        ] {
            assert_eq!(filtered_report.links.len(), 1);
            assert!(
                filtered_report.links[0].leader.is_none(),
                "{label}-hidden parallel links must not force a leader"
            );
            assert!(!filtered_report.links[0].bridges_paths);
        }
    }

    #[test]
    fn diagonal_path_collisions_use_exact_segment_distance() {
        let diagonal = [[Point::new(0.0, 0.0), Point::new(100.0, 100.0)]];
        let path = RenderedLinkPath {
            link_index: 0,
            endpoint_pair: (0, 1),
            annotated: true,
            bounds: path_bounds(&diagonal).expect("diagonal path has bounds"),
            segments: diagonal.to_vec(),
        };
        let near_corner = [Point::new(0.0, 100.0), Point::new(20.0, 100.0)];
        let crossing = [Point::new(0.0, 100.0), Point::new(100.0, 0.0)];
        assert!(!path_intersects_segment(&path, near_corner, 3.0));
        assert!(path_intersects_segment(&path, crossing, 3.0));
        assert!(!path_intersects_segment(
            &path,
            [Point::new(0.0, 6.0), Point::new(100.0, 106.0)],
            3.0
        ));
        assert!(path_intersects_segment(
            &path,
            [Point::new(0.0, 4.0), Point::new(100.0, 104.0)],
            3.0
        ));

        let mut occupied = OccupiedRects::default();
        occupied.insert_segment(diagonal[0]);
        assert!(!occupied.intersects_segment(near_corner, 3.0));
        assert!(occupied.intersects_segment(crossing, 3.0));
        let near_bounds_corner = ScreenRect {
            min_x: 0.0,
            min_y: 85.0,
            max_x: 20.0,
            max_y: 95.0,
        };
        assert!(!occupied.intersects(near_bounds_corner, 1.0));
    }

    #[test]
    fn link_annotations_and_occupancy_respect_link_plane_filter() {
        let scene = multi_plane_annotation_scene();
        let underlay = scene.link_index("underlay").expect("underlay link exists");
        let overlay = scene.link_index("overlay").expect("overlay link exists");
        let control = scene.link_index("control").expect("control link exists");
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(0.0, 0.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig {
                link_plane: Some("overlay".to_owned()),
                ..ProjectionConfig::default()
            },
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let hidden_selection = Selection::Link {
            id: "underlay".to_owned(),
        };
        let hidden_hover = Hover::Link {
            id: "control".to_owned(),
        };

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        {
            let context = AnnotationContext {
                frame: &mut frame,
                scene: &scene,
                projection: &projection,
                transform,
                groups: &[],
                title_placements: &[],
                label_placements: &[],
                visible_nodes: &[],
                selection: &hidden_selection,
                hover: &hidden_hover,
                drag: None,
                prepared_drag_links: None,
                incident: None,
                simplify_gesture: true,
                aggregate_view_active: false,
            };
            assert!(link_candidates(&context, false).is_empty());
            assert!(
                base_occupied_rects(&context, false, &[], &[underlay, control])
                    .rects
                    .is_empty()
            );
            assert!(annotation_focus_anchors(&context, &[], &[underlay, control]).is_empty());
        }
        let hidden_report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &[],
            selection: &hidden_selection,
            hover: &hidden_hover,
            drag: None,
            prepared_drag_links: None,
            incident: None,
            simplify_gesture: true,
            aggregate_view_active: false,
        });
        assert!(hidden_report.links.is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let visible_report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &[],
            selection: &Selection::None,
            hover: &Hover::None,
            drag: None,
            prepared_drag_links: None,
            incident: None,
            simplify_gesture: false,
            aggregate_view_active: false,
        });
        assert_eq!(visible_report.links.len(), 1);
        assert_eq!(visible_report.links[0].link_index, overlay);
        assert_eq!(visible_report.links[0].text, "Peer-Link");

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        {
            let context = AnnotationContext {
                frame: &mut frame,
                scene: &scene,
                projection: &projection,
                transform,
                groups: &[],
                title_placements: &[],
                label_placements: &[],
                visible_nodes: &[],
                selection: &Selection::None,
                hover: &Hover::None,
                drag: None,
                prepared_drag_links: None,
                incident: None,
                simplify_gesture: false,
                aggregate_view_active: false,
            };
            assert!(
                base_occupied_rects(&context, false, &[], &[underlay, control])
                    .rects
                    .is_empty()
            );
            assert!(annotation_focus_anchors(&context, &[], &[underlay, control]).is_empty());
            assert_eq!(
                base_occupied_rects(&context, false, &[], &[overlay])
                    .rects
                    .len(),
                1
            );
            assert_eq!(annotation_focus_anchors(&context, &[], &[overlay]).len(), 3);
        }

        let drag = DragOverlay {
            group_id: None,
            moving_nodes: vec![1],
            moving_links: vec![underlay, overlay],
            delta_world: WorldPoint::new(160.0, 40.0),
        };
        let all_drag_projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(0.0, 0.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig {
                drag_excluded_nodes: vec!["n1".to_owned()],
                ..ProjectionConfig::default()
            },
            &|| false,
        )
        .expect("drag projection builds");
        let all_prepared = super::super::prepare_drag_links(
            &scene,
            &all_drag_projection,
            ViewTransform::from_projection(&all_drag_projection),
            &drag,
            800.0,
            600.0,
        );
        assert!(all_prepared.runs_for(underlay).is_some());
        assert!(all_prepared.runs_for(overlay).is_some());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let hidden_drag_report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &[],
            selection: &hidden_selection,
            hover: &hidden_hover,
            drag: Some(&drag),
            prepared_drag_links: Some(&all_prepared),
            incident: None,
            simplify_gesture: true,
            aggregate_view_active: false,
        });
        assert!(hidden_drag_report.links.is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let visible_drag_report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &[],
            selection: &Selection::Link {
                id: "overlay".to_owned(),
            },
            hover: &Hover::None,
            drag: Some(&drag),
            prepared_drag_links: Some(&all_prepared),
            incident: None,
            simplify_gesture: true,
            aggregate_view_active: false,
        });
        assert_eq!(visible_drag_report.links.len(), 1);
        assert_eq!(visible_drag_report.links[0].link_index, overlay);
        assert_eq!(visible_drag_report.links[0].text, "Peer-Link");
    }

    fn large_focus_annotation_scene(link_count: usize) -> Scene {
        assert!(link_count >= 5);
        let nodes = (0..40)
            .map(|index| {
                let layers = if index < 4 {
                    json!(["physical", "l3"])
                } else {
                    json!(["physical"])
                };
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "tier": "core",
                    "status": "up",
                    "layers": layers
                })
            })
            .collect::<Vec<_>>();
        let positions = (0..40)
            .map(|index| match index {
                0 => WorldPoint::new(120.0, 300.0),
                1 => WorldPoint::new(680.0, 300.0),
                2 => WorldPoint::new(400.0, 170.0),
                3 => WorldPoint::new(400.0, 430.0),
                _ => WorldPoint::new(3_000.0 + f64::from(index) * 20.0, 3_000.0),
            })
            .collect::<Vec<_>>();
        let ports = (0..6)
            .map(|index| {
                json!({
                    "id": format!("p{index}"),
                    "node_id": format!("n{index}"),
                    "name": format!("P{index}"),
                    "status": "up"
                })
            })
            .collect::<Vec<_>>();
        let mut links = vec![
            json!({
                "id": "a-focus",
                "name": "Focus",
                "layer": "physical",
                "source_port": "p0",
                "target_port": "p1",
                "direction": "both",
                "status": "up",
                "extensions": {
                    "cn.easytopo.datacom": {"kind": "peer_link", "plane": "overlay"}
                }
            }),
            json!({
                "id": "b-visible-peer",
                "name": "Visible peer",
                "layer": "physical",
                "source_port": "p0",
                "target_port": "p1",
                "direction": "both",
                "status": "up",
                "extensions": {
                    "cn.easytopo.datacom": {"kind": "keepalive", "plane": "overlay"}
                }
            }),
            json!({
                "id": "c-plane-hidden",
                "name": "Plane hidden",
                "layer": "physical",
                "source_port": "p0",
                "target_port": "p1",
                "direction": "both",
                "status": "up",
                "extensions": {
                    "cn.easytopo.datacom": {"kind": "keepalive", "plane": "underlay"}
                }
            }),
            json!({
                "id": "d-layer-hidden",
                "name": "Layer hidden",
                "layer": "l3",
                "source_port": "p0",
                "target_port": "p1",
                "direction": "both",
                "status": "up",
                "extensions": {
                    "cn.easytopo.datacom": {"kind": "keepalive", "plane": "overlay"}
                }
            }),
            json!({
                "id": "e-crossing",
                "name": "Nearby crossing",
                "layer": "physical",
                "source_port": "p2",
                "target_port": "p3",
                "direction": "both",
                "status": "up",
                "extensions": {
                    "cn.easytopo.datacom": {"kind": "heartbeat", "plane": "overlay"}
                }
            }),
        ];
        for index in 5..link_count {
            links.push(json!({
                "id": format!("filler-{index:03}"),
                "name": format!("Filler {index}"),
                "layer": "physical",
                "source_port": "p4",
                "target_port": "p5",
                "direction": "both",
                "status": "up",
                "extensions": {
                    "cn.easytopo.datacom": {"kind": "member", "plane": "overlay"}
                }
            }));
        }
        scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "large-focus-neighbors",
                "name": "Large focus neighbors",
                "nodes": nodes,
                "ports": ports,
                "links": links
            }),
            &positions,
        )
    }

    fn large_over_budget_focus_scene(link_count: usize) -> Scene {
        let nodes = (0..40)
            .map(|index| {
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"]
                })
            })
            .collect::<Vec<_>>();
        let positions = (0..40)
            .map(|index| {
                if index == 0 {
                    WorldPoint::new(400.0, 300.0)
                } else {
                    WorldPoint::new(3_000.0 + f64::from(index) * 20.0, 3_000.0)
                }
            })
            .collect::<Vec<_>>();
        let ports = (0..link_count)
            .flat_map(|index| {
                [
                    json!({
                        "id": format!("source-{index:03}"),
                        "node_id": "n0",
                        "name": format!("S{index}"),
                        "status": "up"
                    }),
                    json!({
                        "id": format!("target-{index:03}"),
                        "node_id": "n0",
                        "name": format!("T{index}"),
                        "status": "up"
                    }),
                ]
            })
            .collect::<Vec<_>>();
        let links = (0..link_count)
            .map(|index| {
                json!({
                    "id": format!("loop-{index:03}"),
                    "name": format!("Loop {index}"),
                    "layer": "physical",
                    "source_port": format!("source-{index:03}"),
                    "target_port": format!("target-{index:03}"),
                    "direction": "both",
                    "status": "up",
                    "extensions": {
                        "cn.easytopo.datacom": {"kind": "keepalive", "plane": "overlay"}
                    }
                })
            })
            .collect::<Vec<_>>();
        scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "large-focus-budget",
                "name": "Large focus budget",
                "nodes": nodes,
                "ports": ports,
                "links": links
            }),
            &positions,
        )
    }

    fn render_large_link_focus(
        scene: &Scene,
        projection: &Projection,
        selection_id: &str,
        drag: Option<&DragOverlay>,
        prepared: Option<&PreparedDragLinks>,
    ) -> (
        Vec<LinkIndex>,
        Vec<LinkCandidate>,
        AnnotationReport,
        ViewTransform,
    ) {
        let transform = ViewTransform::from_projection(projection);
        let width = projection.viewport().logical_width as f32;
        let height = projection.viewport().logical_height as f32;
        let selection = Selection::Link {
            id: selection_id.to_owned(),
        };
        let hover = Hover::None;
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(width, height));
        let (paths, candidates) = {
            let context = AnnotationContext {
                frame: &mut frame,
                scene,
                projection,
                transform,
                groups: &[],
                title_placements: &[],
                label_placements: &[],
                visible_nodes: &[],
                selection: &selection,
                hover: &hover,
                drag,
                prepared_drag_links: prepared,
                incident: None,
                simplify_gesture: false,
                aggregate_view_active: false,
            };
            let candidates = link_candidates(&context, false);
            let paths = rendered_link_paths(&context, &candidates, false)
                .into_iter()
                .map(|path| path.link_index)
                .collect::<Vec<_>>();
            (paths, candidates)
        };
        let report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene,
            projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &[],
            visible_nodes: &[],
            selection: &selection,
            hover: &hover,
            drag,
            prepared_drag_links: prepared,
            incident: None,
            simplify_gesture: false,
            aggregate_view_active: false,
        });
        (paths, candidates, report, transform)
    }

    fn visible_link_segments(
        scene: &Scene,
        transform: ViewTransform,
        link_index: LinkIndex,
    ) -> Vec<[Point; 2]> {
        let geometry = scene
            .link_geometry(link_index)
            .expect("link geometry exists");
        clipped_logical_segments(&geometry.points, transform, 800.0, 600.0, false)
    }

    #[test]
    fn large_graph_focus_finds_local_parallel_and_crossing_links_at_1x_and_2x() {
        let scene = large_focus_annotation_scene(70);
        let focus = scene.link_index("a-focus").expect("focus exists");
        let visible_peer = scene
            .link_index("b-visible-peer")
            .expect("visible peer exists");
        let plane_hidden = scene
            .link_index("c-plane-hidden")
            .expect("plane-hidden peer exists");
        let layer_hidden = scene
            .link_index("d-layer-hidden")
            .expect("layer-hidden peer exists");
        let crossing = scene.link_index("e-crossing").expect("crossing exists");
        let filler = scene.link_index("filler-005").expect("far filler exists");
        let cases = [
            (ProjectionConfig::default(), true, true, "default"),
            (
                ProjectionConfig {
                    layers: LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
                    ..ProjectionConfig::default()
                },
                true,
                false,
                "physical layer",
            ),
            (
                ProjectionConfig {
                    link_plane: Some("overlay".to_owned()),
                    ..ProjectionConfig::default()
                },
                false,
                true,
                "overlay plane",
            ),
        ];
        for (config, plane_hidden_visible, layer_hidden_visible, label) in cases {
            let mut outputs = Vec::new();
            for dpi_scale in [1.0, 2.0] {
                let projection = Projection::new(
                    &scene,
                    Camera::new(WorldPoint::new(400.0, 300.0), 1.0).expect("camera builds"),
                    Viewport::new(800.0, 600.0, dpi_scale).expect("viewport builds"),
                    config.clone(),
                    &|| false,
                )
                .expect("projection builds");
                let (paths, _, report, transform) =
                    render_large_link_focus(&scene, &projection, "a-focus", None, None);
                assert_eq!(report.links.len(), 1, "{label} {dpi_scale}x");
                let annotation = &report.links[0];
                assert_eq!(annotation.text, "Peer-Link");
                let leader = annotation
                    .leader
                    .unwrap_or_else(|| panic!("{label} {dpi_scale}x needs a parallel leader"));
                for (link_index, expected, link_label) in [
                    (focus, true, "focus"),
                    (visible_peer, true, "visible peer"),
                    (plane_hidden, plane_hidden_visible, "plane-hidden peer"),
                    (layer_hidden, layer_hidden_visible, "layer-hidden peer"),
                    (crossing, true, "crossing"),
                    (filler, false, "far filler"),
                ] {
                    assert_eq!(
                        paths.contains(&link_index),
                        expected,
                        "{label} {dpi_scale}x {link_label} query membership: {paths:?}"
                    );
                    if expected && link_index != focus {
                        let segments = visible_link_segments(&scene, transform, link_index);
                        assert!(
                            !segments.iter().any(|segment| segment_intersects_rect(
                                *segment,
                                annotation.rect,
                                0.0
                            )),
                            "{label} {dpi_scale}x badge intersects {link_label}: {annotation:?}"
                        );
                    }
                }
                let crossing_segments = visible_link_segments(&scene, transform, crossing);
                assert!(
                    crossing_segments
                        .iter()
                        .all(|segment| segment_distance(leader, *segment) > COLLISION_PADDING),
                    "{label} {dpi_scale}x leader crosses the unrelated link: {leader:?}"
                );
                outputs.push((paths, report.links));
            }
            assert_eq!(outputs[0], outputs[1], "{label} changed at 2x DPI");
        }
    }

    #[test]
    fn large_graph_focus_tracks_prepared_drag_and_static_grid_neighbors() {
        let scene = large_focus_annotation_scene(70);
        let focus = scene.link_index("a-focus").expect("focus exists");
        let visible_peer = scene
            .link_index("b-visible-peer")
            .expect("visible peer exists");
        let plane_hidden = scene
            .link_index("c-plane-hidden")
            .expect("plane-hidden peer exists");
        let layer_hidden = scene
            .link_index("d-layer-hidden")
            .expect("layer-hidden peer exists");
        let crossing = scene.link_index("e-crossing").expect("crossing exists");
        let drag = DragOverlay {
            group_id: None,
            moving_nodes: vec![0, 1],
            moving_links: vec![focus, visible_peer, plane_hidden, layer_hidden],
            delta_world: WorldPoint::new(150.0, 220.0),
        };
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(400.0, 300.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig {
                layers: LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
                link_plane: Some("overlay".to_owned()),
                drag_excluded_nodes: vec!["n0".to_owned(), "n1".to_owned()],
                ..ProjectionConfig::default()
            },
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let prepared =
            super::super::prepare_drag_links(&scene, &projection, transform, &drag, 800.0, 600.0);
        assert!(prepared.runs_for(focus).is_some());
        assert!(prepared.runs_for(visible_peer).is_some());
        assert!(prepared.runs_for(plane_hidden).is_none());
        assert!(prepared.runs_for(layer_hidden).is_none());

        let (paths, _, report, _) =
            render_large_link_focus(&scene, &projection, "a-focus", Some(&drag), Some(&prepared));
        assert!(paths.contains(&focus), "focus path: {paths:?}");
        assert!(paths.contains(&visible_peer), "prepared peer: {paths:?}");
        assert!(paths.contains(&crossing), "static grid neighbor: {paths:?}");
        assert!(!paths.contains(&plane_hidden));
        assert!(!paths.contains(&layer_hidden));
        assert_eq!(report.links.len(), 1);
        let annotation = &report.links[0];
        let leader = annotation
            .leader
            .expect("moved parallel pair still needs an offset label leader");
        let anchor_segment = [annotation.anchor, annotation.anchor];
        let moved_segments =
            segments_from_runs(prepared.runs_for(focus).expect("moved focus runs"));
        assert!(moved_segments
            .iter()
            .any(|segment| segment_distance(anchor_segment, *segment) <= 0.01));
        let original_segments = visible_link_segments(&scene, transform, focus);
        assert!(original_segments
            .iter()
            .all(|segment| segment_distance(anchor_segment, *segment) > 1.0));
        let moved_peer_segments =
            segments_from_runs(prepared.runs_for(visible_peer).expect("moved peer runs"));
        assert!(moved_peer_segments
            .iter()
            .all(|segment| !segment_intersects_rect(*segment, annotation.rect, 0.0)));
        assert!(visible_link_segments(&scene, transform, crossing)
            .iter()
            .all(|segment| !segment_intersects_rect(*segment, annotation.rect, 0.0)));
        assert_eq!(leader[0], annotation.anchor);
    }

    #[test]
    fn large_graph_focus_over_budget_hides_labels_and_keeps_selection() {
        let scene = large_over_budget_focus_scene(160);
        let focus_id = "loop-080";
        let focus = scene.link_index(focus_id).expect("focus loop exists");
        let query = WorldRect::new(250.0, 150.0, 550.0, 450.0);
        assert!(
            scene
                .links_in_world_rect_bounded(query, LARGE_GRAPH_LINK_NEIGHBOR_BUDGET)
                .is_none(),
            "fixture must exceed the bounded neighbor query"
        );
        let mut outputs = Vec::new();
        for dpi_scale in [1.0, 2.0] {
            let projection = Projection::new(
                &scene,
                Camera::new(WorldPoint::new(400.0, 300.0), 1.0).expect("camera builds"),
                Viewport::new(800.0, 600.0, dpi_scale).expect("viewport builds"),
                ProjectionConfig::default(),
                &|| false,
            )
            .expect("projection builds");
            let (paths, candidates, report, _) =
                render_large_link_focus(&scene, &projection, focus_id, None, None);
            assert_eq!(candidates.len(), 1);
            assert_eq!(candidates[0].link_index, focus);
            assert!(candidates[0].selected, "selection focus must remain active");
            assert!(
                paths.is_empty(),
                "over-budget paths must not infer clean geometry"
            );
            assert!(
                report.links.is_empty(),
                "over-budget labels must degrade away"
            );
            outputs.push((paths, candidates.len(), report.links));
        }
        assert_eq!(
            outputs[0], outputs[1],
            "over-budget focus changed at 2x DPI"
        );
    }

    #[test]
    fn offset_single_link_label_keeps_a_leader_to_its_path() {
        let scene = scene_from_json(
            json!({
                "schema_version": "1.0",
                "network_id": "single-link-offset",
                "name": "Single link offset",
                "nodes": [
                    {
                        "id": "n0",
                        "name": "N0",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    },
                    {
                        "id": "n1",
                        "name": "N1",
                        "tier": "core",
                        "status": "up",
                        "layers": ["physical"]
                    }
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"}
                ],
                "links": [{
                    "id": "regular",
                    "name": "Regular",
                    "layer": "physical",
                    "source_port": "p0",
                    "target_port": "p1",
                    "direction": "both",
                    "status": "up",
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "kind": "keepalive",
                            "plane": "overlay"
                        }
                    }
                }]
            }),
            &[WorldPoint::new(200.0, 300.0), WorldPoint::new(600.0, 300.0)],
        );
        let projection = Projection::new(
            &scene,
            Camera::new(WorldPoint::new(400.0, 300.0), 1.0).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            ProjectionConfig::default(),
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let label_placement = NodeLabelPlacement {
            node_index: 0,
            rect: ScreenRect {
                min_x: 100.0,
                min_y: 292.0,
                max_x: 700.0,
                max_y: 298.0,
            },
        };
        let label_placements = [label_placement];
        let selection = Selection::Link {
            id: "regular".to_owned(),
        };
        let hover = Hover::None;
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        let report = draw_annotations_report(AnnotationContext {
            frame: &mut frame,
            scene: &scene,
            projection: &projection,
            transform,
            groups: &[],
            title_placements: &[],
            label_placements: &label_placements,
            visible_nodes: &[],
            selection: &selection,
            hover: &hover,
            drag: None,
            prepared_drag_links: None,
            incident: None,
            simplify_gesture: false,
            aggregate_view_active: false,
        });
        assert_eq!(report.links.len(), 1);
        let annotation = &report.links[0];
        let leader = annotation
            .leader
            .expect("an offset single-link label must keep a leader");
        assert_eq!(leader[0], annotation.anchor);
        assert!(!annotation.rect.contains(annotation.anchor));
    }
}
