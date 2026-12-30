use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use desktop::analysis::{NetworkKind, NetworkSummary};
use desktop::pipeline::{
    compute_group_boxes, load_builtin, load_pipeline, rearrange_layered_positions,
    rearrange_solution_positions, save_layout_copy, solution_positions, BuiltinNetwork,
    LoadedScene,
};
use serde_json::{json, Value};
use topo_core::{Limits, Point, Snapshot, ValidatedPackage};
use topo_layout::{LayoutError, PlacementKind};

const EXTENSION_FIXTURES: [&str; 7] = [
    "operations.topo.json",
    "branch-ha.topo.json",
    "evpn-fabric.topo.json",
    "provider-wan.topo.json",
    "spine-leaf.topo.json",
    "hub-spoke.topo.json",
    "mixed.topo.json",
];

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct TempPackage {
    path: PathBuf,
}

impl TempPackage {
    fn new(label: &str, bytes: &[u8]) -> Self {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "easytopo-datacom-layout-{label}-{}-{sequence}.topo.json",
            std::process::id()
        ));
        fs::write(&path, bytes).expect("write temporary topology package");
        Self { path }
    }

    fn empty(label: &str) -> Self {
        Self::new(label, &[])
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempPackage {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[test]
fn extension_fixtures_load_cleanly_and_builtin_catalog_order_is_stable() {
    assert_eq!(
        BuiltinNetwork::ALL,
        [
            BuiltinNetwork::Campus,
            BuiltinNetwork::BranchHa,
            BuiltinNetwork::EvpnFabric,
            BuiltinNetwork::ProviderWan,
            BuiltinNetwork::SpineLeaf,
            BuiltinNetwork::Ring,
            BuiltinNetwork::HubSpoke,
            BuiltinNetwork::Mesh,
            BuiltinNetwork::Chain,
            BuiltinNetwork::Mixed,
            BuiltinNetwork::Sample,
        ]
    );
    assert_eq!(BuiltinNetwork::BranchHa.name(), "分支双机");
    assert_eq!(BuiltinNetwork::EvpnFabric.name(), "EVPN 双活");
    assert_eq!(BuiltinNetwork::ProviderWan.name(), "运营商双归");

    for file in EXTENSION_FIXTURES {
        let loaded = load_pipeline(&fixture_path(file)).unwrap_or_else(|error| {
            panic!("{file} failed real loading: {error:?}");
        });
        assert!(loaded.package.diagnostics.is_empty(), "{file}");
        assert!(loaded.package.datacom.has_data(), "{file}");
        assert_eq!(loaded.package.datacom.issue_count(), 0, "{file}");
        assert!(loaded.layout.collisions.is_empty(), "{file}");
        assert_eq!(
            loaded.layout.positions.len(),
            loaded.package.snapshot.nodes.len()
        );
        assert!(loaded
            .layout
            .positions
            .iter()
            .all(|point| point.is_finite()));
    }

    let old_catalog = [
        BuiltinNetwork::Campus,
        BuiltinNetwork::SpineLeaf,
        BuiltinNetwork::Ring,
        BuiltinNetwork::HubSpoke,
        BuiltinNetwork::Mesh,
        BuiltinNetwork::Chain,
        BuiltinNetwork::Mixed,
        BuiltinNetwork::Sample,
    ];
    for entry in old_catalog {
        let loaded = load_builtin(entry)
            .unwrap_or_else(|error| panic!("old builtin {entry:?} failed: {error:?}"));
        assert!(loaded.package.diagnostics.is_empty());
        assert_eq!(
            loaded.scene.node_count(),
            loaded.package.snapshot.nodes.len()
        );
    }
}

#[test]
fn new_builtin_packages_use_semantic_layers_ha_and_readable_viewport_geometry() {
    let branch = load_builtin(BuiltinNetwork::BranchHa).unwrap();
    assert_all_automatic(&branch);
    let branch_positions = positions_by_id(&branch);
    let wan_y = branch_positions["n01"].y;
    let firewall_y = branch_positions["n03"].y;
    let core_y = branch_positions["n04"].y;
    let access_y = branch_positions["n06"].y;
    let terminal_y = branch_positions["n10"].y;
    assert!(wan_y < firewall_y);
    assert!(firewall_y < core_y);
    assert!(core_y < access_y);
    assert!(access_y < terminal_y);
    assert_close(branch_positions["n03"].y, branch_positions["n07"].y);
    assert!(branch_positions["n03"].x < branch_positions["n07"].x);
    assert_adjacent_on_row(&branch, "n03", "n07");
    assert_group_boxes_compatible(&branch);
    assert_small_viewport_bounds(&branch);

    let evpn = load_builtin(BuiltinNetwork::EvpnFabric).unwrap();
    assert_all_automatic(&evpn);
    let evpn_positions = positions_by_id(&evpn);
    assert!(evpn_positions["e03"].y < evpn_positions["e05"].y);
    assert_close(evpn_positions["e01"].y, evpn_positions["e05"].y);
    assert!(evpn_positions["e05"].y < evpn_positions["e02"].y);
    assert_close(evpn_positions["e05"].y, evpn_positions["e06"].y);
    assert!(evpn_positions["e05"].x < evpn_positions["e06"].x);
    assert_adjacent_on_row(&evpn, "e05", "e06");
    assert_group_boxes_compatible(&evpn);
    assert_small_viewport_bounds(&evpn);

    let provider = load_builtin(BuiltinNetwork::ProviderWan).unwrap();
    assert_all_automatic(&provider);
    let provider_positions = positions_by_id(&provider);
    assert!(provider_positions["w05"].y < provider_positions["w01"].y);
    assert!(provider_positions["w01"].y < provider_positions["w03"].y);
    assert_group_boxes_compatible(&provider);
    assert_small_viewport_bounds(&provider);
}

#[test]
fn explicit_branch_roles_override_geometric_chain_guess() {
    let nodes = [
        ("entry", json!({"role": "edge", "device_type": "router"})),
        (
            "business",
            json!({"role": "collapsed_core", "device_type": "s_switch"}),
        ),
        ("leaf", json!({"role": "access", "device_type": "s_switch"})),
    ];
    let bytes = synthetic_package(
        &nodes,
        &[("entry", "business"), ("business", "leaf")],
        json!({"solution": "branch", "topology": "hierarchical"}),
        None,
    );
    let temp = TempPackage::new("explicit-branch", &bytes);
    let loaded = load_pipeline(temp.path()).unwrap();
    assert_eq!(
        NetworkSummary::from_scene(&loaded.scene)
            .classification
            .kind,
        desktop::analysis::NetworkKind::Chain
    );
    let positions = positions_by_id(&loaded);
    assert!(positions["entry"].y < positions["business"].y);
    assert!(positions["business"].y < positions["leaf"].y);
}

#[test]
fn hub_roles_use_center_for_single_hub_and_two_sectors_for_dual_hub() {
    let single_bytes = strip_positions(&fixture_bytes("hub-spoke.topo.json"));
    let single_temp = TempPackage::new("single-hub", &single_bytes);
    let single = load_pipeline(single_temp.path()).unwrap();
    let single_positions = positions_by_id(&single);
    let hub = single_positions["h1"];
    assert_close(hub.x, 0.0);
    assert_close(hub.y, 0.0);
    let mut positive_y = false;
    let mut negative_y = false;
    let mut first_radius = None;
    for id in ["s1", "s2", "s3", "s4", "s5", "s6"] {
        let point = single_positions[id];
        let radius = (point.x - hub.x).hypot(point.y - hub.y);
        match first_radius {
            Some(expected) => assert_close(radius, expected),
            None => {
                assert!((230.0..=300.0).contains(&radius));
                first_radius = Some(radius);
            }
        }
        positive_y |= point.y > 0.0;
        negative_y |= point.y < 0.0;
    }
    assert!(positive_y && negative_y);
    assert_group_boxes_compatible(&single);

    let dual_bytes = strip_positions(&fixture_bytes("mixed.topo.json"));
    let dual_temp = TempPackage::new("dual-hub", &dual_bytes);
    let dual = load_pipeline(dual_temp.path()).unwrap();
    let dual_positions = positions_by_id(&dual);
    let east_hub = dual_positions["eh"];
    let west_hub = dual_positions["wh"];
    assert_close(east_hub.y, west_hub.y);
    assert_close((east_hub.x - west_hub.x).abs(), 340.0);
    let (left_hub, right_hub, left_ids, right_ids) = if east_hub.x < west_hub.x {
        (east_hub, west_hub, ["e1", "e2", "e3"], ["w1", "w2", "w3"])
    } else {
        (west_hub, east_hub, ["w1", "w2", "w3"], ["e1", "e2", "e3"])
    };
    for id in left_ids {
        let point = dual_positions[id];
        assert!(point.x <= left_hub.x + 1.0e-9);
        assert!(point.x < right_hub.x);
    }
    for id in right_ids {
        let point = dual_positions[id];
        assert!(point.x >= right_hub.x - 1.0e-9);
        assert!(point.x > left_hub.x);
    }
    assert_group_boxes_compatible(&dual);
    assert_small_viewport_bounds(&dual);

    let mut hub_role_only: Value = serde_json::from_slice(&synthetic_package(
        &[
            ("hub", json!({"role": "hub"})),
            ("spoke-a", json!({"role": "spoke"})),
            ("spoke-b", json!({"role": "spoke"})),
            ("spoke-c", json!({"role": "spoke"})),
        ],
        &[("hub", "spoke-a"), ("hub", "spoke-b"), ("hub", "spoke-c")],
        Value::Null,
        None,
    ))
    .unwrap();
    for node in hub_role_only["nodes"].as_array_mut().unwrap() {
        node["tier"] = if node["id"] == "hub" {
            json!("access")
        } else {
            json!("core")
        };
    }
    let hub_role_only = serde_json::to_vec(&hub_role_only).unwrap();
    let package = validate(&hub_role_only);
    assert!(solution_positions(&package, &|| false).unwrap().is_some());
    let hub_role_positions = positions_by_id(&load_bytes("hub-role-only", &hub_role_only));
    assert_eq!(hub_role_positions["hub"], Point::new(0.0, 0.0));

    let explicit_levels = synthetic_package(
        &[
            ("hub", json!({"role": "hub", "level": "top"})),
            ("spoke-a", json!({"role": "spoke", "level": "bottom"})),
            ("spoke-b", json!({"role": "spoke", "level": "bottom"})),
        ],
        &[("hub", "spoke-a"), ("hub", "spoke-b")],
        json!({
            "topology": "hub_spoke",
            "levels": [
                {"id": "top", "name": "顶层", "order": 0, "roles": ["hub"]},
                {"id": "bottom", "name": "接入", "order": 1, "roles": ["spoke"]}
            ]
        }),
        None,
    );
    let explicit = load_bytes("explicit-hub-levels", &explicit_levels);
    let explicit_positions = positions_by_id(&explicit);
    assert!(explicit_positions["hub"].y < explicit_positions["spoke-a"].y);
    assert_close(
        explicit_positions["spoke-a"].y,
        explicit_positions["spoke-b"].y,
    );
}

#[test]
fn shuffled_packages_are_stable_and_partial_anchors_round_trip() {
    for file in [
        "branch-ha.topo.json",
        "evpn-fabric.topo.json",
        "provider-wan.topo.json",
    ] {
        let baseline_bytes = strip_positions(&fixture_bytes(file));
        let baseline_temp = TempPackage::new("baseline", &baseline_bytes);
        let baseline = load_pipeline(baseline_temp.path()).unwrap();
        let expected = positions_by_id(&baseline);
        let package = validate(&baseline_bytes);
        assert_eq!(
            solution_positions(&package, &|| false).unwrap().unwrap(),
            baseline.scene.positions()
        );

        for seed in [7_u64, 41, 313] {
            let shuffled = shuffled_package(&baseline_bytes, seed);
            let temp = TempPackage::new("shuffled", &shuffled);
            let loaded = load_pipeline(temp.path()).unwrap();
            assert_same_positions(&expected, &positions_by_id(&loaded), file);
        }
    }

    let stripped = strip_positions(&fixture_bytes("branch-ha.topo.json"));
    let baseline_package = validate(&stripped);
    let baseline_positions = solution_positions(&baseline_package, &|| false)
        .unwrap()
        .unwrap();

    let mut partial: Value = serde_json::from_slice(&stripped).unwrap();
    let anchor_primary = Point::new(41.5, 123.25);
    let anchor_core = Point::new(-320.0, 410.0);
    for node in partial["nodes"].as_array_mut().unwrap() {
        match node["id"].as_str().unwrap() {
            "n03" => node["position"] = json!({"x": anchor_primary.x, "y": anchor_primary.y}),
            "n08" => node["position"] = json!({"x": anchor_core.x, "y": anchor_core.y}),
            _ => {}
        }
    }
    let partial_bytes = serde_json::to_vec(&partial).unwrap();
    let partial_package = validate(&partial_bytes);
    let preserved = solution_positions(&partial_package, &|| false)
        .unwrap()
        .unwrap();
    let partial_ids = partial_package.snapshot.nodes.as_ref();
    assert_eq!(preserved[id_index(partial_ids, "n03")], anchor_primary);
    assert_eq!(preserved[id_index(partial_ids, "n08")], anchor_core);

    let baseline_by_id = baseline_package
        .snapshot
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id.as_str(), baseline_positions[index]))
        .collect::<BTreeMap<_, _>>();
    let rearranged = rearrange_solution_positions(&partial_package, &|| false)
        .unwrap()
        .unwrap();
    for (index, node) in partial_package.snapshot.nodes.iter().enumerate() {
        assert_eq!(rearranged[index], baseline_by_id[node.id.as_str()]);
    }

    let partial_temp = TempPackage::new("partial", &partial_bytes);
    let loaded = load_pipeline(partial_temp.path()).unwrap();
    assert_eq!(loaded.layout.stats.source_positions, 2);
    assert_eq!(loaded.layout.stats.missing_positions_before, 9);
    assert_eq!(loaded.layout.stats.auto_placed, 9);
    assert!(loaded.layout.collisions.is_empty());
    let loaded_positions = positions_by_id(&loaded);
    assert_eq!(loaded_positions["n03"], anchor_primary);
    assert_eq!(loaded_positions["n08"], anchor_core);
    assert_close(loaded_positions["n03"].y, loaded_positions["n07"].y);
    assert!(loaded_positions["n03"].x < loaded_positions["n07"].x);
    assert_adjacent_on_row(&loaded, "n03", "n07");
    let n03_index = id_index(&loaded.package.snapshot.nodes, "n03");
    let n08_index = id_index(&loaded.package.snapshot.nodes, "n08");
    let n07_index = id_index(&loaded.package.snapshot.nodes, "n07");
    assert_eq!(loaded.layout.placement[n03_index], PlacementKind::Source);
    assert_eq!(loaded.layout.placement[n08_index], PlacementKind::Source);
    assert_eq!(loaded.layout.placement[n07_index], PlacementKind::Automatic);

    let destination = TempPackage::empty("round-trip");
    save_layout_copy(destination.path(), &loaded.scene).unwrap();
    let reopened = load_pipeline(destination.path()).unwrap();
    assert_eq!(reopened.layout.positions, loaded.layout.positions);
    assert_eq!(
        reopened.package.snapshot.extensions,
        partial_package.snapshot.extensions
    );
    assert!(
        reopened.package.diagnostics.is_empty(),
        "{:?}",
        reopened.package.diagnostics
    );
    assert_eq!(reopened.package.datacom.issue_count(), 0);
    assert!(reopened
        .layout
        .placement
        .iter()
        .all(|kind| *kind == PlacementKind::Source));
}

