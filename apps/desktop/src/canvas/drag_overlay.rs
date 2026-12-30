use iced::widget::canvas;
use iced::Point;
use topo_core::{Layer, LinkIndex, Point as WorldPoint, Status};
use topo_render::{LinkGeometry, LinkLineStyle, Projection, Scene};

use super::{clip_segment_to_frame, status_color, DragOverlay, ViewTransform};

pub(super) const HIGH_FANOUT_LINK_THRESHOLD: usize = 24;
// Kept in sync with topo-render's LINK_WIDTH_LOGICAL, which is not exported
// through that crate's public API.
const DRAG_LINK_WIDTH: f32 = 1.5;
const DRAG_L2_LONG_DASH_SEGMENTS: [f32; 2] = [14.0, 6.0];
const DRAG_L3_DOT_SEGMENTS: [f32; 2] = [0.1, 4.0];
const HIGH_FANOUT_NO_AA_MIN_DPI: f64 = 2.0;
const POINT_CONTINUITY_EPSILON: f32 = 1.0e-3;

const STATUS_COUNT: usize = 4;
const LAYER_COUNT: usize = 3;
const BATCH_COUNT: usize = STATUS_COUNT * LAYER_COUNT;

#[derive(Clone, Debug, PartialEq)]
struct PreparedDragLink {
    link_index: LinkIndex,
    status: Status,
    layer: Layer,
    endpoints: [Point; 2],
    runs: Vec<Vec<Point>>,
}

pub(super) struct PreparedDragLinks {
    visible_link_count: usize,
    links: Vec<PreparedDragLink>,
    draw_order: Vec<usize>,
}

impl PreparedDragLinks {
    pub(super) fn is_high_fanout(&self) -> bool {
        self.visible_link_count >= HIGH_FANOUT_LINK_THRESHOLD
    }

    pub(super) fn should_isolate_antialiasing(&self, dpi_scale: f64) -> bool {
        self.is_high_fanout()
            && dpi_scale.is_finite()
            && dpi_scale >= HIGH_FANOUT_NO_AA_MIN_DPI
            && !self.links.is_empty()
    }

    pub(super) fn runs_for(&self, link_index: LinkIndex) -> Option<&[Vec<Point>]> {
        self.links
            .binary_search_by_key(&link_index, |link| link.link_index)
            .ok()
            .map(|index| self.links[index].runs.as_slice())
    }

    pub(super) fn endpoints_for(&self, link_index: LinkIndex) -> Option<[Point; 2]> {
        self.links
            .binary_search_by_key(&link_index, |link| link.link_index)
            .ok()
            .map(|index| self.links[index].endpoints)
    }

    pub(super) fn link_indices(&self) -> impl Iterator<Item = LinkIndex> + '_ {
        self.links.iter().map(|link| link.link_index)
    }

    fn in_draw_order(&self) -> impl Iterator<Item = &PreparedDragLink> + '_ {
        self.draw_order.iter().map(|&index| &self.links[index])
    }
}

pub(super) fn prepare_drag_links(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    drag: &DragOverlay,
    frame_width: f32,
    frame_height: f32,
) -> PreparedDragLinks {
    let snapshot = scene.snapshot();
    let is_moving = |index| drag.moving_nodes.binary_search(&index).is_ok();
    let delta_for = |index| {
        if is_moving(index) {
            drag.delta_world
        } else {
            WorldPoint::new(0.0, 0.0)
        }
    };
    let mut visible_link_count = 0_usize;
    let mut links = Vec::with_capacity(drag.moving_links.len());

    for &link_index in &drag.moving_links {
        let Some(link) = snapshot.links.get(link_index as usize) else {
            continue;
        };
        let Some(geometry) = scene.link_geometry(link_index) else {
            continue;
        };
        if geometry.points.len() < 2 || !projection.link_filter_visible(link_index) {
            continue;
        }
        visible_link_count += 1;

        let source_delta = delta_for(geometry.source_node);
        let target_delta = delta_for(geometry.target_node);
        let runs = clipped_drag_runs(
            geometry,
            source_delta,
            target_delta,
            transform,
            frame_width,
            frame_height,
        );
        if !runs.is_empty() {
            let endpoints = [
                canvas_point(transform.world_to_logical(moved_geometry_point(
                    geometry,
                    0,
                    source_delta,
                    target_delta,
                ))),
                canvas_point(transform.world_to_logical(moved_geometry_point(
                    geometry,
                    geometry.points.len() - 1,
                    source_delta,
                    target_delta,
                ))),
            ];
            links.push(PreparedDragLink {
                link_index,
                status: link.status,
                layer: link.layer,
                endpoints,
                runs,
            });
        }
    }
    links.sort_unstable_by_key(|link| link.link_index);
    let mut draw_order = (0..links.len()).collect::<Vec<_>>();
    draw_order.sort_by(|&left, &right| {
        let left_link = &links[left];
        let right_link = &links[right];
        compare_draw_order(
            left_link,
            &snapshot.links[left_link.link_index as usize].id,
            right_link,
            &snapshot.links[right_link.link_index as usize].id,
        )
    });

    PreparedDragLinks {
        visible_link_count,
        links,
        draw_order,
    }
}

