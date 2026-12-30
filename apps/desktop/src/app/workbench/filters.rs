use iced::widget::scrollable::Direction as ScrollDirection;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, scrollable, space, text, tooltip, Column, Row};
use iced::{Alignment, Border, Color, Element, Length, Padding};
use topo_core::{Layer, LayerMask};

use super::super::search_shortcuts::PointerRegion;
use super::super::{truncate_chars, AppState, Message, BOTTOM_BAR_HEIGHT, TOP_BAR_HEIGHT};
use super::{PointerRegionKind, PLANE_PAGE_SIZE};
use crate::analysis::ViewMode;
use crate::icons::Icon;
use crate::ui;

const FILTER_PANEL_WIDTH: f32 = 296.0;
const FILTER_PANEL_TOP: f32 = 58.0;
const FILTER_PANEL_SIDE: f32 = 12.0;
const FILTER_ENTRY_TOP: f32 = 12.0;
const FILTER_ENTRY_BELOW_RETURN: f32 = 58.0;
const FILTER_PANEL_CHROME_HEIGHT: f32 = 72.0;
const MAX_FILTER_BODY_HEIGHT: f32 = 340.0;
const LAYER_ACCENT_WIDTH: f32 = 84.0;
const PLANE_LABEL_CHARS: usize = 16;
const FILTER_CONTENT_RIGHT_INSET: f32 = 8.0;

pub(super) fn canvas_filter_entry(state: &AppState) -> Element<'static, Message> {
    let active = state.link_filter_active();
    let color = if active {
        ui::PRIMARY
    } else {
        ui::TEXT_SECONDARY
    };
    let summary = filter_summary(state);
    let trigger = button(
        row![
            ui::icon(Icon::Layers, 14.0, color),
            text(truncate_chars(&summary, 18))
                .size(12)
                .font(if active {
                    ui::medium_font()
                } else {
                    ui::ui_font()
                })
                .color(if active { ui::PRIMARY } else { ui::TEXT }),
            ui::icon(Icon::ChevronDown, 12.0, ui::TEXT_SECONDARY),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .on_press(Message::ToggleFilterPanel)
    .style(if active {
        ui::toolbar_toggle_active_style
    } else {
        ui::ghost_button_style
    })
    .padding([5, 7])
    .height(Length::Fixed(30.0));

    let mut children: Vec<Element<'static, Message>> = vec![trigger.into()];
    if active {
        children.push(
            button(ui::icon(Icon::X, 12.0, ui::TEXT_SECONDARY))
                .on_press(Message::ClearFilters)
                .style(ui::ghost_button_style)
                .padding([8, 8])
                .height(Length::Fixed(30.0))
                .into(),
        );
    }
    container(
        Row::with_children(children)
            .spacing(1)
            .align_y(Alignment::Center),
    )
    .padding(2)
    .style(|_| ui::floating_card_style())
    .into()
}

pub(super) fn canvas_filter_layer(state: &AppState) -> Option<Element<'static, Message>> {
    if !state.workbench.filter_panel_open {
        return None;
    }
    let panel = PointerRegion::new(
        filter_panel(state),
        Message::KeepPointerRegion(PointerRegionKind::FilterPanel),
    );
    Some(
        PointerRegion::blocking(
            container(panel)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: FILTER_PANEL_TOP,
                    right: FILTER_PANEL_SIDE,
                    ..Padding::ZERO
                })
                .align_x(Alignment::End)
                .align_y(Alignment::Start),
        )
        .into(),
    )
}

pub(super) fn canvas_filter_entry_anchor(state: &AppState) -> Option<Element<'static, Message>> {
    state.scene.as_ref()?;
    let top = if state.incident_hop_return.is_some() || state.reveal_return.is_some() {
        FILTER_ENTRY_BELOW_RETURN
    } else {
        FILTER_ENTRY_TOP
    };
    Some(
        container(canvas_filter_entry(state))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top,
                right: FILTER_PANEL_SIDE,
                ..Padding::ZERO
            })
            .align_x(Alignment::End)
            .align_y(Alignment::Start)
            .into(),
    )
}

