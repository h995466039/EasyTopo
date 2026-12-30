use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use topo_core::{validate_bytes, Layer, Limits, Status, Tier};
use topo_fixtures::{
    build_manifest, generate, manifest_entry, sha256_hex, write_package, GeneratedFixture, SetKind,
    GENERATOR_VERSION,
};

fn workspace_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn validate(generated: &GeneratedFixture) -> topo_core::ValidatedPackage {
    let cancel = || false;
    validate_bytes(&generated.json, &Limits::default(), &cancel)
        .expect("generated fixture must satisfy the v1.0 contract")
}

#[test]
fn exact_counts_match_spec_for_d3_d10_and_streaming_d50() {
    let d3 = generate(42, SetKind::D3);
    assert_eq!(d3.stats.nodes, 3_000);
    assert_eq!(d3.stats.ports, 18_000);
    assert_eq!(d3.stats.links, 9_000);
    assert_eq!(d3.stats.groups, 180);
    assert_eq!(d3.stats.parent_groups, 30);
    assert_eq!(d3.stats.child_groups, 150);
    assert_eq!(d3.stats.physical_links, 6_000);
    assert_eq!(d3.stats.l3_links, 3_000);

    let d10 = generate(42, SetKind::D10);
    assert_eq!(d10.stats.nodes, 10_000);
    assert_eq!(d10.stats.ports, 60_000);
    assert_eq!(d10.stats.links, 30_000);
    assert_eq!(d10.stats.groups, 600);
    assert_eq!(d10.stats.parent_groups, 100);
    assert_eq!(d10.stats.child_groups, 500);
    let package10 = validate(&d10);
    assert_eq!(package10.snapshot.nodes.len(), 10_000);
    assert_eq!(package10.snapshot.ports.len(), 60_000);
    assert_eq!(package10.snapshot.links.len(), 30_000);
    assert_eq!(package10.snapshot.groups.len(), 600);

    let mut sink = io::sink();
    let d50_stats = write_package(&mut sink, 42, SetKind::D50).unwrap();
    assert_eq!(d50_stats.nodes, 50_000);
    assert_eq!(d50_stats.ports, 300_000);
    assert_eq!(d50_stats.links, 150_000);
    assert_eq!(d50_stats.groups, 3_000);
    assert_eq!(d50_stats.generator_version, GENERATOR_VERSION);
}

#[test]
fn d3_package_obeys_every_topology_and_group_rule() {
    let generated = generate(42, SetKind::D3);
    let package = validate(&generated);
    let snapshot = &package.snapshot;

    assert_eq!(snapshot.nodes.len(), 3_000);
    assert_eq!(snapshot.ports.len(), 18_000);
    assert_eq!(snapshot.links.len(), 9_000);
    assert_eq!(snapshot.groups.len(), 180);
    assert!(package.diagnostics.is_empty());
    assert_eq!(snapshot.network_id, "bench-d3-s42");
    assert_eq!(snapshot.name, "EasyTopo D3 benchmark seed 42");

    let group_by_id: HashMap<&str, &topo_core::Group> = snapshot
        .groups
        .iter()
        .map(|group| (group.id.as_str(), group))
        .collect();
    let root_groups: Vec<_> = snapshot
        .groups
        .iter()
        .filter(|group| group.parent_id.is_none())
        .collect();
    assert_eq!(root_groups.len(), 30);
    for block in 0..30 {
        let parent_id = format!("g{:05}", block + 1);
        let parent = group_by_id[parent_id.as_str()];
        assert!(parent.parent_id.is_none());
        for child_offset in 0..5 {
            let child_id = format!("sg{:05}", block * 5 + child_offset + 1);
            let child = group_by_id[child_id.as_str()];
            assert_eq!(child.parent_id.as_deref(), Some(parent_id.as_str()));
        }
    }

    let port_by_id: HashMap<&str, &topo_core::Port> = snapshot
        .ports
        .iter()
        .map(|port| (port.id.as_str(), port))
        .collect();
    assert_eq!(port_by_id.len(), 18_000);

    let mut used_ports = HashSet::with_capacity(snapshot.ports.len());
    let mut chinese_names = 0usize;
    let mut english_names = 0usize;
    for seat in 1..=3_000usize {
        let node = &snapshot.nodes[seat - 1];
        assert_eq!(node.id, format!("n{seat:05}"));
        assert_eq!(node.status, Status::Up);
        assert!(node.position.is_none());
        assert!(node.layers.contains(Layer::Physical));
        assert!(node.layers.contains(Layer::L3));

        let local = (seat - 1) % 100 + 1;
        let expected_tier = if local == 1 {
            Tier::Core
        } else if local <= 10 {
            Tier::Aggregation
        } else {
            Tier::Access
        };
        assert_eq!(node.tier, expected_tier);
        if seat % 2 == 1 {
            assert!(node
                .name
                .chars()
                .any(|character| character as u32 >= 0x4e00));
            chinese_names += 1;
        } else {
            assert!(node.name.is_ascii());
            english_names += 1;
        }

        let block = (seat - 1) / 100;
        let child = (local - 1) / 20;
        let expected_group = format!("sg{:05}", block * 5 + child + 1);
        assert_eq!(node.group_id.as_deref(), Some(expected_group.as_str()));

        for edge in 0..3 {
            let link = &snapshot.links[(seat - 1) * 3 + edge];
            assert_eq!(link.id, format!("e{:05}", (seat - 1) * 3 + edge + 1));
            assert_eq!(link.status, Status::Up);
            assert!(link.supports.is_empty());
            let target = expected_target(seat, edge, 3_000);
            let source_port = port_by_id[link.source_port.as_str()];
            let target_port = port_by_id[link.target_port.as_str()];
            assert_eq!(source_port.node_id, node.id);
            assert_eq!(target_port.node_id, format!("n{target:05}"));
            assert_ne!(link.source_port, link.target_port);
            assert!(used_ports.insert(link.source_port.as_str()));
            assert!(used_ports.insert(link.target_port.as_str()));

            if edge < 2 {
                assert_eq!(link.layer, Layer::Physical);
                assert_eq!(link.direction, topo_core::Direction::Both);
            } else {
                assert_eq!(link.layer, Layer::L3);
                assert_eq!(link.direction, topo_core::Direction::Forward);
            }
        }
    }
    assert_eq!(chinese_names, 1_500);
    assert_eq!(english_names, 1_500);
    assert_eq!(used_ports.len(), snapshot.ports.len());
}

