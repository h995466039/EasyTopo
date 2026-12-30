use iced::widget::canvas;
use iced::{Color, Point};
use topo_core::{Direction, LinkIndex};
use topo_render::{Projection, Scene};

use super::{
    clipped_logical_segments, draw_direction_arrow, draw_overlay_link_polyline,
    moved_link_world_point, DragOverlay, PreparedDragLinks, Selection, ViewTransform, SELECTED,
};
use crate::analysis::{IncidentAnalysis, IncidentNodePath, IncidentSource};

const MAX_BASIS_HOPS: usize = 8;
const BASIS_HALO: Color = Color::from_rgb8(232, 242, 255);
const BASIS_HALO_WIDTH: f32 = 7.2;
const BASIS_STROKE_WIDTH: f32 = 3.0;

#[cfg(test)]
pub(super) fn visible_polyline_midpoint(
    points: &[topo_core::Point],
    transform: ViewTransform,
    frame_width: f32,
    frame_height: f32,
) -> Option<topo_render::LogicalPoint> {
    let segments = clipped_logical_segments(points, transform, frame_width, frame_height, false);
    visible_segment_anchor(&segments).map(|(midpoint, _)| midpoint)
}

fn visible_segment_anchor(
    segments: &[[Point; 2]],
) -> Option<(topo_render::LogicalPoint, (f64, f64))> {
    let total_length = segments
        .iter()
        .map(|[start, end]| screen_segment_length(*start, *end))
        .sum::<f64>();
    if !total_length.is_finite() || total_length <= f64::EPSILON {
        return None;
    }
    let midpoint = total_length * 0.5;
    let mut traversed = 0.0;
    let mut last_segment = None;
    for [start, end] in segments {
        let delta_x = f64::from(end.x - start.x);
        let delta_y = f64::from(end.y - start.y);
        let length = delta_x.hypot(delta_y);
        if length <= f64::EPSILON {
            continue;
        }
        last_segment = Some((*start, *end, delta_x / length, delta_y / length));
        if traversed + length >= midpoint {
            let ratio = ((midpoint - traversed) / length).clamp(0.0, 1.0);
            return Some((
                topo_render::LogicalPoint::new(
                    f64::from(start.x) + delta_x * ratio,
                    f64::from(start.y) + delta_y * ratio,
                ),
                (delta_x / length, delta_y / length),
            ));
        }
        traversed += length;
    }
    last_segment.map(|(_, end, tangent_x, tangent_y)| {
        (
            topo_render::LogicalPoint::new(f64::from(end.x), f64::from(end.y)),
            (tangent_x, tangent_y),
        )
    })
}

fn screen_segment_length(start: Point, end: Point) -> f64 {
    f64::from(end.x - start.x).hypot(f64::from(end.y - start.y))
}

#[derive(Clone, Debug)]
pub(super) struct VisibleSourceLink {
    pub link_index: LinkIndex,
    pub segments: Vec<[Point; 2]>,
    pub midpoint: topo_render::LogicalPoint,
    pub tangent: (f64, f64),
}

pub(super) fn visible_link_segments(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    link_index: LinkIndex,
    drag: Option<&DragOverlay>,
    frame_width: f32,
    frame_height: f32,
) -> Vec<[Point; 2]> {
    let Some(geometry) = scene.link_geometry(link_index) else {
        return Vec::new();
    };
    if geometry.points.len() < 2 {
        return Vec::new();
    }

    let moving = drag.is_some_and(|drag| {
        drag.moving_nodes
            .binary_search(&geometry.source_node)
            .is_ok()
            || drag
                .moving_nodes
                .binary_search(&geometry.target_node)
                .is_ok()
    });
    let visible = if moving {
        projection.link_filter_visible(geometry.link_index)
    } else {
        projection.link_draw_visible(scene, geometry.link_index)
    };
    if !visible {
        return Vec::new();
    }
    let mut points = Vec::with_capacity(geometry.points.len());
    for point_index in 0..geometry.points.len() {
        let Some((_, point)) = moved_link_world_point(geometry, drag, point_index) else {
            return Vec::new();
        };
        points.push(point);
    }
    clipped_logical_segments(&points, transform, frame_width, frame_height, false)
}