#[test]
fn anchor_pair_search_respects_bounds_exhausts_preferred_side_and_round_trips() {
    let positive_edge = Point::new(10_000_000.0, 0.0);
    let primary_anchored = anchored_ha_package(Some(positive_edge), None, &[]);
    let loaded = load_bytes("primary-boundary-anchor", &primary_anchored);
    let positions = positions_by_id(&loaded);
    assert_eq!(positions["z-primary"], positive_edge);
    assert_eq!(positions["a-standby"], Point::new(9_999_790.0, 0.0));
    assert_legal_and_separated(&loaded);
    assert_round_trip("primary-boundary-anchor", &loaded);

    let negative_edge = Point::new(-10_000_000.0, 0.0);
    let secondary_anchored = anchored_ha_package(None, Some(negative_edge), &[]);
    let loaded = load_bytes("secondary-boundary-anchor", &secondary_anchored);
    let positions = positions_by_id(&loaded);
    assert_eq!(positions["a-standby"], negative_edge);
    assert_eq!(positions["z-primary"], Point::new(-9_999_790.0, 0.0));
    assert_legal_and_separated(&loaded);
    assert_round_trip("secondary-boundary-anchor", &loaded);

    let extra_anchors = [
        ("anchor-01", Point::new(-210.0, 0.0)),
        ("anchor-02", Point::new(-420.0, 0.0)),
        ("anchor-03", Point::new(-630.0, 0.0)),
        ("anchor-04", Point::new(-840.0, 0.0)),
        ("anchor-05", Point::new(-1050.0, 0.0)),
        ("anchor-06", Point::new(-1260.0, 0.0)),
        ("anchor-07", Point::new(-1470.0, 0.0)),
        ("anchor-08", Point::new(-1680.0, 0.0)),
        ("anchor-09", Point::new(-1890.0, 0.0)),
    ];
    let saturated_left = anchored_ha_package(None, Some(Point::new(0.0, 0.0)), &extra_anchors);
    let loaded = load_bytes("saturated-left-anchors", &saturated_left);
    let positions = positions_by_id(&loaded);
    assert_eq!(positions["a-standby"], Point::new(0.0, 0.0));
    assert_eq!(positions["z-primary"], Point::new(-2100.0, 0.0));
    for &(id, point) in &extra_anchors {
        assert_eq!(positions[id], point);
    }
    assert_legal_and_separated(&loaded);
    assert_round_trip("saturated-left-anchors", &loaded);
}