pub(super) fn filter_panel(state: &AppState) -> Element<'static, Message> {
    let active = state.link_filter_active();
    let has_planes = has_declared_planes(state);
    let mut header: Vec<Element<'static, Message>> = vec![
        ui::icon(
            Icon::Layers,
            15.0,
            if active {
                ui::PRIMARY
            } else {
                ui::TEXT_SECONDARY
            },
        )
        .into(),
        text(if has_planes {
            "图层与平面"
        } else {
            "图层"
        })
        .size(13)
        .font(ui::semibold_font())
        .color(ui::TEXT)
        .into(),
    ];
    if active {
        header.push(space::horizontal().into());
        header.push(ui::badge("筛选生效", ui::SELECTED_BG, ui::PRIMARY));
        header.push(
            button(ui::icon(Icon::X, 12.0, ui::TEXT_SECONDARY))
                .on_press(Message::CloseFilterPanel)
                .style(ui::ghost_button_style)
                .padding([3, 4])
                .into(),
        );
    } else {
        header.push(space::horizontal().into());
        header.push(
            button(ui::icon(Icon::X, 12.0, ui::TEXT_SECONDARY))
                .on_press(Message::CloseFilterPanel)
                .style(ui::ghost_button_style)
                .padding([3, 4])
                .into(),
        );
    }

    let mut body_children = vec![link_layer_overview(state)];
    if let Some(planes) = link_plane_overview(state) {
        body_children.push(ui::hairline());
        body_children.push(planes);
    }
    let body = Column::with_children(body_children)
        .spacing(6)
        .width(Length::Fill);
    let body_max_height = filter_body_max_height(state);

    container(
        Column::with_children(vec![
            Row::with_children(header)
                .spacing(6)
                .align_y(Alignment::Center)
                .into(),
            ui::hairline(),
            container(
                scrollable(
                    container(body)
                        .padding(Padding::ZERO.right(FILTER_CONTENT_RIGHT_INSET))
                        .width(Length::Fill),
                )
                .direction(ScrollDirection::Vertical(super::sidebar_scrollbar()))
                .height(Length::Shrink)
                .width(Length::Fill),
            )
            .max_height(body_max_height)
            .width(Length::Fill)
            .into(),
        ])
        .spacing(7)
        .width(Length::Fill),
    )
    .padding(10)
    .width(Length::Fixed(FILTER_PANEL_WIDTH))
    .style(|_| ui::search_dropdown_style())
    .into()
}

pub(super) fn filter_sections(state: &AppState) -> Element<'static, Message> {
    let mut children = vec![link_layer_overview(state)];
    if let Some(planes) = link_plane_overview(state) {
        children.push(ui::hairline());
        children.push(planes);
    }
    Column::with_children(children)
        .spacing(8)
        .width(Length::Fill)
        .into()
}

pub(super) fn link_layer_overview(state: &AppState) -> Element<'static, Message> {
    let rows = layer_rows(state);
    Column::with_children(vec![
        row![
            text("链路分层")
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT),
            space::horizontal(),
            text("单击仅看 · 勾选叠加")
                .size(11)
                .color(ui::TEXT_SECONDARY),
        ]
        .align_y(Alignment::Center)
        .into(),
        Column::with_children(rows).spacing(2).into(),
    ])
    .spacing(5)
    .width(Length::Fill)
    .into()
}

