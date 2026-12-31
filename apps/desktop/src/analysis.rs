use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use topo_core::{
    datacom::LevelSource, AdjacencyDirection, Direction, Layer, LayerMask, LinkIndex, NetworkIndex,
    NodeIndex, PortIndex, Snapshot, Status, Tier,
};
use topo_layout::LayoutOptions;
use topo_render::Scene;

mod datacom_summary;
mod incident_path;
mod incident_support;
#[cfg(test)]
mod plane_tests;

pub use datacom_summary::{
    DatacomLevelBucket, DatacomLinkTermBucket, DatacomNodeBucket, DatacomPlaneBucket,
    DatacomRedundancyBucket, DatacomSummary,
};
pub use incident_path::{IncidentHop, IncidentNodePath, IncidentPredecessor};

const ALL_LAYER_BITS: u8 = LayerMask::PHYSICAL_BIT | LayerMask::L2_BIT | LayerMask::L3_BIT;
const LOGICAL_LAYER_BITS: u8 = LayerMask::L2_BIT | LayerMask::L3_BIT;
const MAX_RELATION_ITEMS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewMode {
    Comprehensive,
    Physical,
    L2,
    L3,
    Logical,
    PhysicalL2,
    PhysicalL3,
}

impl ViewMode {
    pub const PRESETS: [Self; 5] = [
        Self::Comprehensive,
        Self::Physical,
        Self::L2,
        Self::L3,
        Self::Logical,
    ];
    pub const ALL: [Self; 7] = [
        Self::Comprehensive,
        Self::Physical,
        Self::L2,
        Self::L3,
        Self::Logical,
        Self::PhysicalL2,
        Self::PhysicalL3,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Comprehensive => "综合",
            Self::Physical => "物理",
            Self::L2 => "L2",
            Self::L3 => "L3",
            Self::Logical => "逻辑业务",
            Self::PhysicalL2 => "物理+L2",
            Self::PhysicalL3 => "物理+L3",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Comprehensive => "全部设备、端口和跨层链路",
            Self::Physical => "物理设备、成员链路与自环",
            Self::L2 => "VLAN、二层聚合与二层链路",
            Self::L3 => "路由、三层链路与方向",
            Self::Logical => "突出 forward 业务与 supports 承载关系",
            Self::PhysicalL2 => "物理与二层链路组合",
            Self::PhysicalL3 => "物理与三层链路组合",
        }
    }

    pub const fn layer_mask(self) -> LayerMask {
        LayerMask::from_bits(match self {
            Self::Comprehensive => ALL_LAYER_BITS,
            Self::Physical => LayerMask::PHYSICAL_BIT,
            Self::L2 => LayerMask::L2_BIT,
            Self::L3 => LayerMask::L3_BIT,
            Self::Logical => LOGICAL_LAYER_BITS,
            Self::PhysicalL2 => LayerMask::PHYSICAL_BIT | LayerMask::L2_BIT,
            Self::PhysicalL3 => LayerMask::PHYSICAL_BIT | LayerMask::L3_BIT,
        })
    }

    pub const fn from_layer_mask(layers: LayerMask) -> Option<Self> {
        match layers.bits() {
            ALL_LAYER_BITS => Some(Self::Comprehensive),
            LayerMask::PHYSICAL_BIT => Some(Self::Physical),
            LayerMask::L2_BIT => Some(Self::L2),
            LayerMask::L3_BIT => Some(Self::L3),
            LOGICAL_LAYER_BITS => Some(Self::Logical),
            bits if bits == LayerMask::PHYSICAL_BIT | LayerMask::L2_BIT => Some(Self::PhysicalL2),
            bits if bits == LayerMask::PHYSICAL_BIT | LayerMask::L3_BIT => Some(Self::PhysicalL3),
            _ => None,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Comprehensive => 0,
            Self::Physical => 1,
            Self::L2 => 2,
            Self::L3 => 3,
            Self::Logical => 4,
            Self::PhysicalL2 => 5,
            Self::PhysicalL3 => 6,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayoutMode {
    Auto,
    Hierarchical,
    Circular,
    Original,
}

impl LayoutMode {
    pub const ALL: [Self; 4] = [
        Self::Auto,
        Self::Hierarchical,
        Self::Circular,
        Self::Original,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::Hierarchical => "分层",
            Self::Circular => "环形",
            Self::Original => "原始坐标",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Auto => "按识别结果自动选择",
            Self::Hierarchical => "按层级与连通关系排布",
            Self::Circular => "按层级同心环排布",
            Self::Original => "优先保留源坐标",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NetworkKind {
    LayeredCampus,
    SpineLeaf,
    Ring,
    HubSpoke,
    Mesh,
    Chain,
    Mixed,
}

impl NetworkKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::LayeredCampus => "分层园区 / 汇聚",
            Self::SpineLeaf => "Spine-Leaf",
            Self::Ring => "环网",
            Self::HubSpoke => "Hub-Spoke",
            Self::Mesh => "Mesh",
            Self::Chain => "链型",
            Self::Mixed => "混合",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::LayeredCampus => "分层园区",
            Self::SpineLeaf => "Spine-Leaf",
            Self::Ring => "环网",
            Self::HubSpoke => "Hub-Spoke",
            Self::Mesh => "Mesh",
            Self::Chain => "链型",
            Self::Mixed => "混合",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

impl Confidence {
    pub const fn label(self) -> &'static str {
        match self {
            Self::High => "高",
            Self::Medium => "中",
            Self::Low => "低",
        }
    }
}

#[derive(Clone, Debug)]
pub struct NetworkClassification {
    pub kind: NetworkKind,
    pub confidence: Confidence,
    pub evidence: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct GroupTreeEntry {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub ancestors: Vec<String>,
    pub depth: usize,
    pub direct_nodes: usize,
    pub descendant_nodes: usize,
    pub child_count: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewCounts {
    pub nodes: usize,
    pub links: usize,
    pub forward_links: usize,
    pub supported_links: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnomalyRef {
    Node(NodeIndex),
    Link(LinkIndex),
    Port(PortIndex),
}

#[derive(Clone, Debug)]
pub struct NetworkSummary {
    pub classification: NetworkClassification,
    pub datacom: DatacomSummary,
    pub tier_counts: [usize; 4],
    pub view_counts: [ViewCounts; 7],
    pub group_tree: Vec<GroupTreeEntry>,
    pub down_nodes: usize,
    pub degraded_nodes: usize,
    pub down_links: usize,
    pub degraded_links: usize,
    pub down_ports: usize,
    pub degraded_ports: usize,
    pub unknown_objects: usize,
    pub anomalies: Vec<AnomalyRef>,
}

impl NetworkSummary {
    pub fn from_scene(scene: &Scene) -> Self {
        let snapshot = scene.snapshot();
        let classification = classify(scene);
        let datacom = datacom_summary::build_datacom_summary(scene);
        let mut tier_counts = [0usize; 4];
        let mut down_nodes = 0usize;
        let mut degraded_nodes = 0usize;
        let mut down_links = 0usize;
        let mut degraded_links = 0usize;
        let mut down_ports = 0usize;
        let mut degraded_ports = 0usize;
        let mut unknown_objects = 0usize;
        let mut anomalies = Vec::new();

        for (position, node) in snapshot.nodes.iter().enumerate() {
            tier_counts[tier_rank(node.tier)] += 1;
            match node.status {
                Status::Down => {
                    down_nodes += 1;
                    anomalies.push(AnomalyRef::Node(position as NodeIndex));
                }
                Status::Degraded => {
                    degraded_nodes += 1;
                    anomalies.push(AnomalyRef::Node(position as NodeIndex));
                }
                Status::Unknown => unknown_objects += 1,
                Status::Up => {}
            }
        }
        for (position, link) in snapshot.links.iter().enumerate() {
            match link.status {
                Status::Down => {
                    down_links += 1;
                    anomalies.push(AnomalyRef::Link(position as LinkIndex));
                }
                Status::Degraded => {
                    degraded_links += 1;
                    anomalies.push(AnomalyRef::Link(position as LinkIndex));
                }
                Status::Unknown => unknown_objects += 1,
                Status::Up => {}
            }
        }
        for (position, port) in snapshot.ports.iter().enumerate() {
            match port.status {
                Status::Down => {
                    down_ports += 1;
                    anomalies.push(AnomalyRef::Port(position as PortIndex));
                }
                Status::Degraded => {
                    degraded_ports += 1;
                    anomalies.push(AnomalyRef::Port(position as PortIndex));
                }
                Status::Unknown => unknown_objects += 1,
                Status::Up => {}
            }
        }

        let view_counts = std::array::from_fn(|index| count_view(scene, ViewMode::ALL[index]));
        Self {
            classification,
            datacom,
            tier_counts,
            view_counts,
            group_tree: build_group_tree(snapshot),
            down_nodes,
            degraded_nodes,
            down_links,
            degraded_links,
            down_ports,
            degraded_ports,
            unknown_objects,
            anomalies,
        }
    }

    pub fn counts_for(&self, view: ViewMode) -> ViewCounts {
        self.view_counts[view.index()]
    }
}

pub fn build_group_tree(snapshot: &Snapshot) -> Vec<GroupTreeEntry> {
    let mut group_indices = HashMap::with_capacity(snapshot.groups.len());
    for (index, group) in snapshot.groups.iter().enumerate() {
        group_indices.insert(group.id.as_str(), index);
    }

    let requested_parents = snapshot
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
    for (index, parent) in requested_parents.iter().copied().enumerate() {
        if let Some(parent) = parent.filter(|&parent| parent != index) {
            children[parent].push(index);
        }
    }

    let mut direct_nodes = vec![0usize; snapshot.groups.len()];
    for node in snapshot.nodes.iter() {
        if let Some(group_id) = node.group_id.as_deref() {
            if let Some(&index) = group_indices.get(group_id) {
                direct_nodes[index] += 1;
            }
        }
    }

    let mut traversal_parents = requested_parents.clone();
    let mut visited = vec![false; snapshot.groups.len()];
    let mut order = Vec::with_capacity(snapshot.groups.len());
    let mut depths = vec![0usize; snapshot.groups.len()];
    let mut ancestors = vec![Vec::new(); snapshot.groups.len()];
    let mut starts = requested_parents
        .iter()
        .enumerate()
        .filter_map(|(index, parent)| parent.is_none().then_some(index))
        .collect::<Vec<_>>();
    starts.extend(0..snapshot.groups.len());

    for start in starts {
        if visited[start] {
            continue;
        }
        let mut stack = vec![(start, None, 0usize)];
        while let Some((index, parent, depth)) = stack.pop() {
            if visited[index] {
                continue;
            }
            visited[index] = true;
            traversal_parents[index] = parent;
            depths[index] = depth;
            ancestors[index].clear();
            if let Some(parent_index) = parent {
                let mut inherited = Vec::with_capacity(ancestors[parent_index].len() + 1);
                inherited.push(snapshot.groups[parent_index].id.clone());
                inherited.extend(ancestors[parent_index].iter().cloned());
                ancestors[index] = inherited;
            }
            order.push(index);

            for &child in children[index].iter().rev() {
                if !visited[child] {
                    stack.push((child, Some(index), depth + 1));
                }
            }
        }
    }

    let mut child_counts = vec![0usize; snapshot.groups.len()];
    let mut descendant_nodes = direct_nodes.clone();
    for parent in traversal_parents.iter().flatten().copied() {
        child_counts[parent] += 1;
    }
    for &index in order.iter().rev() {
        if let Some(parent) = traversal_parents[index] {
            descendant_nodes[parent] += descendant_nodes[index];
        }
    }

    order
        .into_iter()
        .map(|index| {
            let group = &snapshot.groups[index];
            GroupTreeEntry {
                id: group.id.clone(),
                name: group.name.clone(),
                parent_id: group.parent_id.clone(),
                ancestors: std::mem::take(&mut ancestors[index]),
                depth: depths[index],
                direct_nodes: direct_nodes[index],
                descendant_nodes: descendant_nodes[index],
                child_count: child_counts[index],
            }
        })
        .collect()
}

fn count_view(scene: &Scene, view: ViewMode) -> ViewCounts {
    let snapshot = scene.snapshot();
    let index = scene.network_index();
    let mask = view.layer_mask();
    let mut counts = ViewCounts::default();

    if view == ViewMode::Comprehensive {
        counts.nodes = snapshot.nodes.len();
    } else {
        counts.nodes = snapshot
            .nodes
            .iter()
            .filter(|node| node.layers.bits() & mask.bits() != 0)
            .count();
    }

    for (link_index, link) in snapshot.links.iter().enumerate() {
        if !mask.contains(link.layer) {
            continue;
        }
        if view != ViewMode::Comprehensive {
            let Some(edge) = index.link_edges.get(link_index) else {
                continue;
            };
            let source_visible =
                snapshot.nodes[edge.source_node as usize].layers.bits() & mask.bits() != 0;
            let target_visible =
                snapshot.nodes[edge.target_node as usize].layers.bits() & mask.bits() != 0;
            if !source_visible || !target_visible {
                continue;
            }
        }
        counts.links += 1;
        if link.direction == Direction::Forward {
            counts.forward_links += 1;
        }
        if !link.supports.is_empty() {
            counts.supported_links += 1;
        }
    }
    counts
}

fn classify(scene: &Scene) -> NetworkClassification {
    classify_snapshot_cancellable(scene.snapshot(), scene.network_index(), &|| false)
        .expect("classification without cancellation cannot be cancelled")
}

pub(crate) fn classify_snapshot_cancellable(
    snapshot: &Snapshot,
    index: &NetworkIndex,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<NetworkClassification> {
    if cancel() {
        return None;
    }
    let node_count = snapshot.nodes.len();
    if node_count == 0 {
        return Some(classification_result(
            NetworkKind::Mixed,
            Confidence::Low,
            "没有可用于识别拓扑结构的节点",
            "请先打开包含节点和链路的 EasyTopo 信息包",
            "未进行网络类型推断",
        ));
    }

    let has_physical_links = !index.links_for_layer(Layer::Physical).is_empty();
    let source_label = if has_physical_links {
        "物理链路"
    } else {
        "可用链路"
    };
    let mut degrees = vec![0usize; node_count];
    let mut unique_edges = HashSet::new();
    let mut self_loops = 0usize;
    let mut parallel_edges = 0usize;
    let core = snapshot
        .nodes
        .iter()
        .filter(|node| node.tier == Tier::Core)
        .count();
    let aggregation = snapshot
        .nodes
        .iter()
        .filter(|node| node.tier == Tier::Aggregation)
        .count();
    let access = snapshot
        .nodes
        .iter()
        .filter(|node| node.tier == Tier::Access)
        .count();
    let unknown = snapshot
        .nodes
        .iter()
        .filter(|node| node.tier == Tier::Unknown)
        .count();
    let mut core_aggregation_edges = 0usize;
    let mut aggregation_access_edges = 0usize;
    let mut adjacent_tier_edges = 0usize;
    let mut access_lateral_edges = 0usize;
    for (link_index, link) in snapshot.links.iter().enumerate() {
        if link_index % 4_096 == 0 && cancel() {
            return None;
        }
        if has_physical_links && link.layer != Layer::Physical {
            continue;
        }
        let Some(edge) = index.link_edges.get(link_index) else {
            continue;
        };
        if edge.source_node == edge.target_node {
            self_loops += 1;
            continue;
        }
        let pair = if edge.source_node < edge.target_node {
            (edge.source_node, edge.target_node)
        } else {
            (edge.target_node, edge.source_node)
        };
        if !unique_edges.insert(pair) {
            parallel_edges += 1;
            continue;
        }
        degrees[edge.source_node as usize] += 1;
        degrees[edge.target_node as usize] += 1;
        let left_tier = snapshot.nodes[edge.source_node as usize].tier;
        let right_tier = snapshot.nodes[edge.target_node as usize].tier;
        let tiers = [left_tier, right_tier];
        if tiers.contains(&Tier::Core) && tiers.contains(&Tier::Aggregation) {
            core_aggregation_edges += 1;
        }
        if tiers.contains(&Tier::Aggregation) && tiers.contains(&Tier::Access) {
            aggregation_access_edges += 1;
        }
        if matches!(
            (tier_rank(left_tier), tier_rank(right_tier)),
            (0, 1) | (1, 0) | (1, 2) | (2, 1)
        ) {
            adjacent_tier_edges += 1;
        }
        if left_tier == Tier::Access && right_tier == Tier::Access {
            access_lateral_edges += 1;
        }
    }

    let edge_count = unique_edges.len();
    let mut visited = vec![false; node_count];
    let mut components = 0usize;
    let mut processed = 0usize;
    for start in 0..node_count {
        if visited[start] {
            continue;
        }
        components += 1;
        let mut queue = VecDeque::from([start]);
        visited[start] = true;
        while let Some(node) = queue.pop_front() {
            processed += 1;
            if processed % 4_096 == 0 && cancel() {
                return None;
            }
            for entry in index.adjacency_for_node(node as NodeIndex) {
                let neighbor = entry.neighbor as usize;
                if neighbor == node {
                    continue;
                }
                if has_physical_links
                    && snapshot.links[entry.link as usize].layer != Layer::Physical
                {
                    continue;
                }
                if !visited[neighbor] {
                    visited[neighbor] = true;
                    queue.push_back(neighbor);
                }
            }
        }
    }

    let cycle_rank = edge_count
        .saturating_add(components)
        .saturating_sub(node_count);
    let min_degree = degrees.iter().copied().min().unwrap_or(0);
    let max_degree = degrees.iter().copied().max().unwrap_or(0);
    let leaf_count = degrees.iter().filter(|&&degree| degree == 1).count();
    let density = if node_count > 1 {
        2.0 * edge_count as f64 / (node_count * (node_count - 1)) as f64
    } else {
        0.0
    };

    let adjacent_tier_ratio = if edge_count == 0 {
        0.0
    } else {
        adjacent_tier_edges as f64 / edge_count as f64
    };
    let access_nodes = snapshot
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| (node.tier == Tier::Access).then_some(index))
        .collect::<Vec<_>>();
    let access_leafish = access_nodes
        .iter()
        .filter(|&&index| degrees[index] <= 2)
        .count();
    let access_leafish_ratio = if access_nodes.is_empty() {
        0.0
    } else {
        access_leafish as f64 / access_nodes.len() as f64
    };

    let connected = components == 1;
    let is_ring = connected
        && node_count >= 4
        && edge_count == node_count
        && degrees.iter().all(|&degree| degree == 2);
    let is_chain = connected
        && ((node_count == 2 && edge_count == 1)
            || (node_count >= 3
                && edge_count == node_count - 1
                && leaf_count == 2
                && max_degree <= 2));
    let is_star = connected
        && node_count >= 4
        && edge_count == node_count - 1
        && max_degree == node_count - 1
        && leaf_count == node_count - 1;
    let is_mesh = connected
        && node_count >= 4
        && min_degree >= 2
        && cycle_rank >= 2
        && cycle_rank >= node_count.div_ceil(2)
        && 10 * edge_count >= 3 * node_count * (node_count - 1);
    let is_layered_campus = connected
        && core > 0
        && aggregation > 0
        && access > 0
        && core_aggregation_edges > 0
        && aggregation_access_edges > 0
        && adjacent_tier_ratio >= 0.70
        && access_leafish_ratio >= 0.75
        && access_lateral_edges == 0;
    let bipartition = if connected {
        match graph_bipartition(snapshot, index, has_physical_links, cancel) {
            Ok(bipartition) => bipartition,
            Err(()) => return None,
        }
    } else {
        None
    };
    let spine_leaf = bipartition.and_then(|sides| spine_leaf_evidence(snapshot, sides, &degrees));
    let ambiguous_triangle = connected
        && node_count == 3
        && edge_count == 3
        && degrees.iter().all(|&degree| degree == 2);

    let layer_evidence = if core + aggregation + access > 0 {
        format!(
            "{source_label}层级：核心 {core} / 汇聚 {aggregation} / 接入 {access}，相邻层级边占 {:.0}%",
            adjacent_tier_ratio * 100.0
        )
    } else {
        format!("{source_label}未标注核心/汇聚/接入层级，未知层级节点 {unknown} 个")
    };
    let graph_evidence = format!(
        "简化{source_label}图：{node_count} 节点 / {edge_count} 边，{components} 个连通分量，环秩 {cycle_rank}；忽略自环 {self_loops}、重复边 {parallel_edges}"
    );

    if !connected {
        return Some(classification_result(
            NetworkKind::Mixed,
            Confidence::Medium,
            layer_evidence,
            graph_evidence,
            format!("{components} 个连通分量未形成单一网络结构，按混合处理"),
        ));
    }
    if edge_count == 0 {
        return Some(classification_result(
            NetworkKind::Mixed,
            Confidence::Low,
            layer_evidence,
            graph_evidence,
            format!("缺少可用于识别的{source_label}连接，无法确认单一拓扑类型"),
        ));
    }
    if ambiguous_triangle {
        return Some(classification_result(
            NetworkKind::Mixed,
            Confidence::Low,
            layer_evidence,
            graph_evidence,
            "3 节点闭环同时符合环网与全互连特征，证据不足",
        ));
    }
    if is_ring {
        let confidence = if node_count >= 6 {
            Confidence::High
        } else {
            Confidence::Medium
        };
        return Some(classification_result(
            NetworkKind::Ring,
            confidence,
            layer_evidence,
            graph_evidence,
            format!("单连通闭环：全部 {node_count} 个节点度数均为 2"),
        ));
    }
    if is_star {
        let confidence = if node_count >= 6 {
            Confidence::High
        } else {
            Confidence::Medium
        };
        return Some(classification_result(
            NetworkKind::HubSpoke,
            confidence,
            layer_evidence,
            graph_evidence,
            format!("单中心星型：中心度数 {max_degree}，其余 {leaf_count} 个节点均为叶节点"),
        ));
    }
    if let Some(evidence) = spine_leaf {
        let confidence = if evidence.leaves >= 3 && evidence.spines >= 2 {
            Confidence::High
        } else {
            Confidence::Medium
        };
        return Some(classification_result(
            NetworkKind::SpineLeaf,
            confidence,
            layer_evidence,
            graph_evidence,
            format!(
                "二分双归属：{} 个骨干节点与 {} 个接入节点，无同侧边且接入最小度数 {}",
                evidence.spines, evidence.leaves, evidence.minimum_leaf_degree
            ),
        ));
    }
    if is_mesh {
        let confidence = if node_count >= 5 && density >= 0.75 {
            Confidence::High
        } else {
            Confidence::Medium
        };
        return Some(classification_result(
            NetworkKind::Mesh,
            confidence,
            layer_evidence,
            graph_evidence,
            format!(
                "高冗余网状：最小度 {min_degree}，环秩 {cycle_rank}，边密度 {:.0}%",
                density * 100.0
            ),
        ));
    }
    if is_layered_campus {
        let confidence = if node_count >= 6 && adjacent_tier_ratio >= 0.80 {
            Confidence::High
        } else {
            Confidence::Medium
        };
        return Some(classification_result(
            NetworkKind::LayeredCampus,
            confidence,
            layer_evidence,
            graph_evidence,
            format!(
                "核心至汇聚 {core_aggregation_edges} 条、汇聚至接入 {aggregation_access_edges} 条；接入侧叶性 {:.0}%",
                access_leafish_ratio * 100.0
            ),
        ));
    }
    if is_chain {
        let confidence = if node_count >= 3 {
            Confidence::Medium
        } else {
            Confidence::Low
        };
        return Some(classification_result(
            NetworkKind::Chain,
            confidence,
            layer_evidence,
            graph_evidence,
            format!("单连通路径：{node_count} 个节点 / {edge_count} 条边，端点 2 个且最大度为 2"),
        ));
    }

    Some(classification_result(
        NetworkKind::Mixed,
        Confidence::Low,
        layer_evidence,
        graph_evidence,
        format!("简化{source_label}图未命中唯一结构特征，保留为混合并避免强行归类"),
    ))
}

fn classification_result(
    kind: NetworkKind,
    confidence: Confidence,
    layer_evidence: impl Into<String>,
    graph_evidence: impl Into<String>,
    specific_evidence: impl Into<String>,
) -> NetworkClassification {
    NetworkClassification {
        kind,
        confidence,
        evidence: vec![
            layer_evidence.into(),
            graph_evidence.into(),
            specific_evidence.into(),
        ],
    }
}

fn graph_bipartition(
    snapshot: &Snapshot,
    index: &NetworkIndex,
    has_physical_links: bool,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<[Vec<NodeIndex>; 2]>, ()> {
    let node_count = snapshot.nodes.len();
    let mut colors = vec![None; node_count];
    let mut processed = 0usize;
    for start in 0..node_count {
        if colors[start].is_some() {
            continue;
        }
        colors[start] = Some(0usize);
        let mut queue = VecDeque::from([start as NodeIndex]);
        while let Some(node) = queue.pop_front() {
            processed += 1;
            if processed % 4_096 == 0 && cancel() {
                return Err(());
            }
            let node = node as usize;
            let color = colors[node].expect("queued nodes are colored");
            for entry in index.adjacency_for_node(node as NodeIndex) {
                let neighbor = entry.neighbor as usize;
                if neighbor == node {
                    continue;
                }
                if has_physical_links
                    && snapshot.links[entry.link as usize].layer != Layer::Physical
                {
                    continue;
                }
                let next = 1 - color;
                match colors[neighbor] {
                    Some(existing) if existing == color => return Ok(None),
                    Some(_) => {}
                    None => {
                        colors[neighbor] = Some(next);
                        queue.push_back(neighbor as NodeIndex);
                    }
                }
            }
        }
    }
    let mut sides = [Vec::new(), Vec::new()];
    for (index, color) in colors.into_iter().enumerate() {
        let Some(color) = color else {
            return Ok(None);
        };
        sides[color].push(index as NodeIndex);
    }
    if cancel() {
        return Err(());
    }
    Ok(Some(sides))
}

#[derive(Clone, Copy, Debug)]
struct SpineLeafEvidence {
    spines: usize,
    leaves: usize,
    minimum_leaf_degree: usize,
}

fn spine_leaf_evidence(
    snapshot: &Snapshot,
    sides: [Vec<NodeIndex>; 2],
    degrees: &[usize],
) -> Option<SpineLeafEvidence> {
    if sides[0].len() < 2 || sides[1].len() < 2 {
        return None;
    }

    let tier_orientation = [(0usize, 1usize), (1, 0)]
        .into_iter()
        .find(|&(spine, leaf)| {
            sides[spine].iter().all(|&index| {
                matches!(
                    snapshot.nodes[index as usize].tier,
                    Tier::Core | Tier::Aggregation
                )
            }) && sides[leaf]
                .iter()
                .all(|&index| snapshot.nodes[index as usize].tier == Tier::Access)
        });
    let average_degree = |side: usize| {
        sides[side]
            .iter()
            .map(|&index| degrees[index as usize] as f64)
            .sum::<f64>()
            / sides[side].len() as f64
    };
    let geometric_orientation = if average_degree(0) > average_degree(1) + f64::EPSILON {
        Some((0, 1))
    } else if average_degree(1) > average_degree(0) + f64::EPSILON {
        Some((1, 0))
    } else {
        None
    };
    let (spine, leaf) = tier_orientation.or(geometric_orientation)?;
    if sides[spine]
        .iter()
        .any(|&index| degrees[index as usize] < 2)
    {
        return None;
    }
    let minimum_leaf_degree = sides[leaf]
        .iter()
        .map(|&index| degrees[index as usize])
        .min()?;
    if minimum_leaf_degree < 2 {
        return None;
    }

    Some(SpineLeafEvidence {
        spines: sides[spine].len(),
        leaves: sides[leaf].len(),
        minimum_leaf_degree,
    })
}

fn tier_rank(tier: Tier) -> usize {
    match tier {
        Tier::Core => 0,
        Tier::Aggregation => 1,
        Tier::Access => 2,
        Tier::Unknown => 3,
    }
}

pub fn original_positions(
    snapshot: &Snapshot,
    fallback: &[topo_core::Point],
) -> Vec<topo_core::Point> {
    original_positions_cancellable(snapshot, fallback, &|| false)
        .expect("non-cancellable original layout cannot be cancelled")
}

const POSITION_CANCEL_POLL_INTERVAL: usize = 256;

fn position_work_cancelled(progress: usize, cancel: &(dyn Fn() -> bool + Sync)) -> bool {
    progress.is_multiple_of(POSITION_CANCEL_POLL_INTERVAL) && cancel()
}

pub(crate) fn original_positions_cancellable(
    snapshot: &Snapshot,
    fallback: &[topo_core::Point],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<topo_core::Point>> {
    let mut positions = Vec::with_capacity(snapshot.nodes.len());
    for (index, node) in snapshot.nodes.iter().enumerate() {
        if position_work_cancelled(index, cancel) {
            return None;
        }
        positions.push(node.position.unwrap_or_else(|| {
            fallback
                .get(index)
                .copied()
                .unwrap_or_else(|| topo_core::Point::new(0.0, 0.0))
        }));
    }
    if cancel() {
        return None;
    }
    Some(positions)
}

pub fn circular_positions(snapshot: &Snapshot) -> Vec<topo_core::Point> {
    circular_positions_cancellable(snapshot, &|| false)
        .expect("non-cancellable circular layout cannot be cancelled")
}

pub(crate) fn circular_positions_cancellable(
    snapshot: &Snapshot,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<topo_core::Point>> {
    let node_count = snapshot.nodes.len();
    let mut by_tier = [Vec::<usize>::new(), Vec::new(), Vec::new(), Vec::new()];
    for (index, node) in snapshot.nodes.iter().enumerate() {
        if position_work_cancelled(index, cancel) {
            return None;
        }
        by_tier[tier_rank(node.tier)].push(index);
    }
    if cancel() {
        return None;
    }
    if node_count == 0 {
        return Some(Vec::new());
    }
    for indexes in &mut by_tier {
        indexes.sort_by(|&left, &right| {
            let left_node = &snapshot.nodes[left];
            let right_node = &snapshot.nodes[right];
            left_node
                .group_id
                .cmp(&right_node.group_id)
                .then_with(|| left_node.id.cmp(&right_node.id))
        });
        if cancel() {
            return None;
        }
    }

    let known_groups = by_tier[..3].iter().map(Vec::len).sum::<usize>();
    if known_groups == 0 || known_groups * 5 < node_count * 4 {
        let mut order = Vec::with_capacity(node_count);
        for index in 0..node_count {
            if position_work_cancelled(index, cancel) {
                return None;
            }
            order.push(index);
        }
        order.sort_by(|&left, &right| {
            let left_node = &snapshot.nodes[left];
            let right_node = &snapshot.nodes[right];
            left_node
                .group_id
                .cmp(&right_node.group_id)
                .then_with(|| left_node.id.cmp(&right_node.id))
        });
        if cancel() {
            return None;
        }
        let spacing = if node_count <= 250 { 42.0 } else { 6.0 };
        let radius = if node_count == 1 {
            0.0
        } else {
            (node_count as f64 * spacing / std::f64::consts::TAU).max(220.0)
        };
        let mut positions = vec![topo_core::Point::new(0.0, 0.0); node_count];
        for (slot, index) in order.into_iter().enumerate() {
            if position_work_cancelled(slot, cancel) {
                return None;
            }
            positions[index] = ring_point(radius, slot, node_count);
        }
        if cancel() {
            return None;
        }
        return Some(positions);
    }

    let core_count = by_tier[0].len();
    let aggregation_count = by_tier[1].len();
    let access_count = by_tier[2].len();
    let unknown_count = by_tier[3].len();
    let core_radius = if core_count <= 1 {
        0.0
    } else {
        (core_count as f64 * 42.0 / std::f64::consts::TAU).max(220.0)
    };
    let aggregation_radius = core_radius
        + if aggregation_count == 0 {
            0.0
        } else {
            (aggregation_count as f64 * 20.0 / std::f64::consts::TAU).max(360.0)
        };
    let access_radius = aggregation_radius
        + if access_count == 0 {
            0.0
        } else {
            (access_count as f64 * 6.0 / std::f64::consts::TAU).max(520.0)
        };
    let unknown_radius = access_radius
        + if unknown_count == 0 {
            0.0
        } else {
            (unknown_count as f64 * 8.0 / std::f64::consts::TAU).max(620.0)
        };
    let radii = [
        core_radius,
        aggregation_radius.max(core_radius),
        access_radius.max(aggregation_radius),
        unknown_radius.max(access_radius),
    ];

    let mut positions = vec![topo_core::Point::new(0.0, 0.0); node_count];
    let mut placed = 0;
    for (group_index, indexes) in by_tier.iter().enumerate() {
        let radius = radii[group_index];
        for (slot, &node_index) in indexes.iter().enumerate() {
            if position_work_cancelled(placed, cancel) {
                return None;
            }
            placed += 1;
            positions[node_index] = if group_index == 0 && indexes.len() == 1 {
                topo_core::Point::new(0.0, 0.0)
            } else {
                ring_point(radius, slot, indexes.len())
            };
        }
    }
    if cancel() {
        return None;
    }
    Some(positions)
}

fn ring_point(radius: f64, slot: usize, count: usize) -> topo_core::Point {
    let angle =
        -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * slot as f64 / count.max(1) as f64;
    topo_core::Point::new(radius * angle.cos(), radius * angle.sin())
}

pub fn hierarchical_positions(
    snapshot: &Snapshot,
    fallback: &[topo_core::Point],
) -> Vec<topo_core::Point> {
    hierarchical_positions_cancellable(snapshot, fallback, &|| false)
        .expect("non-cancellable hierarchical layout cannot be cancelled")
}

pub(crate) fn hierarchical_positions_cancellable(
    snapshot: &Snapshot,
    fallback: &[topo_core::Point],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<topo_core::Point>> {
    let mut stripped = snapshot.clone();
    let mut nodes = Vec::with_capacity(snapshot.nodes.len());
    for (index, node) in snapshot.nodes.iter().enumerate() {
        if position_work_cancelled(index, cancel) {
            return None;
        }
        let mut node = node.clone();
        node.position = None;
        nodes.push(node);
    }
    if cancel() {
        return None;
    }
    stripped.nodes = nodes.into();
    match topo_layout::place(&stripped, &LayoutOptions::default(), cancel) {
        Ok(layout) => Some(layout.positions),
        Err(topo_layout::LayoutError::Cancelled) => None,
        Err(_) => Some(if fallback.len() == snapshot.nodes.len() {
            fallback.to_vec()
        } else {
            vec![topo_core::Point::new(0.0, 0.0); snapshot.nodes.len()]
        }),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncidentDirection {
    Both,
    Downstream,
    Upstream,
}

impl IncidentDirection {
    pub const ALL: [Self; 3] = [Self::Both, Self::Downstream, Self::Upstream];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Both => "双向",
            Self::Downstream => "下游",
            Self::Upstream => "上游",
        }
    }

    const fn allows(self, direction: AdjacencyDirection) -> bool {
        match self {
            Self::Both => true,
            Self::Downstream => matches!(
                direction,
                AdjacencyDirection::Both | AdjacencyDirection::Forward
            ),
            Self::Upstream => matches!(
                direction,
                AdjacencyDirection::Both | AdjacencyDirection::Reverse
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum IncidentSource {
    Node(String),
    Link(String),
}

impl IncidentSource {
    pub fn id(&self) -> &str {
        match self {
            Self::Node(id) | Self::Link(id) => id,
        }
    }
}

#[derive(Clone, Debug)]
pub struct IncidentAnalysis {
    pub source: IncidentSource,
    pub source_control_only: bool,
    pub radius: u8,
    pub direction: IncidentDirection,
    pub layers: LayerMask,
    pub source_nodes: Vec<NodeIndex>,
    pub node_distances: Vec<Option<u8>>,
    pub node_predecessors: Vec<Option<IncidentPredecessor>>,
    pub link_distances: Vec<Option<u8>>,
    pub affected_nodes: Vec<NodeIndex>,
    pub affected_links: Vec<LinkIndex>,
    pub neighborhood_links: Vec<LinkIndex>,
    pub support_links: Vec<LinkIndex>,
    pub support_depths: Vec<Option<u8>>,
    pub support_predecessors: Vec<Option<LinkIndex>>,
    pub support_only_nodes: Vec<NodeIndex>,
    pub support_only_groups: Vec<String>,
    pub affected_groups: Vec<String>,
    pub affected_business_links: Vec<LinkIndex>,
    pub boundary_nodes: Vec<NodeIndex>,
    pub upstream_dependencies: Vec<LinkIndex>,
    pub downstream_dependencies: Vec<LinkIndex>,
    pub bypass_candidates: Vec<LinkIndex>,
}

#[derive(Clone, Copy)]
enum IncidentSourcePolicy {
    LegacyExplicit,
    RequireVisible,
}

#[derive(Clone, Copy)]
enum ResolvedIncidentSource {
    Node(NodeIndex),
    Link(LinkIndex),
}

fn resolve_incident_source(
    scene: &Scene,
    source: &IncidentSource,
    layers: LayerMask,
    link_plane: Option<&str>,
    policy: IncidentSourcePolicy,
) -> Option<ResolvedIncidentSource> {
    let snapshot = scene.snapshot();
    let index = scene.network_index();
    match source {
        IncidentSource::Node(id) => {
            let node = index.node_index(id)?;
            snapshot.nodes.get(node as usize)?;
            if matches!(policy, IncidentSourcePolicy::RequireVisible)
                && !node_visible_in_layers(snapshot, node, layers)
            {
                return None;
            }
            Some(ResolvedIncidentSource::Node(node))
        }
        IncidentSource::Link(id) => {
            let link = index.link_index(id)?;
            index.link_edges.get(link as usize)?;
            if matches!(policy, IncidentSourcePolicy::RequireVisible)
                && !link_visible_in_layers(scene, link, layers, link_plane)
            {
                return None;
            }
            Some(ResolvedIncidentSource::Link(link))
        }
    }
}

impl IncidentAnalysis {
    pub fn compute(
        scene: &Scene,
        source: IncidentSource,
        radius: u8,
        direction: IncidentDirection,
        layers: LayerMask,
    ) -> Option<Self> {
        Self::compute_with_source_policy(
            scene,
            source,
            radius,
            direction,
            layers,
            None,
            IncidentSourcePolicy::LegacyExplicit,
        )
    }

    pub fn compute_filtered(
        scene: &Scene,
        source: IncidentSource,
        radius: u8,
        direction: IncidentDirection,
        layers: LayerMask,
        link_plane: Option<&str>,
    ) -> Option<Self> {
        Self::compute_with_source_policy(
            scene,
            source,
            radius,
            direction,
            layers,
            link_plane,
            IncidentSourcePolicy::RequireVisible,
        )
    }

    fn compute_with_source_policy(
        scene: &Scene,
        source: IncidentSource,
        radius: u8,
        direction: IncidentDirection,
        layers: LayerMask,
        link_plane: Option<&str>,
        source_policy: IncidentSourcePolicy,
    ) -> Option<Self> {
        let resolved_source =
            resolve_incident_source(scene, &source, layers, link_plane, source_policy)?;
        let snapshot = scene.snapshot();
        let index = scene.network_index();
        let radius = radius.clamp(1, 8);
        let node_count = snapshot.nodes.len();
        let link_count = snapshot.links.len();
        let control_only_links = scene.datacom().has_data().then(|| {
            (0..link_count)
                .map(|link| {
                    scene
                        .datacom()
                        .link(link as LinkIndex)
                        .is_some_and(|facts| facts.is_control_only())
                })
                .collect::<Vec<_>>()
        });
        let is_control_only = |link: LinkIndex| {
            control_only_links
                .as_ref()
                .is_some_and(|flags| flags[link as usize])
        };
        let mut node_distances = vec![None; node_count];
        let mut node_predecessors = vec![None; node_count];
        let mut link_distances = vec![None; link_count];
        let mut affected_link_flags = vec![false; link_count];
        let mut neighborhood_link_flags = vec![false; link_count];
        let mut support_link_flags = vec![false; link_count];
        let mut support_depths = vec![None; link_count];
        let mut support_predecessors = vec![None; link_count];
        let source_link = match resolved_source {
            ResolvedIncidentSource::Node(_) => None,
            ResolvedIncidentSource::Link(link) => Some(link),
        };
        let source_control_only = source_link.is_some_and(is_control_only);
        let mut queue = VecDeque::new();
        let mut source_nodes = Vec::new();

        match resolved_source {
            ResolvedIncidentSource::Node(node) => {
                node_distances[node as usize] = Some(0);
                source_nodes.push(node);
                queue.push_back(node);
            }
            ResolvedIncidentSource::Link(link) => {
                let edge = index.link_edges.get(link as usize)?;
                link_distances[link as usize] = Some(0);
                affected_link_flags[link as usize] = true;
                neighborhood_link_flags[link as usize] = true;
                support_depths[link as usize] = Some(0);
                for node in [edge.source_node, edge.target_node] {
                    source_nodes.push(node);
                    if node_distances[node as usize].is_none() {
                        node_distances[node as usize] = Some(0);
                        queue.push_back(node);
                    }
                }
            }
        }
        source_nodes.sort_unstable();
        source_nodes.dedup();

        if source_control_only {
            let affected_nodes = sorted_node_indexes_by_distance(snapshot, &node_distances);
            return Some(Self {
                source,
                source_control_only,
                radius,
                direction,
                layers,
                source_nodes,
                node_distances,
                node_predecessors,
                link_distances,
                affected_nodes,
                affected_links: source_link.into_iter().collect(),
                neighborhood_links: Vec::new(),
                support_links: Vec::new(),
                support_depths,
                support_predecessors,
                support_only_nodes: Vec::new(),
                support_only_groups: Vec::new(),
                affected_groups: Vec::new(),
                affected_business_links: Vec::new(),
                boundary_nodes: Vec::new(),
                upstream_dependencies: Vec::new(),
                downstream_dependencies: Vec::new(),
                bypass_candidates: Vec::new(),
            });
        }

        while let Some(node) = queue.pop_front() {
            let distance = node_distances[node as usize].unwrap_or(radius);
            if distance >= radius {
                continue;
            }
            for entry in index.adjacency_for_node(node) {
                if is_control_only(entry.link) {
                    continue;
                }
                if !link_visible_in_layers(scene, entry.link, layers, link_plane)
                    || !direction.allows(entry.direction)
                {
                    continue;
                }
                let next_distance = distance + 1;
                if next_distance > radius {
                    continue;
                }
                affected_link_flags[entry.link as usize] = true;
                neighborhood_link_flags[entry.link as usize] = true;
                record_distance(&mut link_distances[entry.link as usize], next_distance);
                let next_node = entry.neighbor as usize;
                let previous_distance = node_distances[next_node];
                if previous_distance.is_none_or(|existing| next_distance < existing) {
                    node_distances[next_node] = Some(next_distance);
                    node_predecessors[next_node] = Some(IncidentPredecessor {
                        node,
                        link: entry.link,
                    });
                    queue.push_back(entry.neighbor);
                } else if previous_distance == Some(next_distance) {
                    let candidate = IncidentPredecessor {
                        node,
                        link: entry.link,
                    };
                    if incident_path::prefer_predecessor(
                        snapshot,
                        candidate,
                        node_predecessors[next_node],
                    ) {
                        node_predecessors[next_node] = Some(candidate);
                    }
                }
            }
        }

        let mut support_queue = VecDeque::new();
        for (link_index, is_neighborhood) in neighborhood_link_flags.iter().copied().enumerate() {
            if is_neighborhood {
                support_depths[link_index] = Some(0);
                support_queue.push_back(link_index as LinkIndex);
            }
        }
        while let Some(link) = support_queue.pop_front() {
            let next_depth = support_depths[link as usize].unwrap_or(0).saturating_add(1);
            for &carrier in index.supported_by(link) {
                if is_control_only(carrier) {
                    continue;
                }
                affected_link_flags[carrier as usize] = true;
                support_link_flags[carrier as usize] = true;
                let depth_slot = &mut support_depths[carrier as usize];
                if depth_slot.is_none_or(|existing| next_depth < existing) {
                    *depth_slot = Some(next_depth);
                    support_queue.push_back(carrier);
                }
                if incident_support::prefer_predecessor(
                    snapshot,
                    &support_depths,
                    &support_predecessors,
                    &link_distances,
                    link,
                    carrier,
                ) {
                    support_predecessors[carrier as usize] = Some(link);
                }
            }
        }

        let mut support_base_distances = vec![None; link_count];
        let mut base_queue = BinaryHeap::new();
        for (link_index, is_neighborhood) in neighborhood_link_flags.iter().copied().enumerate() {
            if !is_neighborhood {
                continue;
            }
            let Some(distance) = link_distances[link_index] else {
                continue;
            };
            support_base_distances[link_index] = Some(distance);
            base_queue.push(std::cmp::Reverse((distance, link_index as LinkIndex)));
        }
        while let Some(std::cmp::Reverse((base_distance, link))) = base_queue.pop() {
            if support_base_distances[link as usize] != Some(base_distance) {
                continue;
            }
            for &carrier in index.supported_by(link) {
                if is_control_only(carrier) {
                    continue;
                }
                let base_slot = &mut support_base_distances[carrier as usize];
                if base_slot.is_none_or(|existing| base_distance < existing) {
                    *base_slot = Some(base_distance);
                    base_queue.push(std::cmp::Reverse((base_distance, carrier)));
                }
            }
        }
        for link_index in 0..link_count {
            if neighborhood_link_flags[link_index] {
                continue;
            }
            if let Some(base_distance) = support_base_distances[link_index] {
                link_distances[link_index] = Some(base_distance.max(1));
            }
        }

        let affected_nodes = sorted_node_indexes_by_distance(snapshot, &node_distances);

        let mut affected_links = affected_link_flags
            .iter()
            .enumerate()
            .filter_map(|(index, &affected)| affected.then_some(index as LinkIndex))
            .collect::<Vec<_>>();
        affected_links.sort_by(|&left, &right| {
            link_distances[left as usize]
                .unwrap_or(u8::MAX)
                .cmp(&link_distances[right as usize].unwrap_or(u8::MAX))
                .then_with(|| {
                    snapshot.links[left as usize]
                        .id
                        .cmp(&snapshot.links[right as usize].id)
                })
        });
        let mut neighborhood_links = neighborhood_link_flags
            .iter()
            .enumerate()
            .filter_map(|(index, &affected)| affected.then_some(index as LinkIndex))
            .collect::<Vec<_>>();
        sort_links_by_distance(snapshot, &link_distances, &mut neighborhood_links);
        let mut support_links = support_link_flags
            .iter()
            .enumerate()
            .filter_map(|(index, &affected)| affected.then_some(index as LinkIndex))
            .collect::<Vec<_>>();
        sort_links_by_distance(snapshot, &link_distances, &mut support_links);
        let affected_business_links = affected_links
            .iter()
            .copied()
            .filter(|&link| {
                snapshot.links[link as usize].layer != Layer::Physical && !is_control_only(link)
            })
            .collect::<Vec<_>>();
        let affected_groups = collect_affected_groups(snapshot, &affected_nodes);
        let support_only_nodes =
            collect_support_only_nodes(snapshot, index, &node_distances, &support_link_flags);
        let support_only_groups = collect_affected_groups(snapshot, &support_only_nodes);

        let mut boundary_nodes = Vec::new();
        for &node in &affected_nodes {
            let crosses_boundary = index.adjacency_for_node(node).iter().any(|entry| {
                !is_control_only(entry.link)
                    && link_visible_in_layers(scene, entry.link, layers, link_plane)
                    && direction.allows(entry.direction)
                    && node_distances[entry.neighbor as usize].is_none()
            });
            if crosses_boundary {
                boundary_nodes.push(node);
            }
        }

        let upstream_requested = direction != IncidentDirection::Downstream;
        let downstream_requested = direction != IncidentDirection::Upstream;
        let mut upstream_dependencies = Vec::new();
        let mut downstream_dependencies = Vec::new();
        for (link_index, edge) in index.link_edges.iter().enumerate() {
            let Some(link) = snapshot.links.get(link_index) else {
                continue;
            };
            if is_control_only(link_index as LinkIndex)
                || !link_visible_in_layers(scene, link_index as LinkIndex, layers, link_plane)
            {
                continue;
            }
            let source_inside = node_distances[edge.source_node as usize].is_some();
            let target_inside = node_distances[edge.target_node as usize].is_some();
            if source_inside == target_inside {
                continue;
            }
            match link.direction {
                Direction::Both => {
                    if upstream_requested {
                        upstream_dependencies.push(link_index as LinkIndex);
                    }
                    if downstream_requested {
                        downstream_dependencies.push(link_index as LinkIndex);
                    }
                }
                Direction::Forward if !source_inside && target_inside => {
                    if upstream_requested {
                        upstream_dependencies.push(link_index as LinkIndex);
                    }
                }
                Direction::Forward => {
                    if downstream_requested {
                        downstream_dependencies.push(link_index as LinkIndex);
                    }
                }
            }
        }
        upstream_dependencies.sort_by(|&left, &right| {
            snapshot.links[left as usize]
                .id
                .cmp(&snapshot.links[right as usize].id)
        });
        downstream_dependencies.sort_by(|&left, &right| {
            snapshot.links[left as usize]
                .id
                .cmp(&snapshot.links[right as usize].id)
        });

        let bypass_candidates = Vec::new();

        Some(Self {
            source,
            source_control_only,
            radius,
            direction,
            layers,
            source_nodes,
            node_distances,
            node_predecessors,
            link_distances,
            affected_nodes,
            affected_links,
            neighborhood_links,
            support_links,
            support_depths,
            support_predecessors,
            support_only_nodes,
            support_only_groups,
            affected_groups,
            affected_business_links,
            boundary_nodes,
            upstream_dependencies,
            downstream_dependencies,
            bypass_candidates,
        })
    }

    pub fn node_path(&self, node: NodeIndex) -> Option<IncidentNodePath> {
        incident_path::reconstruct_node_path(
            node,
            &self.node_distances,
            &self.source_nodes,
            &self.node_predecessors,
        )
    }

    pub fn has_support_basis(&self, link: LinkIndex) -> bool {
        incident_support::has_basis(&self.support_predecessors, link)
    }

    pub fn support_chain(&self, target: LinkIndex) -> Option<Vec<LinkIndex>> {
        incident_support::reconstruct_support_chain(
            &self.support_depths,
            &self.support_predecessors,
            target,
        )
    }
}

fn record_distance(slot: &mut Option<u8>, distance: u8) {
    if slot.is_none_or(|existing| distance < existing) {
        *slot = Some(distance);
    }
}

fn sorted_node_indexes_by_distance(
    snapshot: &Snapshot,
    node_distances: &[Option<u8>],
) -> Vec<NodeIndex> {
    let mut nodes = node_distances
        .iter()
        .enumerate()
        .filter_map(|(index, distance)| distance.map(|distance| (index as NodeIndex, distance)))
        .collect::<Vec<_>>();
    nodes.sort_by(|left, right| {
        left.1.cmp(&right.1).then_with(|| {
            snapshot.nodes[left.0 as usize]
                .id
                .cmp(&snapshot.nodes[right.0 as usize].id)
        })
    });
    nodes
        .into_iter()
        .map(|(index, _)| index)
        .collect::<Vec<_>>()
}

fn sort_links_by_distance(
    snapshot: &Snapshot,
    link_distances: &[Option<u8>],
    links: &mut [LinkIndex],
) {
    links.sort_by(|&left, &right| {
        link_distances[left as usize]
            .unwrap_or(u8::MAX)
            .cmp(&link_distances[right as usize].unwrap_or(u8::MAX))
            .then_with(|| {
                snapshot.links[left as usize]
                    .id
                    .cmp(&snapshot.links[right as usize].id)
            })
    });
}

fn collect_support_only_nodes(
    snapshot: &Snapshot,
    index: &NetworkIndex,
    node_distances: &[Option<u8>],
    support_link_flags: &[bool],
) -> Vec<NodeIndex> {
    let mut flags = vec![false; snapshot.nodes.len()];
    for (link_index, is_support) in support_link_flags.iter().copied().enumerate() {
        if !is_support {
            continue;
        }
        let Some(edge) = index.link_edges.get(link_index) else {
            continue;
        };
        for node in [edge.source_node, edge.target_node] {
            if node_distances[node as usize].is_none() {
                flags[node as usize] = true;
            }
        }
    }
    let mut nodes = flags
        .into_iter()
        .enumerate()
        .filter_map(|(index, is_support)| is_support.then_some(index as NodeIndex))
        .collect::<Vec<_>>();
    nodes.sort_by(|&left, &right| {
        snapshot.nodes[left as usize]
            .id
            .cmp(&snapshot.nodes[right as usize].id)
    });
    nodes
}

fn collect_affected_groups(snapshot: &Snapshot, affected_nodes: &[NodeIndex]) -> Vec<String> {
    let parent_by_id = snapshot
        .groups
        .iter()
        .filter_map(|group| {
            group
                .parent_id
                .as_deref()
                .map(|parent| (group.id.as_str(), parent))
        })
        .collect::<HashMap<_, _>>();
    let mut groups = HashSet::new();
    for &node in affected_nodes {
        let Some(node) = snapshot.nodes.get(node as usize) else {
            continue;
        };
        let mut group = node.group_id.as_deref();
        let mut guard = 0usize;
        while let Some(group_id) = group {
            if !groups.insert(group_id) {
                break;
            }
            group = parent_by_id.get(group_id).copied();
            guard += 1;
            if guard > snapshot.groups.len() {
                break;
            }
        }
    }
    snapshot
        .groups
        .iter()
        .filter(|group| groups.contains(group.id.as_str()))
        .map(|group| group.id.clone())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FocusTarget {
    Node(String),
    Link(String),
    Group(String),
    Port(String),
}

#[derive(Clone, Debug)]
pub struct RelationItem {
    pub target: FocusTarget,
    pub title: String,
    pub subtitle: String,
    pub meta: String,
    pub status: Option<Status>,
    pub layer: Option<Layer>,
    pub direction: Option<AdjacencyDirection>,
}

#[derive(Clone, Debug, Default)]
pub struct RelationReport {
    pub title: String,
    pub subtitle: String,
    pub direct: Vec<RelationItem>,
    pub upstream: Vec<RelationItem>,
    pub downstream: Vec<RelationItem>,
    pub supports: Vec<RelationItem>,
    pub carriers: Vec<RelationItem>,
    pub members: Vec<RelationItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelationSection {
    Direct,
    Upstream,
    Downstream,
    Supports,
    Carriers,
    Members,
}

impl RelationSection {
    pub const ALL: [Self; 6] = [
        Self::Direct,
        Self::Upstream,
        Self::Downstream,
        Self::Supports,
        Self::Carriers,
        Self::Members,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Direct => 0,
            Self::Upstream => 1,
            Self::Downstream => 2,
            Self::Supports => 3,
            Self::Carriers => 4,
            Self::Members => 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParallelLinkGroup {
    pub node_a: NodeIndex,
    pub node_b: NodeIndex,
    pub layer: Layer,
    pub links: Vec<LinkIndex>,
}

impl ParallelLinkGroup {
    #[must_use]
    pub fn count(&self) -> usize {
        self.links.len()
    }

    #[must_use]
    pub const fn endpoints(&self) -> (NodeIndex, NodeIndex) {
        (self.node_a, self.node_b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HierarchyHint {
    Up,
    Down,
    Same,
}

impl HierarchyHint {
    fn between(scene: &Scene, focus: NodeIndex, neighbor: NodeIndex) -> Option<Self> {
        let snapshot = scene.snapshot();
        let datacom = scene.datacom();
        let focus_level = datacom.resolve_level(focus, snapshot.nodes.get(focus as usize)?.tier)?;
        let neighbor_level =
            datacom.resolve_level(neighbor, snapshot.nodes.get(neighbor as usize)?.tier)?;
        if !level_sources_are_comparable(focus_level.source, neighbor_level.source) {
            return None;
        }
        match neighbor_level.order.cmp(&focus_level.order) {
            std::cmp::Ordering::Less => Some(Self::Up),
            std::cmp::Ordering::Greater => Some(Self::Down),
            std::cmp::Ordering::Equal => Some(Self::Same),
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Up => "上联",
            Self::Down => "下联",
            Self::Same => "同层",
        }
    }
}

const fn level_sources_are_comparable(left: LevelSource, right: LevelSource) -> bool {
    matches!(
        (left, right),
        (
            LevelSource::Explicit | LevelSource::CustomRoles,
            LevelSource::Explicit | LevelSource::CustomRoles
        ) | (LevelSource::SolutionRole, LevelSource::SolutionRole)
            | (LevelSource::TopologyRole, LevelSource::TopologyRole)
            | (LevelSource::BaseTier, LevelSource::BaseTier)
    )
}

#[derive(Clone, Copy, Debug)]
enum RelationRef {
    Neighbor {
        node: NodeIndex,
        link: LinkIndex,
        direction: AdjacencyDirection,
        hierarchy: Option<HierarchyHint>,
    },
    Node {
        node: NodeIndex,
        prefix: &'static str,
    },
    Link {
        link: LinkIndex,
        prefix: &'static str,
    },
    LinkEndpoint {
        node: NodeIndex,
        port: PortIndex,
        prefix: &'static str,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum RelationKey {
    Neighbor(LinkIndex),
    Node(NodeIndex, &'static str),
    Link(LinkIndex, &'static str),
    LinkEndpoint(NodeIndex, PortIndex, &'static str),
}

impl RelationRef {
    const fn key(self) -> RelationKey {
        match self {
            Self::Neighbor { link, .. } => RelationKey::Neighbor(link),
            Self::Node { node, prefix } => RelationKey::Node(node, prefix),
            Self::Link { link, prefix } => RelationKey::Link(link, prefix),
            Self::LinkEndpoint { node, port, prefix } => {
                RelationKey::LinkEndpoint(node, port, prefix)
            }
        }
    }

    fn resolve(self, snapshot: &Snapshot) -> Option<RelationItem> {
        match self {
            Self::Neighbor {
                node,
                link,
                direction,
                hierarchy,
            } => {
                let neighbor = snapshot.nodes.get(node as usize)?;
                let link = snapshot.links.get(link as usize)?;
                let meta = match hierarchy {
                    Some(hierarchy) => format!(
                        "{} · {} · {} · {}",
                        layer_label(link.layer),
                        direction_label(link.direction),
                        hierarchy.label(),
                        status_label(link.status)
                    ),
                    None => format!(
                        "{} · {} · {}",
                        layer_label(link.layer),
                        direction_label(link.direction),
                        status_label(link.status)
                    ),
                };
                Some(RelationItem {
                    target: FocusTarget::Node(neighbor.id.clone()),
                    title: format!("{} · {}", neighbor.name, neighbor.id),
                    subtitle: format!("{} · {}", link.name, link.id),
                    meta,
                    status: Some(link.status),
                    layer: Some(link.layer),
                    direction: Some(direction),
                })
            }
            Self::Node { node, prefix } => Some(node_relation_item(snapshot, node, prefix)),
            Self::Link { link, prefix } => relation_item_for_link(snapshot, link, prefix),
            Self::LinkEndpoint { node, port, prefix } => {
                let node = snapshot.nodes.get(node as usize)?;
                let port = snapshot.ports.get(port as usize);
                Some(RelationItem {
                    target: FocusTarget::Node(node.id.clone()),
                    title: format!("{prefix} · {}", node.name),
                    subtitle: format!(
                        "{} · {}",
                        node.id,
                        port.map_or("未知端口", |port| port.name.as_str())
                    ),
                    meta: status_label(node.status).to_owned(),
                    status: Some(node.status),
                    layer: None,
                    direction: None,
                })
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct RelationDirectory {
    title: String,
    subtitle: String,
    sections: [Vec<RelationRef>; 6],
    parallel_groups: Vec<ParallelLinkGroup>,
    parallel_refs: Vec<RelationRef>,
    snapshot_digest: u64,
    target_found: bool,
}

impl RelationDirectory {
    pub fn for_view(scene: &Scene, target: &FocusTarget, view: ViewMode) -> Self {
        Self::for_layers_with_limit(scene, target, view.layer_mask(), None, None)
    }

    pub fn for_layers(
        scene: &Scene,
        target: &FocusTarget,
        layers: LayerMask,
        link_plane: Option<&str>,
    ) -> Self {
        Self::for_layers_with_limit(scene, target, layers, link_plane, None)
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn subtitle(&self) -> &str {
        &self.subtitle
    }

    pub fn total(&self, section: RelationSection) -> usize {
        self.sections[section.index()].len()
    }

    pub fn page(
        &self,
        scene: &Scene,
        section: RelationSection,
        page_index: usize,
        page_size: usize,
    ) -> Vec<RelationItem> {
        resolve_page(
            scene,
            self.snapshot_digest,
            &self.sections[section.index()],
            page_index,
            page_size,
        )
    }

    #[must_use]
    pub fn parallel_group_total(&self) -> usize {
        self.parallel_groups.len()
    }

    #[must_use]
    pub fn parallel_group_page(&self, page_index: usize, page_size: usize) -> &[ParallelLinkGroup] {
        page_slice(&self.parallel_groups, page_index, page_size)
    }

    #[must_use]
    pub fn parallel_total(&self) -> usize {
        self.parallel_refs.len()
    }

    pub fn parallel_page(
        &self,
        scene: &Scene,
        page_index: usize,
        page_size: usize,
    ) -> Vec<RelationItem> {
        resolve_page(
            scene,
            self.snapshot_digest,
            &self.parallel_refs,
            page_index,
            page_size,
        )
    }

    fn for_layers_with_limit(
        scene: &Scene,
        target: &FocusTarget,
        layers: LayerMask,
        link_plane: Option<&str>,
        limit: Option<usize>,
    ) -> Self {
        let snapshot = scene.snapshot();
        let index = scene.network_index();
        let mut directory = Self {
            title: String::new(),
            subtitle: String::new(),
            sections: std::array::from_fn(|_| Vec::new()),
            parallel_groups: Vec::new(),
            parallel_refs: Vec::new(),
            snapshot_digest: scene.snapshot_digest(),
            target_found: false,
        };
        let mut seen_sections: [HashSet<RelationKey>; 6] = std::array::from_fn(|_| HashSet::new());
        let take_limit = limit.unwrap_or(usize::MAX);

        match target {
            FocusTarget::Node(id) => {
                let Some(node_index) = index.node_index(id) else {
                    return directory;
                };
                let node = &snapshot.nodes[node_index as usize];
                directory.target_found = true;
                directory.title = node.name.clone();
                directory.subtitle = format!("网元 · {} · {}", node.id, status_label(node.status));

                for entry in index
                    .adjacency_for_node(node_index)
                    .iter()
                    .filter(|entry| link_visible_in_layers(scene, entry.link, layers, link_plane))
                {
                    if directory.total(RelationSection::Direct) >= take_limit {
                        break;
                    }
                    let Some(_) = snapshot.nodes.get(entry.neighbor as usize) else {
                        continue;
                    };
                    if snapshot.links.get(entry.link as usize).is_none() {
                        continue;
                    }
                    let hierarchy = if entry.direction == AdjacencyDirection::Both {
                        HierarchyHint::between(scene, node_index, entry.neighbor)
                    } else {
                        None
                    };
                    let reference = RelationRef::Neighbor {
                        node: entry.neighbor,
                        link: entry.link,
                        direction: entry.direction,
                        hierarchy,
                    };
                    push_relation(
                        &mut directory,
                        &mut seen_sections,
                        RelationSection::Direct,
                        reference,
                    );
                    match entry.direction {
                        AdjacencyDirection::Both => {
                            push_relation(
                                &mut directory,
                                &mut seen_sections,
                                RelationSection::Upstream,
                                reference,
                            );
                            push_relation(
                                &mut directory,
                                &mut seen_sections,
                                RelationSection::Downstream,
                                reference,
                            );
                        }
                        AdjacencyDirection::Forward => {
                            push_relation(
                                &mut directory,
                                &mut seen_sections,
                                RelationSection::Downstream,
                                reference,
                            );
                        }
                        AdjacencyDirection::Reverse => {
                            push_relation(
                                &mut directory,
                                &mut seen_sections,
                                RelationSection::Upstream,
                                reference,
                            );
                        }
                    }
                }
            }
            FocusTarget::Link(id) => {
                let Some(link_index) = index.link_index(id) else {
                    return directory;
                };
                let link = &snapshot.links[link_index as usize];
                directory.target_found = true;
                directory.title = link.name.clone();
                directory.subtitle = format!(
                    "链路 · {} · {} · {}",
                    link.id,
                    layer_label(link.layer),
                    status_label(link.status)
                );
                if let Some(edge) = index.link_edges.get(link_index as usize) {
                    if snapshot.nodes.get(edge.source_node as usize).is_some() {
                        push_relation(
                            &mut directory,
                            &mut seen_sections,
                            RelationSection::Direct,
                            RelationRef::LinkEndpoint {
                                node: edge.source_node,
                                port: edge.source_port,
                                prefix: "源端",
                            },
                        );
                    }
                    if snapshot.nodes.get(edge.target_node as usize).is_some() {
                        push_relation(
                            &mut directory,
                            &mut seen_sections,
                            RelationSection::Direct,
                            RelationRef::LinkEndpoint {
                                node: edge.target_node,
                                port: edge.target_port,
                                prefix: "宿端",
                            },
                        );
                    }
                }
                // Declared dependencies remain followable across the active plane, including
                // control links; incident propagation applies endpoint-only rules separately.
                for &support in index.supports_of(link_index) {
                    if directory.total(RelationSection::Supports) >= take_limit {
                        break;
                    }
                    if snapshot.links.get(support as usize).is_some() {
                        push_relation(
                            &mut directory,
                            &mut seen_sections,
                            RelationSection::Supports,
                            RelationRef::Link {
                                link: support,
                                prefix: "依赖支撑",
                            },
                        );
                    }
                }
                for &carrier in index.supported_by(link_index) {
                    if directory.total(RelationSection::Carriers) >= take_limit {
                        break;
                    }
                    if snapshot.links.get(carrier as usize).is_some() {
                        push_relation(
                            &mut directory,
                            &mut seen_sections,
                            RelationSection::Carriers,
                            RelationRef::Link {
                                link: carrier,
                                prefix: "上层承载",
                            },
                        );
                    }
                }
            }
            FocusTarget::Group(id) => {
                let Some(group) = snapshot.groups.iter().find(|group| group.id == *id) else {
                    return directory;
                };
                let mut members = group_member_nodes(snapshot, &group.id)
                    .into_iter()
                    .filter(|&node| node_visible_in_layers(snapshot, node, layers))
                    .collect::<Vec<_>>();
                let member_count = members.len();
                members.truncate(take_limit);
                directory.target_found = true;
                directory.title = group.name.clone();
                directory.subtitle = format!("分组 · {} · {} 个成员", group.id, member_count);
                for node in members
                    .into_iter()
                    .filter(|&node| snapshot.nodes.get(node as usize).is_some())
                {
                    push_relation(
                        &mut directory,
                        &mut seen_sections,
                        RelationSection::Members,
                        RelationRef::Node {
                            node,
                            prefix: "组成员",
                        },
                    );
                }
            }
            FocusTarget::Port(id) => {
                let Some(port_index) = index.port_index(id) else {
                    return directory;
                };
                let port = &snapshot.ports[port_index as usize];
                directory.target_found = true;
                directory.title = format!("{} · {}", port.name, port.id);
                directory.subtitle = format!("端口 · {}", status_label(port.status));
                if let Some(node_index) = index.node_index(&port.node_id) {
                    if node_visible_in_layers(snapshot, node_index, layers) {
                        push_relation(
                            &mut directory,
                            &mut seen_sections,
                            RelationSection::Direct,
                            RelationRef::Node {
                                node: node_index,
                                prefix: "所属网元",
                            },
                        );
                    }
                }
                for &link in index
                    .links_for_port(port_index)
                    .iter()
                    .filter(|&&link| link_visible_in_layers(scene, link, layers, link_plane))
                {
                    if directory.total(RelationSection::Members) >= take_limit {
                        break;
                    }
                    if snapshot.links.get(link as usize).is_some() {
                        push_relation(
                            &mut directory,
                            &mut seen_sections,
                            RelationSection::Members,
                            RelationRef::Link {
                                link,
                                prefix: "端口链路",
                            },
                        );
                    }
                }
            }
        }
        if directory.target_found && limit.is_none() {
            directory.parallel_groups =
                build_parallel_groups(scene, target, layers, link_plane, take_limit);
            directory.parallel_refs = directory
                .parallel_groups
                .iter()
                .flat_map(|group| group.links.iter().copied())
                .map(|link| RelationRef::Link {
                    link,
                    prefix: "并行链路",
                })
                .collect();
        }
        directory
    }
}

fn push_relation(
    directory: &mut RelationDirectory,
    seen: &mut [HashSet<RelationKey>; 6],
    section: RelationSection,
    reference: RelationRef,
) {
    let section_index = section.index();
    if seen[section_index].insert(reference.key()) {
        directory.sections[section_index].push(reference);
    }
}

fn resolve_page(
    scene: &Scene,
    snapshot_digest: u64,
    references: &[RelationRef],
    page_index: usize,
    page_size: usize,
) -> Vec<RelationItem> {
    if page_size == 0 || scene.snapshot_digest() != snapshot_digest {
        return Vec::new();
    }
    let Some(start) = page_index.checked_mul(page_size) else {
        return Vec::new();
    };
    if start >= references.len() {
        return Vec::new();
    }
    let end = start.saturating_add(page_size).min(references.len());
    let snapshot = scene.snapshot();
    references[start..end]
        .iter()
        .copied()
        .filter_map(|reference| reference.resolve(snapshot))
        .collect()
}

fn page_slice<T>(items: &[T], page_index: usize, page_size: usize) -> &[T] {
    if page_size == 0 {
        return &[];
    }
    let Some(start) = page_index.checked_mul(page_size) else {
        return &[];
    };
    if start >= items.len() {
        return &[];
    }
    let end = start.saturating_add(page_size).min(items.len());
    &items[start..end]
}

pub fn build_relation_report(scene: &Scene, target: Option<&FocusTarget>) -> RelationReport {
    build_relation_report_for_view(scene, target, ViewMode::Comprehensive)
}

pub fn build_relation_report_for_view(
    scene: &Scene,
    target: Option<&FocusTarget>,
    view: ViewMode,
) -> RelationReport {
    let Some(target) = target else {
        return RelationReport::default();
    };
    let directory = RelationDirectory::for_layers_with_limit(
        scene,
        target,
        view.layer_mask(),
        None,
        Some(MAX_RELATION_ITEMS),
    );
    if !directory.target_found {
        return RelationReport::default();
    }
    RelationReport {
        title: directory.title.clone(),
        subtitle: directory.subtitle.clone(),
        direct: directory.page(scene, RelationSection::Direct, 0, usize::MAX),
        upstream: directory.page(scene, RelationSection::Upstream, 0, usize::MAX),
        downstream: directory.page(scene, RelationSection::Downstream, 0, usize::MAX),
        supports: directory.page(scene, RelationSection::Supports, 0, usize::MAX),
        carriers: directory.page(scene, RelationSection::Carriers, 0, usize::MAX),
        members: directory.page(scene, RelationSection::Members, 0, usize::MAX),
    }
}

fn build_parallel_groups(
    scene: &Scene,
    target: &FocusTarget,
    layers: LayerMask,
    link_plane: Option<&str>,
    limit: usize,
) -> Vec<ParallelLinkGroup> {
    let index = scene.network_index();
    let mut grouped = HashMap::<(NodeIndex, NodeIndex, Layer), Vec<LinkIndex>>::new();
    let minimum_members;

    match target {
        FocusTarget::Node(id) => {
            let Some(focus) = index.node_index(id) else {
                return Vec::new();
            };
            minimum_members = 2;
            for entry in index.adjacency_for_node(focus) {
                if !link_visible_in_layers(scene, entry.link, layers, link_plane) {
                    continue;
                }
                let Some(edge) = index.link_edges.get(entry.link as usize) else {
                    continue;
                };
                let (node_a, node_b) = ordered_node_pair(edge.source_node, edge.target_node);
                grouped
                    .entry((node_a, node_b, edge.layer))
                    .or_default()
                    .push(entry.link);
            }
        }
        FocusTarget::Link(id) => {
            let Some(focus_link) = index.link_index(id) else {
                return Vec::new();
            };
            let Some(focus_edge) = index.link_edges.get(focus_link as usize) else {
                return Vec::new();
            };
            let (node_a, node_b) =
                ordered_node_pair(focus_edge.source_node, focus_edge.target_node);
            minimum_members = 1;
            for entry in index.adjacency_for_node(focus_edge.source_node) {
                if entry.link == focus_link
                    || !link_visible_in_layers(scene, entry.link, layers, link_plane)
                {
                    continue;
                }
                let Some(edge) = index.link_edges.get(entry.link as usize) else {
                    continue;
                };
                if edge.layer != focus_edge.layer
                    || ordered_node_pair(edge.source_node, edge.target_node) != (node_a, node_b)
                {
                    continue;
                }
                grouped
                    .entry((node_a, node_b, focus_edge.layer))
                    .or_default()
                    .push(entry.link);
            }
        }
        FocusTarget::Group(_) | FocusTarget::Port(_) => return Vec::new(),
    }

    let mut groups = grouped
        .into_iter()
        .filter_map(|((node_a, node_b, layer), mut links)| {
            links.sort_unstable();
            links.dedup();
            (links.len() >= minimum_members).then_some(ParallelLinkGroup {
                node_a,
                node_b,
                layer,
                links,
            })
        })
        .collect::<Vec<_>>();
    groups.sort_by(|left, right| {
        left.layer
            .cmp(&right.layer)
            .then_with(|| left.node_a.cmp(&right.node_a))
            .then_with(|| left.node_b.cmp(&right.node_b))
    });

    let mut remaining = limit;
    groups.retain_mut(|group| {
        group.links.truncate(remaining);
        remaining = remaining.saturating_sub(group.links.len());
        !group.links.is_empty()
    });
    groups
}

fn ordered_node_pair(left: NodeIndex, right: NodeIndex) -> (NodeIndex, NodeIndex) {
    if left <= right {
        (left, right)
    } else {
        (right, left)
    }
}

#[must_use]
pub fn link_visible_in_layers(
    scene: &Scene,
    link_index: LinkIndex,
    layers: LayerMask,
    link_plane: Option<&str>,
) -> bool {
    let snapshot = scene.snapshot();
    let Some(link) = snapshot.links.get(link_index as usize) else {
        return false;
    };
    if !layers.contains(link.layer) {
        return false;
    }
    let Some(edge) = scene.network_index().link_edges.get(link_index as usize) else {
        return false;
    };
    node_visible_in_layers(snapshot, edge.source_node, layers)
        && node_visible_in_layers(snapshot, edge.target_node, layers)
        && link_plane.is_none_or(|plane| {
            scene
                .datacom()
                .link(link_index)
                .and_then(|facts| facts.plane.as_deref())
                == Some(plane)
        })
}

fn node_visible_in_layers(snapshot: &Snapshot, node: NodeIndex, layers: LayerMask) -> bool {
    snapshot
        .nodes
        .get(node as usize)
        .is_some_and(|node| node.layers.bits() & layers.bits() != 0)
}

fn group_member_nodes(snapshot: &Snapshot, group_id: &str) -> Vec<NodeIndex> {
    let parent_by_id = snapshot
        .groups
        .iter()
        .filter_map(|group| {
            group
                .parent_id
                .as_deref()
                .map(|parent| (group.id.as_str(), parent))
        })
        .collect::<HashMap<_, _>>();
    snapshot
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(node_position, node)| {
            let mut group = node.group_id.as_deref();
            let mut guard = 0usize;
            while let Some(current) = group {
                if current == group_id {
                    return Some(node_position as NodeIndex);
                }
                group = parent_by_id.get(current).copied();
                guard += 1;
                if guard > snapshot.groups.len() {
                    break;
                }
            }
            None
        })
        .collect()
}

fn node_relation_item(snapshot: &Snapshot, node_index: NodeIndex, prefix: &str) -> RelationItem {
    let node = &snapshot.nodes[node_index as usize];
    RelationItem {
        target: FocusTarget::Node(node.id.clone()),
        title: format!("{} · {}", node.name, node.id),
        subtitle: format!(
            "{} · {} · {}",
            prefix,
            node.tier.as_str(),
            node.group_id.as_deref().unwrap_or("未分组")
        ),
        meta: status_label(node.status).to_owned(),
        status: Some(node.status),
        layer: None,
        direction: None,
    }
}

fn relation_item_for_link(
    snapshot: &Snapshot,
    link_index: LinkIndex,
    prefix: &str,
) -> Option<RelationItem> {
    let link = snapshot.links.get(link_index as usize)?;
    Some(RelationItem {
        target: FocusTarget::Link(link.id.clone()),
        title: format!("{} · {}", link.name, link.id),
        subtitle: format!("{} · {}", prefix, layer_label(link.layer)),
        meta: format!(
            "{} · {}",
            direction_label(link.direction),
            status_label(link.status)
        ),
        status: Some(link.status),
        layer: Some(link.layer),
        direction: None,
    })
}

pub const fn layer_label(layer: Layer) -> &'static str {
    match layer {
        Layer::Physical => "物理",
        Layer::L2 => "L2",
        Layer::L3 => "L3",
    }
}

pub const fn direction_label(direction: Direction) -> &'static str {
    match direction {
        Direction::Forward => "单向",
        Direction::Both => "双向",
    }
}

pub const fn status_label(status: Status) -> &'static str {
    match status {
        Status::Up => "正常",
        Status::Down => "中断",
        Status::Degraded => "劣化",
        Status::Unknown => "未知",
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_group_tree, build_relation_report, build_relation_report_for_view,
        circular_positions, AnomalyRef, Confidence, DatacomLinkTermBucket, DatacomSummary,
        FocusTarget, IncidentAnalysis, IncidentDirection, IncidentSource, LevelSource, NetworkKind,
        NetworkSummary, RelationDirectory, RelationSection, ViewMode, MAX_RELATION_ITEMS,
    };
    use serde_json::{json, Value};
    use std::path::PathBuf;
    use topo_core::{Layer, LayerMask, Limits, LinkIndex, Point, Snapshot, Tier};
    use topo_render::Scene;

    fn sample_scene() -> Scene {
        fixture_scene("campus.topo.json")
    }

    fn operations_scene() -> Scene {
        fixture_scene("operations.topo.json")
    }

    fn branch_ha_scene() -> Scene {
        fixture_scene("branch-ha.topo.json")
    }

    fn evpn_fabric_scene() -> Scene {
        fixture_scene("evpn-fabric.topo.json")
    }

    fn provider_wan_scene() -> Scene {
        fixture_scene("provider-wan.topo.json")
    }

    fn fixture_scene(file: &str) -> Scene {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/sample")
            .join(file);
        let bytes = std::fs::read(path).unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        let layout = topo_layout::place(
            &package.snapshot,
            &topo_layout::LayoutOptions::default(),
            &|| false,
        )
        .unwrap();
        Scene::from_validated(&package, &layout.positions, &|| false).unwrap()
    }

    fn scene_from_value(value: Value) -> Scene {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        let positions = vec![Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        Scene::from_validated(&package, &positions, &|| false).unwrap()
    }

    fn snapshot_from_value(value: Value) -> Snapshot {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        package.snapshot.as_ref().clone()
    }

    fn datacom_term_rows(buckets: &[DatacomLinkTermBucket]) -> Vec<(&str, &str, usize)> {
        buckets
            .iter()
            .map(|bucket| (bucket.key.as_str(), bucket.label.as_str(), bucket.count))
            .collect()
    }

    fn graph_scene(nodes: &[Tier], edges: &[(usize, usize)]) -> Scene {
        let node_values = nodes
            .iter()
            .enumerate()
            .map(|(index, tier)| {
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "tier": tier.as_str(),
                    "status": "up",
                    "layers": ["physical"]
                })
            })
            .collect::<Vec<_>>();
        let mut port_values = Vec::new();
        let mut link_values = Vec::new();
        for (link_index, &(left, right)) in edges.iter().enumerate() {
            let source_port = format!("p{link_index}-source");
            let target_port = format!("p{link_index}-target");
            port_values.push(json!({
                "id": source_port,
                "node_id": format!("n{left}"),
                "name": source_port,
                "status": "up"
            }));
            port_values.push(json!({
                "id": target_port,
                "node_id": format!("n{right}"),
                "name": target_port,
                "status": "up"
            }));
            link_values.push(json!({
                "id": format!("l{link_index}"),
                "name": format!("L{link_index}"),
                "layer": "physical",
                "source_port": source_port,
                "target_port": target_port,
                "direction": "both",
                "status": "up"
            }));
        }
        scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "synthetic-graph",
            "name": "Synthetic graph",
            "nodes": node_values,
            "ports": port_values,
            "links": link_values
        }))
    }

    #[test]
    fn sample_summary_classifies_layered_campus_and_layer_counts() {
        let scene = sample_scene();
        let summary = NetworkSummary::from_scene(&scene);
        assert_eq!(summary.classification.kind, NetworkKind::LayeredCampus);
        assert_eq!(summary.classification.evidence.len(), 3);
        assert_eq!(summary.datacom, DatacomSummary::default());
        assert_eq!(
            summary.counts_for(ViewMode::Physical),
            super::ViewCounts {
                nodes: 3,
                links: 3,
                forward_links: 0,
                supported_links: 0,
            }
        );
        assert_eq!(summary.counts_for(ViewMode::L2).links, 0);
        assert_eq!(summary.counts_for(ViewMode::L3).links, 1);
        assert_eq!(summary.counts_for(ViewMode::Logical).forward_links, 1);
        assert_eq!(summary.counts_for(ViewMode::Logical).supported_links, 1);
    }

    #[test]
    fn physical_description_keeps_aggregation_and_vlan_on_l2() {
        assert_eq!(ViewMode::Physical.description(), "物理设备、成员链路与自环");
        assert!(ViewMode::L2.description().contains("聚合"));
        assert!(ViewMode::L2.description().contains("VLAN"));
    }

    #[test]
    fn summary_indexes_port_anomalies_and_keeps_unknown_objects_separate() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "anomaly-summary",
            "name": "Anomaly summary",
            "nodes": [
                {"id": "n0", "name": "N0", "tier": "core", "status": "down", "layers": ["physical"]},
                {"id": "n1", "name": "N1", "tier": "aggregation", "status": "degraded", "layers": ["physical"]},
                {"id": "n2", "name": "N2", "tier": "access", "status": "unknown", "layers": ["physical"]},
                {"id": "n3", "name": "N3", "tier": "access", "status": "up", "layers": ["physical"]}
            ],
            "ports": [
                {"id": "n0:p0", "node_id": "n0", "name": "P0", "status": "down"},
                {"id": "n1:p0", "node_id": "n1", "name": "P0", "status": "degraded"},
                {"id": "n1:p1", "node_id": "n1", "name": "P1", "status": "up"},
                {"id": "n2:p0", "node_id": "n2", "name": "P0", "status": "unknown"},
                {"id": "n2:p1", "node_id": "n2", "name": "P1", "status": "up"},
                {"id": "n3:p0", "node_id": "n3", "name": "P0", "status": "down"}
            ],
            "links": [
                {
                    "id": "l0",
                    "name": "L0",
                    "layer": "physical",
                    "source_port": "n0:p0",
                    "target_port": "n1:p0",
                    "direction": "both",
                    "status": "down",
                    "supports": []
                },
                {
                    "id": "l1",
                    "name": "L1",
                    "layer": "physical",
                    "source_port": "n1:p1",
                    "target_port": "n2:p0",
                    "direction": "both",
                    "status": "degraded",
                    "supports": []
                },
                {
                    "id": "l2",
                    "name": "L2",
                    "layer": "physical",
                    "source_port": "n2:p1",
                    "target_port": "n3:p0",
                    "direction": "both",
                    "status": "unknown",
                    "supports": []
                }
            ]
        }));
        let summary = NetworkSummary::from_scene(&scene);

        assert_eq!(summary.down_nodes, 1);
        assert_eq!(summary.degraded_nodes, 1);
        assert_eq!(summary.down_links, 1);
        assert_eq!(summary.degraded_links, 1);
        assert_eq!(summary.down_ports, 2);
        assert_eq!(summary.degraded_ports, 1);
        assert_eq!(summary.unknown_objects, 3);
        assert_eq!(
            summary.anomalies,
            vec![
                AnomalyRef::Node(0),
                AnomalyRef::Node(1),
                AnomalyRef::Link(0),
                AnomalyRef::Link(1),
                AnomalyRef::Port(0),
                AnomalyRef::Port(1),
                AnomalyRef::Port(5),
            ]
        );
    }

    #[test]
    fn demo_and_campus_classify_as_layered_campus_with_structural_evidence() {
        let campus = NetworkSummary::from_scene(&sample_scene()).classification;
        assert_eq!(campus.kind, NetworkKind::LayeredCampus);
        assert_eq!(campus.confidence, Confidence::Medium);
        assert!(campus.evidence[0].contains("核心"));
        assert!(campus.evidence[0].contains("汇聚"));
        assert!(campus.evidence[0].contains("接入"));
        assert!(campus.evidence[1].contains("重复边 1"));
        assert!(campus.evidence[2].contains("核心至汇聚 1"));

        let operations = NetworkSummary::from_scene(&operations_scene()).classification;
        assert_eq!(operations.kind, NetworkKind::LayeredCampus);
        assert_eq!(operations.confidence, Confidence::High);
        assert!(operations.evidence[0].contains("核心 2 / 汇聚 4 / 接入 8"));
        assert!(operations.evidence[1].contains("重复边 1"));
        assert!(operations.evidence[2].contains("接入侧叶性 100%"));
    }

    #[test]
    fn classification_recognizes_ring_and_chain_without_multiedge_bias() {
        let ring = NetworkSummary::from_scene(&graph_scene(
            &[Tier::Unknown; 4],
            &[(0, 1), (1, 2), (2, 3), (3, 0), (0, 1), (1, 1)],
        ))
        .classification;
        assert_eq!(ring.kind, NetworkKind::Ring);
        assert_eq!(ring.confidence, Confidence::Medium);
        assert!(ring.evidence[1].contains("忽略自环 1、重复边 1"));

        let chain = NetworkSummary::from_scene(&graph_scene(
            &[Tier::Unknown; 4],
            &[(0, 1), (1, 2), (2, 3)],
        ))
        .classification;
        assert_eq!(chain.kind, NetworkKind::Chain);
        assert!(chain.evidence[2].contains("端点 2 个"));
    }

    #[test]
    fn classification_distinguishes_spine_leaf_star_mesh_and_mixed() {
        let spine_leaf = NetworkSummary::from_scene(&graph_scene(
            &[
                Tier::Core,
                Tier::Core,
                Tier::Access,
                Tier::Access,
                Tier::Access,
                Tier::Access,
            ],
            &[
                (0, 2),
                (0, 3),
                (0, 4),
                (0, 5),
                (1, 2),
                (1, 3),
                (1, 4),
                (1, 5),
            ],
        ))
        .classification;
        assert_eq!(spine_leaf.kind, NetworkKind::SpineLeaf);
        assert!(spine_leaf.evidence[2].contains("二分双归属"));
        assert!(spine_leaf.evidence[2].contains("接入最小度数 2"));

        let star = NetworkSummary::from_scene(&graph_scene(
            &[Tier::Unknown; 5],
            &[(0, 1), (0, 2), (0, 3), (0, 4)],
        ))
        .classification;
        assert_eq!(star.kind, NetworkKind::HubSpoke);
        assert!(star.evidence[2].contains("单中心星型"));

        let mesh = NetworkSummary::from_scene(&graph_scene(
            &[Tier::Unknown; 5],
            &[
                (0, 1),
                (0, 2),
                (0, 3),
                (0, 4),
                (1, 2),
                (1, 3),
                (1, 4),
                (2, 3),
                (2, 4),
                (3, 4),
            ],
        ))
        .classification;
        assert_eq!(mesh.kind, NetworkKind::Mesh);
        assert_eq!(mesh.confidence, Confidence::High);
        assert!(mesh.evidence[2].contains("边密度 100%"));

        let disconnected = NetworkSummary::from_scene(&graph_scene(
            &[Tier::Unknown; 6],
            &[(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3)],
        ))
        .classification;
        assert_eq!(disconnected.kind, NetworkKind::Mixed);
        assert!(disconnected.evidence[2].contains("2 个连通分量"));

        let ambiguous_triangle = NetworkSummary::from_scene(&graph_scene(
            &[Tier::Unknown; 3],
            &[(0, 1), (1, 2), (2, 0)],
        ))
        .classification;
        assert_eq!(ambiguous_triangle.kind, NetworkKind::Mixed);
        assert_eq!(ambiguous_triangle.confidence, Confidence::Low);
        assert!(ambiguous_triangle.evidence[2].contains("证据不足"));
    }

    #[test]
    fn group_tree_is_stable_parent_first_dfs_with_descendant_counts() {
        let snapshot = snapshot_from_value(json!({
            "schema_version": "1.0",
            "network_id": "group-tree",
            "name": "Group tree",
            "groups": [
                {"id": "child-b", "name": "B child", "parent_id": "root-b"},
                {"id": "root-b", "name": "B root"},
                {"id": "child-a", "name": "A child", "parent_id": "root-a"},
                {"id": "root-a", "name": "A root"},
                {"id": "grand-a", "name": "A grandchild", "parent_id": "child-a"}
            ],
            "nodes": [
                {"id": "n1", "name": "N1", "tier": "unknown", "status": "up", "layers": ["physical"], "group_id": "grand-a"},
                {"id": "n2", "name": "N2", "tier": "unknown", "status": "up", "layers": ["physical"], "group_id": "child-a"},
                {"id": "n3", "name": "N3", "tier": "unknown", "status": "up", "layers": ["physical"], "group_id": "root-a"},
                {"id": "n4", "name": "N4", "tier": "unknown", "status": "up", "layers": ["physical"], "group_id": "root-b"},
                {"id": "n5", "name": "N5", "tier": "unknown", "status": "up", "layers": ["physical"], "group_id": "child-b"}
            ],
            "ports": [],
            "links": []
        }));
        let tree = build_group_tree(&snapshot);
        assert_eq!(
            tree.iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            vec!["root-b", "child-b", "root-a", "child-a", "grand-a"]
        );
        let entries = tree
            .iter()
            .map(|entry| (entry.id.as_str(), entry))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(entries["root-b"].depth, 0);
        assert_eq!(entries["child-b"].depth, 1);
        assert_eq!(entries["grand-a"].depth, 2);
        assert_eq!(entries["grand-a"].ancestors, vec!["child-a", "root-a"]);
        assert_eq!(entries["root-b"].descendant_nodes, 2);
        assert_eq!(entries["root-a"].descendant_nodes, 3);
        assert_eq!(entries["child-a"].descendant_nodes, 2);
        assert_eq!(entries["grand-a"].descendant_nodes, 1);
    }

    #[test]
    fn incident_walks_support_relationships() {
        let scene = sample_scene();
        let analysis = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("phy-1".to_owned()),
            1,
            IncidentDirection::Both,
            LayerMask::from_bits(0b111),
        )
        .unwrap();
        assert!(analysis.affected_nodes.len() >= 2);
        assert!(analysis.affected_links.len() >= 4);
        assert!(analysis
            .affected_business_links
            .iter()
            .any(|&index| scene.snapshot().links[index as usize].id == "vpn-100"));
    }

    #[test]
    fn incident_direction_respects_forward_links() {
        let scene = sample_scene();
        let layers = LayerMask::from_bits(LayerMask::L3_BIT);
        let downstream = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("pe-01".to_owned()),
            1,
            IncidentDirection::Downstream,
            layers,
        )
        .unwrap();
        assert_eq!(downstream.affected_nodes.len(), 2);
        let upstream = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("pe-01".to_owned()),
            1,
            IncidentDirection::Upstream,
            layers,
        )
        .unwrap();
        assert_eq!(upstream.affected_nodes.len(), 1);
    }

    #[test]
    fn incident_display_reachability_honors_radius_direction_and_layer() {
        let nodes = (0..6)
            .map(|index| {
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "tier": "unknown",
                    "status": "up",
                    "layers": ["physical", "l2"]
                })
            })
            .collect::<Vec<_>>();
        let mut ports = Vec::new();
        for index in 0..6 {
            ports.push(json!({
                "id": format!("n{index}:p"),
                "node_id": format!("n{index}"),
                "name": "P0",
                "status": "up"
            }));
            ports.push(json!({
                "id": format!("n{index}:l2"),
                "node_id": format!("n{index}"),
                "name": "L2",
                "status": "up"
            }));
        }
        let mut links = (0..5)
            .map(|index| {
                json!({
                    "id": format!("f{index}"),
                    "name": format!("F{index}"),
                    "layer": "physical",
                    "source_port": format!("n{index}:p"),
                    "target_port": format!("n{}:p", index + 1),
                    "direction": "forward",
                    "status": "up"
                })
            })
            .collect::<Vec<_>>();
        links.push(json!({
            "id": "l2-link",
            "name": "L2 link",
            "layer": "l2",
            "source_port": "n2:l2",
            "target_port": "n3:l2",
            "direction": "both",
            "status": "up"
        }));
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incident-direction",
            "name": "Incident direction",
            "nodes": nodes,
            "ports": ports,
            "links": links
        }));
        let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);

        let downstream = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            2,
            IncidentDirection::Downstream,
            physical,
        )
        .unwrap();
        let affected_node_ids = downstream
            .affected_nodes
            .iter()
            .map(|&index| scene.snapshot().nodes[index as usize].id.as_str())
            .collect::<Vec<_>>();
        let affected_link_ids = downstream
            .affected_links
            .iter()
            .map(|&index| scene.snapshot().links[index as usize].id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(affected_node_ids, vec!["n0", "n1", "n2"]);
        assert_eq!(affected_link_ids, vec!["f0", "f1"]);

        let upstream = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            2,
            IncidentDirection::Upstream,
            physical,
        )
        .unwrap();
        assert_eq!(upstream.affected_nodes.len(), 1);
        assert!(upstream.affected_links.is_empty());

        let both = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            99,
            IncidentDirection::Both,
            physical,
        )
        .unwrap();
        assert_eq!(both.radius, 8);
        assert_eq!(both.affected_nodes.len(), 6);
        assert_eq!(both.affected_links.len(), 5);

        let l2 = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n2".to_owned()),
            0,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::L2_BIT),
        )
        .unwrap();
        assert_eq!(l2.radius, 1);
        assert_eq!(
            l2.affected_links
                .iter()
                .map(|&index| scene.snapshot().links[index as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["l2-link"]
        );
    }

    #[test]
    fn incident_service_closure_is_upward_only_without_sibling_backtracking() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incident-closure",
            "name": "Incident closure",
            "nodes": [
                {"id": "a", "name": "A", "tier": "core", "status": "up", "layers": ["physical", "l3"]},
                {"id": "b", "name": "B", "tier": "core", "status": "up", "layers": ["physical", "l3"]},
                {"id": "c", "name": "C", "tier": "core", "status": "up", "layers": ["physical", "l3"]},
                {"id": "d", "name": "D", "tier": "core", "status": "up", "layers": ["physical", "l3"]}
            ],
            "ports": [
                {"id": "a:p", "node_id": "a", "name": "P0", "status": "up"},
                {"id": "b:p", "node_id": "b", "name": "P0", "status": "up"},
                {"id": "c:p", "node_id": "c", "name": "P0", "status": "up"},
                {"id": "d:p", "node_id": "d", "name": "P0", "status": "up"},
                {"id": "a:v", "node_id": "a", "name": "V0", "status": "up"},
                {"id": "b:v", "node_id": "b", "name": "V0", "status": "up"},
                {"id": "c:v", "node_id": "c", "name": "V0", "status": "up"},
                {"id": "d:v", "node_id": "d", "name": "V0", "status": "up"}
            ],
            "links": [
                {"id": "p-seed", "name": "Seed", "layer": "physical", "source_port": "a:p", "target_port": "b:p", "direction": "both", "status": "up"},
                {"id": "p-sibling", "name": "Sibling", "layer": "physical", "source_port": "c:p", "target_port": "d:p", "direction": "both", "status": "up"},
                {"id": "service-primary", "name": "Primary", "layer": "l3", "source_port": "a:v", "target_port": "b:v", "direction": "both", "status": "up", "supports": ["p-seed", "p-sibling"]},
                {"id": "service-sibling", "name": "Sibling service", "layer": "l3", "source_port": "c:v", "target_port": "d:v", "direction": "both", "status": "up", "supports": ["p-sibling"]}
            ]
        }));
        let analysis = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("p-seed".to_owned()),
            1,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        let snapshot = scene.snapshot();
        let affected_ids = analysis
            .affected_links
            .iter()
            .map(|&index| snapshot.links[index as usize].id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(affected_ids, vec!["p-seed", "service-primary"]);
        assert_eq!(
            analysis.affected_business_links,
            vec![scene.network_index().link_index("service-primary").unwrap()]
        );

        let link_id = |id: &str| scene.network_index().link_index(id).unwrap() as usize;
        assert_eq!(analysis.link_distances[link_id("p-seed")], Some(0));
        assert_eq!(analysis.link_distances[link_id("service-primary")], Some(1));
        assert_eq!(analysis.link_distances[link_id("p-sibling")], None);
        assert_eq!(analysis.link_distances[link_id("service-sibling")], None);
    }

    #[test]
    fn incident_service_closure_follows_support_chains_upward_across_layers() {
        let scene = operations_scene();
        let analysis = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("phy-1".to_owned()),
            1,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        let snapshot = scene.snapshot();
        let business_ids = analysis
            .affected_business_links
            .iter()
            .map(|&index| snapshot.links[index as usize].id.as_str())
            .collect::<std::collections::HashSet<_>>();
        assert!(business_ids.contains("l2-vlan-10"));
        assert!(business_ids.contains("l3-office-10"));
        assert!(business_ids.contains("vpn-100"));

        let link = |id: &str| scene.network_index().link_index(id).unwrap() as usize;
        assert_eq!(analysis.link_distances[link("phy-1")], Some(0));
        assert_eq!(analysis.link_distances[link("l2-vlan-10")], Some(1));
        assert_eq!(analysis.link_distances[link("l3-office-10")], Some(1));
        assert_eq!(analysis.link_distances[link("vpn-100")], Some(1));
        assert_eq!(analysis.support_depths[link("phy-1")], Some(0));
        assert_eq!(analysis.support_depths[link("l2-vlan-10")], Some(1));
        assert_eq!(analysis.support_depths[link("l3-office-10")], Some(2));
        assert_eq!(analysis.support_depths[link("vpn-100")], Some(1));
        assert_eq!(
            analysis.support_chain(link("l3-office-10") as LinkIndex),
            Some(vec![
                link("phy-1") as LinkIndex,
                link("l2-vlan-10") as LinkIndex,
                link("l3-office-10") as LinkIndex,
            ])
        );
    }

    #[test]
    fn incident_support_closure_keeps_true_neighborhood_distances() {
        let scene = operations_scene();
        let analysis = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("as-03".to_owned()),
            3,
            IncidentDirection::Both,
            LayerMask::from_bits(0b111),
        )
        .unwrap();
        let l3 = scene.network_index().link_index("l3-office-10").unwrap() as usize;

        assert!(analysis.neighborhood_links.contains(&(l3 as LinkIndex)));
        assert!(analysis.support_links.contains(&(l3 as LinkIndex)));
        assert_eq!(analysis.link_distances[l3], Some(3));
        assert_eq!(analysis.support_depths[l3], Some(0));
    }

    #[test]
    fn incident_support_distances_and_depths_are_input_order_independent() {
        let links = [
            json!({"id": "p0", "name": "P0", "layer": "physical", "source_port": "n0:p0", "target_port": "n1:p0", "direction": "both", "status": "up"}),
            json!({"id": "p1", "name": "P1", "layer": "physical", "source_port": "n1:p1", "target_port": "n2:p1", "direction": "both", "status": "up"}),
            json!({"id": "shared", "name": "Shared", "layer": "l2", "source_port": "n0:shared", "target_port": "n2:shared", "direction": "both", "status": "up", "supports": ["p0", "p1"]}),
            json!({"id": "top", "name": "Top", "layer": "l3", "source_port": "n0:top", "target_port": "n2:top", "direction": "both", "status": "up", "supports": ["shared"]}),
        ];
        let node_ports = vec![
            ("n0", vec!["p0", "shared", "top"]),
            ("n1", vec!["p0", "p1"]),
            ("n2", vec!["p1", "shared", "top"]),
        ];
        let ports = node_ports
            .into_iter()
            .flat_map(|(node, suffixes)| {
                suffixes.into_iter().map(move |suffix| {
                    json!({
                        "id": format!("{node}:{suffix}"),
                        "node_id": node,
                        "name": suffix,
                        "status": "up"
                    })
                })
            })
            .collect::<Vec<_>>();

        let analyze = |ordered_links: Vec<Value>| {
            let scene = scene_from_value(json!({
                "schema_version": "1.0",
                "network_id": "support-order",
                "name": "Support order",
                "nodes": [
                    {"id": "n0", "name": "N0", "tier": "unknown", "status": "up", "layers": ["physical", "l2", "l3"]},
                    {"id": "n1", "name": "N1", "tier": "unknown", "status": "up", "layers": ["physical"]},
                    {"id": "n2", "name": "N2", "tier": "unknown", "status": "up", "layers": ["physical", "l2", "l3"]}
                ],
                "ports": ports.clone(),
                "links": ordered_links
            }));
            let analysis = IncidentAnalysis::compute(
                &scene,
                IncidentSource::Node("n0".to_owned()),
                2,
                IncidentDirection::Both,
                LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
            )
            .unwrap();
            let chain = |id: &str| {
                analysis
                    .support_chain(scene.link_index(id).unwrap())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|link| scene.snapshot().links[link as usize].id.clone())
                    .collect::<Vec<_>>()
            };
            let chains = (chain("shared"), chain("top"));
            let by_id = analysis
                .link_distances
                .iter()
                .enumerate()
                .map(|(index, distance)| {
                    (
                        scene.snapshot().links[index].id.clone(),
                        (*distance, analysis.support_depths[index]),
                    )
                })
                .collect::<std::collections::HashMap<_, _>>();
            (by_id, chains)
        };

        let forward = links.to_vec();
        let mut reversed = links.to_vec();
        reversed.reverse();
        let forward = analyze(forward);
        let reversed = analyze(reversed);
        assert_eq!(forward.0, reversed.0);
        assert_eq!(forward.1, reversed.1);
        assert_eq!(forward.0["p0"], (Some(1), Some(0)));
        assert_eq!(forward.0["p1"], (Some(2), Some(0)));
        assert_eq!(forward.0["shared"], (Some(1), Some(1)));
        assert_eq!(forward.0["top"], (Some(1), Some(2)));
        assert_eq!(
            forward.1,
            (
                vec!["p0".to_owned(), "shared".to_owned()],
                vec!["p0".to_owned(), "shared".to_owned(), "top".to_owned()],
            )
        );
    }

    #[test]
    fn incident_support_predecessors_prefer_shallow_then_near_then_stable_id() {
        let mut links = vec![
            json!({"id": "p-a", "name": "P A", "layer": "physical", "source_port": "n0:a", "target_port": "n1:a", "direction": "both", "status": "up"}),
            json!({"id": "p-b", "name": "P B", "layer": "physical", "source_port": "n1:b", "target_port": "n2:b", "direction": "both", "status": "up"}),
            json!({"id": "p-z", "name": "P Z", "layer": "physical", "source_port": "n2:z", "target_port": "n3:z", "direction": "both", "status": "up"}),
            json!({"id": "p-alt", "name": "P Alt", "layer": "physical", "source_port": "n0:alt", "target_port": "n2:alt", "direction": "both", "status": "up"}),
            json!({"id": "mid-near", "name": "Mid near", "layer": "l2", "source_port": "n1:m1", "target_port": "n2:m1", "direction": "both", "status": "up", "supports": ["p-a"]}),
            json!({"id": "mid-far", "name": "Mid far", "layer": "l2", "source_port": "n2:m2", "target_port": "n3:m2", "direction": "both", "status": "up", "supports": ["p-z"]}),
            json!({"id": "mid-z", "name": "Mid Z", "layer": "l2", "source_port": "n0:mz", "target_port": "n2:mz", "direction": "both", "status": "up", "supports": ["p-alt"]}),
            json!({"id": "mid-a", "name": "Mid A", "layer": "l2", "source_port": "n0:ma", "target_port": "n1:ma", "direction": "both", "status": "up", "supports": ["p-a"]}),
            json!({"id": "top-near", "name": "Top near", "layer": "l3", "source_port": "n0:tn", "target_port": "n2:tn", "direction": "both", "status": "up", "supports": ["mid-far", "mid-near"]}),
            json!({"id": "top-tie", "name": "Top tie", "layer": "l3", "source_port": "n0:tt", "target_port": "n2:tt", "direction": "both", "status": "up", "supports": ["mid-z", "mid-a"]}),
            json!({"id": "top-shallow", "name": "Top shallow", "layer": "l3", "source_port": "n0:ts", "target_port": "n3:ts", "direction": "both", "status": "up", "supports": ["mid-near", "p-z"]}),
        ];
        let mut ports = Vec::new();
        for link in &links {
            let id = link["id"].as_str().unwrap();
            let source_port = link["source_port"].as_str().unwrap().to_owned();
            let target_port = link["target_port"].as_str().unwrap().to_owned();
            let source_node = source_port.split(':').next().unwrap().to_owned();
            let target_node = target_port.split(':').next().unwrap().to_owned();
            ports.push(
                json!({"id": source_port, "node_id": source_node, "name": id, "status": "up"}),
            );
            ports.push(
                json!({"id": target_port, "node_id": target_node, "name": id, "status": "up"}),
            );
        }
        let analyze = |ordered_links: Vec<Value>| {
            let scene = scene_from_value(json!({
                "schema_version": "1.0",
                "network_id": "incident-support-rank",
                "name": "Incident support rank",
                "nodes": [
                    {"id": "n0", "name": "N0", "layers": ["physical", "l2", "l3"]},
                    {"id": "n1", "name": "N1", "layers": ["physical", "l2", "l3"]},
                    {"id": "n2", "name": "N2", "layers": ["physical", "l2", "l3"]},
                    {"id": "n3", "name": "N3", "layers": ["physical", "l2", "l3"]}
                ],
                "ports": ports,
                "links": ordered_links
            }));
            let analysis = IncidentAnalysis::compute(
                &scene,
                IncidentSource::Node("n0".to_owned()),
                3,
                IncidentDirection::Both,
                LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
            )
            .unwrap();
            let chain = |id: &str| {
                analysis
                    .support_chain(scene.link_index(id).unwrap())
                    .unwrap()
                    .into_iter()
                    .map(|link| scene.snapshot().links[link as usize].id.clone())
                    .collect::<Vec<_>>()
            };
            (chain("top-near"), chain("top-tie"), chain("top-shallow"))
        };

        let forward = analyze(links.clone());
        links.reverse();
        let reversed = analyze(links);
        assert_eq!(forward, reversed);
        assert_eq!(
            forward,
            (
                vec!["p-a", "mid-near", "top-near"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
                vec!["p-a", "mid-a", "top-tie"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
                vec!["p-z", "top-shallow"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        );
    }

    #[test]
    fn incident_support_chains_cover_operations_evpn_and_provider_candidates() {
        let operations = operations_scene();
        let physical_only = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
        let phy_one = IncidentAnalysis::compute(
            &operations,
            IncidentSource::Link("phy-1".to_owned()),
            1,
            IncidentDirection::Both,
            physical_only,
        )
        .unwrap();
        let chain_ids = |scene: &Scene, analysis: &IncidentAnalysis, id: &str| {
            analysis
                .support_chain(scene.link_index(id).unwrap())
                .unwrap()
                .into_iter()
                .map(|link| scene.snapshot().links[link as usize].id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            chain_ids(&operations, &phy_one, "l3-office-10"),
            vec!["phy-1", "l2-vlan-10", "l3-office-10"]
        );

        let phy_two = IncidentAnalysis::compute(
            &operations,
            IncidentSource::Link("phy-2".to_owned()),
            1,
            IncidentDirection::Both,
            physical_only,
        )
        .unwrap();
        assert_eq!(
            chain_ids(&operations, &phy_two, "vpn-100"),
            vec!["phy-2", "vpn-100"]
        );

        let evpn = evpn_fabric_scene();
        let evpn_analysis = IncidentAnalysis::compute(
            &evpn,
            IncidentSource::Link("dc-spine-a-leaf-a".to_owned()),
            1,
            IncidentDirection::Both,
            physical_only,
        )
        .unwrap();
        assert_eq!(
            chain_ids(&evpn, &evpn_analysis, "dc-overlay-vtep-a"),
            vec!["dc-spine-a-leaf-a", "dc-overlay-vtep-a"]
        );
        let overlay = evpn.link_index("dc-overlay-vtep-a").unwrap();
        assert_eq!(
            evpn.datacom().link(overlay).and_then(|facts| facts.vni),
            Some(10010)
        );
        assert!(!evpn_analysis.has_support_basis(evpn.link_index("dc-keepalive").unwrap()));

        let provider = provider_wan_scene();
        let provider_analysis = IncidentAnalysis::compute(
            &provider,
            IncidentSource::Link("wan-phy-p1-p2".to_owned()),
            1,
            IncidentDirection::Both,
            physical_only,
        )
        .unwrap();
        assert_eq!(
            chain_ids(&provider, &provider_analysis, "wan-lsp-pe"),
            vec!["wan-phy-p1-p2", "wan-lsp-pe"]
        );
        let vpn = (0..provider.snapshot().links.len())
            .map(|index| index as LinkIndex)
            .find(|&index| {
                provider
                    .datacom()
                    .link(index)
                    .is_some_and(|facts| facts.kind.as_deref() == Some("vpn"))
            })
            .expect("provider VPN link exists");
        assert_eq!(
            provider_analysis.support_chain(vpn),
            Some(vec![provider.link_index("wan-phy-p1-p2").unwrap(), vpn])
        );
        let bgp = provider.link_index("wan-bgp-pe").unwrap();
        assert!(!provider_analysis.support_links.contains(&bgp));
        assert!(!provider_analysis.has_support_basis(bgp));
    }

    #[test]
    fn incident_node_paths_resolve_equal_distance_edges_by_link_then_node_id() {
        let analyze = |reverse: bool| {
            let link_order = if reverse {
                vec![
                    ("b-second", "n1", "t"),
                    ("a-second", "n9", "t"),
                    ("m2", "s", "n1"),
                    ("m1", "s", "n9"),
                    ("a-parallel", "s", "parallel"),
                    ("z-parallel", "s", "parallel"),
                ]
            } else {
                vec![
                    ("z-parallel", "s", "parallel"),
                    ("a-parallel", "s", "parallel"),
                    ("m1", "s", "n9"),
                    ("m2", "s", "n1"),
                    ("a-second", "n9", "t"),
                    ("b-second", "n1", "t"),
                ]
            };
            let node_order = if reverse {
                ["t", "parallel", "n1", "n9", "s"]
            } else {
                ["s", "n1", "n9", "t", "parallel"]
            };
            let nodes = node_order
                .into_iter()
                .map(|id| {
                    json!({
                        "id": id,
                        "name": id.to_uppercase(),
                        "tier": "unknown",
                        "status": "up",
                        "layers": ["physical"]
                    })
                })
                .collect::<Vec<_>>();
            let mut ports = Vec::new();
            let mut links = Vec::new();
            for (id, source, target) in link_order {
                let source_port = format!("{id}:source");
                let target_port = format!("{id}:target");
                ports.push(json!({
                    "id": source_port,
                    "node_id": source,
                    "name": "source",
                    "status": "up"
                }));
                ports.push(json!({
                    "id": target_port,
                    "node_id": target,
                    "name": "target",
                    "status": "up"
                }));
                links.push(json!({
                    "id": id,
                    "name": id,
                    "layer": "physical",
                    "source_port": source_port,
                    "target_port": target_port,
                    "direction": "both",
                    "status": "up"
                }));
            }
            let scene = scene_from_value(json!({
                "schema_version": "1.0",
                "network_id": "incident-stable-path",
                "name": "Incident stable path",
                "nodes": nodes,
                "ports": ports,
                "links": links
            }));
            let analysis = IncidentAnalysis::compute(
                &scene,
                IncidentSource::Node("s".to_owned()),
                2,
                IncidentDirection::Both,
                LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
            )
            .unwrap();
            let snapshot = scene.snapshot();
            let path = analysis
                .node_path(scene.node_index("t").unwrap())
                .expect("target path exists");
            let hops = path
                .hops
                .iter()
                .map(|hop| {
                    (
                        snapshot.links[hop.link as usize].id.clone(),
                        snapshot.nodes[hop.from_node as usize].id.clone(),
                        snapshot.nodes[hop.to_node as usize].id.clone(),
                    )
                })
                .collect::<Vec<_>>();
            let parallel = analysis
                .node_path(scene.node_index("parallel").unwrap())
                .expect("parallel target path exists");
            assert_eq!(parallel.hops.len(), 1);
            let parallel_link = snapshot.links[parallel.hops[0].link as usize].id.clone();
            (hops, parallel_link)
        };

        let forward = analyze(false);
        let reversed = analyze(true);
        assert_eq!(forward, reversed);
        assert_eq!(
            forward,
            (
                vec![
                    ("m1".to_owned(), "s".to_owned(), "n9".to_owned()),
                    ("a-second".to_owned(), "n9".to_owned(), "t".to_owned()),
                ],
                "a-parallel".to_owned()
            )
        );
    }

    #[test]
    fn incident_node_paths_cover_eight_hops_self_loops_and_layer_direction() {
        let mut nodes = (0..9)
            .map(|index| {
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "tier": "unknown",
                    "status": "up",
                    "layers": ["physical", "l2"]
                })
            })
            .collect::<Vec<_>>();
        nodes.reverse();
        let mut link_order = (0..8)
            .map(|index| {
                (
                    format!("l{index:02}"),
                    format!("n{index}"),
                    format!("n{}", index + 1),
                    "physical",
                    "forward",
                )
            })
            .collect::<Vec<_>>();
        link_order.push((
            "a-l2-shortcut".to_owned(),
            "n0".to_owned(),
            "n2".to_owned(),
            "l2",
            "both",
        ));
        link_order.push((
            "z-loop".to_owned(),
            "n0".to_owned(),
            "n0".to_owned(),
            "physical",
            "forward",
        ));
        let mut ports = Vec::new();
        let mut links = Vec::new();
        for (id, source, target, layer, direction) in link_order.into_iter().rev() {
            let source_port = format!("{id}:source");
            let target_port = format!("{id}:target");
            ports.push(json!({
                "id": source_port,
                "node_id": source,
                "name": "source",
                "status": "up"
            }));
            ports.push(json!({
                "id": target_port,
                "node_id": target,
                "name": "target",
                "status": "up"
            }));
            links.push(json!({
                "id": id,
                "name": id,
                "layer": layer,
                "source_port": source_port,
                "target_port": target_port,
                "direction": direction,
                "status": "up"
            }));
        }
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incident-eight-hop",
            "name": "Incident eight hop",
            "nodes": nodes,
            "ports": ports,
            "links": links
        }));
        let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
        let target = scene.node_index("n8").unwrap();
        let seven = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            7,
            IncidentDirection::Downstream,
            physical,
        )
        .unwrap();
        assert_eq!(seven.node_distances[target as usize], None);
        assert!(seven.node_path(target).is_none());

        let eight = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            8,
            IncidentDirection::Downstream,
            physical,
        )
        .unwrap();
        assert_eq!(eight.node_distances[target as usize], Some(8));
        let path = eight.node_path(target).unwrap();
        assert_eq!(
            path.hops
                .iter()
                .map(|hop| scene.snapshot().links[hop.link as usize].id.as_str())
                .collect::<Vec<_>>(),
            (0..8)
                .map(|index| format!("l{index:02}"))
                .collect::<Vec<_>>()
        );
        let source = scene.node_index("n0").unwrap();
        assert!(eight.node_path(source).unwrap().hops.is_empty());
        assert!(eight
            .neighborhood_links
            .iter()
            .any(|&link| scene.snapshot().links[link as usize].id == "z-loop"));

        let upstream = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            8,
            IncidentDirection::Upstream,
            physical,
        )
        .unwrap();
        assert_eq!(
            upstream
                .affected_links
                .iter()
                .map(|&link| scene.snapshot().links[link as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["z-loop"]
        );
        assert!(upstream
            .node_path(scene.node_index("n1").unwrap())
            .is_none());

        let l2 = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            1,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::L2_BIT),
        )
        .unwrap();
        let shortcut = l2.node_path(scene.node_index("n2").unwrap()).unwrap();
        assert_eq!(shortcut.hops.len(), 1);
        assert_eq!(
            scene.snapshot().links[shortcut.hops[0].link as usize].id,
            "a-l2-shortcut"
        );
    }

    #[test]
    fn incident_paths_honor_planes_and_keep_control_sources_endpoint_only() {
        let scene = branch_ha_scene();
        let everything = LayerMask::from_bits(0b111);
        let underlay = IncidentAnalysis::compute_filtered(
            &scene,
            IncidentSource::Node("n01".to_owned()),
            1,
            IncidentDirection::Both,
            everything,
            Some("underlay"),
        )
        .unwrap();
        let target = scene.node_index("n03").unwrap();
        let path = underlay.node_path(target).unwrap();
        assert_eq!(path.hops.len(), 1);
        assert_eq!(
            scene.snapshot().links[path.hops[0].link as usize].id,
            "br-l3-ar1-fw1"
        );

        let control_node = IncidentAnalysis::compute_filtered(
            &scene,
            IncidentSource::Node("n03".to_owned()),
            8,
            IncidentDirection::Both,
            everything,
            Some("control"),
        )
        .unwrap();
        assert!(control_node.affected_links.is_empty());
        assert!(control_node
            .node_path(scene.node_index("n07").unwrap())
            .is_none());

        let control_source = IncidentAnalysis::compute_filtered(
            &scene,
            IncidentSource::Link("br-phy-fw-hb".to_owned()),
            8,
            IncidentDirection::Both,
            everything,
            Some("control"),
        )
        .unwrap();
        assert!(control_source.source_control_only);
        assert!(control_source
            .node_path(scene.node_index("n03").unwrap())
            .unwrap()
            .hops
            .is_empty());
        assert!(control_source
            .node_path(scene.node_index("n07").unwrap())
            .unwrap()
            .hops
            .is_empty());
    }

    #[test]
    fn incident_does_not_infer_bypasses_from_snapshot_links() {
        let scene = graph_scene(
            &[Tier::Unknown; 5],
            &[(0, 1), (0, 2), (1, 3), (2, 4), (3, 4)],
        );
        let analysis = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("n0".to_owned()),
            1,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        assert!(analysis.bypass_candidates.is_empty());
        assert_eq!(analysis.affected_nodes.len(), 3);
    }

    #[test]
    fn relation_report_exposes_link_support_members() {
        let scene = sample_scene();
        let report = build_relation_report(&scene, Some(&FocusTarget::Link("vpn-100".to_owned())));
        assert_eq!(report.supports.len(), 2);
        assert_eq!(report.direct.len(), 2);
    }

    #[test]
    fn relation_report_filters_node_and_port_associations_before_limit() {
        let mut nodes = vec![json!({
            "id": "hub",
            "name": "Hub",
            "tier": "core",
            "status": "up",
            "layers": ["physical", "l2"],
            "group_id": "root"
        })];
        let mut ports = vec![json!({
            "id": "hub:p",
            "node_id": "hub",
            "name": "P0",
            "status": "up"
        })];
        let mut links = Vec::new();
        for index in 0..=200 {
            let leaf_id = format!("leaf-{index}");
            let leaf_port = format!("{leaf_id}:p");
            nodes.push(json!({
                "id": leaf_id,
                "name": leaf_id,
                "tier": "access",
                "status": "up",
                "layers": ["physical", "l2"],
                "group_id": "root"
            }));
            ports.push(json!({
                "id": leaf_port,
                "node_id": leaf_id,
                "name": "P0",
                "status": "up"
            }));
            links.push(json!({
                "id": format!("link-{index}"),
                "name": format!("Link {index}"),
                "layer": if index == 200 { "l2" } else { "physical" },
                "source_port": "hub:p",
                "target_port": leaf_port,
                "direction": "both",
                "status": "up"
            }));
        }
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "relation-limit",
            "name": "Relation limit",
            "groups": [{"id": "root", "name": "Root"}],
            "nodes": nodes,
            "ports": ports,
            "links": links
        }));

        let comprehensive = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Node("hub".to_owned())),
            ViewMode::Comprehensive,
        );
        assert_eq!(comprehensive.direct.len(), 200);
        assert!(comprehensive
            .direct
            .iter()
            .all(|item| !item.subtitle.contains("link-200")));

        let node_report = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Node("hub".to_owned())),
            ViewMode::L2,
        );
        assert_eq!(node_report.direct.len(), 1);
        assert_eq!(node_report.upstream.len(), 1);
        assert_eq!(node_report.downstream.len(), 1);
        assert!(node_report.direct[0].subtitle.contains("link-200"));

        let port_report = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Port("hub:p".to_owned())),
            ViewMode::L2,
        );
        assert_eq!(port_report.members.len(), 1);
        assert!(port_report.members[0].title.contains("link-200"));

        let node_target = FocusTarget::Node("hub".to_owned());
        let comprehensive_directory =
            RelationDirectory::for_view(&scene, &node_target, ViewMode::Comprehensive);
        assert_eq!(comprehensive_directory.total(RelationSection::Direct), 201);
        assert_eq!(
            comprehensive_directory.total(RelationSection::Upstream),
            201
        );
        assert_eq!(
            comprehensive_directory.total(RelationSection::Downstream),
            201
        );
        let direct_last_page =
            comprehensive_directory.page(&scene, RelationSection::Direct, 2, 100);
        assert_eq!(direct_last_page.len(), 1);
        assert!(direct_last_page[0].subtitle.contains("link-200"));
        assert!(comprehensive_directory
            .page(&scene, RelationSection::Direct, 3, 100)
            .is_empty());
        assert!(comprehensive_directory
            .page(&scene, RelationSection::Direct, 0, 0)
            .is_empty());
        assert!(comprehensive_directory
            .page(&scene, RelationSection::Direct, usize::MAX, 100)
            .is_empty());

        let filtered_directory = RelationDirectory::for_view(&scene, &node_target, ViewMode::L2);
        assert_eq!(filtered_directory.total(RelationSection::Direct), 1);
        assert_eq!(filtered_directory.total(RelationSection::Upstream), 1);
        assert_eq!(filtered_directory.total(RelationSection::Downstream), 1);
        let filtered_page = filtered_directory.page(&scene, RelationSection::Direct, 0, 1);
        assert_eq!(filtered_page.len(), 1);
        assert!(filtered_page[0].subtitle.contains("link-200"));
        assert!(filtered_directory
            .page(&scene, RelationSection::Direct, 1, 1)
            .is_empty());

        let port_target = FocusTarget::Port("hub:p".to_owned());
        let port_directory = RelationDirectory::for_view(&scene, &port_target, ViewMode::L2);
        assert_eq!(port_directory.total(RelationSection::Members), 1);
        assert!(
            port_directory.page(&scene, RelationSection::Members, 0, 1)[0]
                .title
                .contains("link-200")
        );

        let group_target = FocusTarget::Group("root".to_owned());
        let group_directory =
            RelationDirectory::for_view(&scene, &group_target, ViewMode::Comprehensive);
        assert_eq!(group_directory.total(RelationSection::Members), 202);
        let group_last_page = group_directory.page(&scene, RelationSection::Members, 2, 100);
        assert_eq!(group_last_page.len(), 2);
        assert!(group_last_page.last().unwrap().title.contains("leaf-200"));
    }

    #[test]
    fn relation_report_honors_layers_and_direction_for_demo_ag01() {
        let scene = operations_scene();
        let report = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Node("ag-01".to_owned())),
            ViewMode::L3,
        );
        assert_eq!(report.direct.len(), 2);
        assert_eq!(report.upstream.len(), 2);
        assert_eq!(report.downstream.len(), 1);
        assert!(report
            .upstream
            .iter()
            .all(|item| { matches!(&item.target, FocusTarget::Node(id) if id == "pe-01") }));
        assert!(report
            .upstream
            .iter()
            .any(|item| item.subtitle.contains("vpn-100")
                && item.direction == Some(topo_core::AdjacencyDirection::Reverse)));
        assert!(report.downstream.iter().all(|item| {
            item.subtitle.contains("l3-office-10")
                && item.direction == Some(topo_core::AdjacencyDirection::Both)
        }));

        let physical = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Node("ag-01".to_owned())),
            ViewMode::Physical,
        );
        assert_eq!(physical.direct.len(), 4);
        assert!(physical
            .direct
            .iter()
            .all(|item| item.subtitle.contains("phy-")));
    }

    #[test]
    fn bidirectional_relations_add_tier_context_without_inventing_flow() {
        let scene = operations_scene();
        let target = FocusTarget::Node("ag-01".to_owned());
        let directory = RelationDirectory::for_view(&scene, &target, ViewMode::Physical);
        let items = directory.page(&scene, RelationSection::Direct, 0, 20);

        let upstream = items
            .iter()
            .filter(|item| matches!(&item.target, FocusTarget::Node(id) if id == "pe-01"))
            .collect::<Vec<_>>();
        assert!(!upstream.is_empty());
        assert!(upstream.iter().all(|item| {
            item.direction == Some(topo_core::AdjacencyDirection::Both)
                && item.meta.contains("双向 · 上联")
        }));

        let downstream = items
            .iter()
            .filter(|item| {
                matches!(&item.target, FocusTarget::Node(id) if id == "as-01" || id == "as-02")
            })
            .collect::<Vec<_>>();
        assert_eq!(downstream.len(), 2);
        assert!(downstream
            .iter()
            .all(|item| item.meta.contains("双向 · 下联")));

        let pe_target = FocusTarget::Node("pe-01".to_owned());
        let pe_directory = RelationDirectory::for_view(&scene, &pe_target, ViewMode::Physical);
        let peer = pe_directory
            .page(&scene, RelationSection::Direct, 0, 20)
            .into_iter()
            .find(|item| item.subtitle.contains("phy-core-peer"))
            .expect("core peer link is present");
        assert_eq!(peer.direction, Some(topo_core::AdjacencyDirection::Both));
        assert!(peer.meta.contains("双向 · 同层"));

        let forward = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Node("ag-01".to_owned())),
            ViewMode::L3,
        )
        .upstream
        .into_iter()
        .find(|item| item.subtitle.contains("vpn-100"))
        .expect("forward VPN dependency is present");
        assert_eq!(
            forward.direction,
            Some(topo_core::AdjacencyDirection::Reverse)
        );
        assert!(forward.meta.contains("单向"));
        assert!(!forward.meta.contains("上联"));
    }

    #[test]
    fn relation_report_keeps_cross_layer_supports_followable_with_clear_labels() {
        let scene = operations_scene();
        let target = FocusTarget::Link("l2-vlan-10".to_owned());
        let l2 = build_relation_report_for_view(&scene, Some(&target), ViewMode::L2);
        assert_eq!(l2.supports.len(), 1);
        assert_eq!(l2.carriers.len(), 1);
        assert!(l2.supports[0].subtitle.contains("依赖支撑 · 物理"));
        assert!(l2.carriers[0].subtitle.contains("上层承载 · L3"));
        assert!(!l2.supports[0].subtitle.contains("流量"));
        assert!(!l2.carriers[0].subtitle.contains("流量"));

        let directory = RelationDirectory::for_view(&scene, &target, ViewMode::L2);
        assert_eq!(directory.total(RelationSection::Direct), 2);
        assert_eq!(directory.total(RelationSection::Supports), 1);
        assert_eq!(directory.total(RelationSection::Carriers), 1);
        assert!(directory.page(&scene, RelationSection::Supports, 0, 10)[0]
            .subtitle
            .contains("依赖支撑 · 物理"));
        assert!(directory.page(&scene, RelationSection::Carriers, 0, 10)[0]
            .subtitle
            .contains("上层承载 · L3"));

        let l3_supports_l2 = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Link("l3-office-10".to_owned())),
            ViewMode::L3,
        );
        assert_eq!(l3_supports_l2.supports.len(), 1);
        assert!(l3_supports_l2.supports[0]
            .subtitle
            .contains("依赖支撑 · L2"));

        let inverse = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Link("phy-1".to_owned())),
            ViewMode::Physical,
        );
        assert_eq!(inverse.carriers.len(), 2);
        assert!(inverse.carriers.iter().any(|item| {
            item.title.contains("l2-vlan-10") && item.subtitle.contains("上层承载 · L2")
        }));
        assert!(inverse.carriers.iter().any(|item| {
            item.title.contains("vpn-100") && item.subtitle.contains("上层承载 · L3")
        }));
    }

    #[test]
    fn relation_directory_pages_large_support_and_carrier_sets() {
        let mut ports = vec![
            json!({"id": "left:focus", "node_id": "left", "name": "Focus A", "status": "up"}),
            json!({"id": "right:focus", "node_id": "right", "name": "Focus B", "status": "up"}),
        ];
        for index in 0..205 {
            ports.push(json!({
                "id": format!("left:support-{index}"),
                "node_id": "left",
                "name": format!("Support {index}"),
                "status": "up"
            }));
            ports.push(json!({
                "id": format!("right:support-{index}"),
                "node_id": "right",
                "name": format!("Support {index}"),
                "status": "up"
            }));
            ports.push(json!({
                "id": format!("left:carrier-{index}"),
                "node_id": "left",
                "name": format!("Carrier {index}"),
                "status": "up"
            }));
            ports.push(json!({
                "id": format!("right:carrier-{index}"),
                "node_id": "right",
                "name": format!("Carrier {index}"),
                "status": "up"
            }));
        }

        let support_ids = (0..205)
            .map(|index| format!("support-{index}"))
            .collect::<Vec<_>>();
        let mut links = Vec::new();
        for index in 0..205 {
            links.push(json!({
                "id": format!("support-{index}"),
                "name": format!("Support {index}"),
                "layer": "physical",
                "source_port": format!("left:support-{index}"),
                "target_port": format!("right:support-{index}"),
                "direction": "both",
                "status": "up",
                "supports": []
            }));
        }
        links.push(json!({
            "id": "focus",
            "name": "Focus L2",
            "layer": "l2",
            "source_port": "left:focus",
            "target_port": "right:focus",
            "direction": "both",
            "status": "up",
            "supports": support_ids
        }));
        for index in 0..205 {
            links.push(json!({
                "id": format!("carrier-{index}"),
                "name": format!("Carrier {index}"),
                "layer": "l3",
                "source_port": format!("left:carrier-{index}"),
                "target_port": format!("right:carrier-{index}"),
                "direction": "both",
                "status": "up",
                "supports": ["focus"]
            }));
        }

        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "relation-support-pages",
            "name": "Relation support pages",
            "nodes": [
                {"id": "left", "name": "Left", "tier": "core", "status": "up", "layers": ["physical", "l2", "l3"]},
                {"id": "right", "name": "Right", "tier": "core", "status": "up", "layers": ["physical", "l2", "l3"]}
            ],
            "ports": ports,
            "links": links
        }));
        let target = FocusTarget::Link("focus".to_owned());
        let directory = RelationDirectory::for_view(&scene, &target, ViewMode::L2);

        assert_eq!(directory.total(RelationSection::Direct), 2);
        assert_eq!(directory.total(RelationSection::Supports), 205);
        assert_eq!(directory.total(RelationSection::Carriers), 205);
        let supports_tail = directory.page(&scene, RelationSection::Supports, 1, 200);
        assert_eq!(supports_tail.len(), 5);
        assert!(supports_tail.last().unwrap().title.contains("support-204"));
        let carriers_tail = directory.page(&scene, RelationSection::Carriers, 1, 200);
        assert_eq!(carriers_tail.len(), 5);
        assert!(carriers_tail.last().unwrap().title.contains("carrier-204"));

        let legacy = build_relation_report_for_view(&scene, Some(&target), ViewMode::L2);
        assert_eq!(legacy.supports.len(), 200);
        assert_eq!(legacy.carriers.len(), 200);
        assert!(legacy
            .supports
            .iter()
            .all(|item| !item.title.contains("support-204")));
        assert!(legacy
            .carriers
            .iter()
            .all(|item| !item.title.contains("carrier-204")));
    }

    #[test]
    fn branch_ha_datacom_summary_indexes_roles_levels_redundancy_and_planes() {
        let scene = branch_ha_scene();
        let summary = NetworkSummary::from_scene(&scene);
        let datacom = &summary.datacom;
        let node = |id: &str| scene.network_index().node_index(id).unwrap();
        let link = |id: &str| scene.network_index().link_index(id).unwrap();

        assert!(datacom.has_data);
        assert_eq!(datacom.solution.as_deref(), Some("branch"));
        assert_eq!(datacom.solution_label.as_deref(), Some("分支网"));
        assert_eq!(datacom.topology.as_deref(), Some("hierarchical"));
        assert_eq!(datacom.topology_label.as_deref(), Some("分层拓扑"));
        assert_eq!(datacom.domain, scene.datacom().domain);
        assert_eq!(datacom.domain.as_deref(), Some("branch"));
        assert_eq!(datacom.domain_label.as_deref(), Some("branch"));
        assert_eq!(
            datacom.semantic_issue_count(),
            scene.datacom().issue_count()
        );
        assert_eq!(datacom.semantic_issue_count(), 0);

        let ar = datacom.device_type("ar").unwrap();
        assert_eq!(ar.label, "接入路由器 (AR)");
        assert_eq!(ar.count, 2);
        assert_eq!(ar.nodes, vec![node("n02"), node("n01")]);

        let role_keys = datacom
            .roles
            .iter()
            .map(|bucket| bucket.key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            role_keys,
            vec![
                "ac",
                "collapsed_core",
                "cpe",
                "gateway",
                "access",
                "edge",
                "firewall",
                "ap",
                "server",
            ]
        );
        assert_eq!(
            datacom.role("gateway").unwrap().nodes,
            vec![node("n02"), node("n01")]
        );
        assert_eq!(datacom.role("cpe").unwrap().count, 2);

        assert_eq!(
            datacom
                .levels
                .iter()
                .map(|bucket| (bucket.order, bucket.name.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (0, "广域出口"),
                (1, "安全边界"),
                (2, "园区核心"),
                (3, "接入交换"),
                (4, "终端与无线"),
            ]
        );
        assert!(datacom
            .levels
            .iter()
            .all(|bucket| bucket.source == topo_core::datacom::LevelSource::Explicit));
        assert_eq!(datacom.levels[0].count, 2);
        assert_eq!(datacom.levels[4].count, 4);

        let redundancy = datacom
            .redundancy_group("hrp-branch-fw", Some("branch-gateway"))
            .unwrap();
        assert_eq!(redundancy.mode.as_deref(), Some("active_standby"));
        assert_eq!(redundancy.mode_label.as_deref(), Some("主备"));
        assert!(!redundancy.ambiguous);
        assert_eq!(redundancy.count, 2);
        assert_eq!(redundancy.nodes, vec![node("n07"), node("n03")]);

        let control = datacom.plane("control").unwrap();
        let mut expected_control = vec![
            link("br-phy-fw-hb"),
            link("br-l3-ac-ap1-tunnel"),
            link("br-l3-ac-ap2-tunnel"),
        ];
        expected_control.sort_unstable();
        assert_eq!(control.label, "控制面");
        assert_eq!(control.count, 3);
        assert_eq!(control.layer_counts, [1, 0, 2]);
        assert_eq!(
            control.count_for_layers(LayerMask::from_bits(
                LayerMask::PHYSICAL_BIT | LayerMask::L3_BIT
            )),
            3
        );
        assert_eq!(control.links, expected_control);
        assert!(datacom.unspecified_plane().is_none());
        assert_eq!(
            datacom
                .planes
                .iter()
                .map(|plane| plane.count)
                .sum::<usize>(),
            scene.snapshot().links.len()
        );
    }

    #[test]
    fn branch_ha_datacom_summary_indexes_ranked_link_terms() {
        let scene = branch_ha_scene();
        let summary = NetworkSummary::from_scene(&scene);
        let datacom = &summary.datacom;

        assert_eq!(
            datacom_term_rows(&datacom.protocols),
            vec![
                ("ospf", "OSPF", 1),
                ("hrp", "HRP", 1),
                ("capwap", "CAPWAP", 2),
                ("vlan", "VLAN", 5),
            ]
        );
        assert_eq!(
            datacom_term_rows(&datacom.link_kinds),
            vec![
                ("ospf", "OSPF", 1),
                ("heartbeat", "心跳", 1),
                ("trunk", "Trunk", 5),
                ("access", "Access", 1),
                ("downlink", "下联", 2),
                ("interconnect", "互联", 13),
                ("routed", "路由链路", 9),
                ("tunnel", "隧道", 2),
            ]
        );
        assert_eq!(
            datacom_term_rows(&datacom.protections),
            vec![("primary", "主用", 8), ("backup", "备用", 8)]
        );
    }

    #[test]
    fn datacom_summary_indexes_synthetic_link_terms_in_ranked_order() {
        let specs = [
            ("ospf", "OSPFv2", "routed", "primary", "underlay"),
            ("isis", "IS-IS", "interconnect", "backup", "overlay"),
            ("bgp", "BGP4", "gre", "active_standby", "转发面"),
            ("evpn", "EVPN", "evpn", "active_active", "control"),
            ("vxlan", "VXLAN", "vxlan", "ecmp", "management"),
            ("mpls", "MPLS", "mpls_lsp", "none", "tenant-plane"),
            ("ldp", "LDP", "tunnel", "primary", ""),
            ("rsvp", "RSVP-TE", "capwap", "backup", ""),
            ("vrrp", "VRRPv3", "keepalive", "active_standby", ""),
            ("hsrp", "HSRPv2", "heartbeat", "active_active", ""),
            ("hrp", "HRP", "peer_link", "ecmp", ""),
            ("mlag", "M-LAG", "lag", "none", ""),
            ("lacp", "LACP", "member", "primary", ""),
            ("bfd", "BFD", "routed", "backup", ""),
            ("ipsec", "IPsec", "access", "active_standby", ""),
            (
                "capwap-control",
                "CAPWAP Control",
                "uplink",
                "active_active",
                "",
            ),
            ("capwap-data", "CAPWAP Data", "downlink", "ecmp", ""),
            ("stp", "STP", "routed", "none", ""),
            ("rstp", "RSTP", "custom-link-kind", "vendor-protect", ""),
            ("mstp", "MSTP", "capwap_tunnel", "primary", ""),
            ("vlan", "802.1Q", "trunk", "backup", ""),
            ("dhcp", "DHCPv4", "stack", "active_standby", ""),
            ("arp", "ARP", "wireless", "active_active", ""),
            ("gre", "GRE", "gre_tunnel", "ecmp", ""),
            ("vendor", "H3C HRP", "vendor-kind", "vendor-protect", ""),
        ];

        let mut ports = Vec::new();
        let mut links = Vec::new();
        for (index, (id, protocol, kind, protection, plane)) in specs.into_iter().enumerate() {
            let source_port = format!("{id}:source");
            let target_port = format!("{id}:target");
            ports.push(json!({
                "id": source_port,
                "node_id": "a",
                "name": format!("P{index}-source"),
                "status": "up"
            }));
            ports.push(json!({
                "id": target_port,
                "node_id": "b",
                "name": format!("P{index}-target"),
                "status": "up"
            }));
            let mut datacom = json!({
                "protocol": protocol,
                "kind": kind,
                "protection": protection
            });
            if !plane.is_empty() {
                datacom["plane"] = Value::String(plane.to_owned());
            }
            links.push(json!({
                "id": id,
                "name": id,
                "layer": "physical",
                "source_port": source_port,
                "target_port": target_port,
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": datacom}
            }));
        }

        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "ranked-link-terms",
            "name": "Ranked link terms",
            "nodes": [
                {"id": "a", "name": "A", "status": "up", "layers": ["physical"]},
                {"id": "b", "name": "B", "status": "up", "layers": ["physical"]}
            ],
            "ports": ports,
            "links": links
        }));
        let summary = NetworkSummary::from_scene(&scene);
        let datacom = &summary.datacom;
        let link = |id: &str| scene.network_index().link_index(id).unwrap();

        assert_eq!(
            datacom_term_rows(&datacom.protocols),
            vec![
                ("ospf", "OSPF", 1),
                ("isis", "IS-IS", 1),
                ("bgp", "BGP", 1),
                ("evpn", "EVPN", 1),
                ("vxlan", "VXLAN", 1),
                ("mpls", "MPLS", 1),
                ("ldp", "LDP", 1),
                ("rsvp_te", "RSVP-TE", 1),
                ("vrrp", "VRRP", 1),
                ("hsrp", "HSRP", 1),
                ("hrp", "HRP", 1),
                ("mlag", "MLAG", 1),
                ("lacp", "LACP", 1),
                ("bfd", "BFD", 1),
                ("ipsec", "IPsec", 1),
                ("capwap", "CAPWAP", 2),
                ("stp", "STP", 1),
                ("rstp", "RSTP", 1),
                ("mstp", "MSTP", 1),
                ("vlan", "VLAN", 1),
                ("dhcp", "DHCP", 1),
                ("arp", "ARP", 1),
                ("gre", "GRE", 1),
                ("H3C HRP", "H3C HRP", 1),
            ]
        );
        assert_eq!(
            datacom_term_rows(&datacom.link_kinds),
            vec![
                ("evpn", "EVPN", 1),
                ("vxlan", "VXLAN", 1),
                ("mpls_lsp", "MPLS LSP", 1),
                ("capwap", "CAPWAP", 2),
                ("gre", "GRE", 2),
                ("peer_link", "Peer-Link", 1),
                ("keepalive", "Keepalive", 1),
                ("heartbeat", "心跳", 1),
                ("stack", "堆叠", 1),
                ("member", "成员链路", 1),
                ("lag", "LAG", 1),
                ("trunk", "Trunk", 1),
                ("access", "Access", 1),
                ("uplink", "上联", 1),
                ("downlink", "下联", 1),
                ("interconnect", "互联", 1),
                ("routed", "路由链路", 3),
                ("tunnel", "隧道", 1),
                ("wireless", "无线链路", 1),
                ("custom-link-kind", "custom-link-kind", 1),
                ("vendor-kind", "vendor-kind", 1),
            ]
        );
        assert_eq!(
            datacom_term_rows(&datacom.protections),
            vec![
                ("primary", "主用", 4),
                ("backup", "备用", 4),
                ("active_standby", "主备", 4),
                ("active_active", "双活", 4),
                ("ecmp", "ECMP", 4),
                ("none", "无保护", 3),
                ("vendor-protect", "vendor-protect", 2),
            ]
        );
        assert_eq!(
            datacom
                .planes
                .iter()
                .map(|bucket| (bucket.plane.as_deref(), bucket.label.as_str(), bucket.count,))
                .collect::<Vec<_>>(),
            vec![
                (Some("underlay"), "Underlay", 1),
                (Some("overlay"), "Overlay", 1),
                (Some("data"), "数据面", 1),
                (Some("control"), "控制面", 1),
                (Some("management"), "管理面", 1),
                (Some("tenant-plane"), "tenant-plane", 1),
            ]
        );

        assert_eq!(
            datacom.protocol("capwap").unwrap().links,
            vec![link("capwap-control"), link("capwap-data")]
        );
        assert_eq!(
            datacom.link_kind("capwap").unwrap().links,
            vec![link("rsvp"), link("mstp")]
        );
        assert_eq!(
            datacom.link_kind("gre").unwrap().links,
            vec![link("bgp"), link("gre")]
        );
        assert_eq!(
            datacom.protocol("H3C HRP").unwrap().links,
            vec![link("vendor")]
        );
        assert_eq!(
            datacom.link_kind("vendor-kind").unwrap().links,
            vec![link("vendor")]
        );
        assert_eq!(
            datacom.protection("vendor-protect").unwrap().links,
            vec![link("rstp"), link("vendor")]
        );
    }

    #[test]
    fn datacom_summary_surfaces_semantic_issue_count() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "datacom-issues",
            "name": "Datacom issues",
            "nodes": [
                {"id": "n0", "name": "N0", "status": "up", "layers": ["physical"]}
            ],
            "ports": [],
            "links": [],
            "extensions": {
                "cn.easytopo.datacom": {
                    "domain": 7
                }
            }
        }));
        let summary = NetworkSummary::from_scene(&scene);

        assert!(!summary.datacom.has_data);
        assert_eq!(summary.datacom.issue_count, 1);
        assert_eq!(summary.datacom.semantic_issue_count(), 1);
        assert!(summary.datacom.domain.is_none());
        assert!(summary.datacom.device_types.is_empty());
        assert!(summary.datacom.levels.is_empty());
        assert!(summary.datacom.planes.is_empty());
        assert!(summary.datacom.protocols.is_empty());
        assert!(summary.datacom.link_kinds.is_empty());
        assert!(summary.datacom.protections.is_empty());
    }

    #[test]
    fn datacom_summary_keeps_node_domains_explicit_and_distinguishes_global_domain() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "node-domains",
            "name": "Node domains",
            "nodes": [
                {
                    "id": "access-switch",
                    "name": "Access switch",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "device_type": "接入网 交换机"
                        }
                    }
                },
                {
                    "id": "access-router",
                    "name": "Access router",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "device_type": "接入网 路由器"
                        }
                    }
                },
                {
                    "id": "custom",
                    "name": "Custom domain",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "device_type": "核心网 路由器",
                            "domain": "量子域"
                        }
                    }
                },
                {
                    "id": "untyped",
                    "name": "No inferred domain",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "device_type": "router",
                            "role": "core"
                        }
                    }
                }
            ],
            "ports": [],
            "links": [],
            "extensions": {
                "cn.easytopo.datacom": {
                    "domain": "wan"
                }
            }
        }));
        let summary = NetworkSummary::from_scene(&scene);

        assert_eq!(summary.datacom.domain.as_deref(), Some("wan"));
        assert_eq!(summary.datacom.domain_label.as_deref(), Some("广域网"));
        assert_eq!(
            summary
                .datacom
                .domains
                .iter()
                .map(|bucket| {
                    (
                        bucket.key.as_str(),
                        bucket.label.as_str(),
                        bucket.count,
                        bucket
                            .nodes
                            .iter()
                            .map(|&node| scene.snapshot().nodes[node as usize].id.as_str())
                            .collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>(),
            vec![
                (
                    "access_network",
                    "接入网",
                    2,
                    vec!["access-switch", "access-router"],
                ),
                ("量子域", "量子域", 1, vec!["custom"]),
            ]
        );
    }

    #[test]
    fn empty_or_unknown_datacom_extensions_do_not_create_fake_overview_facts() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "empty-datacom",
            "name": "Empty datacom",
            "nodes": [
                {
                    "id": "n0",
                    "name": "N0",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "future_node_field": "ignored"
                        }
                    }
                }
            ],
            "ports": [
                {
                    "id": "n0:p0",
                    "node_id": "n0",
                    "name": "P0",
                    "status": "up",
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "future_port_field": true
                        }
                    }
                },
                {
                    "id": "n0:p1",
                    "node_id": "n0",
                    "name": "P1",
                    "status": "up"
                }
            ],
            "links": [
                {
                    "id": "loop",
                    "name": "Loop",
                    "layer": "physical",
                    "source_port": "n0:p0",
                    "target_port": "n0:p1",
                    "direction": "both",
                    "status": "up",
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "future_link_field": 42
                        }
                    }
                }
            ],
            "extensions": {
                "cn.easytopo.datacom": {}
            }
        }));
        let summary = NetworkSummary::from_scene(&scene);

        assert!(scene.datacom().has_data());
        assert_eq!(summary.datacom, DatacomSummary::default());
    }

    #[test]
    fn relation_directory_uses_resolved_datacom_levels_without_inventing_forward() {
        let scene = branch_ha_scene();
        let direct_items = |id: &str| {
            let target = FocusTarget::Node(id.to_owned());
            let directory = RelationDirectory::for_view(&scene, &target, ViewMode::Comprehensive);
            directory.page(&scene, RelationSection::Direct, 0, 100)
        };

        let core_down = direct_items("n04");
        let downlink = core_down
            .iter()
            .find(|item| item.subtitle.contains("br-phy-core1-acc"))
            .unwrap();
        assert_eq!(
            downlink.direction,
            Some(topo_core::AdjacencyDirection::Both)
        );
        assert!(downlink.meta.contains("双向 · 下联"));

        let access_up = direct_items("n06");
        let uplink = access_up
            .iter()
            .find(|item| item.subtitle.contains("br-phy-core1-acc"))
            .unwrap();
        assert!(uplink.meta.contains("双向 · 上联"));

        let edge_forward = direct_items("n01");
        let forward = edge_forward
            .iter()
            .find(|item| item.subtitle.contains("br-l3-ar1-fw1"))
            .unwrap();
        assert_eq!(
            forward.direction,
            Some(topo_core::AdjacencyDirection::Forward)
        );
        assert!(forward.meta.contains("单向"));
        assert!(!forward.meta.contains("上联"));
        assert!(!forward.meta.contains("下联"));

        let firewall = direct_items("n03");
        assert!(firewall
            .iter()
            .any(|item| item.subtitle.contains("br-phy-fw-hb")));
    }

    #[test]
    fn relation_hierarchy_hints_require_comparable_level_sources() {
        let incomparable = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incomparable-levels",
            "name": "Incomparable levels",
            "nodes": [
                {
                    "id": "solution-access",
                    "name": "Solution access",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {"role": "access"}
                    }
                },
                {
                    "id": "tier-access",
                    "name": "Tier access",
                    "tier": "access",
                    "status": "up",
                    "layers": ["physical"]
                }
            ],
            "ports": [
                {"id": "solution-access:p", "node_id": "solution-access", "name": "P0", "status": "up"},
                {"id": "tier-access:p", "node_id": "tier-access", "name": "P0", "status": "up"}
            ],
            "links": [
                {
                    "id": "cross-scale",
                    "name": "Cross scale",
                    "layer": "physical",
                    "source_port": "solution-access:p",
                    "target_port": "tier-access:p",
                    "direction": "both",
                    "status": "up"
                }
            ],
            "extensions": {
                "cn.easytopo.datacom": {"solution": "branch"}
            }
        }));
        let solution_node = incomparable
            .network_index()
            .node_index("solution-access")
            .unwrap();
        let tier_node = incomparable
            .network_index()
            .node_index("tier-access")
            .unwrap();
        let solution_level = incomparable
            .datacom()
            .resolve_level(solution_node, Tier::Unknown)
            .unwrap();
        let tier_level = incomparable
            .datacom()
            .resolve_level(tier_node, Tier::Access)
            .unwrap();
        assert_eq!(solution_level.source, LevelSource::SolutionRole);
        assert_eq!(solution_level.order, 5);
        assert_eq!(tier_level.source, LevelSource::BaseTier);
        assert_eq!(tier_level.order, 2);

        let directory = RelationDirectory::for_view(
            &incomparable,
            &FocusTarget::Node("solution-access".to_owned()),
            ViewMode::Physical,
        );
        let item = directory
            .page(&incomparable, RelationSection::Direct, 0, 10)
            .into_iter()
            .find(|item| item.subtitle.contains("cross-scale"))
            .unwrap();
        assert_eq!(item.direction, Some(topo_core::AdjacencyDirection::Both));
        assert!(!item.meta.contains("上联"));
        assert!(!item.meta.contains("下联"));
        assert!(!item.meta.contains("同层"));

        let explicit_custom = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "explicit-custom-levels",
            "name": "Explicit custom levels",
            "nodes": [
                {
                    "id": "explicit",
                    "name": "Explicit",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {"level": "top", "role": "gateway"}
                    }
                },
                {
                    "id": "custom",
                    "name": "Custom",
                    "tier": "core",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {"role": "access"}
                    }
                }
            ],
            "ports": [
                {"id": "explicit:p", "node_id": "explicit", "name": "P0", "status": "up"},
                {"id": "custom:p", "node_id": "custom", "name": "P0", "status": "up"}
            ],
            "links": [
                {
                    "id": "custom-scale",
                    "name": "Custom scale",
                    "layer": "physical",
                    "source_port": "explicit:p",
                    "target_port": "custom:p",
                    "direction": "both",
                    "status": "up"
                }
            ],
            "extensions": {
                "cn.easytopo.datacom": {
                    "levels": [
                        {"id": "top", "name": "Top", "order": 0, "roles": ["gateway"]},
                        {"id": "bottom", "name": "Bottom", "order": 2, "roles": ["access"]}
                    ]
                }
            }
        }));
        let explicit_item = RelationDirectory::for_view(
            &explicit_custom,
            &FocusTarget::Node("explicit".to_owned()),
            ViewMode::Physical,
        )
        .page(&explicit_custom, RelationSection::Direct, 0, 10)
        .into_iter()
        .find(|item| item.subtitle.contains("custom-scale"))
        .unwrap();
        assert!(explicit_item.meta.contains("双向 · 下联"));
        let custom_item = RelationDirectory::for_view(
            &explicit_custom,
            &FocusTarget::Node("custom".to_owned()),
            ViewMode::Physical,
        )
        .page(&explicit_custom, RelationSection::Direct, 0, 10)
        .into_iter()
        .find(|item| item.subtitle.contains("custom-scale"))
        .unwrap();
        assert!(custom_item.meta.contains("双向 · 上联"));

        let same_solution = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "same-solution-levels",
            "name": "Same solution levels",
            "nodes": [
                {
                    "id": "gateway",
                    "name": "Gateway",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {"cn.easytopo.datacom": {"role": "gateway"}}
                },
                {
                    "id": "access",
                    "name": "Access",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {"cn.easytopo.datacom": {"role": "access"}}
                }
            ],
            "ports": [
                {"id": "gateway:both", "node_id": "gateway", "name": "Both", "status": "up"},
                {"id": "access:both", "node_id": "access", "name": "Both", "status": "up"},
                {"id": "gateway:forward", "node_id": "gateway", "name": "Forward", "status": "up"},
                {"id": "access:forward", "node_id": "access", "name": "Forward", "status": "up"}
            ],
            "links": [
                {
                    "id": "both-link",
                    "name": "Both link",
                    "layer": "physical",
                    "source_port": "gateway:both",
                    "target_port": "access:both",
                    "direction": "both",
                    "status": "up"
                },
                {
                    "id": "forward-link",
                    "name": "Forward link",
                    "layer": "physical",
                    "source_port": "gateway:forward",
                    "target_port": "access:forward",
                    "direction": "forward",
                    "status": "up"
                }
            ],
            "extensions": {
                "cn.easytopo.datacom": {"solution": "branch"}
            }
        }));
        let gateway_items = RelationDirectory::for_view(
            &same_solution,
            &FocusTarget::Node("gateway".to_owned()),
            ViewMode::Physical,
        )
        .page(&same_solution, RelationSection::Direct, 0, 10);
        assert!(gateway_items
            .iter()
            .find(|item| item.subtitle.contains("both-link"))
            .unwrap()
            .meta
            .contains("双向 · 下联"));
        let gateway_forward = gateway_items
            .iter()
            .find(|item| item.subtitle.contains("forward-link"))
            .unwrap();
        assert_eq!(
            gateway_forward.direction,
            Some(topo_core::AdjacencyDirection::Forward)
        );
        assert!(!gateway_forward.meta.contains("下联"));

        let access_items = RelationDirectory::for_view(
            &same_solution,
            &FocusTarget::Node("access".to_owned()),
            ViewMode::Physical,
        )
        .page(&same_solution, RelationSection::Direct, 0, 10);
        assert!(access_items
            .iter()
            .find(|item| item.subtitle.contains("both-link"))
            .unwrap()
            .meta
            .contains("双向 · 上联"));
        let access_forward = access_items
            .iter()
            .find(|item| item.subtitle.contains("forward-link"))
            .unwrap();
        assert_eq!(
            access_forward.direction,
            Some(topo_core::AdjacencyDirection::Reverse)
        );
        assert!(!access_forward.meta.contains("上联"));
    }

    #[test]
    fn relation_directory_deduplicates_self_loops_without_losing_direction_or_ports() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "self-loop-relations",
            "name": "Self loop relations",
            "nodes": [
                {"id": "loop", "name": "Loop", "tier": "unknown", "status": "up", "layers": ["physical"]}
            ],
            "ports": [
                {"id": "loop:a", "node_id": "loop", "name": "Port A", "status": "up"},
                {"id": "loop:b", "node_id": "loop", "name": "Port B", "status": "up"}
            ],
            "links": [
                {
                    "id": "both-loop",
                    "name": "Both loop",
                    "layer": "physical",
                    "source_port": "loop:a",
                    "target_port": "loop:b",
                    "direction": "both",
                    "status": "up"
                },
                {
                    "id": "forward-loop",
                    "name": "Forward loop",
                    "layer": "physical",
                    "source_port": "loop:b",
                    "target_port": "loop:a",
                    "direction": "forward",
                    "status": "up"
                }
            ]
        }));
        let node_directory = RelationDirectory::for_view(
            &scene,
            &FocusTarget::Node("loop".to_owned()),
            ViewMode::Physical,
        );
        let direct = node_directory.page(&scene, RelationSection::Direct, 0, 10);
        assert_eq!(direct.len(), 2);
        assert_eq!(
            direct
                .iter()
                .filter(|item| item.subtitle.contains("both-loop"))
                .count(),
            1
        );
        assert_eq!(
            direct
                .iter()
                .filter(|item| item.subtitle.contains("forward-loop"))
                .count(),
            1
        );
        assert_eq!(
            direct
                .iter()
                .find(|item| item.subtitle.contains("forward-loop"))
                .unwrap()
                .direction,
            Some(topo_core::AdjacencyDirection::Forward)
        );

        let upstream = node_directory.page(&scene, RelationSection::Upstream, 0, 10);
        assert_eq!(upstream.len(), 2);
        assert!(upstream.iter().any(|item| {
            item.subtitle.contains("both-loop")
                && item.direction == Some(topo_core::AdjacencyDirection::Both)
        }));
        assert!(upstream.iter().any(|item| {
            item.subtitle.contains("forward-loop")
                && item.direction == Some(topo_core::AdjacencyDirection::Reverse)
        }));

        let downstream = node_directory.page(&scene, RelationSection::Downstream, 0, 10);
        assert_eq!(downstream.len(), 2);
        assert!(downstream.iter().any(|item| {
            item.subtitle.contains("forward-loop")
                && item.direction == Some(topo_core::AdjacencyDirection::Forward)
        }));

        let link_directory = RelationDirectory::for_view(
            &scene,
            &FocusTarget::Link("forward-loop".to_owned()),
            ViewMode::Physical,
        );
        let endpoints = link_directory.page(&scene, RelationSection::Direct, 0, 10);
        assert_eq!(endpoints.len(), 2);
        assert!(endpoints
            .iter()
            .any(|item| item.subtitle.contains("Port B")));
        assert!(endpoints
            .iter()
            .any(|item| item.subtitle.contains("Port A")));

        let port_directory = RelationDirectory::for_view(
            &scene,
            &FocusTarget::Port("loop:a".to_owned()),
            ViewMode::Physical,
        );
        let members = port_directory.page(&scene, RelationSection::Members, 0, 10);
        assert_eq!(members.len(), 2);
        assert_eq!(
            members
                .iter()
                .filter(|item| item.title.contains("both-loop"))
                .count(),
            1
        );
        assert_eq!(
            members
                .iter()
                .filter(|item| item.title.contains("forward-loop"))
                .count(),
            1
        );
    }

    #[test]
    fn relation_report_limit_counts_unique_self_loop_relations() {
        let mut nodes = vec![json!({
            "id": "loop",
            "name": "Loop",
            "tier": "unknown",
            "status": "up",
            "layers": ["physical"]
        })];
        let mut ports = vec![
            json!({"id": "loop:a", "node_id": "loop", "name": "Port A", "status": "up"}),
            json!({"id": "loop:b", "node_id": "loop", "name": "Port B", "status": "up"}),
        ];
        let mut links = vec![json!({
            "id": "self-loop",
            "name": "Self loop",
            "layer": "physical",
            "source_port": "loop:a",
            "target_port": "loop:b",
            "direction": "both",
            "status": "up"
        })];
        for index in 0..199 {
            let leaf = format!("leaf-{index}");
            let leaf_port = format!("{leaf}:p");
            nodes.push(json!({
                "id": leaf,
                "name": leaf,
                "tier": "access",
                "status": "up",
                "layers": ["physical"]
            }));
            ports.push(json!({
                "id": leaf_port,
                "node_id": leaf,
                "name": "P0",
                "status": "up"
            }));
            links.push(json!({
                "id": format!("link-{index}"),
                "name": format!("Link {index}"),
                "layer": "physical",
                "source_port": "loop:a",
                "target_port": leaf_port,
                "direction": "both",
                "status": "up"
            }));
        }
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "self-loop-limit",
            "name": "Self loop limit",
            "nodes": nodes,
            "ports": ports,
            "links": links
        }));

        let report = build_relation_report_for_view(
            &scene,
            Some(&FocusTarget::Node("loop".to_owned())),
            ViewMode::Physical,
        );
        assert_eq!(report.direct.len(), MAX_RELATION_ITEMS);
        assert_eq!(
            report
                .direct
                .iter()
                .filter(|item| item.subtitle.contains("self-loop"))
                .count(),
            1
        );
        assert!(report
            .direct
            .iter()
            .any(|item| item.subtitle.contains("link-198")));
    }

    #[test]
    fn evpn_fabric_blocks_keepalive_but_keeps_peer_link_and_overlay_support() {
        let scene = evpn_fabric_scene();
        let summary = NetworkSummary::from_scene(&scene);
        let datacom = &summary.datacom;
        let node = |id: &str| scene.network_index().node_index(id).unwrap();
        let link = |id: &str| scene.network_index().link_index(id).unwrap();

        assert_eq!(datacom.solution.as_deref(), Some("evpn_vxlan"));
        assert_eq!(datacom.solution_label.as_deref(), Some("EVPN/VXLAN"));
        assert_eq!(datacom.topology.as_deref(), Some("clos"));
        assert_eq!(datacom.topology_label.as_deref(), Some("Clos"));
        assert_eq!(datacom.domain.as_deref(), Some("data_center"));
        assert_eq!(datacom.domain_label.as_deref(), Some("数据中心"));
        assert_eq!(summary.classification.kind, NetworkKind::Mixed);

        let redundancy = datacom
            .redundancy_group("mlag-leaf-pair", Some("server-leaf"))
            .unwrap();
        assert_eq!(redundancy.mode_label.as_deref(), Some("双活"));
        assert_eq!(redundancy.nodes, vec![node("e06"), node("e05")]);

        let all_layers = LayerMask::from_bits(0b111);
        let keepalive = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("dc-keepalive".to_owned()),
            4,
            IncidentDirection::Both,
            all_layers,
        )
        .unwrap();
        assert!(keepalive.source_control_only);
        assert_eq!(
            keepalive
                .affected_nodes
                .iter()
                .map(|&index| scene.snapshot().nodes[index as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["e05", "e06"]
        );
        assert_eq!(keepalive.affected_links, vec![link("dc-keepalive")]);
        assert!(keepalive.affected_business_links.is_empty());
        assert!(keepalive.neighborhood_links.is_empty());
        assert!(keepalive.support_links.is_empty());
        assert!(keepalive.boundary_nodes.is_empty());

        let management = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("dc-keepalive-phy".to_owned()),
            1,
            IncidentDirection::Both,
            all_layers,
        )
        .unwrap();
        assert!(management.source_control_only);
        assert_eq!(management.affected_links, vec![link("dc-keepalive-phy")]);

        let peer_link = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("dc-peer-link".to_owned()),
            1,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::L2_BIT),
        )
        .unwrap();
        assert!(!peer_link.source_control_only);
        assert_eq!(peer_link.affected_links, vec![link("dc-peer-link")]);
        assert_eq!(
            peer_link.affected_business_links,
            vec![link("dc-peer-link")]
        );

        let overlay_support = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("dc-spine-a-leaf-a".to_owned()),
            1,
            IncidentDirection::Both,
            LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        )
        .unwrap();
        assert!(!overlay_support.source_control_only);
        assert!(overlay_support
            .support_links
            .contains(&link("dc-overlay-vtep-a")));
        assert!(overlay_support
            .support_links
            .contains(&link("dc-peer-link")));
        assert!(!overlay_support
            .neighborhood_links
            .contains(&link("dc-overlay-vtep-a")));
        assert!(overlay_support
            .affected_business_links
            .contains(&link("dc-overlay-vtep-a")));
        assert!(overlay_support
            .affected_business_links
            .contains(&link("dc-peer-link")));
        assert!(!overlay_support
            .affected_business_links
            .contains(&link("dc-keepalive")));

        let node_incident = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("e05".to_owned()),
            2,
            IncidentDirection::Both,
            all_layers,
        )
        .unwrap();
        assert!(!node_incident.affected_links.contains(&link("dc-keepalive")));
        assert!(!node_incident
            .affected_links
            .contains(&link("dc-keepalive-phy")));
    }

    #[test]
    fn provider_wan_keeps_declared_solution_separate_and_blocks_control_support() {
        let scene = provider_wan_scene();
        let summary = NetworkSummary::from_scene(&scene);
        let datacom = &summary.datacom;
        let link_by_port = |port: &str| {
            scene
                .snapshot()
                .links
                .iter()
                .position(|link| link.source_port == port)
                .unwrap() as LinkIndex
        };

        assert_eq!(summary.classification.kind, NetworkKind::Mesh);
        assert_eq!(
            datacom.solution.as_deref(),
            Some(scene.datacom().solution.as_deref().unwrap())
        );
        assert_eq!(
            datacom.solution_label,
            scene
                .datacom()
                .solution
                .as_deref()
                .map(topo_core::datacom::solution_label)
        );
        assert_eq!(datacom.topology.as_deref(), Some("dual_homing"));
        assert_eq!(datacom.topology_label.as_deref(), Some("双归属"));
        assert_eq!(datacom.domain.as_deref(), Some("wan"));
        assert_eq!(datacom.domain_label.as_deref(), Some("广域网"));
        let core = datacom
            .domains
            .iter()
            .find(|bucket| bucket.key == "core_network")
            .expect("provider WAN core network domain");
        let access = datacom
            .domains
            .iter()
            .find(|bucket| bucket.key == "access_network")
            .expect("provider WAN access network domain");
        assert_eq!((core.label.as_str(), core.count), ("核心网", 4));
        assert_eq!((access.label.as_str(), access.count), ("接入网", 2));
        let mut core_ids = core
            .nodes
            .iter()
            .map(|&node| scene.snapshot().nodes[node as usize].id.as_str())
            .collect::<Vec<_>>();
        core_ids.sort_unstable();
        assert_eq!(core_ids, vec!["w01", "w02", "w05", "w06"]);
        let mut access_ids = access
            .nodes
            .iter()
            .map(|&node| scene.snapshot().nodes[node as usize].id.as_str())
            .collect::<Vec<_>>();
        access_ids.sort_unstable();
        assert_eq!(access_ids, vec!["w03", "w04"]);
        assert_eq!(
            datacom
                .levels
                .iter()
                .map(|bucket| bucket.order)
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(datacom
            .levels
            .iter()
            .all(|bucket| bucket.source == topo_core::datacom::LevelSource::SolutionRole));

        let underlay = datacom.plane("underlay").unwrap();
        let control = datacom.plane("control").unwrap();
        let overlay = datacom.plane("overlay").unwrap();
        assert_eq!((underlay.count, control.count, overlay.count), (10, 1, 1));
        assert_eq!(control.links, vec![link_by_port("w01:bgp0")]);
        assert_eq!(overlay.links.len(), 1);

        let bgp = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("wan-bgp-pe".to_owned()),
            2,
            IncidentDirection::Both,
            LayerMask::from_bits(0b111),
        )
        .unwrap();
        assert!(bgp.source_control_only);
        assert_eq!(bgp.affected_links, vec![link_by_port("w01:bgp0")]);
        assert!(bgp.affected_business_links.is_empty());

        let physical_seed = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("wan-phy-p1-p2".to_owned()),
            1,
            IncidentDirection::Both,
            LayerMask::from_bits(0b111),
        )
        .unwrap();
        let lsp = link_by_port("w01:mpls0");
        let vpn = link_by_port("w03:vpn0");
        let bgp = link_by_port("w01:bgp0");
        assert!(physical_seed.support_links.contains(&lsp));
        assert!(physical_seed.support_links.contains(&vpn));
        assert!(!physical_seed.support_links.contains(&bgp));
        assert!(physical_seed.affected_business_links.contains(&lsp));
        assert!(physical_seed.affected_business_links.contains(&vpn));
        assert!(!physical_seed.affected_business_links.contains(&bgp));
        assert!(!physical_seed.neighborhood_links.contains(&lsp));
        assert!(!physical_seed.neighborhood_links.contains(&vpn));
        assert_eq!(physical_seed.link_distances[vpn as usize], Some(1));
        assert_eq!(physical_seed.support_depths[vpn as usize], Some(1));
        assert_eq!(
            physical_seed
                .support_only_nodes
                .iter()
                .map(|&index| scene.snapshot().nodes[index as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["w03", "w04"]
        );
        assert_eq!(
            physical_seed.support_only_groups,
            vec!["grp-site-a", "grp-site-b"]
        );
        for id in ["w03", "w04"] {
            let node = scene.network_index().node_index(id).unwrap() as usize;
            assert_eq!(physical_seed.node_distances[node], None);
        }
        for port in ["w01:10ge1", "w02:10ge1", "w01:10ge2", "w02:10ge2"] {
            let ce_link = link_by_port(port);
            assert!(!physical_seed.affected_links.contains(&ce_link));
        }
    }

    #[test]
    fn parallel_link_directory_groups_by_actual_endpoints_and_layer_pages_beyond_200() {
        let mut nodes = vec![json!({
            "id": "left",
            "name": "Left",
            "tier": "unknown",
            "status": "up",
            "layers": ["physical", "l2"]
        })];
        let mut ports = Vec::new();
        let mut links = Vec::new();
        for right in ["right", "other"] {
            nodes.push(json!({
                "id": right,
                "name": right,
                "tier": "unknown",
                "status": "up",
                "layers": ["physical", "l2"]
            }));
        }
        for index in 0..205 {
            let left_port = format!("left:physical-{index}");
            let right_port = format!("right:physical-{index}");
            ports.push(json!({
                "id": left_port,
                "node_id": "left",
                "name": left_port,
                "status": "up"
            }));
            ports.push(json!({
                "id": right_port,
                "node_id": "right",
                "name": right_port,
                "status": "up"
            }));
            links.push(json!({
                "id": format!("parallel-{index}"),
                "name": format!("Parallel {index}"),
                "layer": "physical",
                "source_port": left_port,
                "target_port": right_port,
                "direction": "both",
                "status": "up"
            }));
        }
        for index in 0..2 {
            let left_port = format!("left:l2-{index}");
            let right_port = format!("right:l2-{index}");
            ports.push(json!({
                "id": left_port,
                "node_id": "left",
                "name": left_port,
                "status": "up"
            }));
            ports.push(json!({
                "id": right_port,
                "node_id": "right",
                "name": right_port,
                "status": "up"
            }));
            links.push(json!({
                "id": format!("l2-{index}"),
                "name": format!("L2 {index}"),
                "layer": "l2",
                "source_port": left_port,
                "target_port": right_port,
                "direction": "both",
                "status": "up"
            }));
        }
        ports.push(json!({
            "id": "left:other",
            "node_id": "left",
            "name": "Other left",
            "status": "up"
        }));
        ports.push(json!({
            "id": "other:left",
            "node_id": "other",
            "name": "Other right",
            "status": "up"
        }));
        links.push(json!({
            "id": "other-single",
            "name": "Other single",
            "layer": "physical",
            "source_port": "left:other",
            "target_port": "other:left",
            "direction": "both",
            "status": "up"
        }));

        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "parallel-pages",
            "name": "Parallel pages",
            "nodes": nodes,
            "ports": ports,
            "links": links
        }));
        let node_directory = RelationDirectory::for_view(
            &scene,
            &FocusTarget::Node("left".to_owned()),
            ViewMode::Comprehensive,
        );
        assert_eq!(node_directory.parallel_group_total(), 2);
        assert_eq!(node_directory.parallel_total(), 207);
        let groups = node_directory.parallel_group_page(0, 1);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].layer, Layer::Physical);
        assert_eq!(groups[0].count(), 205);
        let layer_group = node_directory.parallel_group_page(1, 1);
        assert_eq!(layer_group[0].layer, Layer::L2);
        assert_eq!(layer_group[0].count(), 2);

        let tail = node_directory.parallel_page(&scene, 2, 100);
        assert_eq!(tail.len(), 7);
        assert!(tail.last().unwrap().title.contains("l2-1"));
        assert!(node_directory.parallel_page(&scene, 3, 100).is_empty());

        let physical_directory = RelationDirectory::for_view(
            &scene,
            &FocusTarget::Link("parallel-0".to_owned()),
            ViewMode::Comprehensive,
        );
        assert_eq!(physical_directory.parallel_group_total(), 1);
        assert_eq!(physical_directory.parallel_total(), 204);
        let peers = physical_directory.parallel_group_page(0, 1);
        assert_eq!(peers[0].layer, Layer::Physical);
        assert!(!peers[0]
            .links
            .contains(&scene.link_index("parallel-0").unwrap()));
        assert_eq!(physical_directory.parallel_page(&scene, 1, 200).len(), 4);

        let l2_directory = RelationDirectory::for_view(
            &scene,
            &FocusTarget::Link("l2-0".to_owned()),
            ViewMode::Comprehensive,
        );
        assert_eq!(l2_directory.parallel_group_total(), 1);
        assert_eq!(l2_directory.parallel_total(), 1);
        assert_eq!(l2_directory.parallel_group_page(0, 1)[0].layer, Layer::L2);
    }

    #[test]
    fn incident_boundary_dependencies_follow_direction_and_radius() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "directed-boundary",
            "name": "Directed boundary",
            "nodes": [
                {"id": "a", "name": "A", "tier": "unknown", "status": "up", "layers": ["physical"]},
                {"id": "b", "name": "B", "tier": "unknown", "status": "up", "layers": ["physical"]},
                {"id": "c", "name": "C", "tier": "unknown", "status": "up", "layers": ["physical"]}
            ],
            "ports": [
                {"id": "a:out", "node_id": "a", "name": "Out", "status": "up"},
                {"id": "b:in", "node_id": "b", "name": "In", "status": "up"},
                {"id": "b:out", "node_id": "b", "name": "Out", "status": "up"},
                {"id": "c:in", "node_id": "c", "name": "In", "status": "up"}
            ],
            "links": [
                {"id": "ab", "name": "A to B", "layer": "physical", "source_port": "a:out", "target_port": "b:in", "direction": "forward", "status": "up"},
                {"id": "bc", "name": "B to C", "layer": "physical", "source_port": "b:out", "target_port": "c:in", "direction": "forward", "status": "up"}
            ]
        }));
        let layers = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);

        let downstream = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("a".to_owned()),
            1,
            IncidentDirection::Downstream,
            layers,
        )
        .unwrap();
        assert_eq!(
            downstream
                .boundary_nodes
                .iter()
                .map(|&index| scene.snapshot().nodes[index as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["b"]
        );
        assert!(downstream.upstream_dependencies.is_empty());
        assert_eq!(
            downstream
                .downstream_dependencies
                .iter()
                .map(|&index| scene.snapshot().links[index as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["bc"]
        );

        let upstream = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("c".to_owned()),
            1,
            IncidentDirection::Upstream,
            layers,
        )
        .unwrap();
        assert_eq!(
            upstream
                .boundary_nodes
                .iter()
                .map(|&index| scene.snapshot().nodes[index as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["b"]
        );
        assert_eq!(
            upstream
                .upstream_dependencies
                .iter()
                .map(|&index| scene.snapshot().links[index as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["ab"]
        );
        assert!(upstream.downstream_dependencies.is_empty());
    }

    #[test]
    fn circular_layout_is_finite_for_every_node() {
        let scene = sample_scene();
        let positions = circular_positions(scene.snapshot());
        assert_eq!(positions.len(), scene.node_count());
        assert!(positions.iter().all(|position| position.is_finite()));
    }
}
