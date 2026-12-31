use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, space, text, Column, Row};
use iced::{Alignment, Element, Length};
use topo_core::datacom::{
    canonical_redundancy_mode, canonical_redundancy_state, control_role_label, device_type_label,
    domain_label, link_kind_label, plane_label, protection_label, protocol_label,
    redundancy_mode_label, redundancy_state_label, role_label, solution_label, topology_label,
    DatacomIssueKind,
};
use topo_core::{LinkIndex, NodeIndex, PortIndex, Status};
use topo_render::Scene;

use super::{
    layer_label_cn, link_icon, page_bounds, pager_row, status_bg, status_text, tier_label,
    AppState, Message, PanelPage,
};
use crate::analysis::{AnomalyRef, FocusTarget, NetworkKind, NetworkSummary};
use crate::icons::Icon;
use crate::ui;

const ANOMALY_PAGE_SIZE: usize = 3;
const OVERVIEW_ISSUE_PAGE_SIZE: usize = super::PANEL_PAGE_SIZE;
const DATACOM_OVERVIEW_NAME_LIMIT: usize = 4;
const DATACOM_OVERVIEW_BUCKET_LIMIT: usize = 8;
const DATACOM_OVERVIEW_LEVEL_LIMIT: usize = 8;
const DATACOM_OVERVIEW_REDUNDANCY_LIMIT: usize = 6;
const DATACOM_OVERVIEW_PLANE_LIMIT: usize = 6;
const DATACOM_OVERVIEW_TERM_LIMIT: usize = 8;
pub(super) const REDUNDANCY_PARTNER_PAGE_SIZE: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ClassificationView {
    pub(super) declared: bool,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) domain: Option<String>,
    pub(super) heuristic: NetworkKind,
    pub(super) confidence: &'static str,
    pub(super) evidence: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DatacomOverviewBucket {
    pub(super) label: String,
    pub(super) count: usize,
    pub(super) names: Vec<String>,
    pub(super) omitted_names: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DatacomOverviewLevel {
    pub(super) order: u64,
    pub(super) name: String,
    pub(super) count: usize,
    pub(super) source: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DatacomOverviewRedundancy {
    pub(super) group_id: String,
    pub(super) scope: String,
    pub(super) mode: String,
    pub(super) count: usize,
    pub(super) ambiguous: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DatacomOverviewPlane {
    pub(super) label: String,
    pub(super) count: usize,
    pub(super) layer_counts: [usize; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DatacomOverviewTerm {
    pub(super) label: String,
    pub(super) count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DatacomOverviewView {
    pub(super) has_data: bool,
    pub(super) solution: Option<String>,
    pub(super) topology: Option<String>,
    pub(super) root_domain: Option<String>,
    pub(super) device_types: Vec<DatacomOverviewBucket>,
    pub(super) device_type_total: usize,
    pub(super) roles: Vec<DatacomOverviewBucket>,
    pub(super) role_total: usize,
    pub(super) levels: Vec<DatacomOverviewLevel>,
    pub(super) level_total: usize,
    pub(super) redundancy_groups: Vec<DatacomOverviewRedundancy>,
    pub(super) redundancy_group_total: usize,
    pub(super) planes: Vec<DatacomOverviewPlane>,
    pub(super) plane_total: usize,
    pub(super) protocols: Vec<DatacomOverviewTerm>,
    pub(super) protocol_total: usize,
    pub(super) link_kinds: Vec<DatacomOverviewTerm>,
    pub(super) link_kind_total: usize,
    pub(super) protections: Vec<DatacomOverviewTerm>,
    pub(super) protection_total: usize,
    pub(super) issue_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct AnomalyRow {
    pub(super) target: FocusTarget,
    pub(super) icon: Icon,
    pub(super) title: String,
    pub(super) detail: String,
    pub(super) full_detail: String,
    pub(super) status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FactRow {
    pub(super) label: &'static str,
    pub(super) value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PartnerNode {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RedundancyCard {
    pub(super) group_id: String,
    pub(super) scope: String,
    pub(super) protocol: String,
    pub(super) mode: String,
    pub(super) state: String,
    pub(super) control_role: String,
    pub(super) ambiguous: bool,
    pub(super) partner_total: usize,
    pub(super) partners: Vec<PartnerNode>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct AnomalyCounts {
    pub(super) total: usize,
    pub(super) down: usize,
    pub(super) degraded: usize,
    pub(super) unknown: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DatacomIssueRow {
    pub(super) kind: &'static str,
    pub(super) path: String,
    pub(super) message: String,
}

pub(super) fn classification_view(summary: &NetworkSummary) -> ClassificationView {
    let datacom = &summary.datacom;
    let solution_title = datacom.solution.as_deref().map(solution_label);
    let topology_title = datacom.topology.as_deref().map(topology_label);
    let declared_domain = datacom
        .domain
        .as_deref()
        .and_then(|domain| declared_domain_label(domain, datacom.solution.as_deref()));
    let declared = solution_title.is_some() || topology_title.is_some();
    let title = if declared {
        solution_title
            .clone()
            .or_else(|| topology_title.clone())
            .unwrap_or_default()
    } else {
        super::network_kind_label(summary.classification.kind).to_owned()
    };
    let subtitle = if declared {
        if solution_title.is_some() {
            topology_title.as_deref().map_or_else(
                || "包内声明".to_owned(),
                |topology| format!("包内声明 · {topology}"),
            )
        } else {
            "包内声明".to_owned()
        }
    } else {
        format!(
            "按图推断 · 置信度 {}",
            summary.classification.confidence.label()
        )
    };
    ClassificationView {
        declared,
        title,
        subtitle,
        domain: declared_domain,
        heuristic: summary.classification.kind,
        confidence: summary.classification.confidence.label(),
        evidence: summary.classification.evidence.clone(),
    }
}

fn declared_domain_label(domain: &str, solution: Option<&str>) -> Option<String> {
    if solution.is_some_and(|solution| solution == domain) {
        return None;
    }
    let label = normalized_domain_label(domain);
    if solution.is_some_and(|solution| solution_label(solution) == label) {
        return None;
    }
    Some(label)
}

fn normalized_domain_label(domain: &str) -> String {
    match domain {
        "dual_center" => "双中心".to_owned(),
        "branch" => solution_label("branch"),
        _ => domain_label(domain),
    }
}

pub(super) fn datacom_overview_view(
    scene: &Scene,
    summary: &NetworkSummary,
) -> DatacomOverviewView {
    let datacom = &summary.datacom;
    let snapshot = scene.snapshot();
    let buckets = |source: &[crate::analysis::DatacomNodeBucket]| {
        source
            .iter()
            .take(DATACOM_OVERVIEW_BUCKET_LIMIT)
            .map(|bucket| {
                let names = bucket
                    .nodes
                    .iter()
                    .take(DATACOM_OVERVIEW_NAME_LIMIT)
                    .filter_map(|index| snapshot.nodes.get(*index as usize))
                    .map(|node| node.name.clone())
                    .collect::<Vec<_>>();
                let omitted_names = bucket.count.saturating_sub(names.len());
                DatacomOverviewBucket {
                    label: bucket.label.clone(),
                    count: bucket.count,
                    names,
                    omitted_names,
                }
            })
            .collect::<Vec<_>>()
    };
    let terms = |source: &[crate::analysis::DatacomLinkTermBucket]| {
        source
            .iter()
            .take(DATACOM_OVERVIEW_TERM_LIMIT)
            .map(|bucket| DatacomOverviewTerm {
                label: bucket.label.clone(),
                count: bucket.count,
            })
            .collect::<Vec<_>>()
    };

    DatacomOverviewView {
        has_data: datacom.has_data,
        solution: datacom.solution.as_deref().map(solution_label),
        topology: datacom.topology.as_deref().map(topology_label),
        root_domain: datacom.domain.as_deref().map(normalized_domain_label),
        device_types: buckets(&datacom.device_types),
        device_type_total: datacom.device_types.len(),
        roles: buckets(&datacom.roles),
        role_total: datacom.roles.len(),
        levels: datacom
            .levels
            .iter()
            .take(DATACOM_OVERVIEW_LEVEL_LIMIT)
            .map(|level| DatacomOverviewLevel {
                order: level.order,
                name: level.name.clone(),
                count: level.count,
                source: level.source_label.clone(),
            })
            .collect(),
        level_total: datacom.levels.len(),
        redundancy_groups: datacom
            .redundancy_groups
            .iter()
            .take(DATACOM_OVERVIEW_REDUNDANCY_LIMIT)
            .map(|group| DatacomOverviewRedundancy {
                group_id: group.group_id.clone(),
                scope: group.scope.clone().unwrap_or_else(|| "未声明".to_owned()),
                mode: group
                    .mode_label
                    .clone()
                    .unwrap_or_else(|| "未声明".to_owned()),
                count: group.count,
                ambiguous: group.ambiguous,
            })
            .collect(),
        redundancy_group_total: datacom.redundancy_groups.len(),
        planes: datacom
            .planes
            .iter()
            .take(DATACOM_OVERVIEW_PLANE_LIMIT)
            .map(|plane| DatacomOverviewPlane {
                label: plane.label.clone(),
                count: plane.count,
                layer_counts: plane.layer_counts,
            })
            .collect(),
        plane_total: datacom.planes.len(),
        protocols: terms(&datacom.protocols),
        protocol_total: datacom.protocols.len(),
        link_kinds: terms(&datacom.link_kinds),
        link_kind_total: datacom.link_kinds.len(),
        protections: terms(&datacom.protections),
        protection_total: datacom.protections.len(),
        issue_count: datacom.semantic_issue_count(),
    }
}

pub(super) fn datacom_overview_section(
    scene: &Scene,
    summary: &NetworkSummary,
) -> Option<Element<'static, Message>> {
    let view = datacom_overview_view(scene, summary);
    if !view.has_data && view.issue_count == 0 {
        return None;
    }

    let mut children: Vec<Element<'static, Message>> = vec![super::section_line(
        "数通声明",
        if view.issue_count == 0 {
            "结构完整".to_owned()
        } else {
            format!("{} 个问题", view.issue_count)
        },
    )];
    if let Some(solution) = view.solution {
        children.push(super::detail_kv("网络方案", solution));
    }
    if let Some(topology) = view.topology {
        children.push(super::detail_kv("组网拓扑", topology));
    }
    if let Some(domain) = view.root_domain {
        children.push(super::detail_kv("根域", domain));
    }
    if view.has_data {
        children.push(super::detail_kv(
            "声明问题",
            if view.issue_count == 0 {
                "无".to_owned()
            } else {
                format!("{} 项", view.issue_count)
            },
        ));
    }
    children.extend(overview_buckets_section(
        "设备类型",
        "类",
        "台",
        view.device_types,
        view.device_type_total,
    ));
    children.extend(overview_buckets_section(
        "角色",
        "类",
        "台",
        view.roles,
        view.role_total,
    ));

    if view.level_total > 0 {
        children.push(super::section_line(
            "层级",
            format!("{} 层", view.level_total),
        ));
        let omitted = view.level_total.saturating_sub(view.levels.len());
        for level in view.levels {
            children.push(overview_note_card(
                format!("{} · {}", level.order, level.name),
                format!("{} 台 · 来源 {}", level.count, level.source),
                false,
            ));
        }
        if omitted > 0 {
            children.push(super::muted_note(format!(
                "另有 {omitted} 项，可在网元导航查看"
            )));
        }
    }

    if view.redundancy_group_total > 0 {
        children.push(super::section_line(
            "冗余组",
            format!("{} 组", view.redundancy_group_total),
        ));
        let omitted = view
            .redundancy_group_total
            .saturating_sub(view.redundancy_groups.len());
        for group in view.redundancy_groups {
            children.push(overview_note_card(
                group.group_id,
                format!(
                    "{} · {} · {} 台{}",
                    group.scope,
                    group.mode,
                    group.count,
                    if group.ambiguous {
                        " · 歧义待核"
                    } else {
                        ""
                    }
                ),
                group.ambiguous,
            ));
        }
        if omitted > 0 {
            children.push(super::muted_note(format!(
                "另有 {omitted} 项，可在网元导航查看"
            )));
        }
    }

    if view.plane_total > 0 {
        children.push(super::section_line(
            "承载平面",
            format!("{} 个", view.plane_total),
        ));
        let omitted = view.plane_total.saturating_sub(view.planes.len());
        for plane in view.planes {
            let mut layer_parts = Vec::new();
            for (label, count) in [
                ("物理", plane.layer_counts[0]),
                ("L2", plane.layer_counts[1]),
                ("L3", plane.layer_counts[2]),
            ] {
                if count > 0 {
                    layer_parts.push(format!("{label} {count}"));
                }
            }
            let detail = if layer_parts.is_empty() {
                format!("{} 条链路", plane.count)
            } else {
                format!("{} 条 · {}", plane.count, layer_parts.join(" / "))
            };
            children.push(overview_note_card(plane.label, detail, false));
        }
        if omitted > 0 {
            children.push(super::muted_note(format!(
                "另有 {omitted} 项，可在网元导航查看"
            )));
        }
    }

    children.extend(overview_terms_section(
        "协议",
        "种",
        view.protocols,
        view.protocol_total,
    ));
    children.extend(overview_terms_section(
        "链路类型",
        "类",
        view.link_kinds,
        view.link_kind_total,
    ));
    children.extend(overview_terms_section(
        "保护方式",
        "类",
        view.protections,
        view.protection_total,
    ));

    Some(
        Column::with_children(children)
            .spacing(6)
            .width(Length::Fill)
            .into(),
    )
}

fn overview_buckets_section(
    heading: &'static str,
    category_unit: &'static str,
    count_unit: &'static str,
    buckets: Vec<DatacomOverviewBucket>,
    total: usize,
) -> Vec<Element<'static, Message>> {
    if buckets.is_empty() {
        return Vec::new();
    }
    let omitted = total.saturating_sub(buckets.len());
    let mut children = vec![super::section_line(
        heading,
        if total == 1 {
            format!("1 {category_unit}")
        } else {
            format!("{total} {category_unit}")
        },
    )];
    for bucket in buckets {
        let detail = if bucket.names.is_empty() {
            format!("{} {count_unit}", bucket.count)
        } else if bucket.omitted_names > 0 {
            format!(
                "{} {count_unit} · 前 {} {count_unit}：{}；另 {} {count_unit}",
                bucket.count,
                bucket.names.len(),
                bucket.names.join("、"),
                bucket.omitted_names
            )
        } else {
            format!(
                "{} {count_unit} · {}",
                bucket.count,
                bucket.names.join("、")
            )
        };
        children.push(overview_note_card(bucket.label, detail, false));
    }
    if omitted > 0 {
        children.push(super::muted_note(format!(
            "另有 {omitted} 项，可在网元导航查看"
        )));
    }
    children
}

fn overview_terms_section(
    heading: &'static str,
    category_unit: &'static str,
    terms: Vec<DatacomOverviewTerm>,
    total: usize,
) -> Vec<Element<'static, Message>> {
    if total == 0 || terms.is_empty() {
        return Vec::new();
    }
    let omitted = total.saturating_sub(terms.len());
    let mut children = vec![super::section_line(
        heading,
        format!("{total} {category_unit}"),
    )];
    children.extend(terms.into_iter().map(overview_term_row));
    if omitted > 0 {
        children.push(super::muted_note(format!(
            "另有 {omitted} {category_unit}未显示（共 {total} {category_unit}）"
        )));
    }
    children
}

fn overview_term_row(term: DatacomOverviewTerm) -> Element<'static, Message> {
    container(
        row![
            text(term.label)
                .size(12)
                .color(ui::TEXT)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
            text(format!("{} 条", term.count))
                .size(11)
                .font(ui::medium_font())
                .color(ui::TEXT_SECONDARY),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([5, 7])
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn overview_note_card(title: String, detail: String, warning: bool) -> Element<'static, Message> {
    container(
        Column::with_children(vec![
            row![
                text(title)
                    .size(12)
                    .font(ui::semibold_font())
                    .color(ui::TEXT)
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                if warning {
                    ui::badge("待核", status_bg(Status::Degraded), ui::DEGRADED)
                } else {
                    space::horizontal().width(Length::Fixed(1.0)).into()
                },
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            text(detail)
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(2)
        .width(Length::Fill),
    )
    .padding(7)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

pub(super) fn classification_summary(
    state: &AppState,
    summary: &NetworkSummary,
) -> Element<'static, Message> {
    let display = classification_view(summary);
    let mut children: Vec<Element<'static, Message>> = vec![row![
        container(ui::icon(
            if display.declared {
                Icon::Network
            } else {
                super::network_kind_icon(display.heuristic)
            },
            16.0,
            ui::PRIMARY
        ))
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .center_x(Length::Fixed(28.0))
        .center_y(Length::Fixed(28.0))
        .style(|_| ui::result_icon_style()),
        Column::with_children(vec![
            text(display.title)
                .size(14)
                .font(ui::semibold_font())
                .color(ui::TEXT)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
            text(display.subtitle)
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(1)
        .width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()];
    if let Some(domain) = display.domain {
        children.push(
            text(format!("部署域 · {domain}"))
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .into(),
        );
    }
    let toggle_label = if display.declared {
        "结构分析".to_owned()
    } else {
        format!("判定依据 · {}", display.evidence.len())
    };
    children.push(
        button(
            row![
                text(toggle_label).size(12).color(ui::TEXT_SECONDARY),
                space::horizontal(),
                ui::icon(
                    if state.workbench.evidence_expanded {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    13.0,
                    ui::TEXT_SECONDARY,
                ),
            ]
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleEvidence)
        .style(ui::ghost_button_style)
        .padding([3, 4])
        .width(Length::Fill)
        .into(),
    );
    if state.workbench.evidence_expanded {
        if display.declared {
            children.push(
                text(format!(
                    "按图推断：{} · 置信度 {}",
                    super::network_kind_label(display.heuristic),
                    display.confidence
                ))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
            );
        }
        for evidence in &display.evidence {
            children.push(
                row![
                    container(space::horizontal())
                        .width(Length::Fixed(4.0))
                        .height(Length::Fixed(4.0))
                        .style(|_| ui::bullet_style(ui::PRIMARY)),
                    text(evidence.clone())
                        .size(12)
                        .color(ui::TEXT_SECONDARY)
                        .wrapping(Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                ]
                .spacing(7)
                .align_y(Alignment::Start)
                .into(),
            );
        }
    }
    Column::with_children(children).spacing(5).into()
}

pub(super) fn anomaly_counts(summary: &NetworkSummary) -> AnomalyCounts {
    AnomalyCounts {
        total: summary.anomalies.len(),
        down: summary.down_nodes + summary.down_links + summary.down_ports,
        degraded: summary.degraded_nodes + summary.degraded_links + summary.degraded_ports,
        unknown: summary.unknown_objects,
    }
}

pub(super) fn anomaly_rows(
    summary: &NetworkSummary,
    scene: &Scene,
    start: usize,
    end: usize,
) -> Vec<AnomalyRow> {
    let snapshot = scene.snapshot();
    let index = scene.network_index();
    let start = start.min(summary.anomalies.len());
    let end = end.min(summary.anomalies.len()).max(start);
    summary.anomalies[start..end]
        .iter()
        .filter_map(|anomaly| match anomaly {
            AnomalyRef::Node(node_index) => {
                let node = snapshot.nodes.get(*node_index as usize)?;
                Some(AnomalyRow {
                    target: FocusTarget::Node(node.id.clone()),
                    icon: Icon::Monitor,
                    title: node.name.clone(),
                    detail: format!("网元 · {}", node.id),
                    full_detail: format!("{} · 网元 · {}", node.name, node.id),
                    status: node.status,
                })
            }
            AnomalyRef::Link(link_index) => {
                let link = snapshot.links.get(*link_index as usize)?;
                let title = if link.id.is_empty() {
                    link.name.clone()
                } else {
                    link.id.clone()
                };
                let detail = if link.name.is_empty() || link.name == link.id {
                    format!("链路 · {}", layer_label_cn(link.layer))
                } else {
                    format!("链路 · {} · {}", layer_label_cn(link.layer), link.name)
                };
                Some(AnomalyRow {
                    target: FocusTarget::Link(link.id.clone()),
                    icon: link_icon(link.layer),
                    title,
                    detail,
                    full_detail: format!(
                        "{} · {} · 链路 · {}",
                        link.name,
                        link.id,
                        layer_label_cn(link.layer)
                    ),
                    status: link.status,
                })
            }
            AnomalyRef::Port(port_index) => {
                let port = snapshot.ports.get(*port_index as usize)?;
                let owner = index
                    .node_index(&port.node_id)
                    .and_then(|node| snapshot.nodes.get(node as usize));
                let owner_name =
                    owner.map_or_else(|| port.node_id.clone(), |node| node.name.clone());
                Some(AnomalyRow {
                    target: FocusTarget::Port(port.id.clone()),
                    icon: Icon::Cable,
                    title: owner_name.clone(),
                    detail: format!("端口 · {}", port.name),
                    full_detail: format!("{} · {} · 端口 · {}", owner_name, port.id, port.name),
                    status: port.status,
                })
            }
        })
        .collect()
}

pub(super) fn anomalies_section(
    state: &AppState,
    summary: &NetworkSummary,
) -> Element<'static, Message> {
    let Some(scene) = state.scene.as_deref() else {
        return space::horizontal().into();
    };
    let counts = anomaly_counts(summary);
    let badge = if counts.total > 0 {
        Some((
            format!("中断 {} · 劣化 {}", counts.down, counts.degraded),
            if counts.down > 0 {
                status_bg(Status::Down)
            } else {
                status_bg(Status::Degraded)
            },
            if counts.down > 0 {
                ui::DANGER
            } else {
                ui::DEGRADED
            },
        ))
    } else if counts.unknown > 0 {
        Some((
            format!("{} 项未知", counts.unknown),
            status_bg(Status::Unknown),
            ui::UNKNOWN,
        ))
    } else {
        Some(("运行正常".to_owned(), status_bg(Status::Up), ui::NORMAL))
    };
    let mut header: Vec<Element<'static, Message>> = vec![
        ui::icon(
            Icon::ShieldAlert,
            14.0,
            if counts.total == 0 {
                if counts.unknown > 0 {
                    ui::UNKNOWN
                } else {
                    ui::NORMAL
                }
            } else {
                ui::DANGER
            },
        )
        .into(),
        text(format!("异常 · {}", counts.total))
            .size(13)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .into(),
        space::horizontal().into(),
    ];
    if let Some((label, background, color)) = badge {
        header.push(ui::badge(label, background, color));
    }
    let mut children = vec![Row::with_children(header)
        .spacing(6)
        .align_y(Alignment::Center)
        .into()];
    if counts.total == 0 {
        if counts.unknown > 0 {
            children.push(super::muted_note("状态未知的对象未按正常处理。"));
        }
        return Column::with_children(children).spacing(5).into();
    }
    let (start, end, page, pages) =
        page_bounds(state, PanelPage::Anomalies, counts.total, ANOMALY_PAGE_SIZE);
    let rows = anomaly_rows(summary, scene, start, end)
        .into_iter()
        .map(anomaly_row)
        .collect::<Vec<_>>();
    children.extend(rows);
    children.extend(pager_row(
        state,
        PanelPage::Anomalies,
        counts.total,
        page,
        pages,
        ANOMALY_PAGE_SIZE,
    ));
    if counts.unknown > 0 {
        children.push(super::muted_note(format!(
            "另有 {} 项状态未知，未计入异常。",
            counts.unknown
        )));
    }
    Column::with_children(children).spacing(5).into()
}

fn anomaly_row(item: AnomalyRow) -> Element<'static, Message> {
    let title = escape_control_chars(&item.title);
    let detail = escape_control_chars(&item.detail);
    let full_detail = escape_control_chars(&item.full_detail);
    let row = button(
        Column::with_children(vec![
            row![
                ui::icon(item.icon, 14.0, ui::status_color(item.status)),
                text(title)
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                ui::badge(
                    status_text(item.status),
                    status_bg(item.status),
                    ui::status_color(item.status),
                ),
                ui::icon(Icon::LocateFixed, 12.0, ui::TEXT_SECONDARY),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into(),
            text(detail)
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .into(),
        ])
        .spacing(2)
        .width(Length::Fill),
    )
    .on_press(Message::Locate(item.target.clone()))
    .style(ui::list_button_style(false))
    .padding([4, 3])
    .width(Length::Fill);
    iced::widget::tooltip(
        row,
        super::tooltip_label(format!("{}\n{}", full_detail, status_text(item.status))),
        iced::widget::tooltip::Position::Bottom,
    )
    .gap(6)
    .delay(super::Duration::from_millis(350))
    .into()
}

fn escape_control_chars(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_control() {
            escaped.extend(character.escape_default());
        } else {
            escaped.push(character);
        }
    }
    escaped
}

pub(super) fn node_fact_rows(scene: &Scene, node_index: NodeIndex) -> Vec<FactRow> {
    let snapshot = scene.snapshot();
    let Some(node) = snapshot.nodes.get(node_index as usize) else {
        return Vec::new();
    };
    let facts = scene.datacom().node(node_index);
    let placement = scene.datacom().resolve_level(node_index, node.tier);
    let additional_roles = facts
        .map(|facts| {
            facts
                .roles
                .iter()
                .map(|role| role_label(role))
                .collect::<Vec<_>>()
                .join("、")
        })
        .filter(|roles| !roles.is_empty())
        .unwrap_or_else(|| "无".to_owned());
    vec![
        FactRow {
            label: "设备类型",
            value: facts
                .and_then(|facts| facts.device_type.as_deref())
                .map(device_type_label)
                .unwrap_or_else(|| "未声明".to_owned()),
        },
        FactRow {
            label: "主角色",
            value: facts
                .and_then(|facts| facts.role.as_deref())
                .map(role_label)
                .unwrap_or_else(|| "未声明".to_owned()),
        },
        FactRow {
            label: "附角色",
            value: additional_roles,
        },
        FactRow {
            label: "层级",
            value: placement
                .as_ref()
                .map(|placement| placement.name.to_owned())
                .unwrap_or_else(|| tier_label(node.tier.as_str()).to_owned()),
        },
        FactRow {
            label: "层级来源",
            value: placement
                .map(|placement| placement.source.label().to_owned())
                .unwrap_or_else(|| "未声明".to_owned()),
        },
        FactRow {
            label: "域",
            value: facts
                .and_then(|facts| facts.domain.as_deref())
                .map(domain_label)
                .unwrap_or_else(|| "未声明".to_owned()),
        },
        FactRow {
            label: "站点",
            value: facts
                .and_then(|facts| facts.site.clone())
                .unwrap_or_else(|| "未声明".to_owned()),
        },
        FactRow {
            label: "型号",
            value: facts
                .and_then(|facts| facts.model.clone())
                .unwrap_or_else(|| "未声明".to_owned()),
        },
    ]
}

pub(super) fn redundancy_instance_count(scene: &Scene, node_index: NodeIndex) -> usize {
    scene
        .datacom()
        .node(node_index)
        .map_or(0, |facts| facts.redundancy.len())
}

pub(super) fn redundancy_partner_count(
    scene: &Scene,
    node_index: NodeIndex,
    instance_index: usize,
) -> usize {
    let datacom = scene.datacom();
    let Some(membership) = datacom
        .node(node_index)
        .and_then(|facts| facts.redundancy.get(instance_index))
    else {
        return 0;
    };
    let members = datacom.redundancy_members(&membership.group_id, membership.scope.as_deref());
    let contains_self = members.contains(&node_index);
    members.len().saturating_sub(usize::from(contains_self))
}

pub(super) fn redundancy_card_page(
    scene: &Scene,
    node_index: NodeIndex,
    instance_index: usize,
    partner_start: usize,
    partner_end: usize,
) -> Option<RedundancyCard> {
    let snapshot = scene.snapshot();
    let datacom = scene.datacom();
    let membership = datacom
        .node(node_index)
        .and_then(|facts| facts.redundancy.get(instance_index))?;
    let group = datacom.redundancy_group(&membership.group_id, membership.scope.as_deref());
    let ambiguous = group.is_some_and(|group| group.ambiguous);
    let members = datacom.redundancy_members(&membership.group_id, membership.scope.as_deref());
    let self_position = members.iter().position(|&member| member == node_index);
    let partner_total = members
        .len()
        .saturating_sub(usize::from(self_position.is_some()));
    let start = partner_start.min(partner_total);
    let end = partner_end.min(partner_total).max(start);
    let mut partners = Vec::with_capacity(end - start);
    for partner_position in start..end {
        let member_position = self_position.map_or(partner_position, |self_position| {
            if partner_position >= self_position {
                partner_position + 1
            } else {
                partner_position
            }
        });
        let Some(&member_index) = members.get(member_position) else {
            continue;
        };
        let Some(node) = snapshot.nodes.get(member_index as usize) else {
            continue;
        };
        partners.push(PartnerNode {
            id: node.id.clone(),
            name: node.name.clone(),
            status: node.status,
        });
    }
    Some(RedundancyCard {
        group_id: membership.group_id.clone(),
        scope: membership
            .scope
            .clone()
            .unwrap_or_else(|| "未声明".to_owned()),
        protocol: membership
            .protocol
            .as_deref()
            .map(protocol_label)
            .unwrap_or_else(|| "未声明".to_owned()),
        mode: redundancy_mode_label(&membership.mode),
        state: redundancy_state_value(
            membership.state.as_deref(),
            Some(membership.mode.as_str()),
            ambiguous,
        ),
        control_role: membership
            .control_role
            .as_deref()
            .map(control_role_label)
            .unwrap_or_else(|| "未声明".to_owned()),
        ambiguous,
        partner_total,
        partners,
    })
}

pub(super) fn redundancy_state_value(
    state: Option<&str>,
    mode: Option<&str>,
    ambiguous: bool,
) -> String {
    let Some(state) = state.map(str::trim).filter(|state| !state.is_empty()) else {
        return "未声明".to_owned();
    };
    if ambiguous {
        return format!("{state} · 待核");
    }
    match (
        canonical_redundancy_state(state),
        mode.and_then(canonical_redundancy_mode),
    ) {
        (Some("active" | "standby"), Some("active_standby")) => redundancy_state_label(state),
        (Some("active"), _) => "活跃".to_owned(),
        (Some("standby"), _) => "待机".to_owned(),
        _ => redundancy_state_label(state),
    }
}

#[cfg(test)]
pub(super) fn redundancy_cards(scene: &Scene, node_index: NodeIndex) -> Vec<RedundancyCard> {
    (0..redundancy_instance_count(scene, node_index))
        .filter_map(|instance_index| {
            let partner_total = redundancy_partner_count(scene, node_index, instance_index);
            redundancy_card_page(scene, node_index, instance_index, 0, partner_total)
        })
        .collect()
}

pub(super) fn link_fact_rows(scene: &Scene, link_index: LinkIndex) -> Vec<FactRow> {
    let Some(facts) = scene.datacom().link(link_index) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if let Some(kind) = facts.kind.as_deref() {
        rows.push(FactRow {
            label: "种类",
            value: link_kind_label(kind),
        });
    }
    if let Some(plane) = facts.plane.as_deref() {
        rows.push(FactRow {
            label: "平面",
            value: plane_label(plane),
        });
    }
    if let Some(protocol) = facts.protocol.as_deref() {
        rows.push(FactRow {
            label: "协议",
            value: protocol_label(protocol),
        });
    }
    if let Some(protection) = facts.protection.as_deref() {
        rows.push(FactRow {
            label: "保护",
            value: protection_label(protection),
        });
    }
    if let Some(bundle_id) = facts.bundle_id.as_deref() {
        rows.push(FactRow {
            label: "聚合组",
            value: bundle_id.to_owned(),
        });
    }
    if let Some(bandwidth) = facts.bandwidth_mbps {
        rows.push(FactRow {
            label: "带宽",
            value: rate_label(bandwidth),
        });
    }
    if let Some(vlan_id) = facts.vlan_id {
        rows.push(FactRow {
            label: "VLAN",
            value: vlan_id.to_string(),
        });
    }
    if let Some(vni) = facts.vni {
        rows.push(FactRow {
            label: "VNI",
            value: vni.to_string(),
        });
    }
    if let Some(vrf) = facts.vrf.as_deref() {
        rows.push(FactRow {
            label: "VRF",
            value: vrf.to_owned(),
        });
    }
    rows
}

pub(super) fn port_fact_rows(scene: &Scene, port_index: PortIndex) -> Vec<FactRow> {
    let Some(facts) = scene.datacom().port(port_index) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    if let Some(kind) = facts.kind.as_deref() {
        rows.push(FactRow {
            label: "种类",
            value: port_kind_label(kind),
        });
    }
    if let Some(mode) = facts.mode.as_deref() {
        rows.push(FactRow {
            label: "模式",
            value: port_mode_label(mode),
        });
    }
    if let Some(speed) = facts.speed_mbps {
        rows.push(FactRow {
            label: "速率",
            value: rate_label(speed),
        });
    }
    if let Some(description) = facts.description.as_deref() {
        rows.push(FactRow {
            label: "描述",
            value: description.to_owned(),
        });
    }
    rows
}

pub(super) fn port_kind_label(value: &str) -> String {
    match value {
        "ethernet" => "以太网".to_owned(),
        "loopback" => "环回".to_owned(),
        "tunnel" => "隧道".to_owned(),
        "vlanif" => "VLANIF".to_owned(),
        "subinterface" => "子接口".to_owned(),
        "aggregate" | "lag" => "聚合口".to_owned(),
        _ => link_kind_label(value),
    }
}

pub(super) fn port_mode_label(value: &str) -> String {
    match value {
        "routed" => "路由".to_owned(),
        "switched" => "交换".to_owned(),
        "access" | "trunk" | "overlay" | "control" | "management" => match value {
            "control" | "management" | "overlay" => plane_label(value),
            _ => link_kind_label(value),
        },
        _ => link_kind_label(value),
    }
}

pub(super) fn rate_label(value_mbps: f64) -> String {
    if !value_mbps.is_finite() || value_mbps < 0.0 {
        return "未知".to_owned();
    }
    let format_number = |number: f64| {
        if (number.fract()).abs() < 0.005 {
            format!("{number:.0}")
        } else {
            format!("{number:.1}")
        }
    };
    if value_mbps >= 1_000.0 {
        format!("{} Gbps", format_number(value_mbps / 1_000.0))
    } else {
        format!("{} Mbps", format_number(value_mbps))
    }
}

pub(super) fn datacom_issue_rows(scene: &Scene, start: usize, end: usize) -> Vec<DatacomIssueRow> {
    let issues = scene.datacom().issues();
    let start = start.min(issues.len());
    let end = end.min(issues.len()).max(start);
    issues[start..end]
        .iter()
        .map(|issue| DatacomIssueRow {
            kind: issue_kind_label(issue.kind),
            path: issue.path.clone(),
            message: issue.message.clone(),
        })
        .collect()
}

fn issue_kind_label(kind: DatacomIssueKind) -> &'static str {
    match kind {
        DatacomIssueKind::InvalidExtension => "声明格式",
        DatacomIssueKind::InvalidField => "字段无效",
        DatacomIssueKind::UnknownLevel => "未知层级",
        DatacomIssueKind::DuplicateLevel => "层级重复",
        DatacomIssueKind::LevelConflict => "层级冲突",
        DatacomIssueKind::DuplicateMember => "成员重复",
        DatacomIssueKind::RedundancyConflict => "冗余冲突",
        DatacomIssueKind::MultiplePrimary => "多主冲突",
    }
}

pub(super) fn overview_issues(state: &AppState, scene: &Scene) -> Vec<Element<'static, Message>> {
    let total = scene.datacom().issue_count();
    if total == 0 {
        return Vec::new();
    }
    let retained = scene.datacom().issues().len();
    let mut children = vec![super::section_line("声明校验", format!("{total} 个问题"))];
    if retained == 0 {
        children.push(super::muted_note(format!(
            "共记录 {total} 个问题，当前没有可显示的明细。"
        )));
        return children;
    }
    let (start, end, page, pages) = page_bounds(
        state,
        PanelPage::DatacomIssues,
        retained,
        OVERVIEW_ISSUE_PAGE_SIZE,
    );
    for issue in datacom_issue_rows(scene, start, end) {
        children.push(
            container(
                Column::with_children(vec![
                    row![
                        ui::badge(issue.kind, ui::SELECTED_BG, ui::PRIMARY,),
                        text(issue.path)
                            .size(11)
                            .font(ui::mono_font())
                            .color(ui::TEXT_SECONDARY)
                            .wrapping(Wrapping::WordOrGlyph)
                            .width(Length::Fill),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Start)
                    .into(),
                    text(issue.message)
                        .size(12)
                        .color(ui::TEXT)
                        .wrapping(Wrapping::WordOrGlyph)
                        .into(),
                ])
                .spacing(4),
            )
            .padding(7)
            .width(Length::Fill)
            .style(|_| ui::soft_group_style())
            .into(),
        );
    }
    children.extend(pager_row(
        state,
        PanelPage::DatacomIssues,
        retained,
        page,
        pages,
        OVERVIEW_ISSUE_PAGE_SIZE,
    ));
    if total > retained {
        children.push(super::muted_note(format!(
            "明细保留前 {retained} 条，总计 {total} 个问题。"
        )));
    }
    children
}

pub(super) fn render_fact_rows(rows: Vec<FactRow>) -> Vec<Element<'static, Message>> {
    rows.into_iter()
        .map(|row| super::detail_kv(row.label, row.value))
        .collect()
}

pub(super) fn render_redundancy_card(
    card: RedundancyCard,
    position: usize,
) -> Element<'static, Message> {
    let mut rows: Vec<Element<'static, Message>> = vec![row![
        text(format!("冗余 {}", position + 1))
            .size(12)
            .font(ui::semibold_font())
            .color(ui::TEXT),
        space::horizontal(),
        if card.ambiguous {
            ui::badge("歧义待核", status_bg(Status::Degraded), ui::DEGRADED)
        } else {
            space::horizontal().width(Length::Fixed(1.0)).into()
        },
    ]
    .align_y(Alignment::Center)
    .into()];
    rows.push(super::detail_kv("分组", card.group_id));
    rows.push(super::detail_kv("范围", card.scope));
    rows.push(super::detail_kv("协议", card.protocol));
    rows.push(super::detail_kv("冗余模式", card.mode));
    rows.push(super::detail_kv("声明状态", card.state));
    rows.push(super::detail_kv("控制角色", card.control_role));
    if card.ambiguous {
        rows.push(super::muted_note(
            "同组声明存在冲突，以上仅展示原值，不推断主备。",
        ));
    }
    rows.push(
        row![
            text("伙伴").size(12).color(ui::TEXT_SECONDARY),
            space::horizontal(),
            text(format!("共 {} 个", card.partner_total))
                .size(12)
                .color(ui::TEXT_SECONDARY),
        ]
        .align_y(Alignment::Center)
        .into(),
    );
    if card.partner_total == 0 {
        rows.push(super::muted_note("同组未登记其他成员。"));
    } else if card.partners.is_empty() {
        rows.push(super::muted_note("当前页没有可解析伙伴。"));
    } else {
        for partner in card.partners {
            rows.push(
                button(
                    row![
                        ui::icon(Icon::Monitor, 13.0, ui::status_color(partner.status)),
                        text(partner.name)
                            .size(12)
                            .font(ui::medium_font())
                            .color(ui::TEXT)
                            .wrapping(Wrapping::None)
                            .width(Length::Fill),
                        ui::badge(
                            status_text(partner.status),
                            status_bg(partner.status),
                            ui::status_color(partner.status)
                        ),
                        ui::icon(Icon::LocateFixed, 11.0, ui::TEXT_SECONDARY),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::Locate(FocusTarget::Node(partner.id)))
                .style(ui::list_button_style(false))
                .padding([4, 5])
                .width(Length::Fill)
                .into(),
            );
        }
    }
    container(Column::with_children(rows).spacing(5))
        .padding(8)
        .width(Length::Fill)
        .style(|_| ui::soft_group_style())
        .into()
}

#[cfg(test)]
mod tests {
    use super::{
        anomaly_counts, anomaly_row, anomaly_rows, classification_view, datacom_issue_rows,
        datacom_overview_section, datacom_overview_view, escape_control_chars, link_fact_rows,
        node_fact_rows, overview_terms_section, port_fact_rows, rate_label, redundancy_card_page,
        redundancy_cards, redundancy_instance_count, redundancy_partner_count,
        redundancy_state_value, AnomalyRow, DATACOM_OVERVIEW_BUCKET_LIMIT,
        DATACOM_OVERVIEW_LEVEL_LIMIT, DATACOM_OVERVIEW_NAME_LIMIT, DATACOM_OVERVIEW_PLANE_LIMIT,
        DATACOM_OVERVIEW_REDUNDANCY_LIMIT, DATACOM_OVERVIEW_TERM_LIMIT,
    };
    use crate::analysis::{
        DatacomLevelBucket, DatacomLinkTermBucket, DatacomNodeBucket, DatacomPlaneBucket,
        DatacomRedundancyBucket, DatacomSummary, FocusTarget, NetworkSummary,
    };
    use crate::icons::Icon;
    use crate::samples::SampleId;
    use iced::advanced::layout::{self, Layout};
    use iced::advanced::widget::tree;
    use iced::{Element, Point, Rectangle, Size};
    use serde_json::json;
    use std::path::PathBuf;
    use topo_core::datacom::LevelSource;
    use topo_core::{Limits, Point as WorldPoint, Status};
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
        let positions = vec![WorldPoint::new(0.0, 0.0); package.snapshot.nodes.len()];
        Scene::from_validated(&package, &positions, &|| false).unwrap()
    }

    fn curated_scene(sample: SampleId) -> Scene {
        let path = crate::samples::resolve_sample(sample).expect("external curated sample");
        crate::pipeline::load_pipeline(&path)
            .expect("curated sample loads")
            .scene
    }

    #[test]
    fn declared_mixed_package_uses_solution_title_and_keeps_heuristic_secondary() {
        let scene = fixture_scene("mixed.topo.json");
        let summary = NetworkSummary::from_scene(&scene);
        let view = classification_view(&summary);
        assert!(view.declared);
        assert_eq!(view.title, "园区网");
        assert_eq!(view.subtitle, "包内声明 · 双 Hub");
        assert_eq!(view.domain.as_deref(), Some("双中心"));
        assert_ne!(view.title, super::super::network_kind_label(view.heuristic));
        assert!(!view.evidence.is_empty());
    }

    #[test]
    fn branch_domain_matching_solution_is_not_repeated() {
        let scene = fixture_scene("branch-ha.topo.json");
        let view = classification_view(&NetworkSummary::from_scene(&scene));
        assert_eq!(view.title, "分支网");
        assert_eq!(view.subtitle, "包内声明 · 分层拓扑");
        assert_eq!(view.domain, None);
    }

    #[test]
    fn undeclared_package_keeps_graph_classification_as_primary_title() {
        let scene = fixture_scene("campus.topo.json");
        let view = classification_view(&NetworkSummary::from_scene(&scene));
        assert!(!view.declared);
        assert!(view.title.contains("分层"));
        assert!(view.subtitle.contains("按图推断"));
    }

    #[test]
    fn topology_only_declaration_is_not_repeated_as_its_own_subtitle() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "topology-only",
            "name": "Topology only",
            "nodes": [
                {"id": "n1", "name": "N1", "layers": ["physical"]}
            ],
            "ports": [],
            "links": [],
            "extensions": {
                "cn.easytopo.datacom": {
                    "topology": "dual_hub"
                }
            }
        }));
        let view = classification_view(&NetworkSummary::from_scene(&scene));
        assert!(view.declared);
        assert_eq!(view.title, "双 Hub");
        assert_eq!(view.subtitle, "包内声明");
    }

    #[test]
    fn datacom_overview_projects_branch_security_declarations() {
        let scene = curated_scene(SampleId::BranchSecurity);
        let summary = NetworkSummary::from_scene(&scene);
        let view = datacom_overview_view(&scene, &summary);

        assert!(view.has_data);
        assert_eq!(view.solution.as_deref(), Some("分支网"));
        assert_eq!(view.topology.as_deref(), Some("分层拓扑"));
        assert_eq!(view.root_domain.as_deref(), Some("分支网"));
        assert_eq!(view.issue_count, 0);
        assert_eq!(view.levels.len(), 5);

        let firewalls = view
            .device_types
            .iter()
            .find(|bucket| bucket.label == "FW 防火墙")
            .expect("firewall device-type bucket");
        assert_eq!(firewalls.count, 2);
        assert_eq!(firewalls.names.len(), 2);
        assert!(firewalls.names.iter().any(|name| name.contains("FW-01")));
        assert!(firewalls.names.iter().any(|name| name.contains("FW-02")));

        let hrp = view
            .redundancy_groups
            .iter()
            .find(|group| group.group_id == "hrp-branch-fw")
            .expect("HRP redundancy group");
        assert_eq!(hrp.scope, "branch-gateway");
        assert_eq!(hrp.mode, "主备");
        assert_eq!(hrp.count, 2);
        assert!(!hrp.ambiguous);
        let protocol = |label: &str| {
            view.protocols
                .iter()
                .find(|term| term.label == label)
                .map(|term| term.count)
        };
        assert_eq!(protocol("HRP"), Some(1));
        assert_eq!(protocol("CAPWAP"), Some(2));
        let link_kind = |label: &str| {
            view.link_kinds
                .iter()
                .find(|term| term.label == label)
                .map(|term| term.count)
        };
        assert_eq!(link_kind("隧道"), Some(2));
        let protection = |label: &str| {
            view.protections
                .iter()
                .find(|term| term.label == label)
                .map(|term| term.count)
        };
        assert_eq!(protection("主用"), Some(8));
        assert_eq!(protection("备用"), Some(8));
        assert!(datacom_overview_section(&scene, &summary).is_some());
    }

    #[test]
    fn datacom_overview_projects_evpn_datacenter_relationships_and_planes() {
        let scene = curated_scene(SampleId::EvpnDatacenter);
        let summary = NetworkSummary::from_scene(&scene);
        let view = datacom_overview_view(&scene, &summary);

        assert!(view.has_data);
        assert_eq!(view.solution.as_deref(), Some("EVPN/VXLAN"));
        assert_eq!(view.topology.as_deref(), Some("Clos"));
        assert_eq!(view.root_domain.as_deref(), Some("数据中心"));
        assert_eq!(view.issue_count, 0);

        let switches = view
            .device_types
            .iter()
            .find(|bucket| bucket.label == "CE 数据中心交换机")
            .expect("CE switch bucket");
        assert_eq!(switches.count, 6);
        assert_eq!(switches.names.len(), DATACOM_OVERVIEW_NAME_LIMIT);
        assert_eq!(switches.omitted_names, 2);

        let role_count = |label: &str| {
            view.roles
                .iter()
                .find(|bucket| bucket.label == label)
                .map_or(0, |bucket| bucket.count)
        };
        assert_eq!(role_count("Spine"), 2);
        assert_eq!(role_count("Leaf"), 2);
        assert_eq!(role_count("边界 Leaf"), 2);
        assert_eq!(role_count("服务器"), 2);

        let mlag = view
            .redundancy_groups
            .iter()
            .find(|group| group.group_id == "mlag-leaf-pair")
            .expect("M-LAG redundancy group");
        assert_eq!(mlag.scope, "server-leaf");
        assert_eq!(mlag.mode, "双活");
        assert_eq!(mlag.count, 2);
        assert!(!mlag.ambiguous);

        let planes = view
            .planes
            .iter()
            .map(|plane| plane.label.as_str())
            .collect::<Vec<_>>();
        assert!(planes.contains(&"Underlay"));
        assert!(planes.contains(&"Overlay"));
        assert!(planes.contains(&"管理面"));

        assert!(view
            .protocols
            .iter()
            .any(|term| term.label == "OSPF" && term.count == 8));
        assert!(view
            .link_kinds
            .iter()
            .any(|term| term.label == "上联" && term.count == 8));
        assert!(view
            .protections
            .iter()
            .any(|term| term.label == "ECMP" && term.count == 12));
    }

    #[test]
    fn datacom_overview_normalizes_composite_device_types_and_keeps_issue_count() {
        let composite = curated_scene(SampleId::CoreAccessComposites);
        let summary = NetworkSummary::from_scene(&composite);
        let view = datacom_overview_view(&composite, &summary);

        assert_eq!(view.solution.as_deref(), Some("园区网"));
        assert_eq!(view.topology.as_deref(), Some("分层拓扑"));
        assert_eq!(view.root_domain.as_deref(), Some("园区网"));
        assert_eq!(view.issue_count, 0);
        assert_eq!(
            view.device_types
                .iter()
                .find(|bucket| bucket.label == "路由器")
                .map(|bucket| bucket.count),
            Some(4)
        );
        assert_eq!(
            view.device_types
                .iter()
                .find(|bucket| bucket.label == "交换机")
                .map(|bucket| bucket.count),
            Some(6)
        );
        assert_eq!(
            view.device_types
                .iter()
                .find(|bucket| bucket.label == "交换机 (S)")
                .map(|bucket| bucket.count),
            Some(4)
        );
        assert_eq!(
            view.roles
                .iter()
                .find(|bucket| bucket.label == "接入")
                .map(|bucket| bucket.count),
            Some(8)
        );

        let invalid = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "datacom-overview-issues",
            "name": "Datacom overview issues",
            "nodes": [
                {
                    "id": "n1",
                    "name": "N1",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "device_type": 1
                        }
                    }
                }
            ],
            "ports": [],
            "links": []
        }));
        let invalid_summary = NetworkSummary::from_scene(&invalid);
        let invalid_view = datacom_overview_view(&invalid, &invalid_summary);
        assert_eq!(invalid_view.issue_count, 1);
        assert!(datacom_overview_section(&invalid, &invalid_summary).is_some());
    }

    #[test]
    fn datacom_overview_caps_large_summaries_without_losing_totals() {
        let nodes = (0..12)
            .map(|index| {
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "layers": ["physical"]
                })
            })
            .collect::<Vec<_>>();
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "large-datacom-overview",
            "name": "Large datacom overview",
            "nodes": nodes,
            "ports": [],
            "links": []
        }));
        let node_indices = (0..12).collect::<Vec<_>>();
        let mut summary = NetworkSummary::from_scene(&scene);
        let mut device_types = vec![DatacomNodeBucket {
            key: "router".to_owned(),
            label: "路由器".to_owned(),
            count: 12,
            nodes: node_indices.clone(),
        }];
        device_types.extend((0..11).map(|index| DatacomNodeBucket {
            key: format!("unknown-type-{index}"),
            label: format!("未知类型 {index}"),
            count: 1,
            nodes: vec![index % 12],
        }));
        let mut roles = vec![DatacomNodeBucket {
            key: "access".to_owned(),
            label: "接入".to_owned(),
            count: 12,
            nodes: node_indices.clone(),
        }];
        roles.extend((0..11).map(|index| DatacomNodeBucket {
            key: format!("unknown-role-{index}"),
            label: format!("未知角色 {index}"),
            count: 1,
            nodes: vec![index % 12],
        }));
        summary.datacom = DatacomSummary {
            has_data: true,
            solution: Some("campus".to_owned()),
            topology: Some("hierarchical".to_owned()),
            domain: Some("campus".to_owned()),
            device_types,
            roles,
            levels: (0..12)
                .map(|index| DatacomLevelBucket {
                    order: index,
                    name: format!("Level {index}"),
                    level_id: Some(format!("level-{index}")),
                    source: LevelSource::Explicit,
                    source_label: "显式层级".to_owned(),
                    count: 1,
                    nodes: vec![0],
                })
                .collect(),
            redundancy_groups: (0..10)
                .map(|index| DatacomRedundancyBucket {
                    group_id: format!("group-{index}"),
                    scope: Some("scope".to_owned()),
                    mode: Some("active_standby".to_owned()),
                    mode_label: Some("主备".to_owned()),
                    ambiguous: false,
                    count: 2,
                    nodes: vec![0, 1],
                })
                .collect(),
            planes: (0..9)
                .map(|index| DatacomPlaneBucket {
                    plane: Some(format!("plane-{index}")),
                    label: format!("Plane {index}"),
                    count: index + 1,
                    layer_counts: [index + 1, 0, 0],
                    links: Vec::new(),
                })
                .collect(),
            protocols: (0..12)
                .map(|index| DatacomLinkTermBucket {
                    key: format!("protocol-{index}"),
                    label: format!("Protocol {index}"),
                    count: index + 1,
                    links: vec![0; 32],
                })
                .collect(),
            link_kinds: (0..12)
                .map(|index| DatacomLinkTermBucket {
                    key: format!("kind-{index}"),
                    label: format!("Kind {index}"),
                    count: index + 1,
                    links: vec![0; 32],
                })
                .collect(),
            protections: (0..12)
                .map(|index| DatacomLinkTermBucket {
                    key: format!("protection-{index}"),
                    label: format!("Protection {index}"),
                    count: index + 1,
                    links: vec![0; 32],
                })
                .collect(),
            issue_count: 2,
            ..DatacomSummary::default()
        };

        let view = datacom_overview_view(&scene, &summary);
        assert_eq!(view.device_types.len(), DATACOM_OVERVIEW_BUCKET_LIMIT);
        assert_eq!(view.device_type_total, 12);
        assert_eq!(view.roles.len(), DATACOM_OVERVIEW_BUCKET_LIMIT);
        assert_eq!(view.role_total, 12);
        for bucket in [&view.device_types[0], &view.roles[0]] {
            assert_eq!(bucket.count, 12);
            assert_eq!(bucket.names, ["N0", "N1", "N2", "N3"]);
            assert_eq!(bucket.omitted_names, 8);
        }
        for bucket in view
            .device_types
            .iter()
            .skip(1)
            .chain(view.roles.iter().skip(1))
        {
            assert_eq!(bucket.count, 1);
            assert_eq!(bucket.names.len(), 1);
            assert_eq!(bucket.omitted_names, 0);
        }
        assert_eq!(view.levels.len(), DATACOM_OVERVIEW_LEVEL_LIMIT);
        assert_eq!(view.level_total, 12);
        assert_eq!(
            view.redundancy_groups.len(),
            DATACOM_OVERVIEW_REDUNDANCY_LIMIT
        );
        assert_eq!(view.redundancy_group_total, 10);
        assert_eq!(view.planes.len(), DATACOM_OVERVIEW_PLANE_LIMIT);
        assert_eq!(view.plane_total, 9);
        assert_eq!(view.protocols.len(), DATACOM_OVERVIEW_TERM_LIMIT);
        assert_eq!(view.protocol_total, 12);
        assert_eq!(view.link_kinds.len(), DATACOM_OVERVIEW_TERM_LIMIT);
        assert_eq!(view.link_kind_total, 12);
        assert_eq!(view.protections.len(), DATACOM_OVERVIEW_TERM_LIMIT);
        assert_eq!(view.protection_total, 12);
        for (terms, prefix) in [
            (&view.protocols, "Protocol"),
            (&view.link_kinds, "Kind"),
            (&view.protections, "Protection"),
        ] {
            assert_eq!(terms[0].label, format!("{prefix} 0"));
            assert_eq!(terms[0].count, 1);
            assert_eq!(
                terms[DATACOM_OVERVIEW_TERM_LIMIT - 1].label,
                format!("{prefix} 7")
            );
            assert_eq!(
                terms[DATACOM_OVERVIEW_TERM_LIMIT - 1].count,
                DATACOM_OVERVIEW_TERM_LIMIT
            );
        }
        let protocol_elements =
            overview_terms_section("协议", "种", view.protocols.clone(), view.protocol_total);
        assert_eq!(protocol_elements.len(), DATACOM_OVERVIEW_TERM_LIMIT + 2);
        assert_eq!(view.issue_count, 2);

        let mut section = datacom_overview_section(&scene, &summary).expect("overview section");
        let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&section);
        let node = section.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(280.0, 10_000.0)),
        );
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(280.0, node.size().height));
        assert!(node.size().width <= 280.01);
        assert_layout_within(Layout::new(&node), bounds);
    }

    #[test]
    fn datacom_overview_omits_empty_link_term_sections() {
        assert!(overview_terms_section("协议", "种", Vec::new(), 0).is_empty());

        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "empty-datacom-terms",
            "name": "Empty datacom terms",
            "nodes": [
                {"id": "n1", "name": "N1", "layers": ["physical"]}
            ],
            "ports": [],
            "links": []
        }));
        let mut summary = NetworkSummary::from_scene(&scene);
        summary.datacom = DatacomSummary {
            has_data: true,
            ..DatacomSummary::default()
        };
        let view = datacom_overview_view(&scene, &summary);
        assert!(view.protocols.is_empty());
        assert_eq!(view.protocol_total, 0);
        assert!(view.link_kinds.is_empty());
        assert_eq!(view.link_kind_total, 0);
        assert!(view.protections.is_empty());
        assert_eq!(view.protection_total, 0);
    }

    #[test]
    fn operations_anomalies_include_ports_and_page_metadata_is_exact() {
        let scene = fixture_scene("operations.topo.json");
        let summary = NetworkSummary::from_scene(&scene);
        let counts = anomaly_counts(&summary);
        assert_eq!(counts.total, 7);
        assert_eq!(counts.down, 3);
        assert_eq!(counts.degraded, 4);
        let first = anomaly_rows(&summary, &scene, 0, 3);
        assert_eq!(first.len(), 3);
        let ports = anomaly_rows(&summary, &scene, 3, 7);
        assert_eq!(ports.len(), 4);
        assert!(ports
            .iter()
            .all(|row| row.icon == crate::icons::Icon::Cable));
        assert!(ports
            .iter()
            .any(|row| row.title == "PE-01" && row.detail == "端口 · GE0/0/2"));
    }

    #[test]
    fn datacom_issue_rows_are_bounded_while_total_count_remains_available() {
        let nodes = (0..8)
            .map(|index| {
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "device_type": 1
                        }
                    }
                })
            })
            .collect::<Vec<_>>();
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "datacom-issues-page",
            "name": "Datacom issues page",
            "nodes": nodes,
            "ports": [],
            "links": []
        }));
        assert_eq!(scene.datacom().issue_count(), 8);
        let first_page = datacom_issue_rows(&scene, 0, 6);
        assert_eq!(first_page.len(), 6);
        assert!(first_page.iter().all(|row| row.kind == "字段无效"));
        assert_eq!(
            first_page[0].path,
            "/nodes/0/extensions/cn.easytopo.datacom/device_type"
        );
        assert_eq!(datacom_issue_rows(&scene, 6, 20).len(), 2);
    }

    #[test]
    fn anomaly_text_escapes_controls_and_wraps_without_overflow() {
        assert_eq!(
            escape_control_chars("router\tA\nB\r\u{1b}"),
            "router\\tA\\nB\\r\\u{1b}"
        );
        let item = AnomalyRow {
            target: FocusTarget::Node("n1".to_owned()),
            icon: Icon::Monitor,
            title: "core-router-west-backup-primary".repeat(2),
            detail: "端口 · VeryLongInterfaceNameThatMustWrapInsteadOfOverlapping".repeat(2),
            full_detail: "full detail\nwith a second line".to_owned(),
            status: Status::Down,
        };
        let mut element: Element<'static, crate::app::Message> = anomaly_row(item);
        let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&element);
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(280.0, 1_000.0)),
        );
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(280.0, node.size().height));
        assert!(node.size().height > 40.0, "long anomaly text did not wrap");
        assert_layout_within(Layout::new(&node), bounds);
    }

    fn assert_layout_within(layout: Layout<'_>, bounds: Rectangle) {
        let current = layout.bounds();
        assert!(
            current.x >= bounds.x - 0.01
                && current.y >= bounds.y - 0.01
                && current.x + current.width <= bounds.x + bounds.width + 0.01
                && current.y + current.height <= bounds.y + bounds.height + 0.01,
            "layout child overflow: {current:?} outside {bounds:?}"
        );
        for child in layout.children() {
            assert_layout_within(child, bounds);
        }
    }

    #[test]
    fn node_details_separate_real_fact_fields_and_indexed_redundancy_members() {
        let branch = fixture_scene("branch-ha.topo.json");
        let node_index = branch.node_index("n03").unwrap();
        let rows = node_fact_rows(&branch, node_index);
        let field = |label| {
            rows.iter()
                .find(|row| row.label == label)
                .map(|row| row.value.as_str())
                .unwrap()
        };
        let expected_device_type = topo_core::datacom::device_type_label("firewall");
        assert_eq!(field("设备类型"), expected_device_type.as_str());
        assert_eq!(field("主角色"), "防火墙");
        assert_eq!(field("附角色"), "无");
        assert_eq!(field("层级"), "安全边界");
        assert_eq!(field("层级来源"), "显式层级");
        let expected_domain = topo_core::datacom::domain_label("security");
        assert_eq!(field("域"), expected_domain.as_str());
        assert_eq!(field("站点"), "云栖分支");
        assert_eq!(field("型号"), "EasyFW-6000");

        let cards = redundancy_cards(&branch, node_index);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].group_id, "hrp-branch-fw");
        assert_eq!(cards[0].scope, "branch-gateway");
        assert_eq!(cards[0].protocol, "HRP");
        assert_eq!(cards[0].mode, "主备");
        assert_eq!(cards[0].state, "主用");
        assert_eq!(cards[0].control_role, "主控");
        assert_eq!(cards[0].partner_total, 1);
        assert_eq!(cards[0].partners[0].id, "n07");

        let standby = redundancy_cards(&branch, branch.node_index("n07").unwrap());
        assert_eq!(standby[0].mode, "主备");
        assert_eq!(standby[0].state, "备用");
        assert_eq!(standby[0].partners[0].id, "n03");
    }

    #[test]
    fn mlag_both_members_are_active_active_and_point_to_each_other() {
        let scene = fixture_scene("evpn-fabric.topo.json");
        for (id, partner, control_role) in [("e05", "e06", "主控"), ("e06", "e05", "备控")] {
            let cards = redundancy_cards(&scene, scene.node_index(id).unwrap());
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].mode, "双活");
            assert_eq!(cards[0].state, "活跃");
            assert_ne!(cards[0].state, "主用");
            assert_ne!(cards[0].state, "备用");
            assert_eq!(cards[0].control_role, control_role);
            assert_eq!(cards[0].partners[0].id, partner);
        }
    }

    #[test]
    fn declared_states_for_other_modes_do_not_claim_forwarding() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "declared-redundancy-states",
            "name": "Declared redundancy states",
            "nodes": [
                {
                    "id": "stack",
                    "name": "Stack",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "redundancy": [{
                                "group_id": "stack",
                                "protocol": "Stack",
                                "mode": "stack",
                                "state": "active",
                                "control_role": "primary"
                            }]
                        }
                    }
                },
                {
                    "id": "cluster",
                    "name": "Cluster",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "redundancy": [{
                                "group_id": "cluster",
                                "protocol": "Cluster",
                                "mode": "cluster",
                                "state": "standby",
                                "control_role": "secondary"
                            }]
                        }
                    }
                },
                {
                    "id": "unknown",
                    "name": "Unknown",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "redundancy": [{
                                "group_id": "unknown",
                                "state": "active"
                            }]
                        }
                    }
                }
            ],
            "ports": [],
            "links": []
        }));
        let stack = redundancy_cards(&scene, scene.node_index("stack").unwrap());
        assert_eq!(stack[0].mode, "堆叠");
        assert_eq!(stack[0].state, "活跃");
        assert_eq!(stack[0].control_role, "主控");
        let cluster = redundancy_cards(&scene, scene.node_index("cluster").unwrap());
        assert_eq!(cluster[0].mode, "集群");
        assert_eq!(cluster[0].state, "待机");
        assert_eq!(cluster[0].control_role, "备控");
        let unknown = redundancy_cards(&scene, scene.node_index("unknown").unwrap());
        assert_eq!(unknown[0].mode, "未知");
        assert_eq!(unknown[0].state, "活跃");
        for card in [&stack[0], &cluster[0], &unknown[0]] {
            assert!(!card.state.contains("转发"));
            assert!(!card.state.contains("主用"));
            assert!(!card.state.contains("备用"));
        }
        assert_eq!(
            redundancy_state_value(Some("active"), Some("active_active"), false),
            "活跃"
        );
        assert_eq!(
            redundancy_state_value(Some("standby"), Some("active_active"), false),
            "待机"
        );
        assert_eq!(
            redundancy_state_value(Some("active"), Some("active_standby"), false),
            "主用"
        );
        assert_eq!(
            redundancy_state_value(Some("standby"), Some("active_standby"), false),
            "备用"
        );
        assert_eq!(redundancy_state_value(Some("active"), None, false), "活跃");
        assert_eq!(
            redundancy_state_value(Some("standby"), Some("unknown"), false),
            "待机"
        );
        assert_eq!(
            redundancy_state_value(Some("standby"), Some("active_active"), true),
            "standby · 待核"
        );
    }

    #[test]
    fn conflicting_active_active_preserves_declared_states_for_review() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "dual-active-state",
            "name": "Dual active state",
            "nodes": [
                {
                    "id": "a",
                    "name": "A",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "redundancy": [{
                                "group_id": "dual",
                                "protocol": "M-LAG",
                                "mode": "active_active",
                                "state": "active"
                            }]
                        }
                    }
                },
                {
                    "id": "b",
                    "name": "B",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "redundancy": [{
                                "group_id": "dual",
                                "protocol": "M-LAG",
                                "mode": "active_active",
                                "state": "standby"
                            }]
                        }
                    }
                }
            ],
            "ports": [],
            "links": []
        }));
        let active = redundancy_cards(&scene, scene.node_index("a").unwrap());
        assert!(active[0].ambiguous);
        assert_eq!(active[0].state, "active · 待核");
        assert!(!active[0].state.contains("主用"));
        assert!(!active[0].state.contains("备用"));
        let standby = redundancy_cards(&scene, scene.node_index("b").unwrap());
        assert!(standby[0].ambiguous);
        assert_eq!(standby[0].state, "standby · 待核");
        assert!(!standby[0].state.contains("主用"));
        assert!(!standby[0].state.contains("备用"));
    }

    #[test]
    fn large_redundancy_groups_read_only_the_requested_partner_page() {
        let nodes = (0..120)
            .map(|index| {
                json!({
                    "id": format!("n{index}"),
                    "name": format!("N{index}"),
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "redundancy": [{
                                "group_id": "large-ha",
                                "protocol": "M-LAG",
                                "mode": "active_active",
                                "state": "active"
                            }]
                        }
                    }
                })
            })
            .collect::<Vec<_>>();
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "large-ha-page",
            "name": "Large HA page",
            "nodes": nodes,
            "ports": [],
            "links": []
        }));
        let node_index = scene.node_index("n50").unwrap();
        assert_eq!(redundancy_instance_count(&scene, node_index), 1);
        assert_eq!(redundancy_partner_count(&scene, node_index, 0), 119);
        let card = redundancy_card_page(&scene, node_index, 0, 47, 53).unwrap();
        assert_eq!(card.partner_total, 119);
        assert_eq!(
            card.partners
                .iter()
                .map(|partner| partner.id.as_str())
                .collect::<Vec<_>>(),
            vec!["n47", "n48", "n49", "n51", "n52", "n53"]
        );
    }

    #[test]
    fn vrrp_instances_remain_separate_and_ambiguous_groups_do_not_infer_roles() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "redundancy-details",
            "name": "Redundancy details",
            "nodes": [
                {
                    "id": "n1",
                    "name": "N1",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "role": "core",
                            "redundancy": [
                                {
                                    "group_id": "vrrp-a",
                                    "scope": "VLAN 10",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active",
                                    "control_role": "primary"
                                },
                                {
                                    "group_id": "vrrp-b",
                                    "scope": "VLAN 20",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "standby",
                                    "control_role": "secondary"
                                }
                            ]
                        }
                    }
                },
                {
                    "id": "n2",
                    "name": "N2",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "role": "core",
                            "redundancy": [
                                {
                                    "group_id": "vrrp-a",
                                    "scope": "VLAN 10",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "standby",
                                    "control_role": "secondary"
                                },
                                {
                                    "group_id": "vrrp-b",
                                    "scope": "VLAN 20",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active",
                                    "control_role": "primary"
                                }
                            ]
                        }
                    }
                },
                {
                    "id": "n3",
                    "name": "N3",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "role": "core",
                            "redundancy": [
                                {
                                    "group_id": "ambiguous",
                                    "scope": "VLAN 30",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active",
                                    "control_role": "primary"
                                }
                            ]
                        }
                    }
                },
                {
                    "id": "n4",
                    "name": "N4",
                    "status": "up",
                    "layers": ["physical"],
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "role": "core",
                            "redundancy": [
                                {
                                    "group_id": "ambiguous",
                                    "scope": "VLAN 30",
                                    "protocol": "VRRP",
                                    "mode": "active_standby",
                                    "state": "active",
                                    "control_role": "primary"
                                }
                            ]
                        }
                    }
                }
            ],
            "ports": [],
            "links": []
        }));
        let cards = redundancy_cards(&scene, scene.node_index("n1").unwrap());
        assert_eq!(cards.len(), 2);
        assert_ne!(cards[0].group_id, cards[1].group_id);
        assert_eq!(cards[0].partners[0].id, "n2");
        assert_eq!(cards[1].partners[0].id, "n2");
        let second_page =
            redundancy_card_page(&scene, scene.node_index("n1").unwrap(), 1, 0, 1).unwrap();
        assert_eq!(second_page.group_id, "vrrp-b");
        assert_eq!(second_page.partner_total, 1);
        assert_eq!(second_page.partners.len(), 1);
        let ambiguous = redundancy_cards(&scene, scene.node_index("n3").unwrap());
        assert!(ambiguous[0].ambiguous);
        assert_eq!(ambiguous[0].state, "active · 待核");
        assert!(!ambiguous[0].state.contains("主用"));
        assert!(!ambiguous[0].state.contains("备用"));
        assert_eq!(ambiguous[0].partners[0].id, "n4");
        let partner = redundancy_cards(&scene, scene.node_index("n4").unwrap());
        assert!(partner[0].ambiguous);
        assert_eq!(partner[0].state, ambiguous[0].state);
    }

    #[test]
    fn link_and_port_facts_keep_core_labels_and_raw_human_names() {
        let evpn = fixture_scene("evpn-fabric.topo.json");
        let link_index = evpn.link_index("dc-overlay-vtep-a").unwrap();
        let rows = link_fact_rows(&evpn, link_index);
        let values = rows
            .iter()
            .map(|row| (row.label, row.value.as_str()))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(values.get("带宽"), Some(&"100 Gbps"));
        assert_eq!(values.get("VLAN"), Some(&"110"));
        assert_eq!(values.get("VNI"), Some(&"10010"));

        let port_index = evpn.port_index("e02:eth0").unwrap();
        let rows = port_fact_rows(&evpn, port_index);
        let values = rows
            .iter()
            .map(|row| (row.label, row.value.as_str()))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(values.get("种类"), Some(&"以太网"));
        assert_eq!(values.get("速率"), Some(&"25 Gbps"));
        assert_eq!(values.get("描述"), Some(&"M-LAG 双归成员 1"));
        assert_eq!(rate_label(1000.0), "1 Gbps");
        assert_eq!(rate_label(2500.0), "2.5 Gbps");
    }
}
