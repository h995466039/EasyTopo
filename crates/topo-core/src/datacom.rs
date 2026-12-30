//! Optional networking-domain metadata extracted from
//! `extensions["cn.easytopo.datacom"]`.
//!
//! The extension is additive metadata. Malformed nested values never reject an
//! otherwise valid v1.0 package; they are skipped with bounded issues while the
//! original JSON value remains untouched in the snapshot.

mod parse;
mod vocab;

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

pub use vocab::{
    canonical_control_role, canonical_device_type, canonical_domain, canonical_link_kind,
    canonical_plane, canonical_protection, canonical_protocol, canonical_redundancy_mode,
    canonical_redundancy_state, canonical_role, canonical_solution, canonical_topology,
    compare_roles, control_role_label, device_category, device_type_label, domain_label,
    link_kind_label, plane_label, protection_label, protocol_label, redundancy_mode_label,
    redundancy_state_label, role_label, role_rank, solution_label, sort_roles, topology_label,
    DeviceCategory,
};
use vocab::{known_role_label, solution_role_order, topology_role_order};

use crate::{LinkIndex, NetworkIndex, NodeIndex, PortIndex, Snapshot, Tier};

/// Reverse-domain extension namespace used by this contract.
pub const DATACOM_EXTENSION: &str = "cn.easytopo.datacom";

/// Maximum number of detailed issues retained in [`Datacom::issues`].
///
/// [`Datacom::issue_count`] still reports the total count when more issues are
/// found.
pub const DATACOM_ISSUE_LIMIT: usize = 256;

pub(super) const MAX_ISSUE_PATH_BYTES: usize = 512;
pub(super) const MAX_ISSUE_MESSAGE_BYTES: usize = 512;

/// A declared custom hierarchy level, ordered from top to bottom by `order`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LevelFacts {
    pub id: String,
    pub name: String,
    pub order: u64,
    pub roles: Vec<String>,
}

/// One device's redundancy membership in a `(group_id, scope)` context.
///
/// A membership describes an instance or group. VRRP instances, for example,
/// must use distinct group IDs or scopes; the state never applies implicitly to
/// the entire chassis.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct Membership {
    pub group_id: String,
    pub scope: Option<String>,
    pub protocol: Option<String>,
    pub mode: String,
    pub state: Option<String>,
    pub control_role: Option<String>,
}

/// Device-domain facts declared in a node's `cn.easytopo.datacom` extension.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct NodeFacts {
    pub device_type: Option<String>,
    pub role: Option<String>,
    pub level: Option<String>,
    pub domain: Option<String>,
    pub site: Option<String>,
    pub model: Option<String>,
    /// Additional roles after alias canonicalization and de-duplication.
    pub roles: Vec<String>,
    pub redundancy: Vec<Membership>,
}

impl NodeFacts {
    /// Iterates the primary role first, then additional roles.
    pub fn all_roles(&self) -> impl Iterator<Item = &str> {
        self.role
            .iter()
            .map(String::as_str)
            .chain(self.roles.iter().map(String::as_str))
    }

    /// Returns whether this node declares any extracted datacom fact.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.device_type.is_none()
            && self.role.is_none()
            && self.level.is_none()
            && self.domain.is_none()
            && self.site.is_none()
            && self.model.is_none()
            && self.roles.is_empty()
            && self.redundancy.is_empty()
    }
}

/// Link-domain facts declared in a link's `cn.easytopo.datacom` extension.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct LinkFacts {
    pub kind: Option<String>,
    pub plane: Option<String>,
    pub protocol: Option<String>,
    pub protection: Option<String>,
    pub bundle_id: Option<String>,
    pub bandwidth_mbps: Option<f64>,
    pub vlan_id: Option<u32>,
    pub vni: Option<u32>,
    pub vrf: Option<String>,
}

impl LinkFacts {
    /// Returns whether the declaration identifies a control-only link.
    ///
    /// Heartbeat/keepalive kinds and control/management planes qualify. A
    /// `peer_link` is intentionally not classified as control-only.
    #[must_use]
    pub fn is_control_only(&self) -> bool {
        matches!(self.kind.as_deref(), Some("heartbeat" | "keepalive"))
            || matches!(self.plane.as_deref(), Some("control" | "management"))
    }

    /// Returns whether this link declares any extracted datacom fact.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kind.is_none()
            && self.plane.is_none()
            && self.protocol.is_none()
            && self.protection.is_none()
            && self.bundle_id.is_none()
            && self.bandwidth_mbps.is_none()
            && self.vlan_id.is_none()
            && self.vni.is_none()
            && self.vrf.is_none()
    }
}

