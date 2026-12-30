use topo_core::{LinkIndex, Snapshot};

pub(super) const MAX_SUPPORT_STEPS: usize = 2;

pub(super) fn has_basis(predecessors: &[Option<LinkIndex>], link: LinkIndex) -> bool {
    predecessors.get(link as usize).is_some_and(Option::is_some)
}

pub(super) fn support_seed_distance(
    support_depths: &[Option<u8>],
    predecessors: &[Option<LinkIndex>],
    link_distances: &[Option<u8>],
    link: LinkIndex,
) -> Option<u8> {
    let mut current = link;
    for _ in 0..=MAX_SUPPORT_STEPS {
        let depth = support_depths.get(current as usize).copied().flatten()?;
        if depth == 0 {
            return link_distances.get(current as usize).copied().flatten();
        }
        let predecessor = predecessors.get(current as usize).copied().flatten()?;
        if predecessor == current {
            return None;
        }
        let predecessor_depth = support_depths
            .get(predecessor as usize)
            .copied()
            .flatten()?;
        if predecessor_depth.checked_add(1) != Some(depth) {
            return None;
        }
        current = predecessor;
    }
    None
}

pub(super) fn prefer_predecessor(
    snapshot: &Snapshot,
    support_depths: &[Option<u8>],
    predecessors: &[Option<LinkIndex>],
    link_distances: &[Option<u8>],
    candidate: LinkIndex,
    carrier: LinkIndex,
) -> bool {
    if candidate == carrier {
        return false;
    }
    let Some(candidate_rank) = predecessor_rank(
        snapshot,
        support_depths,
        predecessors,
        link_distances,
        candidate,
    ) else {
        return false;
    };
    let Some(current) = predecessors.get(carrier as usize).copied().flatten() else {
        return true;
    };
    let Some(current_rank) = predecessor_rank(
        snapshot,
        support_depths,
        predecessors,
        link_distances,
        current,
    ) else {
        return true;
    };
    candidate_rank < current_rank
}

fn predecessor_rank<'a>(
    snapshot: &'a Snapshot,
    support_depths: &[Option<u8>],
    predecessors: &[Option<LinkIndex>],
    link_distances: &[Option<u8>],
    link: LinkIndex,
) -> Option<(u8, u8, &'a str, LinkIndex)> {
    let depth = support_depths.get(link as usize).copied().flatten()?;
    let seed_distance = support_seed_distance(support_depths, predecessors, link_distances, link)?;
    let id = snapshot
        .links
        .get(link as usize)
        .map_or("", |link| link.id.as_str());
    Some((depth, seed_distance, id, link))
}

pub(super) fn reconstruct_support_chain(
    support_depths: &[Option<u8>],
    predecessors: &[Option<LinkIndex>],
    target: LinkIndex,
) -> Option<Vec<LinkIndex>> {
    let target_depth = support_depths.get(target as usize).copied().flatten()?;
    let first = predecessors.get(target as usize).copied().flatten()?;
    if first == target {
        return None;
    }
    let first_depth = support_depths.get(first as usize).copied().flatten()?;
    if target_depth > 0 && first_depth.checked_add(1) != Some(target_depth) {
        return None;
    }
    if first_depth == 0 {
        return Some(vec![first, target]);
    }

    let second = predecessors.get(first as usize).copied().flatten()?;
    if second == target || second == first {
        return None;
    }
    let second_depth = support_depths.get(second as usize).copied().flatten()?;
    if second_depth != 0 || second_depth.checked_add(1) != Some(first_depth) {
        return None;
    }
    Some(vec![second, first, target])
}

#[cfg(test)]
mod tests {
    use super::{has_basis, reconstruct_support_chain, support_seed_distance, MAX_SUPPORT_STEPS};

    #[test]
    fn reconstructs_low_to_high_chains_and_requires_a_predecessor() {
        let depths = [Some(0), Some(1), Some(2)];
        let predecessors = [None, Some(0), Some(1)];
        assert!(has_basis(&predecessors, 2));
        assert!(!has_basis(&predecessors, 0));
        assert_eq!(
            reconstruct_support_chain(&depths, &predecessors, 2),
            Some(vec![0, 1, 2])
        );
        assert_eq!(
            reconstruct_support_chain(&depths, &predecessors, 1),
            Some(vec![0, 1])
        );
        assert_eq!(reconstruct_support_chain(&depths, &predecessors, 0), None);
        assert_eq!(
            support_seed_distance(&depths, &predecessors, &[Some(3), None, None], 2),
            Some(3)
        );
    }

    #[test]
    fn accepts_a_positive_chain_for_an_adjacent_carrier_at_depth_zero() {
        let depths = [Some(0), Some(0)];
        let predecessors = [None, Some(0)];
        assert_eq!(
            reconstruct_support_chain(&depths, &predecessors, 1),
            Some(vec![0, 1])
        );
    }

    #[test]
    fn rejects_dirty_indexes_cycles_inconsistent_depths_and_overlong_chains() {
        assert_eq!(reconstruct_support_chain(&[Some(0)], &[None], 4), None);
        assert_eq!(reconstruct_support_chain(&[Some(1)], &[Some(0)], 0), None);
        assert_eq!(
            reconstruct_support_chain(&[Some(0), Some(1)], &[None, Some(9)], 1),
            None
        );
        assert_eq!(
            reconstruct_support_chain(&[Some(0), Some(1), Some(1)], &[None, Some(2), Some(1)], 1),
            None
        );
        assert_eq!(
            reconstruct_support_chain(&[Some(0), Some(1), Some(2)], &[None, Some(0), Some(1)], 2)
                .map(|chain| chain.len()),
            Some(MAX_SUPPORT_STEPS + 1)
        );
        assert_eq!(
            reconstruct_support_chain(
                &[Some(0), Some(1), Some(2), Some(3)],
                &[None, Some(0), Some(1), Some(2)],
                3
            ),
            None
        );
        assert_eq!(
            reconstruct_support_chain(&[Some(0), Some(2)], &[None, Some(0)], 1),
            None
        );
    }
}