#[test]
fn semantic_ha_ordering_handles_primary_active_active_ambiguity_and_multi_instance() {
    let primary = membership(
        "ha",
        Some("scope"),
        "active_standby",
        "active",
        Some("primary"),
    );
    let secondary = membership(
        "ha",
        Some("scope"),
        "active_standby",
        "standby",
        Some("secondary"),
    );
    let bytes = ha_package(&[
        ("z-primary", json!([primary])),
        ("a-standby", json!([secondary])),
    ]);
    let loaded = load_bytes("ha-primary", &bytes);
    let positions = positions_by_id(&loaded);
    assert!(positions["z-primary"].x < positions["a-standby"].x);
    assert_adjacent_on_row(&loaded, "z-primary", "a-standby");

    let active_mode = membership("aa", Some("scope"), "active_active", "active", None);
    let active_active = ha_package(&[
        ("z-device", json!([active_mode.clone()])),
        ("a-device", json!([active_mode])),
    ]);
    let loaded = load_bytes("ha-active-active", &active_active);
    let positions = positions_by_id(&loaded);
    assert!(positions["a-device"].x < positions["z-device"].x);

    let reversed_z = json!([
        membership(
            "one",
            Some("s1"),
            "active_standby",
            "active",
            Some("primary")
        ),
        membership(
            "two",
            Some("s2"),
            "active_standby",
            "standby",
            Some("secondary")
        )
    ]);
    let reversed_a = json!([
        membership(
            "one",
            Some("s1"),
            "active_standby",
            "standby",
            Some("secondary")
        ),
        membership(
            "two",
            Some("s2"),
            "active_standby",
            "active",
            Some("primary")
        )
    ]);
    let reversed = ha_package(&[("z-node", reversed_z), ("a-node", reversed_a)]);
    let loaded = load_bytes("ha-reversed", &reversed);
    let positions = positions_by_id(&loaded);
    assert!(positions["a-node"].x < positions["z-node"].x);

    let ambiguous_primary = membership(
        "ambiguous",
        Some("scope"),
        "active_standby",
        "active",
        Some("primary"),
    );
    let ambiguous = ha_package(&[
        ("z-ambiguous", json!([ambiguous_primary.clone()])),
        ("a-ambiguous", json!([ambiguous_primary])),
    ]);
    let loaded = load_bytes("ha-ambiguous", &ambiguous);
    let positions = positions_by_id(&loaded);
    assert!(positions["a-ambiguous"].x < positions["z-ambiguous"].x);
}

#[test]
fn declared_ring_and_chain_respect_physical_layout_and_explicit_overrides() {
    let ring_nodes = [
        ("r0", json!({"role": "hub", "device_type": "router"})),
        ("r1", json!({"role": "access", "device_type": "switch"})),
        ("r2", json!({"role": "edge", "device_type": "router"})),
        ("r3", json!({"role": "access", "device_type": "switch"})),
        ("r4", json!({"role": "edge", "device_type": "router"})),
        ("r5", json!({"role": "access", "device_type": "switch"})),
    ];
    let ring_edges = [
        ("r0", "r1"),
        ("r1", "r2"),
        ("r2", "r3"),
        ("r3", "r4"),
        ("r4", "r5"),
        ("r5", "r0"),
    ];
    let ring_bytes = shuffled_package(
        &synthetic_package(
            &ring_nodes,
            &ring_edges,
            json!({"solution": "branch", "topology": "ring"}),
            None,
        ),
        37,
    );
    let ring_baseline = load_bytes(
        "declared-ring-baseline",
        &strip_datacom_extensions(&ring_bytes),
    );
    let ring_loaded = load_bytes("declared-ring", &ring_bytes);
    assert_eq!(
        NetworkSummary::from_scene(&ring_loaded.scene)
            .classification
            .kind,
        NetworkKind::Ring
    );
    assert_eq!(
        NetworkSummary::from_scene(&ring_baseline.scene)
            .classification
            .kind,
        NetworkKind::Ring
    );
    let ring_package = validate(&ring_bytes);
    assert_eq!(solution_positions(&ring_package, &|| false).unwrap(), None);
    let ring_rearranged = rearrange_solution_positions(&ring_package, &|| false)
        .unwrap()
        .unwrap();
    assert_same_positions(
        &positions_by_id(&ring_baseline),
        &points_by_id(&ring_package, &ring_rearranged),
        "declared shuffled ring rearranged without positions",
    );
    assert_same_positions(
        &positions_by_id(&ring_baseline),
        &positions_by_id(&ring_loaded),
        "declared shuffled ring",
    );
    assert_eq!(ring_loaded.layout.stats, ring_baseline.layout.stats);

    let (saved_ring_bytes, saved_ring_positions) = scramble_positions(&ring_bytes);
    let saved_ring_opened = load_bytes("saved-declared-ring", &saved_ring_bytes);
    assert_same_positions(
        &saved_ring_positions,
        &positions_by_id(&saved_ring_opened),
        "directly opened declared ring",
    );
    let saved_ring_package = validate(&saved_ring_bytes);
    let preserved_ring = solution_positions(&saved_ring_package, &|| false)
        .unwrap()
        .unwrap();
    assert_same_positions(
        &saved_ring_positions,
        &points_by_id(&saved_ring_package, &preserved_ring),
        "preserved declared ring anchors",
    );
    let rearranged_saved_ring = rearrange_solution_positions(&saved_ring_package, &|| false)
        .unwrap()
        .unwrap();
    assert_same_positions(
        &positions_by_id(&ring_baseline),
        &points_by_id(&saved_ring_package, &rearranged_saved_ring),
        "declared shuffled ring rearranged with positions",
    );

    let chain_nodes = [
        ("c0", json!({"role": "edge", "device_type": "router"})),
        ("c1", json!({"role": "access", "device_type": "switch"})),
        ("c2", json!({"role": "edge", "device_type": "router"})),
        ("c3", json!({"role": "access", "device_type": "switch"})),
        ("c4", json!({"role": "edge", "device_type": "router"})),
        ("c5", json!({"role": "access", "device_type": "switch"})),
    ];
    let chain_edges = [
        ("c3", "c4"),
        ("c0", "c1"),
        ("c4", "c5"),
        ("c2", "c3"),
        ("c1", "c2"),
    ];
    let chain_bytes = shuffled_package(
        &synthetic_package(
            &chain_nodes,
            &chain_edges,
            json!({"solution": "branch", "topology": "chain"}),
            None,
        ),
        59,
    );
    let chain_baseline = load_bytes(
        "declared-chain-baseline",
        &strip_datacom_extensions(&chain_bytes),
    );
    let chain_loaded = load_bytes("declared-chain", &chain_bytes);
    assert_eq!(
        NetworkSummary::from_scene(&chain_loaded.scene)
            .classification
            .kind,
        NetworkKind::Chain
    );
    let chain_package = validate(&chain_bytes);
    assert_eq!(solution_positions(&chain_package, &|| false).unwrap(), None);
    let chain_rearranged = rearrange_solution_positions(&chain_package, &|| false)
        .unwrap()
        .unwrap();
    assert_same_positions(
        &positions_by_id(&chain_baseline),
        &points_by_id(&chain_package, &chain_rearranged),
        "declared shuffled chain rearranged without positions",
    );
    assert_same_positions(
        &positions_by_id(&chain_baseline),
        &positions_by_id(&chain_loaded),
        "declared shuffled chain",
    );
    let (saved_chain_bytes, saved_chain_positions) = scramble_positions(&chain_bytes);
    let saved_chain_opened = load_bytes("saved-declared-chain", &saved_chain_bytes);
    assert_same_positions(
        &saved_chain_positions,
        &positions_by_id(&saved_chain_opened),
        "directly opened declared chain",
    );
    let saved_chain_package = validate(&saved_chain_bytes);
    let rearranged_saved_chain = rearrange_solution_positions(&saved_chain_package, &|| false)
        .unwrap()
        .unwrap();
    assert_same_positions(
        &positions_by_id(&chain_baseline),
        &points_by_id(&saved_chain_package, &rearranged_saved_chain),
        "declared shuffled chain rearranged with positions",
    );
    let chain_positions = positions_by_id(&chain_loaded);
    for id in ["c0", "c1", "c2", "c3", "c4", "c5"] {
        assert_close(chain_positions[id].y, 0.0);
    }
    for pair in ["c0", "c1", "c2", "c3", "c4", "c5"].windows(2) {
        assert!(chain_positions[pair[0]].x < chain_positions[pair[1]].x);
    }

    let custom_ring = synthetic_package(
        &[
            ("r0", json!({"role": "core"})),
            ("r1", json!({"role": "access"})),
            ("r2", json!({"role": "core"})),
            ("r3", json!({"role": "access"})),
            ("r4", json!({"role": "core"})),
            ("r5", json!({"role": "access"})),
        ],
        &ring_edges,
        json!({
            "solution": "branch",
            "topology": "ring",
            "levels": [
                {"id": "top", "name": "顶层", "order": 0, "roles": ["core"]},
                {"id": "bottom", "name": "接入", "order": 1, "roles": ["access"]}
            ]
        }),
        None,
    );
    let positions = solution_positions(&validate(&custom_ring), &|| false)
        .unwrap()
        .expect("custom levels override declared ring topology");
    let distinct_y = positions
        .iter()
        .map(|point| canonical_float_bits(point.y))
        .collect::<HashSet<_>>();
    assert!(distinct_y.len() >= 2);
    let (saved_custom_ring, _) = scramble_positions(&custom_ring);
    let saved_custom_package = validate(&saved_custom_ring);
    let rearranged_custom_ring = rearrange_solution_positions(&saved_custom_package, &|| false)
        .unwrap()
        .expect("custom levels override ring geometry during rearrangement");
    assert_eq!(rearranged_custom_ring, positions);
    let layered_custom_ring = rearrange_layered_positions(&saved_custom_package, &|| false)
        .unwrap()
        .expect("forced layered layout preserves custom levels");
    assert_eq!(layered_custom_ring, positions);

    let mut anchored_ring: Value = serde_json::from_slice(&synthetic_package(
        &ring_nodes,
        &ring_edges,
        json!({"solution": "branch", "topology": "ring"}),
        None,
    ))
    .unwrap();
    let anchor = Point::new(1234.5, 567.25);
    anchored_ring["nodes"][0]["position"] = json!({"x": anchor.x, "y": anchor.y});
    let loaded = load_bytes(
        "explicit-position-ring",
        &serde_json::to_vec(&anchored_ring).unwrap(),
    );
    assert_eq!(positions_by_id(&loaded)["r0"], anchor);
}

