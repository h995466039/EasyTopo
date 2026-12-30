use iced::widget::{container, Column};
use iced::{Element, Length};
use topo_core::{LinkIndex, Snapshot};
use topo_render::Scene;

use super::super::{detail_kv, muted_note, page_bounds, pager_row, section_line, PANEL_PAGE_SIZE};
use super::{
    display_name, quick_source_button, quick_source_for_link, AppState, Message, PanelPage,
};
use crate::analysis::link_visible_in_layers;
use crate::canvas::Selection;
use crate::ui;

struct PortLinkPage<'a> {
    links: &'a [LinkIndex],
    page: usize,
    pages: usize,
}

fn port_link_page<'a>(state: &AppState, links: &'a [LinkIndex]) -> PortLinkPage<'a> {
    let (start, end, page, pages) =
        page_bounds(state, PanelPage::PortLinks, links.len(), PANEL_PAGE_SIZE);
    PortLinkPage {
        links: links.get(start..end).unwrap_or(&[]),
        page,
        pages,
    }
}

fn link_is_filtered_out(state: &AppState, scene: &Scene, link_index: LinkIndex) -> bool {
    !link_visible_in_layers(scene, link_index, state.layers, state.link_plane.as_deref())
}

fn page_source(
    state: &AppState,
    scene: &Scene,
    link_index: LinkIndex,
) -> Option<super::QuickSource> {
    let mut source = quick_source_for_link(scene, link_index)?;
    if link_is_filtered_out(state, scene, link_index) {
        source.filtered_out = true;
    }
    Some(source)
}

fn page_has_control_only(scene: &Scene, links: &[LinkIndex]) -> bool {
    links.iter().any(|&link_index| {
        scene
            .datacom()
            .link(link_index)
            .is_some_and(|facts| facts.is_control_only())
    })
}

pub(super) fn selected_port_links(
    state: &AppState,
    scene: &Scene,
    snapshot: &Snapshot,
) -> Option<Vec<Element<'static, Message>>> {
    if state.incident.is_some() {
        return None;
    }
    let Selection::Port { id, .. } = &state.selection else {
        return None;
    };
    let port_index = scene.port_index(id)?;
    let port = snapshot.ports.get(port_index as usize)?;
    let device_name = scene
        .node_index(&port.node_id)
        .and_then(|node_index| snapshot.nodes.get(node_index as usize))
        .map_or(port.node_id.as_str(), |node| {
            display_name(&node.name, &node.id)
        });
    let port_name = display_name(&port.name, &port.id);
    let links = scene.network_index().links_for_port(port_index);

    let mut children = vec![
        section_line("端口关联链路", format!("{} 条", links.len())),
        container(
            Column::with_children(vec![
                detail_kv("设备", device_name.to_owned()),
                detail_kv("端口", port_name.to_owned()),
            ])
            .spacing(4),
        )
        .padding(9)
        .width(Length::Fill)
        .style(|_| ui::soft_group_style())
        .into(),
    ];
    if links.is_empty() {
        children.push(muted_note(
            "此端口没有关联链路，点击画布空白处查看全网异常。",
        ));
        return Some(children);
    }

    children.push(muted_note("选择一条关联链路作为假设源"));
    let page = port_link_page(state, links);
    if page
        .links
        .iter()
        .any(|&link_index| link_is_filtered_out(state, scene, link_index))
    {
        children.push(muted_note("筛选外链路点击后会临时解除筛选并定位。"));
    }
    if page_has_control_only(scene, page.links) {
        children.push(muted_note("控制 / 管理面或心跳 / 保活链路仅分析两端。"));
    }
    for &link_index in page.links {
        if let Some(source) = page_source(state, scene, link_index) {
            children.push(quick_source_button(source));
        }
    }
    children.extend(pager_row(
        state,
        PanelPage::PortLinks,
        links.len(),
        page.page,
        page.pages,
        PANEL_PAGE_SIZE,
    ));
    Some(children)
}

