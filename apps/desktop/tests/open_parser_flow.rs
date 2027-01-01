use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use desktop::pipeline::{
    load_pipeline, load_pipeline_bytes, load_pipeline_cancellable, LoadFailure,
};
use topo_core::{DiagnosticCode, Direction, Point};
use topo_render::{pick_at_default, Camera, PickHit, Projection, ProjectionConfig, Viewport};

static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let sequence = TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "easytopo-open-parser-flow-{label}-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn expected_fixture(name: &str) -> PathBuf {
    workspace_root()
        .join("samples/open-parser/lldp/expected")
        .join(name)
}

fn projection_for(scene: &topo_render::Scene) -> Projection {
    let camera = Camera::new(scene.bounds().center(), 1.0).expect("camera builds");
    let viewport = Viewport::new(800.0, 600.0, 1.0).expect("viewport builds");
    Projection::new(
        scene,
        camera,
        viewport,
        ProjectionConfig::default(),
        &|| false,
    )
    .expect("projection builds")
}

fn polyline_midpoint(points: &[Point]) -> Point {
    assert!(points.len() >= 2, "link geometry needs at least two points");
    let segment_length = |pair: &[Point]| {
        let dx = pair[1].x - pair[0].x;
        let dy = pair[1].y - pair[0].y;
        (dx * dx + dy * dy).sqrt()
    };
    let total: f64 = points.windows(2).map(segment_length).sum();
    let mut remaining = total / 2.0;
    for pair in points.windows(2) {
        let length = segment_length(pair);
        if length > 0.0 && remaining <= length {
            let ratio = remaining / length;
            return Point::new(
                pair[0].x + (pair[1].x - pair[0].x) * ratio,
                pair[0].y + (pair[1].y - pair[0].y) * ratio,
            );
        }
        remaining -= length;
    }
    *points.last().expect("non-empty geometry")
}

#[test]
fn valid_lldp_package_loads_layouts_renders_and_picks() {
    let path = expected_fixture("campus-lldp.topo.json");
    let loaded = load_pipeline(&path).expect("campus-lldp.topo.json must load");
    assert_eq!(loaded.path, path);
    let snapshot = loaded.package.snapshot.as_ref();
    assert_eq!(snapshot.network_id, "campus-lldp");
    assert_eq!(
        (
            snapshot.nodes.len(),
            snapshot.ports.len(),
            snapshot.links.len()
        ),
        (2, 2, 1)
    );
    assert_eq!(
        snapshot
            .nodes
            .iter()
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        vec!["ACC-01", "CORE-01"]
    );
    assert_eq!(
        snapshot
            .ports
            .iter()
            .map(|port| port.id.as_str())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["ACC-01:GE0_0_48", "CORE-01:GE1_0_1"])
    );
    let link = &snapshot.links[0];
    assert_eq!(link.id, "lldp-556ab3c7ff21893d");
    assert_eq!(link.direction, Direction::Both);
    assert_eq!(link.source_port, "ACC-01:GE0_0_48");
    assert_eq!(link.target_port, "CORE-01:GE1_0_1");

    assert_eq!(loaded.layout.positions.len(), 2);
    for position in &loaded.layout.positions {
        assert!(position.x.is_finite() && position.y.is_finite());
    }
    assert_ne!(loaded.layout.positions[0], loaded.layout.positions[1]);

    let scene = &loaded.scene;
    assert_eq!(scene.node_count(), 2);
    assert_eq!(scene.port_count(), 2);
    assert_eq!(scene.link_count(), 1);
    assert_eq!(scene.positions(), loaded.layout.positions.as_slice());
    let acc_index = scene.node_index("ACC-01").expect("ACC-01 in scene");
    let core_index = scene.node_index("CORE-01").expect("CORE-01 in scene");
    let acc_position = scene.node_position(acc_index).expect("ACC-01 position");
    let core_position = scene.node_position(core_index).expect("CORE-01 position");
    assert!(acc_position.x.is_finite() && acc_position.y.is_finite());
    assert!(core_position.x.is_finite() && core_position.y.is_finite());
    assert_ne!(acc_position, core_position);
    let geometry = scene
        .link_geometry_by_id("lldp-556ab3c7ff21893d")
        .expect("link geometry present");
    assert!(!geometry.points.is_empty());

    let projection = projection_for(scene);
    for (node_id, position) in [("ACC-01", acc_position), ("CORE-01", core_position)] {
        let hit = pick_at_default(scene, &projection, projection.world_to_logical(position))
            .expect("node is pickable");
        match hit {
            PickHit::Node(node) => assert_eq!(node.node_id, node_id),
            other => panic!("expected node pick for {node_id}, got {other:?}"),
        }
    }
    let link_midpoint = polyline_midpoint(&geometry.points);
    let link_hit = pick_at_default(
        scene,
        &projection,
        projection.world_to_logical(link_midpoint),
    )
    .expect("link is pickable");
    match link_hit {
        PickHit::Link(link) => {
            assert_eq!(link.link_id, "lldp-556ab3c7ff21893d");
            assert_eq!(link.source_port_id, "ACC-01:GE0_0_48");
            assert_eq!(link.target_port_id, "CORE-01:GE1_0_1");
            assert_eq!(link.direction, Direction::Both);
        }
        other => panic!("expected link pick, got {other:?}"),
    }

    let bytes = fs::read(&path).unwrap();
    let from_bytes = load_pipeline_bytes(Path::new("campus-lldp.topo.json"), &bytes)
        .expect("bytes loader accepts the same package");
    assert_eq!(from_bytes.scene.node_count(), 2);
    assert_eq!(from_bytes.scene.link_count(), 1);
    let cancellable = load_pipeline_cancellable(&path, &|| false)
        .expect("cancellable loader accepts the package");
    assert_eq!(cancellable.scene.node_count(), 2);
    assert_eq!(cancellable.scene.link_count(), 1);
}