fn compare_draw_order(
    left: &PreparedDragLink,
    left_id: &str,
    right: &PreparedDragLink,
    right_id: &str,
) -> std::cmp::Ordering {
    left.layer
        .cmp(&right.layer)
        .then_with(|| left_id.cmp(right_id))
}

pub(super) fn draw_drag_links(
    frame: &mut canvas::Frame<iced::Renderer>,
    prepared: &PreparedDragLinks,
) {
    if prepared.links.is_empty() {
        return;
    }
    if prepared.is_high_fanout() {
        let mut batches = DragLineBatches::new();
        for link in prepared.in_draw_order() {
            for run in &link.runs {
                batches.append_polyline(link.status, link.layer, run);
            }
        }
        batches.draw(frame);
        return;
    }

    for link in prepared.in_draw_order() {
        let Some(path) = logical_runs_path(&link.runs) else {
            continue;
        };
        let dash = drag_link_dash_segments(link.layer);
        let mut stroke = canvas::Stroke::default()
            .with_color(status_color(link.status))
            .with_width(DRAG_LINK_WIDTH)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);
        if !dash.is_empty() {
            stroke.line_dash = canvas::LineDash {
                segments: dash,
                offset: 0,
            };
        }
        frame.stroke(&path, stroke);
    }
}

pub(super) fn disable_drag_antialiasing(
    mut geometry: canvas::Geometry<iced::Renderer>,
) -> canvas::Geometry<iced::Renderer> {
    if let iced_tiny_skia::Geometry::Live { primitives, .. } = &mut geometry {
        for primitive in primitives {
            if let iced_tiny_skia::Primitive::Fill { paint, .. } = primitive {
                paint.anti_alias = false;
            }
        }
    }
    geometry
}

fn clipped_drag_runs(
    geometry: &LinkGeometry,
    source_delta: WorldPoint,
    target_delta: WorldPoint,
    transform: ViewTransform,
    frame_width: f32,
    frame_height: f32,
) -> Vec<Vec<Point>> {
    let logical = geometry
        .points
        .iter()
        .enumerate()
        .map(|(point_index, _)| {
            transform.world_to_logical(moved_geometry_point(
                geometry,
                point_index,
                source_delta,
                target_delta,
            ))
        })
        .collect::<Vec<_>>();
    let mut runs = Vec::new();
    let mut run = Vec::with_capacity(logical.len());

    for pair in logical.windows(2) {
        let Some(clipped) = clip_segment_to_frame(
            (pair[0].x, pair[0].y),
            (pair[1].x, pair[1].y),
            frame_width,
            frame_height,
        ) else {
            finish_run(&mut runs, &mut run);
            continue;
        };
        let start = Point::new(clipped[0].0 as f32, clipped[0].1 as f32);
        let end = Point::new(clipped[1].0 as f32, clipped[1].1 as f32);
        if points_match(start, end) {
            continue;
        }
        if let Some(last) = run.last().copied() {
            if points_match(last, start) {
                if !points_match(last, end) {
                    run.push(end);
                }
                continue;
            }
        } else {
            run.push(start);
            run.push(end);
            continue;
        }
        finish_run(&mut runs, &mut run);
        run.push(start);
        run.push(end);
    }
    finish_run(&mut runs, &mut run);
    runs
}

fn finish_run(runs: &mut Vec<Vec<Point>>, run: &mut Vec<Point>) {
    if run.len() >= 2 {
        runs.push(std::mem::take(run));
    } else {
        run.clear();
    }
}

fn points_match(left: Point, right: Point) -> bool {
    (left.x - right.x).abs() <= POINT_CONTINUITY_EPSILON
        && (left.y - right.y).abs() <= POINT_CONTINUITY_EPSILON
}

pub(super) fn moved_geometry_point(
    geometry: &LinkGeometry,
    point_index: usize,
    source_delta: WorldPoint,
    target_delta: WorldPoint,
) -> WorldPoint {
    let point = geometry.points[point_index];
    if geometry.self_loop || source_delta == target_delta {
        return translated_point(point, source_delta);
    }
    // LinkGeometry samples its curves at uniform parameter steps, so blending
    // endpoint displacements by that parameter preserves each arc's shape.
    let parameter = point_index as f64 / (geometry.points.len() - 1) as f64;
    let source_weight = 1.0 - parameter;
    WorldPoint::new(
        point.x + source_delta.x * source_weight + target_delta.x * parameter,
        point.y + source_delta.y * source_weight + target_delta.y * parameter,
    )
}

fn translated_point(point: WorldPoint, delta: WorldPoint) -> WorldPoint {
    WorldPoint::new(point.x + delta.x, point.y + delta.y)
}

fn canvas_point(point: topo_render::LogicalPoint) -> Point {
    Point::new(point.x as f32, point.y as f32)
}

pub(super) fn logical_runs_path(runs: &[Vec<Point>]) -> Option<canvas::Path> {
    if runs.iter().all(|run| run.len() < 2) {
        return None;
    }
    Some(canvas::Path::new(|builder| {
        for run in runs {
            let Some((&first, rest)) = run.split_first() else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            builder.move_to(first);
            for &point in rest {
                builder.line_to(point);
            }
        }
    }))
}