#[test]
fn opaque_datacom_declarations_match_extension_stripped_ring_layout() {
    let opaque_nodes = ["u0", "u1", "u2", "u3", "u4"].map(|id| (id, json!({})));
    let device_nodes =
        ["u0", "u1", "u2", "u3", "u4"].map(|id| (id, json!({"device_type": "router"})));
    let ring_edges = [
        ("u0", "u1"),
        ("u1", "u2"),
        ("u2", "u3"),
        ("u3", "u4"),
        ("u4", "u0"),
    ];
    let variants = [
        (
            "empty",
            shuffled_package(
                &synthetic_package(&opaque_nodes, &ring_edges, json!({}), None),
                11,
            ),
        ),
        (
            "unknown",
            shuffled_package(
                &synthetic_package(
                    &opaque_nodes,
                    &ring_edges,
                    json!({"vendor_fact": {"mode": "opaque"}}),
                    None,
                ),
                17,
            ),
        ),
        (
            "device-only",
            shuffled_package(
                &synthetic_package(&device_nodes, &ring_edges, Value::Null, None),
                23,
            ),
        ),
        (
            "link-only",
            shuffled_package(
                &synthetic_package(
                    &opaque_nodes,
                    &ring_edges,
                    Value::Null,
                    Some(json!({"kind": "interconnect"})),
                ),
                29,
            ),
        ),
    ];

    for (label, bytes) in variants {
        let package = validate(&bytes);
        assert!(package.datacom.has_data(), "{label}");
        assert_eq!(
            solution_positions(&package, &|| false).unwrap(),
            None,
            "{label}"
        );
        assert_eq!(
            rearrange_layered_positions(&package, &|| false).unwrap(),
            None,
            "{label}"
        );
        let baseline = load_bytes(
            &format!("{label}-baseline"),
            &strip_datacom_extensions(&bytes),
        );
        let loaded = load_bytes(label, &bytes);
        assert_eq!(
            NetworkSummary::from_scene(&loaded.scene)
                .classification
                .kind,
            NetworkKind::Ring,
            "{label}"
        );
        assert_same_positions(
            &positions_by_id(&baseline),
            &positions_by_id(&loaded),
            label,
        );
        assert_eq!(loaded.layout.stats, baseline.layout.stats, "{label}");
    }
}

#[test]
fn declared_ring_mismatch_and_logical_closure_do_not_fabricate_edges() {
    let nodes = ["r0", "r1", "r2", "r3", "r4"]
        .map(|id| (id, json!({"role": "aggregation", "device_type": "switch"})));
    let physical_chain = [
        ("r0", "r1"),
        ("r1", "r2"),
        ("r2", "r3"),
        ("r3", "r4"),
        ("r4", "r0"),
    ];
    let mut bytes: Value = serde_json::from_slice(&synthetic_package(
        &nodes,
        &physical_chain,
        json!({"solution": "branch", "topology": "ring"}),
        None,
    ))
    .unwrap();
    bytes["links"][4]["layer"] = json!("l3");
    let bytes = serde_json::to_vec(&bytes).unwrap();

    let baseline = load_bytes("physical-chain-baseline", &strip_datacom_extensions(&bytes));
    let loaded = load_bytes("physical-chain-declared-ring", &bytes);
    assert_eq!(
        NetworkSummary::from_scene(&loaded.scene)
            .classification
            .kind,
        NetworkKind::Chain
    );
    let package = validate(&bytes);
    assert_eq!(solution_positions(&package, &|| false).unwrap(), None);
    let rearranged = rearrange_solution_positions(&package, &|| false)
        .unwrap()
        .unwrap();
    assert_same_positions(
        &positions_by_id(&baseline),
        &positions_by_id(&loaded),
        "ring mismatch with logical closure",
    );
    assert_same_positions(
        &positions_by_id(&baseline),
        &points_by_id(&package, &rearranged),
        "ring mismatch rearranged without positions",
    );

    let (saved_bytes, saved_positions) = scramble_positions(&bytes);
    let saved_opened = load_bytes("saved-ring-mismatch", &saved_bytes);
    assert_same_positions(
        &saved_positions,
        &positions_by_id(&saved_opened),
        "directly opened ring mismatch",
    );
    let saved_package = validate(&saved_bytes);
    let saved_rearranged = rearrange_solution_positions(&saved_package, &|| false)
        .unwrap()
        .unwrap();
    assert_same_positions(
        &positions_by_id(&baseline),
        &points_by_id(&saved_package, &saved_rearranged),
        "ring mismatch rearranged with positions",
    );
}

