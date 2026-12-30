use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::vocab::{
    canonical_control_role, canonical_device_type, canonical_domain, canonical_link_kind,
    canonical_plane, canonical_protection, canonical_protocol, canonical_redundancy_mode,
    canonical_redundancy_state, canonical_role, canonical_solution, canonical_topology,
    device_type_domain_hint,
};
use super::{
    Datacom, DatacomIssue, DatacomIssueKind, LevelFacts, LinkFacts, Membership, NodeFacts,
    PortFacts, RedundancyContext, RedundancyGroupFacts, DATACOM_EXTENSION, DATACOM_ISSUE_LIMIT,
    MAX_ISSUE_MESSAGE_BYTES, MAX_ISSUE_PATH_BYTES,
};
use crate::{LinkIndex, NodeIndex, PortIndex, Snapshot};

const ROOT_PATH: &str = "/extensions/cn.easytopo.datacom";

pub(super) fn build(
    snapshot: &Snapshot,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Option<Datacom>> {
    if !has_declaration(snapshot, cancel)? {
        return Some(None);
    }

    let mut builder = Builder::new(cancel);
    if let Some(extension) = snapshot.extensions.get(DATACOM_EXTENSION) {
        builder.parse_root(extension, ROOT_PATH)?;
    }

    for (position, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(position, cancel)?;
        let Some(extension) = node.extensions.get(DATACOM_EXTENSION) else {
            continue;
        };
        let path = entity_path("nodes", position);
        if let Some(parsed) = parse_node(
            extension,
            &path,
            &builder.level_index_by_id,
            &mut builder.issues,
            cancel,
        )? {
            let node_index = position as NodeIndex;
            builder.nodes.insert(node_index, parsed.facts);
            builder
                .membership_paths
                .insert(node_index, parsed.membership_paths);
        }
    }

    for (position, link) in snapshot.links.iter().enumerate() {
        poll_cancel(position, cancel)?;
        let Some(extension) = link.extensions.get(DATACOM_EXTENSION) else {
            continue;
        };
        let path = entity_path("links", position);
        if let Some(facts) = parse_link(extension, &path, &mut builder.issues, cancel)? {
            builder.links.insert(position as LinkIndex, facts);
        }
    }

    for (position, port) in snapshot.ports.iter().enumerate() {
        poll_cancel(position, cancel)?;
        let Some(extension) = port.extensions.get(DATACOM_EXTENSION) else {
            continue;
        };
        let path = entity_path("ports", position);
        if let Some(facts) = parse_port(extension, &path, &mut builder.issues, cancel)? {
            builder.ports.insert(position as PortIndex, facts);
        }
    }

    if cancel() {
        return None;
    }
    let (redundancy_groups, redundancy_index) = build_redundancy_groups(
        &builder.nodes,
        &builder.membership_paths,
        &mut builder.issues,
        cancel,
    )?;
    let (issues, issue_count) = builder.issues.finish();

    Some(Some(Datacom {
        solution: builder.solution,
        topology: builder.topology,
        domain: builder.domain,
        levels: builder.levels.into(),
        issues,
        issue_count,
        has_data: true,
        level_index_by_id: builder.level_index_by_id,
        level_matches: builder.level_matches,
        nodes: builder.nodes,
        links: builder.links,
        ports: builder.ports,
        redundancy_groups,
        redundancy_index,
    }))
}

fn has_declaration(snapshot: &Snapshot, cancel: &(dyn Fn() -> bool + Sync)) -> Option<bool> {
    if cancel() {
        return None;
    }
    if snapshot.extensions.contains_key(DATACOM_EXTENSION) {
        return Some(true);
    }
    for (position, node) in snapshot.nodes.iter().enumerate() {
        poll_cancel(position, cancel)?;
        if node.extensions.contains_key(DATACOM_EXTENSION) {
            return Some(true);
        }
    }
    for (position, link) in snapshot.links.iter().enumerate() {
        poll_cancel(position, cancel)?;
        if link.extensions.contains_key(DATACOM_EXTENSION) {
            return Some(true);
        }
    }
    for (position, port) in snapshot.ports.iter().enumerate() {
        poll_cancel(position, cancel)?;
        if port.extensions.contains_key(DATACOM_EXTENSION) {
            return Some(true);
        }
    }
    Some(false)
}

fn poll_cancel(position: usize, cancel: &(dyn Fn() -> bool + Sync)) -> Option<()> {
    if position % 256 == 0 && cancel() {
        None
    } else {
        Some(())
    }
}

struct Builder<'a> {
    cancel: &'a (dyn Fn() -> bool + Sync),
    issues: IssueSink,
    solution: Option<String>,
    topology: Option<String>,
    domain: Option<String>,
    levels: Vec<LevelFacts>,
    level_index_by_id: BTreeMap<String, usize>,
    level_matches: BTreeMap<String, usize>,
    nodes: BTreeMap<NodeIndex, NodeFacts>,
    membership_paths: BTreeMap<NodeIndex, Vec<String>>,
    links: BTreeMap<LinkIndex, LinkFacts>,
    ports: BTreeMap<PortIndex, PortFacts>,
}

