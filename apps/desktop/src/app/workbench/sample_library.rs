use iced::widget::scrollable::Direction as ScrollDirection;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, scrollable, space, text, Column, Row};
use iced::{Alignment, Element, Length, Padding, Size};

use super::super::search_shortcuts::PointerRegion;
use super::super::Message;
use super::{sample_icon, sidebar_scrollbar, SampleLibraryFilterTab};
use crate::icons::Icon;
use crate::samples::{SampleCategory, SampleDefinition, SampleScale, SAMPLE_CATALOG};
use crate::ui;

const MODAL_MAX_WIDTH: f32 = 1_120.0;
const MODAL_MAX_HEIGHT: f32 = 780.0;
const FILTER_TAB_HEIGHT: f32 = 42.0;
const FILTER_OPTION_HEIGHT: f32 = 32.0;
const SAMPLE_CARD_HEIGHT: f32 = 196.0;
const GRID_GAP: f32 = 10.0;
const SCROLLBAR_CLEARANCE: f32 = 8.0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SampleLibraryState {
    open: bool,
    active_tab: SampleLibraryFilterTab,
    category: Option<SampleCategory>,
    scale: Option<SampleScale>,
    solution_label: Option<String>,
    topology_label: Option<String>,
}

impl SampleLibraryState {
    pub(super) const fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn open(&mut self) {
        *self = Self {
            open: true,
            ..Self::default()
        };
    }

    pub(super) fn close(&mut self) {
        *self = Self::default();
    }

    pub(super) fn set_tab(&mut self, tab: SampleLibraryFilterTab) {
        self.active_tab = tab;
    }

    pub(super) fn set_category(&mut self, category: Option<SampleCategory>) {
        self.category = category;
    }

    pub(super) fn set_scale(&mut self, scale: Option<SampleScale>) {
        self.scale = scale;
    }

    pub(super) fn set_solution_label(&mut self, label: Option<String>) {
        self.solution_label = label;
    }

    pub(super) fn set_topology_label(&mut self, label: Option<String>) {
        self.topology_label = label;
    }

    pub(super) fn clear_filters(&mut self) {
        self.category = None;
        self.scale = None;
        self.solution_label = None;
        self.topology_label = None;
    }

    pub(super) fn active_filter_count(&self) -> usize {
        usize::from(self.category.is_some())
            + usize::from(self.scale.is_some())
            + usize::from(self.solution_label.is_some())
            + usize::from(self.topology_label.is_some())
    }

    pub(super) fn filtered_definitions(&self) -> Vec<SampleDefinition> {
        SAMPLE_CATALOG
            .iter()
            .copied()
            .filter(|definition| self.matches(*definition))
            .collect()
    }

