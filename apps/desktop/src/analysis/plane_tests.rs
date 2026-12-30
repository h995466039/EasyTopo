use super::{
    link_visible_in_layers, FocusTarget, IncidentAnalysis, IncidentDirection, IncidentSource,
    RelationDirectory, RelationSection, ViewMode,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use topo_core::{LayerMask, Limits, LinkIndex, Point};
use topo_render::{Camera, Projection, ProjectionConfig, Scene, Viewport};

fn fixture_scene(file: &str) -> Scene {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/sample")
        .join(file);
    let bytes = std::fs::read(path).unwrap();
    let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
    let layout = topo_layout::place(
        &package.snapshot,
        &topo_layout::LayoutOptions::default(),
        &|| false,
    )
    .unwrap();
    Scene::from_validated(&package, &layout.positions, &|| false).unwrap()
}

fn scene_from_value(value: Value) -> Scene {
    let bytes = serde_json::to_vec(&value).unwrap();
    let package = topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).unwrap();
    let positions = vec![Point::new(0.0, 0.0); package.snapshot.nodes.len()];
    Scene::from_validated(&package, &positions, &|| false).unwrap()
}

fn link_index(scene: &Scene, id: &str) -> LinkIndex {
    scene.network_index().link_index(id).unwrap()
}

fn link_index_for_port(scene: &Scene, port_id: &str) -> LinkIndex {
    scene
        .snapshot()
        .links
        .iter()
        .position(|link| link.source_port == port_id || link.target_port == port_id)
        .unwrap() as LinkIndex
}

fn node_index(scene: &Scene, id: &str) -> topo_core::NodeIndex {
    scene.network_index().node_index(id).unwrap()
}

fn link_ids<'a>(scene: &'a Scene, links: &[LinkIndex]) -> Vec<&'a str> {
    links
        .iter()
        .map(|&link| scene.snapshot().links[link as usize].id.as_str())
        .collect()
}

fn node_ids<'a>(scene: &'a Scene, nodes: &[topo_core::NodeIndex]) -> Vec<&'a str> {
    nodes
        .iter()
        .map(|&node| scene.snapshot().nodes[node as usize].id.as_str())
        .collect()
}

fn assert_incident_equivalent(left: &IncidentAnalysis, right: &IncidentAnalysis) {
    assert_eq!(left.source, right.source);
    assert_eq!(left.source_control_only, right.source_control_only);
    assert_eq!(left.radius, right.radius);
    assert_eq!(left.direction, right.direction);
    assert_eq!(left.layers, right.layers);
    assert_eq!(left.source_nodes, right.source_nodes);
    assert_eq!(left.node_distances, right.node_distances);
    assert_eq!(left.link_distances, right.link_distances);
    assert_eq!(left.affected_nodes, right.affected_nodes);
    assert_eq!(left.affected_links, right.affected_links);
    assert_eq!(left.neighborhood_links, right.neighborhood_links);
    assert_eq!(left.support_links, right.support_links);
    assert_eq!(left.support_depths, right.support_depths);
    assert_eq!(left.support_only_nodes, right.support_only_nodes);
    assert_eq!(left.support_only_groups, right.support_only_groups);
    assert_eq!(left.affected_groups, right.affected_groups);
    assert_eq!(left.affected_business_links, right.affected_business_links);
    assert_eq!(left.boundary_nodes, right.boundary_nodes);
    assert_eq!(left.upstream_dependencies, right.upstream_dependencies);
    assert_eq!(left.downstream_dependencies, right.downstream_dependencies);
    assert_eq!(left.bypass_candidates, right.bypass_candidates);
}

fn assert_relation_directories_equal(
    scene: &Scene,
    left: &RelationDirectory,
    right: &RelationDirectory,
) {
    assert_eq!(left.title(), right.title());
    assert_eq!(left.subtitle(), right.subtitle());
    for section in RelationSection::ALL {
        assert_eq!(left.total(section), right.total(section));
        let left_items = left.page(scene, section, 0, usize::MAX);
        let right_items = right.page(scene, section, 0, usize::MAX);
        assert_eq!(left_items.len(), right_items.len());
        for (left_item, right_item) in left_items.iter().zip(&right_items) {
            assert_eq!(left_item.target, right_item.target);
            assert_eq!(left_item.title, right_item.title);
            assert_eq!(left_item.subtitle, right_item.subtitle);
            assert_eq!(left_item.meta, right_item.meta);
            assert_eq!(left_item.layer, right_item.layer);
            assert_eq!(left_item.direction, right_item.direction);
        }
    }
    assert_eq!(left.parallel_group_total(), right.parallel_group_total());
    assert_eq!(
        left.parallel_group_page(0, usize::MAX),
        right.parallel_group_page(0, usize::MAX)
    );
}

