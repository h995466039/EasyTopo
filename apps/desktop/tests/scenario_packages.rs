use std::collections::BTreeSet;
use std::path::PathBuf;

use desktop::analysis::{
    build_relation_report, FocusTarget, IncidentAnalysis, IncidentDirection, IncidentSource,
    NetworkKind, NetworkSummary, ViewMode,
};
use desktop::pipeline::{compute_group_boxes, load_builtin, load_pipeline, BuiltinNetwork};
use topo_core::{Direction, Layer, LayerMask, NetworkIndex, Point, Snapshot, Status};

const CANVAS_WIDTH: f64 = 904.0;
const CANVAS_HEIGHT: f64 = 820.0;
const CANVAS_MARGIN: f64 = 80.0;
const MIN_NODE_SPACING: f64 = 100.0;
const MIN_LINK_CLEARANCE: f64 = 40.0;

struct ScenarioCase {
    file: &'static str,
    network_id: &'static str,
    kind: NetworkKind,
    nodes: usize,
    ports: usize,
    physical_links: usize,
    logical_links: usize,
    down_nodes: usize,
    degraded_nodes: usize,
    down_links: usize,
    degraded_links: usize,
    incident_link: &'static str,
    logical_link: &'static str,
}

const SCENARIOS: [ScenarioCase; 6] = [
    ScenarioCase {
        file: "fixtures/sample/spine-leaf.topo.json",
        network_id: "spine-leaf-dc-demo",
        kind: NetworkKind::SpineLeaf,
        nodes: 6,
        ports: 22,
        physical_links: 9,
        logical_links: 2,
        down_nodes: 0,
        degraded_nodes: 1,
        down_links: 1,
        degraded_links: 2,
        incident_link: "phy-s1-l1-b",
        logical_link: "l3-erp",
    },
    ScenarioCase {
        file: "fixtures/sample/ring.topo.json",
        network_id: "metro-ring-demo",
        kind: NetworkKind::Ring,
        nodes: 6,
        ports: 14,
        physical_links: 6,
        logical_links: 1,
        down_nodes: 0,
        degraded_nodes: 1,
        down_links: 0,
        degraded_links: 2,
        incident_link: "phy-r2-r3",
        logical_link: "l2-ring-service",
    },
    ScenarioCase {
        file: "fixtures/sample/hub-spoke.topo.json",
        network_id: "hub-spoke-branch-demo",
        kind: NetworkKind::HubSpoke,
        nodes: 7,
        ports: 14,
        physical_links: 6,
        logical_links: 1,
        down_nodes: 0,
        degraded_nodes: 1,
        down_links: 0,
        degraded_links: 2,
        incident_link: "phy-hq-s2",
        logical_link: "l3-shared-service",
    },
    ScenarioCase {
        file: "fixtures/sample/mesh.topo.json",
        network_id: "backbone-mesh-demo",
        kind: NetworkKind::Mesh,
        nodes: 5,
        ports: 22,
        physical_links: 10,
        logical_links: 1,
        down_nodes: 0,
        degraded_nodes: 1,
        down_links: 0,
        degraded_links: 2,
        incident_link: "phy-m1-m2",
        logical_link: "l3-core-sync",
    },
    ScenarioCase {
        file: "fixtures/sample/chain.topo.json",
        network_id: "linear-chain-demo",
        kind: NetworkKind::Chain,
        nodes: 6,
        ports: 12,
        physical_links: 5,
        logical_links: 1,
        down_nodes: 0,
        degraded_nodes: 1,
        down_links: 0,
        degraded_links: 2,
        incident_link: "phy-c2-c3",
        logical_link: "l2-relay-vlan",
    },
    ScenarioCase {
        file: "fixtures/sample/mixed.topo.json",
        network_id: "mixed-dual-hub-demo",
        kind: NetworkKind::Mixed,
        nodes: 8,
        ports: 16,
        physical_links: 7,
        logical_links: 1,
        down_nodes: 0,
        degraded_nodes: 1,
        down_links: 0,
        degraded_links: 2,
        incident_link: "phy-west-east",
        logical_link: "l3-west-east-backup",
    },
];

