use std::collections::HashMap;

use topo_core::{
    datacom::{
        compare_roles, device_category, device_type_label, domain_label, link_kind_label,
        plane_label, protection_label, protocol_label, redundancy_mode_label, role_label,
        solution_label, topology_label, Datacom, DeviceCategory, LevelSource,
    },
    LayerMask, LinkIndex, NodeIndex, PortIndex,
};
use topo_render::Scene;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatacomNodeBucket {
    pub key: String,
    pub label: String,
    pub count: usize,
    pub nodes: Vec<NodeIndex>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatacomLevelBucket {
    pub order: u64,
    pub name: String,
    pub level_id: Option<String>,
    pub source: LevelSource,
    pub source_label: String,
    pub count: usize,
    pub nodes: Vec<NodeIndex>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatacomRedundancyBucket {
    pub group_id: String,
    pub scope: Option<String>,
    pub mode: Option<String>,
    pub mode_label: Option<String>,
    pub ambiguous: bool,
    pub count: usize,
    pub nodes: Vec<NodeIndex>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatacomPlaneBucket {
    pub plane: Option<String>,
    pub label: String,
    pub count: usize,
    pub layer_counts: [usize; 3],
    pub links: Vec<LinkIndex>,
}

impl DatacomPlaneBucket {
    #[must_use]
    pub fn count_for_layers(&self, layers: LayerMask) -> usize {
        layers
            .iter()
            .map(|layer| self.layer_counts[layer.slot()])
            .sum()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatacomLinkTermBucket {
    pub key: String,
    pub label: String,
    pub count: usize,
    pub links: Vec<LinkIndex>,
}

/// Cached, read-only view of declared `cn.easytopo.datacom` facts.
///
/// `solution`, `topology`, and `domain` are declarations only. The graph-based
/// [`super::NetworkSummary`] classification remains separate from this evidence
/// index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatacomSummary {
    pub has_data: bool,
    pub solution: Option<String>,
    pub solution_label: Option<String>,
    pub topology: Option<String>,
    pub topology_label: Option<String>,
    pub domain: Option<String>,
    pub domain_label: Option<String>,
    pub domains: Vec<DatacomNodeBucket>,
    pub device_types: Vec<DatacomNodeBucket>,
    pub roles: Vec<DatacomNodeBucket>,
    pub levels: Vec<DatacomLevelBucket>,
    pub unplaced_nodes: Vec<NodeIndex>,
    pub redundancy_groups: Vec<DatacomRedundancyBucket>,
    pub planes: Vec<DatacomPlaneBucket>,
    pub protocols: Vec<DatacomLinkTermBucket>,
    pub link_kinds: Vec<DatacomLinkTermBucket>,
    pub protections: Vec<DatacomLinkTermBucket>,
    pub issue_count: usize,
}

impl DatacomSummary {
    #[must_use]
    pub fn device_type(&self, code: &str) -> Option<&DatacomNodeBucket> {
        self.device_types.iter().find(|bucket| bucket.key == code)
    }

    #[must_use]
    pub fn role(&self, code: &str) -> Option<&DatacomNodeBucket> {
        self.roles.iter().find(|bucket| bucket.key == code)
    }

    #[must_use]
    pub fn plane(&self, code: &str) -> Option<&DatacomPlaneBucket> {
        self.planes
            .iter()
            .find(|bucket| bucket.plane.as_deref() == Some(code))
    }

    #[must_use]
    pub fn unspecified_plane(&self) -> Option<&DatacomPlaneBucket> {
        self.planes.iter().find(|bucket| bucket.plane.is_none())
    }

    #[must_use]
    pub fn protocol(&self, code: &str) -> Option<&DatacomLinkTermBucket> {
        self.protocols.iter().find(|bucket| bucket.key == code)
    }

    #[must_use]
    pub fn link_kind(&self, code: &str) -> Option<&DatacomLinkTermBucket> {
        self.link_kinds.iter().find(|bucket| bucket.key == code)
    }

    #[must_use]
    pub fn protection(&self, code: &str) -> Option<&DatacomLinkTermBucket> {
        self.protections.iter().find(|bucket| bucket.key == code)
    }

    #[must_use]
    pub fn redundancy_group(
        &self,
        group_id: &str,
        scope: Option<&str>,
    ) -> Option<&DatacomRedundancyBucket> {
        self.redundancy_groups
            .iter()
            .find(|group| group.group_id == group_id && group.scope.as_deref() == scope)
    }

    #[must_use]
    pub const fn semantic_issue_count(&self) -> usize {
        self.issue_count
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LevelKey {
    order: u64,
    name: String,
    level_id: Option<String>,
    source: LevelSource,
}

pub(crate) fn build_datacom_summary(scene: &Scene) -> DatacomSummary {
    let datacom = scene.datacom();
    if !datacom.has_data() || !has_recognized_facts(scene, datacom) {
        return DatacomSummary {
            issue_count: datacom.issue_count(),
            ..DatacomSummary::default()
        };
    }

    let snapshot = scene.snapshot();
    let mut summary = DatacomSummary {
        has_data: true,
        solution: datacom.solution.clone(),
        solution_label: datacom.solution.as_deref().map(solution_label),
        topology: datacom.topology.clone(),
        topology_label: datacom.topology.as_deref().map(topology_label),
        domain: datacom.domain.clone(),
        domain_label: datacom.domain.as_deref().map(domain_label),
        issue_count: datacom.issue_count(),
        ..DatacomSummary::default()
    };

    let mut device_types = HashMap::<String, Vec<NodeIndex>>::new();
    let mut roles = HashMap::<String, Vec<NodeIndex>>::new();
    let mut domains = HashMap::<String, Vec<NodeIndex>>::new();
    let mut levels = HashMap::<LevelKey, Vec<NodeIndex>>::new();
    let mut protocols = HashMap::<String, Vec<LinkIndex>>::new();
    let mut link_kinds = HashMap::<String, Vec<LinkIndex>>::new();
    let mut protections = HashMap::<String, Vec<LinkIndex>>::new();

    for (position, node) in snapshot.nodes.iter().enumerate() {
        let node_index = position as NodeIndex;
        if let Some(facts) = datacom.node(node_index) {
            if let Some(device_type) = facts.device_type.as_ref() {
                push_node(&mut device_types, device_type.clone(), node_index);
            }
            for role in facts.all_roles() {
                push_node(&mut roles, role.to_owned(), node_index);
            }
            if let Some(domain) = facts.domain.as_ref() {
                push_node(&mut domains, domain.clone(), node_index);
            }
        }

        let Some(placement) = datacom.resolve_level(node_index, node.tier) else {
            summary.unplaced_nodes.push(node_index);
            continue;
        };
        let key = LevelKey {
            order: placement.order,
            name: placement.name.to_owned(),
            level_id: placement.level_id.map(str::to_owned),
            source: placement.source,
        };
        levels.entry(key).or_default().push(node_index);
    }

    for link_position in 0..snapshot.links.len() {
        let link_index = link_position as LinkIndex;
        let Some(facts) = datacom.link(link_index) else {
            continue;
        };
        if let Some(protocol) = facts.protocol.as_ref() {
            push_link(&mut protocols, protocol.clone(), link_index);
        }
        if let Some(kind) = facts.kind.as_ref() {
            push_link(&mut link_kinds, kind.clone(), link_index);
        }
        if let Some(protection) = facts.protection.as_ref() {
            push_link(&mut protections, protection.clone(), link_index);
        }
    }

    summary.device_types = node_buckets(device_types, device_type_label, |left, right| {
        device_category_rank(device_category(left))
            .cmp(&device_category_rank(device_category(right)))
            .then_with(|| left.cmp(right))
    });
    summary.roles = node_buckets(roles, role_label, compare_roles);
    summary.domains = node_buckets(domains, domain_label, compare_domains);
    summary.levels = level_buckets(levels);
    summary.redundancy_groups = redundancy_buckets(datacom);
    summary.planes = plane_buckets(scene);
    summary.protocols = link_term_buckets(protocols, protocol_label, compare_protocols);
    summary.link_kinds = link_term_buckets(link_kinds, link_kind_label, compare_link_kinds);
    summary.protections = link_term_buckets(protections, protection_label, compare_protections);
    summary
}

fn push_node(map: &mut HashMap<String, Vec<NodeIndex>>, key: String, node: NodeIndex) {
    let nodes = map.entry(key).or_default();
    if nodes.last().copied() != Some(node) {
        nodes.push(node);
    }
}

fn push_link(map: &mut HashMap<String, Vec<LinkIndex>>, key: String, link: LinkIndex) {
    let links = map.entry(key).or_default();
    if links.last().copied() != Some(link) {
        links.push(link);
    }
}

fn node_buckets(
    map: HashMap<String, Vec<NodeIndex>>,
    label: impl Fn(&str) -> String,
    mut compare: impl FnMut(&str, &str) -> std::cmp::Ordering,
) -> Vec<DatacomNodeBucket> {
    let mut entries = map.into_iter().collect::<Vec<_>>();
    entries.sort_by(|(left, _), (right, _)| compare(left, right));
    entries
        .into_iter()
        .map(|(key, nodes)| DatacomNodeBucket {
            label: label(&key),
            count: nodes.len(),
            key,
            nodes,
        })
        .collect()
}

fn level_buckets(map: HashMap<LevelKey, Vec<NodeIndex>>) -> Vec<DatacomLevelBucket> {
    let mut entries = map.into_iter().collect::<Vec<_>>();
    entries.sort_by(|(left, _), (right, _)| {
        left.order
            .cmp(&right.order)
            .then_with(|| level_source_rank(left.source).cmp(&level_source_rank(right.source)))
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.level_id.cmp(&right.level_id))
    });
    entries
        .into_iter()
        .map(|(key, nodes)| DatacomLevelBucket {
            order: key.order,
            source_label: key.source.label().to_owned(),
            name: key.name,
            level_id: key.level_id,
            source: key.source,
            count: nodes.len(),
            nodes,
        })
        .collect()
}

fn link_term_buckets(
    map: HashMap<String, Vec<LinkIndex>>,
    label: impl Fn(&str) -> String,
    mut compare: impl FnMut(&str, &str) -> std::cmp::Ordering,
) -> Vec<DatacomLinkTermBucket> {
    let mut entries = map.into_iter().collect::<Vec<_>>();
    entries.sort_by(|(left, _), (right, _)| compare(left, right));
    entries
        .into_iter()
        .map(|(key, mut links)| {
            links.sort_unstable();
            links.dedup();
            DatacomLinkTermBucket {
                label: label(&key),
                count: links.len(),
                key,
                links,
            }
        })
        .collect()
}

fn redundancy_buckets(datacom: &Datacom) -> Vec<DatacomRedundancyBucket> {
    datacom
        .redundancy_groups()
        .iter()
        .map(|group| {
            let mut nodes = group.members.clone();
            nodes.sort_unstable();
            nodes.dedup();
            DatacomRedundancyBucket {
                group_id: group.group_id.clone(),
                scope: group.scope.clone(),
                mode: group.mode.clone(),
                mode_label: group.mode.as_deref().map(redundancy_mode_label),
                ambiguous: group.ambiguous,
                count: nodes.len(),
                nodes,
            }
        })
        .collect()
}

fn plane_buckets(scene: &Scene) -> Vec<DatacomPlaneBucket> {
    let datacom = scene.datacom();
    let mut map = HashMap::<String, Vec<LinkIndex>>::new();
    for link_index in 0..scene.snapshot().links.len() {
        let Some(plane) = datacom
            .link(link_index as LinkIndex)
            .and_then(|facts| facts.plane.clone())
        else {
            continue;
        };
        map.entry(plane).or_default().push(link_index as LinkIndex);
    }

    let mut entries = map.into_iter().collect::<Vec<_>>();
    entries.sort_by(|(left, _), (right, _)| {
        plane_rank(left)
            .cmp(&plane_rank(right))
            .then_with(|| left.cmp(right))
    });
    entries
        .into_iter()
        .map(|(plane, mut links)| {
            links.sort_unstable();
            links.dedup();
            let mut layer_counts = [0usize; 3];
            for &link in &links {
                layer_counts[scene.snapshot().links[link as usize].layer.slot()] += 1;
            }
            DatacomPlaneBucket {
                label: plane_label(&plane),
                count: links.len(),
                layer_counts,
                plane: Some(plane),
                links,
            }
        })
        .collect()
}

fn has_recognized_facts(scene: &Scene, datacom: &Datacom) -> bool {
    if datacom.solution.is_some()
        || datacom.topology.is_some()
        || datacom.domain.is_some()
        || !datacom.levels.is_empty()
        || !datacom.redundancy_groups().is_empty()
    {
        return true;
    }

    let snapshot = scene.snapshot();
    (0..snapshot.nodes.len()).any(|index| datacom.node(index as NodeIndex).is_some())
        || (0..snapshot.links.len()).any(|index| datacom.link(index as LinkIndex).is_some())
        || (0..snapshot.ports.len()).any(|index| datacom.port(index as PortIndex).is_some())
}

const fn level_source_rank(source: LevelSource) -> u8 {
    match source {
        LevelSource::Explicit => 0,
        LevelSource::CustomRoles => 1,
        LevelSource::SolutionRole => 2,
        LevelSource::TopologyRole => 3,
        LevelSource::BaseTier => 4,
    }
}

fn plane_rank(plane: &str) -> u8 {
    match plane {
        "underlay" => 0,
        "overlay" => 1,
        "data" => 2,
        "control" => 3,
        "management" => 4,
        _ => 5,
    }
}

fn compare_protocols(left: &str, right: &str) -> std::cmp::Ordering {
    protocol_rank(left)
        .unwrap_or(u8::MAX)
        .cmp(&protocol_rank(right).unwrap_or(u8::MAX))
        .then_with(|| left.cmp(right))
}

fn protocol_rank(protocol: &str) -> Option<u8> {
    match protocol {
        "ospf" => Some(0),
        "isis" => Some(1),
        "bgp" => Some(2),
        "evpn" => Some(3),
        "vxlan" => Some(4),
        "mpls" => Some(5),
        "ldp" => Some(6),
        "rsvp_te" => Some(7),
        "vrrp" => Some(8),
        "hsrp" => Some(9),
        "hrp" => Some(10),
        "mlag" => Some(11),
        "lacp" => Some(12),
        "bfd" => Some(13),
        "ipsec" => Some(14),
        "capwap" => Some(15),
        "stp" => Some(16),
        "rstp" => Some(17),
        "mstp" => Some(18),
        "vlan" => Some(19),
        "dhcp" => Some(20),
        "arp" => Some(21),
        "gre" => Some(22),
        _ => None,
    }
}

fn compare_link_kinds(left: &str, right: &str) -> std::cmp::Ordering {
    link_kind_rank(left)
        .cmp(&link_kind_rank(right))
        .then_with(|| left.cmp(right))
}

fn link_kind_rank(kind: &str) -> u8 {
    match kind {
        "mpls_lsp" => 5,
        "peer_link" => 32,
        "keepalive" => 33,
        "heartbeat" => 34,
        "stack" => 35,
        "member" => 36,
        "lag" => 37,
        "trunk" => 38,
        "access" => 39,
        "uplink" => 40,
        "downlink" => 41,
        "interconnect" => 42,
        "routed" => 43,
        "vpn" => 44,
        "tunnel" => 45,
        "wireless" => 46,
        "primary" => 47,
        "backup" => 48,
        "ecmp" => 49,
        _ => protocol_rank(kind).unwrap_or(u8::MAX),
    }
}

fn compare_protections(left: &str, right: &str) -> std::cmp::Ordering {
    protection_rank(left)
        .cmp(&protection_rank(right))
        .then_with(|| left.cmp(right))
}

fn protection_rank(protection: &str) -> u8 {
    match protection {
        "primary" => 0,
        "backup" => 1,
        "active_standby" => 2,
        "active_active" => 3,
        "ecmp" => 4,
        "none" => 5,
        _ => u8::MAX,
    }
}

fn compare_domains(left: &str, right: &str) -> std::cmp::Ordering {
    domain_rank(left)
        .cmp(&domain_rank(right))
        .then_with(|| left.cmp(right))
}

fn domain_rank(domain: &str) -> u8 {
    match domain {
        "core_network" => 0,
        "access_network" => 1,
        "backbone" => 2,
        "campus" => 3,
        "data_center" => 4,
        "wan" => 5,
        "wireless" => 6,
        _ => 7,
    }
}

const fn device_category_rank(category: DeviceCategory) -> u8 {
    match category {
        DeviceCategory::Routing => 0,
        DeviceCategory::Switching => 1,
        DeviceCategory::Security => 2,
        DeviceCategory::Wireless => 3,
        DeviceCategory::Compute => 4,
        DeviceCategory::Cloud => 5,
        DeviceCategory::Other => 6,
        DeviceCategory::Unknown => 7,
    }
}
