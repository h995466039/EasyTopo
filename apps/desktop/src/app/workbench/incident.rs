use std::cell::RefCell;

use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, space, text, Column, Row};
use iced::{Alignment, Element, Length};
use topo_core::{Direction, Layer, Link, LinkIndex, NodeIndex, Snapshot, Status};
use topo_render::{DetailLevel, Scene};

use super::{
    layer_label_cn, link_endpoints, link_target_button, muted_note, page_bounds, pager_row,
    section_line, status_text, AppState, Message, PanelPage,
};
use crate::analysis::{
    link_visible_in_layers, AnomalyRef, FocusTarget, IncidentAnalysis, IncidentDirection,
    IncidentSource, NetworkSummary,
};
use crate::canvas::Selection;
use crate::icons::Icon;
use crate::ui;

mod path;
mod ports;
mod support;

const QUICK_SOURCE_PAGE_SIZE: usize = 3;

fn link_is_filtered_out(state: &AppState, scene: &Scene, link_index: LinkIndex) -> bool {
    !link_visible_in_layers(scene, link_index, state.layers, state.link_plane.as_deref())
}

fn display_name<'a>(name: &'a str, id: &'a str) -> &'a str {
    if name.trim().is_empty() {
        id
    } else {
        name
    }
}

fn endpoint_display_name(endpoint: &super::EndpointView) -> &str {
    if endpoint.node_name.trim().is_empty() {
        endpoint.node_id.as_deref().unwrap_or("未解析网元")
    } else {
        &endpoint.node_name
    }
}

const fn direction_glyph(direction: Direction) -> &'static str {
    match direction {
        Direction::Both => "↔",
        Direction::Forward => "→",
    }
}

fn link_endpoint_pair(scene: &Scene, link_index: LinkIndex) -> String {
    let Some(link) = scene.snapshot().links.get(link_index as usize) else {
        return "未解析端点".to_owned();
    };
    let (source, target) = link_endpoints(scene, link_index);
    format!(
        "{} {} {}",
        endpoint_display_name(&source),
        direction_glyph(link.direction),
        endpoint_display_name(&target)
    )
}

