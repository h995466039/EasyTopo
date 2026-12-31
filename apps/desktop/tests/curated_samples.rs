use std::collections::HashSet;
use std::fs;

use desktop::analysis::NetworkSummary;
use desktop::pipeline::load_pipeline;
use desktop::samples::{resolve_sample, resolve_samples_dir, SampleId, SAMPLE_CATALOG};
use topo_core::{validate_bytes, Layer, Limits};

#[test]
fn curated_samples_resolve_validate_and_have_distinct_identities() {
    let samples_dir = resolve_samples_dir().expect("workspace samples directory resolves");
    assert!(samples_dir.join("README.md").is_file());

    let readme = fs::read_to_string(samples_dir.join("README.md")).expect("samples README");
    let mut network_ids = HashSet::new();
    let mut file_names = HashSet::new();

    for definition in SAMPLE_CATALOG {
        let path = resolve_sample(definition.id)
            .unwrap_or_else(|error| panic!("{}: {error}", definition.id.file_name()));
        assert_eq!(path.parent(), Some(samples_dir.as_path()));
        assert!(file_names.insert(definition.id.file_name()));
        assert!(
            readme.contains(definition.id.file_name()),
            "README omits {}",
            definition.id.file_name()
        );

        let bytes = fs::read(&path).expect("sample is readable");
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = std::str::from_utf8(&bytes).expect("sample is UTF-8");
        let lower = text.to_ascii_lowercase();
        assert!(
            !lower.contains("demo"),
            "{} retains demo labeling",
            path.display()
        );
        assert!(!text.contains("示例"), "{} contains 示例", path.display());
        assert!(!text.contains("演示"), "{} contains 演示", path.display());

        let package =
            validate_bytes(&bytes, &Limits::default(), &|| false).unwrap_or_else(|error| {
                panic!("{} failed strict validation: {error:?}", path.display())
            });
        assert!(package
            .diagnostics
            .records
            .iter()
            .all(|record| record.severity != topo_core::Severity::Error));
        assert!(network_ids.insert(package.snapshot.network_id.clone()));

        assert_eq!(package.snapshot.nodes.len(), definition.nodes);
        assert_eq!(package.snapshot.ports.len(), definition.ports);
        assert_eq!(package.snapshot.links.len(), definition.links);
        assert_eq!(
            package
                .snapshot
                .nodes
                .iter()
                .map(|node| &node.id)
                .collect::<HashSet<_>>()
                .len(),
            definition.nodes
        );

        let table_row = readme
            .lines()
            .find(|line| line.contains(&format!("[{}](", definition.id.file_name())))
            .unwrap_or_else(|| panic!("README omits table row for {}", definition.id.file_name()));
        let columns = table_row.split('|').map(str::trim).collect::<Vec<_>>();
        assert!(
            columns.len() >= 5,
            "README table row for {} is malformed",
            definition.id.file_name()
        );
        let documented_bytes = columns[2]
            .strip_suffix(" B")
            .unwrap_or_else(|| panic!("{} size lacks B suffix", definition.id.file_name()))
            .replace(',', "")
            .parse::<usize>()
            .unwrap_or_else(|_| panic!("{} size is not an integer", definition.id.file_name()));
        assert_eq!(
            documented_bytes,
            bytes.len(),
            "README byte size mismatch for {}",
            definition.id.file_name()
        );
        let documented_counts = columns[3]
            .split('/')
            .map(|count| {
                count.trim().parse::<usize>().unwrap_or_else(|_| {
                    panic!(
                        "{} node/port/link count is not an integer",
                        definition.id.file_name()
                    )
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(
            documented_counts,
            [definition.nodes, definition.ports, definition.links],
            "README node/port/link counts mismatch for {}",
            definition.id.file_name()
        );
    }

    assert_eq!(SAMPLE_CATALOG.len(), 6);
    assert_eq!(network_ids.len(), SAMPLE_CATALOG.len());
    assert_eq!(file_names.len(), SAMPLE_CATALOG.len());
}

#[test]
fn composite_scenario_exercises_core_and_access_device_type_forms() {
    let path = resolve_sample(SampleId::CoreAccessComposites).expect("composite sample");
    let bytes = fs::read(&path).expect("composite sample is readable");
    let text = std::str::from_utf8(&bytes).expect("composite sample is UTF-8");
    for device_type in [
        "core_network_router",
        "access_network_switch",
        "access_network_router",
    ] {
        assert!(text.contains(device_type), "missing {device_type}");
    }

    let loaded = load_pipeline(&path).expect("composite sample loads through desktop pipeline");
    let summary = NetworkSummary::from_scene(&loaded.scene);
    let datacom = &summary.datacom;
    let snapshot = loaded.scene.snapshot();

    assert_eq!(snapshot.ports.len(), 52);
    assert_eq!(snapshot.links.len(), 26);
    for node_id in ["ag-04", "as-07", "as-08"] {
        let node = snapshot
            .nodes
            .iter()
            .find(|node| node.id == node_id)
            .unwrap_or_else(|| panic!("missing composite node {node_id}"));
        assert!(
            node.layers.contains(Layer::L3),
            "{node_id} does not carry the L3 layer"
        );
    }
    for link_id in [
        "l3-prod-as07-primary",
        "l3-prod-as07-backup",
        "l3-prod-as08-primary",
    ] {
        let link = snapshot
            .links
            .iter()
            .find(|link| link.id == link_id)
            .unwrap_or_else(|| panic!("missing OSPF uplink {link_id}"));
        assert_eq!(link.layer, Layer::L3);
        let datacom = link
            .extensions
            .get("cn.easytopo.datacom")
            .unwrap_or_else(|| panic!("{link_id} lacks datacom extension"));
        assert_eq!(datacom["kind"], "ospf");
        assert_eq!(datacom["protocol"], "OSPF");
        assert_eq!(datacom["plane"], "underlay");
    }

    assert_eq!(datacom.solution.as_deref(), Some("campus"));
    assert_eq!(datacom.topology.as_deref(), Some("hierarchical"));
    assert_eq!(datacom.domain.as_deref(), Some("campus"));
    assert_eq!(
        datacom.device_type("router").expect("router bucket").count,
        4
    );
    assert_eq!(
        datacom.device_type("switch").expect("switch bucket").count,
        6
    );
    assert_eq!(
        datacom
            .device_type("s_switch")
            .expect("s_switch bucket")
            .count,
        4
    );
    assert_eq!(
        datacom
            .domains
            .iter()
            .find(|bucket| bucket.key == "core_network")
            .expect("core network domain")
            .count,
        2
    );
    assert_eq!(
        datacom
            .domains
            .iter()
            .find(|bucket| bucket.key == "access_network")
            .expect("access network domain")
            .count,
        8
    );
    assert_eq!(datacom.issue_count, 0);
}

#[test]
fn curated_scenarios_cover_all_required_device_type_families() {
    let mut device_types = HashSet::new();

    for definition in SAMPLE_CATALOG {
        let path = resolve_sample(definition.id).expect("curated sample");
        let loaded = load_pipeline(&path).expect("curated sample loads");
        let summary = NetworkSummary::from_scene(&loaded.scene);
        device_types.extend(
            summary
                .datacom
                .device_types
                .into_iter()
                .map(|bucket| bucket.key),
        );
    }

    for family in ["router", "ar", "s_switch", "ce_switch", "firewall", "wlan"] {
        assert!(
            device_types.contains(family),
            "curated catalog does not cover device type {family}"
        );
    }

    let branch_path = resolve_sample(SampleId::BranchSecurity).expect("branch sample");
    let branch = load_pipeline(&branch_path).expect("branch sample loads");
    let branch = NetworkSummary::from_scene(&branch.scene);
    assert_eq!(branch.datacom.device_type("wlan").unwrap().count, 1);
    assert_eq!(branch.datacom.role("ac").unwrap().count, 1);
}

#[test]
fn distribution_scripts_and_workflow_require_the_complete_sample_bundle() {
    let repository = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packaging_files = [
        repository.join("scripts/package-windows.ps1"),
        repository.join("scripts/package-macos.sh"),
        repository.join(".github/workflows/build-windows-desktop.yml"),
    ];

    for path in packaging_files {
        let text =
            fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for required in ["samples", "README.md"].into_iter().chain(
            SAMPLE_CATALOG
                .iter()
                .map(|definition| definition.id.file_name()),
        ) {
            assert!(
                text.contains(required),
                "{} does not reference {required}",
                path.display()
            );
        }
    }

    let workflow =
        fs::read_to_string(repository.join(".github/workflows/build-windows-desktop.yml"))
            .expect("Windows workflow");
    for required in [
        "target/package/EasyTopo-Windows-x64/",
        "EasyTopo-Windows-x64-archive",
        "target/package/EasyTopo-*-windows-x64.zip",
        "target/package/EasyTopo-*-windows-x64.sha256",
    ] {
        assert!(
            workflow.contains(required),
            "Windows workflow does not reference {required}"
        );
    }
}