fn drag_link_dash_segments(layer: Layer) -> &'static [f32] {
    match topo_render::link_line_style_for_layer(layer) {
        LinkLineStyle::Solid => &[],
        LinkLineStyle::LongDash => &DRAG_L2_LONG_DASH_SEGMENTS,
        LinkLineStyle::Dotted => &DRAG_L3_DOT_SEGMENTS,
    }
}

#[derive(Default)]
struct DragLineBatch {
    vertices: Vec<Point>,
    polygon_sizes: Vec<u8>,
}

impl DragLineBatch {
    fn push_polygon(&mut self, points: &[Point]) {
        debug_assert!((3..=u8::MAX as usize).contains(&points.len()));
        self.vertices.extend_from_slice(points);
        self.polygon_sizes.push(points.len() as u8);
    }

    fn polygons(&self) -> impl Iterator<Item = &[Point]> + '_ {
        let mut start = 0_usize;
        self.polygon_sizes.iter().map(move |&size| {
            let end = start + usize::from(size);
            let polygon = &self.vertices[start..end];
            start = end;
            polygon
        })
    }
}

pub(super) struct DragLineBatches {
    batches: [DragLineBatch; BATCH_COUNT],
}

impl DragLineBatches {
    pub(super) fn new() -> Self {
        Self {
            batches: std::array::from_fn(|_| DragLineBatch::default()),
        }
    }

    pub(super) fn append_polyline(&mut self, status: Status, layer: Layer, points: &[Point]) {
        if points.len() < 2 {
            return;
        }
        let batch = &mut self.batches[batch_index(layer, status)];
        match topo_render::link_line_style_for_layer(layer) {
            LinkLineStyle::Solid => append_solid_polyline(batch, points),
            LinkLineStyle::LongDash => append_dashed_polyline(
                batch,
                points,
                f64::from(DRAG_L2_LONG_DASH_SEGMENTS[0]),
                f64::from(DRAG_L2_LONG_DASH_SEGMENTS[1]),
            ),
            LinkLineStyle::Dotted => append_dotted_polyline(
                batch,
                points,
                f64::from(DRAG_L3_DOT_SEGMENTS[0]),
                f64::from(DRAG_L3_DOT_SEGMENTS[1]),
            ),
        }
    }

    pub(super) fn draw(&self, frame: &mut canvas::Frame<iced::Renderer>) {
        // Keep static link compositing order: physical, L2, then L3.
        for layer_slot in 0..LAYER_COUNT {
            for status_slot in 0..STATUS_COUNT {
                let batch = &self.batches[layer_slot * STATUS_COUNT + status_slot];
                if batch.vertices.is_empty() {
                    continue;
                }
                let status = match status_slot {
                    0 => Status::Up,
                    1 => Status::Down,
                    2 => Status::Degraded,
                    _ => Status::Unknown,
                };
                let path = canvas::Path::new(|builder| {
                    for polygon in batch.polygons() {
                        builder.move_to(polygon[0]);
                        for &point in &polygon[1..] {
                            builder.line_to(point);
                        }
                        builder.close();
                    }
                });
                frame.fill(&path, status_color(status));
            }
        }
    }
}

fn batch_index(layer: Layer, status: Status) -> usize {
    let status_slot = match status {
        Status::Up => 0,
        Status::Down => 1,
        Status::Degraded => 2,
        Status::Unknown => 3,
    };
    layer.slot() * STATUS_COUNT + status_slot
}

fn append_solid_polyline(batch: &mut DragLineBatch, points: &[Point]) {
    let mut previous_direction = None;
    let mut first_point = None;
    let mut last_point = None;
    for pair in points.windows(2) {
        let Some((length, unit_x, unit_y)) = segment_basis(pair[0], pair[1]) else {
            continue;
        };
        first_point.get_or_insert(pair[0]);
        if let Some((previous_x, previous_y)) = previous_direction {
            append_join(batch, pair[0], previous_x, previous_y, unit_x, unit_y);
        }
        append_quad(batch, pair[0], unit_x, unit_y, 0.0, length);
        previous_direction = Some((unit_x, unit_y));
        last_point = Some(pair[1]);
    }
    if let (Some(first), Some(last)) = (first_point, last_point) {
        let half_width = f64::from(DRAG_LINK_WIDTH) * 0.5;
        append_round_polygon(batch, f64::from(first.x), f64::from(first.y), half_width);
        append_round_polygon(batch, f64::from(last.x), f64::from(last.y), half_width);
    }
}

