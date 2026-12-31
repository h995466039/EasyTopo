use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use iced::widget::scrollable::{Direction as ScrollDirection, Scrollbar};
use iced::widget::text::Wrapping;
use iced::widget::{
    button, container, mouse_area, row, scrollable, space, stack, text, text_input, tooltip,
    Column, Row,
};
use iced::{Alignment, Color, Element, Length, Padding, Theme};
use topo_core::{Direction, Layer, Snapshot, Status};
use topo_render::{DetailLevel, Scene};

use super::{
    builtin_display_name, search_shortcuts::PointerRegion, search_shortcuts::SearchInputGuard,
    truncate_chars, AlignmentAction, AppState, DrawerSide, Message, NoticeTone, PanelPage,
    PendingDestination, RightTab, SceneOrigin, TemporaryReturnKind, BOTTOM_BAR_HEIGHT,
    LEFT_PANEL_WIDTH, RIGHT_PANEL_WIDTH, TOP_BAR_HEIGHT,
};
use crate::analysis::{
    FocusTarget, GroupTreeEntry, LayoutMode, NetworkKind, NetworkSummary, ViewMode,
};
use crate::canvas::{topology_canvas, Selection};
use crate::icons::Icon;
use crate::pipeline::BuiltinNetwork;
use crate::samples::{SampleCategory, SampleDefinition, SampleId, SampleScale, SAMPLE_CATALOG};
use crate::ui;

mod compact;
mod controls;
mod filters;
mod incident;
mod inspector;
mod navigation;
mod relations;
mod sample_library;
mod search;

pub(super) const SEARCH_INPUT_ID: &str = "easy-topo-workbench-search";
const SEARCH_PAGE_SIZE: usize = 6;
const SEARCH_RESULT_LIMIT: usize = search::RESULT_LIMIT;
const PANEL_PAGE_SIZE: usize = 6;
const NAVIGATION_PAGE_SIZE: usize = 5;
pub(super) const PLANE_PAGE_SIZE: usize = 4;
const REDUNDANCY_INSTANCE_PAGE_SIZE: usize = 1;
const GROUP_TREE_COLLAPSE_THRESHOLD: usize = 50;
pub(super) const GROUP_TREE_PAGE_SIZE: usize = 30;
pub(super) const GROUP_TREE_SCROLL_ID: &str = "easy-topo-group-tree";
pub(super) const SIDEBAR_SCROLL_ID: &str = "easy-topo-sidebar";
pub(super) const RIGHT_PANEL_SCROLL_ID: &str = "easy-topo-right-panel";
pub(super) const GROUP_TREE_ROW_PITCH: f32 = 29.0;
const GROUP_TREE_ROW_HEIGHT: f32 = 28.0;
const GROUP_TREE_INDENT_STEP: f32 = 8.0;
const GROUP_TREE_MAX_INDENT: f32 = 20.0;
const GROUP_TREE_SCROLLBAR_CLEARANCE: f32 = 2.0;
const SIDEBAR_SCROLLBAR_WIDTH: f32 = 6.0;
const SIDEBAR_SCROLLBAR_SCROLLER_WIDTH: f32 = 4.0;
const SIDEBAR_SCROLLBAR_MARGIN: f32 = 1.0;
const SIDEBAR_SCROLLBAR_SPACING: f32 = 4.0;
const GROUP_TREE_NAME_CHARS: usize = 16;
const FILTER_EMPTY_HINT_TOP: f32 = 58.0;
const FILTER_EMPTY_HINT_BELOW_RETURN_TOP: f32 = 104.0;
const FILTER_EMPTY_HINT_SIDE: f32 = 12.0;
const FILTER_EMPTY_HINT_MAX_WIDTH: f32 = 360.0;
const FILTER_EMPTY_HINT_RESERVED_WIDTH: f32 = 112.0;
const FILTER_EMPTY_HINT_CHAR_WIDTH: f32 = 12.0;
const BRAND_MARK_GAP: f32 = 8.0;
const BRAND_TITLE_GAP: f32 = 5.0;
const BRAND_STAR_SLOT_WIDTH: f32 = 10.0;
const BRAND_BADGE_HORIZONTAL_PADDING: f32 = 14.0;
const SEARCH_PREVIOUS_GLYPH: &str = "‹";
const WELCOME_TITLE: &str = "打开信息包，快速理解拓扑与影响";
const WELCOME_SUBTITLE: &str = "本机完成严格校验、语义布局与关系分析，信息包数据不会离开当前设备。";
const WELCOME_PRIMARY_ACTION: &str = "打开信息包";
const WELCOME_IMPORT_ACTION: &str = "导入采集包";
const WELCOME_INSTALL_PLUGIN_ACTION: &str = "安装插件";
const WELCOME_PLUGIN_MANAGER_ACTION: &str = "插件管理";
const WELCOME_DROP_HINT: &str = "也可将 .topo.json、.etplugin、采集目录、.zip 或采集文件拖入窗口";
const WELCOME_FOOTER: &str = "EasyTopo 信息包 v1.0 · 仅本机读取 · CPU 软件渲染 · 无需联网";
const WELCOME_SAMPLE_LIBRARY_ACTION: &str = "浏览全部 21 个试用包";
const WELCOME_CAPABILITIES: [(&str, &str, Icon); 4] = [
    (
        "分层视图",
        "在综合、物理、L2、L3 与逻辑业务之间切换。",
        Icon::Layers,
    ),
    (
        "关系追踪",
        "沿直接关系、承载链与上下游路径定位对象。",
        Icon::Route,
    ),
    (
        "影响分析",
        "从所选对象估算影响范围，区分中断与劣化。",
        Icon::Siren,
    ),
    (
        "布局保存",
        "调整坐标后另存布局副本，保留原始信息包事实。",
        Icon::FileText,
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerRegionKind {
    /// Search-menu or unhandled field-chrome presses that restore text focus.
    Search,
    /// A press already handled by the active search text input.
    SearchInput,
    Builtin,
    ViewMenu,
    Diagnostics,
    FilterPanel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SampleLibraryFilterTab {
    #[default]
    Category,
    Scale,
    Solution,
    Topology,
}

impl SampleLibraryFilterTab {
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Category => "分类",
            Self::Scale => "规模",
            Self::Solution => "方案",
            Self::Topology => "拓扑",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasTool {
    #[default]
    Select,
    Pan,
}

impl CanvasTool {
    pub(super) const fn is_pan(self) -> bool {
        matches!(self, Self::Pan)
    }
}

#[derive(Default)]
struct GroupTreeIndex {
    visible: Vec<usize>,
    row_by_tree_index: Vec<usize>,
    tree_index_by_id: HashMap<String, usize>,
}

impl GroupTreeIndex {
    fn rebuild(&mut self, tree: &[GroupTreeEntry], collapsed_groups: &HashSet<String>) {
        self.visible = visible_group_tree_indices(tree, collapsed_groups);
        self.row_by_tree_index.clear();
        self.row_by_tree_index.resize(tree.len(), usize::MAX);
        for (row, &tree_index) in self.visible.iter().enumerate() {
            self.row_by_tree_index[tree_index] = row;
        }
        self.tree_index_by_id.clear();
        self.tree_index_by_id.reserve(tree.len());
        for (tree_index, entry) in tree.iter().enumerate() {
            self.tree_index_by_id.insert(entry.id.clone(), tree_index);
        }
    }

    fn clear(&mut self) {
        self.visible.clear();
        self.row_by_tree_index.clear();
        self.tree_index_by_id.clear();
    }

    fn visible(&self) -> &[usize] {
        &self.visible
    }

    fn tree_index(&self, id: &str) -> Option<usize> {
        self.tree_index_by_id.get(id).copied()
    }

    fn location(&self, id: &str) -> Option<(usize, usize)> {
        let tree_index = self.tree_index(id)?;
        let row = *self.row_by_tree_index.get(tree_index)?;
        (row != usize::MAX).then_some((row / GROUP_TREE_PAGE_SIZE, row % GROUP_TREE_PAGE_SIZE))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PageSnapshot {
    pub(super) panel_pages: HashMap<PanelPage, usize>,
    pub(super) relation_pages: HashMap<PanelPage, usize>,
    pub(super) plane_page: usize,
}

pub(super) struct WorkbenchState {
    pub(super) query: String,
    pub(super) search_focused: bool,
    pointer_keep_search: bool,
    pointer_keep_builtin: bool,
    pointer_keep_view_menu: bool,
    pointer_keep_diagnostics: bool,
    pointer_keep_filter: bool,
    entries: Option<Vec<search::SearchEntry>>,
    group_tree_index: GroupTreeIndex,
    results: Vec<search::SearchHit>,
    selected_result: usize,
    search_page: usize,
    search_truncated: bool,
    relations: relations::RelationCache,
    quick_sources: incident::QuickSourceCache,
    navigation: navigation::NavigationState,
    panel_pages: HashMap<PanelPage, usize>,
    group_tree_scroll_y: f32,
    pub(super) legend_expanded: bool,
    pub(super) builtin_dropdown_open: bool,
    pub(super) view_menu_open: bool,
    pub(super) diagnostics_open: bool,
    pub(super) shortcuts_open: bool,
    pub(super) filter_panel_open: bool,
    plane_page: usize,
    pub(super) canvas_tool: CanvasTool,
    pub(super) evidence_expanded: bool,
    pub(super) drawer: Option<DrawerSide>,
    sample_library: sample_library::SampleLibraryState,
}

impl Default for WorkbenchState {
    fn default() -> Self {
        Self {
            query: String::new(),
            search_focused: false,
            pointer_keep_search: false,
            pointer_keep_builtin: false,
            pointer_keep_view_menu: false,
            pointer_keep_diagnostics: false,
            pointer_keep_filter: false,
            entries: None,
            group_tree_index: GroupTreeIndex::default(),
            results: Vec::new(),
            selected_result: 0,
            search_page: 0,
            search_truncated: false,
            relations: relations::RelationCache::default(),
            quick_sources: incident::QuickSourceCache::default(),
            navigation: navigation::NavigationState::default(),
            panel_pages: HashMap::new(),
            group_tree_scroll_y: 0.0,
            legend_expanded: false,
            builtin_dropdown_open: false,
            view_menu_open: false,
            diagnostics_open: false,
            shortcuts_open: false,
            filter_panel_open: false,
            plane_page: 0,
            canvas_tool: CanvasTool::Select,
            evidence_expanded: false,
            drawer: None,
            sample_library: sample_library::SampleLibraryState::default(),
        }
    }
}

impl WorkbenchState {
    pub(super) fn reset_scene(&mut self) {
        self.query.clear();
        self.search_focused = false;
        self.pointer_keep_search = false;
        self.pointer_keep_builtin = false;
        self.pointer_keep_view_menu = false;
        self.pointer_keep_diagnostics = false;
        self.pointer_keep_filter = false;
        self.selected_result = 0;
        self.search_page = 0;
        self.search_truncated = false;
        self.results.clear();
        self.relations.clear();
        self.quick_sources.clear();
        self.navigation.reset();
        self.panel_pages.clear();
        self.group_tree_scroll_y = 0.0;
        self.legend_expanded = false;
        self.builtin_dropdown_open = false;
        self.view_menu_open = false;
        self.diagnostics_open = false;
        self.shortcuts_open = false;
        self.filter_panel_open = false;
        self.plane_page = 0;
        self.canvas_tool = CanvasTool::Select;
        self.evidence_expanded = false;
        self.sample_library.close();
        self.entries = None;
        self.group_tree_index.clear();
    }

    pub(super) fn rebuild_group_tree_index(
        &mut self,
        tree: &[GroupTreeEntry],
        collapsed_groups: &HashSet<String>,
    ) {
        self.group_tree_index.rebuild(tree, collapsed_groups);
    }

    pub(super) fn rebuild_navigation(&mut self, summary: &NetworkSummary) {
        self.navigation.rebuild(&summary.datacom);
    }

    pub(super) fn group_tree_visible_indices(&self) -> &[usize] {
        self.group_tree_index.visible()
    }

    pub(super) fn group_tree_location(&self, id: &str) -> Option<(usize, usize)> {
        self.group_tree_index.location(id)
    }

    pub(super) fn group_tree_index(&self, id: &str) -> Option<usize> {
        self.group_tree_index.tree_index(id)
    }

    fn ensure_entries(&mut self, scene: Option<&Scene>, summary: Option<&NetworkSummary>) -> bool {
        if self.entries.is_some() {
            return true;
        }
        let Some(scene) = scene else {
            return false;
        };
        self.entries = Some(search::build_entries(scene, summary));
        true
    }

    pub(super) fn begin_search(&mut self, scene: Option<&Scene>, summary: Option<&NetworkSummary>) {
        self.search_focused = true;
        if !self.query.trim().is_empty() && self.results.is_empty() {
            let query = self.query.clone();
            self.set_query(query, scene, summary);
        }
    }

    pub(super) fn dismiss_keep_query(&mut self) {
        self.search_focused = false;
        self.pointer_keep_search = false;
    }

    pub(super) fn dismiss_and_clear(&mut self) {
        self.search_focused = false;
        self.pointer_keep_search = false;
        self.query.clear();
        self.results.clear();
        self.selected_result = 0;
        self.search_page = 0;
        self.search_truncated = false;
    }

    pub(super) fn set_query(
        &mut self,
        query: String,
        scene: Option<&Scene>,
        summary: Option<&NetworkSummary>,
    ) {
        self.search_focused = true;
        self.query = query;
        self.selected_result = 0;
        self.search_page = 0;
        self.search_truncated = false;
        let query = self.query.trim().to_owned();
        if query.is_empty() {
            self.results.clear();
            return;
        }
        if !self.ensure_entries(scene, summary) {
            self.results.clear();
            return;
        }
        let entries = self.entries.as_deref().unwrap_or(&[]);
        let results = search::filter_entries(entries, &query, SEARCH_RESULT_LIMIT);
        self.search_truncated = results.truncated;
        self.results = results.hits;
    }

    pub(super) fn move_search_selection(&mut self, delta: isize) {
        if self.results.is_empty() {
            return;
        }
        let max = self.results.len().saturating_sub(1);
        let next = (self.selected_result as isize + delta).clamp(0, max as isize) as usize;
        self.selected_result = next;
        self.search_page = next / SEARCH_PAGE_SIZE;
    }

    pub(super) fn move_search_page(&mut self, delta: isize) {
        if self.results.is_empty() {
            return;
        }
        let last_page = self.results.len().saturating_sub(1) / SEARCH_PAGE_SIZE;
        let next = (self.search_page as isize + delta).clamp(0, last_page as isize) as usize;
        self.search_page = next;
        self.selected_result = (next * SEARCH_PAGE_SIZE).min(self.results.len() - 1);
    }

    pub(super) fn selected_search_index(&self) -> Option<usize> {
        (!self.results.is_empty()).then_some(self.selected_result)
    }

    pub(super) fn take_search_target(&mut self, index: usize) -> Option<FocusTarget> {
        let target = self.results.get(index)?.target.clone();
        self.dismiss_keep_query();
        Some(target)
    }

    pub(super) fn page(&self, key: PanelPage) -> usize {
        if relations::is_relation_page(key) {
            self.relations.page(key)
        } else {
            self.panel_pages.get(&key).copied().unwrap_or(0)
        }
    }

    pub(super) fn set_page(&mut self, key: PanelPage, page: usize) {
        if relations::is_relation_page(key) {
            self.relations.set_page(key, page);
        } else {
            self.panel_pages.insert(key, page);
            if key == PanelPage::NodeRedundancy {
                self.panel_pages
                    .insert(PanelPage::NodeRedundancyPartners, 0);
            }
        }
    }

    pub(super) fn page_snapshot(&self) -> PageSnapshot {
        PageSnapshot {
            panel_pages: self.panel_pages.clone(),
            relation_pages: self.relations.pages_snapshot(),
            plane_page: self.plane_page,
        }
    }

    pub(super) fn restore_page_snapshot(&mut self, snapshot: PageSnapshot) {
        self.panel_pages = snapshot.panel_pages;
        self.relations.restore_pages(snapshot.relation_pages);
        self.plane_page = snapshot.plane_page;
    }

    pub(super) fn reset_selection_pages(&mut self) {
        self.panel_pages.retain(|page, _| !is_selection_page(*page));
        self.relations.reset_pages();
    }

    pub(super) fn reset_incident_pages(&mut self) {
        self.panel_pages.retain(|page, _| !is_incident_page(*page));
    }

    pub(super) fn group_tree_scroll_y(&self) -> f32 {
        self.group_tree_scroll_y
    }

    pub(super) fn set_group_tree_scroll_y(&mut self, scroll_y: f32) {
        self.group_tree_scroll_y = if scroll_y.is_finite() {
            scroll_y.max(0.0)
        } else {
            0.0
        };
    }

    pub(super) fn plane_page(&self, total: usize) -> usize {
        let last_page = total.saturating_sub(1) / PLANE_PAGE_SIZE;
        self.plane_page.min(last_page)
    }

    pub(super) fn move_plane_page(&mut self, delta: isize, total: usize) {
        let last_page = total.saturating_sub(1) / PLANE_PAGE_SIZE;
        self.plane_page = (self.plane_page as isize + delta).clamp(0, last_page as isize) as usize;
    }

    pub(super) fn close_drawer(&mut self) {
        self.drawer = None;
    }

    pub(super) fn toggle_builtin_dropdown(&mut self) {
        self.builtin_dropdown_open = !self.builtin_dropdown_open;
        self.view_menu_open = false;
        self.diagnostics_open = false;
        self.shortcuts_open = false;
        self.filter_panel_open = false;
        self.pointer_keep_view_menu = false;
        self.pointer_keep_diagnostics = false;
        self.pointer_keep_filter = false;
    }

    pub(super) fn close_builtin_dropdown(&mut self) {
        self.builtin_dropdown_open = false;
        self.pointer_keep_builtin = false;
    }

    pub(super) fn close_shortcuts(&mut self) {
        self.shortcuts_open = false;
    }

    pub(super) fn toggle_shortcuts(&mut self) {
        self.shortcuts_open = !self.shortcuts_open;
        self.view_menu_open = false;
        self.diagnostics_open = false;
        self.filter_panel_open = false;
        self.pointer_keep_view_menu = false;
        self.pointer_keep_diagnostics = false;
        self.pointer_keep_filter = false;
        if self.shortcuts_open {
            self.builtin_dropdown_open = false;
            self.pointer_keep_builtin = false;
        }
    }

    pub(super) fn toggle_view_menu(&mut self) {
        self.view_menu_open = !self.view_menu_open;
        if self.view_menu_open {
            self.builtin_dropdown_open = false;
            self.shortcuts_open = false;
            self.diagnostics_open = false;
            self.filter_panel_open = false;
            self.pointer_keep_builtin = false;
            self.pointer_keep_diagnostics = false;
            self.pointer_keep_filter = false;
        }
    }

    pub(super) fn close_view_menu(&mut self) {
        self.view_menu_open = false;
        self.pointer_keep_view_menu = false;
    }

    pub(super) fn toggle_diagnostics(&mut self) {
        self.diagnostics_open = !self.diagnostics_open;
        if self.diagnostics_open {
            self.builtin_dropdown_open = false;
            self.shortcuts_open = false;
            self.view_menu_open = false;
            self.filter_panel_open = false;
            self.pointer_keep_builtin = false;
            self.pointer_keep_view_menu = false;
            self.pointer_keep_filter = false;
        }
    }

    pub(super) fn close_diagnostics(&mut self) {
        self.diagnostics_open = false;
        self.pointer_keep_diagnostics = false;
    }

    pub(super) fn set_canvas_tool(&mut self, tool: CanvasTool) {
        self.canvas_tool = tool;
        self.shortcuts_open = false;
        self.view_menu_open = false;
        self.diagnostics_open = false;
        self.filter_panel_open = false;
        self.pointer_keep_view_menu = false;
        self.pointer_keep_diagnostics = false;
        self.pointer_keep_filter = false;
    }

    pub(super) fn toggle_filter_panel(&mut self) {
        self.filter_panel_open = !self.filter_panel_open;
        if self.filter_panel_open {
            self.legend_expanded = false;
            self.builtin_dropdown_open = false;
            self.view_menu_open = false;
            self.diagnostics_open = false;
            self.shortcuts_open = false;
            self.pointer_keep_builtin = false;
            self.pointer_keep_view_menu = false;
            self.pointer_keep_diagnostics = false;
        } else {
            self.pointer_keep_filter = false;
        }
    }

    pub(super) fn close_filter_panel(&mut self) {
        self.filter_panel_open = false;
        self.pointer_keep_filter = false;
    }

    pub(super) fn open_sample_library(&mut self) {
        self.builtin_dropdown_open = false;
        self.view_menu_open = false;
        self.diagnostics_open = false;
        self.shortcuts_open = false;
        self.filter_panel_open = false;
        self.pointer_keep_builtin = false;
        self.pointer_keep_view_menu = false;
        self.pointer_keep_diagnostics = false;
        self.pointer_keep_filter = false;
        self.sample_library.open();
    }

    pub(super) fn close_sample_library(&mut self) {
        self.sample_library.close();
    }

    pub(super) fn sample_library_open(&self) -> bool {
        self.sample_library.is_open()
    }

    pub(super) fn select_sample_library_tab(&mut self, tab: SampleLibraryFilterTab) {
        self.sample_library.set_tab(tab);
    }

    pub(super) fn set_sample_library_category(&mut self, category: Option<SampleCategory>) {
        self.sample_library.set_category(category);
    }

    pub(super) fn set_sample_library_scale(&mut self, scale: Option<SampleScale>) {
        self.sample_library.set_scale(scale);
    }

    pub(super) fn set_sample_library_solution_label(&mut self, label: Option<String>) {
        self.sample_library.set_solution_label(label);
    }

    pub(super) fn set_sample_library_topology_label(&mut self, label: Option<String>) {
        self.sample_library.set_topology_label(label);
    }

    pub(super) fn clear_sample_library_filters(&mut self) {
        self.sample_library.clear_filters();
    }

    pub(super) fn keep_pointer_region(&mut self, region: PointerRegionKind) {
        match region {
            PointerRegionKind::Search | PointerRegionKind::SearchInput => {
                self.pointer_keep_search = true
            }
            PointerRegionKind::Builtin => self.pointer_keep_builtin = true,
            PointerRegionKind::ViewMenu => self.pointer_keep_view_menu = true,
            PointerRegionKind::Diagnostics => self.pointer_keep_diagnostics = true,
            PointerRegionKind::FilterPanel => self.pointer_keep_filter = true,
        }
    }

    pub(super) fn handle_pointer_pressed(&mut self) {
        if !std::mem::take(&mut self.pointer_keep_search) {
            self.search_focused = false;
        }
        if !std::mem::take(&mut self.pointer_keep_builtin) {
            self.builtin_dropdown_open = false;
        }
        if !std::mem::take(&mut self.pointer_keep_view_menu) {
            self.view_menu_open = false;
        }
        if !std::mem::take(&mut self.pointer_keep_diagnostics) {
            self.diagnostics_open = false;
        }
        if !std::mem::take(&mut self.pointer_keep_filter) {
            self.filter_panel_open = false;
        }
    }
}

fn is_selection_page(page: PanelPage) -> bool {
    matches!(
        page,
        PanelPage::NodePorts
            | PanelPage::NodeRedundancy
            | PanelPage::NodeRedundancyPartners
            | PanelPage::NodeMultiMembers
            | PanelPage::GroupMembers
            | PanelPage::AggregateMembers
            | PanelPage::LinkSupports
            | PanelPage::LinkCarriers
            | PanelPage::PortLinks
    )
}

fn is_incident_page(page: PanelPage) -> bool {
    matches!(
        page,
        PanelPage::IncidentQuick
            | PanelPage::IncidentBoundary
            | PanelPage::IncidentBusiness
            | PanelPage::IncidentReachable
            | PanelPage::IncidentLinks
            | PanelPage::IncidentSupport
            | PanelPage::IncidentSupportNodes
            | PanelPage::IncidentSupportGroups
            | PanelPage::IncidentUpstream
            | PanelPage::IncidentDownstream
            | PanelPage::IncidentBypass
            | PanelPage::IncidentGroups
    )
}

pub(super) fn view(state: &AppState) -> Element<'_, Message> {
    if uses_welcome_page(state) {
        return welcome_view(state);
    }

    let top = top_bar(state);
    let body = body(state);
    let bottom = status_bar(state);
    let base: Element<'_, Message> = Column::with_children(vec![top, body, bottom])
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    let mut layers = vec![base];
    if let Some(menu) = compact::view_menu_layer(state) {
        layers.push(menu);
    }
    if let Some(diagnostics) = compact::diagnostics_layer(state) {
        layers.push(diagnostics);
    }
    if let Some(dropdown) = search_dropdown(state) {
        let left = search_field_offset(state.content_logical_size.width);
        layers.push(
            container(row![
                space::horizontal().width(Length::Fixed(left)),
                dropdown,
            ])
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([TOP_BAR_HEIGHT + 4.0, 0.0])
            .align_y(Alignment::Start)
            .into(),
        );
    }
    if let Some(plugin) = super::plugin_ui::view(&state.plugin_ui, state.content_logical_size) {
        layers.push(plugin);
    }
    if state.pending_replacement.is_some() {
        layers.push(replacement_prompt(state));
    }
    let workspace: Element<'_, Message> = stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    PointerRegion::new(workspace, Message::WorkbenchPointerPressed).into()
}

pub(super) fn uses_welcome_page(state: &AppState) -> bool {
    state.scene.is_none() && state.bench.is_none()
}

#[cfg(test)]
pub(super) fn load_error_overlay_visible(state: &AppState) -> bool {
    load_error_overlay(state).is_some()
}

fn welcome_view(state: &AppState) -> Element<'_, Message> {
    let base: Element<'_, Message> =
        Column::with_children(vec![welcome_header(state), welcome_body(state)])
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    let mut layers = vec![base];
    if let Some(library) =
        sample_library::view(&state.workbench.sample_library, state.content_logical_size)
    {
        layers.push(library);
    }
    if let Some(plugin) = super::plugin_ui::view(&state.plugin_ui, state.content_logical_size) {
        layers.push(plugin);
    }
    if let Some(loading) = loading_overlay(state) {
        layers.push(
            PointerRegion::blocking(overlay(
                loading,
                Alignment::Center,
                Alignment::Center,
                Padding::ZERO,
            ))
            .into(),
        );
    }
    if let Some(error) = load_error_overlay(state) {
        layers.push(
            PointerRegion::blocking(overlay(
                error,
                Alignment::Center,
                Alignment::Start,
                Padding {
                    top: 68.0,
                    right: 16.0,
                    bottom: 16.0,
                    left: 16.0,
                },
            ))
            .into(),
        );
    }
    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into()
}

fn welcome_header(state: &AppState) -> Element<'_, Message> {
    let compact = state.content_logical_size.width < 820.0;
    let mut cues: Vec<Element<'static, Message>> = if compact {
        vec![ui::badge(
            "离线 · CPU 软件渲染",
            ui::SURFACE_SUBTLE,
            ui::TEXT_SECONDARY,
        )]
    } else {
        vec![
            ui::badge("本机离线", ui::SELECTED_BG, ui::PRIMARY),
            ui::badge("数据不上传", ui::SURFACE_SUBTLE, ui::TEXT_SECONDARY),
            ui::badge("CPU 软件渲染", ui::SURFACE_SUBTLE, ui::TEXT_SECONDARY),
        ]
    };
    let brand = row![
        container(ui::icon(Icon::Network, 18.0, Color::WHITE))
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0))
            .center_x(Length::Fixed(34.0))
            .center_y(Length::Fixed(34.0))
            .style(|_| ui::brand_mark_primary_style()),
        Column::with_children(vec![
            text("EasyTopo")
                .size(16)
                .font(ui::semibold_font())
                .color(ui::TEXT)
                .into(),
            text("离线数通拓扑工作台")
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .into(),
        ])
        .spacing(1),
    ]
    .spacing(9)
    .align_y(Alignment::Center);
    let mut header_children: Vec<Element<'static, Message>> = vec![brand.into()];
    header_children.push(space::horizontal().into());
    header_children.append(&mut cues);
    container(
        Row::with_children(header_children)
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([10, 18])
    .width(Length::Fill)
    .style(|_| ui::welcome_header_style())
    .into()
}

fn welcome_body(state: &AppState) -> Element<'_, Message> {
    let available_width = (state.content_logical_size.width - 48.0).clamp(300.0, 1_120.0);
    let mut children: Vec<Element<'static, Message>> = vec![
        welcome_hero(available_width),
        welcome_section_title("工作台能力", "从结构到关系，再把变化写回布局副本"),
        welcome_capability_grid(available_width),
        welcome_section_title("试用场景", "直接打开本地信息包，无需联网或导入账号"),
        welcome_sample_grid(available_width),
        welcome_sample_library_entry(available_width),
    ];
    children.push(
        text(WELCOME_FOOTER)
            .size(11)
            .color(ui::TEXT_MUTED)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    );
    let centered = row![
        space::horizontal(),
        container(
            Column::with_children(children)
                .spacing(18)
                .width(Length::Fill)
        )
        .width(Length::Fixed(available_width)),
        space::horizontal(),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Start);
    scrollable(container(centered).padding([24, 0]).width(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn welcome_hero(width: f32) -> Element<'static, Message> {
    let narrow = width < 680.0;
    let columns = if width >= 760.0 {
        4
    } else if width >= 440.0 {
        2
    } else {
        1
    };
    let actions = welcome_action_grid(
        vec![
            welcome_hero_action(
                Icon::FolderOpen,
                WELCOME_PRIMARY_ACTION,
                Message::OpenFile,
                true,
            ),
            welcome_hero_action(
                Icon::Database,
                WELCOME_IMPORT_ACTION,
                Message::OpenPluginImport,
                false,
            ),
            welcome_hero_action(
                Icon::FileText,
                WELCOME_INSTALL_PLUGIN_ACTION,
                Message::OpenPluginInstall,
                false,
            ),
            welcome_hero_action(
                Icon::Workflow,
                WELCOME_PLUGIN_MANAGER_ACTION,
                Message::OpenPluginCenter,
                false,
            ),
        ],
        columns,
    );
    let drop_hint: Element<'static, Message> = container(
        text(WELCOME_DROP_HINT)
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph),
    )
    .into();
    let shortcut = ui::shortcut_labels().open_file;
    let shortcut: Element<'static, Message> = container(
        row![
            text("快捷键").size(11).color(ui::TEXT_MUTED),
            container(text(shortcut).size(11).color(ui::TEXT))
                .padding([2, 5])
                .style(|_| ui::keycap_style()),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .into();
    let meta: Element<'static, Message> = if width < 760.0 {
        Column::with_children(vec![drop_hint, shortcut])
            .spacing(6)
            .into()
    } else {
        row![container(drop_hint).width(Length::Fill), shortcut,]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
    };
    let children: Vec<Element<'static, Message>> = vec![
        ui::badge("离线数通工作台", ui::SELECTED_BG, ui::PRIMARY),
        text(WELCOME_TITLE)
            .size(if narrow { 25 } else { 30 })
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        text(WELCOME_SUBTITLE)
            .size(14)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        actions,
        meta,
    ];
    container(
        Column::with_children(children)
            .spacing(12)
            .width(Length::Fill),
    )
    .padding(if narrow { [22, 20] } else { [28, 30] })
    .width(Length::Fill)
    .style(|_| ui::welcome_hero_style())
    .into()
}

