use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, space, text, Column, Row};
use iced::{Alignment, Color, Element, Length};
use topo_core::{Direction, NodeIndex, Status};
use topo_render::Scene;

use super::super::{layer_label_cn, link_endpoints, EndpointView, Message};
use crate::analysis::{IncidentAnalysis, IncidentHop, IncidentNodePath, IncidentSource};
use crate::canvas::{Selection, SELECTED};
use crate::icons::Icon;
use crate::ui;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum BasisDetail {
    Path(IncidentNodePath),
    SourceNode(NodeIndex),
    SourceLinkEndpoint(NodeIndex),
    SupportOnly(NodeIndex),
    Outside(NodeIndex),
}

impl BasisDetail {
    pub(super) fn title(&self) -> String {
        match self {
            Self::Path(path) => format!("邻接依据 · {}跳", path.hops.len()),
            Self::SourceNode(_) | Self::SourceLinkEndpoint(_) => "邻接依据 · 0跳".to_owned(),
            Self::SupportOnly(_) => "跨层依据 · 不计邻接".to_owned(),
            Self::Outside(_) => "邻接依据 · 邻域外".to_owned(),
        }
    }

    fn node(&self) -> NodeIndex {
        match self {
            Self::Path(path) => path.target,
            Self::SourceNode(node)
            | Self::SourceLinkEndpoint(node)
            | Self::SupportOnly(node)
            | Self::Outside(node) => *node,
        }
    }
}

pub(super) fn selected_node_basis(
    scene: &Scene,
    analysis: &IncidentAnalysis,
    selection: &Selection,
) -> Option<BasisDetail> {
    let node_id = match selection {
        Selection::Node { id } => id.as_str(),
        Selection::Nodes { ids } if ids.len() == 1 => ids[0].as_str(),
        _ => return None,
    };
    let node = scene.node_index(node_id)?;
    scene.snapshot().nodes.get(node as usize)?;
    match analysis
        .node_distances
        .get(node as usize)
        .copied()
        .flatten()
    {
        Some(0) => Some(match analysis.source {
            IncidentSource::Node(_) => BasisDetail::SourceNode(node),
            IncidentSource::Link(_) => BasisDetail::SourceLinkEndpoint(node),
        }),
        Some(_) => analysis.node_path(node).map(BasisDetail::Path),
        None if support_only_contains(scene, analysis, node) => {
            Some(BasisDetail::SupportOnly(node))
        }
        None => Some(BasisDetail::Outside(node)),
    }
}

fn support_only_contains(scene: &Scene, analysis: &IncidentAnalysis, node: NodeIndex) -> bool {
    let snapshot = scene.snapshot();
    let Some(node_id) = snapshot
        .nodes
        .get(node as usize)
        .map(|node| node.id.as_str())
    else {
        return false;
    };
    analysis
        .support_only_nodes
        .binary_search_by(|candidate| {
            snapshot
                .nodes
                .get(*candidate as usize)
                .map_or("", |candidate| candidate.id.as_str())
                .cmp(node_id)
        })
        .is_ok()
}

