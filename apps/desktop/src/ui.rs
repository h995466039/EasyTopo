use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, space, text, text_input};
use iced::{Alignment, Border, Color, Element, Font, Length, Theme};
use topo_core::Status;

use crate::app::Message;
use crate::icons::{self, Icon};

pub const CANVAS_BG: Color = Color::from_rgb8(244, 246, 248);
pub const SURFACE: Color = Color::from_rgb8(255, 255, 255);
pub const SURFACE_SUBTLE: Color = Color::from_rgb8(248, 250, 253);
pub const BORDER: Color = Color::from_rgb8(220, 227, 237);
pub const BORDER_STRONG: Color = Color::from_rgb8(198, 208, 220);
pub const HOVER_BG: Color = Color::from_rgb8(239, 245, 252);
pub const SELECTED_BG: Color = Color::from_rgb8(232, 242, 255);
pub const PRIMARY: Color = Color::from_rgb8(24, 95, 193);
pub const PRIMARY_HOVER: Color = Color::from_rgb8(18, 79, 164);
pub const FOCUS: Color = Color::from_rgb8(51, 125, 216);
pub const TEXT: Color = Color::from_rgb8(22, 40, 61);
pub const TEXT_SECONDARY: Color = Color::from_rgb8(82, 101, 123);
pub const TEXT_MUTED: Color = Color::from_rgb8(111, 127, 145);
pub const NORMAL: Color = Color::from_rgb8(28, 128, 87);
pub const DANGER: Color = Color::from_rgb8(190, 45, 58);
pub const DEGRADED: Color = Color::from_rgb8(154, 91, 8);
pub const UNKNOWN: Color = Color::from_rgb8(82, 98, 117);
pub const INCIDENT_ORANGE: Color = Color::from_rgb8(217, 119, 6);
pub const INCIDENT_PURPLE: Color = Color::from_rgb8(124, 58, 237);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortcutLabels {
    pub toggle_selection: &'static str,
    pub select_all: &'static str,
    pub search: &'static str,
    pub open_file: &'static str,
    pub save_layout: &'static str,
    pub undo: &'static str,
    pub redo: &'static str,
    pub undo_hint: &'static str,
}

impl ShortcutLabels {
    pub const MACOS: Self = Self {
        toggle_selection: "⌘ / Ctrl",
        select_all: "⌘A",
        search: "⌘F",
        open_file: "⌘O",
        save_layout: "⌘S",
        undo: "⌘Z",
        redo: "⌘⇧Z",
        undo_hint: "⌘Z 可撤销",
    };

    pub const WINDOWS_LINUX: Self = Self {
        toggle_selection: "Ctrl",
        select_all: "Ctrl+A",
        search: "Ctrl+F",
        open_file: "Ctrl+O",
        save_layout: "Ctrl+S",
        undo: "Ctrl+Z",
        redo: "Ctrl+Shift+Z",
        undo_hint: "Ctrl+Z 可撤销",
    };
}

pub fn shortcut_labels() -> ShortcutLabels {
    #[cfg(target_os = "macos")]
    {
        ShortcutLabels::MACOS
    }
    #[cfg(not(target_os = "macos"))]
    {
        ShortcutLabels::WINDOWS_LINUX
    }
}

pub fn ui_font() -> Font {
    #[cfg(target_os = "macos")]
    {
        Font::with_name("PingFang SC")
    }
    #[cfg(target_os = "windows")]
    {
        Font::with_name("Microsoft YaHei UI")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Font::DEFAULT
    }
}

pub fn medium_font() -> Font {
    Font {
        weight: Weight::Medium,
        ..ui_font()
    }
}

pub fn semibold_font() -> Font {
    Font {
        weight: Weight::Semibold,
        ..ui_font()
    }
}

pub fn mono_font() -> Font {
    Font {
        family: iced::font::Family::Monospace,
        ..ui_font()
    }
}