fn welcome_action_grid(
    actions: Vec<Element<'static, Message>>,
    columns: usize,
) -> Element<'static, Message> {
    let columns = columns.max(1);
    let mut rows = Vec::new();
    let mut actions = actions.into_iter();
    loop {
        let mut cells = Vec::with_capacity(columns);
        for _ in 0..columns {
            if let Some(action) = actions.next() {
                cells.push(action);
            }
        }
        if cells.is_empty() {
            break;
        }
        while cells.len() < columns {
            cells.push(space::horizontal().width(Length::Fill).into());
        }
        rows.push(
            Row::with_children(cells)
                .spacing(8)
                .width(Length::Fill)
                .into(),
        );
    }
    Column::with_children(rows)
        .spacing(8)
        .width(Length::Fill)
        .into()
}

fn welcome_hero_action(
    icon: Icon,
    label: &'static str,
    message: Message,
    primary: bool,
) -> Element<'static, Message> {
    let (icon_color, text_color, style): (
        Color,
        Color,
        fn(&Theme, button::Status) -> button::Style,
    ) = if primary {
        (
            Color::WHITE,
            Color::WHITE,
            ui::primary_button_style as fn(&Theme, button::Status) -> button::Style,
        )
    } else {
        (
            ui::PRIMARY,
            ui::TEXT,
            ui::secondary_toolbar_button_style as fn(&Theme, button::Status) -> button::Style,
        )
    };
    button(
        row![
            ui::icon(icon, 15.0, icon_color),
            text(label)
                .size(13)
                .font(ui::medium_font())
                .color(text_color)
                .wrapping(Wrapping::WordOrGlyph),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .on_press(message)
    .style(style)
    .padding([9, 12])
    .width(Length::Fill)
    .height(Length::Fixed(40.0))
    .into()
}

fn welcome_section_title(title: &'static str, subtitle: &'static str) -> Element<'static, Message> {
    Column::with_children(vec![
        text(title)
            .size(17)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .into(),
        text(subtitle)
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ])
    .spacing(2)
    .into()
}

fn welcome_capability_grid(width: f32) -> Element<'static, Message> {
    let columns = if width >= 820.0 { 4 } else { 2 };
    let rows = WELCOME_CAPABILITIES
        .chunks(columns)
        .map(|capabilities| {
            let mut cells = capabilities
                .iter()
                .map(|(title, detail, icon)| welcome_capability_card(title, detail, *icon))
                .collect::<Vec<Element<'static, Message>>>();
            while cells.len() < columns {
                cells.push(space::horizontal().width(Length::Fill).into());
            }
            Row::with_children(cells)
                .spacing(10)
                .width(Length::Fill)
                .into()
        })
        .collect::<Vec<Element<'static, Message>>>();
    Column::with_children(rows).spacing(10).into()
}

fn welcome_capability_card(
    title: &'static str,
    detail: &'static str,
    icon: Icon,
) -> Element<'static, Message> {
    container(
        Column::with_children(vec![
            container(ui::icon(icon, 17.0, ui::PRIMARY))
                .width(Length::Fixed(32.0))
                .height(Length::Fixed(32.0))
                .center_x(Length::Fixed(32.0))
                .center_y(Length::Fixed(32.0))
                .style(|_| ui::result_icon_style())
                .into(),
            text(title)
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT)
                .into(),
            text(detail)
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(6)
        .width(Length::Fill),
    )
    .padding(12)
    .width(Length::Fill)
    .height(Length::Fixed(126.0))
    .style(|_| ui::welcome_capability_style())
    .into()
}

fn welcome_sample_grid(width: f32) -> Element<'static, Message> {
    let columns = if width >= 960.0 {
        3
    } else if width >= 600.0 {
        2
    } else {
        1
    };
    let rows = featured_sample_definitions()
        .collect::<Vec<_>>()
        .chunks(columns)
        .map(|samples| {
            let mut cells = samples
                .iter()
                .copied()
                .map(welcome_sample_card)
                .collect::<Vec<Element<'static, Message>>>();
            while cells.len() < columns {
                cells.push(space::horizontal().width(Length::Fill).into());
            }
            Row::with_children(cells)
                .spacing(10)
                .width(Length::Fill)
                .into()
        })
        .collect::<Vec<Element<'static, Message>>>();
    Column::with_children(rows).spacing(10).into()
}

fn featured_sample_definitions() -> impl Iterator<Item = SampleDefinition> {
    SAMPLE_CATALOG
        .iter()
        .copied()
        .filter(|definition| definition.featured)
}

fn welcome_sample_library_entry(width: f32) -> Element<'static, Message> {
    let narrow = width < 620.0;
    let copy: Element<'static, Message> = Column::with_children(vec![
        text("浏览更多试用场景")
            .size(14)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .into(),
        text("按分类、规模、解决方案与拓扑筛选全部 21 个本地试用包。")
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ])
    .spacing(2)
    .width(Length::Fill)
    .into();
    let action: Element<'static, Message> = button(
        row![
            ui::icon(Icon::LayoutDashboard, 15.0, ui::PRIMARY),
            text(WELCOME_SAMPLE_LIBRARY_ACTION)
                .size(12)
                .font(ui::medium_font())
                .color(ui::PRIMARY),
            ui::icon(Icon::ChevronRight, 13.0, ui::PRIMARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::OpenSampleLibrary)
    .style(ui::secondary_toolbar_button_style)
    .padding([9, 12])
    .into();
    let content: Element<'static, Message> = if narrow {
        Column::with_children(vec![copy, action]).spacing(10).into()
    } else {
        row![copy, space::horizontal(), action]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
    };
    container(content)
        .padding(14)
        .width(Length::Fill)
        .style(|_| ui::welcome_capability_style())
        .into()
}

fn welcome_sample_card(definition: SampleDefinition) -> Element<'static, Message> {
    let tags = definition
        .tags
        .iter()
        .map(|tag| ui::badge(*tag, ui::SURFACE_SUBTLE, ui::TEXT_SECONDARY))
        .collect::<Vec<_>>();
    let content = Column::with_children(vec![
        row![
            container(ui::icon(sample_icon(definition.id), 17.0, ui::PRIMARY))
                .width(Length::Fixed(34.0))
                .height(Length::Fixed(34.0))
                .center_x(Length::Fixed(34.0))
                .center_y(Length::Fixed(34.0))
                .style(|_| ui::result_icon_style()),
            space::horizontal(),
            ui::icon(Icon::ChevronRight, 15.0, ui::TEXT_MUTED),
        ]
        .align_y(Alignment::Center)
        .into(),
        text(definition.title)
            .size(14)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        text(definition.summary)
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        Row::with_children(tags)
            .spacing(4)
            .align_y(Alignment::Center)
            .into(),
        text(format!(
            "{} 网元 · {} 链路",
            definition.nodes, definition.links
        ))
        .size(11)
        .font(ui::medium_font())
        .color(ui::TEXT_MUTED)
        .into(),
    ])
    .spacing(7)
    .width(Length::Fill);
    button(content)
        .on_press(Message::OpenSample(definition.id))
        .style(ui::welcome_card_style)
        .padding(14)
        .width(Length::Fill)
        .height(Length::Fixed(190.0))
        .into()
}

pub(super) fn sample_icon(sample: SampleId) -> Icon {
    match sample {
        SampleId::CampusWorkbench => Icon::Layers,
        SampleId::BranchSecurity => Icon::ShieldAlert,
        SampleId::EvpnDatacenter => Icon::GitBranch,
        SampleId::ProviderMplsWan => Icon::Globe,
        SampleId::SpineLeafDatacenter => Icon::Network,
        SampleId::CoreAccessComposites => Icon::Workflow,
        SampleId::MetroRing => Icon::Orbit,
        SampleId::SdWanHubSpoke => Icon::Split,
        SampleId::DualHubCampus => Icon::ArrowRightLeft,
        SampleId::IpBearerMesh => Icon::Waypoints,
        SampleId::AccessChain => Icon::Route,
        SampleId::WlanCampus => Icon::Radio,
        SampleId::CollapsedCoreCampus => Icon::Merge,
        SampleId::SecurityEdgeHa => Icon::Target,
        SampleId::CampusFabric => Icon::ListTree,
        SampleId::IpBearerDualHoming => Icon::Link,
        SampleId::MinimalCampus => Icon::CircleDot,
        SampleId::MixedEnterprise => Icon::Waypoints,
        SampleId::EnterpriseMesh => Icon::Globe,
        SampleId::Campus3000 => Icon::Gauge,
        SampleId::Campus10000 => Icon::Activity,
    }
}

fn top_bar(state: &AppState) -> Element<'_, Message> {
    let width = state.content_logical_size.width;
    let compact = width < 1200.0;
    let narrow = width < 960.0;
    let search = search_field(state, narrow);
    let search_area: Element<'_, Message> = container(search)
        .width(Length::Fixed(search_field_width(width)))
        .into();
    let view_control: Element<'_, Message> = if narrow {
        compact::view_picker(state)
    } else {
        view_switch(state, compact)
    };
    container(
        row![
            brand_section(state, compact, narrow),
            search_area,
            space::horizontal(),
            view_control,
            top_actions(state, compact, narrow),
        ]
        .spacing(if compact { 6.0 } else { 10.0 })
        .align_y(Alignment::Center),
    )
    .padding([8.0, 10.0])
    .height(Length::Fixed(TOP_BAR_HEIGHT))
    .width(Length::Fill)
    .style(|_| ui::top_bar_style())
    .into()
}

fn search_field_width(content_width: f32) -> f32 {
    if content_width < 960.0 {
        (content_width - 540.0).clamp(180.0, 300.0)
    } else if content_width < 1200.0 {
        300.0
    } else {
        384.0
    }
}

fn search_field_offset(content_width: f32) -> f32 {
    let compact = content_width < 1200.0;
    let narrow = content_width < 960.0;
    let brand_width = brand_section_width(compact, narrow);
    10.0 + brand_width + if compact { 6.0 } else { 10.0 }
}

fn brand_section_width(compact: bool, narrow: bool) -> f32 {
    if narrow {
        126.0
    } else if compact {
        168.0
    } else {
        214.0
    }
}

fn brand_mark_size(narrow: bool) -> f32 {
    if narrow {
        28.0
    } else {
        32.0
    }
}

fn brand_title_width(compact: bool, narrow: bool) -> f32 {
    brand_section_width(compact, narrow) - brand_mark_size(narrow) - BRAND_MARK_GAP
}

fn brand_badge_width(label: &str) -> f32 {
    label.chars().count() as f32 * 12.0 + BRAND_BADGE_HORIZONTAL_PADDING
}

fn brand_title_fixed_width(modified: bool, origin_label: Option<&str>) -> f32 {
    let mut fixed_width = 0.0;
    let mut fixed_items = 0;
    if modified {
        fixed_width += BRAND_STAR_SLOT_WIDTH;
        fixed_items += 1;
    }
    if let Some(label) = origin_label {
        fixed_width += brand_badge_width(label);
        fixed_items += 1;
    }
    fixed_width + fixed_items as f32 * BRAND_TITLE_GAP
}

fn brand_title_name_width(
    compact: bool,
    narrow: bool,
    modified: bool,
    origin_label: Option<&str>,
) -> f32 {
    (brand_title_width(compact, narrow) - brand_title_fixed_width(modified, origin_label)).max(0.0)
}

fn brand_name_budget(
    compact: bool,
    narrow: bool,
    modified: bool,
    origin_label: Option<&str>,
) -> usize {
    let available = brand_title_name_width(compact, narrow, modified, origin_label);
    let font_size = if narrow { 13.0 } else { 14.0 };
    ((available / font_size).floor() as usize).max(1)
}

fn brand_section(state: &AppState, compact: bool, narrow: bool) -> Element<'static, Message> {
    let origin_label = match state.scene_origin {
        Some(SceneOrigin::Builtin(BuiltinNetwork::Sample)) => Some("小样本"),
        Some(SceneOrigin::Builtin(_)) => Some("内置"),
        Some(SceneOrigin::Plugin) => Some("插件"),
        _ => None,
    };
    let network_name = state.network_name();
    let title_row = brand_title_row(&network_name, origin_label, state.modified, compact, narrow);
    let subtitle = if compact {
        None
    } else {
        let subtitle = state
            .plugin_parse_info
            .as_ref()
            .map(|info| {
                format!(
                    "{} v{} · {}",
                    info.plugin_name, info.plugin_version, info.input_source
                )
            })
            .or_else(|| {
                state
                    .scene
                    .as_ref()
                    .map(|scene| scene.snapshot().network_id.clone())
            })
            .unwrap_or_else(|| "本机离线工作台".to_owned());
        Some(
            text(truncate_chars(&subtitle, 32))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::None)
                .into(),
        )
    };
    let title_column = if let Some(subtitle) = subtitle {
        Column::with_children(vec![title_row, subtitle])
    } else {
        Column::with_children(vec![title_row])
    }
    .spacing(1)
    .width(Length::Fill);
    let mark_size = brand_mark_size(narrow);
    let mark = container(ui::icon(
        Icon::Network,
        if narrow { 16.0 } else { 18.0 },
        Color::WHITE,
    ))
    .width(Length::Fixed(mark_size))
    .height(Length::Fixed(mark_size))
    .center_x(Length::Fixed(mark_size))
    .center_y(Length::Fixed(mark_size))
    .style(|_| ui::brand_mark_primary_style());
    container(
        row![mark, title_column]
            .spacing(BRAND_MARK_GAP)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(brand_section_width(compact, narrow)))
    .clip(true)
    .into()
}

fn brand_title_row(
    network_name: &str,
    origin_label: Option<&str>,
    modified: bool,
    compact: bool,
    narrow: bool,
) -> Element<'static, Message> {
    let name_budget = brand_name_budget(compact, narrow, modified, origin_label);
    let network_name = truncate_chars(network_name, name_budget);
    let mut title_children: Vec<Element<'static, Message>> = vec![container(
        text(network_name)
            .size(if narrow { 13.0 } else { 14.0 })
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::None),
    )
    .width(Length::Fill)
    .clip(true)
    .into()];
    if modified {
        title_children.push(
            container(
                text("*")
                    .size(if narrow { 15.0 } else { 16.0 })
                    .font(ui::semibold_font())
                    .color(ui::DEGRADED),
            )
            .center_x(Length::Fixed(BRAND_STAR_SLOT_WIDTH))
            .into(),
        );
    }
    if let Some(label) = origin_label {
        title_children.push(ui::badge(label, ui::SELECTED_BG, ui::PRIMARY));
    }
    Row::with_children(title_children)
        .spacing(BRAND_TITLE_GAP)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}

fn view_switch(state: &AppState, compact: bool) -> Element<'static, Message> {
    let mut tabs = Vec::with_capacity(ViewMode::PRESETS.len());
    for view in ViewMode::PRESETS {
        let active = state.view_mode == view;
        let color = if active {
            Color::WHITE
        } else {
            ui::TEXT_SECONDARY
        };
        let content: Element<'static, Message> = if compact {
            text(view_label(view)).size(12).color(color).into()
        } else {
            row![
                ui::icon(view_icon(view), 13.0, color),
                text(view_label(view)).size(12).color(color),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        };
        tabs.push(
            button(content)
                .on_press(Message::SetView(view))
                .style(ui::view_tab_style(active))
                .padding([5, if compact { 6 } else { 8 }])
                .height(Length::Fixed(30.0))
                .into(),
        );
    }
    container(
        Row::with_children(tabs)
            .spacing(2)
            .align_y(Alignment::Center),
    )
    .padding(2)
    .style(|_| ui::segmented_group_style())
    .into()
}

fn search_field(state: &AppState, narrow: bool) -> Element<'_, Message> {
    search_field_with_shortcut(state, narrow, ui::shortcut_labels().search)
}

fn search_field_with_shortcut<'a>(
    state: &'a AppState,
    narrow: bool,
    shortcut: &'static str,
) -> Element<'a, Message> {
    let field: Element<'_, Message> = if state.workbench.search_focused {
        let clear: Element<'static, Message> = if state.workbench.query.is_empty() {
            space::horizontal().width(Length::Fixed(4.0)).into()
        } else {
            button(ui::icon(Icon::X, 13.0, ui::TEXT_SECONDARY))
                .on_press(Message::SearchDismiss)
                .style(ui::ghost_button_style)
                .padding([4, 5])
                .into()
        };
        let input: Element<'_, Message> =
            text_input("搜索网元、端口、链路或分组", &state.workbench.query)
                .id(SEARCH_INPUT_ID)
                .on_input(Message::SearchChanged)
                .on_submit(Message::SearchSubmit)
                .padding([0, 5])
                .size(13)
                .font(ui::ui_font())
                .width(Length::Fill)
                .style(ui::search_input_style)
                .into();
        container(
            row![
                ui::icon(Icon::Search, 15.0, ui::PRIMARY),
                SearchInputGuard::new(input),
                clear,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([0, 9])
        .height(Length::Fixed(36.0))
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .style(|_| ui::search_box_style(true))
        .into()
    } else {
        let has_query = !state.workbench.query.is_empty();
        let display = if has_query {
            state.workbench.query.clone()
        } else {
            "搜索网元、端口、链路或分组".to_owned()
        };
        let budget = search_text_budget(state.content_logical_size.width, narrow, shortcut);
        let mut content: Vec<Element<'static, Message>> = vec![
            ui::icon(
                Icon::Search,
                15.0,
                if has_query {
                    ui::TEXT
                } else {
                    ui::TEXT_SECONDARY
                },
            )
            .into(),
            container(
                text(truncate_chars(&display, budget))
                    .size(13)
                    .font(ui::medium_font())
                    .color(if has_query {
                        ui::TEXT
                    } else {
                        ui::TEXT_SECONDARY
                    })
                    .width(Length::Fill)
                    .wrapping(Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true)
            .into(),
        ];
        if !narrow {
            content.push(
                container(text(shortcut).size(12).color(ui::TEXT_SECONDARY))
                    .padding([2, 5])
                    .style(|_| ui::keycap_style())
                    .into(),
            );
        }
        let field = container(
            Row::with_children(content)
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .padding([0, 9])
        .height(Length::Fixed(36.0))
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .style(|_| ui::search_box_style(false));
        mouse_area(field).on_press(Message::SearchFocus).into()
    };
    PointerRegion::new(
        field,
        Message::KeepPointerRegion(PointerRegionKind::SearchInput),
    )
    .with_unhandled_message(Message::KeepPointerRegion(PointerRegionKind::Search))
    .into()
}

fn search_text_budget(content_width: f32, narrow: bool, shortcut: &str) -> usize {
    if narrow {
        return 14;
    }
    let chrome_width = 18.0 + 15.0 + 12.0;
    let keycap_width = shortcut.chars().count() as f32 * 7.0 + 10.0;
    let available = (search_field_width(content_width) - chrome_width - keycap_width).max(0.0);
    ((available / 13.0).floor() as usize).max(4)
}

fn top_actions(state: &AppState, compact: bool, narrow: bool) -> Element<'static, Message> {
    let shortcuts = ui::shortcut_labels();
    let narrow_button = if narrow { 30.0 } else { 34.0 };
    let open: Element<'static, Message> = if narrow {
        tooltip(
            button(ui::icon(Icon::FolderOpen, 15.0, Color::WHITE))
                .on_press_maybe(state.pending_layout.is_none().then_some(Message::OpenFile))
                .style(ui::primary_toolbar_button_style)
                .padding([6, 6])
                .width(Length::Fixed(narrow_button))
                .height(Length::Fixed(narrow_button)),
            tooltip_label(format!("打开信息包 {}", shortcuts.open_file)),
            tooltip::Position::Bottom,
        )
        .gap(6)
        .delay(Duration::from_millis(350))
        .into()
    } else {
        button(
            row![
                ui::icon(Icon::FolderOpen, 14.0, Color::WHITE),
                text("打开").size(13).color(Color::WHITE),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press_maybe(state.pending_layout.is_none().then_some(Message::OpenFile))
        .style(ui::primary_toolbar_button_style)
        .padding([6, 10])
        .height(Length::Fixed(34.0))
        .into()
    };

    let save: Element<'static, Message> = if compact {
        tooltip(
            button(ui::icon(Icon::FileText, 15.0, ui::TEXT_SECONDARY))
                .on_press_maybe(
                    (state.scene.is_some() && state.pending_layout.is_none())
                        .then_some(Message::SaveLayout),
                )
                .style(ui::secondary_toolbar_button_style)
                .padding(if narrow { [6, 6] } else { [8, 8] })
                .width(Length::Fixed(narrow_button))
                .height(Length::Fixed(narrow_button)),
            tooltip_label(format!("另存布局 {}", shortcuts.save_layout)),
            tooltip::Position::Bottom,
        )
        .gap(6)
        .delay(Duration::from_millis(350))
        .into()
    } else {
        button(
            row![
                ui::icon(Icon::FileText, 14.0, ui::TEXT_SECONDARY),
                text("另存布局").size(13).color(ui::TEXT),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press_maybe(
            (state.scene.is_some() && state.pending_layout.is_none())
                .then_some(Message::SaveLayout),
        )
        .style(ui::secondary_toolbar_button_style)
        .padding([6, 9])
        .height(Length::Fixed(34.0))
        .into()
    };

    let overlay = state.content_logical_size.width < 1200.0;
    let left_active = if overlay {
        state.workbench.drawer == Some(DrawerSide::Left)
    } else {
        state.left_panel_open
    };
    let right_active = if overlay {
        state.workbench.drawer == Some(DrawerSide::Right)
    } else {
        state.right_panel_open
    };
    let left_toggle = icon_tooltip_button(
        if left_active {
            Icon::PanelLeftClose
        } else {
            Icon::PanelLeftOpen
        },
        Message::ToggleLeftPanel,
        if left_active {
            "关闭网络侧栏"
        } else {
            "打开网络侧栏"
        },
        left_active,
        narrow_button,
    );
    let right_toggle = icon_tooltip_button(
        if right_active {
            Icon::PanelRightClose
        } else {
            Icon::PanelRightOpen
        },
        Message::ToggleRightPanel,
        if right_active {
            "关闭详情侧栏"
        } else {
            "打开详情侧栏"
        },
        right_active,
        narrow_button,
    );
    let plugin = plugin_toolbar_button(state, narrow_button);
    let mut children: Vec<Element<'static, Message>> = vec![open, save, plugin];
    if narrow {
        children.push(compact::diagnostics_button(state));
        children.push(space::horizontal().width(Length::Fixed(1.0)).into());
    }
    children.extend([left_toggle, right_toggle]);
    Row::with_children(children)
        .spacing(if narrow {
            2.0
        } else if compact {
            4.0
        } else {
            6.0
        })
        .align_y(Alignment::Center)
        .into()
}

fn tooltip_label(label: impl Into<String>) -> Element<'static, Message> {
    let label = label.into();
    container(text(label).size(12).color(Color::WHITE))
        .padding([4, 7])
        .style(|_| ui::tooltip_style())
        .into()
}

fn icon_tooltip_button(
    icon: Icon,
    message: Message,
    label: &'static str,
    active: bool,
    size: f32,
) -> Element<'static, Message> {
    tooltip(
        button(ui::icon(
            icon,
            15.0,
            if active {
                ui::PRIMARY
            } else {
                ui::TEXT_SECONDARY
            },
        ))
        .on_press(message)
        .style(if active {
            ui::toolbar_toggle_active_style
        } else {
            ui::secondary_toolbar_button_style
        })
        .padding(if size <= 30.0 { [6, 6] } else { [8, 8] })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size)),
        tooltip_label(label),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .delay(Duration::from_millis(350))
    .into()
}

