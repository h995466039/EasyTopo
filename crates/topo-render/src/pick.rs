use std::collections::BTreeMap;

use serde::Serialize;
use topo_core::{Direction, Layer, LinkIndex, Point, Status};

use crate::aggregate::StatusHistogram;
use crate::camera::{
    medium_merge_key, DetailLevel, Projection, AGGREGATE_MAX_RADIUS_LOGICAL, LINK_WIDTH_LOGICAL,
};
use crate::error::RenderError;
use crate::geometry::{
    distance, distance_to_polygon, distance_to_polyline, shape_points_logical, LogicalPoint,
    WorldRect,
};
use crate::render::{aggregate_radius_logical, port_logical_positions};
use crate::scene::Scene;

pub const DEFAULT_PICK_TOLERANCE_LOGICAL: f64 = 5.0;
pub const PRIORITY_PORT: u8 = 1;
pub const PRIORITY_NODE: u8 = 2;
pub const PRIORITY_AGGREGATE: u8 = 2;
pub const PRIORITY_LINK: u8 = 3;
const PARALLEL_PICK_MARGIN_WORLD: f64 = 128.0;
const PORT_MARKER_RADIUS_LOGICAL: f64 = 2.4;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NodePick {
    pub node_id: String,
    pub status: Status,
    pub tier: topo_core::Tier,
    pub position_world: Point,
    pub distance_logical: f64,
    pub priority: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AggregatePick {
    pub key: String,
    pub center_world: Point,
    pub member_ids: Vec<String>,
    pub abnormal_count: usize,
    pub down_count: usize,
    pub degraded_count: usize,
    pub unknown_count: usize,
    pub distance_logical: f64,
    pub priority: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LinkPick {
    pub link_id: String,
    pub member_link_ids: Vec<String>,
    pub source_node_id: String,
    pub target_node_id: String,
    pub source_port_id: String,
    pub target_port_id: String,
    pub layer: Layer,
    pub direction: Direction,
    pub status: Status,
    pub status_counts: StatusHistogram,
    pub distance_logical: f64,
    pub hit_tolerance_logical: f64,
    pub priority: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PortPick {
    pub port_id: String,
    pub node_id: String,
    pub position_logical: LogicalPoint,
    pub distance_logical: f64,
    pub priority: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum PickHit {
    Node(NodePick),
    Aggregate(AggregatePick),
    Link(LinkPick),
    Port(PortPick),
}

impl PickHit {
    pub fn stable_id(&self) -> &str {
        match self {
            Self::Node(hit) => &hit.node_id,
            Self::Aggregate(hit) => &hit.key,
            Self::Link(hit) => &hit.link_id,
            Self::Port(hit) => &hit.port_id,
        }
    }

    pub fn member_ids(&self) -> Vec<String> {
        match self {
            Self::Node(hit) => vec![hit.node_id.clone()],
            Self::Aggregate(hit) => hit.member_ids.clone(),
            Self::Link(hit) => hit.member_link_ids.clone(),
            Self::Port(hit) => vec![hit.port_id.clone()],
        }
    }

    pub fn distance_logical(&self) -> f64 {
        match self {
            Self::Node(hit) => hit.distance_logical,
            Self::Aggregate(hit) => hit.distance_logical,
            Self::Link(hit) => hit.distance_logical,
            Self::Port(hit) => hit.distance_logical,
        }
    }

    pub fn priority(&self) -> u8 {
        match self {
            Self::Node(hit) => hit.priority,
            Self::Aggregate(hit) => hit.priority,
            Self::Link(hit) => hit.priority,
            Self::Port(hit) => hit.priority,
        }
    }
}

pub fn pick_at(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
    tolerance: f64,
) -> Option<PickHit> {
    pick_at_with_cancel(scene, projection, pointer_logical, tolerance, &|| false)
        .expect("non-cancellable pick cannot be cancelled")
}

pub fn pick_at_with_cancel(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
    tolerance: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<PickHit>, RenderError> {
    Ok(
        pick_candidates_with_cancel(scene, projection, pointer_logical, tolerance, cancel)?
            .into_iter()
            .next(),
    )
}

pub fn pick_at_default(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
) -> Option<PickHit> {
    pick_at_default_with_cancel(scene, projection, pointer_logical, &|| false)
        .expect("non-cancellable pick cannot be cancelled")
}

pub fn pick_at_default_with_cancel(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<PickHit>, RenderError> {
    pick_at_with_cancel(
        scene,
        projection,
        pointer_logical,
        DEFAULT_PICK_TOLERANCE_LOGICAL,
        cancel,
    )
}

pub fn pick_candidates(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
    tolerance: f64,
) -> Vec<PickHit> {
    pick_candidates_with_cancel(scene, projection, pointer_logical, tolerance, &|| false)
        .expect("non-cancellable pick cannot be cancelled")
}

pub fn pick_candidates_with_cancel(
    scene: &Scene,
    projection: &Projection,
    pointer_logical: LogicalPoint,
    tolerance: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<PickHit>, RenderError> {
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Ok(Vec::new());
    }
    if !pointer_logical.x.is_finite() || !pointer_logical.y.is_finite() {
        return Ok(Vec::new());
    }
    let mut hits = match projection.detail_level() {
        DetailLevel::Overview => {
            pick_overview(scene, projection, pointer_logical, tolerance, cancel)?
        }
        _ => pick_individual(scene, projection, pointer_logical, tolerance, cancel)?,
    };
    hits.sort_by(|left, right| {
        left.priority()
            .cmp(&right.priority())
            .then_with(|| left.distance_logical().total_cmp(&right.distance_logical()))
            .then_with(|| left.stable_id().cmp(right.stable_id()))
    });
    Ok(hits)
}

fn pick_overview(
    scene: &Scene,
    projection: &Projection,
    pointer: LogicalPoint,
    tolerance: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<PickHit>, RenderError> {
    let view = projection
        .aggregate_view(scene, cancel)?
        .expect("overview projection must provide an aggregate view");
    let pointer_world = projection.logical_to_world(pointer);
    let marker_radius = AGGREGATE_MAX_RADIUS_LOGICAL + tolerance + 8.0;
    let query_rect = rect_around_world(pointer_world, marker_radius / projection.camera().zoom);
    let mut hits = Vec::new();

    for (offset, candidate) in view
        .representation_grid
        .query_rect(query_rect)
        .into_iter()
        .enumerate()
    {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let Some(representation) = view.representations.get(candidate as usize) else {
            continue;
        };
        let center_logical = projection.world_to_logical(representation.center_world);
        if representation.is_aggregate() {
            let radius = aggregate_radius_logical(representation.count());
            let surface_distance = (distance(pointer, center_logical) - radius).max(0.0);
            if surface_distance <= tolerance {
                hits.push(PickHit::Aggregate(AggregatePick {
                    key: representation.key.clone(),
                    center_world: representation.center_world,
                    member_ids: representation.member_ids.clone(),
                    abnormal_count: representation.abnormal_count,
                    down_count: representation.down_count,
                    degraded_count: representation.degraded_count,
                    unknown_count: representation.unknown_count,
                    distance_logical: surface_distance,
                    priority: PRIORITY_AGGREGATE,
                }));
            }
        } else if let crate::aggregate::PrimaryKind::Node { node_index } = &representation.kind {
            if let Some(node) = scene.snapshot().nodes.get(*node_index as usize) {
                let center = projection.world_to_logical(representation.center_world);
                let radius = projection.node_radius_logical();
                let polygon =
                    shape_points_logical(center, radius, scene.node_outline_tier(*node_index));
                let surface_distance = distance_to_polygon(pointer, &polygon);
                if surface_distance <= tolerance {
                    hits.push(PickHit::Node(NodePick {
                        node_id: node.id.clone(),
                        status: node.status,
                        tier: node.tier,
                        position_world: representation.center_world,
                        distance_logical: surface_distance,
                        priority: PRIORITY_NODE,
                    }));
                }
            }
        }
    }

    let edge_radius = marker_radius + 12.0;
    let edge_rect = rect_around_world(pointer_world, edge_radius / projection.camera().zoom);
    let link_tolerance = LINK_WIDTH_LOGICAL * 0.5 + tolerance;
    for (offset, candidate) in view.edge_grid.query_rect(edge_rect).into_iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        let Some(edge) = view.aggregate_edges.get(candidate as usize) else {
            continue;
        };
        if edge.member_link_indices.is_empty() {
            continue;
        }
        let hit_distance = if edge.internal {
            let Some(source) = view.representation_by_key(&edge.source_key) else {
                continue;
            };
            let center = projection.world_to_logical(source.center_world);
            let ring_radius = aggregate_radius_logical(source.count()) + 4.0;
            (distance(pointer, center) - ring_radius).abs()
        } else {
            let source = projection.world_to_logical(edge.source_center);
            let target = projection.world_to_logical(edge.target_center);
            distance_to_polyline(pointer, &[source, target], false)
        };
        if hit_distance <= link_tolerance {
            if let Some(link_pick) = link_pick_for_members(
                scene,
                &edge.member_link_indices,
                edge.status_counts,
                hit_distance,
                link_tolerance,
            ) {
                hits.push(PickHit::Link(link_pick));
            }
        }
    }
    if cancel() {
        return Err(RenderError::Cancelled);
    }
    Ok(hits)
}

fn pick_individual(
    scene: &Scene,
    projection: &Projection,
    pointer: LogicalPoint,
    tolerance: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<PickHit>, RenderError> {
    let pointer_world = projection.logical_to_world(pointer);
    let node_radius = projection.node_radius_logical();
    let node_margin = node_radius + tolerance + 12.0;
    let node_query = rect_around_world(pointer_world, node_margin / projection.camera().zoom);
    let node_candidates = scene.dynamic.node_grid.query_rect(node_query);
    let mut hits = Vec::new();

    if projection.detail_level() == DetailLevel::Inspection {
        for (offset, candidate) in node_candidates.iter().enumerate() {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            if !projection.node_draw_visible(*candidate) {
                continue;
            }
            for (port_index, port_position) in port_logical_positions(scene, projection, *candidate)
            {
                let port_distance = distance(pointer, port_position);
                if port_distance <= tolerance + PORT_MARKER_RADIUS_LOGICAL {
                    if let (Some(node), Some(port)) = (
                        scene.snapshot().nodes.get(*candidate as usize),
                        scene.snapshot().ports.get(port_index as usize),
                    ) {
                        hits.push(PickHit::Port(PortPick {
                            port_id: port.id.clone(),
                            node_id: node.id.clone(),
                            position_logical: port_position,
                            distance_logical: (port_distance - PORT_MARKER_RADIUS_LOGICAL).max(0.0),
                            priority: PRIORITY_PORT,
                        }));
                    }
                }
            }
        }
    }

    for (offset, candidate) in node_candidates.into_iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if !projection.node_draw_visible(candidate) {
            continue;
        }
        let Some(node) = scene.snapshot().nodes.get(candidate as usize) else {
            continue;
        };
        let Some(position) = scene.dynamic.positions.get(candidate as usize) else {
            continue;
        };
        let center = projection.world_to_logical(*position);
        let polygon = shape_points_logical(center, node_radius, scene.node_outline_tier(candidate));
        let surface_distance = distance_to_polygon(pointer, &polygon);
        if surface_distance <= tolerance {
            hits.push(PickHit::Node(NodePick {
                node_id: node.id.clone(),
                status: node.status,
                tier: node.tier,
                position_world: *position,
                distance_logical: surface_distance,
                priority: PRIORITY_NODE,
            }));
        }
    }

    let link_tolerance = LINK_WIDTH_LOGICAL * 0.5 + tolerance;
    let link_margin_world = if projection.detail_level() == DetailLevel::Reduced {
        PARALLEL_PICK_MARGIN_WORLD + (link_tolerance + 16.0) / projection.camera().zoom
    } else {
        (link_tolerance + 20.0) / projection.camera().zoom
    };
    let link_query = rect_around_world(pointer_world, link_margin_world);
    let link_candidates = scene.dynamic.link_grid.query_rect(link_query);
    let mut visible_links = Vec::new();
    for (offset, candidate) in link_candidates.into_iter().enumerate() {
        if offset % 128 == 0 && cancel() {
            return Err(RenderError::Cancelled);
        }
        if projection.link_draw_visible(scene, candidate) {
            visible_links.push(candidate);
        }
    }

    if projection.detail_level() == DetailLevel::Reduced {
        let mut groups = BTreeMap::new();
        for link in visible_links {
            groups
                .entry(medium_merge_key(scene, link))
                .or_insert_with(Vec::new)
                .push(link);
        }
        for (offset, (_, mut members)) in groups.into_iter().enumerate() {
            if offset % 64 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            members.sort_by(|&left, &right| {
                scene.snapshot().links[left as usize]
                    .id
                    .cmp(&scene.snapshot().links[right as usize].id)
            });
            let first_index = members[0];
            let first_edge = &scene.network_index().link_edges[first_index as usize];
            let points = if first_edge.source_node == first_edge.target_node
                || scene.link_has_horizontal_route(first_index)
            {
                scene
                    .link_geometry(first_index)
                    .map(|geometry| {
                        geometry
                            .points
                            .iter()
                            .map(|point| projection.world_to_logical(*point))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            } else {
                let source_position = scene.dynamic.positions[first_edge.source_node as usize];
                let target_position = scene.dynamic.positions[first_edge.target_node as usize];
                vec![
                    projection.world_to_logical(source_position),
                    projection.world_to_logical(target_position),
                ]
            };
            if points.is_empty() {
                continue;
            }
            let hit_distance = distance_to_polyline(pointer, &points, false);
            if hit_distance <= link_tolerance {
                let mut histogram = StatusHistogram::default();
                for &member in &members {
                    histogram.record(scene.snapshot().links[member as usize].status);
                }
                if let Some(link_pick) =
                    link_pick_for_members(scene, &members, histogram, hit_distance, link_tolerance)
                {
                    hits.push(PickHit::Link(link_pick));
                }
            }
        }
    } else {
        for (offset, link_index) in visible_links.into_iter().enumerate() {
            if offset % 128 == 0 && cancel() {
                return Err(RenderError::Cancelled);
            }
            let Some(geometry) = scene.link_geometry(link_index) else {
                continue;
            };
            let logical_points: Vec<LogicalPoint> = geometry
                .points
                .iter()
                .map(|point| projection.world_to_logical(*point))
                .collect();
            let hit_distance = distance_to_polyline(pointer, &logical_points, false);
            if hit_distance <= link_tolerance {
                let mut histogram = StatusHistogram::default();
                histogram.record(scene.snapshot().links[link_index as usize].status);
                if let Some(link_pick) = link_pick_for_members(
                    scene,
                    &[link_index],
                    histogram,
                    hit_distance,
                    link_tolerance,
                ) {
                    hits.push(PickHit::Link(link_pick));
                }
            }
        }
    }

    if cancel() {
        return Err(RenderError::Cancelled);
    }
    Ok(hits)
}

fn link_pick_for_members(
    scene: &Scene,
    members: &[LinkIndex],
    status_counts: StatusHistogram,
    distance_logical: f64,
    hit_tolerance_logical: f64,
) -> Option<LinkPick> {
    let first_index = *members.first()?;
    let link = scene.snapshot().links.get(first_index as usize)?;
    let edge = scene.network_index().link_edges.get(first_index as usize)?;
    let source_node = scene.snapshot().nodes.get(edge.source_node as usize)?;
    let target_node = scene.snapshot().nodes.get(edge.target_node as usize)?;
    let member_link_ids = members
        .iter()
        .filter_map(|&index| {
            scene
                .snapshot()
                .links
                .get(index as usize)
                .map(|candidate| candidate.id.clone())
        })
        .collect();
    Some(LinkPick {
        link_id: link.id.clone(),
        member_link_ids,
        source_node_id: source_node.id.clone(),
        target_node_id: target_node.id.clone(),
        source_port_id: link.source_port.clone(),
        target_port_id: link.target_port.clone(),
        layer: link.layer,
        direction: link.direction,
        status: status_counts.worst_status(),
        status_counts,
        distance_logical,
        hit_tolerance_logical,
        priority: PRIORITY_LINK,
    })
}

fn rect_around_world(center: Point, radius: f64) -> WorldRect {
    WorldRect::new(
        center.x - radius,
        center.y - radius,
        center.x + radius,
        center.y + radius,
    )
}