#[test]
fn broken_target_only_returns_diagnostics_and_repaired_copy_loads() {
    let broken_path = expected_fixture("broken-target.topo.json");
    let broken_bytes = fs::read(&broken_path).unwrap();
    let failure = load_pipeline(&broken_path).expect_err("broken target must be rejected");
    assert!(matches!(failure, LoadFailure::Diagnostics(_)));
    assert_eq!(failure.code(), "E_REF");
    assert_eq!(failure.pointer().as_deref(), Some("/links/0/target_port"));
    let diagnostics = failure.diagnostics().expect("diagnostics failure");
    assert_eq!(diagnostics.error_count, 1);
    assert_eq!(diagnostics.warning_count, 1);
    assert_eq!(diagnostics.total_count, 2);
    let reference = diagnostics
        .records
        .iter()
        .find(|record| record.code == DiagnosticCode::Reference)
        .expect("E_REF record");
    assert_eq!(reference.pointer.as_deref(), Some("/links/0/target_port"));
    assert_eq!(reference.entry.as_deref(), Some("CORE-01:GE9_9_9"));
    assert_eq!(
        reference.entity_id.as_deref(),
        Some("lldp-556ab3c7ff21893d")
    );
    assert_eq!((reference.line, reference.column), (Some(38), Some(22)));
    let isolated = diagnostics
        .records
        .iter()
        .find(|record| record.code == DiagnosticCode::Isolated)
        .expect("W_ISOLATED record");
    assert_eq!(isolated.pointer.as_deref(), Some("/nodes/1"));
    assert_eq!(isolated.entry.as_deref(), Some("links=0"));
    assert_eq!(isolated.entity_id.as_deref(), Some("CORE-01"));
    assert_eq!((isolated.line, isolated.column), (Some(13), Some(5)));

    let bytes_failure = load_pipeline_bytes(Path::new("broken-target.topo.json"), &broken_bytes)
        .expect_err("broken bytes must be rejected");
    assert!(matches!(bytes_failure, LoadFailure::Diagnostics(_)));
    assert_eq!(bytes_failure.code(), "E_REF");

    let temp = TempDir::new("repair");
    let repaired_path = temp.path().join("campus-lldp-repaired.topo.json");
    let repaired_text = String::from_utf8(broken_bytes)
        .unwrap()
        .replace("CORE-01:GE9_9_9", "CORE-01:GE1_0_1");
    fs::write(&repaired_path, repaired_text).unwrap();
    let before = fs::read(&repaired_path).unwrap();

    let loaded = load_pipeline(&repaired_path).expect("repaired package loads");
    let snapshot = loaded.package.snapshot.as_ref();
    assert_eq!(
        (
            snapshot.nodes.len(),
            snapshot.ports.len(),
            snapshot.links.len()
        ),
        (2, 2, 1)
    );
    let link = &snapshot.links[0];
    assert_eq!(link.id, "lldp-556ab3c7ff21893d");
    assert_eq!(link.source_port, "ACC-01:GE0_0_48");
    assert_eq!(link.target_port, "CORE-01:GE1_0_1");
    assert_eq!(link.direction, Direction::Both);
    assert_eq!(loaded.scene.node_count(), 2);
    assert_eq!(loaded.scene.port_count(), 2);
    assert_eq!(loaded.scene.link_count(), 1);
    let rechecked =
        load_pipeline_cancellable(&repaired_path, &|| false).expect("repaired package rechecks");
    assert_eq!(rechecked.scene.link_count(), 1);
    assert_eq!(fs::read(&repaired_path).unwrap(), before);
}
