use std::collections::{HashMap, HashSet};

use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, space, text, Column};
use iced::{Alignment, Color, Element, Length};
use topo_core::datacom::LevelSource;
use topo_core::NodeIndex;

use crate::analysis::{
    DatacomLevelBucket, DatacomNodeBucket, DatacomRedundancyBucket, DatacomSummary,
};
use crate::icons::Icon;
use crate::ui;

use super::super::{
    selection, AppState, Message, NavigationCategory, RightTab, TemporaryReturnKind,
    WorkbenchNotice,
};
use super::{page_bounds, pager_row, WorkbenchState, NAVIGATION_PAGE_SIZE};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NavigationRow {
    pub(super) title: String,
    pub(super) meta: String,
    pub(super) members: Vec<NodeIndex>,
    pub(super) warning: bool,
}

#[derive(Default)]
pub(super) struct NavigationState {
    category: NavigationCategory,
    has_semantics: bool,
    has_domains: bool,
    levels: Vec<NavigationRow>,
    roles: Vec<NavigationRow>,
    devices: Vec<NavigationRow>,
    redundancy: Vec<NavigationRow>,
    domains: Vec<NavigationRow>,
}

impl NavigationState {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn rebuild(&mut self, datacom: &DatacomSummary) {
        let has_other_semantics = !datacom.levels.is_empty()
            || !datacom.roles.is_empty()
            || !datacom.device_types.is_empty()
            || !datacom.redundancy_groups.is_empty();
        self.has_domains = !datacom.domains.is_empty();
        self.has_semantics = has_other_semantics || self.has_domains;
        if !self.has_semantics {
            self.levels.clear();
            self.roles.clear();
            self.devices.clear();
            self.redundancy.clear();
            self.domains.clear();
            if self.category == NavigationCategory::Domains {
                self.category = NavigationCategory::Levels;
            }
            return;
        }
        self.levels = build_level_rows(datacom);
        self.roles = build_node_bucket_rows(&datacom.roles, "角色");
        self.devices = build_node_bucket_rows(&datacom.device_types, "设备类型");
        self.redundancy = build_redundancy_rows(&datacom.redundancy_groups);
        self.domains = build_node_bucket_rows(&datacom.domains, "网络域");
        if !self.has_domains && self.category == NavigationCategory::Domains {
            self.category = NavigationCategory::Levels;
        } else if self.category == NavigationCategory::Levels
            && !has_other_semantics
            && self.has_domains
        {
            self.category = NavigationCategory::Domains;
        }
    }

    fn rows(&self) -> &[NavigationRow] {
        match self.category {
            NavigationCategory::Levels => &self.levels,
            NavigationCategory::Roles => &self.roles,
            NavigationCategory::Devices => &self.devices,
            NavigationCategory::Redundancy => &self.redundancy,
            NavigationCategory::Domains => &self.domains,
        }
    }

    fn row(&self, index: usize) -> Option<&NavigationRow> {
        self.rows().get(index)
    }
}

impl WorkbenchState {
    pub(crate) fn navigation_has_semantics(&self) -> bool {
        self.navigation.has_semantics
    }

    pub(crate) fn navigation_has_domains(&self) -> bool {
        self.navigation.has_domains
    }

    pub(crate) fn navigation_category(&self) -> NavigationCategory {
        self.navigation.category
    }

    pub(crate) fn set_navigation_category(&mut self, category: NavigationCategory) {
        self.navigation.category = category;
    }

    pub(crate) fn navigation_row_count(&self) -> usize {
        self.navigation.rows().len()
    }

    fn navigation_row(&self, index: usize) -> Option<&NavigationRow> {
        self.navigation.row(index)
    }
}