#[test]
fn builtin_network_catalog_loads_every_repository_fixture() {
    let expected = [
        (
            BuiltinNetwork::Campus,
            "园区综合",
            "fixtures/sample/operations.topo.json",
            "easy-campus-demo",
            NetworkKind::LayeredCampus,
        ),
        (
            BuiltinNetwork::BranchHa,
            "分支双机",
            "fixtures/sample/branch-ha.topo.json",
            "branch-ha-datacom-demo",
            NetworkKind::Mixed,
        ),
        (
            BuiltinNetwork::EvpnFabric,
            "EVPN 双活",
            "fixtures/sample/evpn-fabric.topo.json",
            "evpn-fabric-datacom-demo",
            NetworkKind::Mixed,
        ),
        (
            BuiltinNetwork::ProviderWan,
            "运营商双归",
            "fixtures/sample/provider-wan.topo.json",
            "provider-wan-datacom-demo",
            NetworkKind::Mesh,
        ),
        (
            BuiltinNetwork::SpineLeaf,
            "叶脊网络",
            "fixtures/sample/spine-leaf.topo.json",
            "spine-leaf-dc-demo",
            NetworkKind::SpineLeaf,
        ),
        (
            BuiltinNetwork::Ring,
            "环形网络",
            "fixtures/sample/ring.topo.json",
            "metro-ring-demo",
            NetworkKind::Ring,
        ),
        (
            BuiltinNetwork::HubSpoke,
            "星型网络",
            "fixtures/sample/hub-spoke.topo.json",
            "hub-spoke-branch-demo",
            NetworkKind::HubSpoke,
        ),
        (
            BuiltinNetwork::Mesh,
            "网状网络",
            "fixtures/sample/mesh.topo.json",
            "backbone-mesh-demo",
            NetworkKind::Mesh,
        ),
        (
            BuiltinNetwork::Chain,
            "链式网络",
            "fixtures/sample/chain.topo.json",
            "linear-chain-demo",
            NetworkKind::Chain,
        ),
        (
            BuiltinNetwork::Mixed,
            "混合网络",
            "fixtures/sample/mixed.topo.json",
            "mixed-dual-hub-demo",
            NetworkKind::Mixed,
        ),
        (
            BuiltinNetwork::Sample,
            "北区园区",
            "fixtures/sample/campus.topo.json",
            "campus-north",
            NetworkKind::LayeredCampus,
        ),
    ];
    assert_eq!(
        BuiltinNetwork::ALL,
        expected.map(|(entry, _, _, _, _)| entry)
    );

    for (entry, name, path, network_id, kind) in expected {
        let loaded = load_builtin(entry).unwrap_or_else(|error| {
            panic!(
                "builtin {:?} failed repository fixture loading: {error:?}",
                entry
            )
        });
        assert_eq!(entry.name(), name);
        assert_eq!(loaded.path, PathBuf::from(path));
        assert_eq!(loaded.package.snapshot.network_id, network_id);
        assert_eq!(loaded.layout.positions.len(), loaded.scene.node_count());
        assert_eq!(
            NetworkSummary::from_scene(&loaded.scene)
                .classification
                .kind,
            kind
        );
    }
}

#[test]
fn scenario_packages_load_classify_and_remain_traceable() {
    for case in SCENARIOS {
        let path = workspace_path(case.file);
        let loaded = load_pipeline(&path).unwrap_or_else(|error| {
            panic!("{} failed app loading: {error:?}", case.file);
        });
        let snapshot = loaded.scene.snapshot();

        assert_eq!(snapshot.network_id, case.network_id, "{}", case.file);
        assert!(
            loaded.package.diagnostics.is_empty(),
            "{} emitted validation diagnostics: {:#?}",
            case.file,
            loaded.package.diagnostics
        );
        assert_eq!(snapshot.groups.len(), 2, "{}", case.file);
        assert_eq!(snapshot.nodes.len(), case.nodes, "{}", case.file);
        assert_eq!(snapshot.ports.len(), case.ports, "{}", case.file);
        assert_eq!(
            snapshot.links.len(),
            case.physical_links + case.logical_links,
            "{}",
            case.file
        );

        let summary = NetworkSummary::from_scene(&loaded.scene);
        assert_eq!(
            summary.classification.kind, case.kind,
            "{} classification evidence: {:#?}",
            case.file, summary.classification.evidence
        );
        assert_eq!(summary.classification.evidence.len(), 3, "{}", case.file);
        assert!(
            summary
                .classification
                .evidence
                .iter()
                .all(|evidence| !evidence.trim().is_empty()),
            "{}",
            case.file
        );
        assert_eq!(
            summary.counts_for(ViewMode::Physical).links,
            case.physical_links,
            "{}",
            case.file
        );
        assert_eq!(
            summary.counts_for(ViewMode::Logical).links,
            case.logical_links,
            "{}",
            case.file
        );
        assert_eq!(summary.down_nodes, case.down_nodes, "{}", case.file);
        assert_eq!(summary.degraded_nodes, case.degraded_nodes, "{}", case.file);
        assert_eq!(summary.down_links, case.down_links, "{}", case.file);
        assert_eq!(summary.degraded_links, case.degraded_links, "{}", case.file);

        verify_layout(&loaded, &case);
        verify_ports_and_supports(&loaded, &case);
        verify_incident_trace(&loaded, &case, summary);
    }
}