#[test]
fn redundant_declared_ring_and_chain_follow_physical_adjacency() {
    let nodes = |firewall: bool| {
        let primary = membership(
            "ring-ha",
            Some("scope"),
            "active_standby",
            "active",
            Some("primary"),
        );
        let secondary = membership(
            "ring-ha",
            Some("scope"),
            "active_standby",
            "standby",
            Some("secondary"),
        );
        let (primary_facts, secondary_facts, plain) = if firewall {
            (
                json!({
                    "role": "firewall",
                    "device_type": "firewall",
                    "redundancy": [primary]
                }),
                json!({
                    "role": "firewall",
                    "device_type": "firewall",
                    "redundancy": [secondary]
                }),
                json!({
                    "role": "firewall",
                    "device_type": "firewall"
                }),
            )
        } else {
            (
                json!({"redundancy": [primary]}),
                json!({"redundancy": [secondary]}),
                Value::Null,
            )
        };
        vec![
            ("z-primary", primary_facts),
            ("a-standby", secondary_facts),
            ("n2", plain.clone()),
            ("n3", plain),
        ]
    };
    let ring_edges = [
        ("z-primary", "a-standby"),
        ("a-standby", "n2"),
        ("n2", "n3"),
        ("n3", "z-primary"),
    ];
    let chain_edges = [("z-primary", "n2"), ("n2", "n3"), ("n3", "a-standby")];
    let package = |firewall: bool, topology: &str, edges: &[(&str, &str)]| {
        synthetic_package(
            &nodes(firewall),
            edges,
            json!({"solution": "branch", "topology": topology}),
            None,
        )
    };
    let ring = package(false, "ring", &ring_edges);
    let chain = package(false, "chain", &chain_edges);
    let firewall_ring = package(true, "ring", &ring_edges);
    let firewall_chain = package(true, "chain", &chain_edges);

    for (label, kind, seed, bytes) in [
        ("redundant-ring", NetworkKind::Ring, 71, ring),
        ("redundant-chain", NetworkKind::Chain, 73, chain),
        (
            "redundant-firewall-ring",
            NetworkKind::Ring,
            75,
            firewall_ring,
        ),
        (
            "redundant-firewall-chain",
            NetworkKind::Chain,
            77,
            firewall_chain,
        ),
    ] {
        let bytes = shuffled_package(&bytes, seed);
        let baseline = load_bytes(
            &format!("{label}-baseline"),
            &strip_datacom_extensions(&bytes),
        );
        let loaded = load_bytes(label, &bytes);
        assert_eq!(
            NetworkSummary::from_scene(&loaded.scene)
                .classification
                .kind,
            kind,
            "{label}"
        );
        assert_same_positions(
            &positions_by_id(&baseline),
            &positions_by_id(&loaded),
            label,
        );
        assert_eq!(loaded.layout.stats, baseline.layout.stats, "{label}");

        let package = validate(&bytes);
        if label.contains("firewall") {
            for id in ["z-primary", "a-standby", "n2", "n3"] {
                let facts = package
                    .datacom
                    .node(package.index.node_index(id).unwrap())
                    .unwrap();
                assert_eq!(facts.role.as_deref(), Some("firewall"), "{label} {id}");
                assert_eq!(
                    facts.device_type.as_deref(),
                    Some("firewall"),
                    "{label} {id}"
                );
            }
        }
        assert_eq!(
            solution_positions(&package, &|| false).unwrap(),
            None,
            "{label}"
        );
        let rearranged = rearrange_solution_positions(&package, &|| false)
            .unwrap()
            .unwrap();
        assert_same_positions(
            &positions_by_id(&baseline),
            &points_by_id(&package, &rearranged),
            label,
        );

        let (saved_bytes, saved_positions) = scramble_positions(&bytes);
        let saved_opened = load_bytes(&format!("{label}-saved"), &saved_bytes);
        assert_same_positions(
            &saved_positions,
            &positions_by_id(&saved_opened),
            &format!("{label} saved positions"),
        );
        let saved_package = validate(&saved_bytes);
        let preserved = solution_positions(&saved_package, &|| false)
            .unwrap()
            .unwrap();
        assert_same_positions(
            &saved_positions,
            &points_by_id(&saved_package, &preserved),
            &format!("{label} preserved positions"),
        );
        let saved_rearranged = rearrange_solution_positions(&saved_package, &|| false)
            .unwrap()
            .unwrap();
        assert_same_positions(
            &positions_by_id(&baseline),
            &points_by_id(&saved_package, &saved_rearranged),
            &format!("{label} rearranged positions"),
        );

        let layered_positions = rearrange_layered_positions(&package, &|| false)
            .unwrap()
            .unwrap();
        let layered = points_by_id(&package, &layered_positions);
        assert_close(layered["z-primary"].y, layered["a-standby"].y);
        assert!(layered["z-primary"].x < layered["a-standby"].x, "{label}");
        assert_close(
            (layered["z-primary"].x - layered["a-standby"].x).abs(),
            210.0,
        );
        assert_eq!(
            rearrange_layered_positions(&saved_package, &|| false)
                .unwrap()
                .unwrap(),
            layered_positions,
            "{label} saved forced layering"
        );
        let physical = positions_by_id(&baseline);
        if kind == NetworkKind::Ring {
            assert!(
                (physical["z-primary"].y - physical["a-standby"].y).abs() > 100.0,
                "{label} should keep its circular geometry"
            );
        } else {
            for pair in ["a-standby", "n3", "n2", "z-primary"].windows(2) {
                assert!(physical[pair[0]].x < physical[pair[1]].x, "{label}");
            }
            assert!(physical["z-primary"].x - physical["a-standby"].x > 400.0);
        }
    }
}

#[test]
fn explicit_levels_override_redundant_declared_ring() {
    let nodes = [
        (
            "z-primary",
            json!({
                "level": "top",
                "redundancy": [membership(
                    "ring-ha",
                    Some("scope"),
                    "active_standby",
                    "active",
                    Some("primary")
                )]
            }),
        ),
        (
            "a-standby",
            json!({
                "level": "top",
                "redundancy": [membership(
                    "ring-ha",
                    Some("scope"),
                    "active_standby",
                    "standby",
                    Some("secondary")
                )]
            }),
        ),
        ("n2", json!({"level": "bottom"})),
        ("n3", json!({"level": "bottom"})),
    ];
    let bytes = synthetic_package(
        &nodes,
        &[
            ("z-primary", "a-standby"),
            ("a-standby", "n2"),
            ("n2", "n3"),
            ("n3", "z-primary"),
        ],
        json!({
            "solution": "branch",
            "topology": "ring",
            "levels": [
                {"id": "top", "name": "上层", "order": 0, "roles": []},
                {"id": "bottom", "name": "下层", "order": 1, "roles": []}
            ]
        }),
        None,
    );
    let package = validate(&bytes);
    let expected = solution_positions(&package, &|| false)
        .unwrap()
        .expect("explicit levels override declared ring topology");
    let positions = points_by_id(&package, &expected);
    assert_close(positions["z-primary"].y, positions["a-standby"].y);
    assert!(positions["z-primary"].x < positions["a-standby"].x);
    assert_close(positions["n2"].y, positions["n3"].y);
    assert!(positions["z-primary"].y < positions["n2"].y);
    assert_eq!(
        rearrange_solution_positions(&package, &|| false)
            .unwrap()
            .unwrap(),
        expected
    );
    assert_eq!(
        rearrange_layered_positions(&package, &|| false)
            .unwrap()
            .unwrap(),
        expected
    );
}

#[test]
fn rearrange_layered_positions_ignores_anchors_and_radial_layout() {
    let bytes = fixture_bytes("hub-spoke.topo.json");
    let package = validate(&bytes);
    let layered = rearrange_layered_positions(&package, &|| false)
        .unwrap()
        .expect("hub-spoke package has layered semantics");
    let stripped_package = validate(&strip_positions(&bytes));
    assert_eq!(
        layered,
        rearrange_layered_positions(&stripped_package, &|| false)
            .unwrap()
            .unwrap()
    );

    let positions = points_by_id(&package, &layered);
    let hub_y = positions["h1"].y;
    for spoke in ["s1", "s2", "s3", "s4", "s5", "s6"] {
        assert!(hub_y < positions[spoke].y, "{spoke} was not below hub");
    }
    let distinct_rows = layered
        .iter()
        .map(|point| canonical_float_bits(point.y))
        .collect::<HashSet<_>>();
    assert_eq!(distinct_rows.len(), 2);

    let hub_role_only = synthetic_package(
        &[
            ("hub", json!({"role": "hub"})),
            ("spoke-a", json!({"role": "spoke"})),
            ("spoke-b", json!({"role": "spoke"})),
            ("spoke-c", json!({"role": "spoke"})),
        ],
        &[("hub", "spoke-a"), ("hub", "spoke-b"), ("hub", "spoke-c")],
        Value::Null,
        None,
    );
    let role_package = validate(&hub_role_only);
    let role_layered = rearrange_layered_positions(&role_package, &|| false)
        .unwrap()
        .expect("canonical hub/spoke roles are layered semantics");
    let role_positions = points_by_id(&role_package, &role_layered);
    for spoke in ["spoke-a", "spoke-b", "spoke-c"] {
        assert!(role_positions["hub"].y < role_positions[spoke].y);
        assert_close(role_positions["spoke-a"].y, role_positions[spoke].y);
    }

    let no_semantics = synthetic_package(
        &[("a", Value::Null), ("b", Value::Null)],
        &[("a", "b")],
        Value::Null,
        None,
    );
    assert_eq!(
        rearrange_layered_positions(&validate(&no_semantics), &|| false).unwrap(),
        None
    );

    let no_datacom = validate(&strip_datacom_extensions(&bytes));
    assert_eq!(
        rearrange_solution_positions(&no_datacom, &|| false).unwrap(),
        None
    );
    assert_eq!(
        rearrange_layered_positions(&no_datacom, &|| false).unwrap(),
        None
    );
}