impl<'a> Builder<'a> {
    fn new(cancel: &'a (dyn Fn() -> bool + Sync)) -> Self {
        Self {
            cancel,
            issues: IssueSink::default(),
            solution: None,
            topology: None,
            domain: None,
            levels: Vec::new(),
            level_index_by_id: BTreeMap::new(),
            level_matches: BTreeMap::new(),
            nodes: BTreeMap::new(),
            membership_paths: BTreeMap::new(),
            links: BTreeMap::new(),
            ports: BTreeMap::new(),
        }
    }

    fn parse_root(&mut self, extension: &Value, path: &str) -> Option<()> {
        let Some(object) = extension.as_object() else {
            self.issues.warn(
                DatacomIssueKind::InvalidExtension,
                path,
                "数据通信扩展应为 JSON 对象，已忽略",
            );
            return Some(());
        };
        if (self.cancel)() {
            return None;
        }
        self.solution = parse_mapped_field(
            object,
            "solution",
            path,
            &mut self.issues,
            canonical_solution,
        );
        self.topology = parse_mapped_field(
            object,
            "topology",
            path,
            &mut self.issues,
            canonical_topology,
        );
        self.domain =
            parse_mapped_field(object, "domain", path, &mut self.issues, canonical_domain);

        if let Some(value) = object.get("levels") {
            if let Some(values) = value.as_array() {
                for (position, value) in values.iter().enumerate() {
                    poll_cancel(position, self.cancel)?;
                    let Some(level) =
                        parse_level(value, path, position, &mut self.issues, self.cancel)?
                    else {
                        continue;
                    };
                    if let Some(&existing_index) = self.level_index_by_id.get(&level.id) {
                        let existing = &self.levels[existing_index];
                        let kind = if existing == &level {
                            DatacomIssueKind::DuplicateLevel
                        } else {
                            DatacomIssueKind::LevelConflict
                        };
                        let message = if existing == &level {
                            format!("自定义层级 id 重复，已保留首次定义（条目 {position}）")
                        } else {
                            format!(
                                "自定义层级 id 重复且名称、顺序或角色冲突，已保留首次定义（条目 {position}）"
                            )
                        };
                        self.issues
                            .warn(kind, &array_item_path(path, "levels", position), message);
                        continue;
                    }
                    let level_index = self.levels.len();
                    self.level_index_by_id.insert(level.id.clone(), level_index);
                    self.levels.push(level);
                }
                self.levels.sort_by_key(|level| level.order);
                self.level_index_by_id.clear();
                self.level_matches.clear();
                for (level_index, level) in self.levels.iter().enumerate() {
                    poll_cancel(level_index, self.cancel)?;
                    self.level_index_by_id.insert(level.id.clone(), level_index);
                    for (role_position, role) in level.roles.iter().enumerate() {
                        poll_cancel(role_position, self.cancel)?;
                        self.level_matches
                            .entry(role.clone())
                            .or_insert(level_index);
                    }
                }
            } else {
                self.issues.warn(
                    DatacomIssueKind::InvalidField,
                    &field_path(path, "levels"),
                    "字段 levels 应为数组，已忽略",
                );
            }
        }
        Some(())
    }
}