    fn matches(&self, definition: SampleDefinition) -> bool {
        self.category
            .is_none_or(|category| definition.category == category)
            && self.scale.is_none_or(|scale| definition.scale == scale)
            && self
                .solution_label
                .as_deref()
                .is_none_or(|label| definition.solution_label == label)
            && self
                .topology_label
                .as_deref()
                .is_none_or(|label| definition.topology_label == label)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ModalMetrics {
    outer_padding: f32,
    inner_padding: f32,
    modal_width: f32,
    modal_height: f32,
    inner_width: f32,
}

fn modal_metrics(viewport: Size) -> ModalMetrics {
    let compact = viewport.width < 900.0 || viewport.height < 640.0;
    let outer_padding = if compact { 8.0 } else { 16.0 };
    let modal_width = (viewport.width - outer_padding * 2.0).clamp(0.0, MODAL_MAX_WIDTH);
    let modal_height = (viewport.height - outer_padding * 2.0).clamp(0.0, MODAL_MAX_HEIGHT);
    let inner_padding = if compact || modal_width < 520.0 {
        12.0
    } else {
        16.0
    };
    ModalMetrics {
        outer_padding,
        inner_padding,
        modal_width,
        modal_height,
        inner_width: (modal_width - inner_padding * 2.0).max(0.0),
    }
}

pub(super) fn view(
    state: &SampleLibraryState,
    viewport: Size,
) -> Option<Element<'static, Message>> {
    if !state.is_open() {
        return None;
    }
    let metrics = modal_metrics(viewport);
    let filtered = state.filtered_definitions();
    let active_filters = state.active_filter_count();
    let body: Element<'static, Message> = if filtered.is_empty() {
        container(zero_results_state())
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Start)
            .into()
    } else {
        scrollable(
            container(sample_grid(
                &filtered,
                sample_grid_columns(metrics.inner_width),
            ))
            .padding(Padding::ZERO.right(SCROLLBAR_CLEARANCE))
            .width(Length::Fill),
        )
        .direction(ScrollDirection::Vertical(sidebar_scrollbar()))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };
    let modal = container(
        Column::with_children(vec![
            modal_header(),
            ui::hairline(),
            filter_panel(state, metrics.inner_width),
            result_header(filtered.len(), active_filters),
            body,
        ])
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .padding(metrics.inner_padding)
    .width(Length::Fixed(metrics.modal_width))
    .height(Length::Fixed(metrics.modal_height))
    .style(|_| ui::modal_card_style());
    let scrim = container(modal)
        .padding(metrics.outer_padding)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| ui::modal_scrim_style());
    Some(PointerRegion::blocking(scrim).into())
}

fn modal_header() -> Element<'static, Message> {
    let title: Element<'static, Message> = Column::with_children(vec![
        text("试用包样例库")
            .size(18)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .into(),
        text("从 21 个本地信息包中选择；按分类、规模、解决方案与拓扑筛选。")
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ])
    .spacing(2)
    .width(Length::Fill)
    .into();
    row![
        container(ui::icon(Icon::LayoutDashboard, 18.0, ui::PRIMARY))
            .width(Length::Fixed(36.0))
            .height(Length::Fixed(36.0))
            .center_x(Length::Fixed(36.0))
            .center_y(Length::Fixed(36.0))
            .style(|_| ui::result_icon_style()),
        title,
        button(ui::icon(Icon::X, 14.0, ui::TEXT_SECONDARY))
            .on_press(Message::CloseSampleLibrary)
            .style(ui::ghost_button_style)
            .padding([6, 6]),
    ]
    .spacing(10)
    .align_y(Alignment::Start)
    .into()
}

fn filter_panel(state: &SampleLibraryState, width: f32) -> Element<'static, Message> {
    let tab_columns = filter_tab_columns(width);
    let option_columns = filter_option_columns(width);
    container(
        Column::with_children(vec![
            filter_tab_grid(state, tab_columns),
            option_grid(filter_choices(state), option_columns),
        ])
        .spacing(7)
        .width(Length::Fill),
    )
    .padding(8)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn filter_tab_grid(state: &SampleLibraryState, columns: usize) -> Element<'static, Message> {
    let tabs = [
        SampleLibraryFilterTab::Category,
        SampleLibraryFilterTab::Scale,
        SampleLibraryFilterTab::Solution,
        SampleLibraryFilterTab::Topology,
    ];
    let mut rows = Vec::new();
    for chunk in tabs.chunks(columns.max(1)) {
        let mut cells = chunk
            .iter()
            .map(|tab| filter_tab(state, *tab))
            .collect::<Vec<_>>();
        while cells.len() < columns {
            cells.push(space::horizontal().width(Length::Fill).into());
        }
        rows.push(
            Row::with_children(cells)
                .spacing(6)
                .width(Length::Fill)
                .into(),
        );
    }
    Column::with_children(rows).spacing(6).into()
}