fn verify_layout(loaded: &desktop::pipeline::LoadedScene, case: &ScenarioCase) {
    assert_eq!(
        loaded.layout.stats.source_positions, case.nodes,
        "{}",
        case.file
    );
    assert_eq!(loaded.layout.stats.auto_placed, 0, "{}", case.file);
    assert!(
        loaded.layout.collisions.is_empty(),
        "{} has position collisions",
        case.file
    );

    let positions = loaded.scene.positions();
    for (node_index, position) in positions.iter().enumerate() {
        assert!(
            position.x >= CANVAS_MARGIN
                && position.x <= CANVAS_WIDTH - CANVAS_MARGIN
                && position.y >= CANVAS_MARGIN
                && position.y <= CANVAS_HEIGHT - CANVAS_MARGIN,
            "{} node {node_index} leaves the safe canvas area at ({}, {})",
            case.file,
            position.x,
            position.y
        );
    }
    for left in 0..positions.len() {
        for right in left + 1..positions.len() {
            let spacing = distance(positions[left], positions[right]);
            assert!(
                spacing >= MIN_NODE_SPACING,
                "{} nodes {left} and {right} are only {spacing:.1} apart",
                case.file
            );
        }
    }

    let groups = compute_group_boxes(loaded.scene.snapshot(), loaded.scene.positions(), false);
    assert_eq!(groups.len(), 2, "{}", case.file);
    for group in &groups {
        let bounds = group.bounds_world;
        assert!(
            bounds.min_x >= CANVAS_MARGIN
                && bounds.max_x <= CANVAS_WIDTH - CANVAS_MARGIN
                && bounds.min_y >= CANVAS_MARGIN
                && bounds.max_y <= CANVAS_HEIGHT - CANVAS_MARGIN,
            "{} group {} leaves the padded canvas area: {bounds:?}",
            case.file,
            group.id
        );
    }
    for left in 0..groups.len() {
        for right in left + 1..groups.len() {
            assert!(
                !groups[left]
                    .bounds_world
                    .intersects(groups[right].bounds_world),
                "{} groups {} and {} overlap",
                case.file,
                groups[left].id,
                groups[right].id
            );
        }
    }

    for (link_index, edge) in loaded.package.index.link_edges.iter().enumerate() {
        let geometry = loaded
            .scene
            .link_geometry(link_index as u32)
            .unwrap_or_else(|| panic!("{} link {link_index} has no geometry", case.file));
        for (node_index, position) in positions.iter().enumerate() {
            if node_index == edge.source_node as usize || node_index == edge.target_node as usize {
                continue;
            }
            let clearance = polyline_distance(*position, &geometry.points);
            assert!(
                clearance > MIN_LINK_CLEARANCE,
                "{} link {} passes {clearance:.1} from unrelated node {node_index}",
                case.file,
                loaded.scene.snapshot().links[link_index].id
            );
        }
    }
}

fn verify_ports_and_supports(loaded: &desktop::pipeline::LoadedScene, case: &ScenarioCase) {
    let snapshot = loaded.scene.snapshot();
    let index = loaded.scene.network_index();
    let mut used_ports = BTreeSet::new();
    let mut physical_links = 0usize;
    let mut logical_links = 0usize;

    for (link_index, edge) in index.link_edges.iter().enumerate() {
        let link = &snapshot.links[link_index];
        let source_port = &snapshot.ports[edge.source_port as usize];
        let target_port = &snapshot.ports[edge.target_port as usize];
        let source_node = &snapshot.nodes[edge.source_node as usize];
        let target_node = &snapshot.nodes[edge.target_node as usize];

        assert_eq!(source_port.node_id, source_node.id, "{}", case.file);
        assert_eq!(target_port.node_id, target_node.id, "{}", case.file);
        assert_ne!(edge.source_node, edge.target_node, "{}", case.file);
        assert_ne!(edge.source_port, edge.target_port, "{}", case.file);
        assert!(source_node.layers.contains(link.layer), "{}", case.file);
        assert!(target_node.layers.contains(link.layer), "{}", case.file);
        assert!(
            used_ports.insert(link.source_port.as_str()),
            "{} reuses port {}",
            case.file,
            link.source_port
        );
        assert!(
            used_ports.insert(link.target_port.as_str()),
            "{} reuses port {}",
            case.file,
            link.target_port
        );

        match link.layer {
            Layer::Physical => {
                physical_links += 1;
                assert_eq!(link.direction, Direction::Both, "{}", case.file);
                assert!(link.supports.is_empty(), "{}", case.file);
            }
            Layer::L2 | Layer::L3 => {
                logical_links += 1;
                assert!(!link.supports.is_empty(), "{}", case.file);
                assert!(
                    reaches_physical(snapshot, index, link_index),
                    "{} logical link {} has no physical carrier",
                    case.file,
                    link.id
                );
                for support_id in &link.supports {
                    let support_index = index
                        .link_index(support_id)
                        .unwrap_or_else(|| panic!("{} missing support {support_id}", case.file));
                    let support = &snapshot.links[support_index as usize];
                    let valid_layer = matches!(
                        (link.layer, support.layer),
                        (Layer::L2, Layer::Physical)
                            | (Layer::L3, Layer::Physical)
                            | (Layer::L3, Layer::L2)
                    );
                    assert!(
                        valid_layer,
                        "{} link {} cannot be supported by {}",
                        case.file, link.id, support.id
                    );
                }
            }
        }
    }

    assert_eq!(physical_links, case.physical_links, "{}", case.file);
    assert_eq!(logical_links, case.logical_links, "{}", case.file);
    assert_eq!(used_ports.len(), case.ports, "{}", case.file);
}