fn append_dashed_polyline(batch: &mut DragLineBatch, points: &[Point], dash: f64, gap: f64) {
    if !dash.is_finite() || !gap.is_finite() || dash <= 1.0e-5 || gap <= 1.0e-5 {
        return;
    }

    let half_width = f64::from(DRAG_LINK_WIDTH) * 0.5;
    let mut phase_remaining = dash;
    let mut painted = true;
    let mut previous_direction = None;
    let mut last_painted_end = None;

    for pair in points.windows(2) {
        let Some((length, unit_x, unit_y)) = segment_basis(pair[0], pair[1]) else {
            continue;
        };
        let mut cursor = 0.0;
        let mut continues_to_next_segment = false;
        while length - cursor > 1.0e-5 {
            let step = phase_remaining.min(length - cursor);
            let starts_at = cursor;
            let ends_at = cursor + step;
            let finishes_phase = phase_remaining - step <= 1.0e-5;
            if painted && step > 1.0e-5 {
                append_quad(batch, pair[0], unit_x, unit_y, starts_at, ends_at);
                if starts_at <= 1.0e-5 {
                    if let Some((previous_x, previous_y)) = previous_direction {
                        append_join(batch, pair[0], previous_x, previous_y, unit_x, unit_y);
                    } else {
                        append_round_polygon(
                            batch,
                            f64::from(pair[0].x),
                            f64::from(pair[0].y),
                            half_width,
                        );
                    }
                } else {
                    let cap = point_along(pair[0], unit_x, unit_y, starts_at);
                    append_round_polygon(batch, f64::from(cap.x), f64::from(cap.y), half_width);
                }
                if finishes_phase {
                    let cap = point_along(pair[0], unit_x, unit_y, ends_at);
                    append_round_polygon(batch, f64::from(cap.x), f64::from(cap.y), half_width);
                } else if ends_at >= length - 1.0e-5 {
                    continues_to_next_segment = true;
                }
                last_painted_end = Some(point_along(pair[0], unit_x, unit_y, ends_at));
            }
            cursor = ends_at;
            phase_remaining -= step;
            if finishes_phase {
                phase_remaining = if painted { gap } else { dash };
                painted = !painted;
            }
        }
        previous_direction = continues_to_next_segment.then_some((unit_x, unit_y));
    }

    if previous_direction.is_some() {
        if let Some(end) = last_painted_end {
            append_round_polygon(batch, f64::from(end.x), f64::from(end.y), half_width);
        }
    }
}

fn append_dotted_polyline(batch: &mut DragLineBatch, points: &[Point], dash: f64, gap: f64) {
    if !dash.is_finite() || !gap.is_finite() || dash <= 1.0e-5 || gap <= 1.0e-5 {
        return;
    }
    let total_length = points
        .windows(2)
        .filter_map(|pair| segment_basis(pair[0], pair[1]).map(|basis| basis.0))
        .sum::<f64>();
    if total_length <= 1.0e-5 {
        return;
    }

    let radius = f64::from(DRAG_LINK_WIDTH) * 0.5;
    let period = dash + gap;
    // A round-capped 0.1 dash reads as a line-width dot. Batch that footprint
    // at the renderer pattern's center-to-center pitch instead of a thin sliver.
    let mut next_center = (dash * 0.5).min(total_length * 0.5);
    let mut travelled = 0.0;
    for pair in points.windows(2) {
        let Some((length, unit_x, unit_y)) = segment_basis(pair[0], pair[1]) else {
            continue;
        };
        let segment_end = travelled + length;
        while next_center <= segment_end + 1.0e-5 {
            let local = (next_center - travelled).clamp(0.0, length);
            let center = point_along(pair[0], unit_x, unit_y, local);
            append_round_polygon(batch, f64::from(center.x), f64::from(center.y), radius);
            next_center += period;
        }
        travelled = segment_end;
    }
}

fn segment_basis(start: Point, end: Point) -> Option<(f64, f64, f64)> {
    let dx = f64::from(end.x) - f64::from(start.x);
    let dy = f64::from(end.y) - f64::from(start.y);
    let length = dx.hypot(dy);
    if !length.is_finite() || length <= 1.0e-5 {
        return None;
    }
    Some((length, dx / length, dy / length))
}

fn point_along(start: Point, unit_x: f64, unit_y: f64, distance: f64) -> Point {
    Point::new(
        (f64::from(start.x) + unit_x * distance) as f32,
        (f64::from(start.y) + unit_y * distance) as f32,
    )
}

fn append_quad(
    batch: &mut DragLineBatch,
    start: Point,
    unit_x: f64,
    unit_y: f64,
    from: f64,
    to: f64,
) {
    let half_width = f64::from(DRAG_LINK_WIDTH) * 0.5;
    let normal_x = -unit_y * half_width;
    let normal_y = unit_x * half_width;
    let start_x = f64::from(start.x) + unit_x * from;
    let start_y = f64::from(start.y) + unit_y * from;
    let end_x = f64::from(start.x) + unit_x * to;
    let end_y = f64::from(start.y) + unit_y * to;

    batch.push_polygon(&[
        Point::new((start_x + normal_x) as f32, (start_y + normal_y) as f32),
        Point::new((end_x + normal_x) as f32, (end_y + normal_y) as f32),
        Point::new((end_x - normal_x) as f32, (end_y - normal_y) as f32),
        Point::new((start_x - normal_x) as f32, (start_y - normal_y) as f32),
    ]);
}