#[test]
fn large_layer_bands_stay_bounded_and_stats_report_real_isolation_and_collisions() {
    let large_specs = (0..40)
        .map(|index| {
            (
                format!("node-{index:02}"),
                json!({"role": "collapsed_core", "device_type": "s_switch"}),
            )
        })
        .collect::<Vec<_>>();
    let large_nodes = large_specs
        .iter()
        .map(|(id, facts)| (id.as_str(), facts.clone()))
        .collect::<Vec<_>>();
    let large_edges = (0..39)
        .map(|index| (format!("node-{index:02}"), format!("node-{:02}", index + 1)))
        .collect::<Vec<_>>();
    let large_edge_refs = large_edges
        .iter()
        .map(|(left, right)| (left.as_str(), right.as_str()))
        .collect::<Vec<_>>();
    let large_bytes = synthetic_package(
        &large_nodes,
        &large_edge_refs,
        json!({"solution": "branch"}),
        None,
    );
    let large_package = validate(&large_bytes);
    let positions = solution_positions(&large_package, &|| false)
        .unwrap()
        .unwrap();
    let mut xs = positions
        .iter()
        .map(|point| point.x.to_bits())
        .collect::<Vec<_>>();
    xs.sort_unstable();
    xs.dedup();
    assert!(xs.len() <= 8);
    let min_x = positions
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = positions
        .iter()
        .map(|point| point.x)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(max_x - min_x <= 7.0 * 210.0 + 1.0e-9);
    let mut ys = positions
        .iter()
        .map(|point| point.y.to_bits())
        .collect::<Vec<_>>();
    ys.sort_unstable();
    ys.dedup();
    assert!(ys.len() >= 5);

    let isolated_nodes = [
        ("a", json!({"role": "access"})),
        ("b", json!({"role": "access"})),
        ("orphan", json!({"role": "access"})),
    ];
    let isolated = synthetic_package(
        &isolated_nodes,
        &[("a", "b")],
        json!({"solution": "campus"}),
        None,
    );
    let loaded = load_bytes("isolated", &isolated);
    assert_eq!(loaded.layout.stats.components, 2);
    assert_eq!(loaded.layout.stats.non_isolated_components, 1);
    assert_eq!(loaded.layout.stats.isolated_nodes, 1);
    assert_eq!(loaded.layout.stats.isolated_auto_placed, 1);
    assert_eq!(loaded.layout.stats.source_positions, 0);
    assert_eq!(loaded.layout.stats.auto_placed, 3);

    let mut collision_package: Value = serde_json::from_slice(&synthetic_package(
        &isolated_nodes,
        &[("a", "b")],
        json!({"solution": "campus"}),
        None,
    ))
    .unwrap();
    for node in collision_package["nodes"].as_array_mut().unwrap() {
        if matches!(node["id"].as_str(), Some("a" | "b")) {
            node["position"] = json!({"x": 12.0, "y": 34.0});
        }
    }
    let collision_bytes = serde_json::to_vec(&collision_package).unwrap();
    let loaded = load_bytes("collision", &collision_bytes);
    assert_eq!(loaded.layout.stats.source_positions, 2);
    assert_eq!(loaded.layout.stats.missing_positions_before, 1);
    assert_eq!(loaded.layout.stats.auto_placed, 1);
    assert_eq!(loaded.layout.stats.collision_count, 1);
    assert_eq!(loaded.layout.stats.colliding_nodes, 2);
    assert_eq!(loaded.layout.collisions.len(), 1);
    assert_eq!(loaded.layout.collisions[0].point, Point::new(12.0, 34.0));
}

#[test]
fn grouped_block_counts_use_root_groups_components_and_generic_isolation_rules() {
    let root_nodes = [
        ("a", json!({"role": "core"})),
        ("b", json!({"role": "core"})),
        ("c", json!({"role": "core"})),
        ("d", json!({"role": "core"})),
    ];
    let root_bytes = with_groups(
        synthetic_package(
            &root_nodes,
            &[("a", "b"), ("c", "d")],
            json!({"solution": "campus"}),
            None,
        ),
        &[
            ("root", None),
            ("child-a", Some("root")),
            ("child-b", Some("root")),
        ],
        &[
            ("a", "child-a"),
            ("b", "child-b"),
            ("c", "child-b"),
            ("d", "child-b"),
        ],
    );
    let loaded = load_bytes("one-root-two-components", &root_bytes);
    assert_eq!(loaded.layout.stats.components, 2);
    assert_eq!(loaded.layout.stats.non_isolated_components, 2);
    assert_eq!(loaded.layout.stats.isolated_nodes, 0);
    assert_eq!(loaded.layout.stats.grouped_blocks, 2);
    assert_eq!(loaded.layout.stats.ungrouped_blocks, 0);

    let mut anchored: Value = serde_json::from_slice(&root_bytes).unwrap();
    anchored["nodes"][0]["position"] = json!({"x": 500.0, "y": 0.0});
    let anchored_bytes = serde_json::to_vec(&anchored).unwrap();
    let loaded = load_bytes("one-root-two-components-anchored", &anchored_bytes);
    assert_eq!(loaded.layout.stats.components, 2);
    assert_eq!(loaded.layout.stats.source_positions, 1);
    assert_eq!(loaded.layout.stats.grouped_blocks, 1);
    assert_eq!(loaded.layout.stats.ungrouped_blocks, 0);

    let ungrouped_bytes = synthetic_package(
        &[
            ("isolated", json!({"role": "core"})),
            ("u1", json!({"role": "core"})),
            ("u2", json!({"role": "core"})),
        ],
        &[("u1", "u2")],
        json!({"solution": "campus"}),
        None,
    );
    let loaded = load_bytes("ungrouped-isolated", &ungrouped_bytes);
    assert_eq!(loaded.layout.stats.components, 2);
    assert_eq!(loaded.layout.stats.non_isolated_components, 1);
    assert_eq!(loaded.layout.stats.isolated_nodes, 1);
    assert_eq!(loaded.layout.stats.grouped_blocks, 0);
    assert_eq!(loaded.layout.stats.ungrouped_blocks, 1);
}

