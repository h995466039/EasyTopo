use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, space, text, Column, Row};
use iced::{Alignment, Border, Color, Element, Length};
use topo_core::{LinkIndex, Status};
use topo_render::Scene;

use super::super::{layer_label_cn, link_endpoints, status_text, EndpointView, Message};
use super::{direction_glyph, link_display_name, link_is_filtered_out};
use crate::analysis::IncidentAnalysis;
use crate::app::AppState;
use crate::canvas::Selection;
use crate::icons::Icon;
use crate::ui;

const SUPPORT_BACKGROUND: Color = Color::from_rgb8(250, 247, 255);
const SUPPORT_BORDER: Color = Color::from_rgb8(216, 197, 247);
const SUPPORT_TINT: Color = Color::from_rgb8(243, 234, 255);

pub(super) fn selected_link_support_chain(
    scene: &Scene,
    analysis: &IncidentAnalysis,
    selection: &Selection,
) -> Option<Vec<LinkIndex>> {
    let Selection::Link { id } = selection else {
        return None;
    };
    let link_index = scene.link_index(id)?;
    analysis.support_chain(link_index)
}

pub(super) fn basis_card(
    state: &AppState,
    scene: &Scene,
    analysis: &IncidentAnalysis,
    selection: &Selection,
) -> Option<Element<'static, Message>> {
    let chain = selected_link_support_chain(scene, analysis, selection)?;

    let header: Element<'static, Message> = row![
        ui::icon(Icon::Layers, 13.0, ui::INCIDENT_PURPLE),
        text("承载依据")
            .size(13)
            .font(ui::semibold_font())
            .color(ui::INCIDENT_PURPLE)
            .wrapping(Wrapping::None)
            .width(Length::Fill),
        fixed_badge("下→上", SUPPORT_TINT, ui::INCIDENT_PURPLE),
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .into();

    let mut children = vec![header];
    let mut seen_declarations = Vec::new();
    for (order, &link_index) in chain.iter().enumerate() {
        let Some(step) = support_step(order + 1, state, scene, link_index, &mut seen_declarations)
        else {
            continue;
        };
        if order > 0 {
            children.push(
                Row::with_children(vec![
                    ui::icon(Icon::ArrowDown, 10.0, ui::INCIDENT_PURPLE).into(),
                    text("支撑")
                        .size(10)
                        .font(ui::medium_font())
                        .color(ui::INCIDENT_PURPLE)
                        .wrapping(Wrapping::None)
                        .into(),
                ])
                .spacing(3)
                .align_y(Alignment::Center)
                .into(),
            );
        }
        children.push(step);
    }
    children.push(
        text("包内声明 · 展示一条承载链")
            .size(11)
            .font(ui::medium_font())
            .color(ui::INCIDENT_PURPLE)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    );

    Some(
        container(Column::with_children(children).spacing(4))
            .padding(8)
            .width(Length::Fill)
            .style(|_| container::Style {
                background: Some(SUPPORT_BACKGROUND.into()),
                border: Border {
                    color: SUPPORT_BORDER,
                    width: 1.0,
                    radius: 9.0.into(),
                },
                ..Default::default()
            })
            .into(),
    )
}