fn append_join(
    batch: &mut DragLineBatch,
    center: Point,
    previous_x: f64,
    previous_y: f64,
    next_x: f64,
    next_y: f64,
) {
    let cross = previous_x * next_y - previous_y * next_x;
    let dot = previous_x * next_x + previous_y * next_y;
    let half_width = f64::from(DRAG_LINK_WIDTH) * 0.5;
    if cross.abs() <= 1.0e-8 {
        if dot < 0.0 {
            append_round_polygon(batch, f64::from(center.x), f64::from(center.y), half_width);
        }
        return;
    }
    let (previous_offset_x, previous_offset_y, next_offset_x, next_offset_y) = if cross > 0.0 {
        (
            previous_y * half_width,
            -previous_x * half_width,
            next_y * half_width,
            -next_x * half_width,
        )
    } else {
        (
            -previous_y * half_width,
            previous_x * half_width,
            -next_y * half_width,
            next_x * half_width,
        )
    };
    let center_x = f64::from(center.x);
    let center_y = f64::from(center.y);
    let (first_x, first_y, second_x, second_y) = if cross > 0.0 {
        (
            next_offset_x,
            next_offset_y,
            previous_offset_x,
            previous_offset_y,
        )
    } else {
        (
            previous_offset_x,
            previous_offset_y,
            next_offset_x,
            next_offset_y,
        )
    };
    batch.push_polygon(&[
        center,
        Point::new((center_x + first_x) as f32, (center_y + first_y) as f32),
        Point::new((center_x + second_x) as f32, (center_y + second_y) as f32),
    ]);
}

const OCTAGON_UNIT_POINTS: [(f64, f64); 8] = [
    (1.0, 0.0),
    (0.707_106_77, -0.707_106_77),
    (0.0, -1.0),
    (-0.707_106_77, -0.707_106_77),
    (-1.0, 0.0),
    (-0.707_106_77, 0.707_106_77),
    (0.0, 1.0),
    (0.707_106_77, 0.707_106_77),
];

fn append_round_polygon(batch: &mut DragLineBatch, center_x: f64, center_y: f64, radius: f64) {
    let points = OCTAGON_UNIT_POINTS.map(|(unit_x, unit_y)| {
        Point::new(
            (center_x + unit_x * radius) as f32,
            (center_y + unit_y * radius) as f32,
        )
    });
    batch.push_polygon(&points);
}

#[cfg(test)]
mod tests {
    use super::*;
    use topo_render::{Camera, Viewport, WorldRect};

    fn signed_area(quad: &[Point]) -> f64 {
        quad.iter()
            .zip(quad.iter().cycle().skip(1))
            .take(quad.len())
            .map(|(left, right)| {
                f64::from(left.x) * f64::from(right.y) - f64::from(right.x) * f64::from(left.y)
            })
            .sum::<f64>()
            * 0.5
    }

    fn bounds(polygon: &[Point]) -> (f32, f32, f32, f32) {
        polygon.iter().fold(
            (
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ),
            |(min_x, min_y, max_x, max_y), point| {
                (
                    min_x.min(point.x),
                    min_y.min(point.y),
                    max_x.max(point.x),
                    max_y.max(point.y),
                )
            },
        )
    }

    fn quad_areas(batch: &DragLineBatch) -> Vec<f64> {
        batch
            .polygons()
            .filter(|polygon| polygon.len() == 4)
            .map(|polygon| signed_area(polygon).abs())
            .collect()
    }

    fn quadratic_points(
        start: WorldPoint,
        control: WorldPoint,
        end: WorldPoint,
    ) -> Vec<WorldPoint> {
        (0..=32)
            .map(|step| {
                let t = step as f64 / 32.0;
                let one_minus = 1.0 - t;
                WorldPoint::new(
                    one_minus * one_minus * start.x
                        + 2.0 * one_minus * t * control.x
                        + t * t * end.x,
                    one_minus * one_minus * start.y
                        + 2.0 * one_minus * t * control.y
                        + t * t * end.y,
                )
            })
            .collect()
    }

    fn geometry_from_points(
        points: Vec<WorldPoint>,
        self_loop: bool,
        slot_count: u32,
    ) -> LinkGeometry {
        let bounds = WorldRect::from_points(&points);
        LinkGeometry {
            link_index: 0,
            source_node: 0,
            target_node: if self_loop { 0 } else { 1 },
            slot_index: 0,
            slot_count,
            self_loop,
            points,
            bounds,
        }
    }

    fn identity_transform() -> ViewTransform {
        ViewTransform::from_camera(
            Camera::new(WorldPoint::new(50.0, 50.0), 1.0).expect("camera builds"),
            Viewport::new(100.0, 100.0, 1.0).expect("viewport builds"),
        )
    }