/// Port-domain facts declared in a port's `cn.easytopo.datacom` extension.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct PortFacts {
    pub kind: Option<String>,
    pub mode: Option<String>,
    pub speed_mbps: Option<f64>,
    pub description: Option<String>,
}

impl PortFacts {
    /// Returns whether this port declares any extracted datacom fact.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kind.is_none()
            && self.mode.is_none()
            && self.speed_mbps.is_none()
            && self.description.is_none()
    }
}

/// Stable machine-readable categories for bounded datacom issues.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DatacomIssueKind {
    InvalidExtension,
    InvalidField,
    UnknownLevel,
    DuplicateLevel,
    LevelConflict,
    DuplicateMember,
    RedundancyConflict,
    MultiplePrimary,
}

/// A bounded, non-fatal warning about optional datacom metadata.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DatacomIssue {
    pub kind: DatacomIssueKind,
    pub path: String,
    pub message: String,
}

/// Source of a resolved top-to-bottom placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelSource {
    Explicit,
    CustomRoles,
    SolutionRole,
    TopologyRole,
    BaseTier,
}

impl LevelSource {
    /// Chinese display label for this placement source.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Explicit => "显式层级",
            Self::CustomRoles => "自定义角色层",
            Self::SolutionRole => "方案角色",
            Self::TopologyRole => "拓扑角色",
            Self::BaseTier => "基础层级",
        }
    }
}

/// Resolved placement for one node, borrowing names from [`Datacom`] or static labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LevelPlacement<'a> {
    pub order: u64,
    pub name: &'a str,
    pub level_id: Option<&'a str>,
    pub level_index: Option<usize>,
    pub source: LevelSource,
}

/// A resolved `(group_id, scope)` redundancy context and its unique members.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct RedundancyGroupFacts {
    pub group_id: String,
    pub scope: Option<String>,
    pub members: Vec<NodeIndex>,
    pub mode: Option<String>,
    pub ambiguous: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct RedundancyContext {
    pub group_id: String,
    pub scope: Option<String>,
}

/// Sparse, read-only networking semantics extracted from one validated snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct Datacom {
    pub solution: Option<String>,
    pub topology: Option<String>,
    pub domain: Option<String>,
    pub levels: Arc<[LevelFacts]>,
    pub issues: Arc<[DatacomIssue]>,
    pub issue_count: usize,
    has_data: bool,
    level_index_by_id: BTreeMap<String, usize>,
    level_matches: BTreeMap<String, usize>,
    nodes: BTreeMap<NodeIndex, NodeFacts>,
    links: BTreeMap<LinkIndex, LinkFacts>,
    ports: BTreeMap<PortIndex, PortFacts>,
    redundancy_groups: Vec<RedundancyGroupFacts>,
    redundancy_index: BTreeMap<RedundancyContext, usize>,
}

impl Default for Datacom {
    fn default() -> Self {
        Self {
            solution: None,
            topology: None,
            domain: None,
            levels: Arc::from([]),
            issues: Arc::from([]),
            issue_count: 0,
            has_data: false,
            level_index_by_id: BTreeMap::new(),
            level_matches: BTreeMap::new(),
            nodes: BTreeMap::new(),
            links: BTreeMap::new(),
            ports: BTreeMap::new(),
            redundancy_groups: Vec::new(),
            redundancy_index: BTreeMap::new(),
        }
    }
}

impl Datacom {
    /// Returns the sparse facts for a node, if it declared recognized fields.
    #[must_use]
    pub fn node(&self, index: NodeIndex) -> Option<&NodeFacts> {
        self.nodes.get(&index)
    }

    /// Returns the sparse facts for a link, if it declared recognized fields.
    #[must_use]
    pub fn link(&self, index: LinkIndex) -> Option<&LinkFacts> {
        self.links.get(&index)
    }

    /// Returns the sparse facts for a port, if it declared recognized fields.
    #[must_use]
    pub fn port(&self, index: PortIndex) -> Option<&PortFacts> {
        self.ports.get(&index)
    }

    /// Returns custom levels from top to bottom.
    ///
    /// Ties in `order` retain declaration order.
    #[must_use]
    pub fn levels(&self) -> &[LevelFacts] {
        &self.levels
    }

    /// Returns bounded issue details.
    #[must_use]
    pub fn issues(&self) -> &[DatacomIssue] {
        &self.issues
    }

    /// Returns the total issue count, including issues beyond the detail cap.
    #[must_use]
    pub const fn issue_count(&self) -> usize {
        self.issue_count
    }

