use std::time::Duration;

use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, space, text, tooltip, Column};
use iced::{Alignment, Color, Element, Length, Theme};
use topo_core::Layer;

use super::super::search_shortcuts::PointerRegion;
#[cfg(test)]
use super::super::SceneOrigin;
use super::super::{AppState, Message};
use super::CanvasTool;
use crate::icons::Icon;
#[cfg(test)]
use crate::pipeline::BuiltinNetwork;
use crate::ui;

pub(super) fn tool_shelf(state: &AppState) -> Element<'static, Message> {
    let locked = state.loading || state.load_error.is_some() || state.pending_replacement.is_some();
    let select = tool_mode_button(
        Icon::SquareDashedMousePointer,
        "选取",
        CanvasTool::Select,
        state.workbench.canvas_tool == CanvasTool::Select,
        locked,
        "选取：框选并拖动网元",
    );
    let pan = tool_mode_button(
        Icon::Hand,
        "平移",
        CanvasTool::Pan,
        state.workbench.canvas_tool == CanvasTool::Pan,
        locked,
        "平移：左键拖动移动画布",
    );
    let shortcuts = icon_tooltip_button(
        Icon::Keyboard,
        Message::ToggleShortcuts,
        if state.workbench.shortcuts_open {
            "收起快捷键面板"
        } else {
            "打开快捷键面板"
        },
        state.workbench.shortcuts_open,
        locked,
    );
    let shelf = container(
        row![
            select,
            pan,
            container(space::horizontal())
                .width(Length::Fixed(1.0))
                .height(Length::Fixed(18.0))
                .style(|_: &Theme| ui::divider_style()),
            shortcuts,
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding(3)
    .style(|_| ui::floating_card_style());
    PointerRegion::blocking(shelf).into()
}

fn tool_mode_button(
    icon: Icon,
    label: &'static str,
    tool: CanvasTool,
    active: bool,
    locked: bool,
    tooltip_text: &'static str,
) -> Element<'static, Message> {
    let color = if active {
        ui::PRIMARY
    } else {
        ui::TEXT_SECONDARY
    };
    let button = button(
        row![
            ui::icon(icon, 14.0, color),
            text(label)
                .size(12)
                .font(if active {
                    ui::semibold_font()
                } else {
                    ui::medium_font()
                })
                .color(if active { ui::PRIMARY } else { ui::TEXT }),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .on_press_maybe((!locked).then_some(Message::SetCanvasTool(tool)))
    .style(if active {
        ui::toolbar_toggle_active_style
    } else {
        ui::floating_button_style
    })
    .padding([5, 7])
    .height(Length::Fixed(30.0));
    tooltip(
        button,
        tooltip_label(tooltip_text),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .delay(Duration::from_millis(300))
    .into()
}

fn icon_tooltip_button(
    icon: Icon,
    message: Message,
    label: &'static str,
    active: bool,
    locked: bool,
) -> Element<'static, Message> {
    let color = if active {
        ui::PRIMARY
    } else {
        ui::TEXT_SECONDARY
    };
    tooltip(
        button(ui::icon(icon, 15.0, color))
            .on_press_maybe((!locked).then_some(message))
            .style(if active {
                ui::toolbar_toggle_active_style
            } else {
                ui::ghost_button_style
            })
            .padding([7, 7])
            .width(Length::Fixed(30.0))
            .height(Length::Fixed(30.0)),
        tooltip_label(label),
        tooltip::Position::Bottom,
    )
    .gap(6)
    .delay(Duration::from_millis(300))
    .into()
}

pub(super) fn shortcuts_panel(state: &AppState) -> Option<Element<'static, Message>> {
    if !state.workbench.shortcuts_open
        || state.loading
        || state.load_error.is_some()
        || state.pending_replacement.is_some()
    {
        return None;
    }
    let mut children: Vec<Element<'static, Message>> = vec![row![
        ui::icon(Icon::Keyboard, 15.0, ui::PRIMARY),
        text("快捷键")
            .size(13)
            .font(ui::semibold_font())
            .color(ui::TEXT),
        space::horizontal(),
        button(ui::icon(Icon::X, 13.0, ui::TEXT_SECONDARY))
            .on_press(Message::ToggleShortcuts)
            .style(ui::ghost_button_style)
            .padding([3, 4]),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()];
    children.push(ui::hairline());
    children.extend(shortcut_rows(ui::shortcut_labels()));
    let panel = container(Column::with_children(children).spacing(6))
        .padding(10)
        .width(Length::Fixed(316.0))
        .style(|_| ui::floating_card_style());
    Some(PointerRegion::blocking(panel).into())
}