fn parse_level(
    value: &Value,
    base_path: &str,
    position: usize,
    issues: &mut IssueSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Option<LevelFacts>> {
    let item_path = array_item_path(base_path, "levels", position);
    let Some(object) = value.as_object() else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            &item_path,
            "层级条目应为 JSON 对象，已忽略",
        );
        return Some(None);
    };
    let Some(id) = required_text(object, "id", &item_path, issues) else {
        return Some(None);
    };
    let Some(name) = required_text(object, "name", &item_path, issues) else {
        return Some(None);
    };
    let Some(order) = required_u64(object, "order", &item_path, issues) else {
        return Some(None);
    };
    let roles = match object.get("roles") {
        Some(roles) => {
            parse_roles_with_cancel(roles, &field_path(&item_path, "roles"), issues, cancel)?
        }
        None => Vec::new(),
    };
    Some(Some(LevelFacts {
        id,
        name,
        order,
        roles,
    }))
}

struct ParsedNode {
    facts: NodeFacts,
    membership_paths: Vec<String>,
}

fn parse_node(
    extension: &Value,
    path: &str,
    level_ids: &BTreeMap<String, usize>,
    issues: &mut IssueSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Option<ParsedNode>> {
    let Some(object) = extension.as_object() else {
        issues.warn(
            DatacomIssueKind::InvalidExtension,
            path,
            "节点数据通信扩展应为 JSON 对象，已忽略",
        );
        return Some(None);
    };
    if cancel() {
        return None;
    }
    let raw_device_type = parse_text_field(object, "device_type", path, issues);
    let role = parse_mapped_field(object, "role", path, issues, canonical_role);
    let level = parse_text_field(object, "level", path, issues);
    if let Some(level_id) = level.as_deref() {
        if !level_ids.contains_key(level_id) {
            issues.warn(
                DatacomIssueKind::UnknownLevel,
                &field_path(path, "level"),
                "level 引用了未声明的自定义层级 id，已保留原值",
            );
        }
    }
    let domain =
        parse_mapped_field(object, "domain", path, issues, canonical_domain).or_else(|| {
            raw_device_type
                .as_deref()
                .and_then(device_type_domain_hint)
                .map(str::to_owned)
        });
    let device_type = raw_device_type
        .map(|device_type| canonical_device_type(&device_type).map_or(device_type, str::to_owned));
    let site = parse_text_field(object, "site", path, issues);
    let model = parse_text_field(object, "model", path, issues);

    let mut roles = match object.get("roles") {
        Some(value) => parse_roles_with_cancel(value, &field_path(path, "roles"), issues, cancel)?,
        None => Vec::new(),
    };
    if let Some(primary) = role.as_deref() {
        roles.retain(|role| role != primary);
    }
    let (redundancy, membership_paths) = match object.get("redundancy") {
        Some(value) => parse_redundancy(value, &field_path(path, "redundancy"), issues, cancel)?,
        None => (Vec::new(), Vec::new()),
    };

    let facts = NodeFacts {
        device_type,
        role,
        level,
        domain,
        site,
        model,
        roles,
        redundancy,
    };

    Some((!facts.is_empty()).then_some(ParsedNode {
        facts,
        membership_paths,
    }))
}

fn parse_link(
    extension: &Value,
    path: &str,
    issues: &mut IssueSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Option<LinkFacts>> {
    let Some(object) = extension.as_object() else {
        issues.warn(
            DatacomIssueKind::InvalidExtension,
            path,
            "链路数据通信扩展应为 JSON 对象，已忽略",
        );
        return Some(None);
    };
    if cancel() {
        return None;
    }
    let facts = LinkFacts {
        kind: parse_mapped_field(object, "kind", path, issues, canonical_link_kind),
        plane: parse_mapped_field(object, "plane", path, issues, canonical_plane),
        protocol: parse_mapped_field(object, "protocol", path, issues, canonical_protocol),
        protection: parse_mapped_field(object, "protection", path, issues, canonical_protection),
        bundle_id: parse_text_field(object, "bundle_id", path, issues),
        bandwidth_mbps: parse_nonnegative_f64(object, "bandwidth_mbps", path, issues),
        vlan_id: parse_ranged_u32_field(object, "vlan_id", path, issues, 1, 4_094),
        vni: parse_ranged_u32_field(object, "vni", path, issues, 0, 16_777_215),
        vrf: parse_text_field(object, "vrf", path, issues),
    };
    Some((!facts.is_empty()).then_some(facts))
}

fn parse_port(
    extension: &Value,
    path: &str,
    issues: &mut IssueSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Option<PortFacts>> {
    let Some(object) = extension.as_object() else {
        issues.warn(
            DatacomIssueKind::InvalidExtension,
            path,
            "端口数据通信扩展应为 JSON 对象，已忽略",
        );
        return Some(None);
    };
    if cancel() {
        return None;
    }
    let facts = PortFacts {
        kind: parse_text_field(object, "kind", path, issues),
        mode: parse_text_field(object, "mode", path, issues),
        speed_mbps: parse_nonnegative_f64(object, "speed_mbps", path, issues),
        description: parse_text_field(object, "description", path, issues),
    };
    Some((!facts.is_empty()).then_some(facts))
}

fn parse_mapped_field(
    object: &Map<String, Value>,
    key: &str,
    base_path: &str,
    issues: &mut IssueSink,
    mapper: fn(&str) -> Option<&'static str>,
) -> Option<String> {
    let raw = parse_text_field(object, key, base_path, issues)?;
    Some(mapper(&raw).map_or(raw, str::to_owned))
}

fn parse_text_field(
    object: &Map<String, Value>,
    key: &str,
    base_path: &str,
    issues: &mut IssueSink,
) -> Option<String> {
    let value = object.get(key)?;
    let path = field_path(base_path, key);
    parse_text_value(value, &path, key, issues)
}

fn required_text(
    object: &Map<String, Value>,
    key: &str,
    base_path: &str,
    issues: &mut IssueSink,
) -> Option<String> {
    match object.get(key) {
        Some(value) => parse_text_value(value, &field_path(base_path, key), key, issues),
        None => {
            issues.warn(
                DatacomIssueKind::InvalidField,
                &field_path(base_path, key),
                format!("缺少必填字符串字段 {key}，已忽略该条目"),
            );
            None
        }
    }
}

fn parse_text_value(
    value: &Value,
    path: &str,
    key: &str,
    issues: &mut IssueSink,
) -> Option<String> {
    let Some(text) = value.as_str() else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            path,
            format!("字段 {key} 应为字符串，已忽略"),
        );
        return None;
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        issues.warn(
            DatacomIssueKind::InvalidField,
            path,
            format!("字段 {key} 不应为空，已忽略"),
        );
        return None;
    }
    Some(trimmed.to_owned())
}

fn parse_roles_with_cancel(
    value: &Value,
    path: &str,
    issues: &mut IssueSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<String>> {
    let Some(values) = value.as_array() else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            path,
            "字段 roles 应为字符串数组，已忽略",
        );
        return Some(Vec::new());
    };
    let mut roles = Vec::with_capacity(values.len());
    let mut seen = BTreeSet::new();
    for (position, value) in values.iter().enumerate() {
        poll_cancel(position, cancel)?;
        let item_path = format!("{path}/{position}");
        let Some(role) = parse_text_value(value, &item_path, "roles", issues) else {
            continue;
        };
        let role = canonical_role(&role).map_or(role, str::to_owned);
        if seen.insert(role.clone()) {
            roles.push(role);
        }
    }
    Some(roles)
}