fn support_step(
    order: usize,
    state: &AppState,
    scene: &Scene,
    link_index: LinkIndex,
    seen_declarations: &mut Vec<String>,
) -> Option<Element<'static, Message>> {
    let snapshot = scene.snapshot();
    let link = snapshot.links.get(link_index as usize)?;
    let (source, target) = link_endpoints(scene, link_index);
    let title = link_display_name(link).to_owned();
    let stable_id = if title != link.id {
        Some(format!("ID · {}", link.id))
    } else {
        None
    };
    let declaration = compact_declaration(scene, link_index, seen_declarations);
    let filtered_out = link_is_filtered_out(state, scene, link_index);
    let arrow = direction_glyph(link.direction);

    let title_children = vec![Row::with_children(vec![
        fixed_badge(
            layer_label_cn(link.layer),
            SUPPORT_TINT,
            ui::INCIDENT_PURPLE,
        ),
        text(title)
            .size(12)
            .font(ui::medium_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill)
            .into(),
    ])
    .spacing(5)
    .align_y(Alignment::Start)
    .width(Length::Fill)
    .into()];

    let endpoints: Element<'static, Message> = Row::with_children(vec![
        endpoint_column(&source),
        container(
            text(arrow)
                .size(16)
                .font(ui::semibold_font())
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::None),
        )
        .width(Length::Fixed(20.0))
        .center_x(Length::Fixed(20.0))
        .into(),
        endpoint_column(&target),
    ])
    .spacing(3)
    .align_y(Alignment::Start)
    .width(Length::Fill)
    .into();

    let mut status_children = vec![fixed_status_badge(link.status)];
    if filtered_out {
        status_children.push(fixed_badge(
            "筛选外",
            Color::from_rgb8(255, 243, 221),
            ui::DEGRADED,
        ));
    }
    if let Some(stable_id) = stable_id {
        status_children.push(
            text(stable_id)
                .size(10)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .into(),
        );
    } else {
        status_children.push(space::horizontal().into());
    }
    status_children.push(
        row![
            text("定位")
                .size(11)
                .color(ui::INCIDENT_PURPLE)
                .wrapping(Wrapping::None),
            ui::icon(Icon::LocateFixed, 11.0, ui::INCIDENT_PURPLE),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
        .into(),
    );
    let status_row: Element<'static, Message> = Row::with_children(status_children)
        .spacing(5)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into();

    let mut content_children = vec![
        Row::with_children(vec![
            text(format!("{order}."))
                .size(11)
                .font(ui::semibold_font())
                .color(ui::INCIDENT_PURPLE)
                .wrapping(Wrapping::None)
                .width(Length::Fixed(18.0))
                .into(),
            Column::with_children(title_children)
                .spacing(2)
                .width(Length::Fill)
                .into(),
        ])
        .spacing(5)
        .align_y(Alignment::Start)
        .width(Length::Fill)
        .into(),
        endpoints,
        status_row,
    ];
    if let Some(declaration) = declaration {
        content_children.push(
            text(declaration)
                .size(11)
                .color(ui::INCIDENT_PURPLE)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .into(),
        );
    }

    let step = button(
        Column::with_children(content_children)
            .spacing(3)
            .width(Length::Fill),
    )
    .on_press(Message::LocateIncidentLink(link.id.clone()))
    .style(ui::list_button_style(false))
    .padding([4, 5])
    .width(Length::Fill);
    Some(
        container(step)
            .width(Length::Fill)
            .style(|_| container::Style {
                background: Some(ui::SURFACE.into()),
                border: Border {
                    color: SUPPORT_BORDER,
                    width: 1.0,
                    radius: 7.0.into(),
                },
                ..Default::default()
            })
            .into(),
    )
}

fn endpoint_column(endpoint: &EndpointView) -> Element<'static, Message> {
    let device = if endpoint.node_name.trim().is_empty() {
        endpoint
            .node_id
            .clone()
            .unwrap_or_else(|| "未解析网元".to_owned())
    } else {
        endpoint.node_name.clone()
    };
    let port = endpoint.ports.first().map_or_else(
        || "未解析端口".to_owned(),
        |(id, name, _)| {
            if name.trim().is_empty() {
                id.clone()
            } else {
                name.clone()
            }
        },
    );
    text(format!("{device} · {port}"))
        .size(11)
        .color(ui::TEXT_SECONDARY)
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()
}

fn compact_declaration(
    scene: &Scene,
    link_index: LinkIndex,
    seen: &mut Vec<String>,
) -> Option<String> {
    let facts = scene.datacom().link(link_index)?;
    let declaration = if facts.vni.is_some() || facts.vrf.is_some() {
        let mut parts = Vec::new();
        if let Some(vni) = facts.vni {
            parts.push(format!("VNI {vni}"));
        }
        if let Some(vrf) = facts.vrf.as_deref().filter(|vrf| !vrf.trim().is_empty()) {
            parts.push(format!("VRF {vrf}"));
        }
        parts.join(" · ")
    } else {
        facts
            .vlan_id
            .map_or_else(String::new, |vlan| format!("VLAN {vlan}"))
    };
    if declaration.is_empty() || seen.iter().any(|existing| existing == &declaration) {
        return None;
    }
    seen.push(declaration.clone());
    Some(declaration)
}

fn fixed_badge(
    label: impl Into<String>,
    background: Color,
    foreground: Color,
) -> Element<'static, Message> {
    container(
        text(label.into())
            .size(11)
            .font(ui::medium_font())
            .color(foreground)
            .wrapping(Wrapping::None),
    )
    .padding([2, 6])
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

fn fixed_status_badge(status: Status) -> Element<'static, Message> {
    let (background, foreground) = match status {
        Status::Up => (Color::from_rgb8(234, 246, 240), ui::NORMAL),
        Status::Down => (Color::from_rgb8(252, 235, 237), ui::DANGER),
        Status::Degraded => (Color::from_rgb8(255, 243, 221), ui::DEGRADED),
        Status::Unknown => (Color::from_rgb8(238, 241, 245), ui::UNKNOWN),
    };
    fixed_badge(status_text(status), background, foreground)
}

#[cfg(test)]
mod tests {
    use super::{basis_card, compact_declaration, selected_link_support_chain};
    use crate::analysis::{
        FocusTarget, IncidentAnalysis, IncidentDirection, IncidentSource, ViewMode,
    };
    use crate::app::{boot, update, AppState, Message, SceneOrigin};
    use crate::canvas::Selection;
    use crate::cli::CliOptions;
    use crate::pipeline::load_pipeline;
    use iced::advanced::{layout, widget::tree};
    use iced::{Element, Size};
    use std::path::PathBuf;