pub fn icon(icon: Icon, size: f32, color: Color) -> iced::widget::Text<'static> {
    icons::icon(icon, size, color)
}

pub fn top_bar_style() -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn welcome_header_style() -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn welcome_hero_style() -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(239, 246, 255).into()),
        border: Border {
            color: Color::from_rgb8(196, 216, 242),
            width: 1.0,
            radius: 16.0.into(),
        },
        ..Default::default()
    }
}

pub fn welcome_capability_style() -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn welcome_card_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border) = match status {
        button::Status::Active => (SURFACE, BORDER),
        button::Status::Hovered => (
            Color::from_rgb8(245, 249, 255),
            Color::from_rgb8(163, 190, 226),
        ),
        button::Status::Pressed => (SELECTED_BG, FOCUS),
        button::Status::Disabled => (SURFACE_SUBTLE, BORDER),
    };
    button::Style {
        background: Some(background.into()),
        text_color: TEXT,
        border: Border {
            color: border,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn panel_style() -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_bar_style() -> container::Style {
    container::Style {
        background: Some(SURFACE_SUBTLE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn card_style() -> container::Style {
    container::Style {
        background: Some(SURFACE_SUBTLE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn floating_card_style() -> container::Style {
    container::Style {
        background: Some(Color { a: 0.97, ..SURFACE }.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn brand_mark_style() -> container::Style {
    container::Style {
        background: Some(SELECTED_BG.into()),
        border: Border {
            color: Color::from_rgb8(183, 209, 244),
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn toolbar_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border, text_color) = match status {
        button::Status::Active => (SURFACE, BORDER_STRONG, TEXT),
        button::Status::Hovered => (HOVER_BG, Color::from_rgb8(143, 169, 201), PRIMARY_HOVER),
        button::Status::Pressed => (SELECTED_BG, FOCUS, PRIMARY_HOVER),
        button::Status::Disabled => (
            Color::from_rgb8(246, 248, 250),
            Color::from_rgb8(222, 228, 234),
            Color::from_rgb8(142, 153, 165),
        ),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: border,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn ghost_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active => (Color::TRANSPARENT, TEXT_SECONDARY),
        button::Status::Hovered => (HOVER_BG, PRIMARY_HOVER),
        button::Status::Pressed => (SELECTED_BG, PRIMARY),
        button::Status::Disabled => (Color::TRANSPARENT, Color::from_rgb8(155, 165, 176)),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn primary_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Active => PRIMARY,
        button::Status::Hovered => PRIMARY_HOVER,
        button::Status::Pressed => Color::from_rgb8(11, 63, 137),
        button::Status::Disabled => Color::from_rgb8(166, 181, 199),
    };
    button::Style {
        background: Some(background.into()),
        text_color: Color::WHITE,
        border: Border {
            color: background,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn danger_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Active => DANGER,
        button::Status::Hovered => Color::from_rgb8(154, 29, 42),
        button::Status::Pressed => Color::from_rgb8(128, 23, 34),
        button::Status::Disabled => Color::from_rgb8(190, 162, 166),
    };
    button::Style {
        background: Some(background.into()),
        text_color: Color::WHITE,
        border: Border {
            color: background,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn danger_outline_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border, text_color) = match status {
        button::Status::Active => (
            Color::from_rgb8(255, 247, 247),
            Color::from_rgb8(231, 170, 176),
            DANGER,
        ),
        button::Status::Hovered => (Color::from_rgb8(252, 235, 237), DANGER, DANGER),
        button::Status::Pressed => (
            Color::from_rgb8(247, 219, 222),
            Color::from_rgb8(179, 36, 50),
            Color::from_rgb8(128, 23, 34),
        ),
        button::Status::Disabled => (
            Color::from_rgb8(248, 249, 250),
            Color::from_rgb8(226, 230, 234),
            Color::from_rgb8(155, 165, 176),
        ),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: border,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

fn active_segment_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => PRIMARY_HOVER,
        button::Status::Active | button::Status::Disabled => PRIMARY,
    };
    button::Style {
        background: Some(background.into()),
        text_color: Color::WHITE,
        border: Border {
            color: PRIMARY,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

fn inactive_segment_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border, text_color) = match status {
        button::Status::Active => (SURFACE, BORDER, TEXT_SECONDARY),
        button::Status::Hovered => (HOVER_BG, Color::from_rgb8(143, 169, 201), PRIMARY_HOVER),
        button::Status::Pressed => (SELECTED_BG, FOCUS, PRIMARY),
        button::Status::Disabled => (
            Color::from_rgb8(246, 248, 250),
            Color::from_rgb8(226, 231, 237),
            TEXT_MUTED,
        ),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: border,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn segment_style(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active {
        active_segment_style
    } else {
        inactive_segment_style
    }
}

fn active_list_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(219, 233, 252),
        button::Status::Active | button::Status::Disabled => SELECTED_BG,
    };
    button::Style {
        background: Some(background.into()),
        text_color: PRIMARY,
        border: Border {
            color: Color::from_rgb8(158, 190, 232),
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

fn inactive_list_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active => (Color::TRANSPARENT, TEXT_SECONDARY),
        button::Status::Hovered => (HOVER_BG, TEXT),
        button::Status::Pressed => (SELECTED_BG, PRIMARY),
        button::Status::Disabled => (Color::TRANSPARENT, TEXT_MUTED),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: Color::TRANSPARENT,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn list_button_style(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active {
        active_list_style
    } else {
        inactive_list_style
    }
}

pub fn status_color(status: Status) -> Color {
    match status {
        Status::Up => NORMAL,
        Status::Down => DANGER,
        Status::Degraded => DEGRADED,
        Status::Unknown => UNKNOWN,
    }
}

pub fn status_badge(status: Status) -> Element<'static, Message> {
    let (background, foreground) = match status {
        Status::Up => (Color::from_rgb8(234, 246, 240), NORMAL),
        Status::Down => (Color::from_rgb8(252, 235, 237), DANGER),
        Status::Degraded => (Color::from_rgb8(255, 243, 221), DEGRADED),
        Status::Unknown => (Color::from_rgb8(238, 241, 245), UNKNOWN),
    };
    badge(
        match status {
            Status::Up => "正常",
            Status::Down => "中断",
            Status::Degraded => "劣化",
            Status::Unknown => "未知",
        },
        background,
        foreground,
    )
}

pub fn badge(
    label: impl Into<String>,
    background: Color,
    foreground: Color,
) -> Element<'static, Message> {
    container(
        text(label.into())
            .size(12)
            .font(medium_font())
            .color(foreground),
    )
    .padding([3, 7])
    .style(move |_| container::Style {
        background: Some(background.into()),
        border: Border {
            color: background,
            width: 0.0,
            radius: 999.0.into(),
        },
        text_color: Some(foreground),
        ..Default::default()
    })
    .into()
}

pub fn section_title(label: impl Into<String>) -> Element<'static, Message> {
    container(
        text(label.into())
            .size(12)
            .font(semibold_font())
            .color(TEXT_SECONDARY),
    )
    .padding([2, 0])
    .into()
}

pub fn key_value(label: impl Into<String>, value: impl Into<String>) -> Element<'static, Message> {
    row![
        text(label.into())
            .size(12)
            .color(TEXT_MUTED)
            .width(Length::Fixed(72.0)),
        text(value.into())
            .size(12)
            .color(TEXT)
            .width(Length::Fill)
            .wrapping(Wrapping::WordOrGlyph),
    ]
    .spacing(6)
    .align_y(Alignment::Start)
    .into()
}

pub fn title_and_icon(
    icon_value: Icon,
    title: impl Into<String>,
    subtitle: impl Into<String>,
) -> Element<'static, Message> {
    row![
        icon(icon_value, 17.0, PRIMARY),
        iced::widget::column![
            text(title.into())
                .size(13)
                .font(semibold_font())
                .color(TEXT),
            text(subtitle.into())
                .size(12)
                .color(TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph),
        ]
        .spacing(1)
        .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

pub fn hairline() -> Element<'static, Message> {
    container(space::horizontal())
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(|_| container::Style {
            background: Some(BORDER.into()),
            ..Default::default()
        })
        .into()
}

pub fn brand_mark_primary_style() -> container::Style {
    container::Style {
        background: Some(PRIMARY.into()),
        border: Border {
            color: PRIMARY,
            width: 0.0,
            radius: 9.0.into(),
        },
        ..Default::default()
    }
}

pub fn segmented_group_style() -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(243, 246, 250).into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 9.0.into(),
        },
        ..Default::default()
    }
}

pub fn view_tab_style(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active {
        active_view_tab_style
    } else {
        inactive_view_tab_style
    }
}

fn active_view_tab_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => PRIMARY_HOVER,
        button::Status::Active | button::Status::Disabled => PRIMARY,
    };
    button::Style {
        background: Some(background.into()),
        text_color: Color::WHITE,
        border: Border {
            color: PRIMARY,
            width: 0.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}

fn inactive_view_tab_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active => (Color::TRANSPARENT, TEXT_SECONDARY),
        button::Status::Hovered => (HOVER_BG, TEXT),
        button::Status::Pressed => (SELECTED_BG, PRIMARY),
        button::Status::Disabled => (Color::TRANSPARENT, TEXT_MUTED),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn primary_toolbar_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Active => PRIMARY,
        button::Status::Hovered => PRIMARY_HOVER,
        button::Status::Pressed => Color::from_rgb8(13, 66, 142),
        button::Status::Disabled => Color::from_rgb8(165, 184, 210),
    };
    button::Style {
        background: Some(background.into()),
        text_color: Color::WHITE,
        border: Border {
            color: background,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn secondary_toolbar_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border, text_color) = match status {
        button::Status::Active => (SURFACE, BORDER, TEXT),
        button::Status::Hovered => (HOVER_BG, Color::from_rgb8(151, 174, 203), PRIMARY_HOVER),
        button::Status::Pressed => (SELECTED_BG, FOCUS, PRIMARY_HOVER),
        button::Status::Disabled => (
            Color::from_rgb8(248, 249, 251),
            Color::from_rgb8(228, 232, 238),
            TEXT_MUTED,
        ),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn toolbar_toggle_active_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(220, 235, 254),
        button::Status::Active | button::Status::Disabled => SELECTED_BG,
    };
    button::Style {
        background: Some(background.into()),
        text_color: PRIMARY,
        border: Border {
            color: Color::from_rgb8(162, 195, 239),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn primary_small_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => PRIMARY_HOVER,
        _ => PRIMARY,
    };
    button::Style {
        background: Some(background.into()),
        text_color: Color::WHITE,
        border: Border {
            color: PRIMARY,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn secondary_small_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border) = match status {
        button::Status::Hovered | button::Status::Pressed => {
            (HOVER_BG, Color::from_rgb8(155, 179, 210))
        }
        _ => (SURFACE_SUBTLE, BORDER),
    };
    button::Style {
        background: Some(background.into()),
        text_color: TEXT,
        border: Border {
            color: border,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn floating_button_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => HOVER_BG,
        _ => Color { a: 0.97, ..SURFACE },
    };
    button::Style {
        background: Some(background.into()),
        text_color: TEXT,
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn search_box_style(focused: bool) -> container::Style {
    container::Style {
        background: Some(
            if focused {
                Color::WHITE
            } else {
                Color::from_rgb8(247, 249, 252)
            }
            .into(),
        ),
        border: Border {
            color: if focused { PRIMARY } else { BORDER },
            width: if focused { 1.5 } else { 1.0 },
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn search_input_style(_theme: &Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        icon: TEXT_SECONDARY,
        placeholder: TEXT_SECONDARY,
        value: TEXT,
        selection: Color::from_rgb8(203, 222, 250),
    }
}

pub fn search_dropdown_style() -> container::Style {
    container::Style {
        background: Some(Color { a: 0.99, ..SURFACE }.into()),
        border: Border {
            color: Color::from_rgb8(202, 213, 227),
            width: 1.0,
            radius: 11.0.into(),
        },
        ..Default::default()
    }
}

pub fn search_result_style(selected: bool) -> fn(&Theme, button::Status) -> button::Style {
    if selected {
        selected_search_result_style
    } else {
        inactive_search_result_style
    }
}

fn selected_search_result_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(218, 234, 254),
        _ => SELECTED_BG,
    };
    button::Style {
        background: Some(background.into()),
        text_color: TEXT,
        border: Border {
            color: Color::from_rgb8(176, 203, 238),
            width: 1.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}

fn inactive_search_result_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => HOVER_BG,
        button::Status::Pressed => SELECTED_BG,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(background.into()),
        text_color: TEXT,
        border: Border {
            color: Color::TRANSPARENT,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn result_icon_style() -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(241, 245, 250).into()),
        border: Border {
            color: Color::from_rgb8(226, 233, 242),
            width: 1.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn danger_icon_style() -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(253, 237, 239).into()),
        border: Border {
            color: Color::from_rgb8(241, 190, 196),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn warning_icon_style() -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(255, 244, 224).into()),
        border: Border {
            color: Color::from_rgb8(246, 202, 128),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn modal_card_style() -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: BORDER_STRONG,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn modal_scrim_style() -> container::Style {
    container::Style {
        background: Some(Color::from_rgba8(16, 28, 44, 0.42).into()),
        ..Default::default()
    }
}

pub fn keycap_style() -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 5.0.into(),
        },
        ..Default::default()
    }
}

pub fn tooltip_style() -> container::Style {
    container::Style {
        background: Some(TEXT.into()),
        border: Border {
            color: TEXT,
            width: 0.0,
            radius: 6.0.into(),
        },
        text_color: Some(Color::WHITE),
        ..Default::default()
    }
}

pub fn return_banner_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(232, 242, 255),
        _ => Color { a: 0.98, ..SURFACE },
    };
    button::Style {
        background: Some(background.into()),
        text_color: TEXT,
        border: Border {
            color: Color::from_rgb8(164, 196, 237),
            width: 1.0,
            radius: 9.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn error_banner_style() -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(255, 247, 248).into()),
        border: Border {
            color: Color::from_rgb8(237, 188, 194),
            width: 1.0,
            radius: 9.0.into(),
        },
        ..Default::default()
    }
}

pub fn drawer_scrim_style(_theme: &Theme, status: button::Status) -> button::Style {
    let alpha = match status {
        button::Status::Hovered | button::Status::Pressed => 0.16,
        _ => 0.10,
    };
    button::Style {
        background: Some(Color::from_rgba8(22, 40, 61, alpha).into()),
        text_color: TEXT,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 0.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn drawer_layer_style() -> container::Style {
    container::Style {
        background: Some(Color::TRANSPARENT.into()),
        ..Default::default()
    }
}

pub fn right_tabs_style() -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        ..Default::default()
    }
}

pub fn right_tab_style(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active {
        active_right_tab_style
    } else {
        inactive_right_tab_style
    }
}

fn active_right_tab_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(220, 234, 253),
        _ => SELECTED_BG,
    };
    button::Style {
        background: Some(background.into()),
        text_color: PRIMARY,
        border: Border {
            color: Color::from_rgb8(180, 206, 241),
            width: 1.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}

fn inactive_right_tab_style(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => HOVER_BG,
        button::Status::Pressed => SELECTED_BG,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(background.into()),
        text_color: TEXT_SECONDARY,
        border: Border {
            color: Color::TRANSPARENT,
            width: 1.0,
            radius: 7.0.into(),
        },
        ..button::Style::default()
    }
}

pub fn soft_note_style(danger: bool) -> container::Style {
    container::Style {
        background: Some(
            if danger {
                Color::from_rgb8(255, 245, 246)
            } else {
                SURFACE_SUBTLE
            }
            .into(),
        ),
        border: Border {
            color: if danger {
                Color::from_rgb8(241, 207, 211)
            } else {
                BORDER
            },
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn soft_group_style() -> container::Style {
    container::Style {
        background: Some(SURFACE_SUBTLE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn layer_track_style() -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(229, 235, 243).into()),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn layer_fill_style(color: Color) -> container::Style {
    container::Style {
        background: Some(color.into()),
        border: Border {
            color,
            width: 0.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn stat_tile_style() -> container::Style {
    container::Style {
        background: Some(SURFACE.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn divider_style() -> container::Style {
    container::Style {
        background: Some(BORDER.into()),
        ..Default::default()
    }
}

pub fn bullet_style(color: Color) -> container::Style {
    container::Style {
        background: Some(color.into()),
        border: Border {
            color,
            width: 0.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{shortcut_labels, ui_font, Font, ShortcutLabels};
    use iced::keyboard;

    #[test]
    fn platform_font_and_shortcuts_follow_the_real_target() {
        #[cfg(target_os = "macos")]
        {
            assert_eq!(ui_font(), Font::with_name("PingFang SC"));
            assert_eq!(shortcut_labels(), ShortcutLabels::MACOS);
        }
        #[cfg(target_os = "windows")]
        {
            assert_eq!(ui_font(), Font::with_name("Microsoft YaHei UI"));
            assert_eq!(shortcut_labels(), ShortcutLabels::WINDOWS_LINUX);
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            assert_eq!(ui_font(), Font::DEFAULT);
            assert_eq!(shortcut_labels(), ShortcutLabels::WINDOWS_LINUX);
        }
    }

    #[test]
    fn macos_shortcut_labels_keep_existing_symbols() {
        let labels = ShortcutLabels::MACOS;
        assert_eq!(labels.toggle_selection, "⌘ / Ctrl");
        assert_eq!(labels.select_all, "⌘A");
        assert_eq!(labels.search, "⌘F");
        assert_eq!(labels.open_file, "⌘O");
        assert_eq!(labels.save_layout, "⌘S");
        assert_eq!(labels.undo, "⌘Z");
        assert_eq!(labels.redo, "⌘⇧Z");
        assert_eq!(labels.undo_hint, "⌘Z 可撤销");
    }

    #[test]
    fn windows_linux_shortcut_labels_use_ctrl_names() {
        let labels = ShortcutLabels::WINDOWS_LINUX;
        assert_eq!(labels.toggle_selection, "Ctrl");
        assert_eq!(labels.select_all, "Ctrl+A");
        assert_eq!(labels.search, "Ctrl+F");
        assert_eq!(labels.open_file, "Ctrl+O");
        assert_eq!(labels.save_layout, "Ctrl+S");
        assert_eq!(labels.undo, "Ctrl+Z");
        assert_eq!(labels.redo, "Ctrl+Shift+Z");
        assert_eq!(labels.undo_hint, "Ctrl+Z 可撤销");
    }

    #[test]
    fn command_modifier_matches_platform_shortcut_labels() {
        assert!(keyboard::Modifiers::COMMAND.command());
        #[cfg(target_os = "macos")]
        assert_eq!(keyboard::Modifiers::COMMAND, keyboard::Modifiers::LOGO);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(keyboard::Modifiers::COMMAND, keyboard::Modifiers::CTRL);
    }
}