fn parse_nonnegative_f64(
    object: &Map<String, Value>,
    key: &str,
    base_path: &str,
    issues: &mut IssueSink,
) -> Option<f64> {
    let value = object.get(key)?;
    let path = field_path(base_path, key);
    let Some(number) = value.as_f64() else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            &path,
            format!("字段 {key} 应为数值，已忽略"),
        );
        return None;
    };
    if !number.is_finite() || number < 0.0 {
        issues.warn(
            DatacomIssueKind::InvalidField,
            &path,
            format!("字段 {key} 应为非负有限数值，已忽略"),
        );
        return None;
    }
    Some(number)
}

fn parse_ranged_u32_field(
    object: &Map<String, Value>,
    key: &str,
    base_path: &str,
    issues: &mut IssueSink,
    minimum: u32,
    maximum: u32,
) -> Option<u32> {
    let value = object.get(key)?;
    let path = field_path(base_path, key);
    let Some(number) = value.as_u64() else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            &path,
            format!("字段 {key} 应为非负整数，已忽略"),
        );
        return None;
    };
    if number < u64::from(minimum) || number > u64::from(maximum) {
        issues.warn(
            DatacomIssueKind::InvalidField,
            &path,
            format!("字段 {key} 应在 {minimum}..={maximum} 范围内，已忽略"),
        );
        return None;
    }
    u32::try_from(number).ok()
}