fn expected_target(source: usize, edge: usize, total: usize) -> usize {
    match edge {
        0 => source % total + 1,
        1 => {
            let block_start = (source - 1) / 100 * 100 + 1;
            if source == block_start {
                block_start + 1
            } else {
                block_start
            }
        }
        _ => (source - 1 + 17) % total + 1,
    }
}

#[test]
fn same_seed_is_byte_identical_and_digest_is_stable() {
    let first = generate(42, SetKind::D3);
    let second = generate(42, SetKind::D3);
    assert_eq!(first.json, second.json);
    assert_eq!(first.sha256, second.sha256);
    assert_eq!(first.byte_len, first.json.len());
    assert_eq!(first.sha256, sha256_hex(&first.json));
    assert_eq!(first.stats, second.stats);

    let other_seed = generate(43, SetKind::D3);
    assert_ne!(first.sha256, other_seed.sha256);
    assert_eq!(first.stats.nodes, other_seed.stats.nodes);
    assert_eq!(first.stats.links, other_seed.stats.links);

    let d10 = generate(42, SetKind::D10);
    let d10_again = generate(42, SetKind::D10);
    assert_eq!(d10.json, d10_again.json);
    assert_eq!(d10.sha256, d10_again.sha256);
}

#[test]
fn manifest_entries_capture_version_seed_stats_hash_and_size() {
    let d3 = generate(42, SetKind::D3);
    let d10 = generate(42, SetKind::D10);
    let entry = manifest_entry(&d3);
    assert_eq!(entry.file, "D3.topo.json");
    assert_eq!(entry.stats, d3.stats);
    assert_eq!(entry.sha256, d3.sha256);
    assert_eq!(entry.byte_len, d3.byte_len);

    let manifest = build_manifest(42, &[d3, d10]);
    assert_eq!(manifest.generator_version, GENERATOR_VERSION);
    assert_eq!(manifest.seed, 42);
    assert_eq!(manifest.sets.len(), 2);
    assert_eq!(manifest.sets["D3"].stats.nodes, 3_000);
    assert_eq!(manifest.sets["D10"].stats.nodes, 10_000);
    assert_eq!(manifest.sets["D10"].stats.groups, 600);
}

#[test]
fn checked_in_d3_d10_and_manifest_match_their_sha256() {
    let manifest_path = workspace_path("fixtures/bench/manifest.json");
    let manifest_bytes = fs::read(&manifest_path).expect("bench manifest is generated");
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes).unwrap();
    assert_eq!(manifest["generator_version"], GENERATOR_VERSION);
    assert_eq!(manifest["seed"], 42);

    for (set, expected_nodes, expected_groups) in
        [(SetKind::D3, 3_000, 180), (SetKind::D10, 10_000, 600)]
    {
        let entry = &manifest["sets"][set.label()];
        assert_eq!(entry["nodes"], expected_nodes);
        assert_eq!(entry["groups"], expected_groups);
        let bytes = fs::read(workspace_path(&format!(
            "fixtures/bench/{}",
            set.file_name()
        )))
        .expect("bench fixture is generated");
        assert_eq!(bytes.len() as u64, entry["byte_len"].as_u64().unwrap());
        assert_eq!(sha256_hex(&bytes), entry["sha256"].as_str().unwrap());
        assert_eq!(entry["file"], set.file_name());
    }
}