#[test]
fn thousand_node_layer_uses_near_square_bands_with_unique_positions_and_intact_ha() {
    let standby = membership(
        "large-ha",
        Some("scope"),
        "active_standby",
        "standby",
        Some("secondary"),
    );
    let primary = membership(
        "large-ha",
        Some("scope"),
        "active_standby",
        "active",
        Some("primary"),
    );
    let mut node_specs = Vec::with_capacity(1000);
    node_specs.push((
        "a-standby".to_owned(),
        json!({
            "role": "collapsed_core",
            "device_type": "s_switch",
            "redundancy": [standby]
        }),
    ));
    for index in 0..998 {
        node_specs.push((
            format!("node-{index:04}"),
            json!({"role": "collapsed_core", "device_type": "s_switch"}),
        ));
    }
    node_specs.push((
        "z-primary".to_owned(),
        json!({
            "role": "collapsed_core",
            "device_type": "s_switch",
            "redundancy": [primary]
        }),
    ));
    let nodes = node_specs
        .iter()
        .map(|(id, facts)| (id.as_str(), facts.clone()))
        .collect::<Vec<_>>();
    let bytes = synthetic_package(&nodes, &[], json!({"solution": "branch"}), None);
    let package = validate(&bytes);
    let positions = solution_positions(&package, &|| false).unwrap().unwrap();

    let unique = positions
        .iter()
        .map(|point| (point.x.to_bits(), point.y.to_bits()))
        .collect::<HashSet<_>>();
    assert_eq!(unique.len(), 1000);
    let unique_ys = positions
        .iter()
        .map(|point| point.y.to_bits())
        .collect::<HashSet<_>>();
    assert_eq!(unique_ys.len(), 28);
    let mut per_band = BTreeMap::<u64, usize>::new();
    for point in &positions {
        *per_band.entry(point.y.to_bits()).or_default() += 1;
    }
    assert!(per_band.values().all(|&count| count <= 37));
    assert!(per_band.values().any(|&count| count == 37));

    let min_x = positions
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = positions
        .iter()
        .map(|point| point.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = positions
        .iter()
        .map(|point| point.y)
        .fold(f64::INFINITY, f64::min);
    let max_y = positions
        .iter()
        .map(|point| point.y)
        .fold(f64::NEG_INFINITY, f64::max);
    let ratio = (max_x - min_x) / (max_y - min_y);
    assert!((1.25..=1.45).contains(&ratio), "band ratio was {ratio}");

    let standby_index = id_index(&package.snapshot.nodes, "a-standby");
    let primary_index = id_index(&package.snapshot.nodes, "z-primary");
    assert_close(positions[standby_index].y, positions[primary_index].y);
    assert!(positions[primary_index].x < positions[standby_index].x);
    assert_close(
        positions[standby_index].x - positions[primary_index].x,
        210.0,
    );
}

#[test]
fn bands_from_multiple_layers_never_overlap_vertically() {
    let mut nodes = Vec::new();
    for (prefix, role) in [
        ("wan", "edge"),
        ("core", "collapsed_core"),
        ("access", "access"),
    ] {
        for index in 0..200 {
            nodes.push((format!("{prefix}-{index:03}"), json!({"role": role})));
        }
    }
    let node_refs = nodes
        .iter()
        .map(|(id, facts)| (id.as_str(), facts.clone()))
        .collect::<Vec<_>>();
    let bytes = synthetic_package(&node_refs, &[], json!({"solution": "branch"}), None);
    let package = validate(&bytes);
    let positions = solution_positions(&package, &|| false).unwrap().unwrap();
    let mut ranges = BTreeMap::<u64, (f64, f64)>::new();
    for (index, node) in package.snapshot.nodes.iter().enumerate() {
        let order = package
            .datacom
            .resolve_level(index as u32, node.tier)
            .unwrap()
            .order;
        let y = positions[index].y;
        ranges
            .entry(order)
            .and_modify(|range| {
                range.0 = range.0.min(y);
                range.1 = range.1.max(y);
            })
            .or_insert((y, y));
    }
    let ranges = ranges.into_values().collect::<Vec<_>>();
    assert_eq!(ranges.len(), 3);
    for pair in ranges.windows(2) {
        assert!(pair[1].0 - pair[0].1 >= 155.0 - 1.0e-9);
    }
}

#[test]
fn semantic_layout_honors_cancellation() {
    let package = validate(&strip_positions(&fixture_bytes("branch-ha.topo.json")));
    assert_eq!(
        solution_positions(&package, &|| true),
        Err(LayoutError::Cancelled)
    );
    assert_eq!(
        rearrange_layered_positions(&package, &|| true),
        Err(LayoutError::Cancelled)
    );
}

fn workspace_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn fixture_path(file: &str) -> PathBuf {
    workspace_path("fixtures/sample").join(file)
}

fn fixture_bytes(file: &str) -> Vec<u8> {
    fs::read(fixture_path(file)).unwrap()
}

fn validate(bytes: &[u8]) -> ValidatedPackage {
    topo_core::validate_bytes(bytes, &Limits::default(), &|| false).unwrap()
}

fn load_bytes(label: &str, bytes: &[u8]) -> LoadedScene {
    let temp = TempPackage::new(label, bytes);
    load_pipeline(temp.path()).unwrap()
}

fn strip_positions(bytes: &[u8]) -> Vec<u8> {
    let mut package: Value = serde_json::from_slice(bytes).unwrap();
    for node in package["nodes"].as_array_mut().unwrap() {
        node.as_object_mut().unwrap().remove("position");
    }
    serde_json::to_vec(&package).unwrap()
}

fn scramble_positions(bytes: &[u8]) -> (Vec<u8>, BTreeMap<String, Point>) {
    let mut package: Value = serde_json::from_slice(bytes).unwrap();
    let mut by_id = BTreeMap::new();
    for (index, node) in package["nodes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        let point = Point::new(index as f64 * 317.0 - 913.0, 742.0 - index as f64 * 241.0);
        by_id.insert(node["id"].as_str().unwrap().to_owned(), point);
        node["position"] = json!({"x": point.x, "y": point.y});
    }
    (serde_json::to_vec(&package).unwrap(), by_id)
}

fn strip_datacom_extensions(bytes: &[u8]) -> Vec<u8> {
    let mut package: Value = serde_json::from_slice(bytes).unwrap();
    let remove_extension = |object: &mut serde_json::Map<String, Value>| {
        let Some(extensions) = object.get_mut("extensions").and_then(Value::as_object_mut) else {
            return;
        };
        extensions.remove("cn.easytopo.datacom");
        if extensions.is_empty() {
            object.remove("extensions");
        }
    };
    remove_extension(package.as_object_mut().unwrap());
    for key in ["groups", "nodes", "ports", "links"] {
        for item in package[key].as_array_mut().unwrap() {
            remove_extension(item.as_object_mut().unwrap());
        }
    }
    serde_json::to_vec(&package).unwrap()
}

fn shuffled_package(stripped_bytes: &[u8], mut seed: u64) -> Vec<u8> {
    let mut package: Value = serde_json::from_slice(stripped_bytes).unwrap();
    for key in ["groups", "nodes", "ports", "links"] {
        let values = package[key].as_array_mut().unwrap();
        for index in (1..values.len()).rev() {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let slot = ((seed >> 32) as usize) % (index + 1);
            values.swap(index, slot);
        }
    }
    serde_json::to_vec(&package).unwrap()
}

fn positions_by_id(loaded: &LoadedScene) -> BTreeMap<String, Point> {
    loaded
        .scene
        .snapshot()
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            (
                node.id.clone(),
                loaded.scene.node_position(index as u32).unwrap(),
            )
        })
        .collect()
}

fn points_by_id(package: &ValidatedPackage, positions: &[Point]) -> BTreeMap<String, Point> {
    assert_eq!(package.snapshot.nodes.len(), positions.len());
    package
        .snapshot
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id.clone(), positions[index]))
        .collect()
}

fn assert_same_positions(
    expected: &BTreeMap<String, Point>,
    actual: &BTreeMap<String, Point>,
    label: &str,
) {
    assert_eq!(expected.len(), actual.len(), "{label}");
    for (id, point) in expected {
        assert_eq!(actual.get(id), Some(point), "{label} node {id}");
    }
}

fn assert_all_automatic(loaded: &LoadedScene) {
    assert_eq!(loaded.layout.stats.source_positions, 0);
    assert_eq!(loaded.layout.stats.auto_placed, loaded.scene.node_count());
    assert!(loaded
        .layout
        .placement
        .iter()
        .all(|kind| *kind == PlacementKind::Automatic));
    assert!(loaded.layout.collisions.is_empty());
}

fn assert_close(left: f64, right: f64) {
    assert!(
        (left - right).abs() < 1.0e-6,
        "expected {left} to equal {right}"
    );
}

fn assert_adjacent_on_row(loaded: &LoadedScene, left_id: &str, right_id: &str) {
    let positions = positions_by_id(loaded);
    let left = positions[left_id];
    let right = positions[right_id];
    assert!(left.x < right.x);
    assert_close(left.y, right.y);
    assert!(
        !positions.iter().any(|(id, point)| id != left_id
            && id != right_id
            && (point.y - left.y).abs() < 1.0e-6
            && point.x > left.x
            && point.x < right.x),
        "{left_id} and {right_id} are not adjacent"
    );
}

fn canonical_float_bits(value: f64) -> u64 {
    if value == 0.0 {
        0
    } else {
        value.to_bits()
    }
}

fn assert_group_boxes_compatible(loaded: &LoadedScene) {
    let snapshot = loaded.scene.snapshot();
    let boxes = compute_group_boxes(snapshot, loaded.scene.positions(), false);
    for (index, left) in boxes.iter().enumerate() {
        for right in boxes.iter().skip(index + 1) {
            if is_ancestor(snapshot, &left.id, &right.id)
                || is_ancestor(snapshot, &right.id, &left.id)
            {
                continue;
            }
            assert!(
                !left.bounds_world.intersects(right.bounds_world),
                "group boxes {} and {} overlap: {:?} / {:?}",
                left.id,
                right.id,
                left.bounds_world,
                right.bounds_world
            );
        }
    }
}