fn plugin_toolbar_button(state: &AppState, size: f32) -> Element<'static, Message> {
    let active = state.plugin_ui.is_open();
    let color = if state.plugin_ui.has_failure_badge() {
        ui::DANGER
    } else if state.plugin_ui.has_warning_badge() {
        ui::DEGRADED
    } else if active {
        ui::PRIMARY
    } else {
        ui::TEXT_SECONDARY
    };
    let label = if state.plugin_ui.has_failure_badge() {
        "解析插件与采集导入 · 最近解析失败"
    } else if state.plugin_ui.has_warning_badge() {
        "解析插件与采集导入 · 有警告诊断"
    } else {
        "解析插件与采集导入"
    };
    tooltip(
        button(ui::icon(Icon::Workflow, 15.0, color))
            .on_press(Message::OpenPluginCenter)
            .style(if active {
                ui::toolbar_toggle_active_style
            } else {
                ui::secondary_toolbar_button_style
            })
            .padding(if size <= 30.0 { [6, 6] } else { [8, 8] })
            .width(Length::Fixed(size))
            .height(Length::Fixed(size)),
        tooltip_label(label),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .delay(Duration::from_millis(350))
    .into()
}

fn search_dropdown(state: &AppState) -> Option<Element<'_, Message>> {
    if !state.workbench.search_focused || state.workbench.query.trim().is_empty() {
        return None;
    }
    let width = search_field_width(state.content_logical_size.width);
    let mut children = Vec::<Element<'static, Message>>::new();
    let total = state.workbench.results.len();
    let page = state
        .workbench
        .search_page
        .min(total.saturating_sub(1).saturating_div(SEARCH_PAGE_SIZE));
    let start = page * SEARCH_PAGE_SIZE;
    let end = (start + SEARCH_PAGE_SIZE).min(total);
    children.push(
        row![
            text("搜索结果")
                .size(12)
                .font(ui::semibold_font())
                .color(ui::TEXT),
            space::horizontal(),
            text(if state.workbench.search_truncated {
                format!("前 {} 项", SEARCH_RESULT_LIMIT)
            } else {
                format!("{total} 项")
            })
            .size(12)
            .color(ui::TEXT_SECONDARY),
        ]
        .align_y(Alignment::Center)
        .into(),
    );
    children.push(ui::hairline());
    if total == 0 {
        children.push(
            container(
                Column::with_children(vec![
                    ui::icon(Icon::CircleAlert, 20.0, ui::TEXT_SECONDARY).into(),
                    text(format!(
                        "未找到“{}”",
                        truncate_chars(&state.workbench.query, 24)
                    ))
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .into(),
                    text("可尝试完整名称、对象 ID 或更短关键词。")
                        .size(12)
                        .color(ui::TEXT_SECONDARY)
                        .into(),
                ])
                .spacing(5)
                .align_x(Alignment::Center),
            )
            .padding([16, 10])
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .into(),
        );
    } else {
        for index in start..end {
            let Some(hit) = state.workbench.results.get(index) else {
                continue;
            };
            let selected = index == state.workbench.selected_result;
            children.push(
                button(
                    row![
                        container(ui::icon(
                            hit.kind.icon(),
                            14.0,
                            if selected {
                                ui::PRIMARY
                            } else {
                                ui::TEXT_SECONDARY
                            }
                        ))
                        .width(Length::Fixed(24.0))
                        .height(Length::Fixed(24.0))
                        .center_x(Length::Fixed(24.0))
                        .center_y(Length::Fixed(24.0))
                        .style(|_| ui::result_icon_style()),
                        Column::with_children(vec![
                            text(hit.title.clone())
                                .size(13)
                                .font(ui::medium_font())
                                .color(ui::TEXT)
                                .wrapping(Wrapping::None)
                                .into(),
                            text(truncate_chars(&hit.subtitle, 42))
                                .size(12)
                                .color(ui::TEXT_SECONDARY)
                                .wrapping(Wrapping::None)
                                .into(),
                        ])
                        .spacing(1)
                        .width(Length::Fill),
                        text(hit.kind.label()).size(12).color(ui::TEXT_SECONDARY),
                        ui::icon(Icon::ChevronRight, 13.0, ui::TEXT_SECONDARY),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SearchActivate(index))
                .style(ui::search_result_style(selected))
                .padding([7, 8])
                .width(Length::Fill)
                .into(),
            );
        }
    }
    if total > 0 {
        children.push(ui::hairline());
        let last_page = total.saturating_sub(1) / SEARCH_PAGE_SIZE;
        let page_controls = search_page_controls(page, last_page);
        children.push(
            row![
                text("↑↓ 选择 · Enter 定位 · Esc 关闭")
                    .size(12)
                    .color(ui::TEXT_SECONDARY),
                space::horizontal(),
                page_controls,
            ]
            .align_y(Alignment::Center)
            .into(),
        );
    }
    let dropdown = container(
        Column::with_children(children)
            .spacing(3)
            .width(Length::Fill),
    )
    .padding(10)
    .width(Length::Fixed(width))
    .style(|_| ui::search_dropdown_style());
    Some(
        PointerRegion::new(
            dropdown,
            Message::KeepPointerRegion(PointerRegionKind::Search),
        )
        .into(),
    )
}

fn search_page_controls(page: usize, last_page: usize) -> Element<'static, Message> {
    if last_page == 0 {
        return text("1 / 1").size(12).color(ui::TEXT_SECONDARY).into();
    }
    row![
        search_page_button(-1, page > 0),
        text(format!("{}/{}", page + 1, last_page + 1))
            .size(12)
            .color(ui::TEXT_SECONDARY),
        search_page_button(1, page < last_page),
    ]
    .spacing(3)
    .align_y(Alignment::Center)
    .into()
}

fn search_page_button(direction: isize, enabled: bool) -> Element<'static, Message> {
    let color = if enabled {
        ui::TEXT_SECONDARY
    } else {
        ui::TEXT_MUTED
    };
    let content: Element<'static, Message> = if direction < 0 {
        text(SEARCH_PREVIOUS_GLYPH).size(16).color(color).into()
    } else {
        ui::icon(Icon::ChevronRight, 12.0, color).into()
    };
    button(content)
        .on_press_maybe(enabled.then_some(Message::SearchPage(direction)))
        .style(ui::ghost_button_style)
        .padding([3, 5])
        .width(Length::Fixed(26.0))
        .into()
}

fn body(state: &AppState) -> Element<'_, Message> {
    let width = state.content_logical_size.width;
    if width >= 1200.0 {
        let mut children: Vec<Element<'_, Message>> = Vec::new();
        if state.left_panel_open {
            children.push(left_panel(state, false));
        }
        children.push(canvas_workspace(state));
        if state.right_panel_open {
            children.push(right_panel(state, false));
        }
        Row::with_children(children)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        let mut layers: Vec<Element<'_, Message>> = vec![canvas_workspace(state)];
        if let Some(side) = state.workbench.drawer {
            layers.push(
                button(space::horizontal())
                    .on_press(Message::CloseDrawer)
                    .style(ui::drawer_scrim_style)
                    .padding(0)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
            );
            let align = match side {
                DrawerSide::Left => Alignment::Start,
                DrawerSide::Right => Alignment::End,
            };
            let panel = match side {
                DrawerSide::Left => left_panel(state, true),
                DrawerSide::Right => right_panel(state, true),
            };
            layers.push(
                container(panel)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(align)
                    .style(|_| ui::drawer_layer_style())
                    .into(),
            );
        }
        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

fn canvas_workspace(state: &AppState) -> Element<'_, Message> {
    let mut layers: Vec<Element<'_, Message>> = vec![
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        topology_canvas(Arc::clone(&state.model)),
    ];

    if state.scene.is_some() {
        if !state.workbench.filter_panel_open {
            layers.push(overlay(
                controls::canvas_legend(state),
                Alignment::End,
                Alignment::End,
                Padding {
                    right: 12.0,
                    bottom: 60.0,
                    ..Padding::ZERO
                },
            ));
        }
        layers.push(overlay(
            zoom_controls(state),
            Alignment::End,
            Alignment::End,
            Padding {
                right: 12.0,
                bottom: 12.0,
                ..Padding::ZERO
            },
        ));
        if let Some(entry) = filters::canvas_filter_entry_anchor(state) {
            layers.push(entry);
        }
    }
    layers.push(overlay(
        controls::tool_shelf(state),
        Alignment::Start,
        Alignment::Start,
        Padding {
            top: 12.0,
            left: 12.0,
            ..Padding::ZERO
        },
    ));
    if let Some(panel) = controls::shortcuts_panel(state) {
        layers.push(overlay(
            panel,
            Alignment::Start,
            Alignment::Start,
            Padding {
                top: 58.0,
                left: 12.0,
                ..Padding::ZERO
            },
        ));
    }
    if state.has_temporary_return() && state.load_error.is_none() && !state.loading {
        layers.push(overlay(
            return_banner(state),
            Alignment::Center,
            Alignment::Start,
            Padding {
                top: 12.0,
                ..Padding::ZERO
            },
        ));
    }
    if let Some(filter_layer) = filters::canvas_filter_layer(state) {
        layers.push(filter_layer);
    }
    if !state.workbench.filter_panel_open && !state.filter_empty_intersection() {
        if let Some(view) = empty_view(state) {
            layers.push(overlay(
                empty_view_card(state, view),
                Alignment::Center,
                Alignment::Center,
                Padding::ZERO,
            ));
        }
    }
    if let Some(hint) = filter_empty_hint_layer(state) {
        layers.push(hint);
    }
    if let Some(loading) = loading_overlay(state) {
        layers.push(
            PointerRegion::blocking(overlay(
                loading,
                Alignment::Center,
                Alignment::Center,
                Padding::ZERO,
            ))
            .into(),
        );
    }
    if let Some(layout) = layout_task_overlay(state) {
        layers.push(
            PointerRegion::blocking(overlay(
                layout,
                Alignment::Center,
                Alignment::Center,
                Padding::ZERO,
            ))
            .into(),
        );
    }
    if let Some(error) = load_error_overlay(state) {
        layers.push(
            PointerRegion::blocking(overlay(
                error,
                Alignment::Center,
                Alignment::Start,
                Padding {
                    top: 12.0,
                    right: 12.0,
                    ..Padding::ZERO
                },
            ))
            .into(),
        );
    }
    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into()
}

fn overlay<'a>(
    content: Element<'a, Message>,
    align_x: Alignment,
    align_y: Alignment,
    padding: Padding,
) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(padding)
        .align_x(align_x)
        .align_y(align_y)
        .into()
}

fn loading_overlay(state: &AppState) -> Option<Element<'static, Message>> {
    if !state.loading {
        return None;
    }
    let label = if state.load_cancel_requested {
        "正在取消加载…".to_owned()
    } else {
        match state.load_request.as_ref() {
            Some(super::LoadRequest::Builtin(entry)) => {
                format!("正在载入 {}…", builtin_display_name(*entry))
            }
            Some(super::LoadRequest::File(path)) => {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("信息包");
                format!("正在读取 {name}…")
            }
            None => "正在载入…".to_owned(),
        }
    };
    let can_cancel = !state.load_cancel_requested
        && matches!(state.load_request, Some(super::LoadRequest::File(_)));
    let mut children: Vec<Element<'static, Message>> = vec![
        ui::icon(Icon::RefreshCw, 16.0, ui::PRIMARY).into(),
        text(label)
            .size(13)
            .font(ui::medium_font())
            .color(ui::TEXT)
            .into(),
    ];
    if can_cancel {
        children.push(space::horizontal().into());
        children.push(
            button(text("取消").size(12).color(ui::PRIMARY))
                .on_press(Message::CancelLoad)
                .style(ui::ghost_button_style)
                .padding([4, 8])
                .into(),
        );
    }
    Some(
        container(
            Row::with_children(children)
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(|_| ui::floating_card_style())
        .into(),
    )
}

fn layout_task_overlay(state: &AppState) -> Option<Element<'static, Message>> {
    let label = state.pending_layout_label()?;
    Some(
        container(
            row![
                ui::icon(Icon::RefreshCw, 16.0, ui::PRIMARY),
                text(format!("正在重排 · {label}…"))
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT),
                text("Esc 可取消").size(11).color(ui::TEXT_SECONDARY),
                space::horizontal(),
                button(text("取消").size(12).color(ui::PRIMARY))
                    .on_press(Message::CancelLayout)
                    .style(ui::ghost_button_style)
                    .padding([4, 8]),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(|_| ui::floating_card_style())
        .into(),
    )
}

fn load_error_overlay(state: &AppState) -> Option<Element<'static, Message>> {
    let error = state.load_error.as_ref()?;
    let mut children: Vec<Element<'static, Message>> = vec![row![
        ui::icon(Icon::CircleAlert, 17.0, ui::DANGER),
        text(format!("加载失败 · {}", error.code))
            .size(13)
            .font(ui::semibold_font())
            .color(ui::DANGER),
        space::horizontal(),
        button(ui::icon(Icon::X, 13.0, ui::TEXT_SECONDARY))
            .on_press(Message::DismissLoadError)
            .style(ui::ghost_button_style)
            .padding([4, 5]),
    ]
    .align_y(Alignment::Center)
    .into()];
    if let Some(source) = &error.source_path {
        children.push(
            text(format!("文件 {}", truncate_chars(source, 72)))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        );
    }
    if let Some(path) = &error.path {
        children.push(
            text(format!("位置 {path}"))
                .size(12)
                .font(ui::mono_font())
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        );
    }
    children.push(
        text(error.message.clone())
            .size(13)
            .color(ui::DANGER)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    );
    if state.retry_request.is_some() {
        children.push(
            row![
                button(text("重试").size(12).color(ui::PRIMARY))
                    .on_press(Message::RetryLoad)
                    .style(ui::secondary_toolbar_button_style)
                    .padding([5, 10]),
                text(retry_status_copy(state.scene.is_some()))
                    .size(12)
                    .color(ui::TEXT_SECONDARY),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        );
    }
    Some(
        container(
            Column::with_children(children)
                .spacing(6)
                .width(Length::Fill),
        )
        .padding(11)
        .width(Length::Fixed(
            (state.content_logical_size.width - 32.0).clamp(300.0, 560.0),
        ))
        .style(|_| ui::error_banner_style())
        .into(),
    )
}

fn retry_status_copy(has_scene: bool) -> &'static str {
    if has_scene {
        "当前网络保持不变"
    } else {
        "重试成功后将打开信息包"
    }
}

fn return_banner(state: &AppState) -> Element<'static, Message> {
    let (tag, action) = match state.temporary_return_kind() {
        Some(TemporaryReturnKind::AggregateDrill) => ("聚合放大", "返回聚合详情"),
        Some(TemporaryReturnKind::IncidentHop) => ("事故链路", "返回事故依据"),
        Some(TemporaryReturnKind::Navigation) => ("已选网元", "返回网元导航"),
        Some(TemporaryReturnKind::Locate) => ("已定位", "返回之前视图"),
        None => return space::horizontal().into(),
    };
    button(
        row![
            ui::icon(Icon::ArrowUp, 13.0, ui::PRIMARY),
            text(tag).size(12).font(ui::medium_font()).color(ui::TEXT),
            text(action).size(12).color(ui::PRIMARY),
            text("Esc").size(12).color(ui::TEXT_SECONDARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ReturnFromLocate)
    .style(ui::return_banner_style)
    .padding([7, 10])
    .into()
}

fn replacement_prompt(state: &AppState) -> Element<'static, Message> {
    let Some(pending) = state.pending_replacement.as_ref() else {
        return space::horizontal().into();
    };
    let (title, detail) = match &pending.destination {
        PendingDestination::File(path) => {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .map_or_else(|| path.display().to_string(), str::to_owned);
            (
                "打开其他网络前，是否保存当前布局？",
                format!(
                    "即将打开 “{}”。当前网络的位置修改尚未保存。",
                    truncate_chars(&name, 42)
                ),
            )
        }
        PendingDestination::Builtin(entry) => (
            "切换内置网络前，是否保存当前布局？",
            format!(
                "即将切换到 “{}”。当前网络的位置修改尚未保存。",
                builtin_display_name(*entry)
            ),
        ),
        PendingDestination::Plugin => {
            let (name, version, input) = state
                .pending_plugin_result
                .as_ref()
                .map(|success| {
                    (
                        success.plugin_name.as_str(),
                        success.plugin_version.to_string(),
                        success.input_source.as_str(),
                    )
                })
                .unwrap_or(("解析插件", "?".to_owned(), "采集输入"));
            (
                "提交插件解析结果前，是否保存当前布局？",
                format!(
                    "即将用 “{name} v{version}” 的解析结果替换当前网络（输入：{input}）。当前网络的位置修改尚未保存。"
                ),
            )
        }
        PendingDestination::Close => (
            "退出前，是否保存当前布局？",
            "当前网络的位置修改尚未保存，退出后将无法找回这些未保存的更改。".to_owned(),
        ),
    };
    let mut children: Vec<Element<'static, Message>> = vec![
        row![
            container(ui::icon(Icon::AlertTriangle, 18.0, ui::INCIDENT_ORANGE))
                .width(Length::Fixed(36.0))
                .height(Length::Fixed(36.0))
                .center_x(Length::Fixed(36.0))
                .center_y(Length::Fixed(36.0))
                .style(|_| ui::warning_icon_style()),
            Column::with_children(vec![
                text("未保存的布局更改")
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::INCIDENT_ORANGE)
                    .into(),
                text(title.to_owned())
                    .size(17)
                    .font(ui::semibold_font())
                    .color(ui::TEXT)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into(),
        text(detail)
            .size(13)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ];
    if let Some(error) = pending.error.as_ref() {
        children.push(
            container(
                text(error.clone())
                    .size(12)
                    .color(ui::DANGER)
                    .wrapping(Wrapping::WordOrGlyph),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(|_| ui::soft_note_style(true))
            .into(),
        );
    }
    children.push(ui::hairline());
    let save_label = if state.save_in_flight.is_some() {
        "正在保存…"
    } else {
        "保存后继续"
    };
    children.push(
        row![
            text(if state.save_in_flight.is_some() {
                "请等待保存完成；当前网络不会被替换。"
            } else {
                "保存未完成或取消时，当前网络保持不变。"
            })
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill),
            button(text("取消").size(12).color(ui::TEXT_SECONDARY))
                .on_press(Message::CancelPendingReplacement)
                .style(ui::ghost_button_style)
                .padding([7, 11]),
            button(text("放弃更改").size(12).color(ui::DANGER))
                .on_press_maybe(
                    state
                        .save_in_flight
                        .is_none()
                        .then_some(Message::DiscardChangesAndContinue)
                )
                .style(ui::danger_outline_button_style)
                .padding([7, 11]),
            button(text(save_label).size(12).color(Color::WHITE))
                .on_press_maybe(
                    state
                        .save_in_flight
                        .is_none()
                        .then_some(Message::SaveAndContinue),
                )
                .style(ui::primary_button_style)
                .padding([7, 12]),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into(),
    );
    PointerRegion::blocking(
        container(
            container(
                Column::with_children(children)
                    .spacing(14)
                    .width(Length::Fill),
            )
            .padding(20)
            .width(Length::Fixed(520.0))
            .style(|_| ui::modal_card_style()),
        )
        .padding(24)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| ui::modal_scrim_style()),
    )
    .into()
}

fn empty_view(state: &AppState) -> Option<ViewMode> {
    if state.scene.is_none() || state.view_mode == ViewMode::Comprehensive {
        return None;
    }
    let stats = state.projection.as_ref()?.stats();
    (stats.filtered_real_nodes == 0 && stats.filtered_real_links == 0).then_some(state.view_mode)
}

fn empty_view_card(state: &AppState, view: ViewMode) -> Element<'static, Message> {
    let counts = state
        .summary
        .as_ref()
        .map(|summary| summary.counts_for(view))
        .unwrap_or_default();
    PointerRegion::blocking(
        container(
            Column::with_children(vec![
                ui::icon(Icon::CircleAlert, 24.0, ui::TEXT_SECONDARY).into(),
                text(format!("{}视图暂无对象", view_label(view)))
                    .size(15)
                    .font(ui::semibold_font())
                    .color(ui::TEXT)
                    .into(),
                text(format!("网元 {} · 链路 {}", counts.nodes, counts.links))
                    .size(13)
                    .color(ui::TEXT_SECONDARY)
                    .into(),
                text(view_description(view))
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .into(),
                button(
                    row![
                        ui::icon(Icon::LayoutDashboard, 14.0, Color::WHITE),
                        text("切回综合视图").size(13).color(Color::WHITE),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SetView(ViewMode::Comprehensive))
                .style(ui::primary_button_style)
                .padding([7, 12])
                .into(),
            ])
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .padding(18)
        .width(Length::Fixed(340.0))
        .style(|_| ui::floating_card_style()),
    )
    .into()
}

fn filter_empty_hint_layer(state: &AppState) -> Option<Element<'static, Message>> {
    if !state.filter_empty_intersection()
        || state.workbench.filter_panel_open
        || state.workbench.shortcuts_open
        || state.workbench.drawer.is_some()
    {
        return None;
    }
    let top = if state.has_temporary_return() {
        FILTER_EMPTY_HINT_BELOW_RETURN_TOP
    } else {
        FILTER_EMPTY_HINT_TOP
    };
    Some(overlay(
        filter_empty_hint(state),
        Alignment::Start,
        Alignment::Start,
        Padding {
            top,
            left: FILTER_EMPTY_HINT_SIDE,
            right: FILTER_EMPTY_HINT_SIDE,
            ..Padding::ZERO
        },
    ))
}

fn filter_empty_hint(state: &AppState) -> Element<'static, Message> {
    let label = filter_empty_hint_text(state);
    PointerRegion::blocking(
        container(
            row![
                ui::icon(Icon::CircleAlert, 13.0, ui::DEGRADED),
                text(label)
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::None)
                    .width(Length::Fill),
                button(
                    text("恢复全部")
                        .size(11)
                        .font(ui::medium_font())
                        .color(ui::PRIMARY),
                )
                .on_press(Message::ClearFilters)
                .style(ui::ghost_button_style)
                .padding([3, 5]),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 7])
        .width(Length::Fill)
        .max_width(FILTER_EMPTY_HINT_MAX_WIDTH)
        .style(|_| ui::soft_note_style(false)),
    )
    .into()
}

fn filter_empty_hint_text(state: &AppState) -> String {
    let layer = filters::layer_mask_label(state.layers);
    let plane = filters::selected_plane_label(state).unwrap_or_else(|| "未选平面".to_owned());
    let canvas_width = state
        .canvas_logical_size
        .map_or(state.content_logical_size.width, |size| size.width);
    compact_empty_hint_label(&layer, &plane, canvas_width)
}

fn compact_empty_hint_label(layer: &str, plane: &str, canvas_width: f32) -> String {
    let available =
        (canvas_width - 2.0 * FILTER_EMPTY_HINT_SIDE).clamp(0.0, FILTER_EMPTY_HINT_MAX_WIDTH);
    let text_width = (available - FILTER_EMPTY_HINT_RESERVED_WIDTH).max(0.0);
    let max_chars = ((text_width / FILTER_EMPTY_HINT_CHAR_WIDTH).floor() as usize).max(1);
    let prefix = format!("{layer} × ");
    let suffix = " 无链路";
    let full = format!("{prefix}{plane}{suffix}");
    if full.chars().count() <= max_chars {
        return full;
    }
    let plane_budget = max_chars.saturating_sub(prefix.chars().count() + suffix.chars().count());
    if plane_budget >= 2 {
        return format!("{prefix}{}{suffix}", truncate_chars(plane, plane_budget));
    }
    truncate_chars(&full, max_chars)
}

fn zoom_controls(state: &AppState) -> Element<'static, Message> {
    let zoom = state
        .projection
        .as_ref()
        .map_or(0.0, |projection| projection.camera().zoom * 100.0);
    let zoom_out = icon_tooltip_button_compact(Icon::ZoomOut, Message::ZoomOut, "缩小");
    let zoom_in = icon_tooltip_button_compact(Icon::ZoomIn, Message::ZoomIn, "放大");
    let fit = icon_tooltip_button_compact(
        Icon::Maximize2,
        Message::FitSelection,
        "适应选区（无选区时适应全图）",
    );
    PointerRegion::blocking(
        container(
            row![
                zoom_out,
                button(
                    text(format!("{zoom:.0}%"))
                        .size(12)
                        .font(ui::medium_font())
                        .color(ui::TEXT)
                )
                .on_press(Message::Zoom100)
                .style(ui::ghost_button_style)
                .padding([6, 7])
                .height(Length::Fixed(30.0)),
                zoom_in,
                container(space::horizontal())
                    .width(Length::Fixed(1.0))
                    .height(Length::Fixed(18.0))
                    .style(|_: &Theme| ui::divider_style()),
                fit,
            ]
            .spacing(1)
            .align_y(Alignment::Center),
        )
        .padding(2)
        .style(|_| ui::floating_card_style()),
    )
    .into()
}

fn icon_tooltip_button_compact(
    icon: Icon,
    message: Message,
    label: &'static str,
) -> Element<'static, Message> {
    tooltip(
        button(ui::icon(icon, 14.0, ui::TEXT_SECONDARY))
            .on_press(message)
            .style(ui::ghost_button_style)
            .padding([7, 7])
            .width(Length::Fixed(30.0))
            .height(Length::Fixed(30.0)),
        tooltip_label(label),
        tooltip::Position::Top,
    )
    .gap(6)
    .delay(Duration::from_millis(300))
    .into()
}

fn status_bar(state: &AppState) -> Element<'_, Message> {
    let narrow = state.content_logical_size.width < 960.0;
    let left = status_left(state, narrow);
    let right = status_right(state, narrow);
    container(
        row![left, space::horizontal(), right]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([4, 10])
    .height(Length::Fixed(BOTTOM_BAR_HEIGHT))
    .width(Length::Fill)
    .style(|_| ui::status_bar_style())
    .into()
}

fn status_left(state: &AppState, narrow: bool) -> Element<'static, Message> {
    let Some(scene) = state.scene.as_ref() else {
        return text("网元 0 · 端口 0 · 链路 0 · 未选择")
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .into();
    };
    let snapshot = scene.snapshot();
    let (visible_nodes, visible_links) = state
        .projection
        .as_ref()
        .map(|projection| {
            let stats = projection.stats();
            (stats.visible_real_nodes, stats.visible_real_links)
        })
        .unwrap_or((0, 0));
    let selection = selection_short(state);
    let counts = if narrow {
        format!(
            "{} 网元 · {} 端口 · {} 链路 · 可见 {}/{} · {selection}",
            snapshot.nodes.len(),
            snapshot.ports.len(),
            snapshot.links.len(),
            visible_links,
            snapshot.links.len()
        )
    } else {
        format!(
            "网元 {} · 端口 {} · 链路 {}  ·  可见 {} 网元 / {} 链路  ·  {selection}",
            snapshot.nodes.len(),
            snapshot.ports.len(),
            snapshot.links.len(),
            visible_nodes,
            visible_links
        )
    };
    text(counts)
        .size(12)
        .color(ui::TEXT_SECONDARY)
        .wrapping(Wrapping::None)
        .into()
}