#[cfg(test)]
mod tests {
    use super::{
        page_has_control_only, page_source, port_link_page, selected_port_links, PortLinkPage,
    };
    use crate::analysis::{FocusTarget, IncidentSource, NetworkSummary, ViewMode};
    use crate::app::{boot, update, AppState, Message, PanelPage, SceneOrigin};
    use crate::canvas::Selection;
    use crate::cli::CliOptions;
    use crate::pipeline::load_pipeline;
    use iced::advanced::{layout, widget::tree};
    use iced::widget::Column;
    use iced::{Element, Length, Size};
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::Arc;
    use topo_core::{Limits, Point};
    use topo_render::Scene;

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
        state.content_logical_size = Size::new(1440.0, 900.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(loaded, Some(SceneOrigin::File));
        state.loading = false;
        state
    }

    fn select_port(state: &mut AppState, port_id: &str) {
        let scene = state.scene.as_ref().unwrap();
        let port = scene
            .port_index(port_id)
            .and_then(|index| scene.snapshot().ports.get(index as usize))
            .unwrap();
        state.selection = Selection::Port {
            id: port.id.clone(),
            node_id: port.node_id.clone(),
            world_position: Point::new(0.0, 0.0),
        };
    }

    fn scene_from_value(value: serde_json::Value) -> Scene {
        let bytes = serde_json::to_vec(&value).unwrap();
        let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
        let positions = vec![Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        Scene::from_validated(&package, &positions, &|| false).unwrap()
    }

    fn custom_port_state(link_count: usize, long_names: bool) -> (AppState, Scene) {
        let device_name = if long_names {
            "华东行一与行二核心业务区双归属超长中文设备名称".repeat(2)
        } else {
            "设备 A".to_owned()
        };
        let port_name = if long_names {
            "核心交换机一百吉比特上行聚合物理端口中文超长名称".repeat(2)
        } else {
            "业务口".to_owned()
        };
        let mut ports = vec![
            json!({
                "id": "dev-a:port",
                "node_id": "dev-a",
                "name": port_name,
                "status": "up"
            }),
            json!({
                "id": "dev-a:lonely",
                "node_id": "dev-a",
                "name": "空闲口",
                "status": "up"
            }),
        ];
        let mut links = Vec::with_capacity(link_count);
        for index in 0..link_count {
            let remote_port = format!("dev-b:p-{index}");
            ports.push(json!({
                "id": remote_port,
                "node_id": "dev-b",
                "name": format!("远端端口 {index}"),
                "status": "up"
            }));
            links.push(json!({
                "id": format!("link-{index}"),
                "name": if long_names {
                    format!("同一端口并行业务链路的中文超长名称 {index}")
                } else {
                    format!("链路 {index}")
                },
                "layer": if index % 2 == 0 { "physical" } else { "l2" },
                "source_port": "dev-a:port",
                "target_port": remote_port,
                "direction": if index % 2 == 0 { "forward" } else { "both" },
                "status": "up"
            }));
        }
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incident-port-links",
            "name": "Incident port links",
            "nodes": [
                {"id": "dev-a", "name": device_name, "layers": ["physical", "l2", "l3"]},
                {"id": "dev-b", "name": "设备 B", "layers": ["physical", "l2", "l3"]}
            ],
            "ports": ports,
            "links": links
        }));
        let summary = NetworkSummary::from_scene(&scene);
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.scene = Some(Arc::new(scene.clone()));
        state.summary = Some(summary);
        state.selection = Selection::Port {
            id: "dev-a:port".to_owned(),
            node_id: "dev-a".to_owned(),
            world_position: Point::new(0.0, 0.0),
        };
        (state, scene)
    }

    fn layout_max_right(layout: layout::Layout<'_>) -> f32 {
        let bounds = layout.bounds();
        layout
            .children()
            .map(layout_max_right)
            .fold(bounds.x + bounds.width, f32::max)
    }

    fn assert_children_fit(children: Vec<Element<'static, Message>>, width: f32) {
        let mut column: Element<'static, Message> = Column::with_children(children)
            .spacing(8)
            .width(Length::Fill)
            .into();
        let renderer = iced::Renderer::new(crate::ui::ui_font(), 16.0.into());
        let mut tree = tree::Tree::new(&column);
        let node = column.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, 2_000.0)),
        );
        assert!((node.size().width - width).abs() < 0.5);
        assert!(
            layout_max_right(layout::Layout::new(&node)) <= width + 0.5,
            "port-link panel overflowed {width}pt"
        );
    }

    #[test]
    fn empty_port_links_offer_no_source_and_never_choose_the_device() {
        let (mut state, scene) = custom_port_state(0, false);
        let page = port_link_page(
            &state,
            scene
                .network_index()
                .links_for_port(scene.port_index("dev-a:port").unwrap()),
        );
        assert!(page.links.is_empty());
        let children =
            selected_port_links(&state, &scene, scene.snapshot()).expect("selected port section");
        assert_eq!(children.len(), 3);
        assert!(state.incident.is_none());

        state.selection = Selection::Port {
            id: "dev-a:lonely".to_owned(),
            node_id: "dev-a".to_owned(),
            world_position: Point::new(0.0, 0.0),
        };
        assert!(selected_port_links(&state, &scene, scene.snapshot()).is_some());
        assert!(state.incident.is_none());
    }

    #[test]
    fn single_port_link_is_explicitly_selected_and_reveals_a_filtered_plane() {
        let mut state = fixture_state("provider-wan.topo.json");
        select_port(&mut state, "w01:100ge1");
        state.link_plane = Some("control".to_owned());
        let scene = Arc::clone(state.scene.as_ref().unwrap());
        let links = scene
            .network_index()
            .links_for_port(scene.port_index("w01:100ge1").unwrap());
        let page = port_link_page(&state, links);
        assert_eq!(page.links.len(), 1);
        let source = page_source(&state, &scene, page.links[0]).unwrap();
        assert_eq!(
            source.target,
            FocusTarget::Link("wan-phy-p1-pe1".to_owned())
        );
        assert!(source.filtered_out);
        assert!(state.incident.is_none());

        let _ = update(&mut state, Message::SetIncidentSource(source.target));
        let incident = state.incident.as_ref().expect("incident source set");
        assert!(matches!(
            &incident.source,
            IncidentSource::Link(id) if id == "wan-phy-p1-pe1"
        ));
        assert_eq!(state.link_plane, None);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("已临时解除平面筛选并定位 · Esc 返回")
        );
        assert!(matches!(
            &state.selection,
            Selection::Link { id } if id == "wan-phy-p1-pe1"
        ));
    }

    #[test]
    fn multiple_port_links_wait_for_selection_and_keep_control_impact_endpoint_only() {
        let mut state = fixture_state("evpn-fabric.topo.json");
        select_port(&mut state, "e05:keepalive0");
        state.link_plane = Some("management".to_owned());
        let scene = Arc::clone(state.scene.as_ref().unwrap());
        let links = scene
            .network_index()
            .links_for_port(scene.port_index("e05:keepalive0").unwrap());
        let page = port_link_page(&state, links);
        assert_eq!(page.links.len(), 2);
        let sources = page
            .links
            .iter()
            .filter_map(|&link| page_source(&state, &scene, link))
            .collect::<Vec<_>>();
        assert_eq!(sources.len(), 2);
        assert!(sources.iter().all(|source| !source.filtered_out));
        assert!(page_has_control_only(&scene, page.links));
        assert!(state.incident.is_none());
        let chosen = sources
            .into_iter()
            .find(|source| source.target == FocusTarget::Link("dc-keepalive".to_owned()))
            .expect("non-first keepalive link is selectable");

        let _ = update(&mut state, Message::SetIncidentSource(chosen.target));
        let incident = state.incident.as_ref().expect("incident source set");
        assert!(matches!(
            &incident.source,
            IncidentSource::Link(id) if id == "dc-keepalive"
        ));
        assert!(incident.analysis.source_control_only);
        assert!(incident.analysis.neighborhood_links.is_empty());
        assert!(incident.analysis.support_links.is_empty());
        let mut endpoint_ids = incident
            .analysis
            .affected_nodes
            .iter()
            .filter_map(|&node| scene.snapshot().nodes.get(node as usize))
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>();
        endpoint_ids.sort_unstable();
        assert_eq!(endpoint_ids, ["e05", "e06"]);
    }

    #[test]
    fn control_note_uses_datacom_facts_instead_of_link_names() {
        let scene = scene_from_value(json!({
            "schema_version": "1.0",
            "network_id": "incident-control-facts",
            "name": "Incident control facts",
            "nodes": [
                {"id": "a", "name": "A", "layers": ["physical"]},
                {"id": "b", "name": "B", "layers": ["physical"]}
            ],
            "ports": [
                {"id": "a:p", "node_id": "a", "name": "P", "status": "up"},
                {"id": "b:p", "node_id": "b", "name": "P", "status": "up"}
            ],
            "links": [
                {
                    "id": "named-signaling",
                    "name": "信令 心跳 管理 备用链路",
                    "layer": "physical",
                    "source_port": "a:p",
                    "target_port": "b:p",
                    "direction": "both",
                    "status": "up"
                }
            ]
        }));
        let link_index = scene.link_index("named-signaling").unwrap();
        assert!(!page_has_control_only(&scene, &[link_index]));
    }

    #[test]
    fn layer_filtered_row_is_marked_and_locate_temporarily_restores_layers() {
        let mut state = fixture_state("provider-wan.topo.json");
        select_port(&mut state, "w01:100ge1");
        state.view_mode = ViewMode::L3;
        state.layers = state.view_mode.layer_mask();
        let scene = Arc::clone(state.scene.as_ref().unwrap());
        let links = scene
            .network_index()
            .links_for_port(scene.port_index("w01:100ge1").unwrap());
        let page = port_link_page(&state, links);
        assert_eq!(page.links.len(), 1);
        let source = page_source(&state, &scene, page.links[0]).unwrap();
        assert!(source.filtered_out);

        let _ = update(&mut state, Message::SetIncidentSource(source.target));
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert_eq!(state.layers, ViewMode::Comprehensive.layer_mask());
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("已跨图层定位并切换到综合视图 · Esc 返回")
        );
        assert!(state.incident.is_some());
    }

    #[test]
    fn operations_filtered_port_keeps_endpoint_and_status_metadata_separate() {
        let mut state = fixture_state("operations.topo.json");
        select_port(&mut state, "pe-01:ge0-0-2");
        state.view_mode = ViewMode::L3;
        state.layers = state.view_mode.layer_mask();
        let scene = Arc::clone(state.scene.as_ref().unwrap());
        let links = scene
            .network_index()
            .links_for_port(scene.port_index("pe-01:ge0-0-2").unwrap());
        let page = port_link_page(&state, links);
        assert_eq!(page.links.len(), 1);
        let source = page_source(&state, &scene, page.links[0]).unwrap();
        assert_eq!(source.target, FocusTarget::Link("phy-2".to_owned()));
        assert_eq!(source.endpoint_pair(), Some("PE-01 ↔ AG-01"));
        assert_eq!(source.metadata_text(), "筛选外 · 物理 · 中断");
        assert!(source.filtered_out);

        for width in [214.0_f32, 304.0] {
            assert_children_fit(
                selected_port_links(&state, &scene, scene.snapshot()).unwrap(),
                width,
            );
        }
    }

    #[test]
    fn selected_port_panel_does_not_build_or_repeat_global_quick_sources() {
        let mut state = fixture_state("operations.topo.json");
        select_port(&mut state, "pe-01:ge0-0-1");
        assert_eq!(state.workbench.quick_sources.len(), 0);

        let _ = super::super::panel(&state);

        assert_eq!(state.workbench.quick_sources.len(), 0);
    }

    #[test]
    fn long_port_names_wrap_and_pagination_builds_only_the_current_page() {
        let (mut state, scene) = custom_port_state(7, true);
        let links = scene
            .network_index()
            .links_for_port(scene.port_index("dev-a:port").unwrap());
        let first = port_link_page(&state, links);
        assert_eq!(first.links.len(), 6);
        assert_eq!(first.page, 0);
        assert_eq!(first.pages, 2);
        let children =
            selected_port_links(&state, &scene, scene.snapshot()).expect("selected port section");
        assert_eq!(children.len(), 10);
        for width in [214.0, 304.0] {
            assert_children_fit(
                selected_port_links(&state, &scene, scene.snapshot()).unwrap(),
                width,
            );
        }

        let _ = update(&mut state, Message::SelectPage(PanelPage::PortLinks, 1));
        let second: PortLinkPage<'_> = port_link_page(&state, links);
        assert_eq!(second.links.len(), 1);
        assert_eq!(second.page, 1);
        let children =
            selected_port_links(&state, &scene, scene.snapshot()).expect("selected port section");
        assert_eq!(children.len(), 5);
        for width in [214.0, 304.0] {
            assert_children_fit(
                selected_port_links(&state, &scene, scene.snapshot()).unwrap(),
                width,
            );
        }
    }
}