impl AppState {
    pub(crate) fn select_navigation_bucket(&mut self, row_index: usize) {
        let Some(row) = self.workbench.navigation_row(row_index).cloned() else {
            return;
        };
        let Some(scene) = self.scene.clone() else {
            return;
        };
        let snapshot = scene.snapshot();
        let mut seen_ids = HashSet::with_capacity(row.members.len());
        let mut member_ids = Vec::with_capacity(row.members.len());
        let mut hidden_in_current_layers = false;
        for index in &row.members {
            let Some(node) = snapshot.nodes.get(*index as usize) else {
                continue;
            };
            if !seen_ids.insert(node.id.clone()) {
                continue;
            }
            hidden_in_current_layers |= node.layers.bits() & self.layers.bits() == 0;
            member_ids.push(node.id.clone());
        }
        if member_ids.is_empty() {
            self.notice = Some(WorkbenchNotice {
                text: "该导航项暂无可选网元".to_owned(),
                tone: super::super::NoticeTone::Neutral,
            });
            return;
        }

        let previous = self.capture_reveal_return(TemporaryReturnKind::Navigation);
        self.clear_incident_hop_returns();
        self.push_temporary_return(previous);
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        if hidden_in_current_layers {
            self.view_mode = super::super::ViewMode::Comprehensive;
            self.layers = self.view_mode.layer_mask();
            self.link_plane = None;
            self.tile_pool.cancel_all();
            self.hover = crate::canvas::Hover::None;
            if self.incident.is_some() {
                self.recompute_incident();
            }
        }

        self.replace_selection(selection::selection_from_node_ids(member_ids.clone()));
        self.right_tab = RightTab::Details;
        let fitted = self.fit_selection();
        if !fitted {
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
        let mode_note = if hidden_in_current_layers {
            "并临时切回综合视图"
        } else {
            ""
        };
        self.notice = Some(WorkbenchNotice {
            text: format!(
                "已选择 {} 的 {} 台网元{mode_note} · Esc 返回网元导航",
                row.title,
                member_ids.len()
            ),
            tone: super::super::NoticeTone::Success,
        });
    }
}

pub(super) fn section(state: &AppState) -> Option<Element<'static, Message>> {
    if !state.workbench.navigation_has_semantics() {
        return None;
    }
    let category = state.workbench.navigation_category();
    let page_key = category.page();
    let row_count = state.workbench.navigation_row_count();
    let (start, end, page, pages) = page_bounds(state, page_key, row_count, NAVIGATION_PAGE_SIZE);
    let segments = NavigationCategory::ALL
        .into_iter()
        .filter(|category| {
            *category != NavigationCategory::Domains || state.workbench.navigation_has_domains()
        })
        .map(|candidate| {
            let active = candidate == category;
            button(
                container(
                    text(candidate.label())
                        .size(12)
                        .font(if active {
                            ui::medium_font()
                        } else {
                            ui::ui_font()
                        })
                        .color(if active {
                            Color::WHITE
                        } else {
                            ui::TEXT_SECONDARY
                        }),
                )
                .width(Length::Fill)
                .align_x(Alignment::Center),
            )
            .on_press(Message::SelectNavigationCategory(candidate))
            .style(ui::segment_style(active))
            .padding([4, 3])
            .width(Length::Fill)
            .into()
        })
        .collect::<Vec<Element<'static, Message>>>();