fn projection_for(scene: &Scene, layers: LayerMask, link_plane: Option<&str>) -> Projection {
    Projection::new(
        scene,
        Camera::new(Point::new(0.0, 0.0), 1.0).unwrap(),
        Viewport::new(800.0, 600.0, 1.0).unwrap(),
        ProjectionConfig {
            layers,
            link_plane: link_plane.map(str::to_owned),
            ..ProjectionConfig::default()
        },
        &|| false,
    )
    .unwrap()
}

fn layer_plane_scene() -> Scene {
    scene_from_value(json!({
        "schema_version": "1.0",
        "network_id": "layer-plane-analysis",
        "name": "Layer plane analysis",
        "groups": [
            {"id": "root", "name": "Root"}
        ],
        "nodes": [
            {"id": "a", "name": "A", "tier": "core", "status": "up", "layers": ["physical", "l2", "l3"], "group_id": "root"},
            {"id": "b", "name": "B", "tier": "aggregation", "status": "up", "layers": ["physical", "l2", "l3"], "group_id": "root"},
            {"id": "c", "name": "C", "tier": "access", "status": "up", "layers": ["l2"], "group_id": "root"},
            {"id": "d", "name": "D", "tier": "access", "status": "up", "layers": ["physical"]},
            {"id": "e", "name": "E", "tier": "access", "status": "up", "layers": ["l3"], "group_id": "root"}
        ],
        "ports": [
            {"id": "a:parallel", "node_id": "a", "name": "Parallel", "status": "up"},
            {"id": "b:parallel", "node_id": "b", "name": "Parallel", "status": "up"},
            {"id": "a:l2", "node_id": "a", "name": "L2", "status": "up"},
            {"id": "b:l2", "node_id": "b", "name": "L2", "status": "up"},
            {"id": "a:l3", "node_id": "a", "name": "L3", "status": "up"},
            {"id": "b:l3", "node_id": "b", "name": "L3", "status": "up"},
            {"id": "a:l3-miss", "node_id": "a", "name": "L3 miss", "status": "up"},
            {"id": "e:l3", "node_id": "e", "name": "L3", "status": "up"},
            {"id": "b:l2-c", "node_id": "b", "name": "L2 to C", "status": "up"},
            {"id": "c:l2", "node_id": "c", "name": "L2", "status": "up"},
            {"id": "a:phys-d", "node_id": "a", "name": "Physical to D", "status": "up"},
            {"id": "d:phys", "node_id": "d", "name": "Physical", "status": "up"}
        ],
        "links": [
            {
                "id": "phys-underlay-1",
                "name": "Physical underlay 1",
                "layer": "physical",
                "source_port": "a:parallel",
                "target_port": "b:parallel",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            },
            {
                "id": "phys-underlay-2",
                "name": "Physical underlay 2",
                "layer": "physical",
                "source_port": "a:parallel",
                "target_port": "b:parallel",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            },
            {
                "id": "phys-custom",
                "name": "Physical custom",
                "layer": "physical",
                "source_port": "a:parallel",
                "target_port": "b:parallel",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "tenant-a"}}
            },
            {
                "id": "l2-seed",
                "name": "L2 seed",
                "layer": "l2",
                "source_port": "a:l2",
                "target_port": "b:l2",
                "direction": "both",
                "status": "up",
                "supports": ["phys-underlay-1", "phys-underlay-2"],
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            },
            {
                "id": "l3-overlay",
                "name": "L3 overlay",
                "layer": "l3",
                "source_port": "a:l3",
                "target_port": "b:l3",
                "direction": "both",
                "status": "up",
                "supports": ["l2-seed"],
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "l3-miss",
                "name": "L3 miss",
                "layer": "l3",
                "source_port": "a:l3-miss",
                "target_port": "e:l3",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "overlay"}}
            },
            {
                "id": "l2-to-c",
                "name": "L2 to C",
                "layer": "l2",
                "source_port": "b:l2-c",
                "target_port": "c:l2",
                "direction": "both",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            },
            {
                "id": "phys-a-d",
                "name": "Physical A to D",
                "layer": "physical",
                "source_port": "a:phys-d",
                "target_port": "d:phys",
                "direction": "forward",
                "status": "up"
            }
        ]
    }))
}

