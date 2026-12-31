//! Deterministic first-pass placement for validated EasyTopo snapshots.

use serde::Serialize;
use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BinaryHeap, HashMap, VecDeque};
use std::fmt;
use topo_core::{Point, Snapshot, Tier};

const WORLD_LIMIT: f64 = 10_000_000.0;
const TARGET_SHELF_ASPECT: f64 = 1.2;
const SHELF_COLUMN_CANDIDATE_RADIUS: usize = 4;
const CANCEL_POLL_INTERVAL: usize = 4_096;

/// Options controlling deterministic placement.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutOptions {
    /// Horizontal distance between adjacent columns in world units.
    pub horizontal_gap: f64,
    /// Vertical distance between tier/BFS rows in world units.
    pub vertical_gap: f64,
    /// Separation between root-group or component blocks.
    pub component_gap: f64,
    /// Separation between the main layout and auto-placed isolated nodes.
    pub isolated_gap: f64,
    /// Maximum columns before a row wraps.
    pub max_block_columns: usize,
    /// Candidate slots tried near a desired neighbor-based point.
    pub local_candidate_limit: usize,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            horizontal_gap: 120.0,
            vertical_gap: 180.0,
            component_gap: 360.0,
            isolated_gap: 360.0,
            max_block_columns: 10,
            local_candidate_limit: 64,
        }
    }
}

/// Layout failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    Cancelled,
    InvalidOptions(&'static str),
    PlacementExhausted,
}

impl fmt::Display for LayoutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => formatter.write_str("layout was cancelled"),
            Self::InvalidOptions(message) => write!(formatter, "invalid layout options: {message}"),
            Self::PlacementExhausted => {
                formatter.write_str("unable to find a free position within world bounds")
            }
        }
    }
}

impl std::error::Error for LayoutError {}

fn poll_cancel(cancel: &(dyn Fn() -> bool + Sync), progress: usize) -> Result<(), LayoutError> {
    if progress.is_multiple_of(CANCEL_POLL_INTERVAL) && cancel() {
        Err(LayoutError::Cancelled)
    } else {
        Ok(())
    }
}

/// Source of a node position in the layout result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlacementKind {
    Source,
    Automatic,
}

/// Nodes sharing a source coordinate. Source coordinates remain exact.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LayoutCollision {
    pub point: Point,
    pub node_indices: Vec<usize>,
}

/// Summary statistics for a layout pass.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LayoutStats {
    pub node_count: usize,
    pub source_positions: usize,
    pub missing_positions_before: usize,
    pub auto_placed: usize,
    pub components: usize,
    pub non_isolated_components: usize,
    pub isolated_nodes: usize,
    pub isolated_auto_placed: usize,
    pub grouped_blocks: usize,
    pub ungrouped_blocks: usize,
    pub collision_count: usize,
    pub colliding_nodes: usize,
}

/// Deterministic placement result.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LayoutResult {
    /// Positions in the same order as [`Snapshot::nodes`].
    pub positions: Vec<Point>,
    /// Whether each position came from the source snapshot or automatic layout.
    pub placement: Vec<PlacementKind>,
    /// Source-coordinate collisions that cannot be moved without violating fidelity.
    pub collisions: Vec<LayoutCollision>,
    pub stats: LayoutStats,
}