fn status_right(state: &AppState, narrow: bool) -> Element<'static, Message> {
    let zoom = state
        .projection
        .as_ref()
        .map_or(0.0, |projection| projection.camera().zoom * 100.0);
    let detail = state.projection.as_ref().map_or("自动", |projection| {
        detail_label(projection.stats().detail_level)
    });
    let simplification =
        if state.drag.is_some() || state.pan_gesture.is_some() || state.zoom_preview.is_some() {
            "交互中"
        } else {
            detail
        };
    let mut children: Vec<Element<'static, Message>> = Vec::new();
    if let Some(notice) = state.notice.as_ref() {
        let color = match notice.tone {
            NoticeTone::Neutral => ui::TEXT_SECONDARY,
            NoticeTone::Success => ui::NORMAL,
            NoticeTone::Danger => ui::DANGER,
        };
        children.push(
            text(truncate_chars(&notice.text, if narrow { 28 } else { 46 }))
                .size(12)
                .font(ui::medium_font())
                .color(color)
                .into(),
        );
    } else {
        let (label, color) = if state.loading {
            ("加载中".to_owned(), ui::PRIMARY)
        } else if state.load_error.is_some() {
            ("加载失败".to_owned(), ui::DANGER)
        } else if state.modified {
            ("已修改".to_owned(), ui::DEGRADED)
        } else {
            ("未修改".to_owned(), ui::TEXT_SECONDARY)
        };
        children.push(text(label).size(12).color(color).into());
    }
    if narrow {
        children.push(
            text(format!("CPU · {zoom:.0}%"))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .into(),
        );
    } else {
        children.push(
            text("CPU · 软件渲染")
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .into(),
        );
        children.push(
            text(format!("缩放 {zoom:.0}%"))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .into(),
        );
        children.push(
            text(format!("简化 {simplification}"))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .into(),
        );
    }
    Row::with_children(children)
        .spacing(if narrow { 6.0 } else { 10.0 })
        .align_y(Alignment::Center)
        .into()
}

fn selection_short(state: &AppState) -> String {
    let Some(scene) = state.scene.as_ref() else {
        return "未选择".to_owned();
    };
    let snapshot = scene.snapshot();
    let counts = state.selection_counts();
    match &state.selection {
        Selection::None => "未选择".to_owned(),
        Selection::Node { id } => snapshot
            .nodes
            .iter()
            .find(|node| node.id == *id)
            .map_or_else(
                || "已选网元".to_owned(),
                |node| {
                    let hidden = if counts.hidden > 0 {
                        format!(
                            " · 隐藏 {}{}",
                            counts.hidden,
                            state.hidden_selection_status_suffix()
                        )
                    } else {
                        String::new()
                    };
                    format!("已选 {}{hidden}", truncate_chars(&node.name, 12))
                },
            ),
        Selection::Link { id } => snapshot
            .links
            .iter()
            .find(|link| link.id == *id)
            .map_or_else(
                || "已选链路".to_owned(),
                |link| format!("已选 {}", truncate_chars(&link.name, 12)),
            ),
        Selection::Port { id, .. } => snapshot
            .ports
            .iter()
            .find(|port| port.id == *id)
            .map_or_else(
                || "已选端口".to_owned(),
                |port| format!("已选 {}", truncate_chars(&port.name, 12)),
            ),
        Selection::Nodes { ids } => format!(
            "已选 {} · 隐藏 {}{}",
            ids.len(),
            counts.hidden,
            state.hidden_selection_status_suffix()
        ),
        Selection::Group {
            name, member_ids, ..
        } => format!(
            "已选 {} · {} 台 · 隐藏 {}{}",
            truncate_chars(name, 12),
            member_ids.len(),
            counts.hidden,
            state.hidden_selection_status_suffix()
        ),
        Selection::Aggregate { member_ids, .. } => {
            format!("已选聚合 {} 项 · 隐藏 {}", member_ids.len(), counts.hidden)
        }
    }
}

fn detail_label(level: DetailLevel) -> &'static str {
    match level {
        DetailLevel::Overview => "概览",
        DetailLevel::Reduced => "简略",
        DetailLevel::Detailed => "标准",
        DetailLevel::Inspection => "精细",
    }
}

fn left_panel(state: &AppState, drawer: bool) -> Element<'static, Message> {
    let mut children = Vec::<Element<'static, Message>>::new();
    children.push(
        row![
            text("网络")
                .size(15)
                .font(ui::semibold_font())
                .color(ui::TEXT),
            space::horizontal(),
            if drawer {
                icon_button(Icon::X, Message::CloseDrawer, "关闭侧栏", 28.0)
            } else {
                space::horizontal().width(Length::Fixed(1.0)).into()
            },
        ]
        .align_y(Alignment::Center)
        .into(),
    );
    children.push(controls::current_package_card(state));

    let Some(summary) = state.summary.as_ref() else {
        children.push(ui::hairline());
        children.push(
            container(
                Column::with_children(vec![
                    text("载入拓扑后查看网络类型、异常与分组。")
                        .size(13)
                        .color(ui::TEXT_SECONDARY)
                        .wrapping(Wrapping::WordOrGlyph)
                        .into(),
                    text("也可将 .topo.json 直接拖入窗口。")
                        .size(12)
                        .color(ui::TEXT_SECONDARY)
                        .wrapping(Wrapping::WordOrGlyph)
                        .into(),
                ])
                .spacing(4),
            )
            .padding([8, 2])
            .into(),
        );
        return left_panel_shell(children);
    };

    children.push(ui::hairline());
    children.push(inspector::classification_summary(state, summary));
    children.push(inspector::anomalies_section(state, summary));
    children.push(ui::hairline());
    children.push(layout_section(state));
    children.push(ui::hairline());
    children.push(
        row![
            ui::icon(Icon::ListTree, 14.0, ui::TEXT_SECONDARY),
            text("网络分组")
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT),
            space::horizontal(),
            text(format!("{} 个", summary.group_tree.len()))
                .size(12)
                .color(ui::TEXT_SECONDARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
    );
    if summary.group_tree.is_empty() {
        children.push(
            text("当前信息包未定义分组。")
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .into(),
        );
    } else {
        children.push(group_tree(state, summary, sidebar_group_tree_height(state)));
    }

    left_panel_shell(children)
}

fn left_panel_shell(children: Vec<Element<'static, Message>>) -> Element<'static, Message> {
    let content = container(
        Column::with_children(children)
            .spacing(8)
            .width(Length::Fill),
    )
    .padding(10)
    .width(Length::Fill);
    container(
        scrollable(content)
            .id(SIDEBAR_SCROLL_ID)
            .direction(ScrollDirection::Vertical(sidebar_scrollbar()))
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fixed(LEFT_PANEL_WIDTH))
    .height(Length::Fill)
    .style(|_| ui::panel_style())
    .into()
}

fn sidebar_group_tree_height(state: &AppState) -> f32 {
    let visible_count = state.workbench.group_tree_visible_indices().len();
    let (start, end, _, _) = page_bounds(
        state,
        PanelPage::GroupTree,
        visible_count,
        GROUP_TREE_PAGE_SIZE,
    );
    let desired = end.saturating_sub(start).max(1) as f32 * GROUP_TREE_ROW_PITCH;
    let reserved = if state.content_logical_size.height < 600.0 {
        300.0
    } else {
        420.0
    };
    let maximum = (state.content_logical_size.height - reserved).clamp(GROUP_TREE_ROW_PITCH, 480.0);
    desired.min(maximum)
}

fn sidebar_scrollbar() -> Scrollbar {
    Scrollbar::new()
        .width(SIDEBAR_SCROLLBAR_WIDTH)
        .scroller_width(SIDEBAR_SCROLLBAR_SCROLLER_WIDTH)
        .margin(SIDEBAR_SCROLLBAR_MARGIN)
        .spacing(SIDEBAR_SCROLLBAR_SPACING)
}

fn layout_section(state: &AppState) -> Element<'static, Message> {
    let mut choices = Vec::with_capacity(LayoutMode::ALL.len());
    let enabled = state.pending_layout.is_none() && !state.plugin_ui.run_in_progress();
    for mode in LayoutMode::ALL {
        let active = state.layout_mode == mode;
        choices.push(
            button(
                container(
                    text(layout_label(mode))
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
            .on_press_maybe(enabled.then_some(Message::SetLayout(mode)))
            .style(ui::segment_style(active))
            .padding([5, 3])
            .width(Length::Fill)
            .into(),
        );
    }
    Column::with_children(vec![
        row![
            ui::icon(Icon::Waypoints, 14.0, ui::TEXT_SECONDARY),
            text("布局")
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT),
            space::horizontal(),
            history_button(
                Icon::Undo2,
                "撤销",
                state.geometry_history.can_undo(),
                Message::UndoGeometry,
            ),
            history_button(
                Icon::Redo2,
                "重做",
                state.geometry_history.can_redo(),
                Message::RedoGeometry,
            ),
        ]
        .align_y(Alignment::Center)
        .into(),
        Row::with_children(choices)
            .spacing(3)
            .width(Length::Fill)
            .into(),
        button(
            row![
                ui::icon(Icon::RefreshCw, 13.0, ui::PRIMARY),
                text("按方案重排")
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::PRIMARY),
                space::horizontal(),
                text("忽略原坐标").size(11).color(ui::TEXT_SECONDARY),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press_maybe(enabled.then_some(Message::RearrangeSolution))
        .style(ui::secondary_toolbar_button_style)
        .padding([5, 7])
        .width(Length::Fill)
        .into(),
    ])
    .spacing(6)
    .into()
}

fn history_button(
    icon: Icon,
    label: &'static str,
    enabled: bool,
    message: Message,
) -> Element<'static, Message> {
    let color = if enabled { ui::PRIMARY } else { ui::TEXT_MUTED };
    button(
        row![
            ui::icon(icon, 12.0, color),
            text(label).size(12).color(color),
        ]
        .spacing(3)
        .align_y(Alignment::Center),
    )
    .on_press_maybe(enabled.then_some(message))
    .style(ui::ghost_button_style)
    .padding([2, 4])
    .into()
}

pub(super) fn default_collapsed_groups(tree: &[GroupTreeEntry]) -> HashSet<String> {
    if tree.len() <= GROUP_TREE_COLLAPSE_THRESHOLD {
        return HashSet::new();
    }
    tree.iter()
        .filter(|entry| entry.child_count > 0)
        .map(|entry| entry.id.clone())
        .collect()
}

pub(super) fn visible_group_tree_indices(
    tree: &[GroupTreeEntry],
    collapsed_groups: &HashSet<String>,
) -> Vec<usize> {
    tree.iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            (!entry
                .ancestors
                .iter()
                .any(|ancestor| collapsed_groups.contains(ancestor)))
            .then_some(index)
        })
        .collect()
}

fn compact_group_name(name: &str, id: &str) -> String {
    let source = if name.trim().is_empty() { id } else { name };
    let chars = source.chars().collect::<Vec<_>>();
    if chars.len() <= GROUP_TREE_NAME_CHARS {
        return source.to_owned();
    }
    let suffix_chars = (GROUP_TREE_NAME_CHARS * 2 / 3).max(1);
    let prefix_chars = GROUP_TREE_NAME_CHARS
        .saturating_sub(suffix_chars + 1)
        .max(1);
    let mut label = chars[..prefix_chars].iter().collect::<String>();
    label.push('…');
    label.extend(&chars[chars.len() - suffix_chars..]);
    label
}

fn group_tree(
    state: &AppState,
    summary: &NetworkSummary,
    viewport_height: f32,
) -> Element<'static, Message> {
    let visible = state.workbench.group_tree_visible_indices();
    let (start, end, page, pages) = page_bounds(
        state,
        PanelPage::GroupTree,
        visible.len(),
        GROUP_TREE_PAGE_SIZE,
    );
    let mut rows = Vec::with_capacity(end.saturating_sub(start));
    for index in visible[start..end].iter().copied() {
        let entry = &summary.group_tree[index];
        let collapsed = state.collapsed_groups.contains(&entry.id);
        let selected = matches!(
            &state.selection,
            Selection::Group { id, .. } if id == &entry.id
        );
        let indent = (entry.depth as f32 * GROUP_TREE_INDENT_STEP).min(GROUP_TREE_MAX_INDENT);
        let toggle: Element<'static, Message> = if entry.child_count > 0 {
            button(ui::icon(
                if collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                13.0,
                ui::TEXT_SECONDARY,
            ))
            .on_press(Message::ToggleGroup(entry.id.clone()))
            .style(ui::ghost_button_style)
            .padding([4, 4])
            .width(Length::Fixed(24.0))
            .height(Length::Fixed(GROUP_TREE_ROW_HEIGHT))
            .into()
        } else {
            container(space::horizontal())
                .width(Length::Fixed(24.0))
                .into()
        };
        let label = button(
            row![
                space::horizontal().width(Length::Fixed(indent)),
                ui::icon(
                    if entry.child_count > 0 {
                        Icon::Layers
                    } else {
                        Icon::ListTree
                    },
                    13.0,
                    if selected {
                        ui::PRIMARY
                    } else {
                        ui::TEXT_SECONDARY
                    }
                ),
                text(compact_group_name(&entry.name, &entry.id))
                    .size(12)
                    .font(if selected {
                        ui::medium_font()
                    } else {
                        ui::ui_font()
                    })
                    .color(if selected { ui::PRIMARY } else { ui::TEXT })
                    .wrapping(Wrapping::None),
                space::horizontal(),
                text(format!("{}", entry.descendant_nodes))
                    .size(12)
                    .color(if selected {
                        ui::PRIMARY
                    } else {
                        ui::TEXT_SECONDARY
                    }),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SelectGroup(entry.id.clone()))
        .style(ui::list_button_style(selected))
        .padding([3, 3])
        .height(Length::Fixed(GROUP_TREE_ROW_HEIGHT))
        .width(Length::Fill);
        rows.push(
            row![toggle, label]
                .spacing(1)
                .align_y(Alignment::Center)
                .into(),
        );
    }
    let list = scrollable(
        container(Column::with_children(rows).spacing(1).width(Length::Fill))
            .padding(Padding::ZERO.right(GROUP_TREE_SCROLLBAR_CLEARANCE)),
    )
    .id(GROUP_TREE_SCROLL_ID)
    .direction(ScrollDirection::Vertical(sidebar_scrollbar()))
    .height(Length::Fixed(viewport_height))
    .width(Length::Fill)
    .on_scroll(|viewport| Message::GroupTreeScrolled(viewport.absolute_offset().y));
    let mut children = vec![list.into()];
    if let Some(pager) = pager_row(
        state,
        PanelPage::GroupTree,
        visible.len(),
        page,
        pages,
        GROUP_TREE_PAGE_SIZE,
    ) {
        children.push(pager);
    }
    Column::with_children(children)
        .spacing(4)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn icon_button(
    icon: Icon,
    message: Message,
    label: &'static str,
    size: f32,
) -> Element<'static, Message> {
    tooltip(
        button(ui::icon(icon, 14.0, ui::TEXT_SECONDARY))
            .on_press(message)
            .style(ui::ghost_button_style)
            .padding(6)
            .width(Length::Fixed(size))
            .height(Length::Fixed(size)),
        tooltip_label(label),
        tooltip::Position::Bottom,
    )
    .gap(5)
    .delay(Duration::from_millis(300))
    .into()
}

fn status_bg(status: Status) -> Color {
    match status {
        Status::Up => Color::from_rgb8(232, 246, 239),
        Status::Down => Color::from_rgb8(253, 238, 239),
        Status::Degraded => Color::from_rgb8(255, 244, 223),
        Status::Unknown => Color::from_rgb8(239, 243, 247),
    }
}

fn status_text(status: Status) -> &'static str {
    match status {
        Status::Up => "正常",
        Status::Down => "中断",
        Status::Degraded => "劣化",
        Status::Unknown => "未知",
    }
}

fn tier_label(raw: &str) -> &'static str {
    match raw.to_ascii_lowercase().as_str() {
        "core" => "核心",
        "aggregation" | "distribution" | "aggregate" => "汇聚",
        "access" => "接入",
        _ => "未分层",
    }
}

fn layer_label_cn(layer: Layer) -> &'static str {
    match layer {
        Layer::Physical => "物理",
        Layer::L2 => "L2",
        Layer::L3 => "L3",
    }
}

fn link_icon(layer: Layer) -> Icon {
    match layer {
        Layer::Physical => Icon::Cable,
        Layer::L2 => Icon::Split,
        Layer::L3 => Icon::Radio,
    }
}

fn direction_label(direction: Direction) -> &'static str {
    match direction {
        Direction::Forward => "单向",
        Direction::Both => "双向",
    }
}

fn layout_label(mode: LayoutMode) -> &'static str {
    match mode {
        LayoutMode::Auto => "自动",
        LayoutMode::Hierarchical => "分层",
        LayoutMode::Circular => "环形",
        LayoutMode::Original => "原始",
    }
}

fn view_label(view: ViewMode) -> &'static str {
    match view {
        ViewMode::Comprehensive => "综合",
        ViewMode::Physical => "物理",
        ViewMode::L2 => "L2",
        ViewMode::L3 => "L3",
        ViewMode::Logical => "逻辑",
        ViewMode::PhysicalL2 => "物理+L2",
        ViewMode::PhysicalL3 => "物理+L3",
    }
}

fn view_icon(view: ViewMode) -> Icon {
    match view {
        ViewMode::Comprehensive => Icon::LayoutDashboard,
        ViewMode::Physical => Icon::Cable,
        ViewMode::L2 => Icon::Split,
        ViewMode::L3 => Icon::Radio,
        ViewMode::Logical => Icon::Workflow,
        ViewMode::PhysicalL2 | ViewMode::PhysicalL3 => Icon::Layers,
    }
}

fn view_description(view: ViewMode) -> &'static str {
    match view {
        ViewMode::Comprehensive => "跨物理、L2、L3 与逻辑关系总览",
        ViewMode::Physical => "仅查看物理设备与物理链路",
        ViewMode::L2 => "查看二层交换网与二层链路",
        ViewMode::L3 => "查看三层路由网与三层链路",
        ViewMode::Logical => "查看业务逻辑关系与承载",
        ViewMode::PhysicalL2 => "同时查看物理与二层对象和链路",
        ViewMode::PhysicalL3 => "同时查看物理与三层对象和链路",
    }
}

fn network_kind_label(kind: NetworkKind) -> &'static str {
    match kind {
        NetworkKind::LayeredCampus => "分层园区网",
        NetworkKind::SpineLeaf => "叶脊网络",
        NetworkKind::Ring => "环形网络",
        NetworkKind::HubSpoke => "星型汇聚网",
        NetworkKind::Mesh => "网状网络",
        NetworkKind::Chain => "链式网络",
        NetworkKind::Mixed => "混合网络",
    }
}

fn network_kind_icon(kind: NetworkKind) -> Icon {
    match kind {
        NetworkKind::LayeredCampus => Icon::Layers,
        NetworkKind::SpineLeaf => Icon::GitBranch,
        NetworkKind::Ring => Icon::CircleDot,
        NetworkKind::HubSpoke => Icon::Target,
        NetworkKind::Mesh => Icon::Waypoints,
        NetworkKind::Chain => Icon::Link,
        NetworkKind::Mixed => Icon::Merge,
    }
}

fn right_panel(state: &AppState, drawer: bool) -> Element<'static, Message> {
    let mut tabs: Vec<Element<'static, Message>> = Vec::new();
    for (tab, label, icon) in [
        (RightTab::Details, "详情", Icon::FileText),
        (RightTab::Relations, "关系", Icon::Route),
        (RightTab::Incident, "事故", Icon::Siren),
    ] {
        let active = state.right_tab == tab;
        tabs.push(
            button(
                row![
                    ui::icon(
                        icon,
                        13.0,
                        if active {
                            ui::PRIMARY
                        } else {
                            ui::TEXT_SECONDARY
                        }
                    ),
                    text(label)
                        .size(13)
                        .font(if active {
                            ui::semibold_font()
                        } else {
                            ui::medium_font()
                        })
                        .color(if active {
                            ui::PRIMARY
                        } else {
                            ui::TEXT_SECONDARY
                        }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .on_press(Message::SelectRightTab(tab))
            .style(ui::right_tab_style(active))
            .padding([7, 5])
            .width(Length::Fill)
            .into(),
        );
    }
    let mut tab_children = tabs;
    if drawer {
        tab_children.push(icon_button(Icon::X, Message::CloseDrawer, "关闭侧栏", 30.0));
    }
    let content: Element<'static, Message> = match state.right_tab {
        RightTab::Details => details_panel(state),
        RightTab::Relations => relations::panel(state),
        RightTab::Incident => incident::panel(state),
    };
    container(
        Column::with_children(vec![
            container(
                Row::with_children(tab_children)
                    .spacing(3)
                    .width(Length::Fill),
            )
            .padding([6, 8])
            .width(Length::Fill)
            .style(|_| ui::right_tabs_style())
            .into(),
            ui::hairline(),
            scrollable(container(content).padding([10, 10]).width(Length::Fill))
                .id(RIGHT_PANEL_SCROLL_ID)
                .height(Length::Fill)
                .width(Length::Fill)
                .into(),
        ])
        .spacing(0),
    )
    .width(Length::Fixed(RIGHT_PANEL_WIDTH))
    .height(Length::Fill)
    .style(|_| ui::panel_style())
    .into()
}

fn details_panel(state: &AppState) -> Element<'static, Message> {
    let mut children = Vec::<Element<'static, Message>>::new();
    if let Some(error) = state.load_error.as_ref() {
        children.push(load_error_inline(state, error));
    }
    if let Some(return_action) = navigation::return_action(state) {
        children.push(return_action);
    }
    let Some(scene) = state.scene.as_ref() else {
        children.push(empty_details_card(None));
        return Column::with_children(children).spacing(10).into();
    };
    let snapshot = scene.snapshot();
    match &state.selection {
        Selection::None => children.push(overview_details(state, scene)),
        Selection::Node { id } => {
            if let Some(index) = scene.node_index(id) {
                if let Some(node) = snapshot.nodes.get(index as usize) {
                    children.push(node_details(state, scene, index, node));
                }
            } else {
                children.push(empty_details_card(Some("对象已不在当前网络")));
            }
        }
        Selection::Link { id } => {
            if let Some(index) = scene.link_index(id) {
                if let Some(link) = snapshot.links.get(index as usize) {
                    children.push(link_details(state, scene, index, link));
                }
            } else {
                children.push(empty_details_card(Some("对象已不在当前网络")));
            }
        }
        Selection::Port { id, .. } => {
            if let Some(index) = scene.port_index(id) {
                if let Some(port) = snapshot.ports.get(index as usize) {
                    children.push(port_details(state, scene, index, port));
                }
            } else {
                children.push(empty_details_card(Some("对象已不在当前网络")));
            }
        }
        Selection::Group {
            id,
            name,
            member_ids,
        } => {
            children.push(group_details(state, id, name, member_ids));
        }
        Selection::Aggregate { member_ids, .. } => {
            children.push(aggregate_details(state, member_ids));
        }
        Selection::Nodes { ids } => {
            children.push(nodes_details(state, ids));
        }
    }
    Column::with_children(children).spacing(10).into()
}

fn load_error_inline(state: &AppState, error: &super::UiError) -> Element<'static, Message> {
    let mut children = vec![row![
        ui::icon(Icon::CircleAlert, 16.0, ui::DANGER),
        text(format!("加载失败 · {}", error.code))
            .size(13)
            .font(ui::semibold_font())
            .color(ui::DANGER),
        space::horizontal(),
        button(ui::icon(Icon::X, 12.0, ui::TEXT_SECONDARY))
            .on_press(Message::DismissLoadError)
            .style(ui::ghost_button_style)
            .padding([3, 4]),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()];
    if let Some(source) = &error.source_path {
        children.push(
            text(format!("文件 {}", truncate_chars(source, 40)))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        );
    }
    if let Some(path) = &error.path {
        children.push(
            text(format!("位置 {path}"))
                .size(12)
                .font(ui::mono_font())
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        );
    }
    children.push(
        text(error.message.clone())
            .size(12)
            .color(ui::DANGER)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    );
    if state.retry_request.is_some() {
        children.push(
            button(text("重试加载").size(12).color(ui::PRIMARY))
                .on_press(Message::RetryLoad)
                .style(ui::secondary_toolbar_button_style)
                .padding([5, 9])
                .into(),
        );
    }
    container(
        Column::with_children(children)
            .spacing(5)
            .width(Length::Fill),
    )
    .padding(10)
    .width(Length::Fill)
    .style(|_| ui::error_banner_style())
    .into()
}

fn overview_details(state: &AppState, scene: &Scene) -> Element<'static, Message> {
    let snapshot = scene.snapshot();
    let mut children = vec![object_header(
        Icon::Globe,
        "全网概览",
        "选择对象查看详情、关系与影响",
        None,
    )];
    let stats = Row::with_children(vec![
        overview_stat("网元", snapshot.nodes.len(), "台", ui::PRIMARY),
        overview_stat("端口", snapshot.ports.len(), "个", ui::TEXT_SECONDARY),
        overview_stat("链路", snapshot.links.len(), "条", ui::INCIDENT_ORANGE),
        overview_stat("分组", snapshot.groups.len(), "个", ui::NORMAL),
    ])
    .spacing(6)
    .width(Length::Fill);
    children.push(stats.into());
    if let Some(aggregate_hint) = overview_aggregate_hint(state) {
        children.push(muted_note(aggregate_hint));
    }
    if let Some(summary) = state.summary.as_ref() {
        if let Some(datacom) = inspector::datacom_overview_section(scene, summary) {
            children.push(ui::hairline());
            children.push(datacom);
        }
    }
    if let Some(navigation) = navigation::section(state) {
        children.push(ui::hairline());
        children.push(navigation);
    }
    children.push(ui::hairline());
    children.push(link_layer_overview(state, snapshot));
    children.push(ui::hairline());
    children.push(detail_kv("当前视图", view_label(state.view_mode)));
    children.push(detail_kv("布局", layout_label(state.layout_mode)));
    let issues = inspector::overview_issues(state, scene);
    if !issues.is_empty() {
        children.push(ui::hairline());
        children.extend(issues);
    }
    container(
        Column::with_children(children)
            .spacing(8)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .into()
}

fn overview_aggregate_hint(state: &AppState) -> Option<String> {
    let aggregate_count = state.projection.as_ref()?.stats().visible_aggregates;
    (aggregate_count > 0).then(|| format!("聚合点 {aggregate_count} 个 · 单击看成员，双击放大"))
}

fn link_layer_overview(state: &AppState, _snapshot: &Snapshot) -> Element<'static, Message> {
    filters::filter_sections(state)
}