pub(super) fn link_plane_overview(state: &AppState) -> Option<Element<'static, Message>> {
    let planes = state
        .summary
        .as_ref()
        .map(|summary| summary.datacom.planes.as_slice())
        .unwrap_or(&[]);
    if planes.is_empty() {
        return None;
    }

    let mut rows = vec![plane_option_row(
        None,
        "全部",
        all_layer_link_count(state),
        state.link_plane.is_none(),
    )];
    let page = state.workbench.plane_page(planes.len());
    let start = page.saturating_mul(PLANE_PAGE_SIZE);
    let end = start.saturating_add(PLANE_PAGE_SIZE).min(planes.len());
    for bucket in &planes[start..end] {
        let active = state.link_plane.as_deref() == bucket.plane.as_deref();
        let label = if bucket.label.trim().is_empty() {
            bucket
                .plane
                .as_deref()
                .map_or("未命名平面", str::trim)
                .to_owned()
        } else {
            bucket.label.clone()
        };
        rows.push(plane_option_row(
            bucket.plane.clone(),
            &label,
            bucket.count_for_layers(state.layers),
            active,
        ));
    }
    let pages = planes.len().div_ceil(PLANE_PAGE_SIZE);
    if pages > 1 {
        rows.push(plane_pager_row(page, pages));
    }
    if state.filter_empty_intersection() {
        rows.push(
            container(
                row![
                    ui::icon(Icon::CircleAlert, 13.0, ui::DEGRADED),
                    text(filter_empty_intersection_label(state))
                        .size(11)
                        .color(ui::DEGRADED)
                        .width(Length::Fill),
                    button(text("一键恢复").size(11).color(ui::PRIMARY))
                        .on_press(Message::ClearFilters)
                        .style(ui::ghost_button_style)
                        .padding([3, 5]),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([4, 6])
            .width(Length::Fill)
            .style(|_| ui::soft_note_style(false))
            .into(),
        );
    }
    Some(
        Column::with_children(vec![
            row![text("链路平面 · 当前图层")
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT),]
            .align_y(Alignment::Center)
            .into(),
            Column::with_children(rows).spacing(2).into(),
        ])
        .spacing(5)
        .width(Length::Fill)
        .into(),
    )
}

fn layer_rows(state: &AppState) -> Vec<Element<'static, Message>> {
    let summary = state.summary.as_ref();
    let physical = summary
        .map(|summary| summary.counts_for(ViewMode::Physical).links)
        .unwrap_or(0);
    let l2 = summary
        .map(|summary| summary.counts_for(ViewMode::L2).links)
        .unwrap_or(0);
    let l3 = summary
        .map(|summary| summary.counts_for(ViewMode::L3).links)
        .unwrap_or(0);
    let total = summary
        .map(|summary| summary.counts_for(ViewMode::Comprehensive).links)
        .unwrap_or(0)
        .max(1);
    [
        (Layer::Physical, "物理", Icon::Cable, physical, ui::PRIMARY),
        (Layer::L2, "L2", Icon::Split, l2, ui::INCIDENT_ORANGE),
        (Layer::L3, "L3", Icon::Radio, l3, ui::NORMAL),
    ]
    .into_iter()
    .map(|(layer, label, icon, count, color)| {
        layer_filter_row(state, layer, label, icon, count, total, color)
    })
    .collect()
}