/// Places all nodes while preserving every source coordinate.
pub fn place(
    snapshot: &Snapshot,
    options: &LayoutOptions,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<LayoutResult, LayoutError> {
    if cancel() {
        return Err(LayoutError::Cancelled);
    }
    validate_options(options)?;

    let node_count = snapshot.nodes.len();
    let mut id_order: Vec<usize> = (0..node_count).collect();
    id_order.sort_by(|&left, &right| snapshot.nodes[left].id.cmp(&snapshot.nodes[right].id));
    let mut id_rank = vec![0usize; node_count];
    for (rank, &node) in id_order.iter().enumerate() {
        poll_cancel(cancel, rank)?;
        id_rank[node] = rank;
    }
    let mut node_by_id: HashMap<&str, usize> = HashMap::with_capacity(node_count);
    for (index, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(cancel, index)?;
        node_by_id.insert(node.id.as_str(), index);
    }

    let Connectivity {
        adjacency,
        components,
        component_of,
        isolated,
        loop_nodes,
    } = build_connectivity(snapshot, &node_by_id, &id_order, &id_rank, cancel)?;

    let mut positions = Vec::with_capacity(node_count);
    let mut placement = Vec::with_capacity(node_count);
    for (index, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(cancel, index)?;
        positions.push(node.position);
        placement.push(if node.position.is_some() {
            PlacementKind::Source
        } else {
            PlacementKind::Automatic
        });
    }
    let mut occupancy = Occupancy::default();
    let mut collision_groups: HashMap<PointKey, (Point, Vec<usize>)> = HashMap::new();
    let mut source_positions = 0usize;
    for (index, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(cancel, index)?;
        let Some(position) = node.position else {
            continue;
        };
        source_positions += 1;
        occupancy.insert(position, index);
        tuple_collision_entry(&mut collision_groups, position, index);
    }
    let mut collisions: Vec<LayoutCollision> = collision_groups
        .into_values()
        .filter_map(|(point, mut node_indices)| {
            if node_indices.len() <= 1 {
                return None;
            }
            node_indices.sort_unstable();
            Some(LayoutCollision {
                point,
                node_indices,
            })
        })
        .collect();
    collisions.sort_by(|left, right| {
        left.point
            .x
            .total_cmp(&right.point.x)
            .then_with(|| left.point.y.total_cmp(&right.point.y))
    });

    let (root_group, subgroup_key) = build_group_paths(snapshot, cancel)?;
    let row_level = compute_row_levels(
        snapshot,
        &adjacency,
        &id_order,
        &id_rank,
        &components,
        &component_of,
        &loop_nodes,
        cancel,
    )?;

    let (anchor_distances, anchor_parents) =
        build_anchor_forest(&adjacency, &id_order, &snapshot.nodes, cancel)?;

    let mut local_nodes = Vec::new();
    let mut group_block_members: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let mut component_block_members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut isolated_missing = Vec::new();
    for (processed, &node) in id_order.iter().enumerate() {
        poll_cancel(cancel, processed)?;
        if snapshot.nodes[node].position.is_some() {
            continue;
        }
        if isolated[node] {
            isolated_missing.push(node);
        } else if anchor_distances[node] != usize::MAX {
            local_nodes.push(node);
        } else if let Some(root_group) = root_group[node] {
            group_block_members
                .entry((root_group, component_of[node]))
                .or_default()
                .push(node);
        } else {
            component_block_members
                .entry(component_of[node])
                .or_default()
                .push(node);
        }
    }

    local_nodes.sort_by(|&left, &right| {
        anchor_distances[left]
            .cmp(&anchor_distances[right])
            .then_with(|| row_level[left].cmp(&row_level[right]))
            .then_with(|| subgroup_key[left].cmp(&subgroup_key[right]))
            .then_with(|| id_rank[left].cmp(&id_rank[right]))
    });

    let mut row_cursors = HashMap::new();
    for (processed, &node) in local_nodes.iter().enumerate() {
        if processed % 1_024 == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        let desired = desired_near_parent(
            node,
            anchor_parents[node],
            &positions,
            &row_level,
            &components,
            &component_of,
            &anchor_distances,
            options,
            cancel,
        )?
        .ok_or(LayoutError::PlacementExhausted)?;
        let position = find_free_slot(desired, &occupancy, &mut row_cursors, options, cancel)?;
        occupancy.insert(position, node);
        positions[node] = Some(position);
        placement[node] = PlacementKind::Automatic;
    }

    let mut blocks: Vec<LayoutBlock> = Vec::new();
    let mut block_specs =
        Vec::with_capacity(group_block_members.len() + component_block_members.len());
    for (processed, ((_, component), members)) in group_block_members.into_iter().enumerate() {
        poll_cancel(cancel, processed)?;
        block_specs.push(BlockSpec {
            component_size: components[component].members.len(),
            min_id_rank: members
                .iter()
                .map(|&node| id_rank[node])
                .min()
                .unwrap_or(usize::MAX),
            members,
            grouped: true,
        });
    }
    for (processed, (component, members)) in component_block_members.into_iter().enumerate() {
        poll_cancel(cancel, processed)?;
        block_specs.push(BlockSpec {
            component_size: components[component].members.len(),
            min_id_rank: members
                .iter()
                .map(|&node| id_rank[node])
                .min()
                .unwrap_or(usize::MAX),
            members,
            grouped: false,
        });
    }
    block_specs.sort_by_key(|spec| (Reverse(spec.component_size), spec.min_id_rank));

    let empty_subgroups = vec![String::new(); node_count];
    let mut block_scratch = BlockScratch::new(node_count);
    for spec in block_specs {
        let block_subgroup_key = if spec.grouped {
            &subgroup_key
        } else {
            &empty_subgroups
        };
        let local = layout_block(
            &spec.members,
            &row_level,
            block_subgroup_key,
            &adjacency,
            &id_rank,
            options,
            &mut block_scratch,
            cancel,
        )?;
        blocks.push(LayoutBlock {
            members: spec.members,
            local,
            grouped: spec.grouped,
        });
        if cancel() {
            return Err(LayoutError::Cancelled);
        }
    }

    let grouped_blocks = blocks.iter().filter(|block| block.grouped).count();
    let ungrouped_blocks = blocks.len() - grouped_blocks;
    let total_block_nodes: usize = blocks.iter().map(|block| block.members.len()).sum();
    let mut block_sizes = Vec::with_capacity(blocks.len());
    let mut block_size_work = 0usize;
    for block in &blocks {
        let mut width = 0.0f64;
        let mut height = 0.0f64;
        for point in &block.local {
            poll_cancel(cancel, block_size_work)?;
            block_size_work += 1;
            width = width.max(point.x);
            height = height.max(point.y);
        }
        block_sizes.push((width, height));
    }
    let shelf_plan = plan_shelf_layout(&block_sizes, total_block_nodes, options, cancel)?;
    let target_width = shelf_plan.target_width;
    let mut cursor_x = 0.0f64;
    let mut shelf_y = 0.0f64;
    let mut shelf_bottom = 0.0f64;
    let mut shelf_has_blocks = false;
    let mut block_placements = Vec::with_capacity(blocks.len());
    let mut previous_origin_y = None;
    let mut shelf_row = 0usize;
    let mut block_placement_work = 0usize;

    for (block_index, block) in blocks.iter().enumerate() {
        if block_index % 128 == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        let (block_width, block_height) = block_sizes[block_index];
        if shelf_has_blocks && cursor_x > 0.0 && cursor_x + block_width > target_width {
            cursor_x = 0.0;
            shelf_y = shelf_bottom + options.component_gap;
        }

        let mut origin = Point::new(cursor_x, shelf_y);
        let mut shift_attempts = 0usize;
        loop {
            poll_cancel(cancel, block_placement_work)?;
            block_placement_work += 1;
            if block_is_clear(
                origin,
                &block.local,
                &occupancy,
                cancel,
                &mut block_placement_work,
            )? {
                break;
            }
            origin.x += options.horizontal_gap;
            shift_attempts += 1;
            if shift_attempts > options.local_candidate_limit
                || origin.x + block_width > WORLD_LIMIT
            {
                let below = occupancy.max_y.map_or(0.0, |maximum| {
                    maximum + options.component_gap.max(options.vertical_gap)
                });
                if below + block_height > WORLD_LIMIT {
                    return Err(LayoutError::PlacementExhausted);
                }
                origin = Point::new(0.0, below);
                break;
            }
        }

        for (&node, &local) in block.members.iter().zip(&block.local) {
            poll_cancel(cancel, block_placement_work)?;
            block_placement_work += 1;
            let position = Point::new(origin.x + local.x, origin.y + local.y);
            if !point_in_bounds(position) {
                return Err(LayoutError::PlacementExhausted);
            }
            occupancy.insert(position, node);
            positions[node] = Some(position);
            placement[node] = PlacementKind::Automatic;
        }
        if previous_origin_y.is_some_and(|previous_y| origin.y.total_cmp(&previous_y).is_ne()) {
            shelf_row += 1;
        }
        previous_origin_y = Some(origin.y);
        block_placements.push(BlockPlacement {
            row: shelf_row,
            origin_x: origin.x,
            width: block_width,
        });
        shelf_bottom = shelf_bottom.max(origin.y + block_height);
        shelf_y = origin.y;
        cursor_x = origin.x + block_width + options.component_gap;
        shelf_has_blocks = true;
    }
    if shelf_plan.snake_rows && source_positions == 0 && options.component_gap > 0.0 {
        apply_shelf_snake(
            &mut positions,
            &mut occupancy,
            &blocks,
            &block_placements,
            cancel,
        )?;
    }

    isolated_missing.sort_by_key(|&node| id_rank[node]);
    let isolated_auto_placed = isolated_missing.len();
    if !isolated_missing.is_empty() {
        let origin = isolated_region_origin(&occupancy, options);
        let columns = (isolated_missing.len() as f64).sqrt().ceil().max(1.0) as usize;
        for (processed, &node) in isolated_missing.iter().enumerate() {
            if processed % 1_024 == 0 && cancel() {
                return Err(LayoutError::Cancelled);
            }
            let row = processed / columns;
            let column = processed % columns;
            let desired = Point::new(
                origin.x + column as f64 * options.horizontal_gap,
                origin.y + row as f64 * options.vertical_gap,
            );
            let position = if point_in_bounds(desired) && !occupancy.contains(desired) {
                desired
            } else {
                find_free_slot(desired, &occupancy, &mut row_cursors, options, cancel)?
            };
            occupancy.insert(position, node);
            positions[node] = Some(position);
            placement[node] = PlacementKind::Automatic;
        }
    }

    if cancel() {
        return Err(LayoutError::Cancelled);
    }

    let mut final_positions = Vec::with_capacity(node_count);
    for (index, position) in positions.into_iter().enumerate() {
        final_positions.push(position.ok_or(LayoutError::PlacementExhausted)?);
        if index % 4_096 == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
    }

    let colliding_nodes = collisions
        .iter()
        .map(|collision| collision.node_indices.len())
        .sum();
    let stats = LayoutStats {
        node_count,
        source_positions,
        missing_positions_before: node_count - source_positions,
        auto_placed: node_count - source_positions,
        components: components.len(),
        non_isolated_components: components
            .iter()
            .filter(|component| !component.isolated)
            .count(),
        isolated_nodes: isolated.iter().filter(|&&value| value).count(),
        isolated_auto_placed,
        grouped_blocks,
        ungrouped_blocks,
        collision_count: collisions.len(),
        colliding_nodes,
    };
    Ok(LayoutResult {
        positions: final_positions,
        placement,
        collisions,
        stats,
    })
}

fn validate_options(options: &LayoutOptions) -> Result<(), LayoutError> {
    if !options.horizontal_gap.is_finite() || options.horizontal_gap <= 0.0 {
        return Err(LayoutError::InvalidOptions(
            "horizontal_gap must be finite and positive",
        ));
    }
    if !options.vertical_gap.is_finite() || options.vertical_gap <= 0.0 {
        return Err(LayoutError::InvalidOptions(
            "vertical_gap must be finite and positive",
        ));
    }
    if !options.component_gap.is_finite() || options.component_gap < 0.0 {
        return Err(LayoutError::InvalidOptions(
            "component_gap must be finite and non-negative",
        ));
    }
    if !options.isolated_gap.is_finite() || options.isolated_gap < 0.0 {
        return Err(LayoutError::InvalidOptions(
            "isolated_gap must be finite and non-negative",
        ));
    }
    if options.max_block_columns == 0 {
        return Err(LayoutError::InvalidOptions(
            "max_block_columns must be positive",
        ));
    }
    if options.local_candidate_limit == 0 {
        return Err(LayoutError::InvalidOptions(
            "local_candidate_limit must be positive",
        ));
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct Component {
    members: Vec<usize>,
    isolated: bool,
}

struct Connectivity {
    adjacency: Vec<Vec<usize>>,
    components: Vec<Component>,
    component_of: Vec<usize>,
    isolated: Vec<bool>,
    loop_nodes: Vec<bool>,
}

fn build_connectivity(
    snapshot: &Snapshot,
    node_by_id: &HashMap<&str, usize>,
    id_order: &[usize],
    id_rank: &[usize],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Connectivity, LayoutError> {
    let node_count = snapshot.nodes.len();
    let mut port_by_id: HashMap<&str, usize> = HashMap::with_capacity(snapshot.ports.len());
    let mut port_node = vec![None; snapshot.ports.len()];
    for (index, port) in snapshot.ports.iter().enumerate() {
        poll_cancel(cancel, index)?;
        port_by_id.insert(port.id.as_str(), index);
        port_node[index] = node_by_id.get(port.node_id.as_str()).copied();
    }

    let mut adjacency = vec![Vec::new(); node_count];
    let mut has_resolved_link = vec![false; node_count];
    let mut loop_nodes = vec![false; node_count];
    for (index, link) in snapshot.links.iter().enumerate() {
        poll_cancel(cancel, index)?;
        let Some(source_port) = port_by_id.get(link.source_port.as_str()).copied() else {
            continue;
        };
        let Some(target_port) = port_by_id.get(link.target_port.as_str()).copied() else {
            continue;
        };
        let (Some(source), Some(target)) = (port_node[source_port], port_node[target_port]) else {
            continue;
        };
        has_resolved_link[source] = true;
        has_resolved_link[target] = true;
        if source == target {
            loop_nodes[source] = true;
        } else {
            adjacency[source].push(target);
            adjacency[target].push(source);
        }
    }
    for (index, neighbors) in adjacency.iter_mut().enumerate() {
        poll_cancel(cancel, index)?;
        neighbors.sort_unstable_by_key(|&neighbor| id_rank[neighbor]);
        neighbors.dedup();
    }

    let mut component_of = vec![usize::MAX; node_count];
    let mut components = Vec::new();
    let mut poll_progress = 0usize;
    for &start in id_order {
        poll_cancel(cancel, poll_progress)?;
        poll_progress += 1;
        if component_of[start] != usize::MAX {
            continue;
        }
        let component_index = components.len();
        let mut stack = vec![start];
        component_of[start] = component_index;
        let mut members = Vec::new();
        while let Some(node) = stack.pop() {
            poll_cancel(cancel, poll_progress)?;
            poll_progress += 1;
            members.push(node);
            for &neighbor in adjacency[node].iter().rev() {
                poll_cancel(cancel, poll_progress)?;
                poll_progress += 1;
                if component_of[neighbor] == usize::MAX {
                    component_of[neighbor] = component_index;
                    stack.push(neighbor);
                }
            }
        }
        members.sort_unstable_by_key(|&node| id_rank[node]);
        let isolated = members.len() == 1 && !has_resolved_link[members[0]];
        components.push(Component { members, isolated });
    }
    let mut isolated = Vec::with_capacity(node_count);
    for (index, &component) in component_of.iter().enumerate() {
        poll_cancel(cancel, index)?;
        isolated.push(components[component].isolated);
    }
    Ok(Connectivity {
        adjacency,
        components,
        component_of,
        isolated,
        loop_nodes,
    })
}

fn build_group_paths(
    snapshot: &Snapshot,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(Vec<Option<usize>>, Vec<String>), LayoutError> {
    let mut group_by_id: HashMap<&str, usize> = HashMap::with_capacity(snapshot.groups.len());
    for (index, group) in snapshot.groups.iter().enumerate() {
        poll_cancel(cancel, index)?;
        group_by_id.insert(group.id.as_str(), index);
    }
    let mut parent = Vec::with_capacity(snapshot.groups.len());
    for (index, group) in snapshot.groups.iter().enumerate() {
        poll_cancel(cancel, index)?;
        parent.push(
            group
                .parent_id
                .as_deref()
                .and_then(|parent_id| group_by_id.get(parent_id).copied()),
        );
    }
    let group_roots = resolve_group_roots(&parent, cancel)?;
    let mut path_keys = vec![String::new(); snapshot.groups.len()];
    for (index, path_key) in path_keys.iter_mut().enumerate() {
        poll_cancel(cancel, index)?;
        let mut chain = Vec::new();
        let mut cursor = Some(index);
        for depth in 0..=parent.len() {
            poll_cancel(cancel, depth)?;
            let Some(current) = cursor else {
                break;
            };
            chain.push(snapshot.groups[current].id.as_str());
            cursor = parent[current];
        }
        chain.reverse();
        *path_key = chain.join("\u{1f}");
    }

    let mut node_roots = vec![None; snapshot.nodes.len()];
    let mut node_subgroups = vec![String::new(); snapshot.nodes.len()];
    for (index, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(cancel, index)?;
        let Some(group_id) = node.group_id.as_deref() else {
            continue;
        };
        let Some(&group_index) = group_by_id.get(group_id) else {
            continue;
        };
        node_roots[index] = group_roots[group_index];
        node_subgroups[index] = path_keys[group_index].clone();
    }
    Ok((node_roots, node_subgroups))
}

fn resolve_group_roots(
    parent: &[Option<usize>],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Option<usize>>, LayoutError> {
    let mut roots = vec![None; parent.len()];
    for start in 0..parent.len() {
        poll_cancel(cancel, start)?;
        if roots[start].is_some() {
            continue;
        }
        let mut path = Vec::new();
        let mut seen = HashMap::new();
        let mut cursor = Some(start);
        let mut root = None;
        while let Some(index) = cursor {
            poll_cancel(cancel, path.len())?;
            if let Some(&existing) = roots[index].as_ref() {
                root = Some(existing);
                break;
            }
            if let Some(&position) = seen.get(&index) {
                root = Some(path[position]);
                break;
            }
            seen.insert(index, path.len());
            path.push(index);
            cursor = parent[index];
        }
        let root = root.or_else(|| path.last().copied());
        for (processed, index) in path.into_iter().enumerate() {
            poll_cancel(cancel, processed)?;
            roots[index] = root;
        }
    }
    Ok(roots)
}

#[allow(clippy::too_many_arguments)]
fn compute_row_levels(
    snapshot: &Snapshot,
    adjacency: &[Vec<usize>],
    id_order: &[usize],
    id_rank: &[usize],
    components: &[Component],
    component_of: &[usize],
    loop_nodes: &[bool],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<usize>, LayoutError> {
    let mut levels = vec![usize::MAX; snapshot.nodes.len()];
    let mut unknown_count = 0usize;
    for (index, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(cancel, index)?;
        if let Some(level) = node.tier.layer_row() {
            levels[index] = level;
        } else {
            unknown_count += 1;
        }
    }
    if unknown_count == 0 {
        return Ok(levels);
    }

    let mut heap: BinaryHeap<Reverse<(usize, usize, usize)>> = BinaryHeap::new();
    for (index, &node) in id_order.iter().enumerate() {
        poll_cancel(cancel, index)?;
        if snapshot.nodes[node].tier != Tier::Unknown {
            heap.push(Reverse((levels[node], id_rank[node], node)));
        }
    }
    let mut poll_progress = 0usize;
    while let Some(Reverse((level, _, node))) = heap.pop() {
        poll_cancel(cancel, poll_progress)?;
        poll_progress += 1;
        if level != levels[node] {
            continue;
        }
        for &neighbor in &adjacency[node] {
            poll_cancel(cancel, poll_progress)?;
            poll_progress += 1;
            if snapshot.nodes[neighbor].tier != Tier::Unknown {
                continue;
            }
            let candidate = level.saturating_add(1);
            if candidate < levels[neighbor] {
                levels[neighbor] = candidate;
                heap.push(Reverse((candidate, id_rank[neighbor], neighbor)));
            }
        }
    }

    for (component_index, component) in components.iter().enumerate() {
        poll_cancel(cancel, component_index)?;
        let mut has_known_level = false;
        for (index, &node) in component.members.iter().enumerate() {
            poll_cancel(cancel, index)?;
            if levels[node] != usize::MAX {
                has_known_level = true;
                break;
            }
        }
        if has_known_level {
            continue;
        }
        let mut best_key = None;
        let mut root = None;
        for (index, &node) in component.members.iter().enumerate() {
            poll_cancel(cancel, index)?;
            let key = (
                adjacency[node].len(),
                loop_nodes[node],
                Reverse(id_rank[node]),
            );
            if best_key.is_none_or(|current| key > current) {
                best_key = Some(key);
                root = Some(node);
            }
        }
        let Some(root) = root else {
            continue;
        };
        let mut queue = VecDeque::new();
        levels[root] = 0;
        queue.push_back(root);
        while let Some(node) = queue.pop_front() {
            poll_cancel(cancel, poll_progress)?;
            poll_progress += 1;
            for &neighbor in &adjacency[node] {
                poll_cancel(cancel, poll_progress)?;
                poll_progress += 1;
                if component_of[neighbor] == component_index && levels[neighbor] == usize::MAX {
                    levels[neighbor] = levels[node] + 1;
                    queue.push_back(neighbor);
                }
            }
        }
    }
    Ok(levels)
}

fn build_anchor_forest(
    adjacency: &[Vec<usize>],
    id_order: &[usize],
    nodes: &[topo_core::Node],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(Vec<usize>, Vec<Option<usize>>), LayoutError> {
    let mut distances = vec![usize::MAX; nodes.len()];
    let mut parents = vec![None; nodes.len()];
    let mut queue = VecDeque::new();
    for (index, &node) in id_order.iter().enumerate() {
        poll_cancel(cancel, index)?;
        if nodes[node].position.is_some() {
            distances[node] = 0;
            queue.push_back(node);
        }
    }
    let mut poll_progress = 0usize;
    while let Some(node) = queue.pop_front() {
        poll_cancel(cancel, poll_progress)?;
        poll_progress += 1;
        for &neighbor in &adjacency[node] {
            poll_cancel(cancel, poll_progress)?;
            poll_progress += 1;
            if distances[neighbor] == usize::MAX {
                distances[neighbor] = distances[node] + 1;
                parents[neighbor] = Some(node);
                queue.push_back(neighbor);
            }
        }
    }
    Ok((distances, parents))
}

#[allow(clippy::too_many_arguments)]
fn desired_near_parent(
    node: usize,
    parent: Option<usize>,
    positions: &[Option<Point>],
    row_level: &[usize],
    components: &[Component],
    component_of: &[usize],
    anchor_distances: &[usize],
    options: &LayoutOptions,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Point>, LayoutError> {
    if let Some(parent) = parent {
        let Some(parent_position) = positions[parent] else {
            return Ok(None);
        };
        if row_level[node] == row_level[parent] {
            return Ok(Some(Point::new(
                parent_position.x + options.horizontal_gap,
                parent_position.y,
            )));
        }
        let delta = row_level[node] as isize - row_level[parent] as isize;
        return Ok(Some(Point::new(
            parent_position.x,
            parent_position.y + delta as f64 * options.vertical_gap,
        )));
    }

    if anchor_distances[node] == usize::MAX {
        return Ok(None);
    }
    let component = &components[component_of[node]];
    let mut anchor = None;
    for (index, &candidate) in component.members.iter().enumerate() {
        poll_cancel(cancel, index)?;
        if positions[candidate].is_some() {
            anchor = Some(candidate);
            break;
        }
    }
    let Some(anchor) = anchor else {
        return Ok(None);
    };
    let Some(anchor_position) = positions[anchor] else {
        return Ok(None);
    };
    let delta = row_level[node] as isize - row_level[anchor] as isize;
    Ok(Some(Point::new(
        anchor_position.x,
        anchor_position.y + delta as f64 * options.vertical_gap,
    )))
}

#[derive(Clone, Copy)]
enum SweepDirection {
    Forward,
    Backward,
}

#[allow(clippy::too_many_arguments)]
fn layout_block(
    members: &[usize],
    row_level: &[usize],
    subgroup_key: &[String],
    adjacency: &[Vec<usize>],
    id_rank: &[usize],
    options: &LayoutOptions,
    scratch: &mut BlockScratch,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Point>, LayoutError> {
    if members.is_empty() {
        return Ok(Vec::new());
    }
    let mut by_row: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, &node) in members.iter().enumerate() {
        poll_cancel(cancel, index)?;
        by_row.entry(row_level[node]).or_default().push(node);
    }
    let mut rows: Vec<Vec<usize>> = by_row.into_values().collect();
    for (index, row_members) in rows.iter_mut().enumerate() {
        poll_cancel(cancel, index)?;
        row_members.sort_by(|&left, &right| {
            subgroup_key[left]
                .cmp(&subgroup_key[right])
                .then_with(|| id_rank[left].cmp(&id_rank[right]))
        });
    }

    let generation = scratch.begin();
    let mut row_bases = Vec::with_capacity(rows.len());
    let mut y = 0.0f64;
    for (index, row_members) in rows.iter().enumerate() {
        poll_cancel(cancel, index)?;
        row_bases.push(y);
        y = place_row(
            row_members,
            y,
            subgroup_key,
            options,
            scratch,
            generation,
            cancel,
        )?;
    }

    for row_index in 1..rows.len() {
        poll_cancel(cancel, row_index)?;
        reorder_row_by_barycenter(
            &mut rows[row_index],
            SweepDirection::Forward,
            row_level,
            subgroup_key,
            adjacency,
            id_rank,
            scratch,
            generation,
            cancel,
        )?;
        place_row(
            &rows[row_index],
            row_bases[row_index],
            subgroup_key,
            options,
            scratch,
            generation,
            cancel,
        )?;
    }
    for row_index in (0..rows.len().saturating_sub(1)).rev() {
        poll_cancel(cancel, row_index)?;
        reorder_row_by_barycenter(
            &mut rows[row_index],
            SweepDirection::Backward,
            row_level,
            subgroup_key,
            adjacency,
            id_rank,
            scratch,
            generation,
            cancel,
        )?;
        place_row(
            &rows[row_index],
            row_bases[row_index],
            subgroup_key,
            options,
            scratch,
            generation,
            cancel,
        )?;
    }

    let mut local = Vec::with_capacity(members.len());
    for (index, &node) in members.iter().enumerate() {
        poll_cancel(cancel, index)?;
        local.push(
            scratch
                .point(node, generation)
                .unwrap_or(Point::new(0.0, 0.0)),
        );
    }
    Ok(local)
}

fn place_row(
    row_members: &[usize],
    mut y: f64,
    subgroup_key: &[String],
    options: &LayoutOptions,
    scratch: &mut BlockScratch,
    generation: u64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<f64, LayoutError> {
    let mut column = 0usize;
    let mut previous_subgroup: Option<&str> = None;
    for (index, &node) in row_members.iter().enumerate() {
        poll_cancel(cancel, index)?;
        let subgroup = subgroup_key[node].as_str();
        if column > 0 && previous_subgroup != Some(subgroup) {
            column += 1;
        }
        if column >= options.max_block_columns {
            column = 0;
            y += options.vertical_gap;
        }
        let x = column as f64 * options.horizontal_gap;
        scratch.set(node, generation, Point::new(x, y));
        previous_subgroup = Some(subgroup);
        column += 1;
    }
    Ok(y + options.vertical_gap)
}

#[allow(clippy::too_many_arguments)]
fn reorder_row_by_barycenter(
    row_members: &mut [usize],
    direction: SweepDirection,
    row_level: &[usize],
    subgroup_key: &[String],
    adjacency: &[Vec<usize>],
    id_rank: &[usize],
    scratch: &mut BlockScratch,
    generation: u64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), LayoutError> {
    let mut poll_progress = 0usize;
    for &node in row_members.iter() {
        poll_cancel(cancel, poll_progress)?;
        poll_progress += 1;
        let current_x = scratch.x(node, generation).unwrap_or(0.0);
        let mut sum = 0.0f64;
        let mut count = 0usize;
        for &neighbor in &adjacency[node] {
            poll_cancel(cancel, poll_progress)?;
            poll_progress += 1;
            let placed = match direction {
                SweepDirection::Forward => row_level[neighbor] < row_level[node],
                SweepDirection::Backward => row_level[neighbor] > row_level[node],
            };
            if placed {
                if let Some(x) = scratch.x(neighbor, generation) {
                    sum += x;
                    count += 1;
                }
            }
        }
        scratch.barycenters[node] = if count == 0 {
            current_x
        } else {
            sum / count as f64
        };
    }
    poll_cancel(cancel, poll_progress)?;
    row_members.sort_by(|&left_node, &right_node| {
        subgroup_key[left_node]
            .cmp(&subgroup_key[right_node])
            .then_with(|| {
                scratch.barycenters[left_node].total_cmp(&scratch.barycenters[right_node])
            })
            .then_with(|| id_rank[left_node].cmp(&id_rank[right_node]))
    });
    Ok(())
}

struct BlockSpec {
    members: Vec<usize>,
    grouped: bool,
    component_size: usize,
    min_id_rank: usize,
}

struct BlockScratch {
    generation: u64,
    generations: Vec<u64>,
    xs: Vec<f64>,
    ys: Vec<f64>,
    barycenters: Vec<f64>,
}

impl BlockScratch {
    fn new(node_count: usize) -> Self {
        Self {
            generation: 0,
            generations: vec![0; node_count],
            xs: vec![0.0; node_count],
            ys: vec![0.0; node_count],
            barycenters: vec![0.0; node_count],
        }
    }

    fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    fn set(&mut self, node: usize, generation: u64, point: Point) {
        self.generations[node] = generation;
        self.xs[node] = point.x;
        self.ys[node] = point.y;
    }

    fn x(&self, node: usize, generation: u64) -> Option<f64> {
        (self.generations[node] == generation).then_some(self.xs[node])
    }

    fn point(&self, node: usize, generation: u64) -> Option<Point> {
        (self.generations[node] == generation).then_some(Point::new(self.xs[node], self.ys[node]))
    }
}

struct LayoutBlock {
    members: Vec<usize>,
    local: Vec<Point>,
    grouped: bool,
}

#[derive(Clone, Copy)]
struct ShelfLayoutPlan {
    target_width: f64,
    snake_rows: bool,
}

#[derive(Clone, Copy)]
struct BlockPlacement {
    row: usize,
    origin_x: f64,
    width: f64,
}

fn plan_shelf_layout(
    block_sizes: &[(f64, f64)],
    total_block_nodes: usize,
    options: &LayoutOptions,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<ShelfLayoutPlan, LayoutError> {
    let legacy_columns = (total_block_nodes.max(1) as f64)
        .sqrt()
        .ceil()
        .max(options.max_block_columns as f64) as usize;
    let legacy_target_width = legacy_columns as f64 * options.horizontal_gap;
    if block_sizes.len() < 2 || block_sizes.iter().all(|(_, height)| *height <= 0.0) {
        return Ok(ShelfLayoutPlan {
            target_width: legacy_target_width,
            snake_rows: false,
        });
    }

    let mut total_effective_width = 0.0f64;
    let mut total_effective_height = 0.0f64;
    for (index, &(width, height)) in block_sizes.iter().enumerate() {
        if index % 4_096 == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        total_effective_width += width + options.component_gap;
        total_effective_height += height + options.component_gap;
    }
    let block_count = block_sizes.len() as f64;
    let average_effective_width = total_effective_width / block_count;
    let average_effective_height = total_effective_height / block_count;
    if !average_effective_width.is_finite()
        || !average_effective_height.is_finite()
        || average_effective_width <= 0.0
        || average_effective_height <= 0.0
    {
        return Ok(ShelfLayoutPlan {
            target_width: legacy_target_width,
            snake_rows: false,
        });
    }

    let estimated_columns = (TARGET_SHELF_ASPECT * block_count * average_effective_height
        / average_effective_width)
        .sqrt();
    if !estimated_columns.is_finite() {
        return Ok(ShelfLayoutPlan {
            target_width: legacy_target_width,
            snake_rows: false,
        });
    }
    let center = (estimated_columns.round() as usize).clamp(1, block_sizes.len());
    let first_columns = center.saturating_sub(SHELF_COLUMN_CANDIDATE_RADIUS).max(1);
    let last_columns = center
        .saturating_add(SHELF_COLUMN_CANDIDATE_RADIUS)
        .min(block_sizes.len());

    let mut best: Option<(f64, f64)> = None;
    for columns in first_columns..=last_columns {
        let candidate_width =
            shelf_width_for_columns(block_sizes, options.component_gap, columns, cancel)?;
        let (width, height) =
            simulate_shelf_shape(block_sizes, options.component_gap, candidate_width, cancel)?;
        let error = shelf_aspect_error(width, height);
        if error.is_finite() && best.is_none_or(|(_, best_error)| error < best_error) {
            best = Some((candidate_width, error));
        }
    }
    Ok(match best {
        Some((target_width, _)) => ShelfLayoutPlan {
            target_width,
            snake_rows: true,
        },
        None => ShelfLayoutPlan {
            target_width: legacy_target_width,
            snake_rows: false,
        },
    })
}

fn shelf_width_for_columns(
    block_sizes: &[(f64, f64)],
    component_gap: f64,
    columns: usize,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<f64, LayoutError> {
    let mut window_width = 0.0f64;
    for (index, &(width, _)) in block_sizes[..columns].iter().enumerate() {
        if index % 4_096 == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        window_width += width;
    }
    let column_gaps = component_gap * (columns - 1) as f64;
    let mut widest_shelf = window_width + column_gaps;
    for (index, &(width, _)) in block_sizes.iter().enumerate().skip(columns) {
        if index % 4_096 == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        window_width += width - block_sizes[index - columns].0;
        widest_shelf = widest_shelf.max(window_width + column_gaps);
    }
    Ok(widest_shelf)
}

fn simulate_shelf_shape(
    block_sizes: &[(f64, f64)],
    component_gap: f64,
    target_width: f64,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(f64, f64), LayoutError> {
    let mut cursor_x = 0.0f64;
    let mut shelf_y = 0.0f64;
    let mut shelf_bottom = 0.0f64;
    let mut maximum_x = 0.0f64;
    let mut shelf_has_blocks = false;
    for (index, &(block_width, block_height)) in block_sizes.iter().enumerate() {
        if index % 4_096 == 0 && cancel() {
            return Err(LayoutError::Cancelled);
        }
        if shelf_has_blocks && cursor_x > 0.0 && cursor_x + block_width > target_width {
            cursor_x = 0.0;
            shelf_y = shelf_bottom + component_gap;
        }
        maximum_x = maximum_x.max(cursor_x + block_width);
        shelf_bottom = shelf_bottom.max(shelf_y + block_height);
        cursor_x += block_width + component_gap;
        shelf_has_blocks = true;
    }
    Ok((maximum_x, shelf_bottom))
}

fn shelf_aspect_error(width: f64, height: f64) -> f64 {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return f64::INFINITY;
    }
    ((width / height) / TARGET_SHELF_ASPECT).ln().abs()
}

fn apply_shelf_snake(
    positions: &mut [Option<Point>],
    occupancy: &mut Occupancy,
    blocks: &[LayoutBlock],
    placements: &[BlockPlacement],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), LayoutError> {
    if placements.len() < 2 {
        return Ok(());
    }
    let mut work = 0usize;
    let mut row_count = 0usize;
    for placement in placements {
        poll_cancel(cancel, work)?;
        work += 1;
        row_count = row_count.max(placement.row + 1);
    }
    let mut row_bounds = vec![(f64::INFINITY, f64::NEG_INFINITY); row_count];
    for placement in placements {
        poll_cancel(cancel, work)?;
        work += 1;
        let bounds = &mut row_bounds[placement.row];
        bounds.0 = bounds.0.min(placement.origin_x);
        bounds.1 = bounds.1.max(placement.origin_x + placement.width);
    }

    let mut mirrored_occupancy = Occupancy::default();
    let mut updates = Vec::new();
    for (block, placement) in blocks.iter().zip(placements) {
        let mirror = placement.row % 2 == 1;
        let (left, right) = row_bounds[placement.row];
        for (&node, &local) in block.members.iter().zip(&block.local) {
            poll_cancel(cancel, work)?;
            work += 1;
            let Some(original) = positions[node] else {
                return Ok(());
            };
            let candidate = if mirror {
                let mirrored_origin_x = left + right - (placement.origin_x + placement.width);
                Point::new(mirrored_origin_x + local.x, original.y)
            } else {
                original
            };
            if !point_in_bounds(candidate) || !mirrored_occupancy.insert(candidate, node) {
                return Ok(());
            }
            if candidate != original {
                updates.push((node, candidate));
            }
        }
    }
    for (node, position) in updates {
        poll_cancel(cancel, work)?;
        work += 1;
        positions[node] = Some(position);
    }
    *occupancy = mirrored_occupancy;
    Ok(())
}

fn block_is_clear(
    origin: Point,
    local: &[Point],
    occupancy: &Occupancy,
    cancel: &(dyn Fn() -> bool + Sync),
    work: &mut usize,
) -> Result<bool, LayoutError> {
    for point in local {
        poll_cancel(cancel, *work)?;
        *work += 1;
        if occupancy.contains(Point::new(origin.x + point.x, origin.y + point.y)) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn isolated_region_origin(occupancy: &Occupancy, options: &LayoutOptions) -> Point {
    let Some(max_x) = occupancy.max_x else {
        return Point::new(0.0, 0.0);
    };
    let min_x = occupancy.min_x.unwrap_or(0.0);
    let min_y = occupancy.min_y.unwrap_or(0.0);
    let max_y = occupancy.max_y.unwrap_or(0.0);

    let right = max_x + options.isolated_gap;
    if right <= WORLD_LIMIT {
        return Point::new(right, min_y);
    }
    let below = max_y + options.isolated_gap;
    if below <= WORLD_LIMIT {
        return Point::new(min_x, below);
    }
    Point::new(0.0, 0.0)
}

fn find_free_slot(
    desired: Point,
    occupancy: &Occupancy,
    row_cursors: &mut HashMap<u64, f64>,
    options: &LayoutOptions,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Point, LayoutError> {
    let desired = clamp_position(desired);
    if !occupancy.contains(desired) {
        return Ok(desired);
    }

    let mut tried = 1usize;
    let mut radius = 1isize;
    while tried < options.local_candidate_limit {
        let radius_usize = radius as usize;
        if radius_usize > 100_000 {
            break;
        }
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs().max(dy.abs()) != radius {
                    continue;
                }
                poll_cancel(cancel, tried)?;
                let candidate = Point::new(
                    desired.x + dx as f64 * options.horizontal_gap,
                    desired.y + dy as f64 * options.vertical_gap,
                );
                if point_in_bounds(candidate) && !occupancy.contains(candidate) {
                    return Ok(candidate);
                }
                tried += 1;
                if tried >= options.local_candidate_limit {
                    break;
                }
            }
            if tried >= options.local_candidate_limit {
                break;
            }
        }
        radius += 1;
    }

    let row_key = canonical_bits(desired.y);
    let next_x = row_cursors.entry(row_key).or_insert_with(|| {
        occupancy
            .row_max_x
            .get(&row_key)
            .map_or(desired.x, |maximum| maximum + options.horizontal_gap)
    });
    let mut x = *next_x;
    for processed in 0..=occupancy.len() {
        poll_cancel(cancel, processed)?;
        if x > WORLD_LIMIT {
            x = -WORLD_LIMIT;
        }
        let candidate = Point::new(x, desired.y);
        if point_in_bounds(candidate) && !occupancy.contains(candidate) {
            *next_x = x + options.horizontal_gap;
            return Ok(candidate);
        }
        x += options.horizontal_gap;
    }
    Err(LayoutError::PlacementExhausted)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PointKey(u64, u64);

impl PointKey {
    fn new(point: Point) -> Self {
        Self(canonical_bits(point.x), canonical_bits(point.y))
    }
}

#[derive(Default)]
struct Occupancy {
    points: HashMap<PointKey, usize>,
    row_max_x: HashMap<u64, f64>,
    min_x: Option<f64>,
    max_x: Option<f64>,
    min_y: Option<f64>,
    max_y: Option<f64>,
}

impl Occupancy {
    fn insert(&mut self, point: Point, node: usize) -> bool {
        let key = PointKey::new(point);
        self.min_x = Some(self.min_x.map_or(point.x, |value| value.min(point.x)));
        self.max_x = Some(self.max_x.map_or(point.x, |value| value.max(point.x)));
        self.min_y = Some(self.min_y.map_or(point.y, |value| value.min(point.y)));
        self.max_y = Some(self.max_y.map_or(point.y, |value| value.max(point.y)));
        let row_key = canonical_bits(point.y);
        self.row_max_x
            .entry(row_key)
            .and_modify(|maximum| *maximum = maximum.max(point.x))
            .or_insert(point.x);
        match self.points.entry(key) {
            Entry::Vacant(entry) => {
                entry.insert(node);
                true
            }
            Entry::Occupied(_) => false,
        }
    }

    fn contains(&self, point: Point) -> bool {
        self.points.contains_key(&PointKey::new(point))
    }

    fn len(&self) -> usize {
        self.points.len()
    }
}

fn tuple_collision_entry(
    groups: &mut HashMap<PointKey, (Point, Vec<usize>)>,
    point: Point,
    node: usize,
) {
    groups
        .entry(PointKey::new(point))
        .or_insert_with(|| (point, Vec::new()))
        .1
        .push(node);
}

fn canonical_bits(value: f64) -> u64 {
    if value == 0.0 {
        0
    } else {
        value.to_bits()
    }
}

fn clamp_position(point: Point) -> Point {
    Point::new(
        point.x.clamp(-WORLD_LIMIT, WORLD_LIMIT),
        point.y.clamp(-WORLD_LIMIT, WORLD_LIMIT),
    )
}

fn point_in_bounds(point: Point) -> bool {
    point.is_finite()
        && (-WORLD_LIMIT..=WORLD_LIMIT).contains(&point.x)
        && (-WORLD_LIMIT..=WORLD_LIMIT).contains(&point.y)
}
