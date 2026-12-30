use std::time::Duration;

use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, scrollable, space, text, tooltip, Column};
use iced::{Alignment, Color, Element, Length, Padding};
use topo_core::Severity;

use super::super::search_shortcuts::PointerRegion;
use super::super::{AppState, Message, TOP_BAR_HEIGHT};
use super::{truncate_chars, PointerRegionKind};
use crate::analysis::ViewMode;
use crate::icons::Icon;
use crate::ui;

pub(super) const COMPACT_VIEW_PICKER_WIDTH: f32 = 104.0;
pub(super) const NARROW_ACTIONS_WIDTH: f32 = 191.0;
const TOP_BAR_HORIZONTAL_PADDING: f32 = 10.0;
const TOP_ROW_SPACING: f32 = 6.0;
const OVERLAY_TOP_GAP: f32 = 4.0;
const VIEW_MENU_WIDTH: f32 = 260.0;
const DIAGNOSTICS_WIDTH: f32 = 400.0;
const DIAGNOSTICS_BODY_HEIGHT: f32 = 280.0;
const DIAGNOSTIC_RECORD_LIMIT: usize = 8;
const DATACOM_ISSUE_LIMIT: usize = 6;
const DIAGNOSTIC_MESSAGE_CHARS: usize = 64;
const DIAGNOSTIC_LOCATION_CHARS: usize = 36;
const DATACOM_PATH_CHARS: usize = 48;
const DIAGNOSTICS_RIGHT_OFFSET: f32 = 91.0;

pub(super) fn view_picker(state: &AppState) -> Element<'static, Message> {
    let active = state.workbench.view_menu_open;
    let color = if active { ui::PRIMARY } else { ui::TEXT };
    let trigger = button(
        row![
            ui::icon(super::view_icon(state.view_mode), 13.0, color),
            text(super::view_label(state.view_mode))
                .size(12)
                .font(ui::medium_font())
                .color(color),
            ui::icon(Icon::ChevronDown, 12.0, ui::TEXT_SECONDARY),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleViewMenu)
    .style(if active {
        ui::toolbar_toggle_active_style
    } else {
        ui::secondary_toolbar_button_style
    })
    .padding([5, 7])
    .width(Length::Fixed(COMPACT_VIEW_PICKER_WIDTH))
    .height(Length::Fixed(34.0));
    PointerRegion::new(
        trigger,
        Message::KeepPointerRegion(PointerRegionKind::ViewMenu),
    )
    .into()
}

pub(super) fn diagnostics_button(state: &AppState) -> Element<'static, Message> {
    let active = state.workbench.diagnostics_open;
    let has_diagnostics = diagnostic_total(state) > 0;
    let color = if active {
        ui::PRIMARY
    } else if has_diagnostics {
        ui::DEGRADED
    } else {
        ui::TEXT_SECONDARY
    };
    let control = tooltip(
        button(ui::icon(Icon::ShieldAlert, 15.0, color))
            .on_press(Message::ToggleDiagnostics)
            .style(if active {
                ui::toolbar_toggle_active_style
            } else {
                ui::secondary_toolbar_button_style
            })
            .padding([8, 8])
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0)),
        super::tooltip_label("校验与诊断"),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .delay(Duration::from_millis(350));
    PointerRegion::new(
        control,
        Message::KeepPointerRegion(PointerRegionKind::Diagnostics),
    )
    .into()
}

pub(super) fn view_menu_layer(state: &AppState) -> Option<Element<'static, Message>> {
    if state.content_logical_size.width >= 960.0 {
        return None;
    }
    let panel = view_menu_panel(state)?;
    Some(
        PointerRegion::blocking(position_overlay(
            panel,
            TOP_BAR_HORIZONTAL_PADDING + NARROW_ACTIONS_WIDTH + TOP_ROW_SPACING,
        ))
        .into(),
    )
}

pub(super) fn view_menu_panel(state: &AppState) -> Option<Element<'static, Message>> {
    if !state.workbench.view_menu_open {
        return None;
    }
    let mut children: Vec<Element<'static, Message>> = vec![row![
        text("切换视图")
            .size(12)
            .font(ui::semibold_font())
            .color(ui::TEXT),
        space::horizontal(),
        text(format!("当前 {}", super::view_label(state.view_mode)))
            .size(12)
            .color(ui::TEXT_SECONDARY),
    ]
    .align_y(Alignment::Center)
    .into()];
    children.push(ui::hairline());
    children.extend(
        ViewMode::PRESETS
            .into_iter()
            .map(|view| view_menu_option(view, state.view_mode == view)),
    );
    let panel = container(
        Column::with_children(children)
            .spacing(4)
            .width(Length::Fill),
    )
    .padding(10)
    .width(Length::Fixed(VIEW_MENU_WIDTH))
    .style(|_| ui::search_dropdown_style());
    Some(
        PointerRegion::new(
            panel,
            Message::KeepPointerRegion(PointerRegionKind::ViewMenu),
        )
        .into(),
    )
}