fn layer_filter_row(
    state: &AppState,
    layer: Layer,
    label: &'static str,
    icon: Icon,
    count: usize,
    total: usize,
    color: Color,
) -> Element<'static, Message> {
    let checked = state.layers.contains(layer);
    let selected_only = state.layers == LayerMask::from_bits(layer.bit());
    let can_toggle = !checked || state.layers.count() > 1;
    let checkbox = button(checkbox_mark(checked))
        .on_press_maybe(can_toggle.then_some(Message::ToggleLayer(layer)))
        .style(ui::ghost_button_style)
        .padding([5, 4])
        .width(Length::Fixed(27.0))
        .height(Length::Fixed(30.0));
    let filled = LAYER_ACCENT_WIDTH * count as f32 / total as f32;
    let track = super::stack(vec![
        container(space::horizontal())
            .width(Length::Fixed(LAYER_ACCENT_WIDTH))
            .height(Length::Fixed(6.0))
            .style(|_| ui::layer_track_style())
            .into(),
        container(space::horizontal())
            .width(Length::Fixed(filled))
            .height(Length::Fixed(6.0))
            .style(move |_| ui::layer_fill_style(color))
            .into(),
    ]);
    let main = button(
        row![
            container(ui::icon(icon, 13.0, color))
                .width(Length::Fixed(20.0))
                .align_x(Alignment::Center),
            text(label)
                .size(12)
                .font(if selected_only {
                    ui::medium_font()
                } else {
                    ui::ui_font()
                })
                .color(if selected_only { ui::PRIMARY } else { ui::TEXT })
                .width(Length::Fixed(34.0)),
            track,
            text(format!("{count} 条"))
                .size(12)
                .font(ui::medium_font())
                .color(ui::TEXT_SECONDARY)
                .width(Length::Fill),
            ui::icon(
                if selected_only {
                    Icon::Check
                } else {
                    Icon::ChevronRight
                },
                12.0,
                if selected_only {
                    ui::PRIMARY
                } else {
                    ui::TEXT_SECONDARY
                },
            ),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .on_press(Message::SelectLayer(layer))
    .style(ui::list_button_style(selected_only))
    .padding([4, 5])
    .width(Length::Fill)
    .height(Length::Fixed(30.0));
    Row::with_children(vec![checkbox.into(), main.into()])
        .spacing(2)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}

fn checkbox_mark(checked: bool) -> Element<'static, Message> {
    let mark: Element<'static, Message> = if checked {
        ui::icon(Icon::Check, 10.0, Color::WHITE).into()
    } else {
        space::horizontal().width(10.0).height(10.0).into()
    };
    container(mark)
        .width(Length::Fixed(16.0))
        .height(Length::Fixed(16.0))
        .center_x(Length::Fixed(16.0))
        .center_y(Length::Fixed(16.0))
        .style(move |_| container::Style {
            background: Some(if checked { ui::PRIMARY } else { Color::WHITE }.into()),
            border: Border {
                color: if checked {
                    ui::PRIMARY
                } else {
                    ui::BORDER_STRONG
                },
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        })
        .into()
}

fn plane_option_row(
    plane: Option<String>,
    label: &str,
    count: usize,
    active: bool,
) -> Element<'static, Message> {
    let display = truncate_chars(label, PLANE_LABEL_CHARS);
    let full = plane_tooltip(plane.as_deref(), label);
    let label_widget: Element<'static, Message> = if display != full {
        tooltip(
            text(display)
                .size(12)
                .font(if active {
                    ui::medium_font()
                } else {
                    ui::ui_font()
                })
                .color(if active { ui::PRIMARY } else { ui::TEXT })
                .wrapping(Wrapping::None),
            container(text(full).size(11).color(Color::WHITE))
                .padding([4, 7])
                .style(|_| ui::tooltip_style()),
            tooltip::Position::Top,
        )
        .gap(5)
        .into()
    } else {
        text(display)
            .size(12)
            .font(if active {
                ui::medium_font()
            } else {
                ui::ui_font()
            })
            .color(if active { ui::PRIMARY } else { ui::TEXT })
            .wrapping(Wrapping::None)
            .into()
    };
    button(
        row![
            ui::icon(
                if active { Icon::Check } else { Icon::CircleDot },
                12.0,
                if active { ui::PRIMARY } else { ui::TEXT_MUTED }
            ),
            container(label_widget).width(Length::Fill),
            text(format!("{count} 条"))
                .size(11)
                .font(ui::medium_font())
                .color(ui::TEXT_SECONDARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(Message::SetLinkPlane(plane))
    .style(ui::list_button_style(active))
    .padding([4, 6])
    .width(Length::Fill)
    .height(Length::Fixed(28.0))
    .into()
}

fn plane_pager_row(page: usize, pages: usize) -> Element<'static, Message> {
    row![
        pager_arrow(-1, page > 0),
        text(format!("{} / {pages}", page + 1))
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        pager_arrow(1, page + 1 < pages),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}

fn pager_arrow(delta: isize, enabled: bool) -> Element<'static, Message> {
    let content: Element<'static, Message> = if delta < 0 {
        text("‹")
            .size(16)
            .color(if enabled {
                ui::TEXT_SECONDARY
            } else {
                ui::TEXT_MUTED
            })
            .into()
    } else {
        ui::icon(
            Icon::ChevronRight,
            12.0,
            if enabled {
                ui::TEXT_SECONDARY
            } else {
                ui::TEXT_MUTED
            },
        )
        .into()
    };
    button(content)
        .on_press_maybe(enabled.then_some(Message::PlanePage(delta)))
        .style(ui::ghost_button_style)
        .padding([2, 5])
        .width(Length::Fixed(26.0))
        .into()
}