#[test]
fn view_modes_cover_all_seven_nonempty_layer_combinations_and_keep_five_presets() {
    assert_eq!(ViewMode::PRESETS.len(), 5);
    assert_eq!(ViewMode::ALL.len(), 7);
    assert_eq!(&ViewMode::ALL[..5], &ViewMode::PRESETS);

    let mut mapped = std::collections::HashSet::new();
    for view in ViewMode::ALL {
        assert_eq!(ViewMode::from_layer_mask(view.layer_mask()), Some(view));
        assert!(!view.layer_mask().is_empty());
        assert!(mapped.insert(view.layer_mask().bits()));
        assert_eq!(view.index(), view as usize);
    }
    assert_eq!(mapped.len(), 7);
    assert_eq!(
        ViewMode::from_layer_mask(LayerMask::empty()),
        None,
        "the filter UI must not map an empty layer set to a view"
    );
}

#[test]
fn plane_buckets_precompute_global_and_per_layer_counts() {
    let scene = layer_plane_scene();
    let summary = crate::analysis::NetworkSummary::from_scene(&scene);
    let underlay = summary.datacom.plane("underlay").unwrap();
    assert_eq!(underlay.count, 4);
    assert_eq!(underlay.layer_counts, [2, 2, 0]);
    assert_eq!(
        underlay.count_for_layers(LayerMask::from_bits(LayerMask::PHYSICAL_BIT)),
        2
    );
    assert_eq!(
        underlay.count_for_layers(LayerMask::from_bits(LayerMask::L2_BIT)),
        2
    );
    assert_eq!(
        underlay.count_for_layers(LayerMask::from_bits(
            LayerMask::PHYSICAL_BIT | LayerMask::L2_BIT
        )),
        4
    );
    assert_eq!(
        underlay.count_for_layers(LayerMask::from_bits(
            LayerMask::PHYSICAL_BIT | LayerMask::L3_BIT
        )),
        2
    );

    let overlay = summary.datacom.plane("overlay").unwrap();
    assert_eq!(overlay.count, 2);
    assert_eq!(overlay.layer_counts, [0, 0, 2]);
    assert_eq!(
        overlay.count_for_layers(LayerMask::from_bits(LayerMask::L2_BIT)),
        0
    );
    let custom = summary.datacom.plane("tenant-a").unwrap();
    assert_eq!(custom.layer_counts, [1, 0, 0]);
    assert_eq!(
        summary
            .datacom
            .planes
            .iter()
            .map(|bucket| bucket.count_for_layers(LayerMask::from_bits(
                LayerMask::PHYSICAL_BIT | LayerMask::L2_BIT | LayerMask::L3_BIT
            )))
            .sum::<usize>(),
        7
    );
}

#[test]
fn link_visibility_matches_projection_for_every_layer_and_plane_filter() {
    let scene = layer_plane_scene();
    let snapshot = scene.snapshot();
    let planes = [
        None,
        Some("underlay"),
        Some("overlay"),
        Some("tenant-a"),
        Some("TENANT-A"),
        Some("missing"),
    ];

    for bits in 0..=0b111 {
        let layers = LayerMask::from_bits(bits);
        for plane in planes {
            let projection = projection_for(&scene, layers, plane);
            for (link, model) in snapshot.links.iter().enumerate() {
                let link = link as LinkIndex;
                assert_eq!(
                    projection.link_filter_visible(link),
                    link_visible_in_layers(&scene, link, layers, plane),
                    "link {} with layers {:03b} and plane {:?}",
                    model.id,
                    layers.bits(),
                    plane
                );
            }
        }
    }

    let physical_l2 = LayerMask::from_bits(LayerMask::PHYSICAL_BIT | LayerMask::L2_BIT);
    assert!(link_visible_in_layers(
        &scene,
        link_index(&scene, "phys-underlay-1"),
        physical_l2,
        None
    ));
    assert!(link_visible_in_layers(
        &scene,
        link_index(&scene, "l2-seed"),
        physical_l2,
        None
    ));
    assert!(!link_visible_in_layers(
        &scene,
        link_index(&scene, "l3-miss"),
        physical_l2,
        None
    ));
    let physical_l3 = LayerMask::from_bits(LayerMask::PHYSICAL_BIT | LayerMask::L3_BIT);
    assert!(link_visible_in_layers(
        &scene,
        link_index(&scene, "phys-a-d"),
        physical_l3,
        None
    ));
    assert!(link_visible_in_layers(
        &scene,
        link_index(&scene, "l3-overlay"),
        physical_l3,
        None
    ));
    assert!(link_visible_in_layers(
        &scene,
        link_index(&scene, "l3-miss"),
        physical_l3,
        None
    ));
    let l2_l3 = LayerMask::from_bits(LayerMask::L2_BIT | LayerMask::L3_BIT);
    assert!(!link_visible_in_layers(
        &scene,
        link_index(&scene, "phys-a-d"),
        l2_l3,
        None
    ));

    let all_layers = LayerMask::from_bits(0b111);
    assert!(link_visible_in_layers(
        &scene,
        link_index(&scene, "phys-custom"),
        all_layers,
        Some("tenant-a")
    ));
    assert!(!link_visible_in_layers(
        &scene,
        link_index(&scene, "phys-custom"),
        all_layers,
        Some("TENANT-A")
    ));
    assert!(!link_visible_in_layers(
        &scene,
        link_index(&scene, "phys-a-d"),
        all_layers,
        Some("underlay")
    ));
}