pub(super) fn basis_card(
    scene: &Scene,
    analysis: &IncidentAnalysis,
    selection: &Selection,
    aggregate_view_active: bool,
) -> Option<Element<'static, Message>> {
    let detail = selected_node_basis(scene, analysis, selection)?;
    let node_name = scene
        .snapshot()
        .nodes
        .get(detail.node() as usize)
        .map_or_else(|| "未知网元".to_owned(), |node| node.name.clone());
    let title = detail.title();
    let header: Element<'static, Message> = row![
        ui::icon(Icon::Waypoints, 13.0, ui::PRIMARY),
        Column::with_children(vec![
            text(title)
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT)
                .wrapping(Wrapping::None)
                .into(),
            text(node_name)
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(1)
        .width(Length::Fill)
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .into();
    let mut children: Vec<Element<'static, Message>> = vec![header];

    match detail {
        BasisDetail::Path(path) => {
            for (index, hop) in path.hops.iter().enumerate() {
                if let Some(card) = hop_card(index + 1, scene, hop) {
                    children.push(card);
                }
            }
            children.push(basis_legend(!aggregate_view_active));
            children.push(
                text("箭头按包声明 · 不代表实流量或主备选择。")
                    .size(11)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
            );
        }
        BasisDetail::SourceNode(_) => {
            children.push(basis_note("0跳事故源网元 · 未经过邻接链路", ui::PRIMARY))
        }
        BasisDetail::SourceLinkEndpoint(_) => {
            children.push(basis_note("0跳源端点 · 未经过邻接链路", ui::PRIMARY))
        }
        BasisDetail::SupportOnly(_) => children.push(basis_note(
            "仅跨层端点 · 支撑关系独立统计，不计入邻接跳数",
            ui::INCIDENT_PURPLE,
        )),
        BasisDetail::Outside(_) => children.push(basis_note(
            "邻域外 · 不在当前邻接范围内",
            ui::TEXT_SECONDARY,
        )),
    }

    Some(
        container(Column::with_children(children).spacing(6))
            .padding(8)
            .width(Length::Fill)
            .style(|_| ui::soft_group_style())
            .into(),
    )
}

fn basis_legend(links_drawn: bool) -> Element<'static, Message> {
    if links_drawn {
        row![
            container(space::horizontal())
                .width(Length::Fixed(22.0))
                .height(Length::Fixed(2.0))
                .style(|_| container::Style {
                    background: Some(SELECTED.into()),
                    ..Default::default()
                }),
            text("蓝线 · 邻接依据")
                .size(11)
                .font(ui::medium_font())
                .color(SELECTED)
                .wrapping(Wrapping::WordOrGlyph),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into()
    } else {
        basis_note(
            "聚合视图未绘制邻接蓝线，路径仅列于本卡。",
            ui::TEXT_SECONDARY,
        )
    }
}

fn basis_note(label: &'static str, color: Color) -> Element<'static, Message> {
    container(
        text(label)
            .size(12)
            .color(color)
            .wrapping(Wrapping::WordOrGlyph),
    )
    .padding([5, 7])
    .width(Length::Fill)
    .style(|_| ui::soft_note_style(false))
    .into()
}

struct OrientedEndpoints {
    left: EndpointView,
    right: EndpointView,
    arrow: &'static str,
}

fn oriented_endpoints(scene: &Scene, hop: &IncidentHop) -> Option<OrientedEndpoints> {
    let snapshot = scene.snapshot();
    let edge = scene.network_index().link_edges.get(hop.link as usize)?;
    let direction = snapshot.links.get(hop.link as usize)?.direction;
    let (declared_source, declared_target) = link_endpoints(scene, hop.link);
    let traverses_declared = hop.from_node == edge.source_node && hop.to_node == edge.target_node;
    let traverses_reverse = hop.from_node == edge.target_node && hop.to_node == edge.source_node;

    let (left, right, arrow) = match direction {
        Direction::Forward if traverses_declared => (declared_source, declared_target, "→"),
        Direction::Forward if traverses_reverse => (declared_target, declared_source, "←"),
        Direction::Forward => (declared_source, declared_target, "→"),
        Direction::Both if !traverses_declared && traverses_reverse => {
            (declared_target, declared_source, "↔")
        }
        Direction::Both => (declared_source, declared_target, "↔"),
    };
    Some(OrientedEndpoints { left, right, arrow })
}

fn hop_card(order: usize, scene: &Scene, hop: &IncidentHop) -> Option<Element<'static, Message>> {
    let link = scene.snapshot().links.get(hop.link as usize)?;
    let endpoints = oriented_endpoints(scene, hop)?;
    let link_title = if link.name.trim().is_empty() || link.name.trim() == link.id.trim() {
        link.id.clone()
    } else {
        link.name.trim().to_owned()
    };
    let mut heading = vec![text(link_title.clone())
        .size(12)
        .font(ui::medium_font())
        .color(ui::TEXT)
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill)
        .into()];
    if link_title != link.id {
        heading.push(
            text(format!("ID · {}", link.id))
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .into(),
        );
    }
    let content = Column::with_children(vec![
        row![
            text(format!("{order}."))
                .size(11)
                .font(ui::semibold_font())
                .color(ui::PRIMARY)
                .width(Length::Fixed(18.0)),
            Column::with_children(heading)
                .spacing(1)
                .width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Start)
        .into(),
        row![
            endpoint_column(&endpoints.left.node_name, &endpoints.left.ports),
            container(
                text(endpoints.arrow)
                    .size(18)
                    .font(ui::semibold_font())
                    .color(ui::TEXT_SECONDARY),
            )
            .width(Length::Fixed(24.0))
            .center_x(Length::Fixed(24.0)),
            endpoint_column(&endpoints.right.node_name, &endpoints.right.ports),
        ]
        .spacing(4)
        .align_y(Alignment::Start)
        .into(),
        Row::with_children(vec![
            ui::status_badge(link.status),
            text(layer_label_cn(link.layer))
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .into(),
        ])
        .spacing(5)
        .align_y(Alignment::Center)
        .into(),
    ])
    .spacing(5);

    Some(
        button(content)
            .on_press(Message::LocateIncidentLink(link.id.clone()))
            .style(ui::list_button_style(false))
            .padding([6, 7])
            .width(Length::Fill)
            .into(),
    )
}

