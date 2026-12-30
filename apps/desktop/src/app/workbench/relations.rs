use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use iced::widget::{button, container, row};
use iced::{Alignment, Element, Length};
use topo_core::{AdjacencyDirection, Layer, LayerMask, Node, NodeIndex};
use topo_render::Scene;

use super::{
    layer_label_cn, link_icon, muted_note, object_header, overview_stat, pager_row, section_line,
    view_label, AppState, Message, PanelPage,
};
#[cfg(test)]
use crate::analysis::ViewMode;
use crate::analysis::{
    FocusTarget, ParallelLinkGroup, RelationDirectory, RelationItem, RelationSection,
};
use crate::icons::Icon;
use crate::ui;

const PARALLEL_GROUP_PAGE_SIZE: usize = 4;
pub(super) const RELATION_PAGE_SIZE: usize = super::PANEL_PAGE_SIZE;

pub(super) fn is_relation_page(page: PanelPage) -> bool {
    matches!(
        page,
        PanelPage::RelationDirect
            | PanelPage::RelationUpstream
            | PanelPage::RelationDownstream
            | PanelPage::RelationSupports
            | PanelPage::RelationCarriers
            | PanelPage::RelationMembers
            | PanelPage::RelationParallelGroups
            | PanelPage::RelationParallel
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CacheKey {
    scene: usize,
    snapshot_digest: u64,
    target: FocusTarget,
    layers: LayerMask,
    link_plane: Option<String>,
}

#[derive(Default)]
pub(super) struct RelationCache {
    inner: RefCell<RelationCacheInner>,
}

#[derive(Default)]
struct RelationCacheInner {
    key: Option<CacheKey>,
    directory: Option<Rc<RelationDirectory>>,
    pages: HashMap<PanelPage, usize>,
    preserve_pages_once: bool,
    #[cfg(test)]
    builds: usize,
}

impl RelationCache {
    pub(super) fn clear(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.key = None;
        inner.directory = None;
        inner.pages.clear();
        inner.preserve_pages_once = false;
    }

    pub(super) fn page(&self, key: PanelPage) -> usize {
        self.inner.borrow().pages.get(&key).copied().unwrap_or(0)
    }

    pub(super) fn set_page(&self, key: PanelPage, page: usize) {
        let mut inner = self.inner.borrow_mut();
        inner.preserve_pages_once = false;
        inner.pages.insert(key, page);
    }

    pub(super) fn reset_pages(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.pages.clear();
        inner.preserve_pages_once = false;
    }

    pub(super) fn pages_snapshot(&self) -> HashMap<PanelPage, usize> {
        self.inner.borrow().pages.clone()
    }

    pub(super) fn restore_pages(&self, pages: HashMap<PanelPage, usize>) {
        let mut inner = self.inner.borrow_mut();
        inner.pages = pages;
        inner.key = None;
        inner.directory = None;
        inner.preserve_pages_once = true;
    }

    #[cfg(test)]
    fn ensure(&self, scene: &Scene, target: &FocusTarget, view: ViewMode) -> bool {
        let key = CacheKey {
            scene: scene as *const Scene as usize,
            snapshot_digest: scene.snapshot_digest(),
            target: target.clone(),
            layers: view.layer_mask(),
            link_plane: None,
        };
        let mut inner = self.inner.borrow_mut();
        inner.ensure(scene, key)
    }

    #[cfg(test)]
    fn builds(&self) -> usize {
        self.inner.borrow().builds
    }
}

impl RelationCacheInner {
    fn ensure(&mut self, scene: &Scene, key: CacheKey) -> bool {
        if self.key.as_ref() != Some(&key) {
            if !std::mem::take(&mut self.preserve_pages_once) {
                self.pages.clear();
            }
            let directory = RelationDirectory::for_layers(
                scene,
                &key.target,
                key.layers,
                key.link_plane.as_deref(),
            );
            #[cfg(test)]
            {
                self.builds += 1;
            }
            self.directory = (!directory.title().is_empty()).then(|| Rc::new(directory));
            self.key = Some(key);
        }
        self.directory.is_some()
    }
}

pub(super) fn panel(state: &AppState) -> Element<'static, Message> {
    let Some(scene) = state.scene.as_deref() else {
        return super::empty_details_card(Some("尚未打开拓扑"));
    };
    let target = state.selection_focus_target();
    let directory = {
        let mut cache = state.workbench.relations.inner.borrow_mut();
        if let Some(target) = target.as_ref() {
            if !cache.ensure(
                scene,
                CacheKey {
                    scene: scene as *const Scene as usize,
                    snapshot_digest: scene.snapshot_digest(),
                    target: target.clone(),
                    layers: state.layers,
                    link_plane: state.link_plane.clone(),
                },
            ) {
                return muted_note("对象已不在当前场景中");
            }
        } else {
            cache.key = None;
            cache.directory = None;
            cache.pages.clear();
        }
        cache.directory.clone()
    };

    if let Some((member_ids, key)) = member_selection(state) {
        let snapshot = scene.snapshot();
        let counts = state.selection_counts();
        let (start, end, page, pages) =
            super::page_bounds(state, key, member_ids.len(), super::PANEL_PAGE_SIZE);
        let members = member_ids[start..end]
            .iter()
            .filter_map(|id| {
                scene
                    .node_index(id)
                    .and_then(|index| snapshot.nodes.get(index as usize))
            })
            .collect::<Vec<_>>();
        let mut children = vec![
            object_header(
                if key == PanelPage::AggregateMembers {
                    Icon::Target
                } else {
                    Icon::Layers
                },
                if key == PanelPage::AggregateMembers {
                    "聚合成员"
                } else {
                    "已选网元"
                },
                format!("{} 台网元 · 隐藏 {} 台", member_ids.len(), counts.hidden),
                None,
            ),
            ui::hairline(),
        ];
        if counts.hidden > 0 {
            children.push(muted_note("隐藏成员保留在选区中，定位后可按需查看。"));
        }
        for node in &members {
            children.push(super::node_target_button(node));
        }
        children.extend(pager_row(
            state,
            key,
            member_ids.len(),
            page,
            pages,
            super::PANEL_PAGE_SIZE,
        ));
        return iced::widget::Column::with_children(children)
            .spacing(7)
            .into();
    }

    let Some(directory) = directory else {
        let physical = scene.network_index().links_for_layer(Layer::Physical).len();
        let l2 = scene.network_index().links_for_layer(Layer::L2).len();
        let l3 = scene.network_index().links_for_layer(Layer::L3).len();
        return container(
            iced::widget::Column::with_children(vec![
                ui::icon(Icon::Route, 24.0, ui::PRIMARY).into(),
                iced::widget::text("关系总览")
                    .size(15)
                    .font(ui::semibold_font())
                    .color(ui::TEXT)
                    .into(),
                iced::widget::text("选择对象后查看上下游、支撑与承载关系。")
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
                row![
                    overview_stat("物理链路", physical, "条", ui::TEXT_SECONDARY),
                    overview_stat("L2 链路", l2, "条", ui::PRIMARY),
                    overview_stat("L3 链路", l3, "条", ui::UNKNOWN),
                ]
                .spacing(6)
                .into(),
                iced::widget::text(format!("当前视图：{}", view_label(state.view_mode)))
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(8)
            .width(Length::Fill),
        )
        .padding(12)
        .width(Length::Fill)
        .style(|_| ui::soft_group_style())
        .into();
    };
    let directory = directory.as_ref();

    let mut children = vec![
        object_header(
            Icon::Route,
            directory.title().to_owned(),
            directory.subtitle().to_owned(),
            None,
        ),
        ui::hairline(),
        muted_note("方向取自链路声明；上联、下联只作层级提示。"),
    ];
    children.extend(relation_section(
        state,
        scene,
        directory,
        "直接关系",
        RelationSection::Direct,
        PanelPage::RelationDirect,
        "当前视图没有直接关系",
    ));
    let upstream = directory.total(RelationSection::Upstream);
    let downstream = directory.total(RelationSection::Downstream);
    if upstream > 0 {
        children.extend(relation_section(
            state,
            scene,
            directory,
            "上游关系",
            RelationSection::Upstream,
            PanelPage::RelationUpstream,
            "",
        ));
    }
    if downstream > 0 {
        children.extend(relation_section(
            state,
            scene,
            directory,
            "下游关系",
            RelationSection::Downstream,
            PanelPage::RelationDownstream,
            "",
        ));
    }
    if directory.total(RelationSection::Supports) > 0 {
        children.extend(relation_section(
            state,
            scene,
            directory,
            "依赖支撑",
            RelationSection::Supports,
            PanelPage::RelationSupports,
            "",
        ));
    }
    if directory.total(RelationSection::Carriers) > 0 {
        children.extend(relation_section(
            state,
            scene,
            directory,
            "反向承载",
            RelationSection::Carriers,
            PanelPage::RelationCarriers,
            "",
        ));
    }
    if directory.total(RelationSection::Members) > 0 {
        children.extend(relation_section(
            state,
            scene,
            directory,
            "成员 / 关联对象",
            RelationSection::Members,
            PanelPage::RelationMembers,
            "",
        ));
    }
    children.extend(parallel_sections(state, scene, directory));
    iced::widget::Column::with_children(children)
        .spacing(7)
        .into()
}

fn member_selection(state: &AppState) -> Option<(&[String], PanelPage)> {
    match &state.selection {
        crate::canvas::Selection::Aggregate { member_ids, .. } => {
            Some((member_ids.as_slice(), PanelPage::AggregateMembers))
        }
        crate::canvas::Selection::Nodes { ids } => Some((&ids[..], PanelPage::NodeMultiMembers)),
        _ => None,
    }
}

fn relation_section(
    state: &AppState,
    scene: &Scene,
    directory: &RelationDirectory,
    title: &'static str,
    section: RelationSection,
    key: PanelPage,
    empty: &'static str,
) -> Vec<Element<'static, Message>> {
    let total = directory.total(section);
    let mut children = vec![section_line(title, format!("{total} 条"))];
    if total == 0 {
        if !empty.is_empty() {
            children.push(muted_note(empty));
        }
        return children;
    }
    let (start, end, page, pages) = super::page_bounds(state, key, total, RELATION_PAGE_SIZE);
    let items = directory.page(scene, section, page, RELATION_PAGE_SIZE);
    if items.len() < end.saturating_sub(start) {
        children.push(muted_note("关系对象已变化，请重新选择目标"));
        return children;
    }
    for item in &items {
        children.push(relation_button(item));
    }
    children.extend(pager_row(
        state,
        key,
        total,
        page,
        pages,
        RELATION_PAGE_SIZE,
    ));
    children
}

fn parallel_sections(
    state: &AppState,
    scene: &Scene,
    directory: &RelationDirectory,
) -> Vec<Element<'static, Message>> {
    let group_total = directory.parallel_group_total();
    let member_total = directory.parallel_total();
    if group_total == 0 && member_total == 0 {
        return Vec::new();
    }
    let mut children = vec![section_line(
        "并行关系",
        format!("{group_total} 组 · {member_total} 条"),
    )];
    if group_total > 0 {
        let (start, end, page, pages) = super::page_bounds(
            state,
            PanelPage::RelationParallelGroups,
            group_total,
            PARALLEL_GROUP_PAGE_SIZE,
        );
        let groups = directory.parallel_group_page(page, PARALLEL_GROUP_PAGE_SIZE);
        for group in groups {
            children.push(parallel_group_row(scene, group));
        }
        if groups.len() < end.saturating_sub(start) {
            children.push(muted_note("并行组已变化，请重新选择目标"));
        } else {
            children.extend(pager_row(
                state,
                PanelPage::RelationParallelGroups,
                group_total,
                page,
                pages,
                PARALLEL_GROUP_PAGE_SIZE,
            ));
        }
    }
    if member_total > 0 {
        children.push(section_line("并行成员", format!("{member_total} 条")));
        let (start, end, page, pages) = super::page_bounds(
            state,
            PanelPage::RelationParallel,
            member_total,
            RELATION_PAGE_SIZE,
        );
        let members = directory.parallel_page(scene, page, RELATION_PAGE_SIZE);
        for item in &members {
            children.push(relation_button(item));
        }
        if members.len() < end.saturating_sub(start) {
            children.push(muted_note("并行成员已变化，请重新选择目标"));
        } else {
            children.extend(pager_row(
                state,
                PanelPage::RelationParallel,
                member_total,
                page,
                pages,
                RELATION_PAGE_SIZE,
            ));
        }
    }
    children
}

fn parallel_group_row(scene: &Scene, group: &ParallelLinkGroup) -> Element<'static, Message> {
    container(
        row![
            ui::icon(link_icon(group.layer), 14.0, ui::PRIMARY),
            iced::widget::Column::with_children(vec![
                iced::widget::text(parallel_group_title(scene, group))
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
                iced::widget::text(format!(
                    "{} · {} 条并行链路",
                    layer_label_cn(group.layer),
                    group.count()
                ))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .into(),
            ])
            .spacing(1)
            .width(Length::Fill),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .padding([5, 7])
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn parallel_group_title(scene: &Scene, group: &ParallelLinkGroup) -> String {
    let snapshot = scene.snapshot();
    let name = |node: NodeIndex| {
        snapshot
            .nodes
            .get(node as usize)
            .map_or_else(|| "未知网元".to_owned(), parallel_group_node_name)
    };
    format!("{} — {}", name(group.node_a), name(group.node_b))
}

fn parallel_group_node_name(node: &Node) -> String {
    if node.name.trim().is_empty() {
        node.id.clone()
    } else {
        node.name.clone()
    }
}

fn relation_button(item: &RelationItem) -> Element<'static, Message> {
    let icon = match item.direction {
        Some(AdjacencyDirection::Reverse) => Icon::ArrowUp,
        Some(AdjacencyDirection::Forward) => Icon::ArrowDown,
        Some(AdjacencyDirection::Both) => Icon::ArrowRightLeft,
        None if item.layer.is_some() => Icon::Link,
        None => Icon::Monitor,
    };
    let color = item
        .status
        .map(ui::status_color)
        .unwrap_or(ui::TEXT_SECONDARY);
    button(
        row![
            container(ui::icon(icon, 14.0, color))
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .center_x(Length::Fixed(28.0))
                .center_y(Length::Fixed(28.0))
                .style(|_| ui::result_icon_style()),
            iced::widget::Column::with_children(vec![
                iced::widget::text(item.title.clone())
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
                iced::widget::text(item.subtitle.clone())
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
                iced::widget::text(item.meta.clone())
                    .size(12)
                    .color(color)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(1)
            .width(Length::Fill),
            ui::icon(Icon::LocateFixed, 12.0, ui::TEXT_SECONDARY),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Locate(item.target.clone()))
    .style(ui::list_button_style(false))
    .padding([5, 6])
    .width(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::{parallel_group_node_name, parallel_group_title, RelationCache};
    use crate::analysis::{FocusTarget, RelationSection, ViewMode};
    use crate::app::{boot, update, Message, SceneOrigin};
    use crate::cli::CliOptions;
    use iced::Size;
    use serde_json::json;
    use std::path::PathBuf;
    use topo_core::{Extensions, LayerMask, Limits, Node, Point, Status, Tier};
    use topo_render::Scene;

    fn fixture_path(file: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/sample")
            .join(file)
    }

    fn fixture_scene(file: &str) -> Scene {
        crate::pipeline::load_pipeline(&fixture_path(file))
            .unwrap()
            .scene
    }

    fn scene_from_value(value: serde_json::Value) -> Scene {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        let positions = vec![Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        Scene::from_validated(&package, &positions, &|| false).unwrap()
    }

    fn ensure_filtered(
        cache: &RelationCache,
        scene: &Scene,
        target: &FocusTarget,
        layers: LayerMask,
        link_plane: Option<&str>,
    ) -> bool {
        let key = super::CacheKey {
            scene: scene as *const Scene as usize,
            snapshot_digest: scene.snapshot_digest(),
            target: target.clone(),
            layers,
            link_plane: link_plane.map(str::to_owned),
        };
        cache.inner.borrow_mut().ensure(scene, key)
    }

    #[test]
    fn cache_reuses_same_key_and_resets_on_scene_target_and_view_changes() {
        let operations = fixture_scene("operations.topo.json");
        let branch = fixture_scene("branch-ha.topo.json");
        let cache = RelationCache::default();
        let target = FocusTarget::Node("ag-01".to_owned());
        assert!(cache.ensure(&operations, &target, ViewMode::Comprehensive));
        assert_eq!(cache.builds(), 1);
        cache.set_page(super::PanelPage::RelationDirect, 2);
        assert!(cache.ensure(&operations, &target, ViewMode::Comprehensive));
        assert_eq!(cache.builds(), 1);
        assert_eq!(cache.page(super::PanelPage::RelationDirect), 2);

        assert!(cache.ensure(
            &operations,
            &FocusTarget::Node("pe-01".to_owned()),
            ViewMode::Comprehensive
        ));
        assert_eq!(cache.builds(), 2);
        assert_eq!(cache.page(super::PanelPage::RelationDirect), 0);

        cache.set_page(super::PanelPage::RelationDirect, 1);
        assert!(cache.ensure(
            &operations,
            &FocusTarget::Node("pe-01".to_owned()),
            ViewMode::Physical
        ));
        assert_eq!(cache.builds(), 3);
        assert_eq!(cache.page(super::PanelPage::RelationDirect), 0);

        cache.set_page(super::PanelPage::RelationDirect, 1);
        assert!(cache.ensure(
            &branch,
            &FocusTarget::Node("n01".to_owned()),
            ViewMode::Physical
        ));
        assert_eq!(cache.builds(), 4);
        assert_eq!(cache.page(super::PanelPage::RelationDirect), 0);
    }

    #[test]
    fn parallel_group_title_uses_a_neutral_endpoint_separator() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "relation-compass",
            "name": "Relation compass",
            "nodes": [
                {"id": "a", "name": "A", "layers": ["physical"]},
                {"id": "b", "name": "B", "layers": ["physical"]}
            ],
            "ports": [
                {"id": "a:p1", "node_id": "a", "name": "P1", "status": "up"},
                {"id": "b:p1", "node_id": "b", "name": "P1", "status": "up"},
                {"id": "a:p2", "node_id": "a", "name": "P2", "status": "up"},
                {"id": "b:p2", "node_id": "b", "name": "P2", "status": "up"}
            ],
            "links": [
                {
                    "id": "forward-link",
                    "name": "Declared forward",
                    "layer": "physical",
                    "source_port": "b:p1",
                    "target_port": "a:p1",
                    "direction": "forward",
                    "status": "up"
                },
                {
                    "id": "both-link",
                    "name": "Declared both",
                    "layer": "physical",
                    "source_port": "a:p2",
                    "target_port": "b:p2",
                    "direction": "both",
                    "status": "up"
                }
            ]
        }));
        let directory = crate::analysis::RelationDirectory::for_layers(
            &scene,
            &FocusTarget::Node("a".to_owned()),
            LayerMask::from_bits(0b111),
            None,
        );
        let groups = directory.parallel_group_page(0, 10);
        assert_eq!(groups.len(), 1);
        let title = parallel_group_title(&scene, &groups[0]);
        assert_eq!(title, "A — B");
        assert!(!title.contains('↔'));
        assert!(!title.contains('→'));
    }

    #[test]
    fn parallel_group_node_name_falls_back_to_id_for_blank_names() {
        let node = Node {
            id: "fallback-node".to_owned(),
            name: " \t".to_owned(),
            tier: Tier::Unknown,
            status: Status::Unknown,
            layers: LayerMask::from_bits(0b111),
            group_id: None,
            position: None,
            extensions: Extensions::new(),
        };

        assert_eq!(parallel_group_node_name(&node), "fallback-node");
    }

    #[test]
    fn cache_key_separates_planes_and_layer_masks_without_changing_target() {
        let operations = fixture_scene("operations.topo.json");
        let cache = RelationCache::default();
        let target = FocusTarget::Node("ag-01".to_owned());
        let all_layers = ViewMode::Comprehensive.layer_mask();
        let physical_l2 = ViewMode::PhysicalL2.layer_mask();

        assert!(ensure_filtered(
            &cache,
            &operations,
            &target,
            all_layers,
            None
        ));
        assert_eq!(cache.builds(), 1);
        assert!(ensure_filtered(
            &cache,
            &operations,
            &target,
            all_layers,
            None
        ));
        assert_eq!(cache.builds(), 1);
        cache.set_page(super::PanelPage::RelationDirect, 2);

        assert!(ensure_filtered(
            &cache,
            &operations,
            &target,
            all_layers,
            Some("underlay")
        ));
        assert_eq!(cache.builds(), 2);
        assert_eq!(cache.page(super::PanelPage::RelationDirect), 0);

        assert!(ensure_filtered(
            &cache,
            &operations,
            &target,
            all_layers,
            Some("overlay")
        ));
        assert_eq!(cache.builds(), 3);

        assert!(ensure_filtered(
            &cache,
            &operations,
            &target,
            physical_l2,
            Some("overlay")
        ));
        assert_eq!(cache.builds(), 4);
        assert!(ensure_filtered(
            &cache,
            &operations,
            &target,
            physical_l2,
            Some("overlay")
        ));
        assert_eq!(cache.builds(), 4);
    }

    #[test]
    fn cached_directory_keeps_all_direct_and_parallel_pages_beyond_two_hundred() {
        let mut nodes = vec![
            json!({"id": "left", "name": "Left", "tier": "core", "status": "up", "layers": ["physical"]}),
            json!({"id": "right", "name": "Right", "tier": "access", "status": "up", "layers": ["physical"]}),
        ];
        let mut ports = Vec::new();
        let mut links = Vec::new();
        for index in 0..205 {
            let left_port = format!("left:p-{index}");
            let right_port = format!("right:p-{index}");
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
        let bytes = serde_json::to_vec(&json!({
            "schema_version": "1.0",
            "network_id": "parallel-cache",
            "name": "Parallel cache",
            "nodes": nodes,
            "ports": ports,
            "links": links
        }))
        .unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        let positions = vec![Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        let scene = Scene::from_validated(&package, &positions, &|| false).unwrap();
        let cache = RelationCache::default();
        let target = FocusTarget::Node("left".to_owned());
        assert!(cache.ensure(&scene, &target, ViewMode::Physical));
        let directory = cache.inner.borrow().directory.as_ref().cloned().unwrap();
        assert_eq!(
            directory.total(crate::analysis::RelationSection::Direct),
            205
        );
        assert_eq!(directory.parallel_group_total(), 1);
        assert_eq!(directory.parallel_total(), 205);
        let last = directory.parallel_page(&scene, 34, 6);
        assert_eq!(last.len(), 1);
        assert!(last[0].title.contains("parallel-204"));
        nodes.clear();
    }

    #[test]
    fn relation_panel_builds_and_keeps_cached_page_without_reentrant_borrow() {
        let loaded = crate::pipeline::load_pipeline(&fixture_path("operations.topo.json")).unwrap();
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.canvas_logical_size = Some(Size::new(800.0, 600.0));
        state.content_logical_size = Size::new(1440.0, 900.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(loaded, Some(SceneOrigin::File));
        state.loading = false;
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("ag-01".to_owned())),
        );
        let _ = super::panel(&state);
        let total = state
            .workbench
            .relations
            .inner
            .borrow()
            .directory
            .as_ref()
            .unwrap()
            .total(RelationSection::Direct);
        assert!(total > super::RELATION_PAGE_SIZE);

        let _ = update(
            &mut state,
            Message::SelectPage(super::PanelPage::RelationDirect, 1),
        );
        let _ = super::panel(&state);
        assert_eq!(state.workbench.page(super::PanelPage::RelationDirect), 1);
    }
}