fn filter_tab(
    state: &SampleLibraryState,
    tab: SampleLibraryFilterTab,
) -> Element<'static, Message> {
    let selected = state.active_tab == tab;
    let value = match tab {
        SampleLibraryFilterTab::Category => state.category.map_or("全部", SampleCategory::label),
        SampleLibraryFilterTab::Scale => state.scale.map_or("全部", SampleScale::label),
        SampleLibraryFilterTab::Solution => state.solution_label.as_deref().unwrap_or("全部"),
        SampleLibraryFilterTab::Topology => state.topology_label.as_deref().unwrap_or("全部"),
    };
    let color = if selected { ui::PRIMARY } else { ui::TEXT };
    button(
        container(
            text(format!("{} · {value}", tab.label()))
                .size(12)
                .font(if selected {
                    ui::medium_font()
                } else {
                    ui::ui_font()
                })
                .color(color)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
    .on_press(Message::SelectSampleLibraryTab(tab))
    .style(if selected {
        ui::toolbar_toggle_active_style
    } else {
        ui::secondary_toolbar_button_style
    })
    .padding([5, 8])
    .width(Length::Fill)
    .height(Length::Fixed(FILTER_TAB_HEIGHT))
    .into()
}

fn filter_choices(state: &SampleLibraryState) -> Vec<(&'static str, bool, Message)> {
    let mut choices = Vec::new();
    match state.active_tab {
        SampleLibraryFilterTab::Category => {
            choices.push((
                "全部",
                state.category.is_none(),
                Message::SetSampleLibraryCategory(None),
            ));
            choices.extend(SampleCategory::ALL.into_iter().map(|category| {
                (
                    category.label(),
                    state.category == Some(category),
                    Message::SetSampleLibraryCategory(Some(category)),
                )
            }));
        }
        SampleLibraryFilterTab::Scale => {
            choices.push((
                "全部",
                state.scale.is_none(),
                Message::SetSampleLibraryScale(None),
            ));
            choices.extend(SampleScale::ALL.into_iter().map(|scale| {
                (
                    scale.label(),
                    state.scale == Some(scale),
                    Message::SetSampleLibraryScale(Some(scale)),
                )
            }));
        }
        SampleLibraryFilterTab::Solution => {
            choices.push((
                "全部",
                state.solution_label.is_none(),
                Message::SetSampleLibrarySolutionLabel(None),
            ));
            choices.extend(unique_solution_labels().into_iter().map(|label| {
                (
                    label,
                    state.solution_label.as_deref() == Some(label),
                    Message::SetSampleLibrarySolutionLabel(Some(label.to_owned())),
                )
            }));
        }
        SampleLibraryFilterTab::Topology => {
            choices.push((
                "全部",
                state.topology_label.is_none(),
                Message::SetSampleLibraryTopologyLabel(None),
            ));
            choices.extend(unique_topology_labels().into_iter().map(|label| {
                (
                    label,
                    state.topology_label.as_deref() == Some(label),
                    Message::SetSampleLibraryTopologyLabel(Some(label.to_owned())),
                )
            }));
        }
    }
    choices
}

fn option_grid(
    choices: Vec<(&'static str, bool, Message)>,
    columns: usize,
) -> Element<'static, Message> {
    let columns = columns.max(1);
    let mut rows = Vec::new();
    for chunk in choices.chunks(columns) {
        let mut cells = chunk
            .iter()
            .map(|(label, selected, message)| option_chip(label, *selected, message.clone()))
            .collect::<Vec<_>>();
        while cells.len() < columns {
            cells.push(space::horizontal().width(Length::Fill).into());
        }
        rows.push(
            Row::with_children(cells)
                .spacing(6)
                .width(Length::Fill)
                .into(),
        );
    }
    Column::with_children(rows).spacing(6).into()
}

fn option_chip(label: &'static str, selected: bool, message: Message) -> Element<'static, Message> {
    let color = if selected { ui::PRIMARY } else { ui::TEXT };
    button(
        container(
            text(label)
                .size(12)
                .font(if selected {
                    ui::medium_font()
                } else {
                    ui::ui_font()
                })
                .color(color)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
    .on_press(message)
    .style(ui::search_result_style(selected))
    .padding([5, 8])
    .width(Length::Fill)
    .height(Length::Fixed(FILTER_OPTION_HEIGHT))
    .into()
}

fn result_header(result_count: usize, active_filters: usize) -> Element<'static, Message> {
    let count_label = if active_filters == 0 {
        format!("结果 {result_count} / {} 个试用包", SAMPLE_CATALOG.len())
    } else {
        format!(
            "结果 {result_count} / {} · 已选 {active_filters} 项",
            SAMPLE_CATALOG.len()
        )
    };
    let clear_color = if active_filters > 0 {
        ui::PRIMARY
    } else {
        ui::TEXT_MUTED
    };
    row![
        text(count_label)
            .size(12)
            .font(ui::medium_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill),
        button(text("清除筛选").size(12).color(clear_color))
            .on_press_maybe((active_filters > 0).then_some(Message::ClearSampleLibraryFilters),)
            .style(ui::ghost_button_style)
            .padding([4, 7]),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn sample_grid(definitions: &[SampleDefinition], columns: usize) -> Element<'static, Message> {
    let columns = columns.max(1);
    let mut rows = Vec::new();
    for chunk in definitions.chunks(columns) {
        let mut cells = chunk.iter().copied().map(sample_card).collect::<Vec<_>>();
        while cells.len() < columns {
            cells.push(space::horizontal().width(Length::Fill).into());
        }
        rows.push(
            Row::with_children(cells)
                .spacing(GRID_GAP)
                .width(Length::Fill)
                .align_y(Alignment::Start)
                .into(),
        );
    }
    Column::with_children(rows)
        .spacing(GRID_GAP)
        .width(Length::Fill)
        .into()
}

fn sample_card(definition: SampleDefinition) -> Element<'static, Message> {
    let content = Column::with_children(vec![
        row![
            container(ui::icon(sample_icon(definition.id), 17.0, ui::PRIMARY))
                .width(Length::Fixed(34.0))
                .height(Length::Fixed(34.0))
                .center_x(Length::Fixed(34.0))
                .center_y(Length::Fixed(34.0))
                .style(|_| ui::result_icon_style()),
            text(definition.title)
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
            ui::icon(Icon::ChevronRight, 14.0, ui::TEXT_MUTED),
        ]
        .spacing(8)
        .align_y(Alignment::Start)
        .into(),
        text(definition.summary)
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        text(format!(
            "规模 · {} ｜ {} 节点 · {} 链路",
            definition.scale.label(),
            definition.nodes,
            definition.links
        ))
        .size(11)
        .font(ui::medium_font())
        .color(ui::TEXT)
        .wrapping(Wrapping::WordOrGlyph)
        .into(),
        text(format!("解决方案 · {}", definition.solution_label))
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        text(format!("拓扑 · {}", definition.topology_label))
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ])
    .spacing(5)
    .width(Length::Fill);
    button(content)
        .on_press(Message::OpenSample(definition.id))
        .style(ui::welcome_card_style)
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fixed(SAMPLE_CARD_HEIGHT))
        .into()
}

fn zero_results_state() -> Element<'static, Message> {
    container(
        Column::with_children(vec![
            ui::icon(Icon::Search, 22.0, ui::TEXT_MUTED).into(),
            text("没有匹配的试用包")
                .size(14)
                .font(ui::semibold_font())
                .color(ui::TEXT)
                .into(),
            text("调整筛选条件，或清除筛选查看全部 21 个试用包。")
                .size(12)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
            button(text("清除筛选").size(12).color(ui::PRIMARY))
                .on_press(Message::ClearSampleLibraryFilters)
                .style(ui::secondary_toolbar_button_style)
                .padding([7, 12])
                .into(),
        ])
        .spacing(8)
        .align_x(Alignment::Center),
    )
    .padding(24)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn unique_solution_labels() -> Vec<&'static str> {
    unique_catalog_labels(|definition| definition.solution_label)
}

fn unique_topology_labels() -> Vec<&'static str> {
    unique_catalog_labels(|definition| definition.topology_label)
}