    /// Returns whether any recognized datacom declaration was present.
    #[must_use]
    pub const fn has_data(&self) -> bool {
        self.has_data
    }

    /// Returns unique node indexes belonging to one exact redundancy context.
    #[must_use]
    pub fn redundancy_members(&self, group_id: &str, scope: Option<&str>) -> &[NodeIndex] {
        let context = RedundancyContext {
            group_id: group_id.trim().to_owned(),
            scope: scope.map(|value| value.trim().to_owned()),
        };
        self.redundancy_index
            .get(&context)
            .map(|&index| self.redundancy_groups[index].members.as_slice())
            .unwrap_or(&[])
    }

    /// Returns the resolved group facts for one exact redundancy context.
    #[must_use]
    pub fn redundancy_group(
        &self,
        group_id: &str,
        scope: Option<&str>,
    ) -> Option<&RedundancyGroupFacts> {
        let context = RedundancyContext {
            group_id: group_id.trim().to_owned(),
            scope: scope.map(|value| value.trim().to_owned()),
        };
        self.redundancy_index
            .get(&context)
            .map(|&index| &self.redundancy_groups[index])
    }

    /// Returns all resolved redundancy contexts in deterministic key order.
    #[must_use]
    pub fn redundancy_groups(&self) -> &[RedundancyGroupFacts] {
        &self.redundancy_groups
    }

    /// Resolves top-to-bottom placement using declared evidence only.
    ///
    /// Priority is explicit level, roles declared by custom levels, roles mapped
    /// by the declared solution or topology, then the snapshot's base [`Tier`].
    #[must_use]
    pub fn resolve_level<'a>(
        &'a self,
        node: NodeIndex,
        base_tier: Tier,
    ) -> Option<LevelPlacement<'a>> {
        let facts = self.node(node);

        if let Some(level_id) = facts.and_then(|value| value.level.as_deref()) {
            if let Some(&level_index) = self.level_index_by_id.get(level_id) {
                let level = &self.levels[level_index];
                return Some(LevelPlacement {
                    order: level.order,
                    name: &level.name,
                    level_id: Some(&level.id),
                    level_index: Some(level_index),
                    source: LevelSource::Explicit,
                });
            }
        }

        if let Some(facts) = facts {
            for role in facts.all_roles() {
                if let Some(&level_index) = self.level_matches.get(role) {
                    let level = &self.levels[level_index];
                    return Some(LevelPlacement {
                        order: level.order,
                        name: &level.name,
                        level_id: Some(&level.id),
                        level_index: Some(level_index),
                        source: LevelSource::CustomRoles,
                    });
                }
            }
        }

        if let Some(facts) = facts {
            if let Some(solution) = self.solution.as_deref() {
                for role in facts.all_roles() {
                    if let Some(order) = solution_role_order(solution, role) {
                        if let Some(name) = known_role_label(role) {
                            return Some(LevelPlacement {
                                order,
                                name,
                                level_id: None,
                                level_index: None,
                                source: LevelSource::SolutionRole,
                            });
                        }
                    }
                }
            }

            if let Some(topology) = self.topology.as_deref() {
                for role in facts.all_roles() {
                    if let Some(order) = topology_role_order(topology, role) {
                        if let Some(name) = known_role_label(role) {
                            return Some(LevelPlacement {
                                order,
                                name,
                                level_id: None,
                                level_index: None,
                                source: LevelSource::TopologyRole,
                            });
                        }
                    }
                }
            }
        }

        base_tier_placement(base_tier)
    }

    pub(crate) fn from_snapshot_cancellable(
        snapshot: &Snapshot,
        _index: &NetworkIndex,
        cancel: &(dyn Fn() -> bool + Sync),
    ) -> Option<Option<Self>> {
        parse::build(snapshot, cancel)
    }
}

pub(crate) fn empty_shared() -> Arc<Datacom> {
    static EMPTY: OnceLock<Arc<Datacom>> = OnceLock::new();
    Arc::clone(EMPTY.get_or_init(|| Arc::new(Datacom::default())))
}

fn base_tier_placement(base_tier: Tier) -> Option<LevelPlacement<'static>> {
    let (order, name) = match base_tier {
        Tier::Core => (0, "核心层"),
        Tier::Aggregation => (1, "汇聚层"),
        Tier::Access => (2, "接入层"),
        Tier::Unknown => return None,
    };
    Some(LevelPlacement {
        order,
        name,
        level_id: None,
        level_index: None,
        source: LevelSource::BaseTier,
    })
}