#[test]
fn incident_entry_points_apply_distinct_source_visibility_policies() {
    let scene = fixture_scene("provider-wan.topo.json");
    let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
    let l2 = LayerMask::from_bits(LayerMask::L2_BIT);
    let all_layers = LayerMask::from_bits(0b111);
    let source_id = "wan-phy-p1-p2";
    let source_link = link_index(&scene, source_id);

    for plane in [None, Some("underlay")] {
        assert!(IncidentAnalysis::compute_filtered(
            &scene,
            IncidentSource::Link(source_id.to_owned()),
            1,
            IncidentDirection::Both,
            l2,
            plane,
        )
        .is_none());
    }
    assert!(IncidentAnalysis::compute_filtered(
        &scene,
        IncidentSource::Link(source_id.to_owned()),
        1,
        IncidentDirection::Both,
        physical,
        Some("missing"),
    )
    .is_none());

    let legacy_hidden_link = IncidentAnalysis::compute(
        &scene,
        IncidentSource::Link(source_id.to_owned()),
        1,
        IncidentDirection::Both,
        l2,
    )
    .unwrap();
    assert!(legacy_hidden_link.affected_links.contains(&source_link));

    let visible_node = IncidentAnalysis::compute_filtered(
        &scene,
        IncidentSource::Node("w05".to_owned()),
        2,
        IncidentDirection::Both,
        physical,
        Some("missing"),
    )
    .unwrap();
    assert_eq!(node_ids(&scene, &visible_node.affected_nodes), vec!["w05"]);
    assert_eq!(
        visible_node.node_distances[node_index(&scene, "w05") as usize],
        Some(0)
    );
    assert!(visible_node.affected_links.is_empty());
    assert!(visible_node.boundary_nodes.is_empty());

    let hidden_node_scene = layer_plane_scene();
    for plane in [None, Some("underlay")] {
        assert!(IncidentAnalysis::compute_filtered(
            &hidden_node_scene,
            IncidentSource::Node("d".to_owned()),
            1,
            IncidentDirection::Both,
            l2,
            plane,
        )
        .is_none());
    }
    let legacy_hidden_node = IncidentAnalysis::compute(
        &hidden_node_scene,
        IncidentSource::Node("d".to_owned()),
        1,
        IncidentDirection::Both,
        l2,
    )
    .unwrap();
    assert_eq!(
        node_ids(&hidden_node_scene, &legacy_hidden_node.affected_nodes),
        vec!["d"]
    );
    assert_eq!(
        legacy_hidden_node.node_distances[node_index(&hidden_node_scene, "d") as usize],
        Some(0)
    );
    assert!(legacy_hidden_node.affected_links.is_empty());

    for layers in [physical, all_layers] {
        let legacy_link = IncidentAnalysis::compute(
            &scene,
            IncidentSource::Link(source_id.to_owned()),
            1,
            IncidentDirection::Both,
            layers,
        )
        .unwrap();
        let filtered_link = IncidentAnalysis::compute_filtered(
            &scene,
            IncidentSource::Link(source_id.to_owned()),
            1,
            IncidentDirection::Both,
            layers,
            None,
        )
        .unwrap();
        assert_incident_equivalent(&legacy_link, &filtered_link);
    }
    let legacy_node = IncidentAnalysis::compute(
        &scene,
        IncidentSource::Node("w05".to_owned()),
        2,
        IncidentDirection::Both,
        physical,
    )
    .unwrap();
    let filtered_node = IncidentAnalysis::compute_filtered(
        &scene,
        IncidentSource::Node("w05".to_owned()),
        2,
        IncidentDirection::Both,
        physical,
        None,
    )
    .unwrap();
    assert_incident_equivalent(&legacy_node, &filtered_node);
}

