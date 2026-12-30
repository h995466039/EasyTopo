use std::collections::HashMap;

use topo_core::datacom::{
    canonical_device_type, control_role_label, device_type_label, domain_label, link_kind_label,
    plane_label, protection_label, protocol_label, redundancy_mode_label, role_label, NodeFacts,
};
use topo_render::Scene;

use super::{inspector, layer_label_cn, status_text, tier_label};
use crate::analysis::{FocusTarget, NetworkSummary};
use crate::icons::Icon;

pub(super) const RESULT_LIMIT: usize = 240;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchKind {
    Node,
    Port,
    Link,
    Group,
}

impl SearchKind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Node => "网元",
            Self::Port => "端口",
            Self::Link => "链路",
            Self::Group => "分组",
        }
    }

    pub(super) fn icon(self) -> Icon {
        match self {
            Self::Node => Icon::Monitor,
            Self::Port => Icon::Cable,
            Self::Link => Icon::Link,
            Self::Group => Icon::ListTree,
        }
    }
}

#[derive(Clone)]
pub(super) struct SearchEntry {
    kind: SearchKind,
    id: String,
    normalized_id: String,
    compact_id: String,
    title: String,
    normalized_title: String,
    compact_title: String,
    aliases: Vec<String>,
    compact_aliases: Vec<String>,
    subtitle: String,
    target: FocusTarget,
    order: usize,
}

#[derive(Clone)]
pub(super) struct SearchHit {
    pub(super) kind: SearchKind,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) target: FocusTarget,
}

pub(super) struct SearchResults {
    pub(super) hits: Vec<SearchHit>,
    pub(super) truncated: bool,
}