fn required_u64(
    object: &Map<String, Value>,
    key: &str,
    base_path: &str,
    issues: &mut IssueSink,
) -> Option<u64> {
    let path = field_path(base_path, key);
    let Some(value) = object.get(key) else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            &path,
            format!("缺少必填非负整数字段 {key}，已忽略该条目"),
        );
        return None;
    };
    let Some(number) = value.as_u64() else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            &path,
            format!("字段 {key} 应为非负整数，已忽略该条目"),
        );
        return None;
    };
    Some(number)
}

fn parse_redundancy(
    value: &Value,
    path: &str,
    issues: &mut IssueSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<(Vec<Membership>, Vec<String>)> {
    let mut memberships = Vec::new();
    let mut membership_paths = Vec::new();
    if value.as_object().is_some() {
        if let Some(membership) = parse_membership(value, path, issues) {
            memberships.push(membership);
            membership_paths.push(path.to_owned());
        }
        return Some((memberships, membership_paths));
    }
    let Some(values) = value.as_array() else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            path,
            "字段 redundancy 应为对象或对象数组，已忽略",
        );
        return Some((Vec::new(), Vec::new()));
    };
    let mut seen_memberships = BTreeSet::new();
    let mut seen_contexts = BTreeSet::new();
    for (position, value) in values.iter().enumerate() {
        poll_cancel(position, cancel)?;
        let item_path = format!("{path}/{position}");
        let Some(membership) = parse_membership(value, &item_path, issues) else {
            continue;
        };
        let context = (membership.group_id.clone(), membership.scope.clone());
        if !seen_contexts.insert(context) {
            if !seen_memberships.insert(membership.clone()) {
                issues.warn(
                    DatacomIssueKind::DuplicateMember,
                    &item_path,
                    "同一节点的冗余成员记录重复，已去重",
                );
                continue;
            }
            issues.warn(
                DatacomIssueKind::RedundancyConflict,
                &item_path,
                "同一节点在同一 group_id 与 scope 语境下存在冲突成员记录",
            );
        } else {
            seen_memberships.insert(membership.clone());
        }
        memberships.push(membership);
        membership_paths.push(item_path);
    }
    Some((memberships, membership_paths))
}