    #[test]
    fn parallel_arcs_interpolate_endpoint_motion_without_overlap() {
        let start = WorldPoint::new(0.0, 0.0);
        let end = WorldPoint::new(100.0, 0.0);
        let first = geometry_from_points(
            quadratic_points(start, WorldPoint::new(50.0, -30.0), end),
            false,
            2,
        );
        let second = geometry_from_points(
            quadratic_points(start, WorldPoint::new(50.0, -50.0), end),
            false,
            2,
        );
        let source_delta = WorldPoint::new(0.0, 24.0);
        let unchanged = WorldPoint::new(0.0, 0.0);

        let first_mid = moved_geometry_point(&first, 16, source_delta, unchanged);
        let second_mid = moved_geometry_point(&second, 16, source_delta, unchanged);
        assert_eq!(
            moved_geometry_point(&first, 0, source_delta, unchanged),
            WorldPoint::new(0.0, 24.0)
        );
        assert_eq!(
            moved_geometry_point(&first, 32, source_delta, unchanged),
            end
        );
        assert!((first_mid.y - (-3.0)).abs() < 1.0e-9);
        assert!((second_mid.y - (-13.0)).abs() < 1.0e-9);
        assert!(((first_mid.y - second_mid.y) - 10.0).abs() < 1.0e-9);
        assert!((first_mid.y - 12.0).abs() > 10.0);

        let target_only = moved_geometry_point(&first, 16, unchanged, WorldPoint::new(0.0, 18.0));
        assert!((target_only.y - (-6.0)).abs() < 1.0e-9);

        let common_delta = WorldPoint::new(7.0, -9.0);
        for (index, point) in first.points.iter().enumerate() {
            assert_eq!(
                moved_geometry_point(&first, index, common_delta, common_delta),
                translated_point(*point, common_delta)
            );
        }
    }

    #[test]
    fn self_loop_translates_rigidly_as_a_closed_curve() {
        let center = WorldPoint::new(20.0, 30.0);
        let mut points = (0..=32)
            .map(|step| {
                let angle = std::f64::consts::TAU * step as f64 / 32.0;
                WorldPoint::new(center.x + angle.cos() * 38.0, center.y + angle.sin() * 38.0)
            })
            .collect::<Vec<_>>();
        *points.last_mut().expect("loop has an endpoint") = points[0];
        let geometry = geometry_from_points(points.clone(), true, 2);
        let delta = WorldPoint::new(12.0, -7.0);
        let moved = geometry
            .points
            .iter()
            .enumerate()
            .map(|(index, _)| moved_geometry_point(&geometry, index, delta, delta))
            .collect::<Vec<_>>();

        assert_eq!(geometry.points.first(), geometry.points.last());
        assert_eq!(moved.first(), moved.last());
        for (before, after) in geometry.points.iter().zip(&moved) {
            assert_eq!(*after, translated_point(*before, delta));
        }
        assert_eq!(
            moved_geometry_point(&geometry, 16, delta, WorldPoint::new(100.0, 100.0)),
            translated_point(geometry.points[16], delta)
        );
    }