fn unique_catalog_labels(select: impl Fn(SampleDefinition) -> &'static str) -> Vec<&'static str> {
    let mut labels = Vec::new();
    for &definition in &SAMPLE_CATALOG {
        let label = select(definition);
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    labels
}

fn sample_grid_columns(width: f32) -> usize {
    if width >= 960.0 {
        3
    } else if width >= 600.0 {
        2
    } else {
        1
    }
}

fn filter_tab_columns(width: f32) -> usize {
    if width >= 560.0 {
        4
    } else if width >= 280.0 {
        2
    } else {
        1
    }
}

fn filter_option_columns(width: f32) -> usize {
    if width >= 1_000.0 {
        7
    } else if width >= 620.0 {
        6
    } else if width >= 430.0 {
        4
    } else if width >= 300.0 {
        3
    } else if width >= 220.0 {
        2
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::{
        filter_option_columns, filter_tab_columns, modal_metrics, sample_grid_columns,
        unique_solution_labels, unique_topology_labels, SampleLibraryState,
    };
    use crate::samples::{SampleCategory, SampleScale, SAMPLE_CATALOG};
    use iced::Size;

    #[test]
    fn sample_library_filters_cover_all_catalog_entries_and_combine_dimensions() {
        let mut state = SampleLibraryState::default();
        state.open();
        assert_eq!(state.filtered_definitions().len(), SAMPLE_CATALOG.len());
        assert_eq!(state.active_filter_count(), 0);

        for definition in SAMPLE_CATALOG {
            let mut filtered = SampleLibraryState::default();
            filtered.open();
            filtered.set_category(Some(definition.category));
            filtered.set_scale(Some(definition.scale));
            filtered.set_solution_label(Some(definition.solution_label.to_owned()));
            filtered.set_topology_label(Some(definition.topology_label.to_owned()));

            let results = filtered.filtered_definitions();
            assert!(
                results
                    .iter()
                    .any(|candidate| candidate.id == definition.id),
                "{} should be reachable through all four filters",
                definition.title
            );
            assert!(results.iter().all(|candidate| {
                candidate.category == definition.category
                    && candidate.scale == definition.scale
                    && candidate.solution_label == definition.solution_label
                    && candidate.topology_label == definition.topology_label
            }));
            assert_eq!(filtered.active_filter_count(), 4);
        }

        let mut zero = SampleLibraryState::default();
        zero.open();
        zero.set_category(Some(SampleCategory::DataCenter));
        zero.set_scale(Some(SampleScale::Stress));
        assert!(zero.filtered_definitions().is_empty());

        zero.clear_filters();
        assert_eq!(zero.filtered_definitions().len(), SAMPLE_CATALOG.len());
        assert_eq!(zero.active_filter_count(), 0);
        assert_eq!(unique_solution_labels().len(), 12);
        assert_eq!(unique_topology_labels().len(), 12);
    }

    #[test]
    fn sample_library_modal_metrics_and_grids_stay_bounded() {
        for (viewport, expected_sample_columns, expected_option_columns) in [
            (Size::new(360.0, 640.0), 1, 3),
            (Size::new(720.0, 480.0), 2, 6),
            (Size::new(1_440.0, 900.0), 3, 7),
        ] {
            let metrics = modal_metrics(viewport);
            assert!(metrics.modal_width <= viewport.width);
            assert!(metrics.modal_height <= viewport.height);
            assert!(metrics.modal_width <= 1_120.0);
            assert!(metrics.modal_height <= 780.0);
            assert!(metrics.inner_width > 0.0);
            assert_eq!(
                sample_grid_columns(metrics.inner_width),
                expected_sample_columns
            );
            assert!(filter_tab_columns(metrics.inner_width) >= 2);
            assert_eq!(
                filter_option_columns(metrics.inner_width),
                expected_option_columns
            );
        }
    }
}