fn parse_membership(value: &Value, path: &str, issues: &mut IssueSink) -> Option<Membership> {
    let Some(object) = value.as_object() else {
        issues.warn(
            DatacomIssueKind::InvalidField,
            path,
            "冗余成员条目应为 JSON 对象，已忽略",
        );
        return None;
    };
    let group_id = required_text(object, "group_id", path, issues)?;
    let scope = parse_text_field(object, "scope", path, issues);
    let protocol = parse_mapped_field(object, "protocol", path, issues, canonical_protocol);
    let state = parse_mapped_field(object, "state", path, issues, canonical_redundancy_state);
    let control_role =
        parse_mapped_field(object, "control_role", path, issues, canonical_control_role);
    let mode = match object.get("mode") {
        Some(value) => {
            let mode_path = field_path(path, "mode");
            parse_text_value(value, &mode_path, "mode", issues).map_or_else(
                || "unknown".to_owned(),
                |mode| canonical_redundancy_mode(&mode).map_or(mode, str::to_owned),
            )
        }
        None => {
            issues.warn(
                DatacomIssueKind::InvalidField,
                &field_path(path, "mode"),
                "缺少有效冗余模式，已保留为 unknown",
            );
            "unknown".to_owned()
        }
    };
    Some(Membership {
        group_id,
        scope,
        protocol,
        mode,
        state,
        control_role,
    })
}

struct MemberRef<'a> {
    node: NodeIndex,
    membership: &'a Membership,
    path: Option<&'a str>,
}