pub(super) fn visible_source_link_geometry(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    drag: Option<&DragOverlay>,
    frame_width: f32,
    frame_height: f32,
) -> Option<VisibleSourceLink> {
    let IncidentSource::Link(id) = &incident.source else {
        return None;
    };
    let geometry = scene.link_geometry_by_id(id)?;
    let link = scene.snapshot().links.get(geometry.link_index as usize)?;
    if !incident.layers.contains(link.layer) {
        return None;
    }
    let segments = visible_link_segments(
        scene,
        projection,
        transform,
        geometry.link_index,
        drag,
        frame_width,
        frame_height,
    );
    let (midpoint, tangent) = visible_segment_anchor(&segments)?;
    Some(VisibleSourceLink {
        link_index: geometry.link_index,
        segments,
        midpoint,
        tangent,
    })
}

pub(super) fn visible_source_link_midpoint(
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    drag: Option<&DragOverlay>,
    frame_width: f32,
    frame_height: f32,
) -> Option<topo_render::LogicalPoint> {
    visible_source_link_geometry(
        scene,
        projection,
        transform,
        incident,
        drag,
        frame_width,
        frame_height,
    )
    .map(|source| source.midpoint)
}

pub(super) fn selected_basis_path(
    scene: &Scene,
    incident: &IncidentAnalysis,
    selection: &Selection,
) -> Option<IncidentNodePath> {
    if incident.source_control_only {
        return None;
    }
    let node_id = match selection {
        Selection::Node { id } => id.as_str(),
        Selection::Nodes { ids } if ids.len() == 1 => ids[0].as_str(),
        _ => return None,
    };
    let node = scene.node_index(node_id)?;
    scene.snapshot().nodes.get(node as usize)?;
    let distance = incident
        .node_distances
        .get(node as usize)
        .copied()
        .flatten()?;
    if distance == 0 || usize::from(distance) > MAX_BASIS_HOPS {
        return None;
    }
    let path = incident.node_path(node)?;
    (path.hops.len() == usize::from(distance) && !path.hops.is_empty()).then_some(path)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_selected_basis_links(
    frame: &mut canvas::Frame<iced::Renderer>,
    scene: &Scene,
    projection: &Projection,
    transform: ViewTransform,
    incident: &IncidentAnalysis,
    selection: &Selection,
    aggregate_view_active: bool,
    prepared_drag_links: Option<&PreparedDragLinks>,
) {
    if aggregate_view_active {
        return;
    }
    let Some(path) = selected_basis_path(scene, incident, selection) else {
        return;
    };
    if !projection.node_filter_visible(path.target) {
        return;
    }

    for hop in path.hops.iter().take(MAX_BASIS_HOPS) {
        let link_index = hop.link;
        let Some(link) = scene.snapshot().links.get(link_index as usize) else {
            continue;
        };
        if !incident.layers.contains(link.layer)
            || !projection.link_filter_visible(link_index)
            || incident
                .link_distances
                .get(link_index as usize)
                .copied()
                .flatten()
                == Some(0)
            || matches!(&incident.source, IncidentSource::Link(id) if id == &link.id)
        {
            continue;
        }
        let Some(geometry) = scene.link_geometry(link_index) else {
            continue;
        };
        if geometry.points.len() < 2 {
            continue;
        }
        let moving_runs = prepared_drag_links.and_then(|prepared| prepared.runs_for(link_index));
        if moving_runs.is_none() && !projection.link_draw_visible(scene, link_index) {
            continue;
        }

        draw_overlay_link_polyline(
            frame,
            geometry,
            moving_runs,
            transform,
            BASIS_HALO,
            BASIS_HALO_WIDTH,
        );
        draw_overlay_link_polyline(
            frame,
            geometry,
            moving_runs,
            transform,
            SELECTED,
            BASIS_STROKE_WIDTH,
        );
        if link.direction == Direction::Forward {
            draw_direction_arrow(frame, geometry, moving_runs, transform, SELECTED);
        }
    }
}

pub(super) fn source_marker_label(incident: &IncidentAnalysis) -> &'static str {
    match incident.source {
        IncidentSource::Node(_) => "事故源",
        IncidentSource::Link(_) => "源链路",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{IncidentDirection, ViewMode};
    use crate::pipeline::load_pipeline;
    use iced::Size;
    use serde_json::json;
    use std::path::PathBuf;
    use topo_core::{LayerMask, Limits, Point as WorldPoint};
    use topo_render::{Camera, ProjectionConfig, Viewport};

    fn fixture_path(file: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/sample")
            .join(file)
    }

    fn scene_from_value(value: serde_json::Value, positions: &[WorldPoint]) -> Scene {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        Scene::from_validated(&package, positions, &|| false).unwrap()
    }

    fn projection_for(
        scene: &Scene,
        center: WorldPoint,
        zoom: f64,
        config: ProjectionConfig,
    ) -> Projection {
        Projection::new(
            scene,
            Camera::new(center, zoom).expect("camera builds"),
            Viewport::new(800.0, 600.0, 1.0).expect("viewport builds"),
            config,
            &|| false,
        )
        .expect("projection builds")
    }

    fn live_primitives(geometry: &iced_tiny_skia::Geometry) -> &[iced_tiny_skia::Primitive] {
        match geometry {
            iced_tiny_skia::Geometry::Live { primitives, .. } => primitives,
            iced_tiny_skia::Geometry::Cache(_) => panic!("geometry should be live"),
        }
    }

    fn stroke_width(primitive: &iced_tiny_skia::Primitive) -> Option<f32> {
        match primitive {
            iced_tiny_skia::Primitive::Stroke { stroke, .. } => Some(stroke.width),
            iced_tiny_skia::Primitive::Fill { .. } => None,
        }
    }

    fn reference_midpoint(points: &[WorldPoint]) -> WorldPoint {
        let lengths = points
            .windows(2)
            .map(|pair| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y))
            .collect::<Vec<_>>();
        let half = lengths.iter().sum::<f64>() * 0.5;
        let mut traversed = 0.0;
        for (pair, length) in points.windows(2).zip(lengths) {
            if traversed + length >= half {
                let ratio = ((half - traversed) / length).clamp(0.0, 1.0);
                return WorldPoint::new(
                    pair[0].x + (pair[1].x - pair[0].x) * ratio,
                    pair[0].y + (pair[1].y - pair[0].y) * ratio,
                );
            }
            traversed += length;
        }
        *points.last().unwrap()
    }

    #[test]
    fn visible_midpoint_uses_arc_length_for_two_point_curved_parallel_and_clipped_links() {
        let projection = projection_for(
            &scene_from_value(
                json!({
                    "schema_version": "1.0",
                    "network_id": "midpoint-empty",
                    "name": "Midpoint empty",
                    "nodes": [],
                    "ports": [],
                    "links": []
                }),
                &[],
            ),
            WorldPoint::new(0.0, 0.0),
            1.0,
            ProjectionConfig::default(),
        );
        let transform = ViewTransform::from_projection(&projection);

        let straight = visible_polyline_midpoint(
            &[WorldPoint::new(-200.0, 0.0), WorldPoint::new(200.0, 0.0)],
            transform,
            800.0,
            600.0,
        )
        .expect("straight midpoint exists");
        assert!((straight.x - 400.0).abs() < 1.0e-6);
        assert!((straight.y - 300.0).abs() < 1.0e-6);

        let curved = visible_polyline_midpoint(
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(0.0, 100.0),
                WorldPoint::new(300.0, 100.0),
            ],
            transform,
            800.0,
            600.0,
        )
        .expect("curved midpoint exists");
        assert!((curved.x - 500.0).abs() < 1.0e-6);
        assert!((curved.y - 400.0).abs() < 1.0e-6);

        let parallel_left = visible_polyline_midpoint(
            &[WorldPoint::new(0.0, 0.0), WorldPoint::new(300.0, 0.0)],
            transform,
            800.0,
            600.0,
        )
        .expect("first parallel link midpoint exists");
        let parallel_right = visible_polyline_midpoint(
            &[WorldPoint::new(0.0, 10.0), WorldPoint::new(300.0, 10.0)],
            transform,
            800.0,
            600.0,
        )
        .expect("second parallel link midpoint exists");
        assert!((parallel_left.x - parallel_right.x).abs() < 1.0e-6);
        assert!((parallel_right.y - parallel_left.y - 10.0).abs() < 1.0e-6);

        let clipped = visible_polyline_midpoint(
            &[
                WorldPoint::new(-1_000.0, 100.0),
                WorldPoint::new(300.0, 100.0),
            ],
            transform,
            800.0,
            600.0,
        )
        .expect("clipped midpoint exists");
        assert!(
            (clipped.x - 342.0).abs() < 1.0e-6,
            "clipped midpoint should use the visible span, got {clipped:?}"
        );
        assert!((clipped.y - 400.0).abs() < 1.0e-6);
        assert!(visible_polyline_midpoint(
            &[
                WorldPoint::new(1_000.0, 1_000.0),
                WorldPoint::new(1_200.0, 1_100.0),
            ],
            transform,
            800.0,
            600.0,
        )
        .is_none());
    }

    #[test]
    fn hrp_source_marker_uses_the_visible_polyline_midpoint_and_link_label() {
        let loaded = load_pipeline(&fixture_path("branch-ha.topo.json")).unwrap();
        let scene = &loaded.scene;
        let geometry = scene
            .link_geometry_by_id("br-phy-fw-hb")
            .expect("heartbeat geometry exists");
        let first = geometry.points[0];
        let last = *geometry.points.last().unwrap();
        let world_midpoint = reference_midpoint(&geometry.points);
        let camera = Camera::new(world_midpoint, 2.0).expect("camera builds");
        let viewport = Viewport::new(2_000.0, 1_600.0, 1.0).expect("viewport builds");
        let projection = Projection::new(
            scene,
            camera,
            viewport,
            ProjectionConfig::default(),
            &|| false,
        )
        .expect("projection builds");
        let transform = ViewTransform::from_projection(&projection);
        let incident = IncidentAnalysis::compute(
            scene,
            IncidentSource::Link("br-phy-fw-hb".to_owned()),
            2,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();

        let center = visible_source_link_midpoint(
            scene,
            &projection,
            transform,
            &incident,
            None,
            2_000.0,
            1_600.0,
        )
        .expect("visible midpoint exists");
        let expected = transform.world_to_logical(world_midpoint);
        assert!((center.x - expected.x).abs() < 1.0e-6);
        assert!((center.y - expected.y).abs() < 1.0e-6);
        let last_logical = transform.world_to_logical(last);
        assert!(
            (center.x - last_logical.x).hypot(center.y - last_logical.y) > 20.0,
            "the source marker must not collapse onto the final endpoint"
        );
        let first_logical = transform.world_to_logical(first);
        assert!((center.x - first_logical.x).hypot(center.y - first_logical.y) > 20.0);
        assert_eq!(source_marker_label(&incident), "源链路");
    }

    #[test]
    fn visible_source_midpoint_follows_drag_preview_and_current_projection() {
        let scene = scene_from_value(
            json!({
                "schema_version": "1.0",
                "network_id": "dragging-source",
                "name": "Dragging source",
                "nodes": [
                    {"id": "n0", "name": "N0", "tier": "core", "status": "up", "layers": ["physical"]},
                    {"id": "n1", "name": "N1", "tier": "core", "status": "up", "layers": ["physical"]}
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
            &[WorldPoint::new(0.0, 0.0), WorldPoint::new(200.0, 0.0)],
        );
        let projection = projection_for(
            &scene,
            WorldPoint::new(100.0, 0.0),
            1.0,
            ProjectionConfig {
                drag_excluded_nodes: vec!["n0".to_owned(), "n1".to_owned()],
                ..ProjectionConfig::default()
            },
        );
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("l0".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(0b111),
        )
        .unwrap();
        let drag = DragOverlay {
            group_id: None,
            moving_nodes: vec![0, 1],
            moving_links: vec![0],
            delta_world: WorldPoint::new(0.0, 100.0),
        };
        let dragged = visible_source_link_midpoint(
            &scene,
            &projection,
            ViewTransform::from_projection(&projection),
            &incident,
            Some(&drag),
            800.0,
            600.0,
        )
        .expect("dragged midpoint exists");
        assert!((dragged.x - 400.0).abs() < 1.0e-6);
        assert!((dragged.y - 400.0).abs() < 1.0e-6);

        let static_projection = projection_for(
            &scene,
            WorldPoint::new(100.0, 0.0),
            1.0,
            ProjectionConfig::default(),
        );
        let preview_camera = Camera::new(WorldPoint::new(50.0, 0.0), 2.0).unwrap();
        let preview = visible_source_link_midpoint(
            &scene,
            &static_projection,
            ViewTransform::from_camera(preview_camera, static_projection.viewport()),
            &incident,
            None,
            800.0,
            600.0,
        )
        .expect("preview midpoint exists");
        assert!((preview.x - 500.0).abs() < 1.0e-6);
        assert!((preview.y - 300.0).abs() < 1.0e-6);

        let moved_far = DragOverlay {
            delta_world: WorldPoint::new(0.0, 350.0),
            ..drag
        };
        assert!(visible_source_link_midpoint(
            &scene,
            &projection,
            ViewTransform::from_projection(&projection),
            &incident,
            Some(&moved_far),
            800.0,
            600.0,
        )
        .is_none());
    }

    #[test]
    fn selected_basis_uses_predecessor_path_at_most_eight_real_links() {
        let loaded = load_pipeline(&fixture_path("branch-ha.topo.json")).unwrap();
        let analysis = IncidentAnalysis::compute_filtered(
            &loaded.scene,
            IncidentSource::Node("n03".to_owned()),
            8,
            IncidentDirection::Both,
            ViewMode::Physical.layer_mask(),
            None,
        )
        .unwrap();
        let path = selected_basis_path(
            &loaded.scene,
            &analysis,
            &Selection::Node {
                id: "n09".to_owned(),
            },
        )
        .expect("AP-01 has a three-hop basis");
        let ids = path
            .hops
            .iter()
            .map(|hop| loaded.scene.snapshot().links[hop.link as usize].id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            vec!["br-phy-fw1-core1", "br-phy-core1-acc", "br-phy-acc-ap1"]
        );
        assert!(selected_basis_path(
            &loaded.scene,
            &analysis,
            &Selection::Node {
                id: "n03".to_owned()
            }
        )
        .is_none());

        let nodes = (0..=8)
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
        let ports = (0..=8)
            .map(|index| {
                json!({
                    "id": format!("p{index}"),
                    "node_id": format!("n{index}"),
                    "name": format!("P{index}"),
                    "status": "up"
                })
            })
            .collect::<Vec<_>>();
        let links = (0..8)
            .map(|index| {
                json!({
                    "id": format!("l{index}"),
                    "name": format!("L{index}"),
                    "layer": "physical",
                    "source_port": format!("p{index}"),
                    "target_port": format!("p{}", index + 1),
                    "direction": "both",
                    "status": "up"
                })
            })
            .collect::<Vec<_>>();
        let positions = (0..=8)
            .map(|index| WorldPoint::new(index as f64 * 100.0, 0.0))
            .collect::<Vec<_>>();
        let chain = scene_from_value(
            json!({
                "schema_version": "1.0",
                "network_id": "eight-hop-basis",
                "name": "Eight hop basis",
                "nodes": nodes,
                "ports": ports,
                "links": links
            }),
            &positions,
        );
        let chain_analysis = IncidentAnalysis::compute(
            &chain,
            IncidentSource::Node("n0".to_owned()),
            8,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();
        let eight = selected_basis_path(
            &chain,
            &chain_analysis,
            &Selection::Node {
                id: "n8".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(eight.hops.len(), 8);
        assert!(eight
            .hops
            .iter()
            .all(|hop| (hop.link as usize) < chain.snapshot().links.len()));
    }

    #[test]
    fn basis_draw_respects_filters_selection_control_and_projection_invalidation() {
        let scene = scene_from_value(
            json!({
                "schema_version": "1.0",
                "network_id": "basis-draw",
                "name": "Basis draw",
                "nodes": [
                    {"id": "n0", "name": "N0", "tier": "core", "status": "up", "layers": ["physical", "l2"]},
                    {"id": "n1", "name": "N1", "tier": "core", "status": "up", "layers": ["physical", "l2"]},
                    {"id": "n2", "name": "N2", "tier": "core", "status": "up", "layers": ["physical", "l2"]},
                    {"id": "n3", "name": "N3", "tier": "core", "status": "up", "layers": ["physical"]}
                ],
                "ports": [
                    {"id": "p0", "node_id": "n0", "name": "P0", "status": "up"},
                    {"id": "p1", "node_id": "n1", "name": "P1", "status": "up"},
                    {"id": "p2", "node_id": "n2", "name": "P2", "status": "up"},
                    {"id": "p3", "node_id": "n3", "name": "P3", "status": "up"}
                ],
                "links": [
                    {
                        "id": "l01",
                        "name": "L01",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p1",
                        "direction": "both",
                        "status": "up"
                    },
                    {
                        "id": "l12",
                        "name": "L12",
                        "layer": "l2",
                        "source_port": "p1",
                        "target_port": "p2",
                        "direction": "both",
                        "status": "up"
                    },
                    {
                        "id": "l03",
                        "name": "L03",
                        "layer": "physical",
                        "source_port": "p0",
                        "target_port": "p3",
                        "direction": "both",
                        "status": "up"
                    }
                ]
            }),
            &[
                WorldPoint::new(0.0, 0.0),
                WorldPoint::new(100.0, 0.0),
                WorldPoint::new(200.0, 0.0),
                WorldPoint::new(100.0, 100.0),
            ],
        );
        let incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(0b111),
        )
        .unwrap();
        let selection = Selection::Node {
            id: "n2".to_owned(),
        };
        let full = projection_for(
            &scene,
            WorldPoint::new(0.0, 0.0),
            1.0,
            ProjectionConfig::default(),
        );
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.0.into());
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_selected_basis_links(
            &mut frame,
            &scene,
            &full,
            ViewTransform::from_projection(&full),
            &incident,
            &selection,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        let primitives = live_primitives(&geometry);
        assert_eq!(
            primitives.len(),
            4,
            "only the two predecessor links are enhanced"
        );
        assert_eq!(stroke_width(&primitives[0]), Some(BASIS_HALO_WIDTH));
        assert_eq!(stroke_width(&primitives[1]), Some(BASIS_STROKE_WIDTH));
        assert_eq!(stroke_width(&primitives[2]), Some(BASIS_HALO_WIDTH));
        assert_eq!(stroke_width(&primitives[3]), Some(BASIS_STROKE_WIDTH));
        let moved_bounds = primitives[0].visible_bounds();

        let physical = projection_for(
            &scene,
            WorldPoint::new(0.0, 0.0),
            1.0,
            ProjectionConfig {
                layers: ViewMode::Physical.layer_mask(),
                ..ProjectionConfig::default()
            },
        );
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_selected_basis_links(
            &mut frame,
            &scene,
            &physical,
            ViewTransform::from_projection(&physical),
            &incident,
            &selection,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        assert_eq!(
            live_primitives(&geometry).len(),
            2,
            "a hidden l2 hop must not leak through the basis overlay"
        );

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_selected_basis_links(
            &mut frame,
            &scene,
            &full,
            ViewTransform::from_projection(&full),
            &incident,
            &selection,
            true,
            None,
        );
        assert!(live_primitives(&frame.into_geometry()).is_empty());

        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_selected_basis_links(
            &mut frame,
            &scene,
            &full,
            ViewTransform::from_projection(&full),
            &incident,
            &Selection::Node {
                id: "n0".to_owned(),
            },
            false,
            None,
        );
        assert!(live_primitives(&frame.into_geometry()).is_empty());

        let mut control_only = incident.clone();
        control_only.source_control_only = true;
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_selected_basis_links(
            &mut frame,
            &scene,
            &full,
            ViewTransform::from_projection(&full),
            &control_only,
            &selection,
            false,
            None,
        );
        assert!(live_primitives(&frame.into_geometry()).is_empty());

        let shifted = projection_for(
            &scene,
            WorldPoint::new(50.0, 0.0),
            1.0,
            ProjectionConfig::default(),
        );
        let mut frame = canvas::Frame::new(&renderer, Size::new(800.0, 600.0));
        draw_selected_basis_links(
            &mut frame,
            &scene,
            &shifted,
            ViewTransform::from_projection(&shifted),
            &incident,
            &selection,
            false,
            None,
        );
        let geometry = frame.into_geometry();
        let shifted_bounds = live_primitives(&geometry)[0].visible_bounds();
        assert!(
            (f64::from(moved_bounds.x) - f64::from(shifted_bounds.x) - 50.0).abs() < 1.0e-3,
            "basis geometry must follow the current projection without a stale overlay"
        );

        let side_path = selected_basis_path(
            &scene,
            &incident,
            &Selection::Node {
                id: "n3".to_owned(),
            },
        )
        .expect("changing selection rebuilds the basis path");
        assert_eq!(side_path.hops.len(), 1);
        assert_eq!(
            scene.snapshot().links[side_path.hops[0].link as usize].id,
            "l03"
        );
    }
}