#[test]
fn filtered_incident_keeps_declared_cross_plane_support_outside_bfs() {
    let scene = fixture_scene("provider-wan.topo.json");
    let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
    let source_id = "wan-phy-p1-p2";
    let lsp = link_index_for_port(&scene, "w01:mpls0");
    let vpn = link_index_for_port(&scene, "w03:vpn0");
    let bgp = link_index_for_port(&scene, "w01:bgp0");
    let analysis = IncidentAnalysis::compute_filtered(
        &scene,
        IncidentSource::Link(source_id.to_owned()),
        1,
        IncidentDirection::Both,
        physical,
        Some("underlay"),
    )
    .unwrap();

    assert!(analysis.support_links.contains(&lsp));
    assert!(analysis.support_links.contains(&vpn));
    assert!(!analysis.support_links.contains(&bgp));
    assert!(analysis.affected_business_links.contains(&lsp));
    assert!(analysis.affected_business_links.contains(&vpn));
    assert!(!analysis.affected_business_links.contains(&bgp));
    assert!(!analysis.neighborhood_links.contains(&lsp));
    assert!(!analysis.neighborhood_links.contains(&vpn));
    assert!(!analysis.neighborhood_links.contains(&bgp));
    assert_eq!(analysis.support_depths[lsp as usize], Some(1));
    assert_eq!(analysis.support_depths[vpn as usize], Some(1));
    for id in ["w03", "w04"] {
        assert_eq!(
            analysis.node_distances[node_index(&scene, id) as usize],
            None
        );
    }
    assert_eq!(
        node_ids(&scene, &analysis.support_only_nodes),
        vec!["w03", "w04"]
    );
    assert!(analysis.boundary_nodes.iter().all(|&node| {
        !matches!(
            scene.snapshot().nodes[node as usize].id.as_str(),
            "w03" | "w04"
        )
    }));
}

#[test]
fn evpn_and_branch_plane_filters_preserve_control_and_peer_link_facts() {
    let evpn = fixture_scene("evpn-fabric.topo.json");
    let all_layers = LayerMask::from_bits(0b111);
    let underlay_spine = link_index(&evpn, "dc-spine-a-leaf-a");
    let overlay_vtep = link_index(&evpn, "dc-overlay-vtep-a");
    let underlay_incident = IncidentAnalysis::compute_filtered(
        &evpn,
        IncidentSource::Link("dc-spine-a-leaf-a".to_owned()),
        1,
        IncidentDirection::Both,
        LayerMask::from_bits(LayerMask::PHYSICAL_BIT),
        Some("underlay"),
    )
    .unwrap();
    assert!(underlay_incident.affected_links.contains(&underlay_spine));
    assert!(underlay_incident.support_links.contains(&overlay_vtep));
    assert!(underlay_incident
        .affected_business_links
        .contains(&overlay_vtep));
    assert!(!underlay_incident.neighborhood_links.contains(&overlay_vtep));
    assert_eq!(
        underlay_incident.support_depths[overlay_vtep as usize],
        Some(1)
    );
    let keepalive_phy = link_index(&evpn, "dc-keepalive-phy");
    let management = IncidentAnalysis::compute_filtered(
        &evpn,
        IncidentSource::Link("dc-keepalive-phy".to_owned()),
        4,
        IncidentDirection::Both,
        all_layers,
        Some("management"),
    )
    .unwrap();
    assert!(management.source_control_only);
    assert_eq!(management.affected_links, vec![keepalive_phy]);
    assert_eq!(
        node_ids(&evpn, &management.affected_nodes),
        vec!["e05", "e06"]
    );
    assert!(management.neighborhood_links.is_empty());
    assert!(management.support_links.is_empty());
    assert!(management.boundary_nodes.is_empty());
    assert!(IncidentAnalysis::compute_filtered(
        &evpn,
        IncidentSource::Link("dc-keepalive-phy".to_owned()),
        4,
        IncidentDirection::Both,
        all_layers,
        Some("underlay"),
    )
    .is_none());

    let peer_link = link_index(&evpn, "dc-peer-link");
    let peer = IncidentAnalysis::compute_filtered(
        &evpn,
        IncidentSource::Link("dc-peer-link".to_owned()),
        1,
        IncidentDirection::Both,
        LayerMask::from_bits(LayerMask::L2_BIT),
        Some("underlay"),
    )
    .unwrap();
    assert!(!peer.source_control_only);
    assert_eq!(peer.affected_links, vec![peer_link]);
    assert_eq!(peer.affected_business_links, vec![peer_link]);

    let overlay_link = link_index(&evpn, "dc-overlay-vtep-a");
    let overlay = IncidentAnalysis::compute_filtered(
        &evpn,
        IncidentSource::Node("e05".to_owned()),
        1,
        IncidentDirection::Both,
        LayerMask::from_bits(LayerMask::L3_BIT),
        Some("overlay"),
    )
    .unwrap();
    assert_eq!(overlay.affected_links, vec![overlay_link]);
    assert_eq!(overlay.neighborhood_links, vec![overlay_link]);

    let branch = fixture_scene("branch-ha.topo.json");
    let control_link = link_index(&branch, "br-l3-ac-ap1-tunnel");
    let control = IncidentAnalysis::compute_filtered(
        &branch,
        IncidentSource::Link("br-l3-ac-ap1-tunnel".to_owned()),
        4,
        IncidentDirection::Both,
        all_layers,
        Some("control"),
    )
    .unwrap();
    assert!(control.source_control_only);
    assert_eq!(control.affected_links, vec![control_link]);
    assert_eq!(
        node_ids(&branch, &control.affected_nodes),
        vec!["n05", "n09"]
    );
    assert!(control.support_links.is_empty());
    assert!(control.neighborhood_links.is_empty());

    let underlay = IncidentAnalysis::compute_filtered(
        &branch,
        IncidentSource::Link("br-phy-acc-ap1".to_owned()),
        3,
        IncidentDirection::Both,
        all_layers,
        Some("underlay"),
    )
    .unwrap();
    assert!(!underlay.source_control_only);
    assert!(!underlay.affected_links.is_empty());
    assert!(underlay.affected_links.iter().all(|&link| {
        !branch
            .datacom()
            .link(link)
            .is_some_and(|facts| facts.is_control_only())
    }));
    assert!(!link_ids(&branch, &underlay.affected_links).contains(&"br-l3-ac-ap1-tunnel"));
}