fn build_redundancy_groups<'a>(
    nodes: &'a BTreeMap<NodeIndex, NodeFacts>,
    membership_paths: &'a BTreeMap<NodeIndex, Vec<String>>,
    issues: &mut IssueSink,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<(
    Vec<RedundancyGroupFacts>,
    BTreeMap<RedundancyContext, usize>,
)> {
    let mut grouped: BTreeMap<RedundancyContext, Vec<MemberRef<'_>>> = BTreeMap::new();
    let mut membership_position = 0_usize;
    for (position, (&node, facts)) in nodes.iter().enumerate() {
        poll_cancel(position, cancel)?;
        for (local_position, membership) in facts.redundancy.iter().enumerate() {
            poll_cancel(membership_position, cancel)?;
            membership_position += 1;
            let path = membership_paths
                .get(&node)
                .and_then(|paths| paths.get(local_position))
                .map(String::as_str);
            grouped
                .entry(RedundancyContext {
                    group_id: membership.group_id.clone(),
                    scope: membership.scope.clone(),
                })
                .or_default()
                .push(MemberRef {
                    node,
                    membership,
                    path,
                });
        }
    }

    let mut groups = Vec::with_capacity(grouped.len());
    let mut index = BTreeMap::new();
    for (position, (context, entries)) in grouped.into_iter().enumerate() {
        poll_cancel(position, cancel)?;
        let group_index = groups.len();
        let first_node = entries[0].node;
        let issue_path = redundancy_path(first_node);
        let mut members = Vec::new();
        let mut previous_node = None;
        let mut duplicate_member = false;
        let mut duplicate_path = None;
        let mut modes = BTreeSet::new();
        let mut mode_conflict_path = None;
        let mut known_modes = BTreeSet::new();
        let mut has_unknown_mode = false;
        let mut protocols = BTreeSet::new();
        let mut protocol_conflict_path = None;
        let mut active_count = 0_usize;
        let mut standby_count = 0_usize;
        let mut primary_count = 0_usize;
        let mut secondary_count = 0_usize;
        let mut first_active = None;
        let mut first_standby = None;
        let mut first_primary = None;
        let mut first_secondary = None;
        let mut mode_conflicts = false;
        let mut unrecognized_state = false;

        for (entry_position, entry) in entries.iter().enumerate() {
            poll_cancel(entry_position, cancel)?;
            let entry_path = entry.path.unwrap_or(&issue_path);
            if previous_node != Some(entry.node) {
                previous_node = Some(entry.node);
                members.push(entry.node);
            } else {
                duplicate_member = true;
                duplicate_path.get_or_insert_with(|| entry_path.to_owned());
            }

            let mode = canonical_redundancy_mode(&entry.membership.mode);
            if modes.insert(entry.membership.mode.clone()) && modes.len() > 1 {
                mode_conflict_path.get_or_insert_with(|| entry_path.to_owned());
            }
            match mode {
                Some(mode @ ("active_standby" | "active_active" | "cluster" | "stack")) => {
                    known_modes.insert(mode);
                }
                _ => has_unknown_mode = true,
            }
            if let Some(protocol) = entry.membership.protocol.as_deref() {
                if protocols.insert(protocol.to_owned()) && protocols.len() > 1 {
                    protocol_conflict_path.get_or_insert_with(|| entry_path.to_owned());
                }
            }
            let state = canonical_redundancy_state(entry.membership.state.as_deref().unwrap_or(""));
            let control_role =
                canonical_control_role(entry.membership.control_role.as_deref().unwrap_or(""));
            match state {
                Some("active") => {
                    active_count += 1;
                    first_active.get_or_insert(entry.node);
                }
                Some("standby") => {
                    standby_count += 1;
                    first_standby.get_or_insert(entry.node);
                }
                _ => {}
            }
            match control_role {
                Some("primary") => {
                    primary_count += 1;
                    first_primary.get_or_insert(entry.node);
                }
                Some("secondary") => {
                    secondary_count += 1;
                    first_secondary.get_or_insert(entry.node);
                }
                _ => {}
            }
            if mode == Some("active_standby")
                && ((state == Some("active") && control_role == Some("secondary"))
                    || (state == Some("standby") && control_role == Some("primary")))
            {
                mode_conflicts = true;
            }
            if mode == Some("active_active") && state == Some("standby") {
                mode_conflicts = true;
            }
            if mode.is_some_and(|mode| mode != "unknown")
                && ((entry.membership.state.is_some() && state.is_none())
                    || (entry.membership.control_role.is_some() && control_role.is_none()))
            {
                unrecognized_state = true;
            }
        }

        let mut ambiguous = duplicate_member || unrecognized_state;
        if duplicate_member {
            issues.warn(
                DatacomIssueKind::RedundancyConflict,
                duplicate_path.as_deref().unwrap_or(&issue_path),
                "同一 group_id 与 scope 语境中的同一成员出现多次，主备关系不明确",
            );
        }
        if known_modes.len() > 1 {
            ambiguous = true;
            issues.warn(
                DatacomIssueKind::RedundancyConflict,
                mode_conflict_path.as_deref().unwrap_or(&issue_path),
                "同一冗余语境声明了互相矛盾的主备或双活模式",
            );
        } else if !known_modes.is_empty() && has_unknown_mode {
            ambiguous = true;
            issues.warn(
                DatacomIssueKind::RedundancyConflict,
                mode_conflict_path.as_deref().unwrap_or(&issue_path),
                "同一冗余语境混用了已知模式与未知模式，无法确定主备关系",
            );
        } else if modes.len() > 1 {
            ambiguous = true;
            issues.warn(
                DatacomIssueKind::RedundancyConflict,
                mode_conflict_path.as_deref().unwrap_or(&issue_path),
                "同一冗余语境声明了不同的未知模式，无法确定主备关系",
            );
        }
        if protocols.len() > 1 {
            ambiguous = true;
            issues.warn(
                DatacomIssueKind::RedundancyConflict,
                protocol_conflict_path.as_deref().unwrap_or(&issue_path),
                "同一冗余语境声明了不同的冗余协议，无法确定主备关系",
            );
        }
        if active_count == 1 && primary_count == 1 && first_active != first_primary {
            mode_conflicts = true;
        }
        if standby_count == 1 && secondary_count == 1 && first_standby != first_secondary {
            mode_conflicts = true;
        }
        if mode_conflicts {
            ambiguous = true;
            issues.warn(
                DatacomIssueKind::RedundancyConflict,
                &issue_path,
                "同一成员的 mode、state 与 control_role 互相矛盾",
            );
        }

        if known_modes.contains("active_standby") {
            if active_count > 1 {
                ambiguous = true;
                issues.warn(
                    DatacomIssueKind::MultiplePrimary,
                    &issue_path,
                    "主备语境中声明了多个 active 成员，已标记为歧义",
                );
            }
            if primary_count > 1 {
                ambiguous = true;
                issues.warn(
                    DatacomIssueKind::MultiplePrimary,
                    &issue_path,
                    "主备语境中声明了多个 primary 控制角色，已标记为歧义",
                );
            }
            if active_count == 0 && primary_count == 0 {
                ambiguous = true;
                issues.warn(
                    DatacomIssueKind::RedundancyConflict,
                    &issue_path,
                    "主备语境未声明主成员状态，已标记为歧义",
                );
            }
        }
        if known_modes.contains("active_active") {
            if primary_count > 1 {
                ambiguous = true;
                issues.warn(
                    DatacomIssueKind::MultiplePrimary,
                    &issue_path,
                    "双活语境中声明了多个 primary 控制角色，已标记为歧义",
                );
            }
            if secondary_count > 1 {
                ambiguous = true;
                issues.warn(
                    DatacomIssueKind::RedundancyConflict,
                    &issue_path,
                    "双活语境中声明了多个 secondary 控制角色，已标记为歧义",
                );
            }
        }

        let resolved_mode = if modes.len() == 1 {
            modes.into_iter().next()
        } else {
            None
        };
        let group = RedundancyGroupFacts {
            group_id: context.group_id,
            scope: context.scope,
            members,
            mode: resolved_mode,
            ambiguous,
        };
        index.insert(
            RedundancyContext {
                group_id: group.group_id.clone(),
                scope: group.scope.clone(),
            },
            group_index,
        );
        groups.push(group);
    }
    Some((groups, index))
}