    #[test]
    fn drag_clipping_keeps_curved_runs_inside_the_margin() {
        let geometry = geometry_from_points(
            vec![
                WorldPoint::new(-50.0, 50.0),
                WorldPoint::new(20.0, 50.0),
                WorldPoint::new(80.0, 30.0),
                WorldPoint::new(150.0, 50.0),
                WorldPoint::new(200.0, 50.0),
                WorldPoint::new(80.0, 50.0),
                WorldPoint::new(-40.0, 50.0),
            ],
            false,
            2,
        );
        let unchanged = WorldPoint::new(0.0, 0.0);
        let runs = clipped_drag_runs(
            &geometry,
            unchanged,
            unchanged,
            identity_transform(),
            100.0,
            100.0,
        );

        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].len(), 4);
        assert_eq!(runs[0][2], Point::new(80.0, 30.0));
        assert_eq!(runs[1].len(), 3);
        assert!(runs.iter().flatten().all(|point| {
            point.x >= -super::super::CLIP_MARGIN_PX as f32
                && point.x <= 100.0 + super::super::CLIP_MARGIN_PX as f32
                && point.y >= -super::super::CLIP_MARGIN_PX as f32
                && point.y <= 100.0 + super::super::CLIP_MARGIN_PX as f32
        }));

        let huge = geometry_from_points(
            vec![
                WorldPoint::new(-1.0e18, 50.0),
                WorldPoint::new(1.0e18, 50.0),
            ],
            false,
            1,
        );
        let huge_runs = clipped_drag_runs(
            &huge,
            unchanged,
            unchanged,
            identity_transform(),
            100.0,
            100.0,
        );
        assert_eq!(huge_runs.len(), 1);
        assert!(huge_runs[0]
            .iter()
            .all(|point| point.x.is_finite() && point.y.is_finite()));
    }

    #[test]
    fn drag_stroke_style_matches_renderer_contract() {
        assert_eq!(DRAG_LINK_WIDTH, 1.5);
        assert!(drag_link_dash_segments(Layer::Physical).is_empty());
        assert_eq!(
            drag_link_dash_segments(Layer::L2),
            &DRAG_L2_LONG_DASH_SEGMENTS
        );
        assert_eq!(drag_link_dash_segments(Layer::L3), &DRAG_L3_DOT_SEGMENTS);
        assert_eq!(DRAG_L2_LONG_DASH_SEGMENTS, [14.0, 6.0]);
        assert_eq!(DRAG_L3_DOT_SEGMENTS, [0.1, 4.0]);
    }

    #[test]
    fn drag_draw_order_is_layer_major_with_stable_ids() {
        let link = |layer| PreparedDragLink {
            link_index: 0,
            status: Status::Up,
            layer,
            endpoints: [Point::new(0.0, 0.0); 2],
            runs: Vec::new(),
        };
        let mut links = [
            (link(Layer::L3), "l3-a"),
            (link(Layer::Physical), "p-z"),
            (link(Layer::L2), "l2-b"),
            (link(Layer::Physical), "p-a"),
        ];
        links.sort_by(|(left, left_id), (right, right_id)| {
            compare_draw_order(left, left_id, right, right_id)
        });

        assert_eq!(
            links
                .iter()
                .map(|(link, id)| (link.layer, *id))
                .collect::<Vec<_>>(),
            vec![
                (Layer::Physical, "p-a"),
                (Layer::Physical, "p-z"),
                (Layer::L2, "l2-b"),
                (Layer::L3, "l3-a"),
            ]
        );
    }

    #[test]
    fn batched_drag_geometry_is_layer_major_and_consistently_wound() {
        let mut batches = DragLineBatches::new();
        batches.append_polyline(
            Status::Up,
            Layer::Physical,
            &[Point::new(0.0, 0.0), Point::new(100.0, 0.0)],
        );
        batches.append_polyline(
            Status::Down,
            Layer::Physical,
            &[Point::new(100.0, 100.0), Point::new(0.0, 100.0)],
        );
        batches.append_polyline(
            Status::Degraded,
            Layer::L2,
            &[Point::new(20.0, 0.0), Point::new(20.0, 100.0)],
        );
        let physical_up = batch_index(Layer::Physical, Status::Up);
        let physical_down = batch_index(Layer::Physical, Status::Down);
        let l2_degraded = batch_index(Layer::L2, Status::Degraded);
        assert_eq!(
            batches
                .batches
                .iter()
                .enumerate()
                .filter_map(|(index, batch)| (!batch.vertices.is_empty()).then_some(index))
                .collect::<Vec<_>>(),
            vec![physical_up, physical_down, l2_degraded]
        );
        assert!(physical_up < LAYER_COUNT && physical_down < LAYER_COUNT);
        assert_eq!(l2_degraded, STATUS_COUNT + 2);

        assert_eq!(
            quad_areas(&batches.batches[physical_up]),
            vec![f64::from(DRAG_LINK_WIDTH) * 100.0]
        );
        assert!(batches
            .batches
            .iter()
            .flat_map(DragLineBatch::polygons)
            .all(|polygon| { signed_area(polygon) < 0.0 }));
    }

    #[test]
    fn batched_drag_dashes_match_renderer_patterns_and_keep_dots_visible() {
        let mut batches = DragLineBatches::new();
        batches.append_polyline(
            Status::Up,
            Layer::L2,
            &[Point::new(0.0, 0.0), Point::new(23.0, 0.0)],
        );
        let l2 = &batches.batches[batch_index(Layer::L2, Status::Up)];
        assert_eq!(
            quad_areas(l2),
            vec![
                14.0 * f64::from(DRAG_LINK_WIDTH),
                3.0 * f64::from(DRAG_LINK_WIDTH)
            ]
        );
        assert_eq!(
            l2.polygon_sizes
                .iter()
                .map(|&size| usize::from(size))
                .collect::<Vec<_>>(),
            vec![4, 8, 8, 4, 8, 8]
        );
        assert!(l2.polygons().all(|polygon| signed_area(polygon) < 0.0));

        let mut dots = DragLineBatches::new();
        dots.append_polyline(
            Status::Up,
            Layer::L3,
            &[Point::new(0.0, 0.0), Point::new(12.0, 0.0)],
        );
        let l3 = &dots.batches[batch_index(Layer::L3, Status::Up)];
        let dot_polygons = l3.polygons().collect::<Vec<_>>();
        assert_eq!(dot_polygons.len(), 3);
        let mut centers = Vec::new();
        for polygon in &dot_polygons {
            assert_eq!(polygon.len(), 8);
            assert!(signed_area(polygon) < 0.0);
            let (min_x, min_y, max_x, max_y) = bounds(polygon);
            assert!((max_x - min_x - DRAG_LINK_WIDTH).abs() < 1.0e-5);
            assert!((max_y - min_y - DRAG_LINK_WIDTH).abs() < 1.0e-5);
            centers.push((min_x + max_x) * 0.5);
        }
        let expected_centers = [0.05_f32, 4.15, 8.25];
        for (actual, expected) in centers.iter().zip(expected_centers) {
            assert!((*actual - expected).abs() < 1.0e-5);
        }
        assert!((centers[1] - centers[0] - 4.1).abs() < 1.0e-5);
        assert!((centers[2] - centers[1] - 4.1).abs() < 1.0e-5);

        let mut degenerate = DragLineBatches::new();
        degenerate.append_polyline(
            Status::Up,
            Layer::Physical,
            &[Point::new(4.0, 4.0), Point::new(4.0, 4.0)],
        );
        assert!(degenerate
            .batches
            .iter()
            .all(|batch| batch.vertices.is_empty()));
    }

    #[test]
    fn batched_drag_dashes_continue_across_polyline_segments() {
        let mut batches = DragLineBatches::new();
        batches.append_polyline(
            Status::Up,
            Layer::L2,
            &[
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(20.0, 0.0),
                Point::new(24.0, 0.0),
            ],
        );
        let l2 = &batches.batches[batch_index(Layer::L2, Status::Up)];
        assert_eq!(l2.polygon_sizes.len(), 7);
        assert_eq!(
            quad_areas(l2),
            vec![
                10.0 * f64::from(DRAG_LINK_WIDTH),
                4.0 * f64::from(DRAG_LINK_WIDTH),
                4.0 * f64::from(DRAG_LINK_WIDTH)
            ]
        );
    }

    #[test]
    fn batched_drag_joins_fill_outer_corners_on_diagonal_turns() {
        let mut batches = DragLineBatches::new();
        batches.append_polyline(
            Status::Up,
            Layer::Physical,
            &[
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(10.0, 10.0),
            ],
        );
        let physical = &batches.batches[batch_index(Layer::Physical, Status::Up)];
        let join = physical
            .polygons()
            .find(|polygon| polygon.len() == 3)
            .expect("diagonal turn produces a join polygon");
        assert!(join.contains(&Point::new(10.0, 0.0)));
        assert!(join.contains(&Point::new(10.75, 0.0)));
        assert!(join.contains(&Point::new(10.0, -0.75)));
        assert!(signed_area(join) < 0.0);

        let mut right_turn = DragLineBatches::new();
        right_turn.append_polyline(
            Status::Up,
            Layer::Physical,
            &[
                Point::new(20.0, 0.0),
                Point::new(30.0, 0.0),
                Point::new(30.0, -10.0),
            ],
        );
        let physical_turn = &right_turn.batches[batch_index(Layer::Physical, Status::Up)];
        let right_join = physical_turn
            .polygons()
            .find(|polygon| polygon.len() == 3)
            .expect("right turn produces a join polygon");
        assert!(right_join.contains(&Point::new(30.0, 0.0)));
        assert!(right_join.contains(&Point::new(30.75, 0.0)));
        assert!(right_join.contains(&Point::new(30.0, 0.75)));
        assert!(signed_area(right_join) < 0.0);
    }

    #[test]
    fn high_fanout_modes_share_curved_runs_and_only_isolate_at_2x_dpi() {
        let curved = quadratic_points(
            WorldPoint::new(0.0, 0.0),
            WorldPoint::new(50.0, -30.0),
            WorldPoint::new(100.0, 0.0),
        );
        let geometry = geometry_from_points(curved, false, 2);
        let source_delta = WorldPoint::new(0.0, 10.0);
        let target_delta = WorldPoint::new(0.0, 0.0);
        let runs = clipped_drag_runs(
            &geometry,
            source_delta,
            target_delta,
            identity_transform(),
            100.0,
            100.0,
        );
        assert_eq!(runs[0].len(), 33);
        let transform = identity_transform();
        let link = PreparedDragLink {
            link_index: 0,
            status: Status::Up,
            layer: Layer::Physical,
            endpoints: [
                canvas_point(transform.world_to_logical(moved_geometry_point(
                    &geometry,
                    0,
                    source_delta,
                    target_delta,
                ))),
                canvas_point(transform.world_to_logical(moved_geometry_point(
                    &geometry,
                    geometry.points.len() - 1,
                    source_delta,
                    target_delta,
                ))),
            ],
            runs,
        };
        let low = PreparedDragLinks {
            visible_link_count: HIGH_FANOUT_LINK_THRESHOLD - 1,
            links: vec![link.clone()],
            draw_order: vec![0],
        };
        let high = PreparedDragLinks {
            visible_link_count: HIGH_FANOUT_LINK_THRESHOLD,
            links: vec![link],
            draw_order: vec![0],
        };

        assert!(!low.is_high_fanout());
        assert!(high.is_high_fanout());
        assert_eq!(low.links, high.links);
        assert_eq!(low.runs_for(0).expect("link runs")[0].len(), 33);
        assert_eq!(high.endpoints_for(0), Some(low.links[0].endpoints));
        assert!(!high.should_isolate_antialiasing(1.99));
        assert!(high.should_isolate_antialiasing(2.0));
        assert!(!high.should_isolate_antialiasing(f64::NAN));
        assert!(!low.should_isolate_antialiasing(2.0));
    }

    #[test]
    fn disabling_drag_antialiasing_only_changes_fill_paints() {
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, iced::Size::new(64.0, 64.0));
        let path = canvas::Path::rectangle(Point::new(2.0, 2.0), iced::Size::new(20.0, 20.0));
        frame.fill(&path, iced::Color::BLACK);
        frame.stroke(&path, canvas::Stroke::default());

        let geometry = disable_drag_antialiasing(frame.into_geometry());
        match geometry {
            iced_tiny_skia::Geometry::Live { primitives, .. } => {
                assert_eq!(primitives.len(), 2);
                match &primitives[0] {
                    iced_tiny_skia::Primitive::Fill { paint, .. } => {
                        assert!(!paint.anti_alias);
                    }
                    _ => panic!("first primitive should be a fill"),
                }
                match &primitives[1] {
                    iced_tiny_skia::Primitive::Stroke { paint, .. } => {
                        assert!(paint.anti_alias);
                    }
                    _ => panic!("second primitive should be a stroke"),
                }
            }
            iced_tiny_skia::Geometry::Cache(_) => panic!("frame geometry should be live"),
        }
    }
}