fn endpoint_column(
    node_name: &str,
    ports: &[(String, String, Status)],
) -> Element<'static, Message> {
    let port = ports.first().map_or_else(
        || "未解析端口".to_owned(),
        |(id, name, _)| {
            if name.is_empty() {
                id.clone()
            } else if name == id {
                name.clone()
            } else {
                format!("{name} · {id}")
            }
        },
    );
    Column::with_children(vec![
        text(node_name.to_owned())
            .size(12)
            .font(ui::medium_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill)
            .into(),
        text(port)
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill)
            .into(),
    ])
    .spacing(1)
    .width(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::{basis_card, oriented_endpoints, selected_node_basis, BasisDetail};
    use crate::analysis::{
        FocusTarget, IncidentAnalysis, IncidentDirection, IncidentSource, ViewMode,
    };
    use crate::app::{boot, update, Message};
    use crate::canvas::Selection;
    use crate::cli::CliOptions;
    use crate::pipeline::load_pipeline;
    use iced::advanced::{layout, widget::tree};
    use iced::{Element, Size};
    use serde_json::json;
    use std::path::PathBuf;
    use topo_render::Scene;

    fn fixture_path(file: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/sample")
            .join(file)
    }

    fn scene_from_value(value: serde_json::Value) -> Scene {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package =
            topo_core::validate_bytes(&bytes, &topo_core::Limits::default(), &|| false).unwrap();
        let positions = vec![topo_core::Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        Scene::from_validated(&package, &positions, &|| false).unwrap()
    }

    fn layout_max_right(layout: layout::Layout<'_>) -> f32 {
        let bounds = layout.bounds();
        layout
            .children()
            .map(layout_max_right)
            .fold(bounds.x + bounds.width, f32::max)
    }

    #[test]
    fn selected_node_basis_distinguishes_source_support_and_outside_nodes() {
        let operations = load_pipeline(&fixture_path("operations.topo.json")).unwrap();
        let analysis = IncidentAnalysis::compute(
            &operations.scene,
            IncidentSource::Node("pe-01".to_owned()),
            1,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();
        assert_eq!(
            selected_node_basis(
                &operations.scene,
                &analysis,
                &Selection::Node {
                    id: "pe-01".to_owned()
                },
            ),
            Some(BasisDetail::SourceNode(
                operations.scene.node_index("pe-01").unwrap()
            ))
        );
        let path = selected_node_basis(
            &operations.scene,
            &analysis,
            &Selection::Node {
                id: "ag-01".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(path.title(), "邻接依据 · 1跳");
        assert!(matches!(path, BasisDetail::Path(ref path) if path.hops.len() == 1));
        assert_eq!(
            selected_node_basis(
                &operations.scene,
                &analysis,
                &Selection::Node {
                    id: "as-01".to_owned()
                },
            ),
            Some(BasisDetail::Outside(
                operations.scene.node_index("as-01").unwrap()
            ))
        );

        let link_source = IncidentAnalysis::compute(
            &operations.scene,
            IncidentSource::Link("phy-1".to_owned()),
            1,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();
        assert_eq!(
            selected_node_basis(
                &operations.scene,
                &link_source,
                &Selection::Node {
                    id: "pe-01".to_owned()
                },
            ),
            Some(BasisDetail::SourceLinkEndpoint(
                operations.scene.node_index("pe-01").unwrap()
            ))
        );

        let provider = load_pipeline(&fixture_path("provider-wan.topo.json")).unwrap();
        let provider_analysis = IncidentAnalysis::compute(
            &provider.scene,
            IncidentSource::Link("wan-phy-p1-p2".to_owned()),
            1,
            IncidentDirection::Both,
            ViewMode::Comprehensive.layer_mask(),
        )
        .unwrap();
        let support = selected_node_basis(
            &provider.scene,
            &provider_analysis,
            &Selection::Node {
                id: "w03".to_owned(),
            },
        )
        .unwrap();
        assert!(matches!(support, BasisDetail::SupportOnly(_)));
        assert_eq!(support.title(), "跨层依据 · 不计邻接");
    }

    #[test]
    fn basis_card_fits_the_right_panel_and_uses_the_stable_parallel_link() {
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
        let _ = update(&mut state, Message::SetView(ViewMode::Physical));
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("ag-01".to_owned())),
        );
        let incident = state.incident.as_ref().unwrap();
        let path = selected_node_basis(
            state.scene.as_deref().unwrap(),
            &incident.analysis,
            &state.selection,
        )
        .unwrap();
        let BasisDetail::Path(path) = path else {
            panic!("selected affected node should have a path basis");
        };
        assert_eq!(path.hops.len(), 1);
        assert_eq!(
            state.scene.as_deref().unwrap().snapshot().links[path.hops[0].link as usize].id,
            "phy-1"
        );

        for width in [214.0_f32, 284.0, 304.0] {
            let mut card: Element<'static, Message> = basis_card(
                state.scene.as_deref().unwrap(),
                &incident.analysis,
                &state.selection,
                false,
            )
            .unwrap();
            let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
            let mut tree = tree::Tree::new(&card);
            let node = card.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(width, 1_200.0)),
            );
            assert!((node.size().width - width).abs() < 0.5);
            assert!(
                layout_max_right(layout::Layout::new(&node)) <= width + 0.01,
                "basis card overflowed at {width}pt"
            );
        }
        state.tile_pool.cancel_all();
    }

    #[test]
    fn branch_ha_ap_basis_card_lists_three_hops_without_overflow() {
        let loaded = load_pipeline(&fixture_path("branch-ha.topo.json")).unwrap();
        let analysis = IncidentAnalysis::compute(
            &loaded.scene,
            IncidentSource::Node("n03".to_owned()),
            8,
            IncidentDirection::Both,
            ViewMode::Physical.layer_mask(),
        )
        .unwrap();
        let selection = Selection::Node {
            id: "n09".to_owned(),
        };
        let detail = selected_node_basis(&loaded.scene, &analysis, &selection).unwrap();
        assert_eq!(detail.title(), "邻接依据 · 3跳");

        for aggregate_view_active in [false, true] {
            for width in [214.0_f32, 284.0, 304.0] {
                let mut card: Element<'static, Message> =
                    basis_card(&loaded.scene, &analysis, &selection, aggregate_view_active)
                        .unwrap();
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
                    "branch-ha three-hop basis card overflowed at {width}pt \
                     (aggregate={aggregate_view_active})"
                );
            }
        }
    }

    #[test]
    fn reverse_traversal_orders_endpoints_and_arrow_from_source_to_target() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "reverse-hop",
            "name": "Reverse hop",
            "nodes": [
                {
                    "id": "source",
                    "name": "Source",
                    "tier": "unknown",
                    "status": "up",
                    "layers": ["physical", "l2"]
                },
                {
                    "id": "target",
                    "name": "Target",
                    "tier": "unknown",
                    "status": "up",
                    "layers": ["physical", "l2"]
                }
            ],
            "ports": [
                {"id": "source:out", "node_id": "source", "name": "Out", "status": "up"},
                {"id": "target:in", "node_id": "target", "name": "In", "status": "up"},
                {"id": "source:both", "node_id": "source", "name": "BothOut", "status": "up"},
                {"id": "target:both", "node_id": "target", "name": "BothIn", "status": "up"}
            ],
            "links": [
                {
                    "id": "forward-only",
                    "name": "Forward only",
                    "layer": "physical",
                    "source_port": "source:out",
                    "target_port": "target:in",
                    "direction": "forward",
                    "status": "down"
                },
                {
                    "id": "bidirectional",
                    "name": "Bidirectional",
                    "layer": "l2",
                    "source_port": "source:both",
                    "target_port": "target:both",
                    "direction": "both",
                    "status": "up"
                }
            ]
        }));
        let source = scene.node_index("source").unwrap();
        let target = scene.node_index("target").unwrap();

        let forward_reverse = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("target".to_owned()),
            1,
            IncidentDirection::Upstream,
            ViewMode::Physical.layer_mask(),
        )
        .unwrap();
        let path = forward_reverse.node_path(source).unwrap();
        assert_eq!(path.hops.len(), 1);
        assert_eq!(
            scene.snapshot().links[path.hops[0].link as usize].id,
            "forward-only"
        );
        let reverse = oriented_endpoints(&scene, &path.hops[0]).unwrap();
        assert_eq!(reverse.arrow, "←");
        assert_eq!(reverse.left.node_id.as_deref(), Some("target"));
        assert_eq!(reverse.left.ports[0].0, "target:in");
        assert_eq!(reverse.right.node_id.as_deref(), Some("source"));
        assert_eq!(reverse.right.ports[0].0, "source:out");

        let bidirectional_reverse = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("target".to_owned()),
            1,
            IncidentDirection::Upstream,
            ViewMode::L2.layer_mask(),
        )
        .unwrap();
        let path = bidirectional_reverse.node_path(source).unwrap();
        assert_eq!(path.hops.len(), 1);
        assert_eq!(
            scene.snapshot().links[path.hops[0].link as usize].id,
            "bidirectional"
        );
        let reverse = oriented_endpoints(&scene, &path.hops[0]).unwrap();
        assert_eq!(reverse.arrow, "↔");
        assert_eq!(reverse.left.node_id.as_deref(), Some("target"));
        assert_eq!(reverse.left.ports[0].0, "target:both");
        assert_eq!(reverse.right.node_id.as_deref(), Some("source"));
        assert_eq!(reverse.right.ports[0].0, "source:both");

        let forward = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Node("source".to_owned()),
            1,
            IncidentDirection::Downstream,
            ViewMode::Physical.layer_mask(),
        )
        .unwrap();
        let path = forward.node_path(target).unwrap();
        let forward = oriented_endpoints(&scene, &path.hops[0]).unwrap();
        assert_eq!(forward.arrow, "→");
        assert_eq!(forward.left.node_id.as_deref(), Some("source"));
        assert_eq!(forward.left.ports[0].0, "source:out");
        assert_eq!(forward.right.node_id.as_deref(), Some("target"));
        assert_eq!(forward.right.ports[0].0, "target:in");
    }
}