fn link_display_name(link: &Link) -> &str {
    display_name(&link.name, &link.id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum QuickSourceKind {
    Node,
    Link { endpoints: String, layer: Layer },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct QuickSource {
    pub(super) target: FocusTarget,
    pub(super) title: String,
    pub(super) kind: QuickSourceKind,
    pub(super) status: Status,
    pub(super) filtered_out: bool,
}

impl QuickSource {
    fn endpoint_pair(&self) -> Option<&str> {
        match &self.kind {
            QuickSourceKind::Node => None,
            QuickSourceKind::Link { endpoints, .. } => Some(endpoints),
        }
    }

    fn metadata_text(&self) -> String {
        let object = match &self.kind {
            QuickSourceKind::Node => "网元",
            QuickSourceKind::Link { layer, .. } => layer_label_cn(*layer),
        };
        if self.filtered_out {
            format!("筛选外 · {object} · {}", status_text(self.status))
        } else {
            format!("{object} · {}", status_text(self.status))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CacheKey {
    scene: usize,
    snapshot_digest: u64,
}

#[derive(Default)]
pub(super) struct QuickSourceCache {
    inner: RefCell<QuickSourceCacheInner>,
}

#[derive(Default)]
struct QuickSourceCacheInner {
    key: Option<CacheKey>,
    sources: Vec<QuickSource>,
}

impl QuickSourceCache {
    pub(super) fn clear(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.key = None;
        inner.sources.clear();
    }

    fn ensure(&self, scene: &Scene, summary: Option<&NetworkSummary>) {
        let Some(summary) = summary else {
            self.clear();
            return;
        };
        let key = CacheKey {
            scene: scene as *const Scene as usize,
            snapshot_digest: scene.snapshot_digest(),
        };
        let mut inner = self.inner.borrow_mut();
        if inner.key == Some(key) {
            return;
        }
        inner.sources = build_quick_sources(scene, summary);
        inner.key = Some(key);
    }

    fn len(&self) -> usize {
        self.inner.borrow().sources.len()
    }

    fn page(&self, page: usize, page_size: usize) -> Vec<QuickSource> {
        if page_size == 0 {
            return Vec::new();
        }
        let inner = self.inner.borrow();
        let start = page.saturating_mul(page_size);
        if start >= inner.sources.len() {
            return Vec::new();
        }
        let end = start.saturating_add(page_size).min(inner.sources.len());
        inner.sources[start..end].to_vec()
    }

    #[cfg(test)]
    fn all(&self) -> Vec<QuickSource> {
        self.inner.borrow().sources.clone()
    }
}

fn build_quick_sources(scene: &Scene, summary: &NetworkSummary) -> Vec<QuickSource> {
    let snapshot = scene.snapshot();
    summary
        .anomalies
        .iter()
        .filter_map(|anomaly| match anomaly {
            AnomalyRef::Node(node_index) => {
                let node = snapshot.nodes.get(*node_index as usize)?;
                Some(QuickSource {
                    target: FocusTarget::Node(node.id.clone()),
                    title: display_name(&node.name, &node.id).to_owned(),
                    kind: QuickSourceKind::Node,
                    status: node.status,
                    filtered_out: false,
                })
            }
            AnomalyRef::Link(link_index) => quick_source_for_link(scene, *link_index),
            AnomalyRef::Port(_) => None,
        })
        .collect()
}

fn quick_source_for_link(scene: &Scene, link_index: LinkIndex) -> Option<QuickSource> {
    let link = scene.snapshot().links.get(link_index as usize)?;
    Some(QuickSource {
        target: FocusTarget::Link(link.id.clone()),
        title: link_display_name(link).to_owned(),
        kind: QuickSourceKind::Link {
            endpoints: link_endpoint_pair(scene, link_index),
            layer: link.layer,
        },
        status: link.status,
        filtered_out: false,
    })
}

fn link_depth_label(key: PanelPage, depth: Option<u8>) -> Option<String> {
    match (key, depth) {
        (PanelPage::IncidentLinks, Some(0)) => Some("源链路".to_owned()),
        (PanelPage::IncidentLinks, Some(distance)) => Some(format!("邻接 {distance} 跳")),
        (PanelPage::IncidentSupport, Some(0)) => Some("同时属于邻接范围".to_owned()),
        (PanelPage::IncidentSupport, Some(depth)) => Some(format!("依赖深度 {depth}")),
        _ => None,
    }
}

pub(super) fn panel(state: &AppState) -> Element<'static, Message> {
    let Some(scene) = state.scene.as_deref() else {
        return super::empty_details_card(Some("尚未打开拓扑"));
    };
    let Some(incident) = state.incident.as_ref() else {
        return empty_panel(state, scene, scene.snapshot());
    };
    let mut children = vec![source_summary_card(
        &incident.source,
        source_title(scene, &incident.source),
    )];

    let aggregate_view_active = state
        .projection
        .as_ref()
        .is_some_and(|projection| projection.detail_level() == DetailLevel::Overview);
    if let Some(basis) = path::basis_card(
        scene,
        &incident.analysis,
        &state.selection,
        aggregate_view_active,
    )
    .or_else(|| support::basis_card(state, scene, &incident.analysis, &state.selection))
    {
        children.push(basis);
    }

    if incident.analysis.source_control_only {
        children.push(
            container(
                Column::with_children(vec![
                    row![
                        ui::icon(Icon::ShieldAlert, 13.0, ui::DEGRADED),
                        text("控制 / 管理链路影响提示")
                            .size(12)
                            .font(ui::semibold_font())
                            .color(ui::TEXT),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
                    text("仅提示源链路两端及心跳、保活、控制 / 管理面风险；不沿业务邻接扩散。潜在影响不代表实流量或已发生故障。")
                        .size(12)
                        .color(ui::TEXT_SECONDARY)
                        .wrapping(Wrapping::WordOrGlyph)
                        .into(),
                ])
                .spacing(5),
            )
            .padding([7, 8])
            .width(Length::Fill)
            .style(|_| ui::soft_note_style(false))
            .into(),
        );
        children.extend(node_target_section(
            state,
            scene,
            "源链路两端",
            &incident.analysis.source_nodes,
            &incident.analysis.node_distances,
            PanelPage::IncidentReachable,
            "未解析源链路端点",
        ));
        return Column::with_children(children).spacing(8).into();
    }

    children.push(incident_controls(incident));
    children.push(
        container(
            row![
                ui::icon(Icon::CircleAlert, 13.0, ui::DEGRADED),
                text("潜在影响估算：依据结构关系与声明，不代表实流量、现网故障或已确认切换。")
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::WordOrGlyph),
            ]
            .spacing(6)
            .align_y(Alignment::Start),
        )
        .padding([6, 8])
        .width(Length::Fill)
        .style(|_| ui::soft_note_style(false))
        .into(),
    );
    children.push(
        Row::with_children(vec![
            incident_stat(
                "邻接范围网元",
                incident.analysis.affected_nodes.len(),
                "台",
                ui::DANGER,
            ),
            incident_stat(
                "邻接链路",
                incident.analysis.neighborhood_links.len(),
                "条",
                ui::INCIDENT_ORANGE,
            ),
        ])
        .spacing(6)
        .into(),
    );
    children.push(
        Row::with_children(vec![
            incident_stat(
                "跨层依赖",
                incident.analysis.support_links.len(),
                "条",
                ui::INCIDENT_PURPLE,
            ),
            incident_stat(
                "邻域外业务端点",
                incident.analysis.support_only_nodes.len(),
                "台",
                ui::PRIMARY,
            ),
        ])
        .spacing(6)
        .into(),
    );
    children.push(
        Row::with_children(vec![
            incident_stat(
                "关联逻辑链路",
                incident.analysis.affected_business_links.len(),
                "条",
                ui::INCIDENT_PURPLE,
            ),
            incident_stat(
                "相关分组",
                incident.analysis.affected_groups.len(),
                "个",
                ui::PRIMARY,
            ),
        ])
        .spacing(6)
        .into(),
    );
    children.extend(node_target_section(
        state,
        scene,
        "边界网元",
        &incident.analysis.boundary_nodes,
        &incident.analysis.node_distances,
        PanelPage::IncidentBoundary,
        "当前半径内没有边界网元",
    ));
    children.extend(link_target_section(
        state,
        scene,
        "关联逻辑链路",
        &incident.analysis.affected_business_links,
        Some(&incident.analysis),
        PanelPage::IncidentBusiness,
        "当前范围内没有关联逻辑链路",
    ));
    children.extend(node_target_section(
        state,
        scene,
        "邻接范围内网元",
        &incident.analysis.affected_nodes,
        &incident.analysis.node_distances,
        PanelPage::IncidentReachable,
        "暂无邻接范围内网元",
    ));
    children.extend(link_target_section(
        state,
        scene,
        "邻接链路",
        &incident.analysis.neighborhood_links,
        Some(&incident.analysis),
        PanelPage::IncidentLinks,
        "当前半径内没有邻接链路",
    ));
    children.push(muted_note(
        "跨层依赖依据包内支撑关系计算，深度单独统计，不计入邻接半径。",
    ));
    children.extend(link_target_section(
        state,
        scene,
        "跨层依赖",
        &incident.analysis.support_links,
        Some(&incident.analysis),
        PanelPage::IncidentSupport,
        "当前范围没有跨层依赖",
    ));
    children.extend(node_target_section(
        state,
        scene,
        "邻域外业务端点",
        &incident.analysis.support_only_nodes,
        &[],
        PanelPage::IncidentSupportNodes,
        "没有邻域外业务端点",
    ));
    children.extend(group_target_section(
        state,
        scene,
        "邻域外业务分组",
        &incident.analysis.support_only_groups,
        PanelPage::IncidentSupportGroups,
        "没有邻域外业务分组",
    ));
    children.extend(link_target_section(
        state,
        scene,
        "跨边界上游依赖",
        &incident.analysis.upstream_dependencies,
        None,
        PanelPage::IncidentUpstream,
        "没有跨边界上游依赖",
    ));
    children.extend(link_target_section(
        state,
        scene,
        "跨边界下游依赖",
        &incident.analysis.downstream_dependencies,
        None,
        PanelPage::IncidentDownstream,
        "没有跨边界下游依赖",
    ));
    if !incident.analysis.bypass_candidates.is_empty() {
        children.extend(link_target_section(
            state,
            scene,
            "可验证备选链路",
            &incident.analysis.bypass_candidates,
            None,
            PanelPage::IncidentBypass,
            "未推断可切换路径",
        ));
    }
    children.extend(group_target_section(
        state,
        scene,
        "相关分组",
        &incident.analysis.affected_groups,
        PanelPage::IncidentGroups,
        "当前范围内没有相关分组",
    ));
    Column::with_children(children).spacing(8).into()
}

fn empty_panel(state: &AppState, scene: &Scene, snapshot: &Snapshot) -> Element<'static, Message> {
    let mut children = vec![
        super::object_header(
            Icon::ShieldAlert,
            "事故潜在影响估算",
            "假设源 · 结构依赖与邻接范围",
            None,
        ),
        ui::hairline(),
        text("选择网元或链路作为假设源，查看 1–8 跳邻接；跨层依赖依据包内支撑关系计算，深度单独统计。结果仅表示潜在结构影响，不代表实流量、现网中断或已确认切换。")
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ];
    let selected = match &state.selection {
        crate::canvas::Selection::Node { id } => scene
            .node_index(id)
            .and_then(|index| snapshot.nodes.get(index as usize))
            .map(|node| {
                (
                    FocusTarget::Node(node.id.clone()),
                    display_name(&node.name, &node.id).to_owned(),
                )
            }),
        crate::canvas::Selection::Link { id } => scene
            .link_index(id)
            .and_then(|index| snapshot.links.get(index as usize))
            .map(|link| {
                (
                    FocusTarget::Link(link.id.clone()),
                    link_display_name(link).to_owned(),
                )
            }),
        _ => None,
    };
    if let Some(port_children) = ports::selected_port_links(state, scene, snapshot) {
        children.extend(port_children);
        return Column::with_children(children).spacing(8).into();
    }
    if let Some((target, name)) = selected {
        children.push(selected_source_button(target, name));
    } else {
        children.push(
            container(
                row![
                    ui::icon(Icon::Crosshair, 14.0, ui::TEXT_SECONDARY),
                    text("先在画布、搜索或异常列表中选中节点或链路")
                        .size(12)
                        .color(ui::TEXT_SECONDARY)
                        .wrapping(Wrapping::WordOrGlyph),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(9)
            .width(Length::Fill)
            .style(|_| ui::soft_note_style(false))
            .into(),
        );
    }
    state
        .workbench
        .quick_sources
        .ensure(scene, state.summary.as_ref());
    let total = state.workbench.quick_sources.len();
    children.push(section_line(
        "快速设为事故源",
        format!("{total} 项节点 / 链路异常"),
    ));
    if total == 0 {
        children.push(muted_note(
            "当前网络没有记录的节点或链路异常，可从搜索选择任意对象。",
        ));
    } else {
        let (_, _, page, pages) = page_bounds(
            state,
            PanelPage::IncidentQuick,
            total,
            QUICK_SOURCE_PAGE_SIZE,
        );
        let page_sources = quick_source_page(state, scene, page);
        if page_sources.iter().any(|source| source.filtered_out) {
            children.push(muted_note("筛选外链路点击后会临时解除筛选并定位。"));
        }
        for source in page_sources {
            children.push(quick_source_button(source));
        }
        children.extend(pager_row(
            state,
            PanelPage::IncidentQuick,
            total,
            page,
            pages,
            QUICK_SOURCE_PAGE_SIZE,
        ));
    }
    Column::with_children(children).spacing(8).into()
}

fn quick_source_page(state: &AppState, scene: &Scene, page: usize) -> Vec<QuickSource> {
    let mut sources = state
        .workbench
        .quick_sources
        .page(page, QUICK_SOURCE_PAGE_SIZE);
    for source in &mut sources {
        let FocusTarget::Link(id) = &source.target else {
            continue;
        };
        if let Some(link_index) = scene.link_index(id) {
            source.filtered_out = link_is_filtered_out(state, scene, link_index);
        }
    }
    sources
}

fn selected_source_button(target: FocusTarget, name: String) -> Element<'static, Message> {
    button(
        row![
            ui::icon(Icon::Siren, 14.0, iced::Color::WHITE),
            text(format!("设为事故源：{}", super::truncate_chars(&name, 18)))
                .size(13)
                .color(iced::Color::WHITE)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(Message::SetIncidentSource(target))
    .style(ui::danger_button_style)
    .padding([7, 11])
    .width(Length::Fill)
    .into()
}

fn source_summary_card(source: &IncidentSource, source_name: String) -> Element<'static, Message> {
    let source_target = match source {
        IncidentSource::Node(id) => FocusTarget::Node(id.clone()),
        IncidentSource::Link(id) => FocusTarget::Link(id.clone()),
    };
    let source_details: Element<'static, Message> = Column::with_children(vec![
        text(source_name)
            .size(14)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill)
            .into(),
        text(match source {
            IncidentSource::Node(_) => "假设事故源 · 网元",
            IncidentSource::Link(_) => "假设事故源 · 链路",
        })
        .size(12)
        .color(ui::TEXT_SECONDARY)
        .into(),
    ])
    .spacing(1)
    .width(Length::Fill)
    .into();
    container(
        Column::with_children(vec![
            row![
                container(ui::icon(Icon::Siren, 17.0, ui::DANGER))
                    .width(Length::Fixed(32.0))
                    .height(Length::Fixed(32.0))
                    .center_x(Length::Fixed(32.0))
                    .center_y(Length::Fixed(32.0))
                    .style(|_| ui::danger_icon_style()),
                source_details,
            ]
            .spacing(7)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
            row![
                button(
                    row![
                        ui::icon(Icon::LocateFixed, 12.0, ui::PRIMARY),
                        text("定位事故源").size(12).color(ui::PRIMARY),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::Locate(source_target))
                .style(ui::ghost_button_style)
                .padding([3, 1]),
                button(
                    row![
                        ui::icon(Icon::Maximize2, 12.0, ui::PRIMARY),
                        text("适应范围").size(12).color(ui::PRIMARY),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::FitIncident)
                .style(ui::ghost_button_style)
                .padding([3, 1]),
                space::horizontal(),
                button(
                    row![
                        ui::icon(Icon::X, 12.0, ui::DANGER),
                        text("清除").size(12).color(ui::DANGER),
                    ]
                    .spacing(3)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::ClearIncident)
                .style(ui::danger_outline_button_style)
                .padding([3, 2]),
            ]
            .spacing(3)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
        ])
        .spacing(5)
        .width(Length::Fill),
    )
    .padding(9)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn quick_source_button(source: QuickSource) -> Element<'static, Message> {
    let endpoints = source.endpoint_pair().map(str::to_owned);
    let metadata = source.metadata_text();
    let status_color = ui::status_color(source.status);
    let mut rows = vec![Row::with_children(vec![
        ui::icon(Icon::Siren, 13.0, status_color).into(),
        text(source.title)
            .size(13)
            .font(ui::medium_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill)
            .into(),
    ])
    .spacing(6)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .clip(true)
    .into()];
    if let Some(endpoints) = endpoints {
        rows.push(
            text(endpoints)
                .size(12)
                .color(status_color)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .into(),
        );
    }
    let action = container(
        text("设为源")
            .size(12)
            .color(ui::DANGER)
            .wrapping(Wrapping::None),
    )
    .width(Length::Fixed(42.0))
    .center_x(Length::Fixed(42.0))
    .clip(true);
    rows.push(
        Row::with_children(vec![
            text(metadata)
                .size(12)
                .color(status_color)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .into(),
            action.into(),
        ])
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .clip(true)
        .into(),
    );
    button(
        Column::with_children(rows)
            .spacing(2)
            .width(Length::Fill)
            .clip(true),
    )
    .on_press(Message::SetIncidentSource(source.target))
    .style(ui::list_button_style(false))
    .padding([5, 6])
    .width(Length::Fill)
    .clip(true)
    .into()
}

fn incident_controls(incident: &super::super::IncidentState) -> Element<'static, Message> {
    let radii = incident_radius_buttons(incident);
    let directions = incident_direction_buttons(incident);
    container(
        Column::with_children(vec![
            row![
                text("邻接跳数")
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::TEXT_SECONDARY)
                    .width(Length::Fixed(54.0)),
                Row::with_children(radii).spacing(2).width(Length::Fill),
            ]
            .align_y(Alignment::Center)
            .into(),
            row![
                text("方向")
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::TEXT_SECONDARY)
                    .width(Length::Fixed(54.0)),
                Row::with_children(directions)
                    .spacing(2)
                    .width(Length::Fill),
            ]
            .align_y(Alignment::Center)
            .into(),
        ])
        .spacing(6),
    )
    .padding(8)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn incident_radius_buttons(
    incident: &super::super::IncidentState,
) -> Vec<Element<'static, Message>> {
    (1..=8)
        .map(|radius| {
            let active = incident.radius == radius;
            button(
                container(text(radius.to_string()).size(12).color(if active {
                    iced::Color::WHITE
                } else {
                    ui::TEXT_SECONDARY
                }))
                .width(Length::Fill)
                .center_x(Length::Fill),
            )
            .on_press(Message::SetIncidentRadius(radius))
            .style(ui::segment_style(active))
            .padding([5, 3])
            .width(Length::Fill)
            .into()
        })
        .collect()
}

fn incident_direction_buttons(
    incident: &super::super::IncidentState,
) -> Vec<Element<'static, Message>> {
    IncidentDirection::ALL
        .into_iter()
        .map(|direction| {
            let active = incident.direction == direction;
            button(
                container(text(direction.label()).size(12).color(if active {
                    iced::Color::WHITE
                } else {
                    ui::TEXT_SECONDARY
                }))
                .width(Length::Fill)
                .center_x(Length::Fill),
            )
            .on_press(Message::SetIncidentDirection(direction))
            .style(ui::segment_style(active))
            .padding([5, 4])
            .width(Length::Fill)
            .into()
        })
        .collect()
}

fn incident_stat(
    label: &'static str,
    count: usize,
    unit: &'static str,
    color: iced::Color,
) -> Element<'static, Message> {
    container(
        Column::with_children(vec![
            row![
                text(count.to_string())
                    .size(17)
                    .font(ui::semibold_font())
                    .color(color),
                text(unit).size(12).color(ui::TEXT_SECONDARY),
            ]
            .spacing(3)
            .align_y(Alignment::End)
            .into(),
            text(label).size(12).color(ui::TEXT_SECONDARY).into(),
        ])
        .spacing(1),
    )
    .padding([7, 8])
    .width(Length::Fill)
    .style(|_| ui::stat_tile_style())
    .into()
}

