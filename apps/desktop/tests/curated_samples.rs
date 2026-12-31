use std::collections::{HashMap, HashSet};
use std::fs;

use desktop::analysis::NetworkSummary;
use desktop::pipeline::load_pipeline;
use desktop::samples::{
    resolve_sample, resolve_samples_dir, SampleCategory, SampleId, SAMPLE_CATALOG,
};
use topo_core::{
    datacom::{canonical_solution, canonical_topology},
    validate_bytes, Layer, Limits,
};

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
        assert!(file_names.insert(definition.id.file_name().to_owned()));
        assert!(
            readme.contains(definition.id.file_name()),
            "README omits {}",
            definition.id.file_name()
        );
        assert_eq!(
            canonical_solution(definition.solution),
            Some(definition.solution),
            "{} has a non-canonical solution code",
            definition.id.file_name()
        );
        assert_eq!(
            canonical_topology(definition.topology),
            Some(definition.topology),
            "{} has a non-canonical topology code",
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
        assert_eq!(
            package.datacom.issue_count,
            0,
            "{} has semantic datacom issues",
            path.display()
        );
        assert_eq!(
            package.datacom.solution.as_deref(),
            Some(definition.solution),
            "{} solution metadata mismatch",
            path.display()
        );
        assert_eq!(
            package.datacom.topology.as_deref(),
            Some(definition.topology),
            "{} topology metadata mismatch",
            path.display()
        );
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
        let referenced_ports = package
            .snapshot
            .links
            .iter()
            .flat_map(|link| [link.source_port.as_str(), link.target_port.as_str()])
            .collect::<HashSet<_>>();
        for port in package.snapshot.ports.iter() {
            assert!(
                referenced_ports.contains(port.id.as_str()),
                "{} has unreferenced port {}",
                path.display(),
                port.id
            );
        }
        let port_nodes = package
            .snapshot
            .ports
            .iter()
            .map(|port| (port.id.as_str(), port.node_id.as_str()))
            .collect::<HashMap<_, _>>();
        let linked_nodes = referenced_ports
            .iter()
            .filter_map(|port_id| port_nodes.get(port_id).copied())
            .collect::<HashSet<_>>();
        for node in package.snapshot.nodes.iter() {
            assert!(
                linked_nodes.contains(node.id.as_str()),
                "{} has isolated node {}",
                path.display(),
                node.id
            );
        }

        let table_row = readme
            .lines()
            .find(|line| line.contains(&format!("[{}](", definition.id.file_name())))
            .unwrap_or_else(|| panic!("README omits table row for {}", definition.id.file_name()));
        let columns = table_row.split('|').map(str::trim).collect::<Vec<_>>();
        assert!(
            columns.len() == 9,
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
        assert_eq!(
            columns[4],
            definition.category.label(),
            "README category mismatch for {}",
            definition.id.file_name()
        );
        assert_eq!(
            columns[5],
            definition.scale.label(),
            "README scale mismatch for {}",
            definition.id.file_name()
        );
        assert_eq!(
            columns[6],
            format!(
                "{} / {}",
                definition.solution_label, definition.topology_label
            ),
            "README solution/topology mismatch for {}",
            definition.id.file_name()
        );
        assert!(
            !columns[7].is_empty(),
            "README omits walkthrough guidance for {}",
            definition.id.file_name()
        );
    }

    let discovered_samples = fs::read_dir(&samples_dir)
        .expect("samples directory is readable")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".topo.json"))
        .collect::<HashSet<_>>();

    assert_eq!(SAMPLE_CATALOG.len(), 21);
    assert_eq!(network_ids.len(), SAMPLE_CATALOG.len());
    assert_eq!(file_names.len(), SAMPLE_CATALOG.len());
    assert_eq!(discovered_samples, file_names);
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
fn minimal_and_scale_packages_have_expected_counts_and_metadata() {
    let minimal_path = resolve_sample(SampleId::MinimalCampus).expect("minimal sample");
    let minimal = validate_bytes(
        &fs::read(&minimal_path).expect("minimal sample is readable"),
        &Limits::default(),
        &|| false,
    )
    .expect("minimal sample validates");
    assert_eq!(minimal.snapshot.nodes.len(), 3);
    assert_eq!(minimal.snapshot.ports.len(), 4);
    assert_eq!(minimal.snapshot.links.len(), 2);

    for (sample, nodes, ports, links, groups, source, scale_tier) in [
        (
            SampleId::Campus3000,
            3000,
            18000,
            9000,
            180,
            "fixtures/bench/D3.topo.json",
            "large",
        ),
        (
            SampleId::Campus10000,
            10000,
            60000,
            30000,
            600,
            "fixtures/bench/D10.topo.json",
            "stress",
        ),
    ] {
        let path = resolve_sample(sample).expect("scale sample");
        let bytes = fs::read(&path).expect("scale sample is readable");
        let package = validate_bytes(&bytes, &Limits::default(), &|| false)
            .unwrap_or_else(|error| panic!("{} failed validation: {error:?}", path.display()));
        assert_eq!(package.snapshot.nodes.len(), nodes);
        assert_eq!(package.snapshot.ports.len(), ports);
        assert_eq!(package.snapshot.links.len(), links);
        assert_eq!(package.snapshot.groups.len(), groups);
        assert_eq!(package.datacom.solution.as_deref(), Some("campus"));
        assert_eq!(package.datacom.topology.as_deref(), Some("hierarchical"));

        let scale = package
            .snapshot
            .extensions
            .get("cn.easytopo.scale")
            .expect("scale metadata");
        assert_eq!(scale["source"], source);
        assert_eq!(scale["scale_tier"], scale_tier);
        assert_eq!(scale["nodes"].as_u64(), Some(nodes as u64));
        assert_eq!(scale["ports"].as_u64(), Some(ports as u64));
        assert_eq!(scale["links"].as_u64(), Some(links as u64));
    }
}