fn is_ancestor(snapshot: &Snapshot, ancestor_id: &str, group_id: &str) -> bool {
    let mut current = Some(group_id);
    for _ in 0..=snapshot.groups.len() {
        let Some(group_id) = current else {
            return false;
        };
        if group_id == ancestor_id {
            return true;
        }
        current = snapshot
            .groups
            .iter()
            .find(|group| group.id == group_id)
            .and_then(|group| group.parent_id.as_deref());
    }
    false
}

fn assert_small_viewport_bounds(loaded: &LoadedScene) {
    let snapshot = loaded.scene.snapshot();
    let positions = loaded.scene.positions();
    let min_x = positions
        .iter()
        .map(|point| point.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = positions
        .iter()
        .map(|point| point.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = positions
        .iter()
        .map(|point| point.y)
        .fold(f64::INFINITY, f64::min);
    let max_y = positions
        .iter()
        .map(|point| point.y)
        .fold(f64::NEG_INFINITY, f64::max);
    let boxes = compute_group_boxes(snapshot, positions, false);
    let group_min_x = boxes
        .iter()
        .map(|group| group.bounds_world.min_x)
        .fold(min_x, f64::min);
    let group_max_x = boxes
        .iter()
        .map(|group| group.bounds_world.max_x)
        .fold(max_x, f64::max);
    let group_min_y = boxes
        .iter()
        .map(|group| group.bounds_world.min_y)
        .fold(min_y, f64::min);
    let group_max_y = boxes
        .iter()
        .map(|group| group.bounds_world.max_y)
        .fold(max_y, f64::max);
    assert!(group_max_x - group_min_x <= 900.0);
    assert!(group_max_y - group_min_y <= 720.0);
}

fn id_index(nodes: &[topo_core::Node], id: &str) -> usize {
    nodes
        .iter()
        .position(|node| node.id == id)
        .unwrap_or_else(|| panic!("missing node {id}"))
}

fn synthetic_package(
    nodes: &[(&str, Value)],
    edges: &[(&str, &str)],
    top_datacom: Value,
    link_datacom: Option<Value>,
) -> Vec<u8> {
    let node_values = nodes
        .iter()
        .map(|(id, datacom)| {
            let mut node = json!({
                "id": id,
                "name": id,
                "tier": "unknown",
                "status": "up",
                "layers": ["physical", "l2", "l3"],
            });
            if !datacom.is_null() {
                node["extensions"] = json!({"cn.easytopo.datacom": datacom});
            }
            node
        })
        .collect::<Vec<_>>();
    let mut ports = Vec::new();
    let mut links = Vec::new();
    for (index, &(source, target)) in edges.iter().enumerate() {
        let source_port = format!("{source}:p{index}");
        let target_port = format!("{target}:p{index}");
        ports.push(json!({
            "id": source_port,
            "node_id": source,
            "name": format!("p{index}"),
            "status": "up",
        }));
        ports.push(json!({
            "id": target_port,
            "node_id": target,
            "name": format!("p{index}"),
            "status": "up",
        }));
        let mut link = json!({
            "id": format!("link-{index}"),
            "layer": "physical",
            "source_port": source_port,
            "target_port": target_port,
            "direction": "both",
            "status": "up",
        });
        if let Some(datacom) = &link_datacom {
            link["extensions"] = json!({"cn.easytopo.datacom": datacom});
        }
        links.push(link);
    }
    let mut package = json!({
        "schema_version": "1.0",
        "network_id": "datacom-layout-synthetic",
        "name": "Datacom layout synthetic",
        "groups": [],
        "nodes": node_values,
        "ports": ports,
        "links": links,
    });
    if !top_datacom.is_null() {
        package["extensions"] = json!({"cn.easytopo.datacom": top_datacom});
    }
    serde_json::to_vec(&package).unwrap()
}

fn membership(
    group_id: &str,
    scope: Option<&str>,
    mode: &str,
    state: &str,
    control_role: Option<&str>,
) -> Value {
    let mut membership = json!({
        "group_id": group_id,
        "mode": mode,
        "state": state,
    });
    if let Some(scope) = scope {
        membership["scope"] = json!(scope);
    }
    if let Some(control_role) = control_role {
        membership["control_role"] = json!(control_role);
    }
    membership
}

fn ha_package(memberships: &[(&str, Value)]) -> Vec<u8> {
    let nodes = memberships
        .iter()
        .map(|(id, redundancy)| {
            (
                *id,
                json!({
                    "device_type": "firewall",
                    "role": "firewall",
                    "redundancy": redundancy,
                }),
            )
        })
        .collect::<Vec<_>>();
    synthetic_package(
        &nodes,
        &[(memberships[0].0, memberships[1].0)],
        json!({"solution": "branch", "topology": "hierarchical"}),
        Some(json!({"kind": "heartbeat"})),
    )
}

fn anchored_ha_package(
    primary_anchor: Option<Point>,
    secondary_anchor: Option<Point>,
    extra_anchors: &[(&str, Point)],
) -> Vec<u8> {
    let primary = membership(
        "anchor-ha",
        Some("scope"),
        "active_standby",
        "active",
        Some("primary"),
    );
    let secondary = membership(
        "anchor-ha",
        Some("scope"),
        "active_standby",
        "standby",
        Some("secondary"),
    );
    let mut nodes = vec![
        (
            "z-primary",
            json!({
                "device_type": "firewall",
                "role": "firewall",
                "redundancy": [primary]
            }),
        ),
        (
            "a-standby",
            json!({
                "device_type": "firewall",
                "role": "firewall",
                "redundancy": [secondary]
            }),
        ),
    ];
    let mut edges = vec![("z-primary", "a-standby")];
    for &(id, _) in extra_anchors {
        nodes.push((id, json!({"role": "firewall"})));
        edges.push(("a-standby", id));
    }
    let mut package: Value = serde_json::from_slice(&synthetic_package(
        &nodes,
        &edges,
        json!({"solution": "branch", "topology": "hierarchical"}),
        Some(json!({"kind": "heartbeat"})),
    ))
    .unwrap();
    for node in package["nodes"].as_array_mut().unwrap() {
        let id = node["id"].as_str().unwrap();
        let anchor = match id {
            "z-primary" => primary_anchor,
            "a-standby" => secondary_anchor,
            _ => extra_anchors
                .iter()
                .find_map(|&(anchor_id, point)| (anchor_id == id).then_some(point)),
        };
        if let Some(point) = anchor {
            node["position"] = json!({"x": point.x, "y": point.y});
        }
    }
    serde_json::to_vec(&package).unwrap()
}

fn with_groups(
    bytes: Vec<u8>,
    groups: &[(&str, Option<&str>)],
    assignments: &[(&str, &str)],
) -> Vec<u8> {
    let mut package: Value = serde_json::from_slice(&bytes).unwrap();
    package["groups"] = Value::Array(
        groups
            .iter()
            .map(|&(id, parent_id)| {
                let mut group = json!({"id": id, "name": id});
                if let Some(parent_id) = parent_id {
                    group["parent_id"] = json!(parent_id);
                }
                group
            })
            .collect(),
    );
    for node in package["nodes"].as_array_mut().unwrap() {
        let id = node["id"].as_str().unwrap();
        if let Some((_, group_id)) = assignments.iter().find(|&&(node_id, _)| node_id == id) {
            node["group_id"] = json!(group_id);
        }
    }
    serde_json::to_vec(&package).unwrap()
}

fn assert_legal_and_separated(loaded: &LoadedScene) {
    let positions = loaded.scene.positions();
    for point in positions {
        assert!(point.x.is_finite() && (-10_000_000.0..=10_000_000.0).contains(&point.x));
        assert!(point.y.is_finite() && (-10_000_000.0..=10_000_000.0).contains(&point.y));
    }
    for left in 0..positions.len() {
        for right in left + 1..positions.len() {
            assert!(
                (positions[left].x - positions[right].x)
                    .hypot(positions[left].y - positions[right].y)
                    >= 100.0 - 1.0e-9
            );
        }
    }
}

fn assert_round_trip(label: &str, loaded: &LoadedScene) {
    let destination = TempPackage::empty(label);
    save_layout_copy(destination.path(), &loaded.scene).unwrap();
    let reopened = load_pipeline(destination.path()).unwrap();
    assert_eq!(reopened.layout.positions, loaded.layout.positions);
    assert!(
        reopened.package.diagnostics.is_empty(),
        "{:?}",
        reopened.package.diagnostics
    );
    assert!(reopened
        .layout
        .placement
        .iter()
        .all(|kind| *kind == PlacementKind::Source));
}