fn node_target_section(
    state: &AppState,
    scene: &Scene,
    title: &'static str,
    nodes: &[NodeIndex],
    distances: &[Option<u8>],
    key: PanelPage,
    empty: &'static str,
) -> Vec<Element<'static, Message>> {
    let support_only = key == PanelPage::IncidentSupportNodes;
    let mut children = vec![section_line(title, format!("{} 台", nodes.len()))];
    if nodes.is_empty() {
        children.push(muted_note(empty));
        return children;
    }
    if support_only {
        children.push(muted_note(
            "邻域外业务端点由包内支撑关系推定，不占邻接半径。",
        ));
    }
    let snapshot = scene.snapshot();
    let (start, end, page, pages) = page_bounds(state, key, nodes.len(), super::PANEL_PAGE_SIZE);
    for node_index in &nodes[start..end] {
        let Some(node) = snapshot.nodes.get(*node_index as usize) else {
            continue;
        };
        let suffix = if support_only {
            " · 邻域外业务端点".to_owned()
        } else {
            distances
                .get(*node_index as usize)
                .and_then(|distance| *distance)
                .map_or_else(String::new, |distance| {
                    if distance == 0 {
                        " · 0跳源端点".to_owned()
                    } else {
                        format!(" · 邻接 {distance} 跳")
                    }
                })
        };
        let selected = matches!(
            &state.selection,
            Selection::Node { id } if id == &node.id
        ) || matches!(
            &state.selection,
            Selection::Nodes { ids } if ids.len() == 1 && ids[0].as_str() == node.id
        );
        let mut row_children: Vec<Element<'static, Message>> = vec![
            ui::icon(Icon::Monitor, 14.0, ui::status_color(node.status)).into(),
            Column::with_children(vec![
                text(display_name(&node.name, &node.id).to_owned())
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
                text(format!("{}{}", status_text(node.status), suffix))
                    .size(12)
                    .color(ui::status_color(node.status))
                    .into(),
            ])
            .spacing(1)
            .width(Length::Fill)
            .into(),
        ];
        if !selected {
            row_children.push(ui::icon(Icon::LocateFixed, 12.0, ui::TEXT_SECONDARY).into());
        }
        let row = button(
            Row::with_children(row_children)
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .on_press(Message::Locate(FocusTarget::Node(node.id.clone())))
        .style(ui::list_button_style(false))
        .padding([5, 6])
        .width(Length::Fill);
        if selected {
            children.push(
                Row::with_children(vec![
                    row.into(),
                    button(
                        text("查看依据 ↑")
                            .size(11)
                            .font(ui::medium_font())
                            .color(ui::PRIMARY),
                    )
                    .on_press(Message::ShowIncidentBasis)
                    .style(ui::ghost_button_style)
                    .padding([5, 6])
                    .into(),
                ])
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
            );
        } else {
            children.push(row.into());
        }
    }
    children.extend(pager_row(
        state,
        key,
        nodes.len(),
        page,
        pages,
        super::PANEL_PAGE_SIZE,
    ));
    children
}