#[test]
fn control_link_relations_remain_queryable_while_incidents_stay_at_endpoints() {
    let evpn = fixture_scene("evpn-fabric.topo.json");
    let all_layers = LayerMask::from_bits(0b111);

    let keepalive = RelationDirectory::for_layers(
        &evpn,
        &FocusTarget::Link("dc-keepalive".to_owned()),
        all_layers,
        Some("management"),
    );
    assert_eq!(keepalive.total(RelationSection::Supports), 1);
    assert!(keepalive.page(&evpn, RelationSection::Supports, 0, 10)[0]
        .title
        .ends_with(" · dc-keepalive-phy"));

    let keepalive_phy = RelationDirectory::for_layers(
        &evpn,
        &FocusTarget::Link("dc-keepalive-phy".to_owned()),
        all_layers,
        Some("management"),
    );
    assert_eq!(keepalive_phy.total(RelationSection::Carriers), 1);
    assert!(
        keepalive_phy.page(&evpn, RelationSection::Carriers, 0, 10)[0]
            .title
            .ends_with(" · dc-keepalive")
    );

    let node_relations = RelationDirectory::for_layers(
        &evpn,
        &FocusTarget::Node("e05".to_owned()),
        all_layers,
        Some("management"),
    );
    let direct = node_relations.page(&evpn, RelationSection::Direct, 0, 20);
    assert!(direct
        .iter()
        .any(|item| item.subtitle.ends_with(" · dc-keepalive")));
    assert!(direct
        .iter()
        .any(|item| item.subtitle.ends_with(" · dc-keepalive-phy")));

    let node_incident = IncidentAnalysis::compute_filtered(
        &evpn,
        IncidentSource::Node("e05".to_owned()),
        4,
        IncidentDirection::Both,
        all_layers,
        Some("management"),
    )
    .unwrap();
    assert_eq!(node_ids(&evpn, &node_incident.affected_nodes), vec!["e05"]);
    assert!(node_incident.affected_links.is_empty());
    assert!(node_incident.neighborhood_links.is_empty());
    assert!(node_incident.support_links.is_empty());

    let branch = fixture_scene("branch-ha.topo.json");
    let heartbeat_relations = RelationDirectory::for_layers(
        &branch,
        &FocusTarget::Node("n03".to_owned()),
        all_layers,
        Some("control"),
    );
    let heartbeat_direct = heartbeat_relations.page(&branch, RelationSection::Direct, 0, 20);
    assert!(heartbeat_direct
        .iter()
        .any(|item| item.subtitle.ends_with(" · br-phy-fw-hb")));

    let heartbeat_link = link_index(&branch, "br-phy-fw-hb");
    let heartbeat_incident = IncidentAnalysis::compute_filtered(
        &branch,
        IncidentSource::Link("br-phy-fw-hb".to_owned()),
        4,
        IncidentDirection::Both,
        all_layers,
        Some("control"),
    )
    .unwrap();
    assert!(heartbeat_incident.source_control_only);
    assert_eq!(heartbeat_incident.affected_links, vec![heartbeat_link]);
    assert_eq!(
        node_ids(&branch, &heartbeat_incident.affected_nodes),
        vec!["n03", "n07"]
    );
    assert!(heartbeat_incident.neighborhood_links.is_empty());
    assert!(heartbeat_incident.support_links.is_empty());
}

