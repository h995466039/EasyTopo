use std::collections::{HashMap, HashSet, VecDeque};

use topo_core::{Layer, NetworkIndex, Point, Snapshot, Tier};
use topo_layout::{LayoutError, LayoutResult, LayoutStats, PlacementKind};
use topo_render::WorldRect;

use super::GROUP_PADDING_WORLD;
use crate::analysis::{classify_snapshot_cancellable, NetworkKind};

const NODE_GAP: f64 = 140.0;
const ROW_GAP: f64 = 180.0;
const SPINE_LINK_CLEARANCE_WORLD: f64 = 40.5;
const MIN_CIRCLE_RADIUS: f64 = 220.0;
const MAX_ADAPTIVE_MESH_NODES: usize = 16;
const CANCEL_POLL_INTERVAL: usize = 4_096;

pub(crate) fn place_if_applicable(
    snapshot: &Snapshot,
    index: &NetworkIndex,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<LayoutResult>, LayoutError> {
    place_if_applicable_with_position_policy(snapshot, index, false, cancel)
}

pub(crate) fn rearrange_if_applicable(
    snapshot: &Snapshot,
    index: &NetworkIndex,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<LayoutResult>, LayoutError> {
    place_if_applicable_with_position_policy(snapshot, index, true, cancel)
}

fn place_if_applicable_with_position_policy(
    snapshot: &Snapshot,
    index: &NetworkIndex,
    ignore_source_positions: bool,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<LayoutResult>, LayoutError> {
    if cancel() {
        return Err(LayoutError::Cancelled);
    }
    if !ignore_source_positions && snapshot.nodes.iter().any(|node| node.position.is_some()) {
        return Ok(None);
    }

    let Some(classification) = classify_snapshot_cancellable(snapshot, index, cancel) else {
        return Err(LayoutError::Cancelled);
    };
    let kind = classification.kind;
    if !matches!(
        kind,
        NetworkKind::Ring
            | NetworkKind::Chain
            | NetworkKind::HubSpoke
            | NetworkKind::SpineLeaf
            | NetworkKind::Mesh
    ) {
        return Ok(None);
    }
    if kind == NetworkKind::Mesh && snapshot.nodes.len() > MAX_ADAPTIVE_MESH_NODES {
        return Ok(None);
    }

    let graph = EffectiveGraph::build(snapshot, index, cancel)?;
    let positions = match kind {
        NetworkKind::Ring => place_ring(&graph, cancel)?,
        NetworkKind::Chain => place_chain(&graph, cancel)?,
        NetworkKind::HubSpoke => place_star(&graph, cancel)?,
        NetworkKind::SpineLeaf => place_spine_leaf(snapshot, &graph, cancel)?,
        NetworkKind::Mesh => place_complete_mesh(&graph, cancel)?,
        NetworkKind::LayeredCampus | NetworkKind::Mixed => None,
    };
    let Some(positions) = positions else {
        return Ok(None);
    };
    if positions.len() != snapshot.nodes.len() || positions.iter().any(|point| !point.is_finite()) {
        return Ok(None);
    }
    if !groups_are_compatible(snapshot, &positions, cancel)? {
        return Ok(None);
    }
    Ok(Some(layout_result(snapshot, positions)))
}

struct EffectiveGraph {
    adjacency: Vec<Vec<usize>>,
    degrees: Vec<usize>,
    edge_count: usize,
    node_order: Vec<usize>,
}

impl EffectiveGraph {
    fn build(
        snapshot: &Snapshot,
        index: &NetworkIndex,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, LayoutError> {
        let node_count = snapshot.nodes.len();
        let mut node_order = (0..node_count).collect::<Vec<_>>();
        node_order.sort_by(|&left, &right| snapshot.nodes[left].id.cmp(&snapshot.nodes[right].id));
        let mut id_rank = vec![0usize; node_count];
        for (rank, &node) in node_order.iter().enumerate() {
            id_rank[node] = rank;
        }

        let has_physical_links = !index.links_for_layer(Layer::Physical).is_empty();
        let mut adjacency = vec![Vec::new(); node_count];
        let mut seen = HashSet::new();
        let mut edge_count = 0usize;
        for (position, edge) in index.link_edges.iter().enumerate() {
            if position % CANCEL_POLL_INTERVAL == 0 && cancel() {
                return Err(LayoutError::Cancelled);
            }
            if has_physical_links && edge.layer != Layer::Physical {
                continue;
            }
            let source = edge.source_node as usize;
            let target = edge.target_node as usize;
            if source == target {
                continue;
            }
            let pair = if source < target {
                (source, target)
            } else {
                (target, source)
            };
            if !seen.insert(pair) {
                continue;
            }
            adjacency[source].push(target);
            adjacency[target].push(source);
            edge_count += 1;
        }
        if cancel() {
            return Err(LayoutError::Cancelled);
        }
        for neighbors in &mut adjacency {
            neighbors.sort_unstable_by_key(|&neighbor| id_rank[neighbor]);
        }
        let degrees = adjacency.iter().map(Vec::len).collect();
        Ok(Self {
            adjacency,
            degrees,
            edge_count,
            node_order,
        })
    }
}

fn place_ring(
    graph: &EffectiveGraph,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    let node_count = graph.adjacency.len();
    if node_count < 4 {
        return Ok(None);
    }
    let mut order = Vec::with_capacity(node_count);
    let mut visited = vec![false; node_count];
    let mut previous = None;
    let mut current = graph.node_order[0];

    for slot in 0..node_count {
        if slot % CANCEL_POLL_INTERVAL == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        if visited[current] || graph.adjacency[current].len() != 2 {
            return Ok(None);
        }
        visited[current] = true;
        order.push(current);
        let neighbors = &graph.adjacency[current];
        let next = match previous {
            None => neighbors[0],
            Some(previous) if neighbors[0] == previous => neighbors[1],
            Some(previous) if neighbors[1] == previous => neighbors[0],
            Some(_) => return Ok(None),
        };
        previous = Some(current);
        current = next;
    }
    if current != graph.node_order[0] || !visited.into_iter().all(|value| value) {
        return Ok(None);
    }

    let radius = ring_radius(node_count);
    let mut positions = vec![Point::new(0.0, 0.0); node_count];
    for (slot, node) in order.into_iter().enumerate() {
        positions[node] = ring_point(radius, slot, node_count);
    }
    if cancel() {
        return Err(LayoutError::Cancelled);
    }
    Ok(Some(positions))
}

fn place_chain(
    graph: &EffectiveGraph,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    let node_count = graph.adjacency.len();
    if node_count < 2 {
        return Ok(None);
    }
    let Some(start) = graph
        .node_order
        .iter()
        .copied()
        .find(|&node| graph.adjacency[node].len() == 1)
    else {
        return Ok(None);
    };

    let mut order = Vec::with_capacity(node_count);
    let mut visited = vec![false; node_count];
    let mut previous = None;
    let mut current = Some(start);
    while let Some(node) = current {
        if order.len() % CANCEL_POLL_INTERVAL == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        if visited[node] {
            return Ok(None);
        }
        visited[node] = true;
        order.push(node);
        current = graph.adjacency[node]
            .iter()
            .copied()
            .find(|&neighbor| Some(neighbor) != previous);
        previous = Some(node);
    }
    if order.len() != node_count {
        return Ok(None);
    }

    let mut positions = vec![Point::new(0.0, 0.0); node_count];
    let center = (node_count - 1) as f64 / 2.0;
    for (slot, node) in order.into_iter().enumerate() {
        positions[node] = Point::new((slot as f64 - center) * NODE_GAP, 0.0);
    }
    if cancel() {
        return Err(LayoutError::Cancelled);
    }
    Ok(Some(positions))
}

fn place_star(
    graph: &EffectiveGraph,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    let node_count = graph.adjacency.len();
    if node_count < 4 {
        return Ok(None);
    }
    let Some(center) = graph
        .node_order
        .iter()
        .copied()
        .find(|&node| graph.degrees[node] == node_count - 1)
    else {
        return Ok(None);
    };
    let leaves = graph
        .node_order
        .iter()
        .copied()
        .filter(|&node| node != center)
        .collect::<Vec<_>>();
    if leaves.len() != node_count - 1 || leaves.iter().any(|&node| graph.degrees[node] != 1) {
        return Ok(None);
    }

    let radius = ring_radius(leaves.len());
    let mut positions = vec![Point::new(0.0, 0.0); node_count];
    positions[center] = Point::new(0.0, 0.0);
    for (slot, node) in leaves.into_iter().enumerate() {
        if slot % CANCEL_POLL_INTERVAL == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        positions[node] = ring_point(radius, slot, node_count - 1);
    }
    if cancel() {
        return Err(LayoutError::Cancelled);
    }
    Ok(Some(positions))
}

fn place_spine_leaf(
    snapshot: &Snapshot,
    graph: &EffectiveGraph,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    let Some(colors) = bipartition(graph, cancel)? else {
        return Ok(None);
    };
    let side_count = [
        colors.iter().filter(|&&color| color == 0).count(),
        colors.iter().filter(|&&color| color == 1).count(),
    ];
    if side_count[0] < 2 || side_count[1] < 2 {
        return Ok(None);
    }
    let Some(spine_side) = spine_side(snapshot, graph, &colors) else {
        return Ok(None);
    };
    let leaf_side = 1 - spine_side;
    if graph
        .node_order
        .iter()
        .any(|&node| colors[node] == spine_side && graph.degrees[node] < 2)
        || graph
            .node_order
            .iter()
            .any(|&node| colors[node] == leaf_side && graph.degrees[node] < 2)
    {
        return Ok(None);
    }

    let spines = graph
        .node_order
        .iter()
        .copied()
        .filter(|&node| colors[node] == spine_side)
        .collect::<Vec<_>>();
    let leaves = graph
        .node_order
        .iter()
        .copied()
        .filter(|&node| colors[node] == leaf_side)
        .collect::<Vec<_>>();
    let row_gap = spine_row_gap(spines.len(), leaves.len());
    let mut positions = vec![Point::new(0.0, 0.0); graph.adjacency.len()];
    for (slot, node) in spines.iter().copied().enumerate() {
        if slot % CANCEL_POLL_INTERVAL == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        positions[node] = Point::new(
            centered_offset(slot, spines.len()) * NODE_GAP,
            -row_gap / 2.0,
        );
    }
    for (slot, node) in leaves.iter().copied().enumerate() {
        if slot % CANCEL_POLL_INTERVAL == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        positions[node] = Point::new(
            centered_offset(slot, leaves.len()) * NODE_GAP,
            row_gap / 2.0,
        );
    }
    if cancel() {
        return Err(LayoutError::Cancelled);
    }
    Ok(Some(positions))
}

fn place_complete_mesh(
    graph: &EffectiveGraph,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    let node_count = graph.adjacency.len();
    if !(4..=MAX_ADAPTIVE_MESH_NODES).contains(&node_count)
        || graph.edge_count != node_count * (node_count - 1) / 2
    {
        return Ok(None);
    }
    let radius = ring_radius(node_count);
    let mut positions = vec![Point::new(0.0, 0.0); node_count];
    for (slot, &node) in graph.node_order.iter().enumerate() {
        if slot % CANCEL_POLL_INTERVAL == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        positions[node] = ring_point(radius, slot, node_count);
    }
    if cancel() {
        return Err(LayoutError::Cancelled);
    }
    Ok(Some(positions))
}

fn bipartition(
    graph: &EffectiveGraph,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<usize>>, LayoutError> {
    let mut colors = vec![0usize; graph.adjacency.len()];
    let mut colored = vec![false; graph.adjacency.len()];
    let mut processed = 0usize;
    for &start in &graph.node_order {
        if colored[start] {
            continue;
        }
        colored[start] = true;
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            processed += 1;
            if processed.is_multiple_of(CANCEL_POLL_INTERVAL) && cancel() {
                return Err(LayoutError::Cancelled);
            }
            for &neighbor in &graph.adjacency[node] {
                if !colored[neighbor] {
                    colored[neighbor] = true;
                    colors[neighbor] = 1 - colors[node];
                    queue.push_back(neighbor);
                } else if colors[neighbor] == colors[node] {
                    return Ok(None);
                }
            }
        }
    }
    Ok(Some(colors))
}

fn spine_side(snapshot: &Snapshot, graph: &EffectiveGraph, colors: &[usize]) -> Option<usize> {
    for (spine, leaf) in [(0usize, 1usize), (1, 0)] {
        let spine_matches = graph.node_order.iter().all(|&node| {
            colors[node] != spine
                || matches!(snapshot.nodes[node].tier, Tier::Core | Tier::Aggregation)
        });
        let leaf_matches = graph
            .node_order
            .iter()
            .all(|&node| colors[node] != leaf || snapshot.nodes[node].tier == Tier::Access);
        if spine_matches && leaf_matches {
            return Some(spine);
        }
    }

    let average_degree = |side: usize| {
        let mut total = 0usize;
        let mut count = 0usize;
        for &node in &graph.node_order {
            if colors[node] == side {
                total += graph.degrees[node];
                count += 1;
            }
        }
        total as f64 / count.max(1) as f64
    };
    let left = average_degree(0);
    let right = average_degree(1);
    if left > right + f64::EPSILON {
        Some(0)
    } else if right > left + f64::EPSILON {
        Some(1)
    } else {
        None
    }
}

fn ring_radius(node_count: usize) -> f64 {
    if node_count < 2 {
        return MIN_CIRCLE_RADIUS;
    }
    let chord_radius = NODE_GAP / (2.0 * (std::f64::consts::PI / node_count as f64).sin());
    chord_radius.max(MIN_CIRCLE_RADIUS)
}

fn ring_point(radius: f64, slot: usize, node_count: usize) -> Point {
    let angle =
        -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * slot as f64 / node_count as f64;
    Point::new(radius * angle.cos(), radius * angle.sin())
}

fn centered_offset(slot: usize, count: usize) -> f64 {
    slot as f64 - (count - 1) as f64 / 2.0
}

fn spine_row_gap(spine_count: usize, leaf_count: usize) -> f64 {
    let horizontal_span =
        (spine_count.saturating_sub(1) + leaf_count.saturating_sub(1)) as f64 / 2.0 * NODE_GAP;
    let clearance = SPINE_LINK_CLEARANCE_WORLD;
    let required_gap =
        clearance * horizontal_span / (NODE_GAP * NODE_GAP - clearance * clearance).sqrt();
    ROW_GAP.max(required_gap)
}

fn groups_are_compatible(
    snapshot: &Snapshot,
    positions: &[Point],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<bool, LayoutError> {
    if snapshot.groups.is_empty() {
        return Ok(true);
    }
    let group_indices = snapshot
        .groups
        .iter()
        .enumerate()
        .map(|(index, group)| (group.id.as_str(), index))
        .collect::<HashMap<_, _>>();
    let parents = snapshot
        .groups
        .iter()
        .map(|group| {
            group
                .parent_id
                .as_deref()
                .and_then(|parent| group_indices.get(parent).copied())
        })
        .collect::<Vec<_>>();
    let mut children = vec![Vec::new(); snapshot.groups.len()];
    let mut roots = Vec::new();
    for (group, parent) in parents.iter().copied().enumerate() {
        if let Some(parent) = parent {
            children[parent].push(group);
        } else {
            roots.push(group);
        }
    }

    let mut bounds = vec![WorldRect::empty(); snapshot.groups.len()];
    for (node_index, node) in snapshot.nodes.iter().enumerate() {
        if node_index % CANCEL_POLL_INTERVAL == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        let Some(group) = node
            .group_id
            .as_deref()
            .and_then(|group_id| group_indices.get(group_id).copied())
        else {
            continue;
        };
        if let Some(position) = positions.get(node_index) {
            bounds[group] = bounds[group].union(WorldRect::point(*position));
        }
    }

    let mut remaining_children = children.iter().map(Vec::len).collect::<Vec<_>>();
    let mut queue = remaining_children
        .iter()
        .enumerate()
        .filter_map(|(group, &remaining)| (remaining == 0).then_some(group))
        .collect::<VecDeque<_>>();
    let mut processed = 0usize;
    while let Some(group) = queue.pop_front() {
        processed += 1;
        if processed.is_multiple_of(CANCEL_POLL_INTERVAL) && cancel() {
            return Err(LayoutError::Cancelled);
        }
        let Some(parent) = parents[group] else {
            continue;
        };
        bounds[parent] = bounds[parent].union(bounds[group]);
        remaining_children[parent] -= 1;
        if remaining_children[parent] == 0 {
            queue.push_back(parent);
        }
    }
    if processed != snapshot.groups.len() {
        return Ok(false);
    }

    let mut sibling_boxes = Vec::new();
    let mut checked_groups = 0usize;
    for siblings in children.iter().chain(std::iter::once(&roots)) {
        if cancel() {
            return Err(LayoutError::Cancelled);
        }
        sibling_boxes.clear();
        for &group in siblings {
            checked_groups += 1;
            if checked_groups.is_multiple_of(CANCEL_POLL_INTERVAL) && cancel() {
                return Err(LayoutError::Cancelled);
            }
            let group_bounds = bounds[group];
            if !group_bounds.is_empty() {
                sibling_boxes.push(group_bounds.expand(GROUP_PADDING_WORLD));
            }
        }
        if sibling_boxes_overlap(&sibling_boxes) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn sibling_boxes_overlap(boxes: &[WorldRect]) -> bool {
    if boxes.len() < 2 {
        return false;
    }
    let mut events = Vec::with_capacity(boxes.len() * 2);
    for (index, bounds) in boxes.iter().copied().enumerate() {
        events.push((bounds.min_x, 0u8, index));
        events.push((bounds.max_x, 1u8, index));
    }
    events.sort_unstable_by(|left, right| {
        left.0
            .total_cmp(&right.0)
            .then_with(|| left.1.cmp(&right.1))
    });

    let mut y_order = (0..boxes.len()).collect::<Vec<_>>();
    y_order.sort_unstable_by(|&left, &right| {
        boxes[left]
            .min_y
            .total_cmp(&boxes[right].min_y)
            .then_with(|| left.cmp(&right))
    });
    let sorted_min_y = y_order
        .iter()
        .map(|&index| boxes[index].min_y)
        .collect::<Vec<_>>();
    let mut y_rank = vec![0usize; boxes.len()];
    for (rank, &index) in y_order.iter().enumerate() {
        y_rank[index] = rank;
    }

    let tree_size = boxes.len().next_power_of_two();
    let mut max_end_by_y = vec![f64::NEG_INFINITY; tree_size * 2];
    for (_, kind, index) in events {
        if kind == 0 {
            let bounds = boxes[index];
            let prefix = sorted_min_y.partition_point(|&min_y| min_y <= bounds.max_y);
            if prefix > 0 && segment_range_max(&max_end_by_y, tree_size, 0, prefix) >= bounds.min_y
            {
                return true;
            }
            segment_update(&mut max_end_by_y, tree_size, y_rank[index], bounds.max_y);
        } else {
            segment_update(
                &mut max_end_by_y,
                tree_size,
                y_rank[index],
                f64::NEG_INFINITY,
            );
        }
    }
    false
}

fn segment_update(tree: &mut [f64], size: usize, index: usize, value: f64) {
    let mut node = size + index;
    tree[node] = value;
    while node > 1 {
        node /= 2;
        tree[node] = tree[node * 2].max(tree[node * 2 + 1]);
    }
}

fn segment_range_max(tree: &[f64], size: usize, left: usize, right: usize) -> f64 {
    let mut left = size + left;
    let mut right = size + right;
    let mut maximum = f64::NEG_INFINITY;
    while left < right {
        if left & 1 == 1 {
            maximum = maximum.max(tree[left]);
            left += 1;
        }
        if right & 1 == 1 {
            right -= 1;
            maximum = maximum.max(tree[right]);
        }
        left /= 2;
        right /= 2;
    }
    maximum
}

fn layout_result(snapshot: &Snapshot, positions: Vec<Point>) -> LayoutResult {
    let node_count = snapshot.nodes.len();
    let (grouped_blocks, ungrouped_blocks) = group_block_counts(snapshot);
    LayoutResult {
        positions,
        placement: vec![PlacementKind::Automatic; node_count],
        collisions: Vec::new(),
        stats: LayoutStats {
            node_count,
            source_positions: 0,
            missing_positions_before: node_count,
            auto_placed: node_count,
            components: 1,
            non_isolated_components: 1,
            isolated_nodes: 0,
            isolated_auto_placed: 0,
            grouped_blocks,
            ungrouped_blocks,
            collision_count: 0,
            colliding_nodes: 0,
        },
    }
}

fn group_block_counts(snapshot: &Snapshot) -> (usize, usize) {
    if snapshot.groups.is_empty() {
        return (0, usize::from(!snapshot.nodes.is_empty()));
    }
    let group_indices = snapshot
        .groups
        .iter()
        .enumerate()
        .map(|(index, group)| (group.id.as_str(), index))
        .collect::<HashMap<_, _>>();
    let parents = snapshot
        .groups
        .iter()
        .map(|group| {
            group
                .parent_id
                .as_deref()
                .and_then(|parent| group_indices.get(parent).copied())
        })
        .collect::<Vec<_>>();

    #[derive(Clone, Copy)]
    enum RootState {
        Unvisited,
        Visiting,
        Done(usize),
    }
    let mut states = (0..snapshot.groups.len())
        .map(|_| RootState::Unvisited)
        .collect::<Vec<_>>();
    for start in 0..snapshot.groups.len() {
        if matches!(states[start], RootState::Done(_)) {
            continue;
        }
        let mut path = Vec::new();
        let mut cursor = start;
        let root = loop {
            match states[cursor] {
                RootState::Done(root) => break root,
                RootState::Visiting => break cursor,
                RootState::Unvisited => {
                    states[cursor] = RootState::Visiting;
                    path.push(cursor);
                    if let Some(parent) = parents[cursor] {
                        cursor = parent;
                    } else {
                        break cursor;
                    }
                }
            }
        };
        for node in path {
            states[node] = RootState::Done(root);
        }
    }

    let mut roots = HashSet::new();
    let mut has_ungrouped = false;
    for node in snapshot.nodes.iter() {
        let root = node
            .group_id
            .as_deref()
            .and_then(|group_id| group_indices.get(group_id).copied())
            .and_then(|group_index| match states[group_index] {
                RootState::Done(root) => Some(root),
                RootState::Unvisited | RootState::Visiting => None,
            });
        if let Some(root) = root {
            roots.insert(root);
        } else {
            has_ungrouped = true;
        }
    }
    (roots.len(), usize::from(has_ungrouped))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use serde_json::{json, Value};
    use topo_core::{Group, Limits, Point, Snapshot, ValidatedPackage};
    use topo_layout::{LayoutError, LayoutOptions, PlacementKind};

    use super::{
        groups_are_compatible, place_if_applicable, ring_point, ring_radius, spine_row_gap,
    };
    use crate::analysis::{NetworkKind, NetworkSummary};
    use crate::pipeline::{
        compute_group_boxes, finish_load, solution_positions, LoadedScene, CHAIN_BYTES, DEMO_BYTES,
        HUB_SPOKE_BYTES, MESH_BYTES, MIXED_BYTES, RING_BYTES, SAMPLE_BYTES, SPINE_LEAF_BYTES,
    };

    fn shuffled<T: Copy>(items: &[T], mut seed: u64) -> Vec<T> {
        let mut output = items.to_vec();
        for index in (1..output.len()).rev() {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let slot = ((seed >> 32) as usize) % (index + 1);
            output.swap(index, slot);
        }
        output
    }

    fn package_bytes(
        nodes: &[(&str, &str)],
        edges: &[(&str, &str, &str)],
        explicit_position: Option<(&str, f64, f64)>,
    ) -> Vec<u8> {
        let nodes = nodes
            .iter()
            .map(|&(id, tier)| (id, tier, None))
            .collect::<Vec<_>>();
        grouped_package_bytes(&nodes, &[], edges, explicit_position)
    }

    fn grouped_package_bytes(
        nodes: &[(&str, &str, Option<&str>)],
        groups: &[(&str, Option<&str>)],
        edges: &[(&str, &str, &str)],
        explicit_position: Option<(&str, f64, f64)>,
    ) -> Vec<u8> {
        let group_values = groups
            .iter()
            .map(|&(id, parent)| {
                let mut group = json!({"id": id, "name": id});
                if let Some(parent) = parent {
                    group["parent_id"] = json!(parent);
                }
                group
            })
            .collect::<Vec<_>>();
        let node_values = nodes
            .iter()
            .map(|&(id, tier, group_id)| {
                let mut node = json!({
                    "id": id,
                    "name": id,
                    "tier": tier,
                    "status": "up",
                    "layers": ["physical", "l2", "l3"],
                });
                if let Some(group_id) = group_id {
                    node["group_id"] = json!(group_id);
                }
                if explicit_position.is_some_and(|(explicit_id, _, _)| explicit_id == id) {
                    let (_, x, y) = explicit_position.expect("matching explicit position");
                    node["position"] = json!({"x": x, "y": y});
                }
                node
            })
            .collect::<Vec<_>>();
        let mut ports = Vec::new();
        let mut links = Vec::new();
        for (index, &(source, target, layer)) in edges.iter().enumerate() {
            let source_port = format!("{source}:e{index}");
            let target_port = format!("{target}:e{index}");
            ports.push(json!({
                "id": source_port,
                "node_id": source,
                "name": format!("e{index}a"),
                "status": "up",
            }));
            ports.push(json!({
                "id": target_port,
                "node_id": target,
                "name": format!("e{index}b"),
                "status": "up",
            }));
            links.push(json!({
                "id": format!("link-{index}"),
                "layer": layer,
                "source_port": source_port,
                "target_port": target_port,
                "direction": "both",
                "status": "up",
            }));
        }
        serde_json::to_vec(&json!({
            "schema_version": "1.0",
            "network_id": "synthetic-topology",
            "name": "Synthetic topology",
            "groups": group_values,
            "nodes": node_values,
            "ports": ports,
            "links": links,
        }))
        .unwrap()
    }

    fn validate(bytes: &[u8]) -> ValidatedPackage {
        topo_core::validate_bytes(bytes, &Limits::default(), &|| false).unwrap()
    }

    fn load(bytes: &[u8]) -> LoadedScene {
        finish_load(PathBuf::from("synthetic.topo.json"), bytes, &|| false, 0.0).unwrap()
    }

    fn position(loaded: &LoadedScene, id: &str) -> Point {
        let index = loaded.scene.node_index(id).unwrap();
        loaded.scene.node_position(index).unwrap()
    }

    fn assert_auto_metadata(loaded: &LoadedScene) {
        let node_count = loaded.scene.node_count();
        assert_eq!(loaded.layout.positions.len(), node_count);
        assert_eq!(
            loaded.layout.placement,
            vec![PlacementKind::Automatic; node_count]
        );
        assert!(loaded.layout.collisions.is_empty());
        assert_eq!(loaded.layout.stats.node_count, node_count);
        assert_eq!(loaded.layout.stats.source_positions, 0);
        assert_eq!(loaded.layout.stats.missing_positions_before, node_count);
        assert_eq!(loaded.layout.stats.auto_placed, node_count);
        assert_eq!(loaded.layout.stats.components, 1);
        assert_eq!(loaded.layout.stats.non_isolated_components, 1);
        assert_eq!(loaded.layout.stats.isolated_nodes, 0);
        assert_eq!(loaded.layout.stats.isolated_auto_placed, 0);
        assert_eq!(loaded.layout.stats.grouped_blocks, 0);
        assert_eq!(loaded.layout.stats.ungrouped_blocks, 1);
        assert_eq!(loaded.layout.stats.collision_count, 0);
        assert_eq!(loaded.layout.stats.colliding_nodes, 0);
    }

    fn assert_separated(loaded: &LoadedScene) {
        let positions = loaded.scene.positions();
        for left in 0..positions.len() {
            for right in left + 1..positions.len() {
                let dx = positions[left].x - positions[right].x;
                let dy = positions[left].y - positions[right].y;
                assert!(
                    dx.hypot(dy) >= 140.0 - 1e-9,
                    "nodes {left} and {right} overlap"
                );
            }
        }
    }

    fn role(name: &'static str) -> (&'static str, &'static str) {
        (name, "aggregation")
    }

    fn indexed_positions(loaded: &LoadedScene) -> HashMap<&str, Point> {
        loaded
            .scene
            .snapshot()
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), position(loaded, node.id.as_str())))
            .collect()
    }

    fn strip_positions(bytes: &[u8]) -> Vec<u8> {
        let mut package: Value = serde_json::from_slice(bytes).unwrap();
        for node in package["nodes"].as_array_mut().unwrap() {
            node.as_object_mut().unwrap().remove("position");
        }
        serde_json::to_vec(&package).unwrap()
    }

    fn assert_group_boxes_compatible(loaded: &LoadedScene) {
        let snapshot = loaded.scene.snapshot();
        let boxes = compute_group_boxes(snapshot, loaded.scene.positions(), false);
        for (left_index, left) in boxes.iter().enumerate() {
            for right in boxes.iter().skip(left_index + 1) {
                if is_ancestor(snapshot, &left.id, &right.id)
                    || is_ancestor(snapshot, &right.id, &left.id)
                {
                    continue;
                }
                assert!(
                    !left.bounds_world.intersects(right.bounds_world),
                    "groups {} and {} overlap: {:?} / {:?}",
                    left.id,
                    right.id,
                    left.bounds_world,
                    right.bounds_world
                );
            }
        }
    }

    fn is_ancestor(snapshot: &topo_core::Snapshot, ancestor_id: &str, group_id: &str) -> bool {
        let mut current = Some(group_id);
        for _ in 0..=snapshot.groups.len() {
            let Some(group_id) = current else {
                return false;
            };
            if group_id == ancestor_id {
                return true;
            }
            current = snapshot
                .groups
                .iter()
                .find(|group| group.id == group_id)
                .and_then(|group| group.parent_id.as_deref());
        }
        false
    }

    fn assert_link_clearance(loaded: &LoadedScene, minimum: f64) {
        let positions = loaded.scene.positions();
        for (link_index, edge) in loaded.package.index.link_edges.iter().enumerate() {
            let geometry = loaded
                .scene
                .link_geometry(link_index as u32)
                .unwrap_or_else(|| panic!("missing geometry for link {link_index}"));
            for (node_index, position) in positions.iter().enumerate() {
                if node_index == edge.source_node as usize
                    || node_index == edge.target_node as usize
                {
                    continue;
                }
                let clearance = polyline_distance(*position, &geometry.points);
                assert!(
                    clearance > minimum,
                    "link {link_index} passes {clearance:.3} from node {node_index}"
                );
            }
        }
    }

    fn assert_link_geometries_present(loaded: &LoadedScene) {
        assert_eq!(
            loaded.scene.link_count(),
            loaded.package.snapshot.links.len()
        );
        for link_index in 0..loaded.scene.link_count() {
            let geometry = loaded
                .scene
                .link_geometry(link_index as u32)
                .unwrap_or_else(|| panic!("missing geometry for link {link_index}"));
            assert!(geometry.points.len() >= 2);
            assert!(geometry.points.iter().all(|point| point.is_finite()));
        }
    }

    fn polyline_distance(point: Point, points: &[Point]) -> f64 {
        points
            .windows(2)
            .map(|segment| distance_to_segment(point, segment[0], segment[1]))
            .fold(f64::INFINITY, f64::min)
    }

    fn distance_to_segment(point: Point, start: Point, end: Point) -> f64 {
        let dx = end.x - start.x;
        let dy = end.y - start.y;
        let length_squared = dx * dx + dy * dy;
        if length_squared == 0.0 {
            return distance(point, start);
        }
        let projection = ((point.x - start.x) * dx + (point.y - start.y) * dy) / length_squared;
        let clamped = projection.clamp(0.0, 1.0);
        let nearest = Point::new(start.x + clamped * dx, start.y + clamped * dy);
        distance(point, nearest)
    }

    fn distance(left: Point, right: Point) -> f64 {
        (left.x - right.x).hypot(left.y - right.y)
    }

    #[test]
    fn shuffled_ring_uses_physical_adjacency_and_ignores_cross_layer_shortcuts() {
        let nodes = [
            role("r0"),
            role("r1"),
            role("r2"),
            role("r3"),
            role("r4"),
            role("r5"),
        ];
        let edges = [
            ("r0", "r1", "physical"),
            ("r1", "r2", "physical"),
            ("r2", "r3", "physical"),
            ("r3", "r4", "physical"),
            ("r4", "r5", "physical"),
            ("r5", "r0", "physical"),
            ("r0", "r3", "l3"),
        ];
        let baseline = load(&package_bytes(&nodes, &edges, None));
        assert_eq!(
            NetworkSummary::from_scene(&baseline.scene)
                .classification
                .kind,
            NetworkKind::Ring
        );
        assert_auto_metadata(&baseline);
        assert_separated(&baseline);
        let expected_positions = indexed_positions(&baseline);
        let radius = ring_radius(nodes.len());
        for (slot, &(id, _)) in nodes.iter().enumerate() {
            assert_eq!(
                expected_positions[id],
                ring_point(radius, slot, nodes.len())
            );
        }

        for seed in [7_u64, 41, 97, 211] {
            let shuffled_nodes = shuffled(&nodes, seed);
            let shuffled_edges = shuffled(&edges, seed ^ 0x5a5a_5a5a);
            let loaded = load(&package_bytes(&shuffled_nodes, &shuffled_edges, None));
            assert_eq!(
                NetworkSummary::from_scene(&loaded.scene)
                    .classification
                    .kind,
                NetworkKind::Ring
            );
            assert_eq!(indexed_positions(&loaded), expected_positions);
            assert_auto_metadata(&loaded);
            assert_separated(&loaded);
        }
    }

    #[test]
    fn shuffled_chain_follows_adjacency_from_a_stable_endpoint() {
        let nodes = [
            role("c0"),
            role("c1"),
            role("c2"),
            role("c3"),
            role("c4"),
            role("c5"),
        ];
        let edges = [
            ("c0", "c1", "physical"),
            ("c1", "c2", "physical"),
            ("c2", "c3", "physical"),
            ("c3", "c4", "physical"),
            ("c4", "c5", "physical"),
        ];
        let baseline = load(&package_bytes(&nodes, &edges, None));
        assert_eq!(
            NetworkSummary::from_scene(&baseline.scene)
                .classification
                .kind,
            NetworkKind::Chain
        );
        let expected_positions = indexed_positions(&baseline);
        for (slot, &(id, _)) in nodes.iter().enumerate() {
            let expected_x = (slot as f64 - (nodes.len() - 1) as f64 / 2.0) * 140.0;
            assert_eq!(expected_positions[id], Point::new(expected_x, 0.0));
        }
        assert_auto_metadata(&baseline);
        assert_separated(&baseline);

        for seed in [3_u64, 29, 113] {
            let shuffled_nodes = shuffled(&nodes, seed);
            let shuffled_edges = shuffled(&edges, seed ^ 0xa5a5_a5a5);
            let loaded = load(&package_bytes(&shuffled_nodes, &shuffled_edges, None));
            assert_eq!(indexed_positions(&loaded), expected_positions);
            assert_separated(&loaded);
        }
    }

    #[test]
    fn star_center_and_spokes_are_deterministic() {
        let nodes = [
            role("hub"),
            role("leaf-0"),
            role("leaf-1"),
            role("leaf-2"),
            role("leaf-3"),
            role("leaf-4"),
            role("leaf-5"),
        ];
        let edges = [
            ("hub", "leaf-0", "physical"),
            ("hub", "leaf-1", "physical"),
            ("hub", "leaf-2", "physical"),
            ("hub", "leaf-3", "physical"),
            ("hub", "leaf-4", "physical"),
            ("hub", "leaf-5", "physical"),
        ];
        let shuffled_nodes = shuffled(&nodes, 17);
        let shuffled_edges = shuffled(&edges, 71);
        let loaded = load(&package_bytes(&shuffled_nodes, &shuffled_edges, None));
        assert_eq!(
            NetworkSummary::from_scene(&loaded.scene)
                .classification
                .kind,
            NetworkKind::HubSpoke
        );
        assert_eq!(position(&loaded, "hub"), Point::new(0.0, 0.0));
        let radius = ring_radius(6);
        for slot in 0..6 {
            assert_eq!(
                position(&loaded, &format!("leaf-{slot}")),
                ring_point(radius, slot, 6)
            );
        }
        assert_auto_metadata(&loaded);
        assert_separated(&loaded);
    }

    #[test]
    fn spine_leaf_is_two_clear_rows_and_small_complete_mesh_is_a_ring() {
        let spine_nodes = [
            ("l-0", "access"),
            ("s-a", "core"),
            ("l-1", "access"),
            ("s-b", "core"),
            ("l-2", "access"),
            ("l-3", "access"),
        ];
        let spine_edges = [
            ("s-a", "l-0", "physical"),
            ("s-b", "l-0", "physical"),
            ("s-a", "l-1", "physical"),
            ("s-b", "l-1", "physical"),
            ("s-a", "l-2", "physical"),
            ("s-b", "l-2", "physical"),
            ("s-a", "l-3", "physical"),
            ("s-b", "l-3", "physical"),
        ];
        let spine_loaded = load(&package_bytes(
            &shuffled(&spine_nodes, 23),
            &shuffled(&spine_edges, 53),
            None,
        ));
        assert_eq!(
            NetworkSummary::from_scene(&spine_loaded.scene)
                .classification
                .kind,
            NetworkKind::SpineLeaf
        );
        assert_eq!(position(&spine_loaded, "s-a"), Point::new(-70.0, -90.0));
        assert_eq!(position(&spine_loaded, "s-b"), Point::new(70.0, -90.0));
        for (slot, id) in ["l-0", "l-1", "l-2", "l-3"].into_iter().enumerate() {
            let expected_x = (slot as f64 - 1.5) * 140.0;
            assert_eq!(position(&spine_loaded, id), Point::new(expected_x, 90.0));
        }
        assert_auto_metadata(&spine_loaded);
        assert_separated(&spine_loaded);

        let mesh_nodes = [role("m4"), role("m1"), role("m0"), role("m3"), role("m2")];
        let mesh_edges = [
            ("m0", "m1", "physical"),
            ("m0", "m2", "physical"),
            ("m0", "m3", "physical"),
            ("m0", "m4", "physical"),
            ("m1", "m2", "physical"),
            ("m1", "m3", "physical"),
            ("m1", "m4", "physical"),
            ("m2", "m3", "physical"),
            ("m2", "m4", "physical"),
            ("m3", "m4", "physical"),
        ];
        let mesh_loaded = load(&package_bytes(&mesh_nodes, &mesh_edges, None));
        assert_eq!(
            NetworkSummary::from_scene(&mesh_loaded.scene)
                .classification
                .kind,
            NetworkKind::Mesh
        );
        let radius = ring_radius(5);
        for slot in 0..5 {
            assert_eq!(
                position(&mesh_loaded, &format!("m{slot}")),
                ring_point(radius, slot, 5)
            );
        }
        assert_auto_metadata(&mesh_loaded);
        assert_separated(&mesh_loaded);
    }

    #[test]
    fn interleaved_groups_fall_back_while_nested_and_empty_groups_stay_adaptive() {
        let interleaved_nodes = [
            ("a", "aggregation", Some("g-ac")),
            ("b", "aggregation", Some("g-bd")),
            ("c", "aggregation", Some("g-ac")),
            ("d", "aggregation", Some("g-bd")),
        ];
        let ring_edges = [
            ("a", "b", "physical"),
            ("b", "c", "physical"),
            ("c", "d", "physical"),
            ("d", "a", "physical"),
        ];
        let interleaved_groups = [("g-ac", None), ("g-bd", None)];
        let interleaved_bytes =
            grouped_package_bytes(&interleaved_nodes, &interleaved_groups, &ring_edges, None);
        let interleaved_package = validate(&interleaved_bytes);
        assert!(place_if_applicable(
            &interleaved_package.snapshot,
            &interleaved_package.index,
            &|| false
        )
        .unwrap()
        .is_none());
        let stable = topo_layout::place(
            &interleaved_package.snapshot,
            &LayoutOptions::default(),
            &|| false,
        )
        .unwrap();
        let interleaved_loaded = load(&interleaved_bytes);
        assert_eq!(interleaved_loaded.layout, stable);
        assert_eq!(
            NetworkSummary::from_scene(&interleaved_loaded.scene)
                .classification
                .kind,
            NetworkKind::Ring
        );
        let boxes = compute_group_boxes(
            interleaved_loaded.scene.snapshot(),
            interleaved_loaded.scene.positions(),
            false,
        );
        assert_eq!(boxes.len(), 2);
        assert!(!boxes[0].bounds_world.intersects(boxes[1].bounds_world));

        let nested_nodes = [
            ("a", "aggregation", Some("inner")),
            ("b", "aggregation", Some("outer")),
            ("c", "aggregation", Some("outer")),
            ("d", "aggregation", Some("outer")),
        ];
        let nested_groups = [("outer", None), ("inner", Some("outer")), ("empty", None)];
        let nested_bytes = grouped_package_bytes(&nested_nodes, &nested_groups, &ring_edges, None);
        let nested_package = validate(&nested_bytes);
        let adaptive =
            place_if_applicable(&nested_package.snapshot, &nested_package.index, &|| false)
                .unwrap()
                .expect("nested and empty groups must not reject adaptive layout");
        let nested_loaded = load(&nested_bytes);
        assert_eq!(nested_loaded.layout, adaptive);
        assert_group_boxes_compatible(&nested_loaded);
        let nested_boxes = compute_group_boxes(
            nested_loaded.scene.snapshot(),
            nested_loaded.scene.positions(),
            false,
        );
        assert_eq!(nested_boxes.len(), 2);
        let outer = nested_boxes
            .iter()
            .find(|group| group.id == "outer")
            .unwrap();
        let inner = nested_boxes
            .iter()
            .find(|group| group.id == "inner")
            .unwrap();
        assert!(outer.bounds_world.min_x <= inner.bounds_world.min_x);
        assert!(outer.bounds_world.min_y <= inner.bounds_world.min_y);
        assert!(outer.bounds_world.max_x >= inner.bounds_world.max_x);
        assert!(outer.bounds_world.max_y >= inner.bounds_world.max_y);
    }

    #[test]
    fn spine_rows_clear_long_diagonals_for_dense_and_wide_groups() {
        for (spine_count, leaf_count) in [(2usize, 4usize), (6, 6), (10, 10), (4, 20)] {
            let spine_ids = (0..spine_count)
                .map(|index| format!("s{index:02}"))
                .collect::<Vec<_>>();
            let leaf_ids = (0..leaf_count)
                .map(|index| format!("l{index:02}"))
                .collect::<Vec<_>>();
            let mut nodes = spine_ids
                .iter()
                .map(|id| (id.as_str(), "core"))
                .collect::<Vec<_>>();
            nodes.extend(leaf_ids.iter().map(|id| (id.as_str(), "access")));
            let mut edges = Vec::with_capacity(spine_count * leaf_count);
            for spine in &spine_ids {
                for leaf in &leaf_ids {
                    edges.push((spine.as_str(), leaf.as_str(), "physical"));
                }
            }

            let loaded = load(&package_bytes(&nodes, &edges, None));
            assert_eq!(
                NetworkSummary::from_scene(&loaded.scene)
                    .classification
                    .kind,
                NetworkKind::SpineLeaf
            );
            let expected_gap = spine_row_gap(spine_count, leaf_count);
            let spine_y = position(&loaded, &spine_ids[0]).y;
            let leaf_y = position(&loaded, &leaf_ids[0]).y;
            assert_eq!((leaf_y - spine_y), expected_gap);
            if spine_count == 2 && leaf_count == 4 {
                assert_eq!(expected_gap, 180.0);
            } else {
                assert!(expected_gap > 180.0);
            }
            assert_separated(&loaded);
            assert_link_clearance(&loaded, 40.0);
        }
    }

    #[test]
    fn stripped_embedded_samples_adapt_or_fall_back_with_valid_geometry() {
        let cases = [
            ("operations", DEMO_BYTES, NetworkKind::LayeredCampus, false),
            ("spine-leaf", SPINE_LEAF_BYTES, NetworkKind::SpineLeaf, true),
            ("ring", RING_BYTES, NetworkKind::Ring, true),
            ("hub-spoke", HUB_SPOKE_BYTES, NetworkKind::HubSpoke, true),
            ("mesh", MESH_BYTES, NetworkKind::Mesh, true),
            ("chain", CHAIN_BYTES, NetworkKind::Chain, true),
            ("mixed", MIXED_BYTES, NetworkKind::Mixed, false),
            ("campus", SAMPLE_BYTES, NetworkKind::LayeredCampus, false),
        ];
        for (name, embedded, expected_kind, should_adapt) in cases {
            let stripped = strip_positions(embedded);
            let package = validate(&stripped);
            assert!(
                package
                    .snapshot
                    .nodes
                    .iter()
                    .all(|node| node.position.is_none()),
                "{name}"
            );
            let adaptive =
                place_if_applicable(&package.snapshot, &package.index, &|| false).unwrap();
            assert_eq!(adaptive.is_some(), should_adapt, "{name}");
            let expected_layout = adaptive.unwrap_or_else(|| {
                topo_layout::place(&package.snapshot, &LayoutOptions::default(), &|| false).unwrap()
            });
            let loaded = load(&stripped);
            assert_eq!(
                NetworkSummary::from_scene(&loaded.scene)
                    .classification
                    .kind,
                expected_kind,
                "{name}"
            );
            if let Some(semantic_positions) = solution_positions(&package, &|| false).unwrap() {
                assert_eq!(loaded.layout.positions, semantic_positions, "{name}");
                assert_eq!(loaded.layout.stats.source_positions, 0, "{name}");
                assert_eq!(
                    loaded.layout.stats.auto_placed,
                    package.snapshot.nodes.len(),
                    "{name}"
                );
                assert_eq!(
                    loaded.layout.placement,
                    vec![PlacementKind::Automatic; package.snapshot.nodes.len()],
                    "{name}"
                );
                assert!(loaded.layout.collisions.is_empty(), "{name}");
            } else {
                assert_eq!(loaded.layout, expected_layout, "{name}");
            }
            assert_group_boxes_compatible(&loaded);
            assert_link_geometries_present(&loaded);
            if should_adapt {
                assert_link_clearance(&loaded, 40.0);
            }
        }
    }

    #[test]
    fn large_group_forests_are_checked_iteratively() {
        let depth = 2_048usize;
        let deep_ids = (0..depth)
            .map(|index| format!("g{index:04}"))
            .collect::<Vec<_>>();
        let deep_groups = deep_ids
            .iter()
            .enumerate()
            .map(|(index, id)| Group {
                id: id.clone(),
                name: id.clone(),
                parent_id: (index > 0).then(|| deep_ids[index - 1].clone()),
                extensions: Default::default(),
            })
            .collect::<Vec<_>>();
        let deep_snapshot = Snapshot {
            schema_version: "1.0".to_owned(),
            network_id: "deep-groups".to_owned(),
            name: "Deep groups".to_owned(),
            groups: deep_groups.into(),
            nodes: Vec::new().into(),
            ports: Vec::new().into(),
            links: Vec::new().into(),
            extensions: Default::default(),
        };
        assert!(groups_are_compatible(&deep_snapshot, &[], &|| false).unwrap());

        let sibling_count = 1_024usize;
        let sibling_ids = (0..sibling_count)
            .map(|index| format!("s{index:04}"))
            .collect::<Vec<_>>();
        let sibling_groups = sibling_ids
            .iter()
            .map(|id| (id.as_str(), None))
            .collect::<Vec<_>>();
        let sibling_nodes = sibling_ids
            .iter()
            .map(|id| (id.as_str(), "aggregation", Some(id.as_str())))
            .collect::<Vec<_>>();
        let sibling_package = validate(&grouped_package_bytes(
            &sibling_nodes,
            &sibling_groups,
            &[],
            None,
        ));
        let positions = (0..sibling_count)
            .map(|index| Point::new(index as f64 * 100.0, 0.0))
            .collect::<Vec<_>>();
        assert!(groups_are_compatible(&sibling_package.snapshot, &positions, &|| false).unwrap());
    }

    #[test]
    fn any_explicit_coordinate_and_non_adaptive_shapes_preserve_stable_layout() {
        let ring_nodes = [role("r0"), role("r1"), role("r2"), role("r3")];
        let ring_edges = [
            ("r0", "r1", "physical"),
            ("r1", "r2", "physical"),
            ("r2", "r3", "physical"),
            ("r3", "r0", "physical"),
        ];
        let explicit_bytes = package_bytes(&ring_nodes, &ring_edges, Some(("r2", 33.0, 77.0)));
        let explicit_package = validate(&explicit_bytes);
        let expected = topo_layout::place(
            &explicit_package.snapshot,
            &LayoutOptions::default(),
            &|| false,
        )
        .unwrap();
        let explicit_loaded = load(&explicit_bytes);
        assert_eq!(explicit_loaded.layout, expected);
        let r2 = explicit_loaded.scene.node_index("r2").unwrap();
        assert_eq!(
            explicit_loaded.layout.placement[r2 as usize],
            PlacementKind::Source
        );
        assert_eq!(explicit_loaded.layout.stats.source_positions, 1);

        let fallback_cases = [
            (
                package_bytes(
                    &[role("a"), role("b"), role("c")],
                    &[
                        ("a", "b", "physical"),
                        ("b", "c", "physical"),
                        ("c", "a", "physical"),
                    ],
                    None,
                ),
                NetworkKind::Mixed,
            ),
            (
                package_bytes(&[role("x"), role("y")], &[], None),
                NetworkKind::Mixed,
            ),
            (
                package_bytes(
                    &[("core", "core"), ("agg", "aggregation"), ("edge", "access")],
                    &[("core", "agg", "physical"), ("agg", "edge", "physical")],
                    None,
                ),
                NetworkKind::LayeredCampus,
            ),
        ];
        for (bytes, expected_kind) in fallback_cases {
            let package = validate(&bytes);
            assert!(
                place_if_applicable(&package.snapshot, &package.index, &|| false)
                    .unwrap()
                    .is_none()
            );
            let expected =
                topo_layout::place(&package.snapshot, &LayoutOptions::default(), &|| false)
                    .unwrap();
            let loaded = load(&bytes);
            assert_eq!(
                NetworkSummary::from_scene(&loaded.scene)
                    .classification
                    .kind,
                expected_kind
            );
            assert_eq!(loaded.layout, expected);
        }
    }

    #[test]
    fn adaptive_layout_honors_cancellation() {
        let bytes = package_bytes(
            &[role("r0"), role("r1"), role("r2"), role("r3")],
            &[
                ("r0", "r1", "physical"),
                ("r1", "r2", "physical"),
                ("r2", "r3", "physical"),
                ("r3", "r0", "physical"),
            ],
            None,
        );
        let package = validate(&bytes);
        assert_eq!(
            place_if_applicable(&package.snapshot, &package.index, &|| true),
            Err(LayoutError::Cancelled)
        );

        let polls = AtomicUsize::new(0);
        let cancel_after_entry = || polls.fetch_add(1, Ordering::Relaxed) > 0;
        assert_eq!(
            place_if_applicable(&package.snapshot, &package.index, &cancel_after_entry),
            Err(LayoutError::Cancelled)
        );
    }
}