    let mut body = vec![
        row![
            ui::icon(Icon::Compass, 14.0, ui::PRIMARY),
            text("网元导航")
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT),
            space::horizontal(),
            text(format!("{} 项", row_count))
                .size(12)
                .color(ui::TEXT_SECONDARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        row![text("点击定位整组网元").size(12).color(ui::TEXT_SECONDARY)].into(),
        row![themed_row_segments(segments)].into(),
    ];
    if row_count == 0 {
        body.push(
            text("此分类暂时没有可导航网元")
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .into(),
        );
        return Some(
            Column::with_children(body)
                .spacing(6)
                .width(Length::Fill)
                .into(),
        );
    }

    let rows = (start..end)
        .filter_map(|index| {
            let item = state.workbench.navigation_row(index)?;
            let meta_color = if item.warning {
                ui::DANGER
            } else {
                ui::TEXT_SECONDARY
            };
            let details: Element<'static, Message> = Column::with_children(vec![
                text(item.title.clone())
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
                text(item.meta.clone())
                    .size(11)
                    .color(meta_color)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(1)
            .width(Length::Fill)
            .into();
            Some(
                button(
                    row![
                        ui::icon(
                            if item.warning {
                                Icon::AlertTriangle
                            } else {
                                Icon::LocateFixed
                            },
                            13.0,
                            if item.warning {
                                ui::DANGER
                            } else {
                                ui::TEXT_SECONDARY
                            }
                        ),
                        details,
                        text(format!("{} 台", item.members.len()))
                            .size(12)
                            .font(ui::medium_font())
                            .color(if item.warning {
                                ui::DANGER
                            } else {
                                ui::TEXT_SECONDARY
                            }),
                        ui::icon(Icon::ChevronRight, 12.0, ui::TEXT_SECONDARY),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SelectNavigationBucket(index))
                .style(ui::list_button_style(false))
                .padding([5, 6])
                .width(Length::Fill)
                .into(),
            )
        })
        .collect::<Vec<Element<'static, Message>>>();
    body.push(Column::with_children(rows).spacing(2).into());
    if let Some(pager) = pager_row(
        state,
        page_key,
        row_count,
        page,
        pages,
        NAVIGATION_PAGE_SIZE,
    ) {
        body.push(pager);
    }
    Some(
        Column::with_children(body)
            .spacing(6)
            .width(Length::Fill)
            .into(),
    )
}

fn themed_row_segments(segments: Vec<Element<'static, Message>>) -> Element<'static, Message> {
    container(
        iced::widget::Row::with_children(segments)
            .spacing(3)
            .width(Length::Fill),
    )
    .padding(2)
    .width(Length::Fill)
    .style(|_| ui::segmented_group_style())
    .into()
}

pub(super) fn return_action(state: &AppState) -> Option<Element<'static, Message>> {
    let kind = state.temporary_return_kind()?;
    if kind == TemporaryReturnKind::Locate
        || (kind != TemporaryReturnKind::AggregateDrill && state.selection.is_none())
    {
        return None;
    }
    let (label, hint) = match kind {
        TemporaryReturnKind::AggregateDrill => ("返回聚合详情", "Esc · 恢复镜头"),
        TemporaryReturnKind::IncidentHop => ("返回事故依据", "Esc · 恢复事故页"),
        TemporaryReturnKind::Navigation => ("返回网元导航", "Esc · 恢复镜头"),
        TemporaryReturnKind::Locate => return None,
    };
    Some(
        button(
            row![
                ui::icon(Icon::ArrowUp, 13.0, ui::PRIMARY),
                text(label)
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::PRIMARY),
                space::horizontal(),
                text(hint).size(11).color(ui::TEXT_SECONDARY),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ReturnFromLocate)
        .style(ui::secondary_toolbar_button_style)
        .padding([6, 8])
        .width(Length::Fill)
        .into(),
    )
}

struct MergedLevel {
    order: u64,
    names: Vec<String>,
    sources: Vec<String>,
    members: Vec<NodeIndex>,
    seen: HashSet<NodeIndex>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum LevelMergeKey {
    Id(String),
    SourceOrder { source: LevelSource, order: u64 },
}

fn build_level_rows(datacom: &DatacomSummary) -> Vec<NavigationRow> {
    let mut merged = Vec::<MergedLevel>::new();
    let mut by_key = HashMap::<LevelMergeKey, usize>::new();
    for bucket in &datacom.levels {
        let key = bucket
            .level_id
            .as_deref()
            .map(str::trim)
            .filter(|level_id| !level_id.is_empty())
            .map_or(
                LevelMergeKey::SourceOrder {
                    source: bucket.source,
                    order: bucket.order,
                },
                |level_id| LevelMergeKey::Id(level_id.to_owned()),
            );
        let index = match by_key.get(&key).copied() {
            Some(index) => index,
            None => {
                let index = merged.len();
                merged.push(MergedLevel {
                    order: bucket.order,
                    names: Vec::new(),
                    sources: Vec::new(),
                    members: Vec::new(),
                    seen: HashSet::new(),
                });
                by_key.insert(key, index);
                index
            }
        };
        merge_level_bucket(&mut merged[index], bucket);
    }
    merged.sort_by_key(|level| level.order);
    let mut rows = merged
        .into_iter()
        .filter_map(|level| {
            (!level.members.is_empty()).then(|| {
                let title = if level.names.is_empty() {
                    format!("层级 {}", level.order)
                } else {
                    level.names.join(" / ")
                };
                let meta = if level.sources.is_empty() {
                    "来源未声明".to_owned()
                } else {
                    level.sources.join(" / ")
                };
                NavigationRow {
                    title,
                    meta,
                    members: level.members,
                    warning: false,
                }
            })
        })
        .collect::<Vec<_>>();
    let unplaced = dedup_members(&datacom.unplaced_nodes);
    if !unplaced.is_empty() {
        rows.push(NavigationRow {
            title: "未分层".to_owned(),
            meta: "未识别层级".to_owned(),
            members: unplaced,
            warning: false,
        });
    }
    rows
}

fn merge_level_bucket(level: &mut MergedLevel, bucket: &DatacomLevelBucket) {
    level.order = level.order.min(bucket.order);
    let name = bucket.name.trim();
    if !name.is_empty() && !level.names.iter().any(|existing| existing == name) {
        level.names.push(name.to_owned());
    }
    let source = if bucket.source_label.trim().is_empty() {
        bucket.source.label().to_owned()
    } else {
        bucket.source_label.clone()
    };
    if !level.sources.iter().any(|existing| existing == &source) {
        level.sources.push(source);
    }
    for &node in &bucket.nodes {
        if level.seen.insert(node) {
            level.members.push(node);
        }
    }
}

fn build_node_bucket_rows(buckets: &[DatacomNodeBucket], kind: &'static str) -> Vec<NavigationRow> {
    buckets
        .iter()
        .filter_map(|bucket| {
            let members = dedup_members(&bucket.nodes);
            if members.is_empty() {
                return None;
            }
            let title = if bucket.label.trim().is_empty() {
                if bucket.key.trim().is_empty() {
                    format!("未命名{kind}")
                } else {
                    bucket.key.clone()
                }
            } else {
                bucket.label.clone()
            };
            Some(NavigationRow {
                title,
                meta: kind.to_owned(),
                members,
                warning: false,
            })
        })
        .collect()
}

fn build_redundancy_rows(buckets: &[DatacomRedundancyBucket]) -> Vec<NavigationRow> {
    buckets
        .iter()
        .filter_map(|bucket| {
            let members = dedup_members(&bucket.nodes);
            if members.is_empty() {
                return None;
            }
            let scope = bucket
                .scope
                .as_deref()
                .map(str::trim)
                .filter(|scope| !scope.is_empty())
                .unwrap_or("未声明");
            let mode = bucket
                .mode_label
                .as_deref()
                .map(str::trim)
                .filter(|mode| !mode.is_empty())
                .or_else(|| {
                    bucket
                        .mode
                        .as_deref()
                        .map(str::trim)
                        .filter(|mode| !mode.is_empty())
                })
                .unwrap_or("未声明");
            let context = format!("scope {scope} · 模式 {mode}");
            Some(NavigationRow {
                title: if bucket.group_id.trim().is_empty() {
                    "未命名双机组".to_owned()
                } else {
                    bucket.group_id.clone()
                },
                meta: if bucket.ambiguous {
                    format!("待核 · {context}")
                } else {
                    context
                },
                members,
                warning: bucket.ambiguous,
            })
        })
        .collect()
}

fn dedup_members(nodes: &[NodeIndex]) -> Vec<NodeIndex> {
    let mut seen = HashSet::with_capacity(nodes.len());
    nodes
        .iter()
        .copied()
        .filter(|node| seen.insert(*node))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{NavigationState, NAVIGATION_PAGE_SIZE};
    use crate::analysis::{
        DatacomLevelBucket, DatacomNodeBucket, DatacomRedundancyBucket, DatacomSummary,
        FocusTarget, NetworkSummary, ViewMode,
    };
    use crate::app::selection::{selection_bounds, selection_node_ids};
    use crate::app::{
        boot, update, AppState, DrawerSide, Message, NavigationCategory, PanelPage, RightTab,
        SceneOrigin, TemporaryReturnKind,
    };
    use crate::canvas::Selection;
    use crate::cli::CliOptions;
    use crate::pipeline::{load_builtin, BuiltinNetwork};
    use crate::ui;
    use iced::advanced::{layout, widget::tree};
    use iced::{Element, Rectangle, Size};
    use std::collections::HashSet;
    use topo_core::{datacom::LevelSource, NodeIndex};
    use topo_render::{Camera, LogicalSize};

    fn state_for(entry: BuiltinNetwork) -> AppState {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.canvas_logical_size = Some(Size::new(800.0, 600.0));
        state.content_logical_size = Size::new(1_440.0, 900.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(
            load_builtin(entry).expect("builtin fixture should load"),
            Some(SceneOrigin::Builtin(entry)),
        );
        state.loading = false;
        state.load_cancel = None;
        state.tile_pool.cancel_all();
        state
    }

    fn selected_ids(state: &AppState) -> HashSet<String> {
        selection_node_ids(&state.selection)
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn segment_row_bounds(
        mut element: Element<'static, Message>,
        size: Size,
        expected_segments: usize,
        expected_row_width: f32,
    ) -> Vec<Rectangle> {
        let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&element);
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        fn find(
            layout: layout::Layout<'_>,
            expected_segments: usize,
            expected_row_width: f32,
        ) -> Option<Vec<Rectangle>> {
            let children = layout.children().collect::<Vec<_>>();
            let bounds = layout.bounds();
            if children.len() == expected_segments
                && (bounds.width - expected_row_width).abs() < 0.5
            {
                return Some(children.iter().map(|child| child.bounds()).collect());
            }
            for child in children {
                if let Some(found) = find(child, expected_segments, expected_row_width) {
                    return Some(found);
                }
            }
            None
        }
        find(
            layout::Layout::new(&node),
            expected_segments,
            expected_row_width,
        )
        .expect("navigation segment row should be present")
    }

    fn assert_single_line_segments(segments: &[Rectangle]) {
        let first_height = segments[0].height;
        assert!(
            first_height <= 30.0,
            "navigation segments wrapped: {segments:?}"
        );
        assert!(segments
            .iter()
            .all(|segment| (segment.height - first_height).abs() < 0.5));
    }

    #[test]
    fn navigation_indexes_merge_levels_deduplicate_members_and_preserve_order() {
        let datacom = DatacomSummary {
            has_data: true,
            levels: vec![
                DatacomLevelBucket {
                    order: 2,
                    name: "核心".to_owned(),
                    level_id: Some("same".to_owned()),
                    source: LevelSource::Explicit,
                    source_label: "显式层级".to_owned(),
                    count: 3,
                    nodes: vec![0, 1, 1],
                },
                DatacomLevelBucket {
                    order: 1,
                    name: "接入".to_owned(),
                    level_id: Some("access".to_owned()),
                    source: LevelSource::TopologyRole,
                    source_label: "拓扑角色".to_owned(),
                    count: 1,
                    nodes: vec![2],
                },
                DatacomLevelBucket {
                    order: 2,
                    name: "核心".to_owned(),
                    level_id: Some("same".to_owned()),
                    source: LevelSource::SolutionRole,
                    source_label: "方案角色".to_owned(),
                    count: 2,
                    nodes: vec![1, 3, 3],
                },
            ],
            unplaced_nodes: vec![4, 4],
            roles: vec![DatacomNodeBucket {
                key: "edge".to_owned(),
                label: "边缘".to_owned(),
                count: 3,
                nodes: vec![0, 0, 1],
            }],
            device_types: vec![DatacomNodeBucket {
                key: "router".to_owned(),
                label: "路由器".to_owned(),
                count: 2,
                nodes: vec![2, 1, 2],
            }],
            redundancy_groups: vec![DatacomRedundancyBucket {
                group_id: "pair-a".to_owned(),
                scope: Some("dc-a".to_owned()),
                mode: Some("active_active".to_owned()),
                mode_label: Some("双活".to_owned()),
                ambiguous: true,
                count: 4,
                nodes: vec![0, 2, 2, 3],
            }],
            ..DatacomSummary::default()
        };
        let mut navigation = NavigationState::default();
        navigation.rebuild(&datacom);

        navigation.category = NavigationCategory::Levels;
        assert_eq!(
            navigation
                .rows()
                .iter()
                .map(|row| row.title.as_str())
                .collect::<Vec<_>>(),
            vec!["接入", "核心", "未分层"]
        );
        let merged = &navigation.rows()[1];
        assert_eq!(merged.members, vec![0, 1, 3]);
        assert!(merged.meta.contains("显式层级"));
        assert!(merged.meta.contains("方案角色"));
        assert_eq!(navigation.rows()[2].members, vec![4]);

        navigation.category = NavigationCategory::Roles;
        assert_eq!(navigation.rows()[0].members, vec![0, 1]);
        navigation.category = NavigationCategory::Devices;
        assert_eq!(navigation.rows()[0].members, vec![2, 1]);
        navigation.category = NavigationCategory::Redundancy;
        let pair = &navigation.rows()[0];
        assert_eq!(pair.members, vec![0, 2, 3]);
        assert!(pair.meta.contains("待核"));
        assert!(pair.meta.contains("scope dc-a"));
        assert!(pair.meta.contains("模式 双活"));
    }

    #[test]
    fn navigation_surfaces_fixture_redundancy_and_distinguishes_ce_role_from_ce_switch() {
        let branch = load_builtin(BuiltinNetwork::BranchHa).unwrap();
        let summary = NetworkSummary::from_scene(&branch.scene);
        let mut navigation = NavigationState::default();
        navigation.rebuild(&summary.datacom);
        navigation.category = NavigationCategory::Redundancy;
        let bucket = &navigation.rows()[0];
        assert_eq!(bucket.title, "hrp-branch-fw");
        assert_eq!(
            bucket
                .members
                .iter()
                .map(|index| branch.scene.snapshot().nodes[*index as usize].id.as_str())
                .collect::<HashSet<_>>(),
            HashSet::from(["n03", "n07"])
        );
        assert!(bucket.meta.contains("scope branch-gateway"));
        assert!(bucket.meta.contains("模式 主备"));

        let evpn = load_builtin(BuiltinNetwork::EvpnFabric).unwrap();
        let evpn_summary = NetworkSummary::from_scene(&evpn.scene);
        let mut evpn_navigation = NavigationState::default();
        evpn_navigation.rebuild(&evpn_summary.datacom);
        evpn_navigation.category = NavigationCategory::Levels;
        assert_eq!(
            evpn_navigation
                .rows()
                .iter()
                .map(|row| row.title.as_str())
                .collect::<Vec<_>>(),
            vec!["Spine", "Leaf / 边界 Leaf", "服务器"]
        );
        let leaf_layer = &evpn_navigation.rows()[1];
        assert_eq!(leaf_layer.meta, "方案角色");
        assert_eq!(
            leaf_layer
                .members
                .iter()
                .map(|index| evpn.scene.snapshot().nodes[*index as usize].id.as_str())
                .collect::<HashSet<_>>(),
            HashSet::from(["e01", "e04", "e05", "e06"])
        );
        evpn_navigation.category = NavigationCategory::Roles;
        assert!(evpn_navigation.rows().iter().any(|row| row.title == "Leaf"));
        assert!(evpn_navigation
            .rows()
            .iter()
            .any(|row| row.title == "边界 Leaf"));
        evpn_navigation.category = NavigationCategory::Redundancy;
        let mlag = &evpn_navigation.rows()[0];
        assert_eq!(
            mlag.members
                .iter()
                .map(|index| evpn.scene.snapshot().nodes[*index as usize].id.as_str())
                .collect::<HashSet<_>>(),
            HashSet::from(["e05", "e06"])
        );
        assert!(mlag.meta.contains("scope server-leaf"));
        assert!(mlag.meta.contains("模式 双活"));
        evpn_navigation.category = NavigationCategory::Devices;
        assert!(evpn_navigation
            .rows()
            .iter()
            .any(|row| row.title == "CE 数据中心交换机"));

        let provider = load_builtin(BuiltinNetwork::ProviderWan).unwrap();
        let provider_summary = NetworkSummary::from_scene(&provider.scene);
        let mut provider_navigation = NavigationState::default();
        provider_navigation.rebuild(&provider_summary.datacom);
        provider_navigation.category = NavigationCategory::Roles;
        let ce = provider_navigation
            .rows()
            .iter()
            .find(|row| row.title == "CE")
            .expect("provider WAN exposes customer-edge role");
        assert_eq!(ce.meta, "角色");
        assert_eq!(ce.members.len(), 2);

        provider_navigation.category = NavigationCategory::Domains;
        let domains = provider_navigation.rows();
        assert_eq!(domains.len(), 2);
        let core = domains
            .iter()
            .find(|row| row.title == "核心网")
            .expect("provider WAN core network domain");
        let access = domains
            .iter()
            .find(|row| row.title == "接入网")
            .expect("provider WAN access network domain");
        assert_eq!((core.meta.as_str(), core.members.len()), ("网络域", 4));
        assert_eq!((access.meta.as_str(), access.members.len()), ("网络域", 2));
    }

    #[test]
    fn navigation_layer_merge_keeps_distinct_sources_and_explicit_ids_separate() {
        let datacom = DatacomSummary {
            has_data: true,
            levels: vec![
                DatacomLevelBucket {
                    order: 2,
                    name: "方案层".to_owned(),
                    level_id: None,
                    source: LevelSource::SolutionRole,
                    source_label: "方案角色".to_owned(),
                    count: 1,
                    nodes: vec![0],
                },
                DatacomLevelBucket {
                    order: 2,
                    name: "拓扑层".to_owned(),
                    level_id: None,
                    source: LevelSource::TopologyRole,
                    source_label: "拓扑角色".to_owned(),
                    count: 1,
                    nodes: vec![1],
                },
                DatacomLevelBucket {
                    order: 2,
                    name: "显式甲".to_owned(),
                    level_id: Some("alpha".to_owned()),
                    source: LevelSource::Explicit,
                    source_label: "显式层级".to_owned(),
                    count: 1,
                    nodes: vec![2],
                },
                DatacomLevelBucket {
                    order: 2,
                    name: "显式乙".to_owned(),
                    level_id: Some("beta".to_owned()),
                    source: LevelSource::Explicit,
                    source_label: "显式层级".to_owned(),
                    count: 1,
                    nodes: vec![3],
                },
            ],
            ..DatacomSummary::default()
        };
        let mut navigation = NavigationState::default();
        navigation.rebuild(&datacom);
        navigation.category = NavigationCategory::Levels;
        assert_eq!(
            navigation
                .rows()
                .iter()
                .map(|row| row.title.as_str())
                .collect::<Vec<_>>(),
            vec!["方案层", "拓扑层", "显式甲", "显式乙"]
        );
        assert!(navigation.rows().iter().all(|row| row.members.len() == 1));
    }

    #[test]
    fn navigation_selection_opens_details_fits_and_returns_through_update() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        assert!(state.workbench.navigation_has_semantics());
        assert_eq!(NAVIGATION_PAGE_SIZE, 5);
        state
            .workbench
            .set_navigation_category(NavigationCategory::Redundancy);
        state
            .workbench
            .set_page(NavigationCategory::Redundancy.page(), 0);
        state.right_tab = RightTab::Relations;
        let before_camera = state.camera.unwrap();
        let before_positions = state.scene.as_ref().unwrap().positions().to_vec();

        let _ = update(&mut state, Message::SelectNavigationBucket(0));

        assert_eq!(
            state.selection,
            Selection::Nodes {
                ids: ["n07".to_owned(), "n03".to_owned()].into()
            }
        );
        assert_eq!(
            selected_ids(&state),
            HashSet::from(["n03".into(), "n07".into()])
        );
        assert_eq!(state.right_tab, RightTab::Details);
        assert_eq!(state.scene.as_ref().unwrap().positions(), before_positions);
        assert!(!state.modified);
        assert!(!state.geometry_history.can_undo());
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Navigation)
        );
        let expected_camera = Camera::fit_all(
            selection_bounds(state.scene.as_ref().unwrap(), &state.selection).unwrap(),
            LogicalSize::new(800.0, 600.0),
            72.0,
        )
        .unwrap();
        assert_eq!(state.camera, Some(expected_camera));

        let _ = update(&mut state, Message::ReturnFromLocate);
        assert_eq!(state.selection, Selection::None);
        assert_eq!(state.camera, Some(before_camera));
        assert_eq!(state.right_tab, RightTab::Relations);
        assert_eq!(
            state.workbench.navigation_category(),
            NavigationCategory::Redundancy
        );

        state
            .workbench
            .set_navigation_category(NavigationCategory::Roles);
        let roles = state.summary.as_ref().unwrap().datacom.roles.as_slice();
        let single_index = roles
            .iter()
            .position(|bucket| bucket.label == "AC")
            .expect("single-node access controller role");
        let _ = update(&mut state, Message::SelectNavigationBucket(single_index));
        assert!(matches!(state.selection, Selection::Node { .. }));
        assert_eq!(selected_ids(&state), HashSet::from(["n05".to_owned()]));
    }

    #[test]
    fn navigation_preserves_category_page_and_esc_restores_hidden_layers_and_camera() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state
            .workbench
            .set_navigation_category(NavigationCategory::Roles);
        state.workbench.set_page(PanelPage::NavigationRoles, 1);
        state.right_panel_open = false;
        let before_camera = state.camera.unwrap();
        let _ = update(&mut state, Message::SelectNavigationBucket(5));
        state.right_panel_open = true;
        let _ = update(&mut state, Message::ReturnFromLocate);
        assert_eq!(state.selection, Selection::None);
        assert_eq!(state.camera, Some(before_camera));
        assert!(!state.right_panel_open);
        assert_eq!(
            state.workbench.navigation_category(),
            NavigationCategory::Roles
        );
        assert_eq!(state.workbench.page(PanelPage::NavigationRoles), 1);

        state.set_link_plane(Some("control".to_owned()));
        state.set_view(ViewMode::L3);
        state.right_panel_open = false;
        let layers_before = state.layers;
        let plane_before = state.link_plane.clone();
        assert_eq!(plane_before.as_deref(), Some("control"));
        let camera_before = state.camera.unwrap();
        let access_index = (0..state.workbench.navigation_row_count())
            .find(|index| {
                state
                    .workbench
                    .navigation_row(*index)
                    .is_some_and(|row| row.title == "接入")
            })
            .expect("access role row");
        let _ = update(&mut state, Message::SelectNavigationBucket(access_index));
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert_eq!(state.link_plane, None);
        assert_eq!(selected_ids(&state), HashSet::from(["n06".to_owned()]));
        assert_ne!(state.camera, Some(camera_before));
        state.right_panel_open = true;

        let _ = state.handle_escape();
        assert_eq!(state.selection, Selection::None);
        assert_eq!(state.view_mode, ViewMode::L3);
        assert_eq!(state.layers, layers_before);
        assert_eq!(state.link_plane, plane_before);
        assert_eq!(state.camera, Some(camera_before));
        assert!(!state.right_panel_open);
    }