#[test]
fn relation_directory_for_layers_filters_paths_but_keeps_declared_dependencies() {
    let scene = layer_plane_scene();
    let all_layers = LayerMask::from_bits(0b111);
    let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
    let l2 = LayerMask::from_bits(LayerMask::L2_BIT);
    let l3 = LayerMask::from_bits(LayerMask::L3_BIT);
    let node_a = FocusTarget::Node("a".to_owned());

    let underlay = RelationDirectory::for_layers(&scene, &node_a, all_layers, Some("underlay"));
    assert_eq!(underlay.total(RelationSection::Direct), 3);
    assert_eq!(underlay.total(RelationSection::Upstream), 3);
    assert_eq!(underlay.total(RelationSection::Downstream), 3);
    let direct = underlay.page(&scene, RelationSection::Direct, 0, 20);
    assert!(direct
        .iter()
        .any(|item| item.subtitle.contains("phys-underlay-1")));
    assert!(direct.iter().any(|item| item.subtitle.contains("l2-seed")));
    assert!(direct
        .iter()
        .all(|item| !item.subtitle.contains("phys-a-d")));
    assert!(direct
        .iter()
        .all(|item| !item.subtitle.contains("phys-custom")));
    assert!(direct.iter().all(|item| !item.subtitle.contains("l3-")));

    let custom = RelationDirectory::for_layers(&scene, &node_a, all_layers, Some("tenant-a"));
    assert_eq!(custom.total(RelationSection::Direct), 1);
    assert_eq!(custom.total(RelationSection::Upstream), 1);
    assert_eq!(custom.total(RelationSection::Downstream), 1);
    assert!(custom.page(&scene, RelationSection::Direct, 0, 10)[0]
        .subtitle
        .contains("phys-custom"));

    let unfiltered = RelationDirectory::for_layers(&scene, &node_a, all_layers, None);
    assert_eq!(unfiltered.total(RelationSection::Direct), 7);
    assert_eq!(unfiltered.total(RelationSection::Upstream), 6);
    assert_eq!(unfiltered.total(RelationSection::Downstream), 7);
    let for_view = RelationDirectory::for_view(&scene, &node_a, ViewMode::Comprehensive);
    assert_relation_directories_equal(&scene, &for_view, &unfiltered);

    assert_eq!(unfiltered.parallel_group_total(), 1);
    assert_eq!(unfiltered.parallel_group_page(0, 10)[0].count(), 3);
    assert_eq!(underlay.parallel_group_total(), 1);
    assert_eq!(underlay.parallel_group_page(0, 10)[0].count(), 2);
    assert_eq!(custom.parallel_group_total(), 0);

    let port = FocusTarget::Port("b:parallel".to_owned());
    let custom_port = RelationDirectory::for_layers(&scene, &port, physical, Some("tenant-a"));
    assert_eq!(custom_port.total(RelationSection::Direct), 1);
    assert_eq!(custom_port.total(RelationSection::Members), 1);
    assert!(custom_port.page(&scene, RelationSection::Members, 0, 10)[0]
        .title
        .contains("phys-custom"));

    let l2_port = RelationDirectory::for_layers(&scene, &port, l2, None);
    assert_eq!(l2_port.total(RelationSection::Direct), 1);
    assert_eq!(l2_port.total(RelationSection::Members), 0);
    let hidden_port = FocusTarget::Port("d:phys".to_owned());
    let l3_port = RelationDirectory::for_layers(&scene, &hidden_port, l3, None);
    assert_eq!(l3_port.total(RelationSection::Direct), 0);
    assert_eq!(l3_port.total(RelationSection::Members), 0);

    let group = FocusTarget::Group("root".to_owned());
    let l2_group = RelationDirectory::for_layers(&scene, &group, l2, None);
    assert_eq!(l2_group.total(RelationSection::Members), 3);
    assert_eq!(
        l2_group
            .page(&scene, RelationSection::Members, 0, 10)
            .into_iter()
            .map(|item| item.title)
            .collect::<Vec<_>>(),
        vec!["A · a", "B · b", "C · c"]
    );
    let physical_custom_group =
        RelationDirectory::for_layers(&scene, &group, physical, Some("tenant-a"));
    assert_eq!(physical_custom_group.total(RelationSection::Members), 2);
    assert!(physical_custom_group.subtitle().contains("2 个成员"));

    let seed = FocusTarget::Link("l2-seed".to_owned());
    let dependency_directory =
        RelationDirectory::for_layers(&scene, &seed, physical, Some("underlay"));
    assert_eq!(dependency_directory.total(RelationSection::Direct), 2);
    assert_eq!(dependency_directory.total(RelationSection::Supports), 2);
    assert_eq!(dependency_directory.total(RelationSection::Carriers), 1);
    assert!(
        dependency_directory.page(&scene, RelationSection::Carriers, 0, 10)[0]
            .title
            .contains("l3-overlay")
    );

    let physical_view = RelationDirectory::for_view(&scene, &node_a, ViewMode::Physical);
    let physical_layers = RelationDirectory::for_layers(&scene, &node_a, physical, None);
    assert_relation_directories_equal(&scene, &physical_view, &physical_layers);
}