#[test]
fn curated_scenarios_cover_required_solutions_topologies_devices_protocols_and_roles() {
    let mut solutions = HashSet::new();
    let mut topologies = HashSet::new();
    let mut device_types = HashSet::<String>::new();
    let mut roles = HashSet::<String>::new();
    let mut link_kinds = HashSet::<String>::new();
    let mut protocols = HashSet::<String>::new();

    for definition in SAMPLE_CATALOG
        .iter()
        .filter(|definition| definition.category != SampleCategory::ScalePerformance)
    {
        let path = resolve_sample(definition.id).expect("curated sample");
        let package = validate_bytes(
            &fs::read(&path).expect("curated sample is readable"),
            &Limits::default(),
            &|| false,
        )
        .unwrap_or_else(|error| panic!("{} failed validation: {error:?}", path.display()));
        assert_eq!(
            package.datacom.solution.as_deref(),
            Some(definition.solution)
        );
        assert_eq!(
            package.datacom.topology.as_deref(),
            Some(definition.topology)
        );
        solutions.insert(definition.solution);
        topologies.insert(definition.topology);

        for index in 0..package.snapshot.nodes.len() {
            if let Some(facts) = package.datacom.node(index as u32) {
                if let Some(device_type) = facts.device_type.as_deref() {
                    device_types.insert(device_type.to_owned());
                }
                roles.extend(facts.all_roles().map(str::to_owned));
            }
        }
        for index in 0..package.snapshot.links.len() {
            if let Some(facts) = package.datacom.link(index as u32) {
                if let Some(kind) = facts.kind.as_deref() {
                    link_kinds.insert(kind.to_owned());
                }
                if let Some(protocol) = facts.protocol.as_deref() {
                    protocols.insert(protocol.to_owned());
                }
            }
        }
    }

    for solution in [
        "campus",
        "campus_fabric",
        "data_center",
        "evpn_vxlan",
        "sd_wan",
        "mpls_l3vpn",
        "ip_bearer",
        "wan",
        "branch",
        "security_edge",
        "wlan",
        "metro",
    ] {
        assert!(
            solutions.contains(solution),
            "curated catalog does not cover solution {solution}"
        );
    }
    for topology in [
        "hierarchical",
        "collapsed_core",
        "spine_leaf",
        "clos",
        "hub_spoke",
        "dual_hub",
        "dual_homing",
        "ring",
        "chain",
        "mesh",
        "partial_mesh",
        "mixed",
    ] {
        assert!(
            topologies.contains(topology),
            "curated catalog does not cover topology {topology}"
        );
    }
    for family in [
        "router",
        "ar",
        "s_switch",
        "switch",
        "ce_switch",
        "firewall",
        "wlan",
        "ac",
        "ap",
        "server",
        "cloud",
    ] {
        assert!(
            device_types.contains(family),
            "curated catalog does not cover device type {family}"
        );
    }
    for role in [
        "core",
        "aggregation",
        "access",
        "edge",
        "gateway",
        "firewall",
        "hub",
        "spoke",
        "p",
        "pe",
        "ce",
        "rr",
        "asbr",
        "ac",
        "ap",
        "server",
        "spine",
        "leaf",
        "border_leaf",
        "collapsed_core",
        "vtep",
        "service_leaf",
        "branch",
        "cpe",
    ] {
        assert!(
            roles.contains(role),
            "curated catalog does not cover role {role}"
        );
    }
    for kind in ["vxlan", "ipsec", "mpls_lsp", "wireless", "peer_link"] {
        assert!(
            link_kinds.contains(kind),
            "curated catalog does not cover link kind {kind}"
        );
    }
    for protocol in [
        "ospf", "isis", "bgp", "evpn", "mpls", "ldp", "rsvp_te", "bfd", "ipsec", "hrp", "capwap",
        "vlan",
    ] {
        assert!(
            protocols.contains(protocol),
            "curated catalog does not cover protocol {protocol}"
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