    #[test]
    fn navigation_hides_without_semantics_and_resets_with_a_new_package() {
        let legacy = state_for(BuiltinNetwork::Sample);
        assert!(!legacy.workbench.navigation_has_semantics());

        let mut state = state_for(BuiltinNetwork::BranchHa);
        state
            .workbench
            .set_navigation_category(NavigationCategory::Roles);
        state.workbench.set_page(PanelPage::NavigationRoles, 1);
        state.workbench.set_page(PanelPage::RelationDirect, 2);
        state.workbench.set_page(PanelPage::IncidentLinks, 1);
        state.workbench.move_plane_page(1, 7);
        state.accept_normal_loaded(
            load_builtin(BuiltinNetwork::ProviderWan).unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::ProviderWan)),
        );
        assert_eq!(
            state.workbench.navigation_category(),
            NavigationCategory::Levels
        );
        assert_eq!(state.workbench.page(PanelPage::NavigationRoles), 0);
        assert_eq!(state.workbench.page(PanelPage::RelationDirect), 0);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 0);
        assert_eq!(state.workbench.plane_page(7), 0);
        assert!(state.temporary_returns.is_empty());
        assert!(state.workbench.navigation_has_semantics());
    }

    #[test]
    fn navigation_clears_an_outstanding_incident_hop_return() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state
            .workbench
            .set_navigation_category(NavigationCategory::Roles);
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("n01".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("n03".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::LocateIncidentLink("br-l3-ar1-fw1".to_owned()),
        );
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::IncidentHop)
        );

        let _ = update(&mut state, Message::SelectNavigationBucket(5));
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Navigation)
        );
        let _ = update(&mut state, Message::ReturnFromLocate);
        assert!(state.temporary_returns.is_empty());
        assert_eq!(state.right_tab, RightTab::Details);
    }

    #[test]
    fn domain_navigation_defaults_and_fifth_segment_fits_regular_and_narrow_drawers() {
        let datacom = DatacomSummary {
            has_data: true,
            domains: vec![DatacomNodeBucket {
                key: "quantum".to_owned(),
                label: "量子域".to_owned(),
                count: 1,
                nodes: vec![0],
            }],
            ..DatacomSummary::default()
        };
        let mut navigation = NavigationState::default();
        navigation.rebuild(&datacom);
        assert!(navigation.has_semantics);
        assert!(navigation.has_domains);
        assert_eq!(navigation.category, NavigationCategory::Domains);
        assert_eq!(navigation.row(0).unwrap().title, "量子域");

        let mut state = state_for(BuiltinNetwork::ProviderWan);
        state.workbench.navigation = navigation;
        let section = super::section(&state).expect("domain-only navigation should be visible");
        let segments = segment_row_bounds(section, Size::new(284.0, 600.0), 5, 280.0);
        assert_single_line_segments(&segments);

        state.content_logical_size = Size::new(720.0, 480.0);
        state.workbench.drawer = Some(DrawerSide::Right);
        let drawer = super::super::right_panel(&state, true);
        let drawer_segments = segment_row_bounds(drawer, Size::new(304.0, 400.0), 5, 280.0);
        assert_single_line_segments(&drawer_segments);

        let mut without_domains = state_for(BuiltinNetwork::BranchHa);
        without_domains
            .summary
            .as_mut()
            .unwrap()
            .datacom
            .domains
            .clear();
        without_domains
            .workbench
            .rebuild_navigation(without_domains.summary.as_ref().unwrap());
        assert!(!without_domains.workbench.navigation_has_domains());
        let section = super::section(&without_domains).expect("role navigation remains visible");
        let segments = segment_row_bounds(section, Size::new(284.0, 600.0), 4, 280.0);
        assert_single_line_segments(&segments);
    }

    #[test]
    fn domain_navigation_locates_every_member_and_preserves_page_and_camera() {
        let mut state = state_for(BuiltinNetwork::ProviderWan);
        state
            .workbench
            .set_navigation_category(NavigationCategory::Domains);
        let core_index = (0..state.workbench.navigation_row_count())
            .find(|index| {
                state
                    .workbench
                    .navigation_row(*index)
                    .is_some_and(|row| row.title == "核心网")
            })
            .expect("provider WAN core network row");
        let _ = update(&mut state, Message::SelectNavigationBucket(core_index));
        assert_eq!(
            selected_ids(&state),
            HashSet::from([
                "w01".to_owned(),
                "w02".to_owned(),
                "w05".to_owned(),
                "w06".to_owned(),
            ])
        );
        assert_eq!(
            state.camera,
            Some(
                Camera::fit_all(
                    selection_bounds(state.scene.as_ref().unwrap(), &state.selection).unwrap(),
                    LogicalSize::new(800.0, 600.0),
                    72.0,
                )
                .unwrap()
            )
        );
        let _ = update(&mut state, Message::ReturnFromLocate);
        assert_eq!(state.selection, Selection::None);
        assert_eq!(
            state.workbench.navigation_category(),
            NavigationCategory::Domains
        );

        let mut paged = state_for(BuiltinNetwork::ProviderWan);
        let summary = paged.summary.as_mut().unwrap();
        summary.datacom.domains = (0..6)
            .map(|index| DatacomNodeBucket {
                key: format!("domain-{index}"),
                label: format!("域 {index}"),
                count: 1,
                nodes: vec![index as NodeIndex],
            })
            .collect();
        paged.workbench.rebuild_navigation(summary);
        paged
            .workbench
            .set_navigation_category(NavigationCategory::Domains);
        paged.workbench.set_page(PanelPage::NavigationDomains, 1);
        let before_camera = paged.camera.unwrap();
        let target_id = paged.scene.as_ref().unwrap().snapshot().nodes[5].id.clone();

        let _ = update(
            &mut paged,
            Message::SelectNavigationBucket(NAVIGATION_PAGE_SIZE),
        );

        assert_eq!(selected_ids(&paged), HashSet::from([target_id]));
        assert_ne!(paged.camera, Some(before_camera));
        let _ = update(&mut paged, Message::ReturnFromLocate);
        assert_eq!(paged.camera, Some(before_camera));
        assert_eq!(paged.workbench.page(PanelPage::NavigationDomains), 1);
        assert_eq!(
            paged.workbench.navigation_category(),
            NavigationCategory::Domains
        );
    }

    #[test]
    fn domain_navigation_restores_filters_and_selection_over_two_escapes() {
        let mut state = state_for(BuiltinNetwork::BranchHa);
        state
            .workbench
            .set_navigation_category(NavigationCategory::Domains);
        state.workbench.set_page(PanelPage::NavigationDomains, 0);
        state.selection = Selection::Node {
            id: "n01".to_owned(),
        };
        state.right_tab = RightTab::Relations;
        state.right_panel_open = false;
        state.workbench.drawer = Some(DrawerSide::Right);
        state.set_view(ViewMode::L3);
        state.set_link_plane(Some("control".to_owned()));
        let saved_layers = state.layers;
        let saved_camera = state.camera.unwrap();
        let access_index = (0..state.workbench.navigation_row_count())
            .find(|index| {
                state
                    .workbench
                    .navigation_row(*index)
                    .is_some_and(|row| row.title == "接入网")
            })
            .expect("branch HA access network domain");

        let _ = update(&mut state, Message::SelectNavigationBucket(access_index));
        assert_eq!(selected_ids(&state), HashSet::from(["n06".to_owned()]));
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert_eq!(state.link_plane, None);
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Navigation)
        );

        let _ = state.handle_escape();
        assert_eq!(
            state.selection,
            Selection::Node {
                id: "n01".to_owned()
            }
        );
        assert_eq!(state.view_mode, ViewMode::L3);
        assert_eq!(state.layers, saved_layers);
        assert_eq!(state.link_plane.as_deref(), Some("control"));
        assert_eq!(state.camera, Some(saved_camera));
        assert_eq!(state.right_tab, RightTab::Relations);
        assert!(!state.right_panel_open);
        assert_eq!(state.workbench.drawer, Some(DrawerSide::Right));
        assert_eq!(
            state.workbench.navigation_category(),
            NavigationCategory::Domains
        );
        assert_eq!(state.workbench.page(PanelPage::NavigationDomains), 0);

        let _ = state.handle_escape();
        assert_eq!(state.selection, Selection::None);
        assert!(state.temporary_returns.is_empty());
        assert_eq!(state.view_mode, ViewMode::L3);
        assert_eq!(state.layers, saved_layers);
        assert_eq!(state.link_plane.as_deref(), Some("control"));
        assert_eq!(state.camera, Some(saved_camera));
        assert_eq!(state.right_tab, RightTab::Relations);
        assert_eq!(
            state.workbench.navigation_category(),
            NavigationCategory::Domains
        );
    }
}