#[test]
fn incident_boundary_and_cut_dependencies_share_layer_and_plane_visibility() {
    let scene = scene_from_value(json!({
        "schema_version": "1.0",
        "network_id": "boundary-plane-filter",
        "name": "Boundary plane filter",
        "nodes": [
            {"id": "a", "name": "A", "tier": "unknown", "status": "up", "layers": ["physical"]},
            {"id": "b", "name": "B", "tier": "unknown", "status": "up", "layers": ["physical", "l3"]},
            {"id": "c", "name": "C", "tier": "unknown", "status": "up", "layers": ["physical"]},
            {"id": "d", "name": "D", "tier": "unknown", "status": "up", "layers": ["l3"]}
        ],
        "ports": [
            {"id": "a:out", "node_id": "a", "name": "A out", "status": "up"},
            {"id": "b:in", "node_id": "b", "name": "B in", "status": "up"},
            {"id": "b:to-c", "node_id": "b", "name": "B to C", "status": "up"},
            {"id": "b:to-d", "node_id": "b", "name": "B to D", "status": "up"},
            {"id": "c:in", "node_id": "c", "name": "C in", "status": "up"},
            {"id": "d:in", "node_id": "d", "name": "D in", "status": "up"}
        ],
        "links": [
            {
                "id": "ab",
                "name": "A to B",
                "layer": "physical",
                "source_port": "a:out",
                "target_port": "b:in",
                "direction": "forward",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            },
            {
                "id": "bc",
                "name": "B to C",
                "layer": "physical",
                "source_port": "b:to-c",
                "target_port": "c:in",
                "direction": "forward",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "tenant-a"}}
            },
            {
                "id": "bd",
                "name": "B to D",
                "layer": "l3",
                "source_port": "b:to-d",
                "target_port": "d:in",
                "direction": "forward",
                "status": "up",
                "extensions": {"cn.easytopo.datacom": {"plane": "underlay"}}
            }
        ]
    }));
    let physical = LayerMask::from_bits(LayerMask::PHYSICAL_BIT);
    let run = |layers, plane| {
        IncidentAnalysis::compute_filtered(
            &scene,
            IncidentSource::Node("a".to_owned()),
            1,
            IncidentDirection::Downstream,
            layers,
            plane,
        )
        .unwrap()
    };
    let ab = link_index(&scene, "ab");
    let bc = link_index(&scene, "bc");
    let bd = link_index(&scene, "bd");

    let plane_filtered = run(physical, Some("underlay"));
    assert_eq!(plane_filtered.affected_links, vec![ab]);
    assert!(plane_filtered.boundary_nodes.is_empty());
    assert!(plane_filtered.downstream_dependencies.is_empty());

    let unfiltered_plane = run(physical, None);
    assert_eq!(unfiltered_plane.affected_links, vec![ab]);
    assert_eq!(
        unfiltered_plane.boundary_nodes,
        vec![node_index(&scene, "b")]
    );
    assert_eq!(unfiltered_plane.downstream_dependencies, vec![bc]);

    let combined_layers = run(
        LayerMask::from_bits(LayerMask::PHYSICAL_BIT | LayerMask::L3_BIT),
        Some("underlay"),
    );
    assert_eq!(combined_layers.affected_links, vec![ab]);
    assert_eq!(
        combined_layers.boundary_nodes,
        vec![node_index(&scene, "b")]
    );
    assert_eq!(combined_layers.downstream_dependencies, vec![bd]);
    assert!(!combined_layers.downstream_dependencies.contains(&bc));
}