fn verify_incident_trace(
    loaded: &desktop::pipeline::LoadedScene,
    case: &ScenarioCase,
    summary: NetworkSummary,
) {
    let snapshot = loaded.scene.snapshot();
    let index = loaded.scene.network_index();
    let incident_index = index
        .link_index(case.incident_link)
        .unwrap_or_else(|| panic!("{} missing incident link", case.file));
    let logical_index = index
        .link_index(case.logical_link)
        .unwrap_or_else(|| panic!("{} missing logical link", case.file));
    let incident_link = &snapshot.links[incident_index as usize];
    let logical_link = &snapshot.links[logical_index as usize];

    assert_ne!(incident_link.status, Status::Up, "{}", case.file);
    assert_eq!(logical_link.status, Status::Degraded, "{}", case.file);
    assert!(
        incident_link
            .extensions
            .contains_key("cn.easytopo.incident"),
        "{} incident lacks a troubleshooting note",
        case.file
    );
    assert!(
        summary.down_links + summary.degraded_links > 0,
        "{} has no link anomaly",
        case.file
    );

    let report = build_relation_report(
        &loaded.scene,
        Some(&FocusTarget::Link(case.logical_link.to_owned())),
    );
    assert_eq!(
        report.supports.len(),
        logical_link.supports.len(),
        "{}",
        case.file
    );
    let reported_supports = report
        .supports
        .iter()
        .map(|item| match &item.target {
            FocusTarget::Link(id) => id.clone(),
            other => panic!("{} relation target is not a link: {other:?}", case.file),
        })
        .collect::<BTreeSet<_>>();
    let expected_supports = logical_link
        .supports
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>();
    assert_eq!(reported_supports, expected_supports, "{}", case.file);

    let incident = IncidentAnalysis::compute(
        &loaded.scene,
        IncidentSource::Link(case.incident_link.to_owned()),
        1,
        IncidentDirection::Both,
        LayerMask::from_bits(0b111),
    )
    .unwrap_or_else(|| panic!("{} incident analysis returned None", case.file));
    assert!(
        incident.affected_links.contains(&logical_index),
        "{} incident {} does not reach {}",
        case.file,
        incident_link.id,
        logical_link.id
    );
}

fn reaches_physical(snapshot: &Snapshot, index: &NetworkIndex, root: usize) -> bool {
    let mut pending = vec![root];
    let mut visited = BTreeSet::new();
    while let Some(link_index) = pending.pop() {
        if !visited.insert(link_index) {
            continue;
        }
        for support_id in &snapshot.links[link_index].supports {
            let support_index = index
                .link_index(support_id)
                .expect("validated support reference must resolve")
                as usize;
            if snapshot.links[support_index].layer == Layer::Physical {
                return true;
            }
            pending.push(support_index);
        }
    }
    false
}

fn polyline_distance(point: Point, points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|segment| distance_to_segment(point, segment[0], segment[1]))
        .fold(f64::INFINITY, f64::min)
}

fn distance_to_segment(point: Point, start: Point, end: Point) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length_squared = dx * dx + dy * dy;
    if length_squared == 0.0 {
        return distance(point, start);
    }
    let projection = ((point.x - start.x) * dx + (point.y - start.y) * dy) / length_squared;
    let clamped = projection.clamp(0.0, 1.0);
    let nearest = Point::new(start.x + clamped * dx, start.y + clamped * dy);
    distance(point, nearest)
}

fn distance(left: Point, right: Point) -> f64 {
    (left.x - right.x).hypot(left.y - right.y)
}

fn workspace_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}