pub(super) fn build_entries(scene: &Scene, summary: Option<&NetworkSummary>) -> Vec<SearchEntry> {
    let snapshot = scene.snapshot();
    let datacom = scene.datacom();
    let group_descendant_counts = summary
        .map(|summary| {
            summary
                .group_tree
                .iter()
                .map(|entry| (entry.id.as_str(), entry.descendant_nodes))
                .collect::<HashMap<_, _>>()
        })
        .unwrap_or_default();
    let group_names = snapshot
        .groups
        .iter()
        .map(|group| (group.id.as_str(), group.name.as_str()))
        .collect::<HashMap<_, _>>();
    let mut entries = Vec::new();

    for (position, node) in snapshot.nodes.iter().enumerate() {
        let order = entries.len();
        let mut aliases = vec![node.name.clone()];
        let facts = datacom.node(position as topo_core::NodeIndex);
        if let Some(facts) = facts {
            for role in facts.all_roles() {
                aliases.push(role.to_owned());
                aliases.push(role_label(role));
            }
            if let Some(device_type) = facts.device_type.as_deref() {
                aliases.push(device_type.to_owned());
                let device_label = device_type_label(device_type);
                aliases.push(device_label.clone());
                aliases.extend(
                    device_type_search_aliases(device_type)
                        .iter()
                        .map(|alias| (*alias).to_owned()),
                );
                if let Some(domain) = facts.domain.as_deref() {
                    let domain_label = domain_label(domain);
                    aliases.push(format!("{domain_label} {device_label}"));
                    aliases.push(format!("{domain_label}{device_label}"));
                    if let Some(noun) = device_type_noun(device_type) {
                        aliases.push(format!("{domain_label} {noun}"));
                        aliases.push(format!("{domain_label}{noun}"));
                    }
                }
                if let Some(noun) = device_type_noun(device_type) {
                    for role in facts.all_roles() {
                        let role = role_label(role);
                        aliases.push(format!("{role} {noun}"));
                        aliases.push(format!("{role}{noun}"));
                        aliases.push(format!("{noun} {role}"));
                        aliases.push(format!("{noun}{role}"));
                    }
                }
            }
            if let Some(placement) =
                datacom.resolve_level(position as topo_core::NodeIndex, node.tier)
            {
                aliases.push(placement.name.to_owned());
                aliases.push(placement.source.label().to_owned());
                if let Some(level_id) = placement.level_id {
                    aliases.push(level_id.to_owned());
                }
            }
            if let Some(domain) = facts.domain.as_deref() {
                aliases.push(domain.to_owned());
                aliases.push(domain_label(domain));
            }
            if let Some(site) = facts.site.as_deref() {
                aliases.push(site.to_owned());
            }
            if let Some(model) = facts.model.as_deref() {
                aliases.push(model.to_owned());
            }
            for membership in &facts.redundancy {
                let ambiguous = datacom
                    .redundancy_group(&membership.group_id, membership.scope.as_deref())
                    .is_some_and(|group| group.ambiguous);
                aliases.push(membership.group_id.clone());
                if let Some(scope) = membership.scope.as_deref() {
                    aliases.push(scope.to_owned());
                }
                if let Some(protocol) = membership.protocol.as_deref() {
                    aliases.push(protocol.to_owned());
                    aliases.push(protocol_label(protocol));
                }
                aliases.push(membership.mode.clone());
                aliases.push(redundancy_mode_label(&membership.mode));
                if let Some(state) = membership.state.as_deref() {
                    aliases.push(state.to_owned());
                    aliases.push(inspector::redundancy_state_value(
                        Some(state),
                        Some(membership.mode.as_str()),
                        ambiguous,
                    ));
                }
                if let Some(role) = membership.control_role.as_deref() {
                    aliases.push(role.to_owned());
                    aliases.push(control_role_label(role));
                }
            }
        }
        if let Some(group_id) = node.group_id.as_deref() {
            if let Some(group_name) = group_names.get(group_id) {
                aliases.push((*group_name).to_owned());
            }
        }
        entries.push(SearchEntry::new(
            SearchKind::Node,
            &node.id,
            node.name.clone(),
            aliases,
            node_search_subtitle(node, facts),
            FocusTarget::Node(node.id.clone()),
            order,
        ));
    }

    for port in snapshot.ports.iter() {
        let owner = scene
            .node_index(&port.node_id)
            .and_then(|index| snapshot.nodes.get(index as usize));
        let node_name = owner.map_or_else(|| "未分组网元".to_owned(), |node| node.name.clone());
        let mut aliases = vec![port.name.clone(), node_name.clone()];
        if let Some(facts) = scene
            .datacom()
            .port(scene.port_index(&port.id).unwrap_or(u32::MAX))
        {
            if let Some(description) = facts.description.as_deref() {
                aliases.push(description.to_owned());
            }
            if let Some(kind) = facts.kind.as_deref() {
                aliases.push(kind.to_owned());
                aliases.push(inspector::port_kind_label(kind));
            }
            if let Some(mode) = facts.mode.as_deref() {
                aliases.push(mode.to_owned());
                aliases.push(inspector::port_mode_label(mode));
            }
            if let Some(speed) = facts.speed_mbps {
                aliases.push(speed.to_string());
                aliases.push(format!("{speed} Mbps"));
                aliases.push(inspector::rate_label(speed));
            }
        }
        let order = entries.len();
        entries.push(SearchEntry::new(
            SearchKind::Port,
            &port.id,
            format!("{node_name} / {}", port.name),
            aliases,
            format!("端口 · {} · {}", status_text(port.status), port.id),
            FocusTarget::Port(port.id.clone()),
            order,
        ));
    }

    for (position, link) in snapshot.links.iter().enumerate() {
        let mut aliases = vec![link.name.clone()];
        if let Some(edge) = scene.network_index().link_edges.get(position) {
            for node_index in [edge.source_node, edge.target_node] {
                if let Some(node) = snapshot.nodes.get(node_index as usize) {
                    aliases.push(node.name.clone());
                }
            }
        }
        if let Some(facts) = scene.datacom().link(position as topo_core::LinkIndex) {
            if let Some(kind) = facts.kind.as_deref() {
                aliases.push(kind.to_owned());
                aliases.push(link_kind_label(kind));
            }
            if let Some(plane) = facts.plane.as_deref() {
                aliases.push(plane.to_owned());
                aliases.push(plane_label(plane));
            }
            if let Some(protocol) = facts.protocol.as_deref() {
                aliases.push(protocol.to_owned());
                aliases.push(protocol_label(protocol));
            }
            if let Some(protection) = facts.protection.as_deref() {
                aliases.push(protection.to_owned());
                aliases.push(protection_label(protection));
            }
            if let Some(bundle_id) = facts.bundle_id.as_deref() {
                aliases.push(bundle_id.to_owned());
            }
            if let Some(vlan_id) = facts.vlan_id {
                aliases.push(vlan_id.to_string());
                aliases.push(format!("VLAN {vlan_id}"));
                aliases.push(format!("VLAN{vlan_id}"));
            }
            if let Some(vni) = facts.vni {
                aliases.push(vni.to_string());
                aliases.push(format!("VNI {vni}"));
                aliases.push(format!("VNI{vni}"));
            }
            if let Some(vrf) = facts.vrf.as_deref() {
                aliases.push(vrf.to_owned());
            }
        }
        let order = entries.len();
        entries.push(SearchEntry::new(
            SearchKind::Link,
            &link.id,
            link.name.clone(),
            aliases,
            format!(
                "链路 · {} · {} · {}",
                layer_label_cn(link.layer),
                status_text(link.status),
                link.id
            ),
            FocusTarget::Link(link.id.clone()),
            order,
        ));
    }

    for group in snapshot.groups.iter() {
        let member_count = group_descendant_counts
            .get(group.id.as_str())
            .copied()
            .unwrap_or(0);
        let order = entries.len();
        entries.push(SearchEntry::new(
            SearchKind::Group,
            &group.id,
            group.name.clone(),
            vec![group.name.clone()],
            format!("分组 · {member_count} 个网元 · {}", group.id),
            FocusTarget::Group(group.id.clone()),
            order,
        ));
    }

    entries
}