fn link_target_section(
    state: &AppState,
    scene: &Scene,
    title: &'static str,
    links: &[LinkIndex],
    analysis: Option<&IncidentAnalysis>,
    key: PanelPage,
    empty: &'static str,
) -> Vec<Element<'static, Message>> {
    let mut children = vec![section_line(title, format!("{} 条", links.len()))];
    if links.is_empty() {
        children.push(muted_note(empty));
        return children;
    }
    let snapshot = scene.snapshot();
    let depths = analysis.and_then(|analysis| match key {
        PanelPage::IncidentLinks => Some(analysis.link_distances.as_slice()),
        PanelPage::IncidentSupport => Some(analysis.support_depths.as_slice()),
        _ => None,
    });
    let basis_analysis = matches!(
        key,
        PanelPage::IncidentBusiness | PanelPage::IncidentSupport
    )
    .then_some(analysis)
    .flatten();
    let (start, end, page, pages) = page_bounds(state, key, links.len(), super::PANEL_PAGE_SIZE);
    for link_index in &links[start..end] {
        let Some(link) = snapshot.links.get(*link_index as usize) else {
            continue;
        };
        let depth = depths
            .and_then(|depths| depths.get(*link_index as usize))
            .and_then(|depth| *depth);
        let depth = link_depth_label(key, depth).unwrap_or_default();
        let mut subtitle = format!(
            "{} · {} · {}",
            link_endpoint_pair(scene, *link_index),
            layer_label_cn(link.layer),
            status_text(link.status)
        );
        if !depth.is_empty() {
            subtitle.push_str(" · ");
            subtitle.push_str(&depth);
        }
        let link_id = link.id.clone();
        let row = link_target_button(
            link_display_name(link).to_owned(),
            subtitle,
            FocusTarget::Link(link_id.clone()),
            link.status,
        );
        if basis_analysis.is_some_and(|analysis| analysis.has_support_basis(*link_index)) {
            children.push(
                Row::with_children(vec![
                    row,
                    button(
                        text("依据")
                            .size(11)
                            .font(ui::medium_font())
                            .color(ui::PRIMARY)
                            .wrapping(Wrapping::None),
                    )
                    .on_press(Message::ShowIncidentLinkBasis(link_id))
                    .style(ui::ghost_button_style)
                    .padding([5, 6])
                    .into(),
                ])
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
            );
        } else {
            children.push(row);
        }
    }
    children.extend(pager_row(
        state,
        key,
        links.len(),
        page,
        pages,
        super::PANEL_PAGE_SIZE,
    ));
    children
}