pub(super) fn view_menu_option(view: ViewMode, active: bool) -> Element<'static, Message> {
    let color = if active {
        ui::PRIMARY
    } else {
        ui::TEXT_SECONDARY
    };
    button(
        row![
            container(ui::icon(super::view_icon(view), 15.0, color))
                .width(Length::Fixed(28.0))
                .height(Length::Fixed(28.0))
                .center_x(Length::Fixed(28.0))
                .center_y(Length::Fixed(28.0))
                .style(|_| ui::result_icon_style()),
            Column::with_children(vec![
                text(super::view_label(view))
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .into(),
                text(super::view_description(view))
                    .size(11)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(1)
            .width(Length::Fill),
            if active {
                ui::icon(Icon::Check, 14.0, ui::PRIMARY)
            } else {
                ui::icon(Icon::ChevronRight, 13.0, ui::TEXT_MUTED)
            },
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .on_press(Message::SetView(view))
    .style(ui::search_result_style(active))
    .padding([7, 8])
    .width(Length::Fill)
    .into()
}

pub(super) fn diagnostics_layer(state: &AppState) -> Option<Element<'static, Message>> {
    if state.content_logical_size.width >= 960.0 {
        return None;
    }
    let panel = diagnostics_panel(state)?;
    Some(PointerRegion::blocking(position_overlay(panel, DIAGNOSTICS_RIGHT_OFFSET)).into())
}

pub(super) fn diagnostics_panel(state: &AppState) -> Option<Element<'static, Message>> {
    if !state.workbench.diagnostics_open {
        return None;
    }
    let mut children: Vec<Element<'static, Message>> = vec![row![
        ui::icon(Icon::ShieldAlert, 16.0, ui::PRIMARY),
        text("校验与诊断")
            .size(13)
            .font(ui::semibold_font())
            .color(ui::TEXT),
        space::horizontal(),
        button(ui::icon(Icon::X, 13.0, ui::TEXT_SECONDARY))
            .on_press(Message::ToggleDiagnostics)
            .style(ui::ghost_button_style)
            .padding([3, 4]),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()];
    children.push(ui::hairline());

    let mut body: Vec<Element<'static, Message>> = Vec::new();
    body.push(section_header(
        "信息包校验",
        format!("{} 条记录", state.diagnostics.len()),
    ));
    if state.diagnostics.is_empty() {
        body.push(muted_note("信息包未报告校验诊断。"));
    } else {
        body.extend(
            state
                .diagnostics
                .iter()
                .take(DIAGNOSTIC_RECORD_LIMIT)
                .map(diagnostic_row),
        );
        if state.diagnostics.len() > DIAGNOSTIC_RECORD_LIMIT {
            body.push(muted_note(format!(
                "仅显示前 {DIAGNOSTIC_RECORD_LIMIT} 条，共 {} 条。",
                state.diagnostics.len()
            )));
        }
    }

    body.push(section_header(
        "声明校验",
        format!("{} 个问题", datacom_total(state)),
    ));
    if let Some(scene) = state.scene.as_ref() {
        let total = scene.datacom().issue_count();
        let retained = scene.datacom().issues().len();
        if total == 0 {
            body.push(muted_note("未发现声明结构或字段问题。"));
        } else if retained == 0 {
            body.push(muted_note(format!(
                "共记录 {total} 个问题，当前没有可显示的明细。"
            )));
        } else {
            body.extend(
                super::inspector::datacom_issue_rows(scene, 0, retained.min(DATACOM_ISSUE_LIMIT))
                    .into_iter()
                    .map(datacom_issue_row),
            );
            if total > retained.min(DATACOM_ISSUE_LIMIT) {
                body.push(muted_note(format!(
                    "仅显示前 {} 条，共 {total} 个问题。",
                    retained.min(DATACOM_ISSUE_LIMIT)
                )));
            }
        }
    } else {
        body.push(muted_note("载入信息包后查看声明诊断。"));
    }

    let body = scrollable(
        container(Column::with_children(body).spacing(5).width(Length::Fill))
            .padding(Padding::ZERO.right(8.0))
            .width(Length::Fill),
    )
    .height(Length::Fixed(DIAGNOSTICS_BODY_HEIGHT))
    .width(Length::Fill);
    children.push(body.into());

    let panel = container(
        Column::with_children(children)
            .spacing(7)
            .width(Length::Fill),
    )
    .padding(10)
    .width(Length::Fixed(DIAGNOSTICS_WIDTH))
    .style(|_| ui::search_dropdown_style());
    Some(
        PointerRegion::new(
            panel,
            Message::KeepPointerRegion(PointerRegionKind::Diagnostics),
        )
        .into(),
    )
}