pub(super) fn filter_entries(entries: &[SearchEntry], query: &str, limit: usize) -> SearchResults {
    let exact_query = query.trim();
    if exact_query.is_empty() {
        return SearchResults {
            hits: Vec::new(),
            truncated: false,
        };
    }
    let normalized_query = exact_query.to_lowercase();
    let compact_query = compact_search_text(exact_query);
    let mut ranked = entries
        .iter()
        .filter_map(|entry| {
            search_rank(entry, exact_query, &normalized_query, &compact_query)
                .map(|rank| (rank, entry))
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(rank, entry)| (*rank, entry.order));
    let truncated = ranked.len() > limit;
    let hits = ranked
        .into_iter()
        .take(limit)
        .map(|(_, entry)| SearchHit {
            kind: entry.kind,
            title: entry.title.clone(),
            subtitle: entry.subtitle.clone(),
            target: entry.target.clone(),
        })
        .collect();
    SearchResults { hits, truncated }
}

impl SearchEntry {
    fn new(
        kind: SearchKind,
        id: &str,
        title: String,
        aliases: Vec<String>,
        subtitle: String,
        target: FocusTarget,
        order: usize,
    ) -> Self {
        let mut normalized_aliases = Vec::new();
        for alias in &aliases {
            let normalized = alias.trim().to_lowercase();
            if !normalized.is_empty() && !normalized_aliases.contains(&normalized) {
                normalized_aliases.push(normalized);
            }
        }
        let compact_aliases = normalized_aliases
            .iter()
            .map(|alias| compact_search_text(alias))
            .filter(|alias| !alias.is_empty())
            .fold(Vec::new(), |mut unique, alias| {
                if !unique.contains(&alias) {
                    unique.push(alias);
                }
                unique
            });
        Self {
            kind,
            id: id.trim().to_owned(),
            normalized_id: id.trim().to_lowercase(),
            compact_id: compact_search_text(id),
            normalized_title: title.trim().to_lowercase(),
            compact_title: compact_search_text(&title),
            title,
            aliases: normalized_aliases,
            compact_aliases,
            subtitle,
            target,
            order,
        }
    }
}

fn search_rank(
    entry: &SearchEntry,
    exact_query: &str,
    normalized_query: &str,
    compact_query: &str,
) -> Option<u8> {
    if entry.id == exact_query {
        return Some(0);
    }
    let compact_matches = |value: &str| !compact_query.is_empty() && value == compact_query;
    if entry.normalized_id == normalized_query
        || entry.normalized_title == normalized_query
        || entry.aliases.iter().any(|alias| alias == normalized_query)
        || compact_matches(&entry.compact_id)
        || compact_matches(&entry.compact_title)
        || entry
            .compact_aliases
            .iter()
            .any(|alias| alias == compact_query)
    {
        return Some(1);
    }
    let compact_starts =
        |value: &str| !compact_query.is_empty() && value.starts_with(compact_query);
    if entry.normalized_id.starts_with(normalized_query)
        || entry.normalized_title.starts_with(normalized_query)
        || entry
            .aliases
            .iter()
            .any(|alias| alias.starts_with(normalized_query))
        || compact_starts(&entry.compact_id)
        || compact_starts(&entry.compact_title)
        || entry
            .compact_aliases
            .iter()
            .any(|alias| compact_starts(alias))
    {
        return Some(2);
    }
    let compact_contains = |value: &str| !compact_query.is_empty() && value.contains(compact_query);
    if entry.normalized_id.contains(normalized_query)
        || entry.normalized_title.contains(normalized_query)
        || entry
            .aliases
            .iter()
            .any(|alias| alias.contains(normalized_query))
        || compact_contains(&entry.compact_id)
        || compact_contains(&entry.compact_title)
        || entry
            .compact_aliases
            .iter()
            .any(|alias| compact_contains(alias))
    {
        return Some(3);
    }
    None
}

fn compact_search_text(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn node_search_subtitle(node: &topo_core::Node, facts: Option<&NodeFacts>) -> String {
    let descriptor = facts
        .and_then(semantic_node_label)
        .unwrap_or_else(|| tier_label(node.tier.as_str()).to_owned());
    format!("网元 · {descriptor} · {}", status_text(node.status))
}

fn semantic_node_label(facts: &NodeFacts) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(device_type) = facts.device_type.as_deref() {
        parts.push(device_type_label(device_type));
    }
    let mut roles = Vec::new();
    for role in facts.all_roles() {
        let label = role_label(role);
        if !roles.contains(&label) {
            roles.push(label);
        }
    }
    if !roles.is_empty() {
        parts.push(roles.join("、"));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn device_type_noun(device_type: &str) -> Option<&'static str> {
    match canonical_device_type(device_type) {
        Some("router" | "ar") => Some("路由器"),
        Some("s_switch" | "switch" | "ce_switch") => Some("交换机"),
        Some("firewall") => Some("防火墙"),
        Some("wlan") => Some("无线系统"),
        Some("ac") => Some("无线控制器"),
        Some("ap") => Some("无线接入点"),
        Some("server") => Some("服务器"),
        Some("cloud") => Some("云"),
        _ => None,
    }
}

fn device_type_search_aliases(device_type: &str) -> &'static [&'static str] {
    match canonical_device_type(device_type) {
        Some("s_switch") => &["S交换机", "S交换设备", "S设备", "交换机S"],
        Some("ce_switch") => &["CE数据中心交换机", "CE交换机", "数据中心交换机"],
        Some("firewall") => &["FW防火墙"],
        Some("ar") => &["AR路由器", "AR接入路由器"],
        Some("ac") => &["AC无线控制器"],
        Some("ap") => &["AP无线接入点"],
        Some("wlan") => &["WLAN无线系统"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::{build_entries, filter_entries};
    use crate::analysis::{FocusTarget, NetworkSummary};
    use serde_json::json;
    use std::path::PathBuf;
    use topo_core::{Limits, Point};
    use topo_render::Scene;

    fn fixture_scene(file: &str) -> Scene {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/sample")
            .join(file);
        crate::pipeline::load_pipeline(&path).unwrap().scene
    }

    fn scene_from_value(value: serde_json::Value) -> Scene {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        let positions = vec![Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        Scene::from_validated(&package, &positions, &|| false).unwrap()
    }

    #[test]
    fn aliases_cover_roles_sites_models_redundancy_and_vni() {
        let branch = fixture_scene("branch-ha.topo.json");
        let branch_summary = NetworkSummary::from_scene(&branch);
        let entries = build_entries(&branch, Some(&branch_summary));
        let site = filter_entries(&entries, "云栖分支", 240);
        assert!(site.hits.iter().any(|hit| hit.title == "安全 FW-01"));
        let model = filter_entries(&entries, "EasyFW-6000", 240);
        assert!(model.hits.iter().any(|hit| hit.title == "安全 FW-01"));
        let redundancy = filter_entries(&entries, "hrp-branch-fw", 240);
        assert!(redundancy.hits.iter().any(|hit| hit.title == "安全 FW-01"));

        let evpn = fixture_scene("evpn-fabric.topo.json");
        let evpn_summary = NetworkSummary::from_scene(&evpn);
        let entries = build_entries(&evpn, Some(&evpn_summary));
        let vni = filter_entries(&entries, "10010", 240);
        assert!(vni
            .hits
            .iter()
            .any(|hit| matches!(&hit.target, FocusTarget::Link(id) if id == "dc-overlay-vtep-a")));
    }

    #[test]
    fn exact_object_id_stays_ahead_of_alias_matches() {
        let scene = fixture_scene("operations.topo.json");
        let summary = NetworkSummary::from_scene(&scene);
        let entries = build_entries(&scene, Some(&summary));
        let results = filter_entries(&entries, "ag-01", 240);
        assert_eq!(
            results.hits.first().unwrap().target,
            FocusTarget::Node("ag-01".to_owned())
        );
    }

    #[test]
    fn exact_case_sensitive_id_outranks_earlier_casefolded_match() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "case-sensitive-id",
            "name": "Case-sensitive IDs",
            "nodes": [
                {"id": "a", "name": "lower", "layers": ["physical"]},
                {"id": "A", "name": "upper", "layers": ["physical"]}
            ],
            "ports": [],
            "links": []
        }));
        let entries = build_entries(&scene, None);

        let upper = filter_entries(&entries, "A", 20);
        assert_eq!(
            upper.hits.first().map(|hit| &hit.target),
            Some(&FocusTarget::Node("A".to_owned()))
        );
        assert!(upper
            .hits
            .iter()
            .any(|hit| hit.target == FocusTarget::Node("a".to_owned())));

        let lower = filter_entries(&entries, "a", 20);
        assert_eq!(
            lower.hits.first().map(|hit| &hit.target),
            Some(&FocusTarget::Node("a".to_owned()))
        );
    }

    #[test]
    fn semantic_subtitles_and_composite_aliases_use_normalized_facts() {
        let provider = fixture_scene("provider-wan.topo.json");
        let provider_summary = NetworkSummary::from_scene(&provider);
        let provider_entries = build_entries(&provider, Some(&provider_summary));

        let ce = filter_entries(&provider_entries, "CE", 240);
        let role_ce = ce
            .hits
            .iter()
            .find(|hit| hit.target == FocusTarget::Node("w03".to_owned()))
            .expect("standalone role CE must remain searchable");
        assert!(role_ce.subtitle.contains("路由器"));
        assert!(role_ce.subtitle.contains("CE"));
        assert!(!role_ce.subtitle.contains("未分层"));
        for query in ["核心网 路由器", "核心网路由器"] {
            assert!(filter_entries(&provider_entries, query, 240)
                .hits
                .iter()
                .any(|hit| hit.target == FocusTarget::Node("w05".to_owned())));
        }

        let evpn = fixture_scene("evpn-fabric.topo.json");
        let evpn_summary = NetworkSummary::from_scene(&evpn);
        let evpn_entries = build_entries(&evpn, Some(&evpn_summary));
        let ce_switch = filter_entries(&evpn_entries, "CE数据中心交换机", 240);
        let hit = ce_switch
            .hits
            .iter()
            .find(|hit| hit.target == FocusTarget::Node("e03".to_owned()))
            .expect("CE data-center switch composite must match");
        assert!(hit.subtitle.contains("CE 数据中心交换机"));
        assert!(hit.subtitle.contains("Spine"));

        for query in ["ethernet", "以太网", "trunk", "Trunk", "25 Gbps", "25Gbps"] {
            assert!(
                filter_entries(&evpn_entries, query, 240)
                    .hits
                    .iter()
                    .any(|hit| matches!(
                        &hit.target,
                        FocusTarget::Port(id) if id == "e02:eth0"
                    )),
                "port fact query did not match: {query}"
            );
        }
        for query in ["routed", "路由"] {
            assert!(
                filter_entries(&evpn_entries, query, 240)
                    .hits
                    .iter()
                    .any(|hit| matches!(
                        &hit.target,
                        FocusTarget::Port(id) if id == "e03:100ge1"
                    )),
                "port mode query did not match: {query}"
            );
        }

        let branch = fixture_scene("branch-ha.topo.json");
        let branch_summary = NetworkSummary::from_scene(&branch);
        let branch_entries = build_entries(&branch, Some(&branch_summary));
        for query in ["S交换机", "FW防火墙"] {
            assert!(!filter_entries(&branch_entries, query, 240).hits.is_empty());
        }
        for query in ["接入网 交换机", "接入网交换机"] {
            assert!(filter_entries(&branch_entries, query, 240)
                .hits
                .iter()
                .any(|hit| matches!(
                    &hit.target,
                    FocusTarget::Node(id) if id == "n06"
                )));
        }
    }

    #[test]
    fn active_active_and_ambiguous_states_never_match_primary_label() {
        let evpn = fixture_scene("evpn-fabric.topo.json");
        let evpn_summary = NetworkSummary::from_scene(&evpn);
        let evpn_entries = build_entries(&evpn, Some(&evpn_summary));
        let primary_matches = filter_entries(&evpn_entries, "主用", 240);
        assert!(primary_matches.hits.iter().all(|hit| !matches!(
            &hit.target,
            FocusTarget::Node(id) if id == "e05" || id == "e06"
        )));
        let active_matches = filter_entries(&evpn_entries, "活跃", 240);
        for id in ["e05", "e06"] {
            assert!(active_matches
                .hits
                .iter()
                .any(|hit| matches!(&hit.target, FocusTarget::Node(hit_id) if hit_id == id)));
        }
        assert!(filter_entries(&evpn_entries, "转发中/活跃", 240)
            .hits
            .is_empty());

        let ambiguous = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "ambiguous-search",
            "name": "Ambiguous search",
            "nodes": [
                {
                    "id": "n1",
                    "name": "N1",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "redundancy": [{
                                "group_id": "vrrp",
                                "scope": "VLAN 30",
                                "protocol": "VRRP",
                                "mode": "active_standby",
                                "state": "active"
                            }]
                        }
                    }
                },
                {
                    "id": "n2",
                    "name": "N2",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "redundancy": [{
                                "group_id": "vrrp",
                                "scope": "VLAN 30",
                                "protocol": "VRRP",
                                "mode": "active_standby",
                                "state": "active"
                            }]
                        }
                    }
                }
            ],
            "ports": [],
            "links": []
        }));
        let entries = build_entries(&ambiguous, None);
        assert!(filter_entries(&entries, "主用", 20).hits.is_empty());
        assert_eq!(filter_entries(&entries, "待核", 20).hits.len(), 2);
        assert_eq!(filter_entries(&entries, "active", 20).hits.len(), 2);
    }
}