fn all_layer_link_count(state: &AppState) -> usize {
    state
        .summary
        .as_ref()
        .map_or(0, |summary| summary.counts_for(state.view_mode).links)
}

fn plane_tooltip(plane: Option<&str>, label: &str) -> String {
    match plane {
        Some(code) if !code.eq_ignore_ascii_case(label) => format!("{label}\n{code}"),
        _ => label.to_owned(),
    }
}

fn has_declared_planes(state: &AppState) -> bool {
    state
        .summary
        .as_ref()
        .is_some_and(|summary| !summary.datacom.planes.is_empty())
}

pub(super) fn selected_plane_label(state: &AppState) -> Option<String> {
    let code = state.link_plane.as_deref()?;
    Some(
        state
            .summary
            .as_ref()
            .and_then(|summary| summary.datacom.plane(code))
            .map_or_else(|| code.to_owned(), |bucket| bucket.label.clone()),
    )
}

pub(super) fn filter_empty_intersection_label(state: &AppState) -> String {
    let plane = selected_plane_label(state).unwrap_or_else(|| "未选平面".to_owned());
    format!("{} × {plane} 无链路", layer_mask_label(state.layers))
}

pub(super) fn filter_summary(state: &AppState) -> String {
    let layers_all = state.layers == ViewMode::Comprehensive.layer_mask();
    let has_planes = has_declared_planes(state);
    let plane = selected_plane_label(state);
    match (state.filter_empty_intersection(), layers_all, plane) {
        (true, _, Some(plane)) => format!("{} × {plane}", layer_mask_label(state.layers)),
        (false, false, Some(plane)) => {
            format!("{} · {plane}", layer_mask_label(state.layers))
        }
        (false, true, Some(plane)) => format!("平面 · {plane}"),
        (false, false, None) => layer_mask_label(state.layers),
        (false, true, None) => {
            if has_planes {
                "图层 / 平面".to_owned()
            } else {
                "图层".to_owned()
            }
        }
        (true, false, None) | (true, true, None) => "空交集".to_owned(),
    }
}

pub(super) fn layer_mask_label(mask: LayerMask) -> String {
    ViewMode::from_layer_mask(mask)
        .map(|view| match view {
            ViewMode::Comprehensive => "综合",
            ViewMode::Physical => "物理",
            ViewMode::L2 => "L2",
            ViewMode::L3 => "L3",
            ViewMode::Logical => "L2+L3",
            ViewMode::PhysicalL2 => "物理+L2",
            ViewMode::PhysicalL3 => "物理+L3",
        })
        .unwrap_or("自定义图层")
        .to_owned()
}

fn filter_body_max_height(state: &AppState) -> f32 {
    let canvas_height = state.canvas_logical_size.map_or(
        state.content_logical_size.height - TOP_BAR_HEIGHT - BOTTOM_BAR_HEIGHT,
        |size| size.height,
    );
    (canvas_height - FILTER_PANEL_TOP - FILTER_PANEL_CHROME_HEIGHT)
        .clamp(0.0, MAX_FILTER_BODY_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::plane_tooltip;

    #[test]
    fn plane_tooltip_removes_case_only_duplicates_and_keeps_custom_values() {
        assert_eq!(plane_tooltip(Some("overlay"), "Overlay"), "Overlay");
        assert_eq!(plane_tooltip(Some("underlay"), "Underlay"), "Underlay");
        assert_eq!(plane_tooltip(Some("control"), "控制面"), "控制面\ncontrol");
        assert_eq!(
            plane_tooltip(
                Some("customer-observability-plane"),
                "customer-observability-plane"
            ),
            "customer-observability-plane"
        );
    }
}