fn shortcut_rows(labels: ui::ShortcutLabels) -> Vec<Element<'static, Message>> {
    vec![
        shortcut_row(None, "框选", &["左键拖动空白"]),
        shortcut_row(None, "追加选择", &["Shift", "点击 / 框选"]),
        shortcut_row(None, "切换选择", &[labels.toggle_selection, "点击 / 框选"]),
        shortcut_row(None, "全选可见网元", &[labels.select_all]),
        shortcut_row(None, "适应选区 / 全图", &["F"]),
        shortcut_row(None, "平移画布", &["Space + 拖动", "中键拖动"]),
        shortcut_row(Some(Icon::Search), "搜索", &[labels.search]),
        shortcut_row(None, "打开文件", &[labels.open_file]),
        shortcut_row(None, "另存布局", &[labels.save_layout]),
        shortcut_row(Some(Icon::Undo2), "撤销布局", &[labels.undo]),
        shortcut_row(Some(Icon::Redo2), "重做布局", &[labels.redo]),
        shortcut_row(None, "关闭 / 取消", &["Esc"]),
    ]
}

fn shortcut_row(
    icon: Option<Icon>,
    label: &'static str,
    keys: &[&'static str],
) -> Element<'static, Message> {
    let mut children: Vec<Element<'static, Message>> = Vec::with_capacity(keys.len() + 2);
    if let Some(icon) = icon {
        children.push(ui::icon(icon, 12.0, ui::TEXT_SECONDARY).into());
    }
    children.push(
        text(label)
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .width(Length::Fill)
            .into(),
    );
    for key in keys {
        children.push(
            container(text(*key).size(11).color(ui::TEXT))
                .padding([2, 5])
                .style(|_| ui::keycap_style())
                .into(),
        );
    }
    iced::widget::Row::with_children(children)
        .spacing(5)
        .align_y(Alignment::Center)
        .into()
}

fn tooltip_label(label: &'static str) -> Element<'static, Message> {
    container(text(label).size(12).color(Color::WHITE))
        .padding([4, 7])
        .style(|_| ui::tooltip_style())
        .into()
}

pub(super) fn canvas_legend(state: &AppState) -> Element<'static, Message> {
    if !state.workbench.legend_expanded {
        return button(
            row![
                ui::icon(Icon::Eye, 13.0, ui::TEXT_SECONDARY),
                text("图例")
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::TEXT_SECONDARY),
                ui::icon(Icon::ChevronRight, 12.0, ui::TEXT_SECONDARY),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleLegend)
        .style(ui::floating_button_style)
        .padding([6, 9])
        .into();
    }
    let mut rows: Vec<Element<'static, Message>> = vec![row![
        text("图例")
            .size(12)
            .font(ui::semibold_font())
            .color(ui::TEXT),
        space::horizontal(),
        button(ui::icon(Icon::X, 13.0, ui::TEXT_SECONDARY))
            .on_press(Message::ToggleLegend)
            .style(ui::ghost_button_style)
            .padding([2, 4]),
    ]
    .align_y(Alignment::Center)
    .into()];
    if state.layers.contains(Layer::Physical) {
        rows.push(legend_line_row(
            LineSwatch::Solid,
            "实体链路",
            ui::TEXT_SECONDARY,
        ));
    }
    if state.layers.contains(Layer::L2) {
        rows.push(legend_line_row(
            LineSwatch::Dashed,
            "L2 链路",
            ui::TEXT_SECONDARY,
        ));
    }
    if state.layers.contains(Layer::L3) {
        rows.push(legend_line_row(
            LineSwatch::Dotted,
            "L3 关系",
            ui::TEXT_SECONDARY,
        ));
    }
    rows.push(
        row![
            status_dot(ui::NORMAL),
            text("正常").size(12).color(ui::TEXT_SECONDARY),
            status_dot(ui::DEGRADED),
            text("劣化").size(12).color(ui::TEXT_SECONDARY),
            status_dot(ui::DANGER),
            text("中断").size(12).color(ui::TEXT_SECONDARY),
            status_dot(ui::TEXT_MUTED),
            text("未知").size(12).color(ui::TEXT_SECONDARY),
        ]
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
    );
    if state.incident.is_some() {
        rows.push(
            row![
                status_dot(ui::DANGER),
                text("事故源").size(12).color(ui::TEXT_SECONDARY),
                status_dot(ui::INCIDENT_ORANGE),
                text("1–4 跳").size(12).color(ui::TEXT_SECONDARY),
                status_dot(ui::INCIDENT_PURPLE),
                text("5–8 跳").size(12).color(ui::TEXT_SECONDARY),
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into(),
        );
        rows.push(legend_line_row(
            LineSwatch::Dashed,
            "承载关联端点",
            ui::INCIDENT_PURPLE,
        ));
    }
    let legend = container(Column::with_children(rows).spacing(5))
        .padding(9)
        .width(Length::Fixed(220.0))
        .style(|_| ui::floating_card_style());
    PointerRegion::blocking(legend).into()
}

