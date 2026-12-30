use topo_core::{LinkIndex, NodeIndex, Snapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IncidentPredecessor {
    pub node: NodeIndex,
    pub link: LinkIndex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IncidentHop {
    pub link: LinkIndex,
    pub from_node: NodeIndex,
    pub to_node: NodeIndex,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncidentNodePath {
    pub target: NodeIndex,
    pub hops: Vec<IncidentHop>,
}

pub(super) fn prefer_predecessor(
    snapshot: &Snapshot,
    candidate: IncidentPredecessor,
    current: Option<IncidentPredecessor>,
) -> bool {
    let Some(current) = current else {
        return true;
    };
    let candidate_link = snapshot
        .links
        .get(candidate.link as usize)
        .map_or("", |link| link.id.as_str());
    let current_link = snapshot
        .links
        .get(current.link as usize)
        .map_or("", |link| link.id.as_str());
    let candidate_node = snapshot
        .nodes
        .get(candidate.node as usize)
        .map_or("", |node| node.id.as_str());
    let current_node = snapshot
        .nodes
        .get(current.node as usize)
        .map_or("", |node| node.id.as_str());
    (candidate_link, candidate_node) < (current_link, current_node)
}

pub(super) fn reconstruct_node_path(
    target: NodeIndex,
    node_distances: &[Option<u8>],
    source_nodes: &[NodeIndex],
    predecessors: &[Option<IncidentPredecessor>],
) -> Option<IncidentNodePath> {
    let distance = node_distances.get(target as usize).copied().flatten()?;
    if distance == 0 {
        return source_nodes.contains(&target).then_some(IncidentNodePath {
            target,
            hops: Vec::new(),
        });
    }
    let mut remaining = distance;
    let mut current = target;
    let mut hops = Vec::with_capacity(usize::from(distance));
    while remaining > 0 {
        let predecessor = predecessors.get(current as usize).copied().flatten()?;
        if predecessor.node == current
            || node_distances
                .get(predecessor.node as usize)
                .copied()
                .flatten()
                != Some(remaining - 1)
        {
            return None;
        }
        hops.push(IncidentHop {
            link: predecessor.link,
            from_node: predecessor.node,
            to_node: current,
        });
        current = predecessor.node;
        remaining -= 1;
    }
    if !source_nodes.contains(&current) {
        return None;
    }
    hops.reverse();
    Some(IncidentNodePath { target, hops })
}