#[derive(Default)]
struct IssueSink {
    total: usize,
    details: Vec<DatacomIssue>,
}

impl IssueSink {
    fn warn(&mut self, kind: DatacomIssueKind, path: &str, message: impl AsRef<str>) {
        self.total = self.total.saturating_add(1);
        if self.details.len() >= DATACOM_ISSUE_LIMIT {
            return;
        }
        self.details.push(DatacomIssue {
            kind,
            path: bounded_text(path, MAX_ISSUE_PATH_BYTES),
            message: bounded_text(message.as_ref(), MAX_ISSUE_MESSAGE_BYTES),
        });
    }

    fn finish(self) -> (std::sync::Arc<[DatacomIssue]>, usize) {
        (self.details.into(), self.total)
    }
}

fn bounded_text(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut boundary = limit.saturating_sub('…'.len_utf8()).min(text.len());
    while boundary > 0 && !text.is_char_boundary(boundary) {
        boundary -= 1;
    }
    let mut output = String::with_capacity(boundary + '…'.len_utf8());
    output.push_str(&text[..boundary]);
    output.push('…');
    output
}

fn entity_path(entity: &str, position: usize) -> String {
    format!("/{entity}/{position}/extensions/{DATACOM_EXTENSION}")
}

fn redundancy_path(node: NodeIndex) -> String {
    format!("/nodes/{node}/extensions/{DATACOM_EXTENSION}/redundancy")
}

fn field_path(base: &str, key: &str) -> String {
    format!("{base}/{key}")
}

fn array_item_path(base: &str, key: &str, position: usize) -> String {
    format!("{base}/{key}/{position}")
}