fn overview_stat(
    label: &'static str,
    count: usize,
    unit: &'static str,
    color: Color,
) -> Element<'static, Message> {
    container(
        Column::with_children(vec![
            text(format!("{count}"))
                .size(17)
                .font(ui::semibold_font())
                .color(color)
                .into(),
            text(format!("{label} · {unit}"))
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .into(),
        ])
        .spacing(1)
        .align_x(Alignment::Center),
    )
    .padding([6, 3])
    .width(Length::Fill)
    .style(|_| ui::stat_tile_style())
    .into()
}

fn node_details(
    state: &AppState,
    scene: &Scene,
    node_index: topo_core::NodeIndex,
    node: &topo_core::Node,
) -> Element<'static, Message> {
    let snapshot = scene.snapshot();
    let mut children = vec![
        object_header(
            Icon::Monitor,
            node.name.clone(),
            format!("网元 · {}", node.id),
            Some(node.status),
        ),
        selection_actions(true, &node.name),
        ui::hairline(),
        detail_kv("状态", status_text(node.status).to_owned()),
    ];
    children.extend(inspector::render_fact_rows(inspector::node_fact_rows(
        scene, node_index,
    )));
    let group = node
        .group_id
        .as_ref()
        .and_then(|id| snapshot.groups.iter().find(|group| group.id == *id));
    if let Some(group) = group {
        children.push(detail_kv("分组", group.name.clone()));
        children.push(
            button(
                row![
                    ui::icon(Icon::ListTree, 13.0, ui::TEXT_SECONDARY),
                    text("在分组中查看").size(12).color(ui::TEXT),
                    space::horizontal(),
                    ui::icon(Icon::ChevronRight, 12.0, ui::TEXT_SECONDARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Locate(FocusTarget::Group(group.id.clone())))
            .style(ui::list_button_style(false))
            .padding([5, 6])
            .width(Length::Fill)
            .into(),
        );
    } else {
        children.push(detail_kv("分组", "未分组"));
    }
    let layers = node
        .layers
        .iter()
        .map(layer_label_cn)
        .collect::<Vec<_>>()
        .join(" · ");
    children.push(detail_kv("图层", layers));
    let redundancy_total = inspector::redundancy_instance_count(scene, node_index);
    if redundancy_total == 0 {
        children.push(detail_kv("冗余关系", "未声明"));
    } else {
        children.push(section_line("冗余关系", format!("{redundancy_total} 组")));
        let (_, _, instance_page, instance_pages) = page_bounds(
            state,
            PanelPage::NodeRedundancy,
            redundancy_total,
            REDUNDANCY_INSTANCE_PAGE_SIZE,
        );
        children.extend(pager_row(
            state,
            PanelPage::NodeRedundancy,
            redundancy_total,
            instance_page,
            instance_pages,
            REDUNDANCY_INSTANCE_PAGE_SIZE,
        ));
        let partner_total = inspector::redundancy_partner_count(scene, node_index, instance_page);
        let partner_page_size = inspector::REDUNDANCY_PARTNER_PAGE_SIZE;
        let (partner_start, partner_end, partner_page, partner_pages) = page_bounds(
            state,
            PanelPage::NodeRedundancyPartners,
            partner_total,
            partner_page_size,
        );
        if let Some(card) = inspector::redundancy_card_page(
            scene,
            node_index,
            instance_page,
            partner_start,
            partner_end,
        ) {
            children.push(inspector::render_redundancy_card(card, instance_page));
        }
        children.extend(pager_row(
            state,
            PanelPage::NodeRedundancyPartners,
            partner_total,
            partner_page,
            partner_pages,
            partner_page_size,
        ));
    }

    let ports = scene.network_index().ports_for_node(node_index);
    children.push(section_line("端口", format!("{} 个", ports.len())));
    if ports.is_empty() {
        children.push(muted_note("该网元没有端口记录"));
    } else {
        let key = PanelPage::NodePorts;
        let (start, end, page, pages) = page_bounds(state, key, ports.len(), PANEL_PAGE_SIZE);
        for port_index in &ports[start..end] {
            if let Some(port) = snapshot.ports.get(*port_index as usize) {
                children.push(port_target_button(port));
            }
        }
        children.extend(pager_row(
            state,
            key,
            ports.len(),
            page,
            pages,
            PANEL_PAGE_SIZE,
        ));
    }
    Column::with_children(children).spacing(7).into()
}

fn port_target_button(port: &topo_core::Port) -> Element<'static, Message> {
    button(
        row![
            ui::icon(Icon::Cable, 14.0, ui::status_color(port.status)),
            text(port.name.clone())
                .size(13)
                .font(ui::medium_font())
                .color(ui::TEXT)
                .wrapping(Wrapping::None),
            space::horizontal(),
            ui::badge(
                status_text(port.status),
                status_bg(port.status),
                ui::status_color(port.status)
            ),
            ui::icon(Icon::LocateFixed, 12.0, ui::TEXT_SECONDARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Locate(FocusTarget::Port(port.id.clone())))
    .style(ui::list_button_style(false))
    .padding([5, 6])
    .width(Length::Fill)
    .into()
}

fn link_details(
    state: &AppState,
    scene: &Scene,
    link_index: topo_core::LinkIndex,
    link: &topo_core::Link,
) -> Element<'static, Message> {
    let snapshot = scene.snapshot();
    let mut children = vec![
        object_header(
            link_icon(link.layer),
            link.name.clone(),
            format!("链路 · {} · {}", layer_label_cn(link.layer), link.id),
            Some(link.status),
        ),
        selection_actions(true, &link.name),
        ui::hairline(),
        detail_kv("图层", layer_label_cn(link.layer).to_owned()),
        detail_kv("方向", direction_label(link.direction).to_owned()),
        detail_kv("状态", status_text(link.status).to_owned()),
    ];
    children.extend(inspector::render_fact_rows(inspector::link_fact_rows(
        scene, link_index,
    )));

    children.push(section_line("源端 / 宿端", String::new()));
    let (source, target) = link_endpoints(scene, link_index);
    children.push(endpoint_block("源端", source));
    children.push(endpoint_block("宿端", target));

    let index = scene.network_index();
    let supports = index.supports_of(link_index);
    children.push(section_line("依赖支撑", format!("{} 条", supports.len())));
    if supports.is_empty() {
        children.push(muted_note("未声明可解析的依赖支撑链路"));
    } else {
        let key = PanelPage::LinkSupports;
        let (start, end, page, pages) = page_bounds(state, key, supports.len(), PANEL_PAGE_SIZE);
        for support_index in &supports[start..end] {
            if let Some(support) = snapshot.links.get(*support_index as usize) {
                children.push(link_target_button(
                    support.name.clone(),
                    format!(
                        "{} · {} · {}",
                        support.id,
                        layer_label_cn(support.layer),
                        status_text(support.status)
                    ),
                    FocusTarget::Link(support.id.clone()),
                    support.status,
                ));
            }
        }
        children.extend(pager_row(
            state,
            key,
            supports.len(),
            page,
            pages,
            PANEL_PAGE_SIZE,
        ));
    }

    let carriers = index.supported_by(link_index);
    children.push(section_line("反向承载", format!("{} 条", carriers.len())));
    if carriers.is_empty() {
        children.push(muted_note("当前没有链路声明依赖此对象"));
    } else {
        let key = PanelPage::LinkCarriers;
        let (start, end, page, pages) = page_bounds(state, key, carriers.len(), PANEL_PAGE_SIZE);
        for carrier_index in &carriers[start..end] {
            if let Some(carrier) = snapshot.links.get(*carrier_index as usize) {
                children.push(link_target_button(
                    carrier.name.clone(),
                    format!(
                        "{} · {} · {}",
                        carrier.id,
                        layer_label_cn(carrier.layer),
                        status_text(carrier.status)
                    ),
                    FocusTarget::Link(carrier.id.clone()),
                    carrier.status,
                ));
            }
        }
        children.extend(pager_row(
            state,
            key,
            carriers.len(),
            page,
            pages,
            PANEL_PAGE_SIZE,
        ));
    }
    Column::with_children(children).spacing(7).into()
}

#[derive(Clone)]
struct EndpointView {
    node_id: Option<String>,
    node_name: String,
    node_status: Status,
    ports: Vec<(String, String, Status)>,
}

fn link_endpoints(scene: &Scene, link_index: topo_core::LinkIndex) -> (EndpointView, EndpointView) {
    let snapshot = scene.snapshot();
    let edge = scene.network_index().link_edges.get(link_index as usize);
    let port_view = |port_index: topo_core::PortIndex| {
        snapshot
            .ports
            .get(port_index as usize)
            .map(|port| (port.id.clone(), port.name.clone(), port.status))
            .into_iter()
            .collect::<Vec<_>>()
    };
    let source_ports = edge
        .map(|edge| port_view(edge.source_port))
        .unwrap_or_default();
    let target_ports = edge
        .map(|edge| port_view(edge.target_port))
        .unwrap_or_default();
    let endpoint = |node_index: Option<topo_core::NodeIndex>,
                    ports: Vec<(String, String, Status)>| {
        let node = node_index.and_then(|index| snapshot.nodes.get(index as usize));
        EndpointView {
            node_id: node.map(|node| node.id.clone()),
            node_name: node.map_or_else(|| "未解析网元".to_owned(), |node| node.name.clone()),
            node_status: node.map_or(Status::Unknown, |node| node.status),
            ports,
        }
    };
    (
        endpoint(edge.map(|edge| edge.source_node), source_ports),
        endpoint(edge.map(|edge| edge.target_node), target_ports),
    )
}

fn endpoint_block(label: &'static str, endpoint: EndpointView) -> Element<'static, Message> {
    let mut children = vec![row![
        text(label)
            .size(12)
            .font(ui::semibold_font())
            .color(ui::TEXT_SECONDARY),
        space::horizontal(),
        ui::badge(
            status_text(endpoint.node_status),
            status_bg(endpoint.node_status),
            ui::status_color(endpoint.node_status)
        ),
    ]
    .align_y(Alignment::Center)
    .into()];
    if let Some(node_id) = endpoint.node_id {
        children.push(
            button(
                row![
                    ui::icon(Icon::Monitor, 13.0, ui::status_color(endpoint.node_status)),
                    text(endpoint.node_name)
                        .size(13)
                        .font(ui::medium_font())
                        .color(ui::TEXT)
                        .wrapping(Wrapping::None),
                    space::horizontal(),
                    ui::icon(Icon::LocateFixed, 12.0, ui::TEXT_SECONDARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Locate(FocusTarget::Node(node_id)))
            .style(ui::list_button_style(false))
            .padding([4, 5])
            .width(Length::Fill)
            .into(),
        );
    } else {
        children.push(text("未解析网元").size(12).color(ui::TEXT_SECONDARY).into());
    }
    if endpoint.ports.is_empty() {
        children.push(text("未解析端口").size(12).color(ui::TEXT_SECONDARY).into());
    } else {
        for (port_id, port_name, port_status) in endpoint.ports {
            children.push(
                button(
                    row![
                        ui::icon(Icon::Cable, 12.0, ui::status_color(port_status)),
                        text(port_name)
                            .size(12)
                            .color(ui::TEXT)
                            .wrapping(Wrapping::None),
                        space::horizontal(),
                        text(status_text(port_status))
                            .size(12)
                            .color(ui::status_color(port_status)),
                        ui::icon(Icon::LocateFixed, 11.0, ui::TEXT_SECONDARY),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::Locate(FocusTarget::Port(port_id)))
                .style(ui::list_button_style(false))
                .padding([3, 6])
                .width(Length::Fill)
                .into(),
            );
        }
    }
    container(
        Column::with_children(children)
            .spacing(2)
            .width(Length::Fill),
    )
    .padding(7)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn port_details(
    state: &AppState,
    scene: &Scene,
    port_index: topo_core::PortIndex,
    port: &topo_core::Port,
) -> Element<'static, Message> {
    let snapshot = scene.snapshot();
    let node = scene
        .node_index(&port.node_id)
        .and_then(|index| snapshot.nodes.get(index as usize));
    let mut children = vec![
        object_header(
            Icon::Cable,
            port.name.clone(),
            format!("端口 · {}", port.id),
            Some(port.status),
        ),
        ui::hairline(),
        detail_kv("状态", status_text(port.status).to_owned()),
    ];
    children.extend(inspector::render_fact_rows(inspector::port_fact_rows(
        scene, port_index,
    )));
    if let Some(node) = node {
        children.push(
            button(
                row![
                    ui::icon(Icon::Monitor, 13.0, ui::status_color(node.status)),
                    Column::with_children(vec![
                        text(node.name.clone())
                            .size(13)
                            .font(ui::medium_font())
                            .color(ui::TEXT)
                            .into(),
                        text(format!("所属网元 · {}", status_text(node.status)))
                            .size(12)
                            .color(ui::TEXT_SECONDARY)
                            .into(),
                    ])
                    .spacing(1)
                    .width(Length::Fill),
                    ui::icon(Icon::ChevronRight, 12.0, ui::TEXT_SECONDARY),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Locate(FocusTarget::Node(node.id.clone())))
            .style(ui::list_button_style(false))
            .padding([5, 6])
            .width(Length::Fill)
            .into(),
        );
    } else {
        children.push(detail_kv("所属网元", "未解析网元"));
    }
    let related_indices = scene.network_index().links_for_port(port_index).to_vec();
    children.push(section_line(
        "关联链路",
        format!("{} 条", related_indices.len()),
    ));
    if related_indices.is_empty() {
        children.push(muted_note("此端口没有关联链路"));
    } else {
        let key = PanelPage::PortLinks;
        let (start, end, page, pages) =
            page_bounds(state, key, related_indices.len(), PANEL_PAGE_SIZE);
        for link_index in &related_indices[start..end] {
            if let Some(link) = snapshot.links.get(*link_index as usize) {
                children.push(link_target_button(
                    link.name.clone(),
                    format!(
                        "{} · {} · {}",
                        layer_label_cn(link.layer),
                        direction_label(link.direction),
                        status_text(link.status)
                    ),
                    FocusTarget::Link(link.id.clone()),
                    link.status,
                ));
            }
        }
        children.extend(pager_row(
            state,
            key,
            related_indices.len(),
            page,
            pages,
            PANEL_PAGE_SIZE,
        ));
    }
    Column::with_children(children).spacing(7).into()
}

fn group_details(
    state: &AppState,
    id: &str,
    name: &str,
    member_ids: &[String],
) -> Element<'static, Message> {
    let Some(scene) = state.scene.as_ref() else {
        return space::horizontal().into();
    };
    let snapshot = scene.snapshot();
    let key = PanelPage::GroupMembers;
    let (start, end, page, pages) = page_bounds(state, key, member_ids.len(), PANEL_PAGE_SIZE);
    let members = member_ids[start..end]
        .iter()
        .filter_map(|member_id| {
            scene
                .node_index(member_id)
                .and_then(|index| snapshot.nodes.get(index as usize))
        })
        .collect::<Vec<_>>();
    let counts = state.selection_counts();
    let mut children = vec![
        object_header(
            Icon::ListTree,
            name.to_owned(),
            format!("分组 · {id} · {} 台网元", member_ids.len()),
            None,
        ),
        selection_bulk_actions(),
        ui::hairline(),
        detail_kv("成员", format!("{} 台网元", member_ids.len())),
        detail_kv(
            "可见 / 隐藏",
            format!(
                "{} 台 / {} 台",
                member_ids.len().saturating_sub(counts.hidden),
                counts.hidden
            ),
        ),
        section_line("分组内网元", format!("{} 台", member_ids.len())),
    ];
    if counts.hidden > 0 {
        children.push(muted_note(
            "隐藏成员仍保留在选区中；普通拖动跳过隐藏项，整组标题拖动会移动全部成员。",
        ));
    }
    if member_ids.is_empty() {
        children.push(muted_note("该分组当前没有成员网元"));
    } else {
        for node in &members {
            children.push(node_target_button(node));
        }
        children.extend(pager_row(
            state,
            key,
            member_ids.len(),
            page,
            pages,
            PANEL_PAGE_SIZE,
        ));
    }
    Column::with_children(children).spacing(7).into()
}

fn nodes_details(state: &AppState, ids: &[String]) -> Element<'static, Message> {
    let Some(scene) = state.scene.as_ref() else {
        return space::horizontal().into();
    };
    let snapshot = scene.snapshot();
    let counts = state.selection_counts();
    let key = PanelPage::NodeMultiMembers;
    let (start, end, page, pages) = page_bounds(state, key, ids.len(), PANEL_PAGE_SIZE);
    let members = ids[start..end]
        .iter()
        .filter_map(|member_id| {
            scene
                .node_index(member_id)
                .and_then(|index| snapshot.nodes.get(index as usize))
        })
        .collect::<Vec<_>>();
    let mut children = vec![
        object_header(
            Icon::Layers,
            "多选网元".to_owned(),
            format!("已选 {} 台网元", ids.len()),
            None,
        ),
        selection_bulk_actions(),
        alignment_actions(state.pending_layout.is_none()),
        ui::hairline(),
        detail_kv("已选", format!("{} 台", ids.len())),
        detail_kv("隐藏", format!("{} 台", counts.hidden)),
        section_line("已选网元", format!("{} 台", ids.len())),
    ];
    if ids.is_empty() {
        children.push(muted_note("当前选区没有网元"));
    } else {
        if counts.hidden > 0 {
            children.push(muted_note(
                "隐藏成员仍保留在选区中；普通拖动只移动当前图层可见项。",
            ));
        }
        for node in &members {
            children.push(node_target_button(node));
        }
        children.extend(pager_row(
            state,
            key,
            ids.len(),
            page,
            pages,
            PANEL_PAGE_SIZE,
        ));
    }
    Column::with_children(children).spacing(7).into()
}

fn aggregate_details(state: &AppState, member_ids: &[String]) -> Element<'static, Message> {
    let Some(scene) = state.scene.as_ref() else {
        return space::horizontal().into();
    };
    let snapshot = scene.snapshot();
    let counts = state.selection_counts();
    let key = PanelPage::AggregateMembers;
    let (start, end, page, pages) = page_bounds(state, key, member_ids.len(), PANEL_PAGE_SIZE);
    let members = member_ids[start..end]
        .iter()
        .filter_map(|member_id| {
            scene
                .node_index(member_id)
                .and_then(|index| snapshot.nodes.get(index as usize))
        })
        .collect::<Vec<_>>();
    let mut children = vec![
        object_header(
            Icon::Target,
            "聚合对象".to_owned(),
            format!("{} 台网元", member_ids.len()),
            None,
        ),
        aggregate_actions(),
        ui::hairline(),
        text("当前缩放下多个网元被聚合显示；可单击“放大查看”或双击聚合点放大到成员边界。")
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        detail_kv("隐藏", format!("{} 台", counts.hidden)),
        section_line("聚合成员", format!("{} 台", member_ids.len())),
    ];
    if member_ids.is_empty() {
        children.push(muted_note("聚合内暂无可显示的网元"));
    } else {
        for node in &members {
            children.push(node_target_button(node));
        }
        children.extend(pager_row(
            state,
            key,
            member_ids.len(),
            page,
            pages,
            PANEL_PAGE_SIZE,
        ));
    }
    Column::with_children(children).spacing(7).into()
}

fn aggregate_actions() -> Element<'static, Message> {
    row![
        button(
            row![
                ui::icon(Icon::Maximize2, 13.0, Color::WHITE),
                text("放大查看").size(12).color(Color::WHITE),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::FitSelection)
        .style(ui::primary_button_style)
        .padding([6, 10]),
        button(
            row![
                ui::icon(Icon::Route, 13.0, ui::TEXT_SECONDARY),
                text("查看关系").size(12).color(ui::TEXT),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SelectRightTab(RightTab::Relations))
        .style(ui::secondary_toolbar_button_style)
        .padding([6, 8]),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn empty_details_card(message: Option<&'static str>) -> Element<'static, Message> {
    let mut children = vec![
        ui::icon(Icon::Database, 24.0, ui::PRIMARY).into(),
        text(message.unwrap_or("尚未打开拓扑"))
            .size(15)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .into(),
        text("打开本机 .topo.json 信息包，或将文件拖入窗口。全部识别、关系与事故范围估算都在本机完成。")
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ];
    if message.is_none() {
        children.push(
            button(text("打开信息包").size(13).color(Color::WHITE))
                .on_press(Message::OpenFile)
                .style(ui::primary_button_style)
                .padding([7, 12])
                .into(),
        );
    }
    container(
        Column::with_children(children)
            .spacing(8)
            .align_x(Alignment::Center),
    )
    .padding(14)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn object_header(
    icon: Icon,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    status: Option<Status>,
) -> Element<'static, Message> {
    let mut children: Vec<Element<'static, Message>> = vec![
        container(ui::icon(icon, 17.0, ui::PRIMARY))
            .width(Length::Fixed(32.0))
            .height(Length::Fixed(32.0))
            .center_x(Length::Fixed(32.0))
            .center_y(Length::Fixed(32.0))
            .style(|_| ui::result_icon_style())
            .into(),
        Column::with_children(vec![
            text(title.into())
                .size(15)
                .font(ui::semibold_font())
                .color(ui::TEXT)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
            text(subtitle.into())
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(1)
        .width(Length::Fill)
        .into(),
    ];
    if let Some(status) = status {
        children.push(ui::status_badge(status));
    }
    Row::with_children(children)
        .spacing(7)
        .align_y(Alignment::Center)
        .into()
}

fn selection_actions(incident_source: bool, source_name: &str) -> Element<'static, Message> {
    let mut buttons = vec![button(
        row![
            ui::icon(Icon::Route, 13.0, ui::TEXT_SECONDARY),
            text("查看关系").size(12).color(ui::TEXT),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .on_press(Message::SelectRightTab(RightTab::Relations))
    .style(ui::secondary_toolbar_button_style)
    .padding([5, 8])
    .into()];
    if incident_source {
        buttons.push(
            tooltip(
                button(
                    row![
                        ui::icon(Icon::Siren, 13.0, ui::DANGER),
                        text("设为事故源").size(12).color(ui::DANGER),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::SetIncidentFromSelection)
                .style(ui::danger_outline_button_style)
                .padding([5, 8]),
                tooltip_label(format!("以 {source_name} 估算潜在影响")),
                tooltip::Position::Bottom,
            )
            .gap(6)
            .into(),
        );
    }
    Row::with_children(buttons)
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
}

fn selection_bulk_actions() -> Element<'static, Message> {
    row![
        button(
            row![
                ui::icon(Icon::Maximize2, 13.0, ui::PRIMARY),
                text("适应选区").size(12).color(ui::PRIMARY),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::FitSelection)
        .style(ui::secondary_toolbar_button_style)
        .padding([5, 8]),
        button(
            row![
                ui::icon(Icon::Route, 13.0, ui::TEXT_SECONDARY),
                text("查看关系").size(12).color(ui::TEXT),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SelectRightTab(RightTab::Relations))
        .style(ui::secondary_toolbar_button_style)
        .padding([5, 8]),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn alignment_actions(enabled: bool) -> Element<'static, Message> {
    Column::with_children(vec![
        row![
            ui::icon(Icon::Move, 13.0, ui::TEXT_SECONDARY),
            text("对齐与等距")
                .size(12)
                .font(ui::medium_font())
                .color(ui::TEXT),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
        row![
            alignment_action_button("左对齐", AlignmentAction::Left, enabled),
            alignment_action_button("上对齐", AlignmentAction::Top, enabled),
        ]
        .spacing(5)
        .width(Length::Fill)
        .into(),
        row![
            alignment_action_button("水平等距", AlignmentAction::DistributeHorizontally, enabled),
            alignment_action_button("垂直等距", AlignmentAction::DistributeVertically, enabled),
        ]
        .spacing(5)
        .width(Length::Fill)
        .into(),
    ])
    .spacing(5)
    .width(Length::Fill)
    .into()
}

fn alignment_action_button(
    label: &'static str,
    action: AlignmentAction,
    enabled: bool,
) -> Element<'static, Message> {
    button(
        container(text(label).size(12).color(ui::TEXT))
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .on_press_maybe(enabled.then_some(Message::AlignSelection(action)))
    .style(ui::secondary_toolbar_button_style)
    .padding([5, 7])
    .width(Length::Fill)
    .into()
}

fn detail_kv(label: &'static str, value: impl Into<String>) -> Element<'static, Message> {
    row![
        text(label)
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .width(Length::Fixed(62.0)),
        text(value.into())
            .size(13)
            .color(ui::TEXT)
            .width(Length::Fill)
            .wrapping(Wrapping::WordOrGlyph),
    ]
    .spacing(6)
    .align_y(Alignment::Start)
    .into()
}

fn section_line(label: &'static str, meta: String) -> Element<'static, Message> {
    row![
        text(label)
            .size(13)
            .font(ui::semibold_font())
            .color(ui::TEXT),
        space::horizontal(),
        text(meta).size(12).color(ui::TEXT_SECONDARY),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn muted_note(label: impl Into<String>) -> Element<'static, Message> {
    text(label.into())
        .size(12)
        .color(ui::TEXT_SECONDARY)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

fn node_target_button(node: &topo_core::Node) -> Element<'static, Message> {
    button(
        row![
            ui::icon(Icon::Monitor, 14.0, ui::status_color(node.status)),
            Column::with_children(vec![
                text(node.name.clone())
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .wrapping(Wrapping::None)
                    .into(),
                text(format!(
                    "{} · {}",
                    tier_label(node.tier.as_str()),
                    status_text(node.status)
                ))
                .size(12)
                .color(ui::status_color(node.status))
                .into(),
            ])
            .spacing(1)
            .width(Length::Fill),
            ui::icon(Icon::LocateFixed, 12.0, ui::TEXT_SECONDARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Locate(FocusTarget::Node(node.id.clone())))
    .style(ui::list_button_style(false))
    .padding([5, 6])
    .width(Length::Fill)
    .into()
}

fn link_target_button(
    title: String,
    subtitle: String,
    target: FocusTarget,
    status: Status,
) -> Element<'static, Message> {
    button(
        row![
            ui::icon(Icon::Link, 14.0, ui::status_color(status)),
            Column::with_children(vec![
                text(title)
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
                text(subtitle)
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(1)
            .width(Length::Fill),
            ui::icon(Icon::LocateFixed, 12.0, ui::TEXT_SECONDARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::Locate(target))
    .style(ui::list_button_style(false))
    .padding([5, 6])
    .width(Length::Fill)
    .into()
}

fn page_bounds(
    state: &AppState,
    key: PanelPage,
    total: usize,
    page_size: usize,
) -> (usize, usize, usize, usize) {
    let pages = total.max(1).div_ceil(page_size);
    let page = state.workbench.page(key).min(pages.saturating_sub(1));
    let start = page.saturating_mul(page_size).min(total);
    let end = (start + page_size).min(total);
    (start, end, page, pages)
}

fn pager_row(
    _state: &AppState,
    key: PanelPage,
    total: usize,
    page: usize,
    pages: usize,
    page_size: usize,
) -> Option<Element<'static, Message>> {
    if total <= page_size {
        return None;
    }
    let start = page.saturating_mul(page_size).min(total);
    let end = (start + page_size).min(total);
    Some(
        row![
            text(format!("{}-{} / {}", start + 1, end, total))
                .size(12)
                .color(ui::TEXT_SECONDARY),
            space::horizontal(),
            button(text("上一页").size(12).color(ui::TEXT_SECONDARY))
                .on_press_maybe((page > 0).then(|| Message::SelectPage(key, page - 1)))
                .style(ui::ghost_button_style)
                .padding([3, 6]),
            text(format!("{}/{}", page + 1, pages))
                .size(12)
                .color(ui::TEXT_SECONDARY),
            button(text("下一页").size(12).color(ui::TEXT_SECONDARY))
                .on_press_maybe((page + 1 < pages).then_some(Message::SelectPage(key, page + 1)))
                .style(ui::ghost_button_style)
                .padding([3, 6]),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        brand_name_budget, brand_title_fixed_width, brand_title_name_width, brand_title_row,
        brand_title_width, builtin_display_name, compact, compact_empty_hint_label,
        compact_group_name, default_collapsed_groups, empty_view_card, featured_sample_definitions,
        filter_empty_hint_layer, left_panel, link_endpoints, load_error_overlay, retry_status_copy,
        sample_icon, search_field, search_field_width, search_field_with_shortcut,
        search_page_button, search_text_budget, selection_short, sidebar_group_tree_height,
        top_actions, top_bar, truncate_chars, uses_welcome_page, visible_group_tree_indices,
        zoom_controls, CanvasTool, GroupTreeIndex, PointerRegionKind, SampleLibraryFilterTab,
        WorkbenchState, BRAND_STAR_SLOT_WIDTH, BRAND_TITLE_GAP, GROUP_TREE_NAME_CHARS,
        GROUP_TREE_PAGE_SIZE, GROUP_TREE_ROW_PITCH, SEARCH_PREVIOUS_GLYPH, WELCOME_CAPABILITIES,
        WELCOME_DROP_HINT, WELCOME_FOOTER, WELCOME_PRIMARY_ACTION, WELCOME_SAMPLE_LIBRARY_ACTION,
        WELCOME_SUBTITLE, WELCOME_TITLE,
    };
    use crate::analysis::{FocusTarget, GroupTreeEntry, NetworkSummary, ViewMode};
    use crate::app::search_shortcuts::PointerRegion;
    use crate::app::{
        boot, update, AppState, DrawerSide, LoadRequest, Message, PanelPage, SceneOrigin,
        TemporaryReturnKind, UiError, BOTTOM_BAR_HEIGHT, LEFT_PANEL_WIDTH, TOP_BAR_HEIGHT,
    };
    use crate::canvas::Selection;
    use crate::cli::CliOptions;
    use crate::pipeline::{load_builtin, load_demo, BuiltinNetwork, LoadedScene};
    use crate::samples::{SampleCategory, SampleId, SampleScale, SAMPLE_CATALOG};
    use crate::ui;
    use iced::advanced::{
        clipboard, layout, mouse, renderer, widget::tree, Clipboard, Shell, Widget,
    };
    use iced::widget::stack;
    use iced::{keyboard, Element, Event, Length, Point, Rectangle, Size, Theme};
    use serde_json::json;
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::Arc;
    use topo_render::Scene;

    #[derive(Default)]
    struct MemoryClipboard {
        standard: Option<String>,
    }

    impl Clipboard for MemoryClipboard {
        fn read(&self, kind: clipboard::Kind) -> Option<String> {
            (kind == clipboard::Kind::Standard)
                .then(|| self.standard.clone())
                .flatten()
        }

        fn write(&mut self, kind: clipboard::Kind, contents: String) {
            if kind == clipboard::Kind::Standard {
                self.standard = Some(contents);
            }
        }
    }

    struct SearchFieldHarness {
        tree: tree::Tree,
        node: layout::Node,
        renderer: iced::Renderer,
        clipboard: MemoryClipboard,
        bounds: Rectangle,
        input_bounds: Rectangle,
    }

    impl SearchFieldHarness {
        fn new(element: &mut Element<'_, Message>) -> Self {
            let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
            let mut tree = tree::Tree::new(&*element);
            let node = Self::layout(element, &mut tree, &renderer);
            let bounds = Rectangle::with_size(node.size());
            let input_bounds = layout::Layout::new(&node)
                .children()
                .next()
                .unwrap()
                .children()
                .nth(1)
                .unwrap()
                .bounds();
            Self {
                tree,
                node,
                renderer,
                clipboard: MemoryClipboard::default(),
                bounds,
                input_bounds,
            }
        }

        fn layout(
            element: &mut Element<'_, Message>,
            tree: &mut tree::Tree,
            renderer: &iced::Renderer,
        ) -> layout::Node {
            element.as_widget_mut().layout(
                tree,
                renderer,
                &layout::Limits::new(Size::ZERO, Size::new(400.0, 40.0)),
            )
        }

        fn diff(&mut self, element: &mut Element<'_, Message>) {
            element.as_widget_mut().diff(&mut self.tree);
            self.node = Self::layout(element, &mut self.tree, &self.renderer);
            self.bounds = Rectangle::with_size(self.node.size());
            self.input_bounds = layout::Layout::new(&self.node)
                .children()
                .next()
                .unwrap()
                .children()
                .nth(1)
                .unwrap()
                .bounds();
        }

        fn send_at(
            &mut self,
            element: &mut Element<'_, Message>,
            point: Point,
            event: &Event,
        ) -> (Vec<Message>, iced::event::Status) {
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            element.as_widget_mut().update(
                &mut self.tree,
                event,
                layout::Layout::new(&self.node),
                mouse::Cursor::Available(point),
                &self.renderer,
                &mut self.clipboard,
                &mut shell,
                &self.bounds,
            );
            let status = shell.event_status();
            drop(shell);
            (messages, status)
        }

        fn press(
            &mut self,
            element: &mut Element<'_, Message>,
            point: Point,
            button: mouse::Button,
        ) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                element,
                point,
                &Event::Mouse(mouse::Event::ButtonPressed(button)),
            )
        }

        fn release(
            &mut self,
            element: &mut Element<'_, Message>,
            point: Point,
            button: mouse::Button,
        ) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                element,
                point,
                &Event::Mouse(mouse::Event::ButtonReleased(button)),
            )
        }

        fn move_cursor(
            &mut self,
            element: &mut Element<'_, Message>,
            point: Point,
        ) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                element,
                point,
                &Event::Mouse(mouse::Event::CursorMoved { position: point }),
            )
        }

        fn send_character(
            &mut self,
            element: &mut Element<'_, Message>,
            character: &str,
            code: keyboard::key::Code,
            modifiers: keyboard::Modifiers,
        ) -> (Vec<Message>, iced::event::Status) {
            let _ = self.send_at(
                element,
                Point::new(0.0, 0.0),
                &Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)),
            );
            let key = keyboard::Key::Character(character.into());
            self.send_at(
                element,
                Point::new(0.0, 0.0),
                &Event::Keyboard(keyboard::Event::KeyPressed {
                    key: key.clone(),
                    modified_key: key,
                    physical_key: keyboard::key::Physical::Code(code),
                    location: keyboard::Location::Standard,
                    modifiers,
                    text: Some(character.into()),
                    repeat: false,
                }),
            )
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum ProbeEvent {
        MousePressed(mouse::Button),
        MouseReleased(mouse::Button),
        Wheel,
    }

    struct PointerProbe {
        events: Rc<RefCell<Vec<ProbeEvent>>>,
    }

    impl Widget<Message, Theme, iced::Renderer> for PointerProbe {
        fn size(&self) -> Size<Length> {
            Size::new(Length::Fill, Length::Fill)
        }

        fn layout(
            &mut self,
            _tree: &mut tree::Tree,
            _renderer: &iced::Renderer,
            limits: &layout::Limits,
        ) -> layout::Node {
            layout::atomic(limits, Length::Fill, Length::Fill)
        }

        fn draw(
            &self,
            _tree: &tree::Tree,
            _renderer: &mut iced::Renderer,
            _theme: &Theme,
            _style: &renderer::Style,
            _layout: layout::Layout<'_>,
            _cursor: mouse::Cursor,
            _viewport: &Rectangle,
        ) {
        }

        fn update(
            &mut self,
            _tree: &mut tree::Tree,
            event: &Event,
            layout: layout::Layout<'_>,
            cursor: mouse::Cursor,
            _renderer: &iced::Renderer,
            _clipboard: &mut dyn Clipboard,
            _shell: &mut Shell<'_, Message>,
            _viewport: &Rectangle,
        ) {
            if let Event::Mouse(mouse::Event::ButtonReleased(button)) = event {
                self.events
                    .borrow_mut()
                    .push(ProbeEvent::MouseReleased(*button));
                return;
            }
            if !cursor.is_over(layout.bounds()) {
                return;
            }
            let event = match event {
                Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                    Some(ProbeEvent::MousePressed(*button))
                }
                Event::Mouse(mouse::Event::WheelScrolled { .. }) => Some(ProbeEvent::Wheel),
                _ => None,
            };
            if let Some(event) = event {
                self.events.borrow_mut().push(event);
            }
        }
    }

    struct OverlayHarness {
        element: Element<'static, Message>,
        tree: tree::Tree,
        node: layout::Node,
        renderer: iced::Renderer,
        clipboard: MemoryClipboard,
        bounds: Rectangle,
        probe_events: Rc<RefCell<Vec<ProbeEvent>>>,
        base_point: Point,
    }

    impl OverlayHarness {
        fn new(overlay: Element<'static, Message>) -> Self {
            Self::new_sized(overlay, Size::new(600.0, 400.0))
        }

        fn new_sized(overlay: Element<'static, Message>, size: Size) -> Self {
            let probe_events = Rc::new(RefCell::new(Vec::new()));
            let base: Element<'static, Message> = Element::new(PointerProbe {
                events: Rc::clone(&probe_events),
            });
            let mut element: Element<'static, Message> = stack(vec![base, overlay])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
            let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
            let mut tree = tree::Tree::new(&element);
            let node = element.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, size),
            );
            let bounds = Rectangle::with_size(node.size());
            Self {
                element,
                tree,
                node,
                renderer,
                clipboard: MemoryClipboard::default(),
                bounds,
                probe_events,
                base_point: Point::new(bounds.width - 20.0, bounds.height - 20.0),
            }
        }

        fn overlay_bounds(&self) -> Rectangle {
            layout::Layout::new(&self.node)
                .children()
                .nth(1)
                .unwrap()
                .bounds()
        }

        fn overlay_descendant_bounds(&self, indices: &[usize]) -> Rectangle {
            let mut current = layout::Layout::new(&self.node).children().nth(1).unwrap();
            for (depth, index) in indices.iter().copied().enumerate() {
                current = current.children().nth(index).unwrap_or_else(|| {
                    panic!(
                        "layout path {indices:?} is missing child {index} at depth {depth}; available {}",
                        current.children().count()
                    )
                });
            }
            current.bounds()
        }

        fn overlay_descendant_children_count(&self, indices: &[usize]) -> usize {
            let mut current = layout::Layout::new(&self.node).children().nth(1).unwrap();
            for (depth, index) in indices.iter().copied().enumerate() {
                current = current.children().nth(index).unwrap_or_else(|| {
                    panic!(
                        "layout path {indices:?} is missing child {index} at depth {depth}; available {}",
                        current.children().count()
                    )
                });
            }
            current.children().count()
        }

        fn send_at(&mut self, point: Point, event: &Event) -> (Vec<Message>, iced::event::Status) {
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            self.element.as_widget_mut().update(
                &mut self.tree,
                event,
                layout::Layout::new(&self.node),
                mouse::Cursor::Available(point),
                &self.renderer,
                &mut self.clipboard,
                &mut shell,
                &self.bounds,
            );
            let status = shell.event_status();
            drop(shell);
            (messages, status)
        }

        fn press(
            &mut self,
            point: Point,
            button: mouse::Button,
        ) -> (Vec<Message>, iced::event::Status) {
            self.send_at(point, &Event::Mouse(mouse::Event::ButtonPressed(button)))
        }

        fn release(
            &mut self,
            point: Point,
            button: mouse::Button,
        ) -> (Vec<Message>, iced::event::Status) {
            self.send_at(point, &Event::Mouse(mouse::Event::ButtonReleased(button)))
        }

        fn wheel(&mut self, point: Point) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                point,
                &Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
                }),
            )
        }

        fn wheel_down(&mut self, point: Point) -> (Vec<Message>, iced::event::Status) {
            self.send_at(
                point,
                &Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
                }),
            )
        }

        fn probe_events(&self) -> Vec<ProbeEvent> {
            self.probe_events.borrow().clone()
        }

        fn clear_probe_events(&self) {
            self.probe_events.borrow_mut().clear();
        }
    }

    fn loaded_app_state() -> AppState {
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
            load_demo().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Campus)),
        );
        state.loading = false;
        state
    }

    fn loaded_builtin_state(entry: BuiltinNetwork) -> AppState {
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
        state.tile_pool.cancel_all();
        state
    }

    fn loaded_scene_state(value: serde_json::Value) -> AppState {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package =
            topo_core::validate_bytes(&bytes, &topo_core::Limits::default(), &|| false).unwrap();
        let layout = topo_layout::place(
            &package.snapshot,
            &topo_layout::LayoutOptions::default(),
            &|| false,
        )
        .unwrap();
        let positions = layout.positions.clone();
        let scene = Scene::from_validated(&package, &positions, &|| false).unwrap();
        let loaded = LoadedScene {
            path: std::path::PathBuf::from("filters-layout.topo.json"),
            fixture_sha256: String::new(),
            package,
            layout,
            scene,
            phases: Default::default(),
        };
        let mut state = loaded_app_state();
        state.accept_normal_loaded(loaded, None);
        state.loading = false;
        state.tile_pool.cancel_all();
        state
    }

    fn scene_from_value(value: serde_json::Value) -> Scene {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package =
            topo_core::validate_bytes(&bytes, &topo_core::Limits::default(), &|| false).unwrap();
        let positions = vec![topo_core::Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        Scene::from_validated(&package, &positions, &|| false).unwrap()
    }

    fn filter_panel_state(planes: &[&str], canvas_size: Size) -> AppState {
        let links = planes
            .iter()
            .enumerate()
            .map(|(index, plane)| {
                json!({
                    "id": format!("plane-link-{index}"),
                    "name": format!("Plane link {index}"),
                    "layer": "physical",
                    "source_port": "a:p",
                    "target_port": "b:p",
                    "direction": "both",
                    "status": "up",
                    "extensions": {"cn.easytopo.datacom": {"plane": plane}}
                })
            })
            .collect::<Vec<_>>();
        let mut state = loaded_scene_state(json!({
            "schema_version": "1.0",
            "network_id": "filter-layout",
            "name": "Filter layout",
            "nodes": [
                {"id": "a", "name": "A", "status": "up", "layers": ["physical", "l2", "l3"]},
                {"id": "b", "name": "B", "status": "up", "layers": ["physical", "l2", "l3"]}
            ],
            "ports": [
                {"id": "a:p", "node_id": "a", "name": "P", "status": "up"},
                {"id": "b:p", "node_id": "b", "name": "P", "status": "up"}
            ],
            "links": links
        }));
        state.content_logical_size = Size::new(
            canvas_size.width,
            canvas_size.height + TOP_BAR_HEIGHT + BOTTOM_BAR_HEIGHT,
        );
        state.canvas_logical_size = Some(canvas_size);
        state.workbench.toggle_filter_panel();
        state
    }

    #[test]
    fn search_state_and_message_updates_preserve_exact_id_case() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "search-case",
            "name": "Search case",
            "nodes": [
                {"id": "a", "name": "lower", "layers": ["physical"]},
                {"id": "A", "name": "upper", "layers": ["physical"]}
            ],
            "ports": [],
            "links": []
        }));
        let summary = NetworkSummary::from_scene(&scene);
        let cases = [("A", "A"), ("a", "a")];

        let mut workbench = WorkbenchState::default();
        for (query, expected) in cases {
            workbench.reset_scene();
            workbench.set_query(query.to_owned(), Some(&scene), Some(&summary));
            assert_eq!(
                workbench.take_search_target(0),
                Some(FocusTarget::Node(expected.to_owned())),
                "direct state query {query:?} lost exact case"
            );
        }

        let mut state = loaded_app_state();
        state.scene = Some(Arc::new(scene));
        state.summary = Some(summary);
        for (query, expected) in cases {
            state.workbench.reset_scene();
            let _ = update(&mut state, Message::SearchChanged(query.to_owned()));
            assert_eq!(
                state.workbench.take_search_target(0),
                Some(FocusTarget::Node(expected.to_owned())),
                "SearchChanged query {query:?} lost exact case"
            );
        }
        state.tile_pool.cancel_all();
    }

    #[test]
    fn overview_issues_hide_clean_declarations_and_keep_problem_sections() {
        let state = loaded_app_state();
        let clean = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "clean-overview",
            "name": "Clean overview",
            "nodes": [
                {"id": "n1", "name": "N1", "layers": ["physical"]}
            ],
            "ports": [],
            "links": []
        }));
        assert_eq!(clean.datacom().issue_count(), 0);
        assert!(super::inspector::overview_issues(&state, &clean).is_empty());

        let invalid = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "invalid-overview",
            "name": "Invalid overview",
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
        assert!(invalid.datacom().issue_count() > 0);
        assert!(!super::inspector::overview_issues(&state, &invalid).is_empty());
        state.tile_pool.cancel_all();
    }

    fn assert_overlay_pointer_blocked(harness: &mut OverlayHarness, target: Point) {
        for button in [
            mouse::Button::Left,
            mouse::Button::Right,
            mouse::Button::Middle,
        ] {
            harness.clear_probe_events();
            let (pressed, status) = harness.press(target, button);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(pressed.is_empty());
            assert!(harness.probe_events().is_empty());

            let (released, status) = harness.release(target, button);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(released.is_empty());
            assert!(harness.probe_events().is_empty());
        }

        harness.clear_probe_events();
        let (wheel, status) = harness.wheel(target);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(wheel.is_empty());
        assert!(harness.probe_events().is_empty());

        for button in [
            mouse::Button::Left,
            mouse::Button::Right,
            mouse::Button::Middle,
        ] {
            harness.clear_probe_events();
            let (pressed, status) = harness.press(harness.base_point, button);
            assert_eq!(status, iced::event::Status::Ignored);
            assert!(pressed.is_empty());
            assert_eq!(harness.probe_events(), [ProbeEvent::MousePressed(button)]);

            let (released, status) = harness.release(target, button);
            assert_eq!(status, iced::event::Status::Ignored);
            assert!(released.is_empty());
            assert_eq!(
                harness.probe_events(),
                [
                    ProbeEvent::MousePressed(button),
                    ProbeEvent::MouseReleased(button)
                ]
            );
        }

        harness.clear_probe_events();
        let (pressed, status) = harness.press(target, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(pressed.is_empty());
        let (moved, status) = harness.send_at(
            harness.base_point,
            &Event::Mouse(mouse::Event::CursorMoved {
                position: harness.base_point,
            }),
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(moved.is_empty());
        let (wheel, status) = harness.wheel(harness.base_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(wheel.is_empty());
        let (released, status) = harness.release(harness.base_point, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(released.is_empty());
        assert!(harness.probe_events().is_empty());
    }

    fn group_entry(
        id: &str,
        ancestors: Vec<String>,
        depth: usize,
        child_count: usize,
    ) -> GroupTreeEntry {
        GroupTreeEntry {
            id: id.to_owned(),
            name: id.to_owned(),
            parent_id: ancestors.first().cloned(),
            ancestors,
            depth,
            direct_nodes: 0,
            descendant_nodes: 20,
            child_count,
        }
    }

    fn layout_contains_height(node: &layout::Node, expected: f32) -> bool {
        (node.size().height - expected).abs() < 0.5
            || node
                .children()
                .iter()
                .any(|child| layout_contains_height(child, expected))
    }

    fn assert_layout_horizontally_within(layout: layout::Layout<'_>, bounds: Rectangle) {
        let current = layout.bounds();
        assert!(
            current.x >= bounds.x - 0.01
                && current.x + current.width <= bounds.x + bounds.width + 0.01,
            "layout child overflows horizontally: {current:?} outside {bounds:?}"
        );
        for child in layout.children() {
            assert_layout_horizontally_within(child, bounds);
        }
    }

    fn assert_sample_library_modal_fits(state: &mut AppState, width: f32, height: f32) {
        state.content_logical_size = Size::new(width, height);
        let overlay = super::sample_library::view(
            &state.workbench.sample_library,
            state.content_logical_size,
        )
        .expect("sample library overlay");
        let harness = OverlayHarness::new_sized(overlay, Size::new(width, height));
        let scrim = harness.overlay_bounds();
        assert!((scrim.width - width).abs() < 0.01);
        assert!((scrim.height - height).abs() < 0.01);

        let card = harness.overlay_descendant_bounds(&[0]);
        assert!(card.x >= -0.01);
        assert!(card.y >= -0.01);
        assert!(card.x + card.width <= width + 0.01);
        assert!(card.y + card.height <= height + 0.01);
        assert!(card.width <= 1_120.01);
        assert!(card.height <= 780.01);

        let modal_layout = layout::Layout::new(&harness.node)
            .children()
            .nth(1)
            .expect("overlay layer")
            .children()
            .next()
            .expect("modal card");
        assert_layout_horizontally_within(modal_layout, card);
    }

    #[test]
    fn large_group_tree_defaults_parents_collapsed_and_restores_ancestors() {
        let mut tree = vec![group_entry("g00001", Vec::new(), 0, 50)];
        tree.extend(
            (1..=50).map(|index| {
                group_entry(&format!("sg{index:05}"), vec!["g00001".to_owned()], 1, 0)
            }),
        );

        let collapsed = default_collapsed_groups(&tree);
        assert_eq!(collapsed, HashSet::from(["g00001".to_owned()]));
        assert_eq!(visible_group_tree_indices(&tree, &collapsed), vec![0]);
        let mut index = GroupTreeIndex::default();
        index.rebuild(&tree, &collapsed);
        assert_eq!(index.visible(), &[0]);
        assert_eq!(index.location("g00001"), Some((0, 0)));
        assert_eq!(index.location("sg00035"), None);

        let mut expanded = collapsed;
        expanded.remove("g00001");
        assert_eq!(
            visible_group_tree_indices(&tree, &expanded),
            (0..=50).collect::<Vec<_>>()
        );
        index.rebuild(&tree, &expanded);
        assert_eq!(index.visible(), &(0..=50).collect::<Vec<_>>());
        assert_eq!(index.location("sg00035"), Some((1, 5)));
        assert_eq!(index.location("sg00050"), Some((1, 20)));
        assert!(default_collapsed_groups(&tree[..50]).is_empty());
    }

    #[test]
    fn compact_group_names_keep_distinguishing_suffixes() {
        let first = compact_group_name("Regional Subgroup sg00500", "sg00500");
        let second = compact_group_name("Regional Subgroup sg00501", "sg00501");

        assert_ne!(first, second);
        assert!(first.ends_with("sg00500"));
        assert!(second.ends_with("sg00501"));
        assert_eq!(first.chars().count(), GROUP_TREE_NAME_CHARS);
        assert_eq!(
            compact_group_name("Subgroup sg00500", "sg00500"),
            "Subgroup sg00500"
        );
        assert!((24..=40).contains(&GROUP_TREE_PAGE_SIZE));
    }

    #[test]
    fn changing_redundancy_instance_page_resets_partner_page() {
        let mut state = WorkbenchState::default();
        state.set_page(PanelPage::NodeRedundancyPartners, 3);
        state.set_page(PanelPage::NodeRedundancy, 2);

        assert_eq!(state.page(PanelPage::NodeRedundancy), 2);
        assert_eq!(state.page(PanelPage::NodeRedundancyPartners), 0);

        state.set_page(PanelPage::NodeRedundancyPartners, 4);
        state.set_page(PanelPage::NodeRedundancyPartners, 5);
        assert_eq!(state.page(PanelPage::NodeRedundancyPartners), 5);
    }

    #[test]
    fn selection_and_incident_page_resets_stay_in_their_own_scopes() {
        let mut state = WorkbenchState::default();
        state.set_page(PanelPage::GroupTree, 2);
        state.set_page(PanelPage::Anomalies, 1);
        state.set_page(PanelPage::DatacomIssues, 3);
        state.set_page(PanelPage::NodePorts, 4);
        state.set_page(PanelPage::RelationDirect, 2);
        state.set_page(PanelPage::IncidentQuick, 1);
        state.set_page(PanelPage::IncidentLinks, 3);

        state.reset_selection_pages();
        assert_eq!(state.page(PanelPage::GroupTree), 2);
        assert_eq!(state.page(PanelPage::Anomalies), 1);
        assert_eq!(state.page(PanelPage::DatacomIssues), 3);
        assert_eq!(state.page(PanelPage::NodePorts), 0);
        assert_eq!(state.page(PanelPage::RelationDirect), 0);
        assert_eq!(state.page(PanelPage::IncidentQuick), 1);
        assert_eq!(state.page(PanelPage::IncidentLinks), 3);

        state.set_page(PanelPage::NodePorts, 4);
        state.set_page(PanelPage::RelationDirect, 2);
        state.reset_incident_pages();
        assert_eq!(state.page(PanelPage::GroupTree), 2);
        assert_eq!(state.page(PanelPage::Anomalies), 1);
        assert_eq!(state.page(PanelPage::DatacomIssues), 3);
        assert_eq!(state.page(PanelPage::NodePorts), 4);
        assert_eq!(state.page(PanelPage::RelationDirect), 2);
        assert_eq!(state.page(PanelPage::IncidentQuick), 0);
        assert_eq!(state.page(PanelPage::IncidentLinks), 0);
    }

    #[test]
    fn link_endpoints_use_declared_port_order_and_keep_self_loop_ends_separate() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "endpoint-order",
            "name": "Endpoint order",
            "nodes": [
                {"id": "n1", "name": "N1", "layers": ["physical"]},
                {"id": "n2", "name": "N2", "layers": ["physical"]}
            ],
            "ports": [
                {"id": "n1:b", "node_id": "n1", "name": "B", "status": "up"},
                {"id": "n1:a", "node_id": "n1", "name": "A", "status": "down"},
                {"id": "n2:y", "node_id": "n2", "name": "Y", "status": "up"},
                {"id": "n2:x", "node_id": "n2", "name": "X", "status": "up"}
            ],
            "links": [
                {
                    "id": "cross",
                    "name": "Cross",
                    "layer": "physical",
                    "source_port": "n2:y",
                    "target_port": "n1:a",
                    "direction": "both",
                    "status": "up"
                },
                {
                    "id": "loop",
                    "name": "Loop",
                    "layer": "physical",
                    "source_port": "n1:a",
                    "target_port": "n1:b",
                    "direction": "both",
                    "status": "up"
                }
            ]
        }));

        let cross = link_endpoints(&scene, scene.link_index("cross").unwrap());
        assert_eq!(cross.0.node_id.as_deref(), Some("n2"));
        assert_eq!(cross.1.node_id.as_deref(), Some("n1"));
        assert_eq!(
            cross
                .0
                .ports
                .iter()
                .map(|port| port.0.as_str())
                .collect::<Vec<_>>(),
            ["n2:y"]
        );
        assert_eq!(
            cross
                .1
                .ports
                .iter()
                .map(|port| port.0.as_str())
                .collect::<Vec<_>>(),
            ["n1:a"]
        );

        let looped = link_endpoints(&scene, scene.link_index("loop").unwrap());
        assert_eq!(looped.0.node_id.as_deref(), Some("n1"));
        assert_eq!(looped.1.node_id.as_deref(), Some("n1"));
        assert_eq!(looped.0.ports[0].0, "n1:a");
        assert_eq!(looped.1.ports[0].0, "n1:b");
        assert_ne!(looped.0.ports[0].0, looped.1.ports[0].0);
    }

    #[test]
    fn modified_star_keeps_fixed_space_for_long_chinese_titles_at_narrow_widths() {
        let long_title = "华东区域超长中文园区骨干网络名称";
        for (content_width, compact, narrow) in [
            (720.0, true, true),
            (959.0, true, true),
            (960.0, true, false),
            (1_199.0, true, false),
        ] {
            assert_eq!(compact, content_width < 1_200.0);
            assert_eq!(narrow, content_width < 960.0);
            let title_width = brand_title_width(compact, narrow);

            for origin_label in [None, Some("示例"), Some("小样本")] {
                let unmodified_fixed = brand_title_fixed_width(false, origin_label);
                let modified_fixed = brand_title_fixed_width(true, origin_label);
                assert!(
                    (modified_fixed - (unmodified_fixed + BRAND_STAR_SLOT_WIDTH + BRAND_TITLE_GAP))
                        .abs()
                        < 0.01
                );
                let name_width = brand_title_name_width(compact, narrow, true, origin_label);
                assert!(name_width > 0.0, "{content_width} / {origin_label:?}");
                assert!(
                    (name_width + modified_fixed - title_width).abs() < 0.01,
                    "{content_width} / {origin_label:?}"
                );

                let budget = brand_name_budget(compact, narrow, true, origin_label);
                assert!(budget > 0);
                assert!(truncate_chars(long_title, budget).chars().count() <= budget);

                let mut row = brand_title_row(long_title, origin_label, true, compact, narrow);
                let mut state = tree::Tree::new(&row);
                let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
                let node = row.as_widget_mut().layout(
                    &mut state,
                    &renderer,
                    &layout::Limits::new(Size::ZERO, Size::new(title_width, 28.0)),
                );
                let children = node.children();
                assert_eq!(children.len(), if origin_label.is_some() { 3 } else { 2 });
                assert!(children[0].bounds().width > 0.0);
                let star = children[1].bounds();
                assert!((star.width - BRAND_STAR_SLOT_WIDTH).abs() < 0.01);
                assert!(star.x + star.width <= title_width + 0.01);
                let rightmost = children.last().unwrap().bounds();
                assert!(
                    rightmost.x + rightmost.width <= title_width + 0.01,
                    "{content_width} / {origin_label:?}"
                );
            }
        }
    }

    #[test]
    fn search_index_builds_lazily_once_and_resolves_port_owners_by_index() {
        let loaded = load_demo().unwrap();
        let scene = loaded.scene;
        let summary = NetworkSummary::from_scene(&scene);
        let port = scene.snapshot().ports.first().unwrap();
        let owner = scene
            .node_index(&port.node_id)
            .and_then(|index| scene.snapshot().nodes.get(index as usize))
            .unwrap();

        let mut state = WorkbenchState::default();
        state.reset_scene();
        assert!(state.entries.is_none());
        state.begin_search(Some(&scene), Some(&summary));
        assert!(state.entries.is_none());

        state.set_query(port.id.clone(), Some(&scene), Some(&summary));
        let hit = state
            .results
            .first()
            .expect("port query should return a result");
        assert_eq!(hit.title, format!("{} / {}", owner.name, port.name));
        assert_eq!(hit.target, FocusTarget::Port(port.id.clone()));

        let entries = state.entries.as_ref().unwrap();
        let pointer = entries.as_ptr();
        let len = entries.len();
        let group = scene.snapshot().groups.first().unwrap();
        let expected_members = summary
            .group_tree
            .iter()
            .find(|entry| entry.id == group.id)
            .unwrap()
            .descendant_nodes;
        state.set_query(group.id.clone(), Some(&scene), Some(&summary));
        assert_eq!(state.entries.as_ref().unwrap().as_ptr(), pointer);
        assert_eq!(state.entries.as_ref().unwrap().len(), len);
        let hit = state
            .results
            .first()
            .expect("group query should return a result");
        assert_eq!(hit.target, FocusTarget::Group(group.id.clone()));
        assert_eq!(
            hit.subtitle,
            format!("分组 · {} 个网元 · {}", expected_members, group.id)
        );

        state.reset_scene();
        assert!(state.entries.is_none());
        assert!(state.results.is_empty());
        assert!(state.query.is_empty());
    }

    #[test]
    fn selection_status_reports_total_and_hidden_members() {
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
            load_demo().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Campus)),
        );
        state.tile_pool.cancel_all();
        state.set_view(ViewMode::L3);
        state.selection = Selection::Nodes {
            ids: vec!["pe-01".to_owned(), "ag-01".to_owned(), "as-07".to_owned()].into(),
        };

        assert_eq!(selection_short(&state), "已选 3 · 隐藏 1 · 拖动跳过");

        state.selection = Selection::Group {
            id: "room-a".to_owned(),
            name: "机房".to_owned(),
            member_ids: vec!["pe-01".to_owned(), "ag-01".to_owned(), "as-07".to_owned()],
        };
        assert_eq!(
            selection_short(&state),
            "已选 机房 · 3 台 · 隐藏 1 · 随整组移动"
        );

        state.selection = Selection::Group {
            id: "empty-room".to_owned(),
            name: "空机房".to_owned(),
            member_ids: Vec::new(),
        };
        assert_eq!(selection_short(&state), "已选 空机房 · 0 台 · 隐藏 0");

        state.selection = Selection::Aggregate {
            key: "test".to_owned(),
            member_ids: vec!["pe-01".to_owned(), "ag-01".to_owned(), "as-07".to_owned()],
            center_world: topo_core::Point::new(0.0, 0.0),
        };
        assert_eq!(selection_short(&state), "已选聚合 3 项 · 隐藏 1");
    }

    #[test]
    fn builtin_catalog_uses_stable_all_with_clear_first_and_last_names() {
        let labels = BuiltinNetwork::ALL
            .iter()
            .copied()
            .map(builtin_display_name)
            .collect::<Vec<_>>();
        assert_eq!(BuiltinNetwork::ALL.first(), Some(&BuiltinNetwork::Campus));
        assert_eq!(BuiltinNetwork::ALL.last(), Some(&BuiltinNetwork::Sample));
        assert_eq!(labels.first(), Some(&"北区园区网"));
        assert_eq!(labels.last(), Some(&"3 台小样本"));
        for expected in [
            "叶脊网络",
            "环形网络",
            "星型网络",
            "网状网络",
            "链式网络",
            "混合网络",
        ] {
            assert!(labels.contains(&expected), "missing {expected}");
        }
    }

    #[test]
    fn clean_startup_renders_full_width_welcome_contract_without_scene_controls() {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        assert!(uses_welcome_page(&state));
        assert_eq!(WELCOME_PRIMARY_ACTION, "打开信息包");
        assert_eq!(WELCOME_SAMPLE_LIBRARY_ACTION, "浏览全部 21 个试用包");
        assert!(WELCOME_TITLE.contains("拓扑"));
        assert!(WELCOME_SUBTITLE.contains("本机"));
        assert!(WELCOME_DROP_HINT.contains(".topo.json"));
        let capability_labels = WELCOME_CAPABILITIES
            .iter()
            .map(|(label, _, _)| *label)
            .collect::<Vec<_>>();
        assert_eq!(
            capability_labels,
            ["分层视图", "关系追踪", "影响分析", "布局保存"]
        );
        let contract_copy = format!(
            "{} {} {} {} {} {}",
            WELCOME_TITLE,
            WELCOME_SUBTITLE,
            WELCOME_PRIMARY_ACTION,
            WELCOME_DROP_HINT,
            WELCOME_FOOTER,
            capability_labels.join(" ")
        );
        assert!(!contract_copy.contains("示例网络"));
        assert!(!contract_copy.contains("11 项"));
        assert!(!contract_copy.contains("0%"));
        assert_eq!(
            WELCOME_FOOTER,
            "EasyTopo 信息包 v1.0 · 仅本机读取 · CPU 软件渲染 · 无需联网"
        );
        assert!(!WELCOME_FOOTER.contains("--file"));
        assert!(!WELCOME_FOOTER.contains("samples"));

        let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
        for (width, height) in [(1_440.0, 900.0), (720.0, 480.0)] {
            state.content_logical_size = Size::new(width, height);
            let mut view = super::view(&state);
            let mut tree = tree::Tree::new(&view);
            let node = view.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(width, height)),
            );
            assert_eq!(node.size(), Size::new(width, height));
            assert_layout_horizontally_within(
                layout::Layout::new(&node),
                Rectangle::with_size(Size::new(width, height)),
            );
        }
        state.tile_pool.cancel_all();
    }

    #[test]
    fn welcome_page_features_six_samples_and_maps_every_sample_icon() {
        let featured = featured_sample_definitions().collect::<Vec<_>>();
        assert_eq!(featured.len(), 6);
        assert!(featured.iter().all(|definition| definition.featured));
        assert_eq!(
            SAMPLE_CATALOG
                .iter()
                .filter(|definition| definition.featured)
                .count(),
            6
        );
        assert!(SAMPLE_CATALOG.iter().any(|definition| !definition.featured));

        let expected = [
            (SampleId::CampusWorkbench, crate::icons::Icon::Layers),
            (SampleId::BranchSecurity, crate::icons::Icon::ShieldAlert),
            (SampleId::EvpnDatacenter, crate::icons::Icon::GitBranch),
            (SampleId::ProviderMplsWan, crate::icons::Icon::Globe),
            (SampleId::SpineLeafDatacenter, crate::icons::Icon::Network),
            (SampleId::CoreAccessComposites, crate::icons::Icon::Workflow),
            (SampleId::MetroRing, crate::icons::Icon::Orbit),
            (SampleId::SdWanHubSpoke, crate::icons::Icon::Split),
            (SampleId::DualHubCampus, crate::icons::Icon::ArrowRightLeft),
            (SampleId::IpBearerMesh, crate::icons::Icon::Waypoints),
            (SampleId::AccessChain, crate::icons::Icon::Route),
            (SampleId::WlanCampus, crate::icons::Icon::Radio),
            (SampleId::CollapsedCoreCampus, crate::icons::Icon::Merge),
            (SampleId::SecurityEdgeHa, crate::icons::Icon::Target),
            (SampleId::CampusFabric, crate::icons::Icon::ListTree),
            (SampleId::IpBearerDualHoming, crate::icons::Icon::Link),
            (SampleId::MinimalCampus, crate::icons::Icon::CircleDot),
            (SampleId::MixedEnterprise, crate::icons::Icon::Waypoints),
            (SampleId::EnterpriseMesh, crate::icons::Icon::Globe),
            (SampleId::Campus3000, crate::icons::Icon::Gauge),
            (SampleId::Campus10000, crate::icons::Icon::Activity),
        ];
        assert_eq!(expected.len(), SAMPLE_CATALOG.len());
        for (sample, icon) in expected {
            assert_eq!(sample_icon(sample), icon, "unexpected icon for {sample:?}");
        }
    }

    #[test]
    fn sample_library_messages_open_filter_clear_and_close() {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        let _ = update(&mut state, Message::OpenSampleLibrary);
        assert!(state.workbench.sample_library_open());
        assert!(super::sample_library::view(
            &state.workbench.sample_library,
            state.content_logical_size
        )
        .is_some());

        let _ = update(
            &mut state,
            Message::SelectSampleLibraryTab(SampleLibraryFilterTab::Solution),
        );
        let _ = update(
            &mut state,
            Message::SetSampleLibraryCategory(Some(SampleCategory::DataCenter)),
        );
        assert_eq!(
            state.workbench.sample_library.filtered_definitions().len(),
            2
        );
        let _ = update(
            &mut state,
            Message::SetSampleLibraryScale(Some(SampleScale::Standard)),
        );
        let _ = update(
            &mut state,
            Message::SetSampleLibrarySolutionLabel(Some("EVPN/VXLAN".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::SetSampleLibraryTopologyLabel(Some("Clos".to_owned())),
        );
        assert_eq!(
            state.workbench.sample_library.filtered_definitions().len(),
            1
        );
        let _ = update(
            &mut state,
            Message::SetSampleLibraryTopologyLabel(Some("环网".to_owned())),
        );
        assert!(state
            .workbench
            .sample_library
            .filtered_definitions()
            .is_empty());

        let _ = update(&mut state, Message::ClearSampleLibraryFilters);
        assert_eq!(
            state.workbench.sample_library.filtered_definitions().len(),
            SAMPLE_CATALOG.len()
        );
        assert_eq!(state.workbench.sample_library.active_filter_count(), 0);

        let _ = update(&mut state, Message::CloseSampleLibrary);
        assert!(!state.workbench.sample_library_open());
        assert!(super::sample_library::view(
            &state.workbench.sample_library,
            state.content_logical_size
        )
        .is_none());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn sample_library_escape_closes_modal_and_opening_sample_dismisses_it() {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        let _ = update(&mut state, Message::OpenSampleLibrary);
        assert!(state.workbench.sample_library_open());
        let _ = state.handle_escape();
        assert!(!state.workbench.sample_library_open());

        let _ = update(&mut state, Message::OpenSampleLibrary);
        assert!(state.workbench.sample_library_open());
        let _ = update(&mut state, Message::OpenSample(SampleId::CampusWorkbench));
        assert!(!state.workbench.sample_library_open());
        assert!(state.loading);
        assert!(state.load_request.is_some());
        state.tile_pool.cancel_all();

        let mut loaded = loaded_app_state();
        let _ = update(&mut loaded, Message::OpenSampleLibrary);
        assert!(!loaded.workbench.sample_library_open());
        loaded.tile_pool.cancel_all();
    }

    #[test]
    fn sample_library_modal_fits_narrow_and_wide_windows_without_horizontal_overflow() {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        let _ = update(&mut state, Message::OpenSampleLibrary);

        for (width, height) in [(720.0, 480.0), (1_440.0, 900.0)] {
            assert_sample_library_modal_fits(&mut state, width, height);
        }

        let _ = update(
            &mut state,
            Message::SelectSampleLibraryTab(SampleLibraryFilterTab::Solution),
        );
        let _ = update(
            &mut state,
            Message::SetSampleLibraryCategory(Some(SampleCategory::DataCenter)),
        );
        let _ = update(
            &mut state,
            Message::SetSampleLibraryScale(Some(SampleScale::Stress)),
        );
        assert!(state
            .workbench
            .sample_library
            .filtered_definitions()
            .is_empty());
        for (width, height) in [(720.0, 480.0), (1_440.0, 900.0)] {
            assert_sample_library_modal_fits(&mut state, width, height);
        }
        state.tile_pool.cancel_all();
    }

    #[test]
    fn initial_retry_uses_landing_copy_without_claiming_a_scene_is_preserved() {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.load_error = Some(UiError {
            code: "E_LOAD".to_owned(),
            path: Some("/tmp/missing.topo.json".to_owned()),
            message: "文件不存在".to_owned(),
            source_path: Some("missing.topo.json".to_owned()),
        });
        state.retry_request = Some(LoadRequest::File(PathBuf::from("/tmp/missing.topo.json")));

        assert!(state.scene.is_none());
        assert!(load_error_overlay(&state).is_some());
        assert_eq!(
            retry_status_copy(state.scene.is_some()),
            "重试成功后将打开信息包"
        );
        assert_eq!(retry_status_copy(true), "当前网络保持不变");
        state.tile_pool.cancel_all();
    }

    #[test]
    fn workbench_defaults_and_scene_reset_keep_overlays_compact() {
        let mut state = WorkbenchState::default();
        assert!(!state.legend_expanded);
        assert!(!state.builtin_dropdown_open);
        assert!(!state.view_menu_open);
        assert!(!state.diagnostics_open);
        assert!(!state.shortcuts_open);
        assert_eq!(state.canvas_tool, CanvasTool::Select);

        state.legend_expanded = true;
        state.builtin_dropdown_open = true;
        state.view_menu_open = true;
        state.diagnostics_open = true;
        state.shortcuts_open = true;
        state.sample_library.open();
        state.canvas_tool = CanvasTool::Pan;
        state.reset_scene();

        assert!(!state.legend_expanded);
        assert!(!state.builtin_dropdown_open);
        assert!(!state.view_menu_open);
        assert!(!state.diagnostics_open);
        assert!(!state.shortcuts_open);
        assert!(!state.sample_library_open());
        assert_eq!(state.canvas_tool, CanvasTool::Select);
    }

    #[test]
    fn filter_panel_stays_bounded_and_uses_single_line_plane_rows() {
        let planes = [
            "underlay",
            "overlay",
            "control",
            "management",
            "tenant-a",
            "tenant-b",
            "customer-observability-plane",
        ];
        let mut state = filter_panel_state(&planes, Size::new(720.0, 400.0));
        assert_eq!(state.summary.as_ref().unwrap().datacom.planes.len(), 7);
        assert_eq!(super::filters::filter_summary(&state), "图层 / 平面");

        let layer = super::filters::canvas_filter_layer(&state).expect("filter panel layer");
        let mut panel = OverlayHarness::new_sized(layer, Size::new(720.0, 400.0));
        let panel_bounds = panel.overlay_descendant_bounds(&[0]);
        assert!((panel_bounds.width - 296.0).abs() < 0.5);
        assert!(panel_bounds.x >= 0.0);
        assert!(panel_bounds.x + panel_bounds.width <= 720.01);
        assert!(panel_bounds.y >= 57.9);
        assert!(panel_bounds.y + panel_bounds.height <= 400.01);

        let first_plane_row = panel.overlay_descendant_bounds(&[0, 0, 2, 0, 0, 0, 2, 1, 1]);
        assert!(first_plane_row.x >= panel_bounds.x);
        assert!(
            first_plane_row.x + first_plane_row.width <= panel_bounds.x + panel_bounds.width + 0.01
        );
        assert!(first_plane_row.y >= panel_bounds.y);
        assert!(
            first_plane_row.y + first_plane_row.height <= panel_bounds.y + panel_bounds.height,
            "first plane row {first_plane_row:?} escaped panel {panel_bounds:?}"
        );

        let row_center = first_plane_row.center();
        let (pressed, status) = panel.press(row_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            pressed.as_slice(),
            [Message::KeepPointerRegion(PointerRegionKind::FilterPanel)]
        ));
        for message in pressed {
            let _ = update(&mut state, message);
        }
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(
            state.workbench.filter_panel_open,
            "pressing inside the filter panel must retain it"
        );
        let (released, status) = panel.release(row_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(
                released.as_slice(),
                [Message::SetLinkPlane(Some(plane))] if plane == "underlay"
            ),
            "unexpected plane row messages: {released:?}"
        );
        for message in released {
            let _ = update(&mut state, message);
        }
        assert_eq!(state.link_plane.as_deref(), Some("underlay"));

        let layer = super::filters::canvas_filter_layer(&state).expect("active filter panel layer");
        let mut panel = OverlayHarness::new_sized(layer, Size::new(720.0, 400.0));
        let active_bounds = panel.overlay_descendant_bounds(&[0]);
        assert_eq!(
            active_bounds, panel_bounds,
            "selecting a plane must not make the list jump"
        );

        let outside = Point::new(20.0, 380.0);
        panel.clear_probe_events();
        let (outside_press, status) = panel.press(outside, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(outside_press.is_empty());
        assert!(panel.probe_events().is_empty());
        let (outside_release, status) = panel.release(outside, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(outside_release.is_empty());
        assert!(panel.probe_events().is_empty());
        assert_eq!(panel.wheel(outside).1, iced::event::Status::Captured);
        assert!(panel.probe_events().is_empty());

        let layer_button = panel
            .overlay_descendant_bounds(&[0, 0, 2, 0, 0, 0, 0, 1, 0, 1])
            .center();
        let _ = panel.press(layer_button, mouse::Button::Left);
        let (layer_release, status) = panel.release(layer_button, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            layer_release.as_slice(),
            [Message::SelectLayer(topo_core::Layer::Physical)]
        ));
        for message in layer_release {
            let _ = update(&mut state, message);
        }
        assert_eq!(state.view_mode, ViewMode::Physical);

        let checkbox = panel
            .overlay_descendant_bounds(&[0, 0, 2, 0, 0, 0, 0, 1, 1, 0])
            .center();
        let _ = panel.press(checkbox, mouse::Button::Left);
        let (checkbox_release, status) = panel.release(checkbox, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            checkbox_release.as_slice(),
            [Message::ToggleLayer(topo_core::Layer::L2)]
        ));
        for message in checkbox_release {
            let _ = update(&mut state, message);
        }
        assert_eq!(state.view_mode, ViewMode::PhysicalL2);

        state.content_logical_size = Size::new(900.0, 900.0);
        state.canvas_logical_size = Some(Size::new(900.0, 820.0));
        let layer = super::filters::canvas_filter_layer(&state).expect("tall filter panel layer");
        let mut tall = OverlayHarness::new_sized(layer, Size::new(900.0, 820.0));
        let next_page = tall
            .overlay_descendant_bounds(&[0, 0, 2, 0, 0, 0, 2, 1, 5, 2])
            .center();
        let _ = tall.press(next_page, mouse::Button::Left);
        let (page_release, status) = tall.release(next_page, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(page_release.as_slice(), [Message::PlanePage(1)]));
        for message in page_release {
            let _ = update(&mut state, message);
        }
        assert_eq!(state.workbench.plane_page(7), 1);

        let layer = super::filters::canvas_filter_layer(&state).expect("active filter panel layer");
        let outer: Element<'static, Message> =
            PointerRegion::new(layer, Message::WorkbenchPointerPressed).into();
        let mut outer = OverlayHarness::new_sized(outer, Size::new(900.0, 820.0));
        outer.clear_probe_events();
        let outside = Point::new(20.0, 780.0);
        let (collapse, status) = outer.press(outside, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            collapse.as_slice(),
            [Message::WorkbenchPointerPressed]
        ));
        assert!(outer.probe_events().is_empty());
        assert_eq!(state.selection, Selection::None);
        for message in collapse {
            let _ = update(&mut state, message);
        }
        assert!(!state.workbench.filter_panel_open);
        assert_eq!(state.selection, Selection::None);
        let (collapse_release, status) = outer.release(outside, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(collapse_release.is_empty());
        assert!(outer.probe_events().is_empty());

        state.workbench.toggle_filter_panel();
        let _ = state.handle_escape();
        assert!(!state.workbench.filter_panel_open);
    }

    #[test]
    fn filter_panel_does_not_reserve_or_show_scroll_for_three_layers_and_two_planes() {
        let state = filter_panel_state(&["underlay", "overlay"], Size::new(900.0, 820.0));
        let layer = super::filters::canvas_filter_layer(&state).expect("two-plane filter panel");
        let panel = OverlayHarness::new_sized(layer, Size::new(900.0, 820.0));
        let scrollable = panel.overlay_descendant_bounds(&[0, 0, 2, 0]);
        let content = panel.overlay_descendant_bounds(&[0, 0, 2, 0, 0]);
        assert!(
            content.height <= scrollable.height + 0.01,
            "3 layers + 2 planes overflowed the scroll viewport: content {content:?}, viewport {scrollable:?}"
        );
        assert!(
            (content.width - scrollable.width).abs() < 0.01,
            "a non-scrolling panel should not reserve scrollbar width: content {content:?}, viewport {scrollable:?}"
        );
    }

    #[test]
    fn filter_panel_keeps_long_plane_tables_inset_and_reachable_by_scrolling() {
        let planes = [
            "underlay",
            "overlay",
            "control",
            "management",
            "tenant-a",
            "tenant-b",
            "customer-observability-plane",
        ];
        let state = filter_panel_state(&planes, Size::new(720.0, 400.0));
        let layer = super::filters::canvas_filter_layer(&state).expect("long filter panel");
        let mut panel = OverlayHarness::new_sized(layer, Size::new(720.0, 400.0));
        let scrollable = panel.overlay_descendant_bounds(&[0, 0, 2, 0]);
        let content = panel.overlay_descendant_bounds(&[0, 0, 2, 0, 0]);
        assert!(
            content.height > scrollable.height,
            "long plane table should scroll in a short canvas"
        );
        assert!(
            scrollable.width - content.width >= 11.0,
            "custom scrollbar should reserve a narrow inset: content {content:?}, viewport {scrollable:?}"
        );
        let layer_heading = panel.overlay_descendant_bounds(&[0, 0, 2, 0, 0, 0, 0, 0]);
        let right_gap = scrollable.x + scrollable.width - (layer_heading.x + layer_heading.width);
        assert!(
            right_gap >= 10.0,
            "layer heading should stay clear of the scrollbar: heading {layer_heading:?}, viewport {scrollable:?}"
        );

        let pager = panel
            .overlay_descendant_bounds(&[0, 0, 2, 0, 0, 0, 2, 1, 5, 2])
            .center();
        let max_scroll = content.height - scrollable.height;
        let visible_pager = Point::new(pager.x, pager.y - max_scroll);
        let (wheel, status) = panel.wheel_down(scrollable.center());
        assert_eq!(status, iced::event::Status::Captured);
        assert!(wheel.is_empty());
        let _ = panel.press(visible_pager, mouse::Button::Left);
        let (released, status) = panel.release(visible_pager, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(released.as_slice(), [Message::PlanePage(1)]),
            "scrolling should expose the next-page control: {released:?}"
        );
    }

    #[test]
    fn overview_omits_plane_controls_when_the_package_declares_none() {
        let state = loaded_builtin_state(BuiltinNetwork::Sample);
        assert!(super::filters::link_plane_overview(&state).is_none());
        assert_eq!(super::filters::filter_summary(&state), "图层");

        let mut with_planes = loaded_builtin_state(BuiltinNetwork::BranchHa);
        assert!(super::filters::link_plane_overview(&with_planes).is_some());
        assert_eq!(super::filters::filter_summary(&with_planes), "图层 / 平面");
        with_planes.select_layer(topo_core::Layer::L2);
        with_planes.set_link_plane(Some("underlay".to_owned()));
        assert!(super::filters::filter_summary(&with_planes).contains("L2"));
    }

    #[test]
    fn canvas_overlays_fit_720_by_480_without_covering_each_other() {
        let mut state = loaded_app_state();
        state.content_logical_size = Size::new(720.0, 480.0);
        state.canvas_logical_size = Some(Size::new(720.0, 400.0));
        state.set_view(ViewMode::L3);
        let physical_link = state
            .scene
            .as_ref()
            .unwrap()
            .snapshot()
            .links
            .iter()
            .find(|link| link.layer == topo_core::Layer::Physical)
            .unwrap()
            .id
            .clone();
        let _ = state.locate_focus_target(&FocusTarget::Link(physical_link));
        state.workbench.legend_expanded = true;
        state.workbench.shortcuts_open = true;

        let mut workspace = super::canvas_workspace(&state);
        let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&workspace);
        let node = workspace.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(720.0, 400.0)),
        );
        assert_eq!(node.size(), Size::new(720.0, 400.0));
        let layers = layout::Layout::new(&node).children().collect::<Vec<_>>();
        assert_eq!(layers.len(), 8, "unexpected canvas overlay layer order");

        let card_bounds = |layer: &layout::Layout<'_>| {
            layer
                .children()
                .next()
                .expect("canvas overlay should wrap one card")
                .bounds()
        };
        let legend = card_bounds(&layers[2]);
        let zoom = card_bounds(&layers[3]);
        let entry = layers[4]
            .children()
            .next()
            .expect("filter entry card")
            .bounds();
        let tools = card_bounds(&layers[5]);
        let shortcuts = card_bounds(&layers[6]);
        let return_banner = card_bounds(&layers[7]);
        let viewport = Rectangle::with_size(Size::new(720.0, 400.0));
        for (name, bounds) in [
            ("legend", legend),
            ("zoom", zoom),
            ("filter entry", entry),
            ("tool shelf", tools),
            ("shortcuts", shortcuts),
            ("return banner", return_banner),
        ] {
            assert!(
                bounds.x >= viewport.x
                    && bounds.y >= viewport.y
                    && bounds.x + bounds.width <= viewport.x + viewport.width + 0.01
                    && bounds.y + bounds.height <= viewport.y + viewport.height + 0.01,
                "{name} escaped the 720x400 canvas: {bounds:?}"
            );
        }

        let overlaps = |left: Rectangle, right: Rectangle| {
            left.x < right.x + right.width - 0.01
                && right.x < left.x + left.width - 0.01
                && left.y < right.y + right.height - 0.01
                && right.y < left.y + left.height - 0.01
        };
        let cards = [
            ("legend", legend),
            ("zoom", zoom),
            ("filter entry", entry),
            ("tool shelf", tools),
            ("shortcuts", shortcuts),
            ("return banner", return_banner),
        ];
        for (left_index, (left_name, left_bounds)) in cards.iter().enumerate() {
            for (right_name, right_bounds) in &cards[left_index + 1..] {
                assert!(
                    !overlaps(*left_bounds, *right_bounds),
                    "{left_name} {left_bounds:?} overlaps {right_name} {right_bounds:?}"
                );
            }
        }
        assert!(
            legend.y + legend.height <= zoom.y,
            "legend {legend:?} should sit above zoom {zoom:?}"
        );
        assert!(
            tools.y + tools.height <= shortcuts.y,
            "shortcuts {shortcuts:?} should start below the tool shelf {tools:?}"
        );
    }

    #[test]
    fn empty_layer_plane_hint_keeps_canvas_selectable_and_restores_with_one_click() {
        let mut state = loaded_app_state();
        state.set_view(ViewMode::Physical);
        state.set_link_plane(Some("overlay".to_owned()));
        assert!(state.filter_empty_intersection());
        let stats = state.projection.as_ref().unwrap().stats();
        assert!(stats.filtered_real_nodes >= 2);
        assert_eq!(stats.filtered_real_links, 0);
        assert_eq!(
            super::filter_empty_hint_text(&state),
            "物理 × Overlay 无链路"
        );
        assert_eq!(super::filters::filter_summary(&state), "物理 × Overlay");

        let layer = filter_empty_hint_layer(&state).expect("compact empty intersection hint");
        let mut hint = OverlayHarness::new(layer);
        let card = hint.overlay_descendant_bounds(&[0]);
        assert!(card.width > 200.0 && card.width <= 360.01);
        assert!(card.height <= 32.0);
        assert_overlay_pointer_blocked(&mut hint, Point::new(card.x + 2.0, card.y + 2.0));

        hint.clear_probe_events();
        let restore = hint.overlay_descendant_bounds(&[0, 0, 2]).center();
        let (pressed, status) = hint.press(restore, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(pressed.is_empty());
        let (released, status) = hint.release(restore, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(released.as_slice(), [Message::ClearFilters]));
        assert!(hint.probe_events().is_empty());

        for message in released {
            let _ = update(&mut state, message);
        }
        assert!(!state.filter_empty_intersection());
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert_eq!(state.layers, ViewMode::Comprehensive.layer_mask());
        assert_eq!(state.link_plane, None);
    }

    #[test]
    fn compact_empty_hint_stays_below_aggregate_return_without_overlapping_canvas_overlays() {
        let mut state = loaded_app_state();
        state.content_logical_size = Size::new(720.0, 480.0);
        state.canvas_logical_size = Some(Size::new(720.0, 400.0));
        state.set_view(ViewMode::Physical);
        state.set_link_plane(Some("overlay".to_owned()));
        state.workbench.legend_expanded = true;
        let aggregate_return = state.capture_reveal_return(TemporaryReturnKind::AggregateDrill);
        state.push_temporary_return(aggregate_return);

        let (legend, zoom, entry, tools, return_banner, hint) = {
            let mut workspace = super::canvas_workspace(&state);
            let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
            let mut tree = tree::Tree::new(&workspace);
            let node = workspace.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(720.0, 400.0)),
            );
            assert_eq!(node.size(), Size::new(720.0, 400.0));
            let layers = layout::Layout::new(&node).children().collect::<Vec<_>>();
            assert_eq!(layers.len(), 8, "unexpected canvas overlay layer order");
            let card_bounds = |layer: &layout::Layout<'_>| {
                layer
                    .children()
                    .next()
                    .expect("canvas overlay should wrap one card")
                    .bounds()
            };
            (
                card_bounds(&layers[2]),
                card_bounds(&layers[3]),
                card_bounds(&layers[4]),
                card_bounds(&layers[5]),
                card_bounds(&layers[6]),
                card_bounds(&layers[7]),
            )
        };
        let viewport = Rectangle::with_size(Size::new(720.0, 400.0));

        for (name, bounds) in [
            ("legend", legend),
            ("zoom", zoom),
            ("filter entry", entry),
            ("tool shelf", tools),
            ("return banner", return_banner),
            ("empty hint", hint),
        ] {
            assert!(
                bounds.x >= viewport.x
                    && bounds.y >= viewport.y
                    && bounds.x + bounds.width <= viewport.x + viewport.width + 0.01
                    && bounds.y + bounds.height <= viewport.y + viewport.height + 0.01,
                "{name} escaped the 720x400 canvas: {bounds:?}"
            );
        }

        let overlaps = |left: Rectangle, right: Rectangle| {
            left.x < right.x + right.width - 0.01
                && right.x < left.x + left.width - 0.01
                && left.y < right.y + right.height - 0.01
                && right.y < left.y + left.height - 0.01
        };
        let cards = [
            ("legend", legend),
            ("zoom", zoom),
            ("filter entry", entry),
            ("tool shelf", tools),
            ("return banner", return_banner),
            ("empty hint", hint),
        ];
        for (left_index, (left_name, left_bounds)) in cards.iter().enumerate() {
            for (right_name, right_bounds) in &cards[left_index + 1..] {
                assert!(
                    !overlaps(*left_bounds, *right_bounds),
                    "{left_name} {left_bounds:?} overlaps {right_name} {right_bounds:?}"
                );
            }
        }
        assert!(
            tools.y + tools.height <= hint.y,
            "empty hint {hint:?} should sit below the tool shelf {tools:?}"
        );
        assert!(
            return_banner.y + return_banner.height <= hint.y,
            "empty hint {hint:?} should sit below the return banner {return_banner:?}"
        );

        state.workbench.drawer = Some(DrawerSide::Right);
        assert!(filter_empty_hint_layer(&state).is_none());
        state.workbench.drawer = None;
        state.workbench.shortcuts_open = true;
        assert!(filter_empty_hint_layer(&state).is_none());
        state.workbench.shortcuts_open = false;
        state.workbench.filter_panel_open = true;
        assert!(filter_empty_hint_layer(&state).is_none());
    }

    #[test]
    fn compact_empty_hint_shrinks_and_truncates_with_its_container() {
        let mut state = loaded_app_state();
        state.canvas_logical_size = Some(Size::new(300.0, 240.0));
        state.set_view(ViewMode::Physical);
        state.set_link_plane(Some("overlay".to_owned()));
        let label = compact_empty_hint_label("物理", "客户超长接入平面 alpha", 300.0);
        assert!(label.ends_with(" 无链路"));
        assert!(label.contains("物理 × "));
        assert!(label.contains('…'));
        assert!(label.chars().count() <= 13);

        let layer = filter_empty_hint_layer(&state).expect("narrow compact hint");
        let hint = OverlayHarness::new_sized(layer, Size::new(300.0, 240.0));
        let card = hint.overlay_descendant_bounds(&[0]);
        let restore = hint.overlay_descendant_bounds(&[0, 0, 2]);
        assert!(card.x >= 12.0);
        assert!(card.x + card.width <= 288.01);
        assert!(card.height <= 32.0);
        assert!(restore.x + restore.width <= card.x + card.width - 6.0);
    }

    #[test]
    fn no_node_layer_keeps_the_true_empty_view_instead_of_an_intersection_hint() {
        let mut state = loaded_scene_state(json!({
            "schema_version": "1.0",
            "network_id": "true-empty-layer",
            "name": "True empty layer",
            "nodes": [
                {"id": "n1", "name": "N1", "status": "up", "layers": ["l3"]},
                {"id": "n2", "name": "N2", "status": "up", "layers": ["l3"]}
            ],
            "ports": [
                {"id": "n1:p0", "node_id": "n1", "name": "P0", "status": "up"},
                {"id": "n2:p0", "node_id": "n2", "name": "P0", "status": "up"}
            ],
            "links": [
                {
                    "id": "l3-overlay",
                    "name": "L3 overlay",
                    "layer": "l3",
                    "source_port": "n1:p0",
                    "target_port": "n2:p0",
                    "direction": "both",
                    "status": "up",
                    "extensions": {
                        "cn.easytopo.datacom": {
                            "plane": "overlay"
                        }
                    }
                }
            ]
        }));
        state.canvas_logical_size = Some(Size::new(720.0, 400.0));
        state.set_view(ViewMode::L2);
        state.set_link_plane(Some("overlay".to_owned()));

        let stats = state.projection.as_ref().unwrap().stats();
        assert_eq!(
            (stats.filtered_real_nodes, stats.filtered_real_links),
            (0, 0)
        );
        assert!(!state.filter_empty_intersection());
        assert_eq!(super::empty_view(&state), Some(ViewMode::L2));
        assert!(filter_empty_hint_layer(&state).is_none());
    }

    #[test]
    fn active_search_pointer_preserves_selection_and_click_cursor_through_update() {
        let mut state = loaded_app_state();
        state.workbench.query = "edge".to_owned();
        state.workbench.search_focused = true;

        let mut element = search_field(&state, false);
        let mut harness = SearchFieldHarness::new(&mut element);
        let input_bounds = harness.input_bounds;
        assert!(input_bounds.width > 100.0);
        let left = Point::new(input_bounds.x + 1.0, input_bounds.center().y);
        let right = Point::new(
            input_bounds.x + input_bounds.width - 1.0,
            input_bounds.center().y,
        );

        let (pressed, status) = harness.press(&mut element, right, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(
                pressed.as_slice(),
                [Message::KeepPointerRegion(PointerRegionKind::SearchInput)]
            ),
            "unexpected messages: {pressed:?}"
        );
        let (moved, status) = harness.move_cursor(&mut element, left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(moved.is_empty());
        let (released, status) = harness.release(&mut element, left, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(released.is_empty());
        let (copied, status) = harness.send_character(
            &mut element,
            "c",
            keyboard::key::Code::KeyC,
            keyboard::Modifiers::COMMAND,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(copied.is_empty());
        assert_eq!(harness.clipboard.standard.as_deref(), Some("edge"));

        drop(element);
        for message in pressed {
            assert_eq!(update(&mut state, message).units(), 0);
        }
        assert!(state.workbench.search_focused);

        let mut element = search_field(&state, false);
        harness.diff(&mut element);
        harness.clipboard.standard = None;
        let (copied, status) = harness.send_character(
            &mut element,
            "c",
            keyboard::key::Code::KeyC,
            keyboard::Modifiers::COMMAND,
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(copied.is_empty());
        assert_eq!(harness.clipboard.standard.as_deref(), Some("edge"));

        let (pressed, status) = harness.press(&mut element, left, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(
                pressed.as_slice(),
                [Message::KeepPointerRegion(PointerRegionKind::SearchInput)]
            ),
            "unexpected messages: {pressed:?}"
        );
        let (released, status) = harness.release(&mut element, left, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(released.is_empty());

        drop(element);
        for message in pressed {
            assert_eq!(update(&mut state, message).units(), 0);
        }

        let mut element = search_field(&state, false);
        harness.diff(&mut element);
        let (typed, status) = harness.send_character(
            &mut element,
            "z",
            keyboard::key::Code::KeyZ,
            keyboard::Modifiers::empty(),
        );
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            typed.as_slice(),
            [Message::SearchChanged(query)] if query == "zedge"
        ));

        let padding = Point::new(2.0, harness.bounds.height / 2.0);
        let (pressed, status) = harness.press(&mut element, padding, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            pressed.as_slice(),
            [Message::KeepPointerRegion(PointerRegionKind::Search)]
        ));
        drop(element);
        let padding_task = update(&mut state, pressed.into_iter().next().unwrap());
        assert_eq!(padding_task.units(), 1);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn zoom_and_empty_overlays_block_pointer_leaks_and_preserve_base_release() {
        let state = loaded_app_state();

        let mut zoom = OverlayHarness::new(zoom_controls(&state));
        let zoom_bounds = zoom.overlay_bounds();
        let zoom_padding = Point::new(zoom_bounds.x + 0.5, zoom_bounds.y + 0.5);
        assert_overlay_pointer_blocked(&mut zoom, zoom_padding);

        zoom.clear_probe_events();
        let percent = zoom.overlay_descendant_bounds(&[0, 1]).center();
        for button in [mouse::Button::Right, mouse::Button::Middle] {
            let (pressed, status) = zoom.press(percent, button);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(pressed.is_empty());
            let (released, status) = zoom.release(percent, button);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(released.is_empty());
            assert!(zoom.probe_events().is_empty());
        }
        let (wheel, status) = zoom.wheel(percent);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(wheel.is_empty());
        assert!(zoom.probe_events().is_empty());

        let (pressed, status) = zoom.press(percent, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(pressed.is_empty());
        let (released, status) = zoom.release(percent, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(released.as_slice(), [Message::Zoom100]));
        assert!(zoom.probe_events().is_empty());

        let mut empty = OverlayHarness::new(empty_view_card(&state, ViewMode::L3));
        let empty_bounds = empty.overlay_bounds();
        let empty_padding = Point::new(empty_bounds.x + 1.0, empty_bounds.y + 1.0);
        let empty_title = empty.overlay_descendant_bounds(&[0, 1]).center();
        assert_overlay_pointer_blocked(&mut empty, empty_padding);
        assert_overlay_pointer_blocked(&mut empty, empty_title);

        empty.clear_probe_events();
        let return_button = empty.overlay_descendant_bounds(&[0, 4]).center();
        let (pressed, status) = empty.press(return_button, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(pressed.is_empty());
        let (released, status) = empty.release(return_button, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            released.as_slice(),
            [Message::SetView(ViewMode::Comprehensive)]
        ));
        assert!(empty.probe_events().is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn narrow_top_bar_fits_720_by_480_and_keeps_open_action() {
        let mut state = loaded_app_state();
        state.content_logical_size = Size::new(720.0, 480.0);
        assert_eq!(search_field_width(720.0), 180.0);

        let mut bar = top_bar(&state);
        let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&bar);
        let node = bar.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, state.content_logical_size),
        );
        assert_eq!(node.size(), Size::new(720.0, TOP_BAR_HEIGHT));

        let row = layout::Layout::new(&node)
            .children()
            .next()
            .expect("top bar row");
        let row_bounds = row.bounds();
        assert_eq!(row.children().count(), 5);
        for child in row.children() {
            let bounds = child.bounds();
            assert!(bounds.x >= row_bounds.x);
            assert!(
                bounds.x + bounds.width <= row_bounds.x + row_bounds.width + 0.01,
                "top bar child overflow: {bounds:?} in {row_bounds:?}"
            );
        }

        let mut actions = OverlayHarness::new(top_actions(&state, true, true));
        let bounds = actions.overlay_bounds();
        assert!(bounds.width <= compact::NARROW_ACTIONS_WIDTH + 8.0);
        let open_center = Point::new(bounds.x + 15.0, bounds.center().y);
        let (pressed, _) = actions.press(open_center, mouse::Button::Left);
        assert!(pressed.is_empty());
        let (released, status) = actions.release(open_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(released.as_slice(), [Message::OpenFile]),
            "unexpected messages: {released:?}"
        );

        actions.clear_probe_events();
        let plugin_center = Point::new(bounds.x + 79.0, bounds.center().y);
        let (pressed, _) = actions.press(plugin_center, mouse::Button::Left);
        assert!(pressed.is_empty());
        let (released, status) = actions.release(plugin_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(released.as_slice(), [Message::OpenPluginCenter]),
            "unexpected messages: {released:?}"
        );
    }

    #[test]
    fn windows_search_keycap_and_long_query_fit_compact_search_box() {
        let mut state = loaded_app_state();
        state.content_logical_size = Size::new(1000.0, 900.0);
        state.workbench.query = "核心节点与汇聚链路搜索测试超长名称".to_owned();
        let width = search_field_width(1000.0);
        assert_eq!(width, 300.0);
        assert!(
            search_text_budget(1000.0, false, "Ctrl+F") < search_text_budget(1000.0, false, "⌘F")
        );

        let mut field =
            search_field_with_shortcut(&state, false, ui::ShortcutLabels::WINDOWS_LINUX.search);
        let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&field);
        let node = field.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, 36.0)),
        );
        assert!(node.size().width <= width + 0.01);
        assert_search_layout_within(layout::Layout::new(&node), node.size());
    }

    fn assert_search_layout_within(layout: layout::Layout<'_>, size: Size) {
        for child in layout.children() {
            let bounds = child.bounds();
            assert!(
                bounds.x >= -0.01
                    && bounds.y >= -0.01
                    && bounds.x + bounds.width <= size.width + 0.01
                    && bounds.y + bounds.height <= size.height + 0.01,
                "search child escaped {size:?}: {bounds:?}"
            );
            assert_search_layout_within(child, size);
        }
    }

    #[test]
    fn compact_view_and_diagnostics_layers_block_outside_pointer_events() {
        let mut state = loaded_app_state();
        state.content_logical_size = Size::new(720.0, 480.0);

        let mut picker = OverlayHarness::new(compact::view_picker(&state));
        let picker_center = picker.overlay_bounds().center();
        let (pressed, status) = picker.press(picker_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            pressed.as_slice(),
            [Message::KeepPointerRegion(PointerRegionKind::ViewMenu)]
        ));
        let (released, status) = picker.release(picker_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(released.as_slice(), [Message::ToggleViewMenu]),
            "unexpected messages: {released:?}"
        );
        for message in pressed {
            let _ = update(&mut state, message);
        }
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(!state.workbench.view_menu_open);
        let _ = update(&mut state, released[0].clone());
        assert!(state.workbench.view_menu_open);

        let menu = compact::view_menu_layer(&state).expect("open view menu layer");
        let mut menu = OverlayHarness::new(menu);
        assert_eq!(menu.overlay_bounds().size(), Size::new(600.0, 400.0));
        let menu_panel_bounds = menu.overlay_descendant_bounds(&[0]);
        assert!((menu_panel_bounds.width - 260.0).abs() < 0.5);
        assert_eq!(
            menu.overlay_descendant_children_count(&[0, 0]),
            7,
            "compact view menu must contain a header, divider, and five presets"
        );
        let menu_padding = Point::new(menu_panel_bounds.x + 2.0, menu_panel_bounds.center().y);
        let (inside_press, status) = menu.press(menu_padding, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            inside_press.as_slice(),
            [Message::KeepPointerRegion(PointerRegionKind::ViewMenu)]
        ));
        assert!(menu.probe_events().is_empty());
        for message in inside_press {
            let _ = update(&mut state, message);
        }
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(
            state.workbench.view_menu_open,
            "a press inside the menu must retain it"
        );
        let (inside_release, status) = menu.release(menu_padding, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(inside_release.is_empty());
        assert!(menu.probe_events().is_empty());

        let option_bounds = menu.overlay_descendant_bounds(&[0, 0, 2]);
        let option_center = option_bounds.center();
        let (option_press, status) = menu.press(option_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            option_press.as_slice(),
            [Message::KeepPointerRegion(PointerRegionKind::ViewMenu)]
        ));
        let (option_release, status) = menu.release(option_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(
            matches!(
                option_release.as_slice(),
                [Message::SetView(view)] if *view == ViewMode::PRESETS[0]
            ),
            "nested pointer regions swallowed the menu option: {option_release:?}"
        );
        assert!(menu.probe_events().is_empty());

        menu.clear_probe_events();
        let released_over_layer = menu.release(menu.base_point, mouse::Button::Left);
        assert_eq!(released_over_layer.1, iced::event::Status::Ignored);
        assert!(released_over_layer.0.is_empty());
        assert_eq!(
            menu.probe_events(),
            [ProbeEvent::MouseReleased(mouse::Button::Left)]
        );

        menu.clear_probe_events();
        let (wheel, status) = menu.wheel(menu.base_point);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(wheel.is_empty());
        assert!(menu.probe_events().is_empty());

        for button in [mouse::Button::Right, mouse::Button::Middle] {
            menu.clear_probe_events();
            let (pressed, status) = menu.press(menu.base_point, button);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(pressed.is_empty());
            let (released, status) = menu.release(menu.base_point, button);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(released.is_empty());
            assert!(menu.probe_events().is_empty());
        }
        menu.clear_probe_events();
        let (outside_press, status) = menu.press(menu.base_point, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(outside_press.is_empty());
        assert!(menu.probe_events().is_empty());
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(
            !state.workbench.view_menu_open,
            "the workspace-level press handler must dismiss an outside press"
        );
        let (outside_release, status) = menu.release(menu.base_point, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(outside_release.is_empty());
        assert!(menu.probe_events().is_empty());

        let mut diagnostics = OverlayHarness::new(compact::diagnostics_button(&state));
        let diagnostics_center = diagnostics.overlay_bounds().center();
        let (pressed, status) = diagnostics.press(diagnostics_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(
            pressed.as_slice(),
            [Message::KeepPointerRegion(PointerRegionKind::Diagnostics)]
        ));
        let (released, status) = diagnostics.release(diagnostics_center, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(matches!(released.as_slice(), [Message::ToggleDiagnostics]));
        for message in pressed {
            let _ = update(&mut state, message);
        }
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        let _ = update(&mut state, released[0].clone());
        assert!(state.workbench.diagnostics_open);

        let panel_layer = compact::diagnostics_layer(&state).expect("open diagnostics layer");
        let mut panel = OverlayHarness::new(panel_layer);
        assert_eq!(panel.overlay_bounds().size(), Size::new(600.0, 400.0));
        let panel_bounds = panel.overlay_descendant_bounds(&[0]);
        assert!((panel_bounds.width - 400.0).abs() < 0.5);
        assert!(
            panel_bounds.height <= 480.0 - TOP_BAR_HEIGHT - 4.0,
            "diagnostics panel exceeded the available window height: {panel_bounds:?}"
        );
        let padding = Point::new(panel_bounds.x + 2.0, panel_bounds.center().y);
        for button in [
            mouse::Button::Left,
            mouse::Button::Right,
            mouse::Button::Middle,
        ] {
            panel.clear_probe_events();
            let (pressed, status) = panel.press(padding, button);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(matches!(
                pressed.as_slice(),
                [Message::KeepPointerRegion(PointerRegionKind::Diagnostics)]
            ));
            assert!(panel.probe_events().is_empty());
            let (released, status) = panel.release(padding, button);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(released.is_empty());
            assert!(panel.probe_events().is_empty());
        }
        panel.clear_probe_events();
        let (wheel, status) = panel.wheel(padding);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(wheel.is_empty());
        assert!(panel.probe_events().is_empty());

        panel.clear_probe_events();
        let (released_over_layer, status) = panel.release(panel.base_point, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Ignored);
        assert!(released_over_layer.is_empty());
        assert_eq!(
            panel.probe_events(),
            [ProbeEvent::MouseReleased(mouse::Button::Left)]
        );

        panel.clear_probe_events();
        let (pressed, status) = panel.press(panel.base_point, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(pressed.is_empty());
        assert!(panel.probe_events().is_empty());
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(!state.workbench.diagnostics_open);
        let (released, status) = panel.release(panel.base_point, mouse::Button::Left);
        assert_eq!(status, iced::event::Status::Captured);
        assert!(released.is_empty());
        assert!(panel.probe_events().is_empty());
    }

    #[test]
    fn search_pager_previous_and_next_controls_send_opposite_directions() {
        assert_eq!(SEARCH_PREVIOUS_GLYPH, "‹");

        for (direction, expected_delta) in [(-1, -1), (1, 1)] {
            let mut control = OverlayHarness::new(search_page_button(direction, true));
            let center = control.overlay_bounds().center();
            let _ = control.press(center, mouse::Button::Left);
            let (released, status) = control.release(center, mouse::Button::Left);
            assert_eq!(status, iced::event::Status::Captured);
            assert!(
                matches!(
                    released.as_slice(),
                    [Message::SearchPage(delta)] if *delta == expected_delta
                ),
                "unexpected search pager messages: {released:?}"
            );
        }
    }

    #[test]
    fn narrow_left_panel_fits_short_group_tree_and_bounds_long_pages() {
        let mut state = loaded_app_state();
        state.content_logical_size = Size::new(720.0, 480.0);
        state.workbench.evidence_expanded = true;
        state.workbench.drawer = Some(DrawerSide::Left);
        let short_rows = state.workbench.group_tree_visible_indices().len();
        let short_height = short_rows as f32 * GROUP_TREE_ROW_PITCH;
        assert_eq!(sidebar_group_tree_height(&state), short_height);
        assert!(short_height < 180.0);

        let mut panel = left_panel(&state, true);
        let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&panel);
        let node = panel.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, state.content_logical_size),
        );
        assert_eq!(node.size(), Size::new(LEFT_PANEL_WIDTH, 480.0));
        assert!(
            layout_contains_height(&node, short_height),
            "short group page did not shrink to its row count"
        );

        let mut long_tree = vec![group_entry("root", Vec::new(), 0, 40)];
        long_tree.extend(
            (1..=40).map(|index| {
                group_entry(&format!("child{index:03}"), vec!["root".to_owned()], 1, 0)
            }),
        );
        state.summary.as_mut().unwrap().group_tree = long_tree.clone();
        state
            .workbench
            .rebuild_group_tree_index(&long_tree, &HashSet::new());
        assert_eq!(sidebar_group_tree_height(&state), 180.0);

        let mut panel = left_panel(&state, true);
        let mut tree = tree::Tree::new(&panel);
        let node = panel.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, state.content_logical_size),
        );
        let outer_scroll = layout::Layout::new(&node)
            .children()
            .next()
            .expect("whole-sidebar scrollable");
        assert!((outer_scroll.bounds().height - 480.0).abs() < 0.5);
        let content = outer_scroll
            .children()
            .next()
            .expect("scrollable panel content");
        assert!(
            content.bounds().height > 480.0,
            "sidebar content was compressed into the viewport: {:?}",
            content.bounds()
        );
        assert!(
            layout_contains_height(&node, 180.0),
            "group tree lost its bounded viewport height"
        );
    }
}