    fn fixture_path(file: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/sample")
            .join(file)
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

    fn assert_card_fits(state: &AppState, selection: Selection, width: f32) -> f32 {
        let scene = state.scene.as_deref().unwrap();
        let analysis = &state.incident.as_ref().unwrap().analysis;
        let mut card: Element<'static, Message> =
            basis_card(state, scene, analysis, &selection).unwrap();
        let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&card);
        let node = card.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, 2_000.0)),
        );
        assert!((node.size().width - width).abs() < 0.5);
        assert!(
            layout_max_right(layout::Layout::new(&node)) <= width + 0.01,
            "support basis card overflowed at {width}pt"
        );
        node.size().height
    }

    #[test]
    fn support_basis_chain_is_low_to_high_and_declarations_are_compact() {
        let operations = load_pipeline(&fixture_path("operations.topo.json")).unwrap();
        let analysis = IncidentAnalysis::compute(
            &operations.scene,
            IncidentSource::Link("phy-1".to_owned()),
            1,
            IncidentDirection::Both,
            ViewMode::Physical.layer_mask(),
        )
        .unwrap();
        let selection = Selection::Link {
            id: "l3-office-10".to_owned(),
        };
        let chain = selected_link_support_chain(&operations.scene, &analysis, &selection).unwrap();
        assert_eq!(
            chain
                .iter()
                .map(|&link| operations.scene.snapshot().links[link as usize].id.as_str())
                .collect::<Vec<_>>(),
            vec!["phy-1", "l2-vlan-10", "l3-office-10"]
        );
        let mut seen = Vec::new();
        assert_eq!(
            compact_declaration(
                &operations.scene,
                operations.scene.link_index("phy-1").unwrap(),
                &mut seen
            ),
            None
        );
        assert_eq!(
            compact_declaration(
                &operations.scene,
                operations.scene.link_index("l2-vlan-10").unwrap(),
                &mut seen
            ),
            Some("VLAN 10".to_owned())
        );
        assert_eq!(
            compact_declaration(
                &operations.scene,
                operations.scene.link_index("l3-office-10").unwrap(),
                &mut seen
            ),
            None
        );

        let evpn = load_pipeline(&fixture_path("evpn-fabric.topo.json")).unwrap();
        let mut seen = Vec::new();
        assert_eq!(
            compact_declaration(
                &evpn.scene,
                evpn.scene.link_index("dc-overlay-vtep-a").unwrap(),
                &mut seen
            ),
            Some("VNI 10010 · VRF tenant-prod".to_owned())
        );
        assert_eq!(
            compact_declaration(
                &evpn.scene,
                evpn.scene.link_index("dc-overlay-vtep-a").unwrap(),
                &mut seen
            ),
            None
        );
    }

    #[test]
    fn support_basis_cards_fit_narrow_panels_and_three_steps_stay_compact() {
        let mut operations = fixture_state("operations.topo.json");
        let _ = update(&mut operations, Message::SetView(ViewMode::Physical));
        let _ = update(
            &mut operations,
            Message::SetIncidentSource(FocusTarget::Link("phy-1".to_owned())),
        );
        let _ = update(
            &mut operations,
            Message::ShowIncidentLinkBasis("l3-office-10".to_owned()),
        );
        let selection = Selection::Link {
            id: "l3-office-10".to_owned(),
        };
        for width in [214.0_f32, 284.0, 304.0] {
            let height = assert_card_fits(&operations, selection.clone(), width);
            if width == 304.0 {
                assert!(
                    height <= 360.0,
                    "three support steps should stay compact at 304pt, got {height}"
                );
            }
        }
        operations.tile_pool.cancel_all();

        let mut evpn = fixture_state("evpn-fabric.topo.json");
        let _ = update(&mut evpn, Message::SetView(ViewMode::Physical));
        let _ = update(
            &mut evpn,
            Message::SetIncidentSource(FocusTarget::Link("dc-spine-a-leaf-a".to_owned())),
        );
        let _ = update(
            &mut evpn,
            Message::ShowIncidentLinkBasis("dc-overlay-vtep-a".to_owned()),
        );
        let selection = Selection::Link {
            id: "dc-overlay-vtep-a".to_owned(),
        };
        for width in [214.0_f32, 304.0] {
            let height = assert_card_fits(&evpn, selection.clone(), width);
            if width == 304.0 {
                assert!(
                    height <= 300.0,
                    "two support steps should stay compact at 304pt, got {height}"
                );
            }
        }
        evpn.tile_pool.cancel_all();
    }
}
