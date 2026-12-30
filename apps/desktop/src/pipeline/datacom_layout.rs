use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use topo_core::datacom::{
    canonical_control_role, canonical_redundancy_mode, canonical_redundancy_state, canonical_role,
    canonical_solution, canonical_topology, role_rank, Datacom, LevelSource, Membership,
    RedundancyGroupFacts,
};
use topo_core::{Layer, NetworkIndex, NodeIndex, Point, Snapshot, Tier, ValidatedPackage};
use topo_layout::{LayoutCollision, LayoutError, LayoutResult, LayoutStats, PlacementKind};

use crate::analysis::{classify_snapshot_cancellable, NetworkKind};

const CANCEL_POLL_INTERVAL: usize = 4_096;
const NODE_GAP: f64 = 210.0;
const ROW_GAP: f64 = 155.0;
const BAND_GAP: f64 = NODE_GAP;
const MIN_BAND_COLUMNS: usize = 8;
const MIN_NODE_SEPARATION: f64 = 100.0;
const PATCH_SHIFT_ATTEMPTS: usize = 8;
const MAX_RADIAL_SPOKES: usize = 12;
const MAX_DUAL_HUB_SPOKES: usize = 24;
const MIN_RADIAL_RADIUS: f64 = 230.0;
const MIN_SECTOR_RADIUS: f64 = 210.0;
const MAX_RADIAL_RADIUS: f64 = 300.0;
const HUB_SECTOR_SEPARATION: f64 = 340.0;
const COORDINATE_LIMIT: f64 = 10_000_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnchorMode {
    Preserve,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayoutAction {
    None,
    Physical,
    Semantic,
}

pub(crate) enum SolutionRearrangeOutcome {
    Unavailable,
    Physical,
    Positions(Vec<Point>),
}

pub(crate) fn place_if_applicable(
    package: &ValidatedPackage,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<LayoutResult>, LayoutError> {
    check_cancel(cancel)?;
    if layout_action(package, AnchorMode::Preserve, false, cancel)? != LayoutAction::Semantic {
        return Ok(None);
    }
    if package
        .snapshot
        .nodes
        .iter()
        .all(|node| node.position.is_some())
    {
        return Ok(None);
    }
    compute_layout(package, AnchorMode::Preserve, false, cancel)
}

pub(crate) fn solution_positions(
    package: &ValidatedPackage,
    mode: AnchorMode,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    check_cancel(cancel)?;
    if layout_action(package, mode, false, cancel)? != LayoutAction::Semantic {
        return Ok(None);
    }
    Ok(compute_layout(package, mode, false, cancel)?.map(|layout| layout.positions))
}

pub(crate) fn rearrange_solution_positions(
    package: &ValidatedPackage,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<SolutionRearrangeOutcome, LayoutError> {
    check_cancel(cancel)?;
    match layout_action(package, AnchorMode::Ignore, false, cancel)? {
        LayoutAction::None => Ok(SolutionRearrangeOutcome::Unavailable),
        LayoutAction::Physical => Ok(SolutionRearrangeOutcome::Physical),
        LayoutAction::Semantic => Ok(compute_layout(package, AnchorMode::Ignore, false, cancel)?
            .map_or(SolutionRearrangeOutcome::Unavailable, |layout| {
                SolutionRearrangeOutcome::Positions(layout.positions)
            })),
    }
}

pub(crate) fn layered_positions(
    package: &ValidatedPackage,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    check_cancel(cancel)?;
    if layout_action(package, AnchorMode::Ignore, true, cancel)? != LayoutAction::Semantic {
        return Ok(None);
    }
    Ok(compute_layout(package, AnchorMode::Ignore, true, cancel)?.map(|layout| layout.positions))
}

fn layout_action(
    package: &ValidatedPackage,
    mode: AnchorMode,
    force_layered: bool,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<LayoutAction, LayoutError> {
    if !package.datacom.has_data() {
        return Ok(LayoutAction::None);
    }
    if !package.datacom.redundancy_groups().is_empty() {
        return Ok(LayoutAction::Semantic);
    }

    let snapshot = package.snapshot.as_ref();
    let declared_topology = package
        .datacom
        .topology
        .as_deref()
        .and_then(canonical_topology);
    let mut has_mapped_level = false;
    let mut has_explicit_level = false;
    let mut has_source_position = false;
    let mut has_known_role = false;
    for (processed, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(cancel, processed)?;
        has_source_position |= node.position.is_some();
        if force_layered
            && package
                .datacom
                .node(processed as NodeIndex)
                .is_some_and(|facts| facts.all_roles().any(|role| canonical_role(role).is_some()))
        {
            has_known_role = true;
        }
        let Some(placement) = package
            .datacom
            .resolve_level(processed as NodeIndex, node.tier)
        else {
            continue;
        };
        match placement.source {
            LevelSource::Explicit | LevelSource::CustomRoles => {
                has_explicit_level = true;
                has_mapped_level = true;
            }
            LevelSource::SolutionRole | LevelSource::TopologyRole => {
                has_mapped_level = true;
            }
            LevelSource::BaseTier => {}
        }
    }
    if has_explicit_level {
        return Ok(LayoutAction::Semantic);
    }

    let mut classification_kind = None;
    if !hub_nodes(package).is_empty() {
        if matches!(declared_topology, Some("hub_spoke" | "dual_hub")) {
            return Ok(LayoutAction::Semantic);
        }
        let kind = classify_kind(package, cancel)?;
        if kind == NetworkKind::HubSpoke {
            return Ok(LayoutAction::Semantic);
        }
        classification_kind = Some(kind);
    }
    if force_layered {
        return Ok(if has_mapped_level || has_known_role {
            LayoutAction::Semantic
        } else {
            LayoutAction::None
        });
    }
    if !has_mapped_level {
        return Ok(LayoutAction::None);
    }

    if !matches!(declared_topology, Some("ring" | "chain")) {
        return Ok(LayoutAction::Semantic);
    }
    // Direct opens retain anchors; rearrangements ignore them and follow physical adjacency.
    if mode == AnchorMode::Preserve && has_source_position {
        return Ok(LayoutAction::Semantic);
    }
    let classification_kind = classification_kind.unwrap_or(classify_kind(package, cancel)?);
    Ok(
        if matches!(classification_kind, NetworkKind::Ring | NetworkKind::Chain) {
            LayoutAction::Physical
        } else {
            LayoutAction::Semantic
        },
    )
}

fn classify_kind(
    package: &ValidatedPackage,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<NetworkKind, LayoutError> {
    classify_snapshot_cancellable(&package.snapshot, &package.index, cancel)
        .map(|classification| classification.kind)
        .ok_or(LayoutError::Cancelled)
}

fn compute_layout(
    package: &ValidatedPackage,
    mode: AnchorMode,
    force_layered: bool,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<LayoutResult>, LayoutError> {
    let snapshot = package.snapshot.as_ref();
    let node_count = snapshot.nodes.len();
    if node_count == 0 {
        return Ok(Some(LayoutResult {
            positions: Vec::new(),
            placement: Vec::new(),
            collisions: Vec::new(),
            stats: LayoutStats::default(),
        }));
    }

    let mut id_order = (0..node_count).collect::<Vec<_>>();
    id_order.sort_by(|&left, &right| snapshot.nodes[left].id.cmp(&snapshot.nodes[right].id));
    let mut id_rank = vec![0usize; node_count];
    for (processed, &node) in id_order.iter().enumerate() {
        poll_cancel(cancel, processed)?;
        id_rank[node] = processed;
    }

    let graph = EffectiveGraph::build(snapshot, &package.index, &id_rank, cancel)?;
    let connectivity = Connectivity::build(node_count, &graph, &id_order, cancel)?;
    let levels = resolve_levels(package, &id_order, force_layered, cancel)?;
    let pairs = reliable_pairs(package, &levels, &id_rank, cancel)?;
    let hubs = hub_nodes(package);

    let hub_layout = if force_layered {
        None
    } else {
        place_hub_layout(package, &graph, &levels, &pairs, &hubs, &id_rank, cancel)?
    };
    let (automatic_positions, automatic_pairs) = if let Some(positions) = hub_layout {
        let hub_pair = pairs
            .iter()
            .filter(|pair| hubs.contains(&pair.ordered.0) && hubs.contains(&pair.ordered.1))
            .map(|pair| pair.ordered)
            .collect::<Vec<_>>();
        (positions, hub_pair)
    } else {
        let ordered_pairs = pairs.iter().map(|pair| pair.ordered).collect::<Vec<_>>();
        (
            place_layered(snapshot, &graph, &levels, &pairs, &id_rank, cancel)?,
            ordered_pairs,
        )
    };

    let mut positions = automatic_positions;
    let mut placement = vec![PlacementKind::Automatic; node_count];
    if mode == AnchorMode::Preserve {
        apply_anchors(
            snapshot,
            &automatic_pairs,
            &id_rank,
            &mut positions,
            &mut placement,
            cancel,
        )?;
    }

    if positions.len() != node_count
        || positions
            .iter()
            .any(|point| !point.is_finite() || !position_in_bounds(*point))
    {
        return Ok(None);
    }
    let collisions = collect_collisions(&positions, &id_rank, node_count, cancel)?;
    let source_positions = if mode == AnchorMode::Preserve {
        snapshot
            .nodes
            .iter()
            .filter(|node| node.position.is_some())
            .count()
    } else {
        0
    };
    let auto_placed = placement
        .iter()
        .filter(|&&kind| kind == PlacementKind::Automatic)
        .count();
    let isolated_auto_placed = connectivity
        .isolated
        .iter()
        .zip(&placement)
        .filter(|(&isolated, &placement)| isolated && placement == PlacementKind::Automatic)
        .count();
    let colliding_nodes = collisions
        .iter()
        .map(|collision| collision.node_indices.len())
        .sum();
    let (grouped_blocks, ungrouped_blocks) =
        group_block_counts(snapshot, &connectivity, mode, cancel)?;
    let stats = LayoutStats {
        node_count,
        source_positions,
        missing_positions_before: node_count - source_positions,
        auto_placed,
        components: connectivity.components,
        non_isolated_components: connectivity.non_isolated_components,
        isolated_nodes: connectivity.isolated_nodes,
        isolated_auto_placed,
        grouped_blocks,
        ungrouped_blocks,
        collision_count: collisions.len(),
        colliding_nodes,
    };

    Ok(Some(LayoutResult {
        positions,
        placement,
        collisions,
        stats,
    }))
}

#[derive(Clone, Debug)]
struct LevelFacts {
    order: u64,
    block_key: String,
    explicit: bool,
}

fn resolve_levels(
    package: &ValidatedPackage,
    id_order: &[usize],
    allow_role_fallback: bool,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<LevelFacts>, LayoutError> {
    let snapshot = package.snapshot.as_ref();
    let group_keys = group_path_keys(snapshot, cancel)?;
    let branch_scale = matches!(
        package
            .datacom
            .solution
            .as_deref()
            .and_then(canonical_solution),
        Some("branch" | "security_edge")
    ) || matches!(
        package
            .datacom
            .topology
            .as_deref()
            .and_then(canonical_topology),
        Some("collapsed_core")
    );

    let mut levels = vec![
        LevelFacts {
            order: 0,
            block_key: String::new(),
            explicit: false,
        };
        snapshot.nodes.len()
    ];
    for (processed, &node_index) in id_order.iter().enumerate() {
        poll_cancel(cancel, processed)?;
        let node = &snapshot.nodes[node_index];
        let placement = package
            .datacom
            .resolve_level(node_index as NodeIndex, node.tier);
        let role_order = if allow_role_fallback
            && placement.is_none_or(|placement| placement.source == LevelSource::BaseTier)
        {
            role_level_order(package, node_index)
        } else {
            None
        };
        let (order, explicit) = if let Some(order) = role_order {
            (order, false)
        } else {
            match placement {
                Some(placement) if placement.source != LevelSource::BaseTier || !branch_scale => (
                    placement.order,
                    matches!(
                        placement.source,
                        LevelSource::Explicit | LevelSource::CustomRoles
                    ),
                ),
                _ if branch_scale => (branch_base_tier_order(node.tier), false),
                Some(placement) => (placement.order, false),
                None => (fallback_level_order(node.tier), false),
            }
        };
        let group_key = node
            .group_id
            .as_deref()
            .and_then(|group_id| package.index.groups_by_id.get(group_id))
            .and_then(|&group_index| group_keys.get(group_index as usize))
            .map_or("", String::as_str);
        let site = package
            .datacom
            .node(node_index as NodeIndex)
            .and_then(|facts| facts.site.as_deref())
            .unwrap_or("")
            .trim();
        levels[node_index] = LevelFacts {
            order,
            block_key: format!("{group_key}\u{1f}{site}"),
            explicit,
        };
    }
    Ok(levels)
}

fn role_level_order(package: &ValidatedPackage, node_index: usize) -> Option<u64> {
    package
        .datacom
        .node(node_index as NodeIndex)
        .and_then(|facts| facts.all_roles().find_map(role_rank))
        .map(u64::from)
}

fn group_path_keys(
    snapshot: &Snapshot,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<String>, LayoutError> {
    let (_, parents) = group_parents(snapshot);
    let roots = resolve_group_roots(&parents, cancel)?;
    let mut keys = Vec::with_capacity(snapshot.groups.len());
    for (index, group) in snapshot.groups.iter().enumerate() {
        poll_cancel(cancel, index)?;
        let root = &snapshot.groups[roots[index]].id;
        keys.push(format!("{}\u{1f}{}", root, group.id));
    }
    Ok(keys)
}

fn group_parents(snapshot: &Snapshot) -> (HashMap<&str, usize>, Vec<Option<usize>>) {
    let group_by_id = snapshot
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
                .and_then(|parent_id| group_by_id.get(parent_id).copied())
        })
        .collect::<Vec<_>>();
    (group_by_id, parents)
}

fn resolve_group_roots(
    parents: &[Option<usize>],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<usize>, LayoutError> {
    let mut states = vec![0u8; parents.len()];
    let mut roots = vec![0usize; parents.len()];
    for start in 0..parents.len() {
        poll_cancel(cancel, start)?;
        if states[start] == 2 {
            continue;
        }
        let mut path = Vec::new();
        let mut cursor = start;
        let root = loop {
            poll_cancel(cancel, path.len())?;
            match states[cursor] {
                2 => break roots[cursor],
                1 => break cursor,
                _ => {}
            }
            states[cursor] = 1;
            path.push(cursor);
            if let Some(parent) = parents[cursor] {
                cursor = parent;
            } else {
                break cursor;
            }
        };
        for &member in &path {
            states[member] = 2;
            roots[member] = root;
        }
    }
    Ok(roots)
}

fn branch_base_tier_order(tier: Tier) -> u64 {
    match tier {
        Tier::Core => 3,
        Tier::Aggregation => 4,
        Tier::Access => 5,
        Tier::Unknown => 6,
    }
}

fn fallback_level_order(tier: Tier) -> u64 {
    match tier {
        Tier::Core => 0,
        Tier::Aggregation => 1,
        Tier::Access => 2,
        Tier::Unknown => 3,
    }
}

#[derive(Clone, Copy, Debug)]
struct RedundancyPair {
    ordered: (usize, usize),
    order: u64,
}

fn reliable_pairs(
    package: &ValidatedPackage,
    levels: &[LevelFacts],
    id_rank: &[usize],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<RedundancyPair>, LayoutError> {
    let memberships = membership_index(&package.datacom, package.snapshot.nodes.len(), cancel)?;
    let mut candidates = Vec::new();
    let mut participation = vec![0usize; package.snapshot.nodes.len()];
    for (processed, group) in package.datacom.redundancy_groups().iter().enumerate() {
        poll_cancel(cancel, processed)?;
        let Some((left, right)) = pair_orientation(group, &memberships, id_rank, cancel)? else {
            continue;
        };
        participation[left] += 1;
        participation[right] += 1;
        candidates.push((left, right));
    }

    let mut pairs = Vec::new();
    for (processed, (left, right)) in candidates.into_iter().enumerate() {
        poll_cancel(cancel, processed)?;
        if participation[left] != 1 || participation[right] != 1 {
            continue;
        }
        let order = levels[left].order;
        if levels[right].order != order {
            continue;
        }
        pairs.push(RedundancyPair {
            ordered: (left, right),
            order,
        });
    }
    pairs.sort_by_key(|pair| pair.order);
    Ok(pairs)
}

fn membership_index<'a>(
    datacom: &'a Datacom,
    node_count: usize,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Vec<&'a Membership>>, LayoutError> {
    let mut memberships = vec![Vec::new(); node_count];
    let mut progress = 0usize;
    for (node, entries) in memberships.iter_mut().enumerate() {
        poll_cancel(cancel, progress)?;
        progress += 1;
        let Some(facts) = datacom.node(node as NodeIndex) else {
            continue;
        };
        for membership in &facts.redundancy {
            poll_cancel(cancel, progress)?;
            progress += 1;
            entries.push(membership);
        }
        entries.sort_unstable_by(|left, right| {
            left.group_id
                .cmp(&right.group_id)
                .then_with(|| left.scope.cmp(&right.scope))
                .then_with(|| left.mode.cmp(&right.mode))
                .then_with(|| left.state.cmp(&right.state))
                .then_with(|| left.control_role.cmp(&right.control_role))
        });
    }
    Ok(memberships)
}

fn pair_orientation(
    group: &RedundancyGroupFacts,
    membership_index: &[Vec<&Membership>],
    id_rank: &[usize],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<(usize, usize)>, LayoutError> {
    check_cancel(cancel)?;
    if group.ambiguous || group.members.len() != 2 {
        return Ok(None);
    }
    let Some(mode) = group.mode.as_deref().and_then(canonical_redundancy_mode) else {
        return Ok(None);
    };
    if !matches!(mode, "active_standby" | "active_active") {
        return Ok(None);
    }

    let mut memberships = Vec::with_capacity(2);
    for &node in &group.members {
        check_cancel(cancel)?;
        let node = node as usize;
        let Some(entries) = membership_index.get(node) else {
            return Ok(None);
        };
        let start = entries.partition_point(|membership| {
            compare_context(membership, group.group_id.as_str(), group.scope.as_deref())
                == std::cmp::Ordering::Less
        });
        let end = entries.partition_point(|membership| {
            compare_context(membership, group.group_id.as_str(), group.scope.as_deref())
                != std::cmp::Ordering::Greater
        });
        let matching = &entries[start..end];
        if matching.len() != 1 || canonical_redundancy_mode(&matching[0].mode) != Some(mode) {
            return Ok(None);
        }
        memberships.push((node, matching[0]));
    }
    if memberships[0].0 == memberships[1].0 {
        return Ok(None);
    }

    let stable = || {
        if id_rank[memberships[0].0] <= id_rank[memberships[1].0] {
            (memberships[0].0, memberships[1].0)
        } else {
            (memberships[1].0, memberships[0].0)
        }
    };
    let control = pair_by_role(
        &memberships,
        |membership| {
            membership
                .control_role
                .as_deref()
                .and_then(canonical_control_role)
        },
        "primary",
        "secondary",
    );
    let state = pair_by_role(
        &memberships,
        |membership| {
            membership
                .state
                .as_deref()
                .and_then(canonical_redundancy_state)
        },
        "active",
        "standby",
    );

    match mode {
        "active_standby" => {
            if memberships
                .iter()
                .any(|(_, membership)| membership.control_role.is_some())
                && control.is_none()
            {
                return Ok(None);
            }
            if memberships
                .iter()
                .any(|(_, membership)| membership.state.is_some())
                && state.is_none()
            {
                return Ok(None);
            }
            if let (Some(control), Some(state)) = (control, state) {
                if control != state {
                    return Ok(None);
                }
                Ok(Some(control))
            } else if let Some(control) = control {
                Ok(Some(control))
            } else if let Some(state) = state {
                Ok(Some(state))
            } else {
                Ok(None)
            }
        }
        "active_active" => Ok(Some(control.unwrap_or_else(stable))),
        _ => Ok(None),
    }
}

fn compare_context(
    membership: &Membership,
    group_id: &str,
    scope: Option<&str>,
) -> std::cmp::Ordering {
    membership
        .group_id
        .as_str()
        .cmp(group_id)
        .then_with(|| membership.scope.as_deref().cmp(&scope))
}

fn pair_by_role<'a>(
    memberships: &[(usize, &'a Membership)],
    role: impl Fn(&'a Membership) -> Option<&'static str>,
    first: &'static str,
    second: &'static str,
) -> Option<(usize, usize)> {
    let mut left = None;
    let mut right = None;
    for &(node, membership) in memberships {
        match role(membership) {
            Some(value) if value == first && left.is_none() => left = Some(node),
            Some(value) if value == second && right.is_none() => right = Some(node),
            _ => return None,
        }
    }
    match (left, right) {
        (Some(left), Some(right)) if left != right => Some((left, right)),
        _ => None,
    }
}

fn hub_nodes(package: &ValidatedPackage) -> Vec<usize> {
    package
        .snapshot
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, _)| {
            let facts = package.datacom.node(index as NodeIndex)?;
            facts
                .all_roles()
                .any(|role| canonical_role(role) == Some("hub"))
                .then_some(index)
        })
        .collect()
}

fn place_hub_layout(
    package: &ValidatedPackage,
    graph: &EffectiveGraph,
    levels: &[LevelFacts],
    pairs: &[RedundancyPair],
    hubs: &[usize],
    id_rank: &[usize],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    if hubs.is_empty() || hubs.len() > 2 || levels.iter().any(|facts| facts.explicit) {
        return Ok(None);
    }
    let topology = package
        .datacom
        .topology
        .as_deref()
        .and_then(canonical_topology);
    let declared_hub_topology = matches!(topology, Some("hub_spoke" | "dual_hub"));
    if !declared_hub_topology {
        if topology.is_some() {
            return Ok(None);
        }
        let classification =
            classify_snapshot_cancellable(&package.snapshot, &package.index, cancel)
                .ok_or(LayoutError::Cancelled)?;
        if classification.kind != NetworkKind::HubSpoke {
            return Ok(None);
        }
    }
    if topology == Some("dual_hub") && hubs.len() != 2 {
        return Ok(None);
    }
    if topology == Some("hub_spoke") && hubs.len() != 1 {
        return Ok(None);
    }

    let mut is_hub = vec![false; package.snapshot.nodes.len()];
    for &hub in hubs {
        is_hub[hub] = true;
    }
    if pairs
        .iter()
        .any(|pair| !is_hub[pair.ordered.0] || !is_hub[pair.ordered.1])
    {
        return Ok(None);
    }

    let mut spokes = (0..package.snapshot.nodes.len())
        .filter(|&node| !is_hub[node])
        .collect::<Vec<_>>();
    if (hubs.len() == 1 && spokes.len() > MAX_RADIAL_SPOKES)
        || (hubs.len() == 2 && spokes.len() > MAX_DUAL_HUB_SPOKES)
    {
        return Ok(None);
    }
    let has_hub_neighbor = |node: usize| {
        graph.adjacency[node]
            .iter()
            .any(|&neighbor| is_hub[neighbor])
    };
    if spokes.iter().any(|&node| !has_hub_neighbor(node)) {
        return Ok(None);
    }
    spokes.sort_by(|&left, &right| {
        levels[left]
            .block_key
            .cmp(&levels[right].block_key)
            .then_with(|| id_rank[left].cmp(&id_rank[right]))
    });

    let mut positions = vec![Point::new(0.0, 0.0); package.snapshot.nodes.len()];
    if hubs.len() == 1 {
        positions[hubs[0]] = Point::new(0.0, 0.0);
        let Some(radial) = place_circular_spokes(
            &spokes,
            levels,
            Point::new(0.0, 0.0),
            0.0,
            std::f64::consts::TAU,
            MIN_RADIAL_RADIUS,
        ) else {
            return Ok(None);
        };
        for (node, position) in spokes.iter().copied().zip(radial) {
            positions[node] = position;
        }
        return Ok(Some(positions));
    }

    let ordered_hubs = if let Some(pair) = pairs
        .iter()
        .find(|pair| is_hub[pair.ordered.0] && is_hub[pair.ordered.1])
    {
        [pair.ordered.0, pair.ordered.1]
    } else {
        let mut sorted = [hubs[0], hubs[1]];
        sorted.sort_by(|&left, &right| {
            levels[left]
                .block_key
                .cmp(&levels[right].block_key)
                .then_with(|| id_rank[left].cmp(&id_rank[right]))
        });
        sorted
    };
    let left_hub = ordered_hubs[0];
    let right_hub = ordered_hubs[1];
    positions[left_hub] = Point::new(-HUB_SECTOR_SEPARATION / 2.0, 0.0);
    positions[right_hub] = Point::new(HUB_SECTOR_SEPARATION / 2.0, 0.0);

    let mut left_spokes = Vec::new();
    let mut right_spokes = Vec::new();
    let mut shared_spokes = Vec::new();
    for &spoke in &spokes {
        let to_left = graph.adjacency[spoke].contains(&left_hub);
        let to_right = graph.adjacency[spoke].contains(&right_hub);
        match (to_left, to_right) {
            (true, false) => left_spokes.push(spoke),
            (false, true) => right_spokes.push(spoke),
            (true, true) => shared_spokes.push(spoke),
            (false, false) => return Ok(None),
        }
    }
    for spoke in shared_spokes {
        let left_matches = levels[spoke].block_key == levels[left_hub].block_key;
        let right_matches = levels[spoke].block_key == levels[right_hub].block_key;
        if left_matches != right_matches {
            if left_matches {
                left_spokes.push(spoke);
            } else {
                right_spokes.push(spoke);
            }
        } else if left_spokes.len() <= right_spokes.len() {
            left_spokes.push(spoke);
        } else {
            right_spokes.push(spoke);
        }
    }
    if left_spokes.len() > MAX_RADIAL_SPOKES || right_spokes.len() > MAX_RADIAL_SPOKES {
        return Ok(None);
    }
    sort_spokes(&mut left_spokes, levels, id_rank);
    sort_spokes(&mut right_spokes, levels, id_rank);

    let Some(left_positions) = place_sector_spokes(
        &left_spokes,
        levels,
        positions[left_hub],
        std::f64::consts::FRAC_PI_2,
    ) else {
        return Ok(None);
    };
    let Some(right_positions) = place_sector_spokes(
        &right_spokes,
        levels,
        positions[right_hub],
        -std::f64::consts::FRAC_PI_2,
    ) else {
        return Ok(None);
    };
    for (node, position) in left_spokes.iter().copied().zip(left_positions) {
        positions[node] = position;
    }
    for (node, position) in right_spokes.iter().copied().zip(right_positions) {
        positions[node] = position;
    }
    Ok(Some(positions))
}

fn sort_spokes(nodes: &mut [usize], levels: &[LevelFacts], id_rank: &[usize]) {
    nodes.sort_by(|&left, &right| {
        levels[left]
            .block_key
            .cmp(&levels[right].block_key)
            .then_with(|| id_rank[left].cmp(&id_rank[right]))
    });
}

fn place_circular_spokes(
    nodes: &[usize],
    levels: &[LevelFacts],
    center: Point,
    start_angle: f64,
    span: f64,
    minimum_radius: f64,
) -> Option<Vec<Point>> {
    if nodes.is_empty() {
        return Some(Vec::new());
    }
    let groups = block_group_count(nodes, levels);
    let full_circle = (span - std::f64::consts::TAU).abs() < 1.0e-9;
    let raw_slots = if groups == 1 {
        (0..nodes.len())
            .map(|index| {
                if full_circle {
                    index as f64 / nodes.len() as f64
                } else if nodes.len() == 1 {
                    0.5
                } else {
                    index as f64 / (nodes.len() - 1) as f64
                }
            })
            .collect::<Vec<_>>()
    } else {
        let mut slots = Vec::with_capacity(nodes.len());
        let mut cursor = 0usize;
        let mut previous_block = None;
        for &node in nodes {
            let block = levels[node].block_key.as_str();
            if previous_block.is_some_and(|previous| previous != block) {
                cursor += 1;
            }
            slots.push(cursor);
            cursor += 1;
            previous_block = Some(block);
        }
        let total = (cursor + 1) as f64;
        slots
            .into_iter()
            .map(|slot| (slot as f64 + 0.5) / total)
            .collect()
    };
    let minimum_step = if nodes.len() == 1 {
        span / 2.0
    } else {
        raw_slots
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs() * span)
            .fold(span, f64::min)
    };
    let radius = radial_radius(minimum_step, minimum_radius);
    if nodes.len() > 1
        && span > 0.0
        && 2.0 * radius * (minimum_step / 2.0).sin() < MIN_NODE_SEPARATION
    {
        return None;
    }
    Some(
        raw_slots
            .into_iter()
            .map(|slot| {
                let angle = start_angle + span * slot;
                Point::new(
                    center.x + radius * angle.cos(),
                    center.y + radius * angle.sin(),
                )
            })
            .collect(),
    )
}

fn place_sector_spokes(
    nodes: &[usize],
    levels: &[LevelFacts],
    center: Point,
    start_angle: f64,
) -> Option<Vec<Point>> {
    place_circular_spokes(
        nodes,
        levels,
        center,
        start_angle,
        std::f64::consts::PI,
        MIN_SECTOR_RADIUS,
    )
}

fn block_group_count(nodes: &[usize], levels: &[LevelFacts]) -> usize {
    if nodes.is_empty() {
        return 0;
    }
    1 + nodes
        .windows(2)
        .filter(|pair| levels[pair[0]].block_key != levels[pair[1]].block_key)
        .count()
}

fn radial_radius(minimum_step: f64, minimum_radius: f64) -> f64 {
    if minimum_step <= 0.0 {
        return minimum_radius;
    }
    let required = NODE_GAP / (2.0 * (minimum_step / 2.0).sin());
    required.clamp(minimum_radius, MAX_RADIAL_RADIUS)
}

fn place_layered(
    snapshot: &Snapshot,
    graph: &EffectiveGraph,
    levels: &[LevelFacts],
    pairs: &[RedundancyPair],
    id_rank: &[usize],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Point>, LayoutError> {
    let mut rows_by_order = BTreeMap::<u64, Vec<usize>>::new();
    for (node, facts) in levels.iter().enumerate() {
        poll_cancel(cancel, node)?;
        rows_by_order.entry(facts.order).or_default().push(node);
    }
    let row_orders = rows_by_order.keys().copied().collect::<Vec<_>>();
    let row_index = row_orders
        .iter()
        .enumerate()
        .map(|(index, order)| (*order, index))
        .collect::<HashMap<_, _>>();
    let mut rows = rows_by_order.into_values().collect::<Vec<_>>();

    let mut pair_by_node = vec![None; snapshot.nodes.len()];
    for &pair in pairs {
        let (left, right) = pair.ordered;
        pair_by_node[left] = Some((right, true));
        pair_by_node[right] = Some((left, false));
    }

    let mut units_by_row = Vec::with_capacity(rows.len());
    let mut consumed = vec![false; snapshot.nodes.len()];
    for (row_position, row_nodes) in rows.iter_mut().enumerate() {
        poll_cancel(cancel, row_position)?;
        row_nodes.sort_by(|&left, &right| {
            levels[left]
                .block_key
                .cmp(&levels[right].block_key)
                .then_with(|| id_rank[left].cmp(&id_rank[right]))
        });
        let mut units = Vec::new();
        for &node in row_nodes.iter() {
            if consumed[node] {
                continue;
            }
            consumed[node] = true;
            let members = if let Some((partner, is_left)) = pair_by_node[node] {
                consumed[partner] = true;
                if is_left {
                    vec![node, partner]
                } else {
                    vec![partner, node]
                }
            } else {
                vec![node]
            };
            let block_key = members
                .iter()
                .map(|&member| levels[member].block_key.as_str())
                .min()
                .unwrap_or("")
                .to_owned();
            units.push(OrderUnit { members, block_key });
        }
        units.sort_by(|left, right| {
            left.block_key
                .cmp(&right.block_key)
                .then_with(|| id_rank[left.members[0]].cmp(&id_rank[right.members[0]]))
        });
        units_by_row.push(units);
    }

    let mut positions = vec![Point::new(0.0, 0.0); snapshot.nodes.len()];
    let row_centers = row_orders
        .iter()
        .copied()
        .zip(compute_row_centers(&units_by_row))
        .collect::<HashMap<_, _>>();
    for (row_position, units) in units_by_row.iter().enumerate() {
        poll_cancel(cancel, row_position)?;
        let y = row_centers[&row_orders[row_position]];
        assign_row_positions(units, y, &mut positions);
    }

    for row_position in 1..units_by_row.len() {
        poll_cancel(cancel, row_position)?;
        reorder_row(
            row_position,
            &mut units_by_row[row_position],
            &row_index,
            &graph.adjacency,
            &positions,
            id_rank,
            levels,
            true,
            cancel,
        )?;
        let y = row_centers[&row_orders[row_position]];
        assign_row_positions(&units_by_row[row_position], y, &mut positions);
    }
    for row_position in (0..units_by_row.len().saturating_sub(1)).rev() {
        poll_cancel(cancel, row_position)?;
        reorder_row(
            row_position,
            &mut units_by_row[row_position],
            &row_index,
            &graph.adjacency,
            &positions,
            id_rank,
            levels,
            false,
            cancel,
        )?;
        let y = row_centers[&row_orders[row_position]];
        assign_row_positions(&units_by_row[row_position], y, &mut positions);
    }
    for row_position in 1..units_by_row.len() {
        poll_cancel(cancel, row_position)?;
        reorder_row(
            row_position,
            &mut units_by_row[row_position],
            &row_index,
            &graph.adjacency,
            &positions,
            id_rank,
            levels,
            true,
            cancel,
        )?;
        let y = row_centers[&row_orders[row_position]];
        assign_row_positions(&units_by_row[row_position], y, &mut positions);
    }
    Ok(positions)
}

struct OrderUnit {
    members: Vec<usize>,
    block_key: String,
}

#[allow(clippy::too_many_arguments)]
fn reorder_row(
    row_position: usize,
    units: &mut [OrderUnit],
    row_index: &HashMap<u64, usize>,
    adjacency: &[Vec<usize>],
    positions: &[Point],
    id_rank: &[usize],
    levels: &[LevelFacts],
    from_above: bool,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), LayoutError> {
    let mut barycenters = Vec::with_capacity(units.len());
    let mut progress = 0usize;
    for unit in units.iter() {
        let mut total = 0.0;
        let mut count = 0usize;
        for &member in &unit.members {
            for &neighbor in &adjacency[member] {
                poll_cancel(cancel, progress)?;
                progress += 1;
                let neighbor_row = row_index[&levels[neighbor].order];
                let eligible = if from_above {
                    neighbor_row < row_position
                } else {
                    neighbor_row > row_position
                };
                if eligible {
                    total += positions[neighbor].x;
                    count += 1;
                }
            }
        }
        let current = unit
            .members
            .first()
            .map_or(0.0, |&member| positions[member].x);
        barycenters.push(if count == 0 {
            current
        } else {
            total / count as f64
        });
    }
    let total_nodes = units.iter().map(|unit| unit.members.len()).sum();
    for (band, (start, end)) in band_ranges(units, total_nodes).into_iter().enumerate() {
        poll_cancel(cancel, band)?;
        let mut band_indices = (start..end).collect::<Vec<_>>();
        band_indices.sort_by(|&left, &right| {
            let left_unit = &units[left];
            let right_unit = &units[right];
            left_unit
                .block_key
                .cmp(&right_unit.block_key)
                .then_with(|| barycenters[left].total_cmp(&barycenters[right]))
                .then_with(|| id_rank[left_unit.members[0]].cmp(&id_rank[right_unit.members[0]]))
        });
        let sorted = band_indices
            .into_iter()
            .map(|index| OrderUnit {
                members: units[index].members.clone(),
                block_key: units[index].block_key.clone(),
            })
            .collect::<Vec<_>>();
        for (slot, unit) in units[start..end].iter_mut().zip(sorted) {
            *slot = unit;
        }
    }
    Ok(())
}

fn assign_row_positions(units: &[OrderUnit], y: f64, positions: &mut [Point]) {
    let total_nodes = units.iter().map(|unit| unit.members.len()).sum();
    let bands = band_ranges(units, total_nodes);
    let first_y = y - (bands.len().saturating_sub(1)) as f64 / 2.0 * BAND_GAP;
    for (band_index, (start, end)) in bands.into_iter().enumerate() {
        let nodes = units[start..end]
            .iter()
            .flat_map(|unit| unit.members.iter().copied())
            .collect::<Vec<_>>();
        let center = (nodes.len().saturating_sub(1)) as f64 / 2.0;
        for (slot, &node) in nodes.iter().enumerate() {
            positions[node] = Point::new(
                (slot as f64 - center) * NODE_GAP,
                first_y + band_index as f64 * BAND_GAP,
            );
        }
    }
}

fn compute_row_centers(rows: &[Vec<OrderUnit>]) -> Vec<f64> {
    let mut centers = Vec::with_capacity(rows.len());
    let mut top = 0.0;
    for units in rows {
        let height = row_band_count(units).saturating_sub(1) as f64 * BAND_GAP;
        centers.push(top + height / 2.0);
        top += height + ROW_GAP;
    }
    let total = (top - ROW_GAP).max(0.0);
    for center in &mut centers {
        *center -= total / 2.0;
    }
    centers
}

fn row_band_count(units: &[OrderUnit]) -> usize {
    let total_nodes = units.iter().map(|unit| unit.members.len()).sum();
    band_ranges(units, total_nodes).len()
}

fn band_ranges(units: &[OrderUnit], total_nodes: usize) -> Vec<(usize, usize)> {
    if units.is_empty() {
        return Vec::new();
    }
    let column_limit = row_column_limit(total_nodes);
    let mut ranges = Vec::new();
    let mut start = 0usize;
    let mut current = 0usize;
    for (index, unit) in units.iter().enumerate() {
        if current > 0 && current + unit.members.len() > column_limit {
            ranges.push((start, index));
            start = index;
            current = 0;
        }
        current += unit.members.len();
    }
    ranges.push((start, units.len()));
    ranges
}

fn row_column_limit(node_count: usize) -> usize {
    if node_count == 0 {
        return MIN_BAND_COLUMNS;
    }
    let scaled = (1.3 * node_count as f64).sqrt().ceil() as usize;
    scaled.max(MIN_BAND_COLUMNS)
}

fn apply_anchors(
    snapshot: &Snapshot,
    pairs: &[(usize, usize)],
    id_rank: &[usize],
    positions: &mut [Point],
    placement: &mut [PlacementKind],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), LayoutError> {
    let original_positions = positions.to_vec();
    let mut occupancy = SpatialOccupancy::default();
    for (index, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(cancel, index)?;
        if let Some(position) = node.position {
            positions[index] = position;
            placement[index] = PlacementKind::Source;
            occupancy.insert(position);
        }
    }

    let mut partner_by_node = vec![None; snapshot.nodes.len()];
    for &(left, right) in pairs {
        partner_by_node[left] = Some((right, true));
        partner_by_node[right] = Some((left, false));
    }

    let mut missing = snapshot
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| node.position.is_none().then_some(index))
        .collect::<Vec<_>>();
    missing.sort_by(|&left, &right| {
        original_positions[left]
            .y
            .total_cmp(&original_positions[right].y)
            .then_with(|| {
                original_positions[left]
                    .x
                    .total_cmp(&original_positions[right].x)
            })
            .then_with(|| id_rank[left].cmp(&id_rank[right]))
    });

    let mut placed = vec![false; snapshot.nodes.len()];
    for (processed, node) in missing.into_iter().enumerate() {
        poll_cancel(cancel, processed)?;
        if snapshot.nodes[node].position.is_some() || placed[node] {
            continue;
        }
        let position = if let Some((partner, is_left)) = partner_by_node[node] {
            let left = if is_left { node } else { partner };
            let right = if is_left { partner } else { node };
            match (
                snapshot.nodes[left].position,
                snapshot.nodes[right].position,
            ) {
                (Some(left_position), Some(_)) => {
                    placed[left] = true;
                    placed[right] = true;
                    positions[left] = left_position;
                    continue;
                }
                (Some(left_position), None) => {
                    positions[right] = first_clear_near_anchor(left_position, 1.0, &occupancy)
                        .ok_or(LayoutError::PlacementExhausted)?;
                    occupancy.insert(positions[right]);
                    placed[left] = true;
                    placed[right] = true;
                    continue;
                }
                (None, Some(right_position)) => {
                    positions[left] = first_clear_near_anchor(right_position, -1.0, &occupancy)
                        .ok_or(LayoutError::PlacementExhausted)?;
                    occupancy.insert(positions[left]);
                    placed[left] = true;
                    placed[right] = true;
                    continue;
                }
                (None, None) => {
                    let y = original_positions[left].y;
                    let desired = Point::new(original_positions[left].x, y);
                    let (left_position, right_position) = first_clear_pair(desired, &occupancy)
                        .ok_or(LayoutError::PlacementExhausted)?;
                    positions[left] = left_position;
                    positions[right] = right_position;
                    occupancy.insert(left_position);
                    occupancy.insert(right_position);
                    placed[left] = true;
                    placed[right] = true;
                    continue;
                }
            }
        } else {
            first_clear_single(original_positions[node], &occupancy)
                .ok_or(LayoutError::PlacementExhausted)?
        };
        positions[node] = position;
        occupancy.insert(position);
        placed[node] = true;
    }
    Ok(())
}

fn first_clear_single(desired: Point, occupancy: &SpatialOccupancy) -> Option<Point> {
    for y in search_rows(desired.y, occupancy) {
        if let Some(position) = first_clear_on_line(desired.x, y, 1.0, occupancy) {
            return Some(position);
        }
        if let Some(position) = first_clear_on_line(desired.x - NODE_GAP, y, -1.0, occupancy) {
            return Some(position);
        }
    }
    None
}

fn first_clear_pair(desired: Point, occupancy: &SpatialOccupancy) -> Option<(Point, Point)> {
    for y in search_rows(desired.y, occupancy) {
        if let Some(pair) = first_clear_pair_on_line(desired.x, y, 1.0, occupancy) {
            return Some(pair);
        }
        if let Some(pair) = first_clear_pair_on_line(desired.x - NODE_GAP, y, -1.0, occupancy) {
            return Some(pair);
        }
    }
    None
}

fn first_clear_near_anchor(
    anchor: Point,
    preferred_direction: f64,
    occupancy: &SpatialOccupancy,
) -> Option<Point> {
    for y in search_rows(anchor.y, occupancy) {
        if let Some(position) = first_clear_on_line(
            anchor.x + preferred_direction * NODE_GAP,
            y,
            preferred_direction,
            occupancy,
        ) {
            return Some(position);
        }
        let alternate_direction = -preferred_direction;
        if let Some(position) = first_clear_on_line(
            anchor.x + alternate_direction * NODE_GAP,
            y,
            alternate_direction,
            occupancy,
        ) {
            return Some(position);
        }
    }
    None
}

fn first_clear_on_line(
    start_x: f64,
    y: f64,
    direction: f64,
    occupancy: &SpatialOccupancy,
) -> Option<Point> {
    let mut x = start_x;
    while position_in_bounds(Point::new(x, y)) {
        let candidate = Point::new(x, y);
        if candidate_is_clear(candidate, occupancy) {
            return Some(candidate);
        }
        x += direction * NODE_GAP;
    }
    None
}

fn first_clear_pair_on_line(
    start_left_x: f64,
    y: f64,
    direction: f64,
    occupancy: &SpatialOccupancy,
) -> Option<(Point, Point)> {
    let mut left_x = start_left_x;
    while position_in_bounds(Point::new(left_x, y)) {
        let left = Point::new(left_x, y);
        let right = Point::new(left_x + NODE_GAP, y);
        if candidate_is_clear(left, occupancy)
            && candidate_is_clear(right, occupancy)
            && (left.x - right.x).hypot(left.y - right.y) >= MIN_NODE_SEPARATION
        {
            return Some((left, right));
        }
        left_x += direction * NODE_GAP;
    }
    None
}

fn search_rows(desired_y: f64, occupancy: &SpatialOccupancy) -> Vec<f64> {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |y: f64| {
        if y.is_finite()
            && (-COORDINATE_LIMIT..=COORDINATE_LIMIT).contains(&y)
            && seen.insert(canonical_bits(y))
        {
            rows.push(y);
        }
    };
    push(desired_y);
    for attempt in 1..=PATCH_SHIFT_ATTEMPTS {
        let offset = attempt as f64 * ROW_GAP;
        push(desired_y + offset);
        push(desired_y - offset);
    }
    if let Some(min_y) = occupancy.min_y {
        push(min_y - ROW_GAP);
    }
    if let Some(max_y) = occupancy.max_y {
        push(max_y + ROW_GAP);
    }
    rows
}

fn candidate_is_clear(point: Point, occupancy: &SpatialOccupancy) -> bool {
    position_in_bounds(point) && occupancy.is_clear(point)
}

fn position_in_bounds(point: Point) -> bool {
    (-COORDINATE_LIMIT..=COORDINATE_LIMIT).contains(&point.x)
        && (-COORDINATE_LIMIT..=COORDINATE_LIMIT).contains(&point.y)
}

#[derive(Default)]
struct SpatialOccupancy {
    cells: HashMap<(i64, i64), Vec<Point>>,
    exact: HashSet<PointKey>,
    min_y: Option<f64>,
    max_y: Option<f64>,
}

impl SpatialOccupancy {
    fn insert(&mut self, point: Point) {
        self.exact.insert(PointKey::new(point));
        self.min_y = Some(self.min_y.map_or(point.y, |minimum| minimum.min(point.y)));
        self.max_y = Some(self.max_y.map_or(point.y, |maximum| maximum.max(point.y)));
        self.cells.entry(cell_key(point)).or_default().push(point);
    }

    fn is_clear(&self, point: Point) -> bool {
        if self.exact.contains(&PointKey::new(point)) {
            return false;
        }
        let (cell_x, cell_y) = cell_key(point);
        let minimum_squared = MIN_NODE_SEPARATION * MIN_NODE_SEPARATION;
        for offset_y in -1..=1 {
            for offset_x in -1..=1 {
                let Some(points) = self.cells.get(&(
                    cell_x.saturating_add(offset_x),
                    cell_y.saturating_add(offset_y),
                )) else {
                    continue;
                };
                for existing in points {
                    let dx = point.x - existing.x;
                    let dy = point.y - existing.y;
                    if dx * dx + dy * dy < minimum_squared {
                        return false;
                    }
                }
            }
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PointKey(u64, u64);

impl PointKey {
    fn new(point: Point) -> Self {
        Self(canonical_bits(point.x), canonical_bits(point.y))
    }
}

fn cell_key(point: Point) -> (i64, i64) {
    (
        (point.x / MIN_NODE_SEPARATION).floor() as i64,
        (point.y / MIN_NODE_SEPARATION).floor() as i64,
    )
}

fn canonical_bits(value: f64) -> u64 {
    if value == 0.0 {
        0
    } else {
        value.to_bits()
    }
}

fn collect_collisions(
    positions: &[Point],
    id_rank: &[usize],
    node_count: usize,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<LayoutCollision>, LayoutError> {
    let mut indices = (0..node_count).collect::<Vec<_>>();
    indices.sort_by(|&left, &right| {
        positions[left]
            .x
            .total_cmp(&positions[right].x)
            .then_with(|| positions[left].y.total_cmp(&positions[right].y))
            .then_with(|| id_rank[left].cmp(&id_rank[right]))
    });

    let mut collisions = Vec::new();
    let mut start = 0usize;
    while start < indices.len() {
        poll_cancel(cancel, start)?;
        let key = PointKey::new(positions[indices[start]]);
        let mut end = start + 1;
        while end < indices.len() && PointKey::new(positions[indices[end]]) == key {
            poll_cancel(cancel, end)?;
            end += 1;
        }
        if end - start > 1 {
            let mut node_indices = indices[start..end].to_vec();
            node_indices.sort_unstable_by_key(|&node| id_rank[node]);
            collisions.push(LayoutCollision {
                point: positions[indices[start]],
                node_indices,
            });
        }
        start = end;
    }
    Ok(collisions)
}

fn group_block_counts(
    snapshot: &Snapshot,
    connectivity: &Connectivity,
    mode: AnchorMode,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(usize, usize), LayoutError> {
    let (group_by_id, parents) = group_parents(snapshot);
    let roots = resolve_group_roots(&parents, cancel)?;
    let mut anchored_components = vec![false; connectivity.components];
    if mode == AnchorMode::Preserve {
        for (index, node) in snapshot.nodes.iter().enumerate() {
            if node.position.is_some() {
                anchored_components[connectivity.component_of[index]] = true;
            }
        }
    }

    let mut grouped = HashSet::new();
    let mut ungrouped = HashSet::new();
    for (position, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(cancel, position)?;
        let component = connectivity.component_of[position];
        if connectivity.isolated[position] || anchored_components[component] {
            continue;
        }
        if let Some(root) = node
            .group_id
            .as_deref()
            .and_then(|group_id| group_by_id.get(group_id).copied())
            .map(|group_index| roots[group_index])
        {
            grouped.insert((root, component));
        } else {
            ungrouped.insert(component);
        }
    }
    Ok((grouped.len(), ungrouped.len()))
}

struct EffectiveGraph {
    adjacency: Vec<Vec<usize>>,
    has_resolved_link: Vec<bool>,
}

impl EffectiveGraph {
    fn build(
        snapshot: &Snapshot,
        index: &NetworkIndex,
        id_rank: &[usize],
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, LayoutError> {
        let node_count = snapshot.nodes.len();
        let physical_only = !index.links_for_layer(Layer::Physical).is_empty();
        let mut adjacency = vec![Vec::new(); node_count];
        let mut has_resolved_link = vec![false; node_count];
        let mut seen = HashSet::new();
        for (position, edge) in index.link_edges.iter().enumerate() {
            poll_cancel(cancel, position)?;
            if physical_only && edge.layer != Layer::Physical {
                continue;
            }
            let source = edge.source_node as usize;
            let target = edge.target_node as usize;
            has_resolved_link[source] = true;
            has_resolved_link[target] = true;
            if source == target {
                continue;
            }
            let pair = if source < target {
                (source, target)
            } else {
                (target, source)
            };
            if seen.insert(pair) {
                adjacency[source].push(target);
                adjacency[target].push(source);
            }
        }
        for (position, neighbors) in adjacency.iter_mut().enumerate() {
            poll_cancel(cancel, position)?;
            neighbors.sort_unstable_by_key(|&neighbor| id_rank[neighbor]);
        }
        Ok(Self {
            adjacency,
            has_resolved_link,
        })
    }
}

struct Connectivity {
    components: usize,
    non_isolated_components: usize,
    isolated_nodes: usize,
    component_of: Vec<usize>,
    isolated: Vec<bool>,
}

impl Connectivity {
    fn build(
        node_count: usize,
        graph: &EffectiveGraph,
        node_order: &[usize],
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, LayoutError> {
        let mut visited = vec![false; node_count];
        let mut component_of = vec![usize::MAX; node_count];
        let mut isolated = vec![false; node_count];
        let mut components = 0usize;
        let mut non_isolated_components = 0usize;
        let mut isolated_nodes = 0usize;
        let mut progress = 0usize;
        for &start in node_order {
            poll_cancel(cancel, progress)?;
            progress += 1;
            if visited[start] {
                continue;
            }
            let component_index = components;
            components += 1;
            visited[start] = true;
            component_of[start] = component_index;
            let mut queue = VecDeque::from([start]);
            let mut members = 0usize;
            let mut has_link = graph.has_resolved_link[start];
            while let Some(node) = queue.pop_front() {
                poll_cancel(cancel, progress)?;
                progress += 1;
                members += 1;
                has_link |= graph.has_resolved_link[node];
                for &neighbor in &graph.adjacency[node] {
                    if !visited[neighbor] {
                        visited[neighbor] = true;
                        component_of[neighbor] = component_index;
                        queue.push_back(neighbor);
                    }
                }
            }
            let is_isolated = members == 1 && !has_link;
            if is_isolated {
                isolated[start] = true;
                isolated_nodes += 1;
            } else {
                non_isolated_components += 1;
            }
        }
        Ok(Self {
            components,
            non_isolated_components,
            isolated_nodes,
            component_of,
            isolated,
        })
    }
}

fn check_cancel(cancel: &(dyn Fn() -> bool + Sync)) -> Result<(), LayoutError> {
    if cancel() {
        Err(LayoutError::Cancelled)
    } else {
        Ok(())
    }
}

fn poll_cancel(cancel: &(dyn Fn() -> bool + Sync), progress: usize) -> Result<(), LayoutError> {
    if progress % CANCEL_POLL_INTERVAL == 0 {
        check_cancel(cancel)
    } else {
        Ok(())
    }
}