#[derive(Clone, Copy)]
enum LineSwatch {
    Solid,
    Dashed,
    Dotted,
}

fn legend_line_row(
    swatch: LineSwatch,
    label: &'static str,
    color: Color,
) -> Element<'static, Message> {
    let segments: Vec<Element<'static, Message>> = match swatch {
        LineSwatch::Solid => vec![segment(color, 22.0)],
        LineSwatch::Dashed => (0..3).map(|_| segment(color, 5.0)).collect(),
        LineSwatch::Dotted => (0..4).map(|_| segment(color, 2.5)).collect(),
    };
    row![
        iced::widget::Row::with_children(segments)
            .spacing(2)
            .align_y(Alignment::Center),
        text(label).size(12).color(ui::TEXT_SECONDARY),
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .into()
}

fn segment(color: Color, width: f32) -> Element<'static, Message> {
    container(space::horizontal())
        .width(Length::Fixed(width))
        .height(Length::Fixed(2.0))
        .style(move |_| container::Style {
            background: Some(color.into()),
            ..Default::default()
        })
        .into()
}

fn status_dot(color: Color) -> Element<'static, Message> {
    container(space::horizontal())
        .width(Length::Fixed(8.0))
        .height(Length::Fixed(8.0))
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: iced::Border {
                color,
                width: 0.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub(super) fn current_package_card(state: &AppState) -> Element<'static, Message> {
    let title = state
        .scene
        .as_ref()
        .map(|scene| scene.snapshot().name.clone())
        .unwrap_or_else(|| "当前信息包".to_owned());
    let file_name = state
        .fixture_path
        .as_ref()
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| "尚未载入".to_owned());
    let counts = state.scene.as_ref().map(|scene| {
        let snapshot = scene.snapshot();
        format!(
            "{} 台网元 · {} 条链路",
            snapshot.nodes.len(),
            snapshot.links.len()
        )
    });
    let locked = state.pending_layout.is_some();
    let save_enabled = state.scene.is_some() && !locked;
    let open = button(
        row![
            ui::icon(Icon::FolderOpen, 13.0, Color::WHITE),
            text("打开")
                .size(12)
                .font(ui::medium_font())
                .color(Color::WHITE),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .on_press_maybe((!locked).then_some(Message::OpenFile))
    .style(ui::primary_small_button_style)
    .padding([6, 8])
    .width(Length::Fill);
    let save = button(
        row![
            ui::icon(Icon::FileText, 13.0, ui::TEXT_SECONDARY),
            text("另存布局").size(12).color(ui::TEXT),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .on_press_maybe(save_enabled.then_some(Message::SaveLayout))
    .style(ui::secondary_small_button_style)
    .padding([6, 8])
    .width(Length::Fill);

    let mut children: Vec<Element<'static, Message>> = vec![
        row![
            ui::icon(Icon::FileText, 14.0, ui::PRIMARY),
            text("当前信息包")
                .size(12)
                .font(ui::medium_font())
                .color(ui::TEXT_SECONDARY),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        text(title)
            .size(13)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        text(super::truncate_chars(&file_name, 30))
            .size(11)
            .font(ui::mono_font())
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ];
    if let Some(counts) = counts {
        children.push(
            text(counts)
                .size(11)
                .color(ui::TEXT_MUTED)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        );
    }
    children.push(
        row![open, save]
            .spacing(5)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
    );
    container(
        Column::with_children(children)
            .spacing(6)
            .width(Length::Fill),
    )
    .padding(9)
    .width(Length::Fill)
    .style(|_| ui::card_style())
    .into()
}

#[cfg(test)]
fn selected_builtin(origin: Option<SceneOrigin>) -> Option<BuiltinNetwork> {
    match origin {
        Some(SceneOrigin::Builtin(entry)) => Some(entry),
        Some(SceneOrigin::File | SceneOrigin::Plugin) | None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{current_package_card, selected_builtin, shortcut_rows};
    use crate::app::{boot, SceneOrigin};
    use crate::cli::CliOptions;
    use crate::pipeline::BuiltinNetwork;
    use crate::samples::{resolve_sample, SampleId};
    use crate::ui;
    use iced::advanced::{layout, widget::tree};
    use iced::Size;

    #[test]
    fn external_file_has_no_selected_builtin_example() {
        assert_eq!(selected_builtin(Some(SceneOrigin::File)), None);
        assert_eq!(selected_builtin(None), None);
        assert_eq!(
            selected_builtin(Some(SceneOrigin::Builtin(BuiltinNetwork::Campus))),
            Some(BuiltinNetwork::Campus)
        );
    }

    #[test]
    fn windows_shortcut_rows_fit_the_shortcut_panel() {
        let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
        for (index, mut row) in shortcut_rows(ui::ShortcutLabels::WINDOWS_LINUX)
            .into_iter()
            .enumerate()
        {
            let mut tree = tree::Tree::new(&row);
            let node = row.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(296.0, 40.0)),
            );
            assert!(
                node.size().width <= 296.01,
                "shortcut row {index} exceeds panel width: {:?}",
                node.size()
            );
            for child in layout::Layout::new(&node).children() {
                let bounds = child.bounds();
                assert!(
                    bounds.x >= -0.01 && bounds.x + bounds.width <= node.size().width + 0.01,
                    "shortcut row {index} child escapes row bounds: {bounds:?} in {:?}",
                    node.size()
                );
            }
        }
    }

    #[test]
    fn current_package_card_fits_sidebar_with_empty_and_external_scenes() {
        let renderer = iced::Renderer::new(ui::ui_font(), 16.0.into());
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });

        let assert_fits = |mut card: iced::Element<'static, crate::app::Message>, label: &str| {
            let mut tree = tree::Tree::new(&card);
            let node = card.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(296.0, 600.0)),
            );
            let bounds = node.bounds();
            assert!(
                bounds.width <= 296.01,
                "{label} card exceeds sidebar width: {:?}",
                bounds
            );
            assert!(bounds.height > 80.0, "{label} card collapsed");
            for child in layout::Layout::new(&node).children() {
                let child = child.bounds();
                assert!(
                    child.x >= bounds.x - 0.01
                        && child.x + child.width <= bounds.x + bounds.width + 0.01
                        && child.y + child.height <= bounds.y + bounds.height + 0.01,
                    "{label} card child escapes bounds: {child:?} outside {bounds:?}"
                );
            }
        };

        assert_fits(current_package_card(&state), "empty");

        let path = resolve_sample(SampleId::CampusWorkbench).expect("external sample");
        let loaded = crate::pipeline::load_pipeline(&path).expect("sample pipeline");
        state.accept_normal_loaded(loaded, Some(SceneOrigin::File));
        state.loading = false;
        assert_fits(current_package_card(&state), "external");
        state.tile_pool.cancel_all();
    }
}