fn position_overlay(
    content: Element<'static, Message>,
    right_padding: f32,
) -> Element<'static, Message> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: TOP_BAR_HEIGHT + OVERLAY_TOP_GAP,
            right: right_padding,
            ..Padding::ZERO
        })
        .align_x(Alignment::End)
        .align_y(Alignment::Start)
        .into()
}

fn diagnostic_total(state: &AppState) -> usize {
    state.diagnostics.len() + datacom_total(state)
}

fn datacom_total(state: &AppState) -> usize {
    state
        .scene
        .as_ref()
        .map_or(0, |scene| scene.datacom().issue_count())
}

fn section_header(title: &'static str, meta: String) -> Element<'static, Message> {
    row![
        text(title)
            .size(12)
            .font(ui::semibold_font())
            .color(ui::TEXT),
        space::horizontal(),
        text(meta).size(11).color(ui::TEXT_SECONDARY),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn diagnostic_row(diagnostic: &topo_core::Diagnostic) -> Element<'static, Message> {
    let (label, background, foreground) = match diagnostic.severity {
        Severity::Error => ("错误", Color::from_rgb8(252, 235, 237), ui::DANGER),
        Severity::Warning => ("警告", Color::from_rgb8(255, 243, 221), ui::DEGRADED),
        Severity::Info => ("信息", ui::SELECTED_BG, ui::PRIMARY),
    };
    let location = diagnostic_location(diagnostic);
    let mut meta: Vec<Element<'static, Message>> = vec![
        ui::badge(label, background, foreground),
        text(diagnostic.code.as_str())
            .size(11)
            .font(ui::mono_font())
            .color(ui::TEXT_SECONDARY)
            .into(),
    ];
    if !location.is_empty() {
        meta.push(space::horizontal().into());
        meta.push(
            text(truncate_chars(&location, DIAGNOSTIC_LOCATION_CHARS))
                .size(11)
                .font(ui::mono_font())
                .color(ui::TEXT_MUTED)
                .wrapping(Wrapping::None)
                .into(),
        );
    }
    container(
        Column::with_children(vec![
            iced::widget::Row::with_children(meta)
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
            text(truncate_chars(
                &diagnostic.message,
                DIAGNOSTIC_MESSAGE_CHARS,
            ))
            .size(12)
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        ])
        .spacing(3),
    )
    .padding(7)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn diagnostic_location(diagnostic: &topo_core::Diagnostic) -> String {
    if let Some(location) = diagnostic
        .pointer
        .as_deref()
        .or(diagnostic.entry.as_deref())
        .or(diagnostic.entity_id.as_deref())
    {
        return location.to_owned();
    }
    match (diagnostic.line, diagnostic.column) {
        (Some(line), Some(column)) => format!("{line}:{column}"),
        (Some(line), None) => format!("第 {line} 行"),
        _ => String::new(),
    }
}

fn datacom_issue_row(issue: super::inspector::DatacomIssueRow) -> Element<'static, Message> {
    container(
        Column::with_children(vec![
            row![
                ui::badge(issue.kind, ui::SELECTED_BG, ui::PRIMARY),
                text(truncate_chars(&issue.path, DATACOM_PATH_CHARS))
                    .size(11)
                    .font(ui::mono_font())
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::None),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            text(truncate_chars(&issue.message, DIAGNOSTIC_MESSAGE_CHARS))
                .size(12)
                .color(ui::TEXT)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(3),
    )
    .padding(7)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn muted_note(label: impl Into<String>) -> Element<'static, Message> {
    text(label.into())
        .size(12)
        .color(ui::TEXT_SECONDARY)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}