fn group_target_section(
    state: &AppState,
    scene: &Scene,
    title: &'static str,
    groups: &[String],
    key: PanelPage,
    empty: &'static str,
) -> Vec<Element<'static, Message>> {
    let mut children = vec![section_line(title, format!("{} 个", groups.len()))];
    if groups.is_empty() {
        children.push(muted_note(empty));
        return children;
    }
    let snapshot = scene.snapshot();
    let index = scene.network_index();
    let (start, end, page, pages) = page_bounds(state, key, groups.len(), super::PANEL_PAGE_SIZE);
    for id in &groups[start..end] {
        let name = index
            .group_index(id)
            .and_then(|group| snapshot.groups.get(group as usize))
            .map_or_else(
                || "未命名分组".to_owned(),
                |group| display_name(&group.name, &group.id).to_owned(),
            );
        children.push(
            button(
                row![
                    ui::icon(Icon::ListTree, 14.0, ui::PRIMARY),
                    text(name)
                        .size(13)
                        .font(ui::medium_font())
                        .color(ui::TEXT)
                        .wrapping(Wrapping::WordOrGlyph)
                        .width(Length::Fill),
                    ui::icon(Icon::LocateFixed, 12.0, ui::TEXT_SECONDARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Locate(FocusTarget::Group(id.clone())))
            .style(ui::list_button_style(false))
            .padding([5, 6])
            .width(Length::Fill)
            .into(),
        );
    }
    children.extend(pager_row(
        state,
        key,
        groups.len(),
        page,
        pages,
        super::PANEL_PAGE_SIZE,
    ));
    children
}

fn source_title(scene: &Scene, source: &IncidentSource) -> String {
    let snapshot = scene.snapshot();
    let index = scene.network_index();
    match source {
        IncidentSource::Node(id) => index
            .node_index(id)
            .and_then(|node| snapshot.nodes.get(node as usize))
            .map_or_else(
                || "未知网元".to_owned(),
                |node| display_name(&node.name, &node.id).to_owned(),
            ),
        IncidentSource::Link(id) => index
            .link_index(id)
            .and_then(|link| snapshot.links.get(link as usize))
            .map_or_else(
                || "未知链路".to_owned(),
                |link| link_display_name(link).to_owned(),
            ),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_quick_sources, display_name, empty_panel, group_target_section, incident_controls,
        incident_direction_buttons, incident_radius_buttons, link_depth_label, link_display_name,
        link_endpoint_pair, link_target_section, quick_source_button, quick_source_for_link,
        quick_source_page, selected_source_button, source_summary_card, AppState, PanelPage,
        QuickSource, QuickSourceCache, QuickSourceKind,
    };
    use crate::analysis::{
        FocusTarget, IncidentAnalysis, IncidentDirection, IncidentSource, NetworkSummary, ViewMode,
    };
    use crate::app::{boot, update, Message, SceneOrigin, TemporaryReturnKind};
    use crate::canvas::Selection;
    use crate::cli::CliOptions;
    use crate::pipeline::load_pipeline;
    use iced::advanced::{layout, widget::tree};
    use iced::widget::{Column, Row};
    use iced::{Element, Length, Size};
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::Arc;
    use topo_core::{Direction, Extensions, Layer, Limits, Link, Point, Status};
    use topo_render::Scene;

    fn fixture_path(file: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/sample")
            .join(file)
    }

    fn scene_from_value(value: serde_json::Value) -> Scene {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        let positions = vec![Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        Scene::from_validated(&package, &positions, &|| false).unwrap()
    }

    fn fixture_state(file: &str) -> AppState {
        let loaded = load_pipeline(&fixture_path(file)).unwrap();
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.canvas_logical_size = Some(Size::new(800.0, 600.0));
        state.content_logical_size = Size::new(1_440.0, 900.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(loaded, Some(SceneOrigin::File));
        state.loading = false;
        state
    }

    fn layout_max_right(layout: layout::Layout<'_>) -> f32 {
        let bounds = layout.bounds();
        layout
            .children()
            .map(layout_max_right)
            .fold(bounds.x + bounds.width, f32::max)
    }

    fn assert_segment_labels_are_centered(
        buttons: Vec<Element<'static, Message>>,
        width: f32,
        expected: usize,
    ) {
        let mut row: Element<'static, Message> = Row::with_children(buttons)
            .spacing(2)
            .width(Length::Fill)
            .into();
        let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&row);
        let node = row.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, 40.0)),
        );
        assert!((node.size().width - width).abs() < 0.5);
        let row_layout = layout::Layout::new(&node);
        let buttons = row_layout.children().collect::<Vec<_>>();
        assert_eq!(buttons.len(), expected);
        for button in buttons {
            let button_bounds = button.bounds();
            let content = button.children().next().expect("button content");
            let label = content.children().next().expect("centered segment label");
            let button_center = button_bounds.x + button_bounds.width * 0.5;
            let label_center = label.bounds().x + label.bounds().width * 0.5;
            assert!(
                (button_center - label_center).abs() <= 0.55,
                "button center {button_center} != label center {label_center}"
            );
        }
    }

    fn assert_quick_source_fits(source: QuickSource, width: f32) -> (f32, f32) {
        let is_link = matches!(&source.kind, QuickSourceKind::Link { .. });
        let mut element = quick_source_button(source);
        let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&element);
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, 2_000.0)),
        );
        assert!((node.size().width - width).abs() < 0.5);
        let layout = layout::Layout::new(&node);
        assert!(
            layout_max_right(layout) <= width + 0.5,
            "quick-source row overflowed {width}pt"
        );
        let content = layout.children().next().expect("button content");
        let rows = content.children().collect::<Vec<_>>();
        assert_eq!(rows.len(), if is_link { 3 } else { 2 });
        let title_row = rows[0].children().collect::<Vec<_>>();
        assert_eq!(title_row.len(), 2);
        let title = title_row[1];
        assert!(
            title.bounds().width >= content.bounds().width - 19.5,
            "quick-source title must use the width after the alarm icon"
        );
        if is_link {
            let endpoints = rows[1];
            assert!(endpoints.bounds().width >= content.bounds().width - 0.5);
        }
        let metadata_row = rows.last().expect("metadata row");
        let metadata_row = metadata_row.children().collect::<Vec<_>>();
        assert_eq!(metadata_row.len(), 2);
        let metadata = metadata_row[0];
        let action = metadata_row[1];
        assert!((action.bounds().width - 42.0).abs() <= 0.5);
        assert!(
            metadata.bounds().width >= content.bounds().width - 48.5,
            "quick-source metadata must use the row left of the fixed action"
        );
        assert!(
            metadata.bounds().height <= action.bounds().height + 0.5,
            "short source metadata must stay on one line"
        );
        let metadata_center = metadata.bounds().y + metadata.bounds().height * 0.5;
        let action_center = action.bounds().y + action.bounds().height * 0.5;
        assert!(
            (metadata_center - action_center).abs() <= 0.5,
            "metadata and action must share one row"
        );
        assert!(
            action.bounds().x + action.bounds().width
                <= content.bounds().x + content.bounds().width + 0.5
        );
        assert!(
            (action.bounds().x + action.bounds().width
                - (content.bounds().x + content.bounds().width))
                .abs()
                <= 0.5,
            "source action must sit at the far right of the metadata row"
        );
        (node.size().height, title.bounds().height)
    }

    fn assert_panel_element_fits(
        mut element: Element<'static, Message>,
        width: f32,
    ) -> layout::Node {
        let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&element);
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, 2_000.0)),
        );
        assert!((node.size().width - width).abs() < 0.5);
        assert!(
            layout_max_right(layout::Layout::new(&node)) <= width + 0.5,
            "panel element overflowed {width}pt"
        );
        node
    }

    #[test]
    fn quick_sources_cache_only_anomalous_nodes_and_links_and_paginate() {
        let loaded = load_pipeline(&fixture_path("operations.topo.json")).unwrap();
        let summary = NetworkSummary::from_scene(&loaded.scene);
        let cache = QuickSourceCache::default();
        cache.ensure(&loaded.scene, Some(&summary));
        assert_eq!(cache.len(), 3);
        let all = cache.all();
        assert!(all
            .iter()
            .all(|source| !matches!(source.target, FocusTarget::Port(_))));
        let first = cache.page(0, 2);
        let second = cache.page(1, 2);
        assert_eq!(first.len(), 2);
        assert_eq!(second.len(), 1);
        assert_ne!(first[0].target, second[0].target);
    }

    #[test]
    fn quick_source_page_marks_current_filters_without_mutating_the_scene_cache() {
        let mut state = fixture_state("operations.topo.json");
        let _ = update(&mut state, Message::SetView(ViewMode::Physical));
        let scene = Arc::clone(state.scene.as_ref().unwrap());
        state
            .workbench
            .quick_sources
            .ensure(&scene, state.summary.as_ref());
        let cached_before = state.workbench.quick_sources.all();
        assert_eq!(cached_before.len(), 3);

        let physical_page = quick_source_page(&state, &scene, 0);
        let physical_vpn = physical_page
            .iter()
            .find(|source| source.target == FocusTarget::Link("vpn-100".to_owned()))
            .expect("VPN is on the current quick-source page");
        let physical_phy_two = physical_page
            .iter()
            .find(|source| source.target == FocusTarget::Link("phy-2".to_owned()))
            .expect("physical link is on the current quick-source page");
        assert!(physical_vpn.filtered_out);
        assert!(!physical_phy_two.filtered_out);
        assert_eq!(state.workbench.quick_sources.all(), cached_before);

        for width in [214.0_f32, 304.0] {
            let panel = empty_panel(&state, &scene, scene.snapshot());
            assert_panel_element_fits(panel, width);
        }

        let _ = update(&mut state, Message::SetView(ViewMode::L3));
        let l3_page = quick_source_page(&state, &scene, 0);
        assert!(l3_page
            .iter()
            .find(|source| source.target == FocusTarget::Link("phy-2".to_owned()))
            .is_some_and(|source| source.filtered_out));
        assert!(l3_page
            .iter()
            .find(|source| source.target == FocusTarget::Link("vpn-100".to_owned()))
            .is_some_and(|source| !source.filtered_out));

        let _ = update(&mut state, Message::SetView(ViewMode::Physical));
        let filtered_source = quick_source_page(&state, &scene, 0)
            .into_iter()
            .find(|source| source.target == FocusTarget::Link("vpn-100".to_owned()))
            .unwrap();
        assert!(filtered_source.filtered_out);
        let _ = update(
            &mut state,
            Message::SetIncidentSource(filtered_source.target),
        );
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert_eq!(state.layers, ViewMode::Comprehensive.layer_mask());
        assert_eq!(state.incident.as_ref().unwrap().radius, 1);
        assert_eq!(
            state.incident.as_ref().unwrap().source,
            IncidentSource::Link("vpn-100".to_owned())
        );
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Locate)
        );
        assert!(state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.text.contains("Esc 返回")));

        let _ = state.handle_escape();
        assert_eq!(state.view_mode, ViewMode::Physical);
        assert_eq!(state.layers, ViewMode::Physical.layer_mask());
        assert!(state.incident.is_none());
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn incident_link_sections_with_basis_actions_fit_narrow_panels() {
        let mut state = fixture_state("operations.topo.json");
        let _ = update(&mut state, Message::SetView(ViewMode::Physical));
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Link("phy-1".to_owned())),
        );
        let scene = Arc::clone(state.scene.as_ref().unwrap());
        let analysis = Arc::clone(&state.incident.as_ref().unwrap().analysis);
        for width in [214.0_f32, 304.0] {
            let mut children = link_target_section(
                &state,
                &scene,
                "关联逻辑链路",
                &analysis.affected_business_links,
                Some(&analysis),
                PanelPage::IncidentBusiness,
                "当前范围内没有关联逻辑链路",
            );
            children.extend(link_target_section(
                &state,
                &scene,
                "跨层依赖",
                &analysis.support_links,
                Some(&analysis),
                PanelPage::IncidentSupport,
                "当前范围没有跨层依赖",
            ));
            let panel: Element<'static, Message> = Column::with_children(children)
                .spacing(8)
                .width(Length::Fill)
                .into();
            assert_panel_element_fits(panel, width);
        }
        state.tile_pool.cancel_all();
    }

    #[test]
    fn link_rows_follow_declared_direction_and_fallback_to_ids() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incident-link-direction",
            "name": "Incident link direction",
            "nodes": [
                {"id": "edge-a", "name": "Edge A", "layers": ["physical"]},
                {"id": "edge-b", "name": "Edge B", "layers": ["physical"]}
            ],
            "ports": [
                {"id": "edge-a:p1", "node_id": "edge-a", "name": "P1", "status": "up"},
                {"id": "edge-b:p1", "node_id": "edge-b", "name": "P1", "status": "up"},
                {"id": "edge-a:p2", "node_id": "edge-a", "name": "P2", "status": "up"},
                {"id": "edge-b:p2", "node_id": "edge-b", "name": "P2", "status": "up"}
            ],
            "links": [
                {
                    "id": "forward-link",
                    "name": "Declared forward",
                    "layer": "physical",
                    "source_port": "edge-b:p1",
                    "target_port": "edge-a:p1",
                    "direction": "forward",
                    "status": "degraded"
                },
                {
                    "id": "both-link",
                    "name": "Declared both",
                    "layer": "physical",
                    "source_port": "edge-a:p2",
                    "target_port": "edge-b:p2",
                    "direction": "both",
                    "status": "up"
                }
            ]
        }));
        let forward = scene.link_index("forward-link").unwrap();
        let both = scene.link_index("both-link").unwrap();
        assert_eq!(link_endpoint_pair(&scene, forward), "Edge B → Edge A");
        assert_eq!(link_endpoint_pair(&scene, both), "Edge A ↔ Edge B");

        let quick = quick_source_for_link(&scene, forward).unwrap();
        assert_eq!(quick.title, "Declared forward");
        assert_eq!(quick.endpoint_pair(), Some("Edge B → Edge A"));
        assert_eq!(quick.metadata_text(), "物理 · 劣化");
        let quick_sources = build_quick_sources(&scene, &NetworkSummary::from_scene(&scene));
        assert!(quick_sources.iter().any(|source| {
            source.target == FocusTarget::Link("forward-link".to_owned())
                && source.endpoint_pair() == Some("Edge B → Edge A")
                && source.metadata_text() == "物理 · 劣化"
        }));

        let fallback_link = Link {
            id: "fallback-id".to_owned(),
            name: String::new(),
            layer: Layer::Physical,
            source_port: String::new(),
            target_port: String::new(),
            direction: Direction::Forward,
            status: Status::Up,
            supports: Vec::new(),
            extensions: Extensions::new(),
        };
        assert_eq!(link_display_name(&fallback_link), "fallback-id");
        assert_eq!(display_name(" \t", "node-id"), "node-id");
    }

    #[test]
    fn adjacency_and_support_labels_do_not_misstate_zero_dependency_depth() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incident-depth-labels",
            "name": "Incident depth labels",
            "nodes": [
                {"id": "n0", "name": "N0", "layers": ["physical", "l3"]},
                {"id": "n1", "name": "N1", "layers": ["physical", "l3"]},
                {"id": "n2", "name": "N2", "layers": ["physical", "l3"]}
            ],
            "ports": [
                {"id": "n0:p0", "node_id": "n0", "name": "P0", "status": "up"},
                {"id": "n1:p0", "node_id": "n1", "name": "P0", "status": "up"},
                {"id": "n1:p1", "node_id": "n1", "name": "P1", "status": "up"},
                {"id": "n2:p1", "node_id": "n2", "name": "P1", "status": "up"}
            ],
            "links": [
                {
                    "id": "physical-source",
                    "name": "Physical source",
                    "layer": "physical",
                    "source_port": "n0:p0",
                    "target_port": "n1:p0",
                    "direction": "both",
                    "status": "up"
                },
                {
                    "id": "adjacent-carrier",
                    "name": "Adjacent carrier",
                    "layer": "l3",
                    "source_port": "n1:p1",
                    "target_port": "n2:p1",
                    "direction": "both",
                    "status": "up",
                    "supports": ["physical-source"]
                }
            ]
        }));
        let analysis = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link("physical-source".to_owned()),
            2,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();
        let source = scene.link_index("physical-source").unwrap();
        let adjacent_carrier = scene.link_index("adjacent-carrier").unwrap();
        assert_eq!(analysis.link_distances[source as usize], Some(0));
        assert_eq!(analysis.link_distances[adjacent_carrier as usize], Some(1));
        assert!(analysis.support_links.contains(&adjacent_carrier));
        assert_eq!(analysis.support_depths[adjacent_carrier as usize], Some(0));
        assert!(analysis.has_support_basis(adjacent_carrier));
        assert_eq!(
            analysis.support_chain(adjacent_carrier),
            Some(vec![source, adjacent_carrier])
        );

        assert_eq!(
            link_depth_label(PanelPage::IncidentLinks, Some(0)).as_deref(),
            Some("源链路")
        );
        assert_eq!(
            link_depth_label(PanelPage::IncidentLinks, Some(3)).as_deref(),
            Some("邻接 3 跳")
        );
        assert_eq!(
            link_depth_label(PanelPage::IncidentSupport, Some(0)).as_deref(),
            Some("同时属于邻接范围")
        );
        assert_eq!(
            link_depth_label(PanelPage::IncidentSupport, Some(2)).as_deref(),
            Some("依赖深度 2")
        );
    }

    #[test]
    fn provider_wan_radius_one_exposes_and_locates_both_remote_ce() {
        let loaded = load_pipeline(&fixture_path("provider-wan.topo.json")).unwrap();
        let analysis = IncidentAnalysis::compute(
            &loaded.scene,
            IncidentSource::Link("wan-phy-p1-p2".to_owned()),
            1,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();
        let support_names = analysis
            .support_only_nodes
            .iter()
            .filter_map(|node| loaded.scene.snapshot().nodes.get(*node as usize))
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>();
        assert!(support_names.contains(&"客户 CE-A"));
        assert!(support_names.contains(&"客户 CE-B"));
        assert!(!analysis.support_links.is_empty());

        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.canvas_logical_size = Some(Size::new(800.0, 600.0));
        state.content_logical_size = Size::new(1440.0, 900.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(loaded, Some(crate::app::SceneOrigin::File));
        state.loading = false;
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Link("wan-phy-p1-p2".to_owned())),
        );
        let _ = update(&mut state, Message::SetIncidentRadius(1));
        let incident = state.incident.as_ref().unwrap();
        assert_eq!(incident.radius, 1);
        assert_eq!(
            incident
                .analysis
                .support_only_nodes
                .iter()
                .filter_map(|node| state.scene.as_ref()?.snapshot().nodes.get(*node as usize))
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            vec!["w03", "w04"]
        );
        for id in ["w03", "w04"] {
            let support_node = state
                .scene
                .as_ref()
                .unwrap()
                .node_index(id)
                .expect("support node exists");
            assert!(analysis.node_path(support_node).is_none());
            let _ = update(
                &mut state,
                Message::Locate(FocusTarget::Node(id.to_owned())),
            );
            assert!(matches!(&state.selection, Selection::Node { id: selected } if selected == id));
        }
    }

    #[test]
    fn control_only_link_keeps_only_endpoints_and_does_not_expand_neighbors() {
        let loaded = load_pipeline(&fixture_path("evpn-fabric.topo.json")).unwrap();
        let analysis = IncidentAnalysis::compute(
            &loaded.scene,
            IncidentSource::Link("dc-keepalive".to_owned()),
            4,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();
        assert!(analysis.source_control_only);
        assert_eq!(analysis.source_nodes.len(), 2);
        let mut affected_nodes = analysis.affected_nodes.clone();
        affected_nodes.sort_unstable();
        assert_eq!(affected_nodes, analysis.source_nodes);
        assert!(analysis.neighborhood_links.is_empty());
        assert!(analysis.support_links.is_empty());
        assert!(analysis.support_only_nodes.is_empty());
        assert!(analysis.affected_business_links.is_empty());
    }

    #[test]
    fn incident_radius_controls_fit_eight_compact_options_in_the_right_panel() {
        let loaded = load_pipeline(&fixture_path("operations.topo.json")).unwrap();
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.canvas_logical_size = Some(Size::new(800.0, 600.0));
        state.content_logical_size = Size::new(720.0, 480.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(loaded, Some(crate::app::SceneOrigin::File));
        state.loading = false;
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
        );
        let incident = state.incident.as_ref().unwrap();
        assert_eq!(incident.radius, 1);
        for width in [214.0_f32, 304.0] {
            let radii = incident_radius_buttons(incident);
            assert_eq!(radii.len(), 8);
            assert_segment_labels_are_centered(radii, width - 16.0 - 54.0, 8);
            let directions = incident_direction_buttons(incident);
            assert_eq!(directions.len(), 3);
            assert_segment_labels_are_centered(directions, width - 16.0 - 54.0, 3);

            let mut controls = incident_controls(incident);
            let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
            let mut tree = tree::Tree::new(&controls);
            let node = controls.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(width, 120.0)),
            );
            assert!((node.size().width - width).abs() < 0.5);
            assert!(
                layout_max_right(layout::Layout::new(&node)) <= width + 0.5,
                "incident controls overflowed {width}pt"
            );
        }
        state.tile_pool.cancel_all();
    }

    #[test]
    fn quick_source_rows_wrap_long_chinese_and_ascii_without_covering_the_action() {
        let loaded = load_pipeline(&fixture_path("branch-ha.topo.json")).unwrap();
        let summary = NetworkSummary::from_scene(&loaded.scene);
        let source = build_quick_sources(&loaded.scene, &summary)
            .into_iter()
            .find(|source| {
                matches!(
                    &source.target,
                    FocusTarget::Link(id) if id == "br-phy-ar1-fw2"
                )
            })
            .expect("branch-ha degraded link is a quick source");
        assert_eq!(source.title, "AR-01 至 FW-02 备用业务物理链路（劣化）");
        assert_eq!(source.endpoint_pair(), Some("出口 AR-01 ↔ 安全 FW-02"));
        assert_eq!(source.metadata_text(), "物理 · 劣化");
        for width in [214.0_f32, 304.0] {
            let (_, title_height) = assert_quick_source_fits(source.clone(), width);
            if width == 304.0 {
                assert!(
                    title_height <= 20.0,
                    "the full link title should fit once action is on the metadata row"
                );
            }
        }

        let long_ascii = QuickSource {
            target: FocusTarget::Link("long-ascii-source".to_owned()),
            title: "AR-01_TO_FW-02_BACKUP_BUSINESS_PHYSICAL_LINK_WITH_A_LONG_UNBROKEN_IDENTIFIER"
                .to_owned(),
            kind: QuickSourceKind::Link {
                endpoints: "AR-01-CORE-EDGE-PRIMARY-DEVICE → FW-02-CORE-EDGE-BACKUP-DEVICE"
                    .to_owned(),
                layer: Layer::Physical,
            },
            status: Status::Degraded,
            filtered_out: true,
        };
        assert_eq!(long_ascii.metadata_text(), "筛选外 · 物理 · 劣化");
        for width in [214.0_f32, 304.0] {
            let (height, _) = assert_quick_source_fits(long_ascii.clone(), width);
            assert!(
                height > 48.0,
                "long quick-source text should wrap instead of staying on one line"
            );
        }

        let operations = load_pipeline(&fixture_path("operations.topo.json")).unwrap();
        let node_source = build_quick_sources(
            &operations.scene,
            &NetworkSummary::from_scene(&operations.scene),
        )
        .into_iter()
        .find(|source| source.target == FocusTarget::Node("ag-01".to_owned()))
        .expect("operations anomalous node is a quick source");
        assert_eq!(node_source.endpoint_pair(), None);
        assert_eq!(node_source.metadata_text(), "网元 · 劣化");
        for width in [214.0_f32, 304.0] {
            assert_quick_source_fits(node_source.clone(), width);
        }
    }

    #[test]
    fn incident_source_card_keeps_title_width_and_actions_together() {
        let source = IncidentSource::Link("fw-hrp".to_owned());
        for width in [214.0_f32, 304.0] {
            let card = source_summary_card(&source, "FW-01 / FW-02 HRP 心跳".to_owned());
            let node = assert_panel_element_fits(card, width);
            let layout = layout::Layout::new(&node);
            let content = layout.children().next().expect("source card content");
            let rows = content.children().collect::<Vec<_>>();
            assert_eq!(rows.len(), 2);

            let title_row = rows[0].children().collect::<Vec<_>>();
            assert_eq!(title_row.len(), 2);
            let title = title_row[1];
            assert!(
                title.bounds().width >= width - 57.5,
                "source title must use the full width beside the source icon"
            );

            let action_row = rows[1].children().collect::<Vec<_>>();
            assert_eq!(action_row.len(), 4);
            let clear = action_row[3];
            let content_right = content.bounds().x + content.bounds().width;
            assert!(
                (clear.bounds().x + clear.bounds().width - content_right).abs() <= 0.5,
                "clear action must sit at the far right of the action row"
            );
        }
    }

    #[test]
    fn long_selected_source_and_group_names_fit_narrow_panels() {
        let long_group_name = "长".repeat(256);
        let long_node_name = "设备".repeat(128);
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incident-long-panel-labels",
            "name": "Incident long panel labels",
            "groups": [
                {"id": "long-group", "name": long_group_name}
            ],
            "nodes": [
                {
                    "id": "node-id",
                    "name": long_node_name.clone(),
                    "group_id": "long-group",
                    "layers": ["physical"]
                }
            ],
            "ports": [],
            "links": []
        }));
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.scene = Some(Arc::new(scene.clone()));
        state.summary = Some(NetworkSummary::from_scene(&scene));
        let group_ids = vec!["long-group".to_owned()];

        for width in [214.0_f32, 304.0] {
            let source_button = selected_source_button(
                FocusTarget::Node("node-id".to_owned()),
                long_node_name.clone(),
            );
            let source_node = assert_panel_element_fits(source_button, width);
            assert!(source_node.size().height > 24.0);

            let group_children = group_target_section(
                &state,
                &scene,
                "相关分组",
                &group_ids,
                PanelPage::IncidentGroups,
                "当前范围内没有相关分组",
            );
            let group_panel: Element<'static, Message> = Column::with_children(group_children)
                .spacing(8)
                .width(Length::Fill)
                .into();
            let group_node = assert_panel_element_fits(group_panel, width);
            assert!(group_node.size().height > 40.0);
        }
    }
}
