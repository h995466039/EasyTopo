use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use topo_core::{
    validate_bytes, validate_file, AdjacencyDirection, DiagnosticCode, Direction, Layer, Limits,
    Severity, Status, Tier, DETAIL_RECORD_LIMIT, MAX_JSON_DEPTH,
};

fn workspace_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn read_fixture(relative: &str) -> Vec<u8> {
    fs::read(workspace_path(relative)).expect("fixture must exist")
}

fn never_cancel() -> impl Fn() -> bool + Sync {
    || false
}

#[test]
fn campus_sample_normalizes_and_indexes_exactly() {
    let bytes = read_fixture("fixtures/sample/campus.topo.json");
    let cancel = never_cancel();
    let package = validate_bytes(&bytes, &Limits::default(), &cancel).expect("sample is valid");

    assert_eq!(package.snapshot.network_id, "campus-north");
    assert_eq!(package.snapshot.name, "北区园区网");
    assert_eq!(package.snapshot.groups.len(), 2);
    assert_eq!(package.snapshot.nodes.len(), 3);
    assert_eq!(package.snapshot.ports.len(), 8);
    assert_eq!(package.snapshot.links.len(), 4);
    assert!(package.diagnostics.is_empty());

    assert_eq!(package.snapshot.nodes[0].position.unwrap().x, 0.0);
    assert_eq!(package.snapshot.nodes[0].position.unwrap().y, 0.0);
    assert_eq!(package.snapshot.nodes[1].position.unwrap().x, 0.0);
    assert_eq!(package.snapshot.nodes[1].position.unwrap().y, 180.0);
    assert!(package.snapshot.nodes[2].position.is_none());
    assert_eq!(package.snapshot.nodes[2].tier, Tier::Access);
    assert!(package.snapshot.nodes[2].layers.contains(Layer::Physical));
    assert!(!package.snapshot.nodes[2].layers.contains(Layer::L3));

    let vendor = package.snapshot.nodes[0]
        .extensions
        .get("com.example.vendor")
        .expect("vendor extension preserved");
    assert_eq!(vendor["model"], "R8");
    assert_eq!(
        package.snapshot.links[3].supports,
        vec!["phy-1".to_owned(), "phy-2".to_owned()]
    );

    let index = &package.index;
    assert_eq!(index.node_index("pe-01"), Some(0));
    assert_eq!(index.node_index("ag-01"), Some(1));
    assert_eq!(index.node_index("as-07"), Some(2));
    assert_eq!(index.port_index("pe-01:v100"), Some(2));
    assert_eq!(index.link_index("vpn-100"), Some(3));
    assert_eq!(index.group_index("room-a"), Some(1));
    assert_eq!(index.ports_for_node(0).len(), 3);
    assert_eq!(index.ports_for_node(1).len(), 4);
    assert_eq!(index.ports_for_node(2).len(), 1);
    assert_eq!(index.links_for_port(0), &[0]);
    assert_eq!(index.links_for_layer(Layer::Physical), &[0, 1, 2]);
    assert_eq!(index.links_for_layer(Layer::L3), &[3]);
    assert_eq!(index.supports_of(3), &[0, 1]);
    assert_eq!(index.supported_by(0), &[3]);
    assert!(index.supported_by(2).is_empty());

    let vpn_edge = index.link_edges[3];
    assert_eq!(vpn_edge.source_node, 0);
    assert_eq!(vpn_edge.target_node, 1);
    assert_eq!(vpn_edge.source_port, 2);
    assert_eq!(vpn_edge.target_port, 5);
    assert_eq!(vpn_edge.layer, Layer::L3);
    assert_eq!(vpn_edge.direction, Direction::Forward);

    let pe_adjacency = index.adjacency_for_node(0);
    assert_eq!(pe_adjacency.len(), 3);
    assert!(pe_adjacency.iter().all(|entry| entry.neighbor == 1));
    assert_eq!(pe_adjacency[0].direction, AdjacencyDirection::Both);
    assert_eq!(pe_adjacency[2].direction, AdjacencyDirection::Forward);
    let ag_adjacency = index.adjacency_for_node(1);
    assert!(ag_adjacency
        .iter()
        .any(|entry| { entry.link == 3 && entry.direction == AdjacencyDirection::Reverse }));
    assert_eq!(index.node_layers.count(Layer::Physical), 3);
    assert_eq!(index.node_layers.count(Layer::L3), 2);
    assert!(!index.node_layers.contains(Layer::L2, 0));
}

#[test]
fn zero_node_package_and_defaults_are_valid() {
    let json = r#"{
        "schema_version": "1.0",
        "network_id": "empty",
        "name": "Empty network",
        "nodes": [],
        "ports": [],
        "links": []
    }"#;
    let cancel = never_cancel();
    let package = validate_bytes(json.as_bytes(), &Limits::default(), &cancel).unwrap();
    assert!(package.snapshot.groups.is_empty());
    assert!(package.snapshot.nodes.is_empty());
    assert!(package.snapshot.ports.is_empty());
    assert!(package.snapshot.links.is_empty());
    assert!(package.snapshot.extensions.is_empty());
    assert!(package.index.nodes_by_id.is_empty());
    assert!(package.diagnostics.is_empty());

    let with_defaults = r#"{
        "schema_version": "1.0",
        "network_id": "defaults",
        "name": "Defaults",
        "nodes": [
            {"id": "n1", "name": "Node 1", "layers": ["physical"]}
        ],
        "ports": [
            {"id": "p1", "node_id": "n1", "name": "P1"}
        ],
        "links": []
    }"#;
    let package = validate_bytes(with_defaults.as_bytes(), &Limits::default(), &cancel).unwrap();
    assert_eq!(package.snapshot.nodes[0].tier, Tier::Unknown);
    assert_eq!(package.snapshot.nodes[0].status, Status::Unknown);
    assert!(package.snapshot.nodes[0].group_id.is_none());
    assert_eq!(package.snapshot.ports[0].status, Status::Unknown);
    assert_eq!(package.diagnostics.counts_by_code["W_ISOLATED"], 1);

    let link_default = r#"{
        "schema_version": "1.0",
        "network_id": "link-defaults",
        "name": "Link defaults",
        "nodes": [
            {"id": "a", "name": "A", "layers": ["physical"]},
            {"id": "b", "name": "B", "layers": ["physical"]}
        ],
        "ports": [
            {"id": "pa", "node_id": "a", "name": "PA"},
            {"id": "pb", "node_id": "b", "name": "PB"}
        ],
        "links": [
            {"id": "l1", "layer": "physical", "source_port": "pa", "target_port": "pb", "direction": "both"}
        ]
    }"#;
    let package = validate_bytes(link_default.as_bytes(), &Limits::default(), &cancel).unwrap();
    assert_eq!(package.snapshot.links[0].name, "l1");
    assert!(package.snapshot.links[0].supports.is_empty());
    assert_eq!(package.snapshot.links[0].status, Status::Unknown);
}

#[test]
fn invalid_fixture_manifest_codes_and_locations_match() {
    let manifest_bytes = read_fixture("fixtures/invalid/manifest.json");
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes).unwrap();
    let cases = manifest["cases"].as_array().unwrap();
    assert!(cases.len() >= 10);

    let cancel = never_cancel();
    for case in cases {
        let file = case["file"].as_str().unwrap();
        let bytes = read_fixture(&format!("fixtures/invalid/{file}"));
        let diagnostics = validate_bytes(&bytes, &Limits::default(), &cancel).unwrap_err();
        assert!(diagnostics.has_errors(), "{file} must fail");
        for expected in case["expected_codes"].as_array().unwrap() {
            let code = expected.as_str().unwrap();
            assert!(
                diagnostics.counts_by_code.contains_key(code),
                "{file}: expected {code}, got {:?}",
                diagnostics.counts_by_code
            );
        }
        if let Some(pointer) = case.get("pointer") {
            let pointer = pointer.as_str().unwrap();
            assert!(
                diagnostics
                    .records
                    .iter()
                    .any(|record| record.pointer.as_deref() == Some(pointer)),
                "{file}: expected pointer {pointer:?}, got {:#?}",
                diagnostics.records
            );
        }
        if let Some(entry) = case.get("entry") {
            let entry = entry.as_str().unwrap();
            assert!(
                diagnostics
                    .records
                    .iter()
                    .any(|record| record.entry.as_deref() == Some(entry)),
                "{file}: expected entry {entry:?}, got {:#?}",
                diagnostics.records
            );
        }
    }
}

#[test]
fn strict_decoder_rejects_bom_utf8_multiple_roots_duplicate_keys_and_overflow() {
    let cancel = never_cancel();
    let limits = Limits::default();

    let bom = [0xef, 0xbb, 0xbf, b'{', b'}'];
    let diagnostics = validate_bytes(&bom, &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_JSON"], 1);
    assert_eq!(diagnostics.records[0].line, Some(1));
    assert_eq!(diagnostics.records[0].column, Some(1));

    let utf8 = b"{\"name\":\"bad\xff\"}";
    let diagnostics = validate_bytes(utf8, &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_JSON"], 1);
    assert_eq!(diagnostics.records[0].line, Some(1));
    assert_eq!(diagnostics.records[0].column, Some(13));

    let multiple = br#"{"schema_version":"1.0"} {"schema_version":"1.0"}"#;
    let diagnostics = validate_bytes(multiple, &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_JSON"], 1);

    let duplicate_escaped = br#"{"schema_version":"1.0","network_id":"x","network\u005fid":"y"}"#;
    let diagnostics = validate_bytes(duplicate_escaped, &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_DUP"], 1);
    assert_eq!(
        diagnostics.records[0].pointer.as_deref(),
        Some("/network_id")
    );

    let overflow = br#"{"schema_version":"1.0","network_id":"x","name":"x","nodes":[],"ports":[],"links":[],"extensions":{"com.example.n":{"v":1e400}}}"#;
    let diagnostics = validate_bytes(overflow, &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_JSON"], 1);
    assert!(diagnostics.records[0].message.contains("finite f64"));

    let nan = br#"{"schema_version":"1.0","extensions":{"com.example.n":{"v":NaN}}}"#;
    let diagnostics = validate_bytes(nan, &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_JSON"], 1);
}

#[test]
fn nesting_depth_limit_counts_root_as_one() {
    let cancel = never_cancel();
    let limits = Limits::default();

    let valid = package_with_deep_extension(MAX_JSON_DEPTH - 3);
    let package = validate_bytes(valid.as_bytes(), &limits, &cancel)
        .expect("depth 64 including the scalar value is valid");
    assert_eq!(package.snapshot.nodes.len(), 0);

    let too_deep = package_with_deep_extension(MAX_JSON_DEPTH - 2);
    let diagnostics = validate_bytes(too_deep.as_bytes(), &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_LIMIT"], 1);
    assert!(diagnostics.records[0]
        .message
        .contains(&MAX_JSON_DEPTH.to_string()));
}

fn package_with_deep_extension(nested_objects: usize) -> String {
    let mut deep = String::from("0");
    for _ in 0..nested_objects {
        deep = format!("{{\"a\":{deep}}}");
    }
    format!(
        "{{\"schema_version\":\"1.0\",\"network_id\":\"depth\",\"name\":\"Depth\",\"nodes\":[],\"ports\":[],\"links\":[],\"extensions\":{{\"com.example.deep\":{deep}}}}}"
    )
}

#[test]
fn names_groups_layers_and_references_report_expected_codes() {
    let cancel = never_cancel();
    let limits = Limits::default();

    let whitespace_name = r#"{
        "schema_version":"1.0","network_id":"x","name":"   ",
        "nodes":[],"ports":[],"links":[]
    }"#;
    let diagnostics = validate_bytes(whitespace_name.as_bytes(), &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_SCHEMA"], 1);
    assert_eq!(diagnostics.records[0].pointer.as_deref(), Some("/name"));

    let control_name = r#"{
        "schema_version":"1.0","network_id":"x","name":"Good",
        "nodes":[{"id":"n1","name":"bad\nname","layers":["physical"]}],
        "ports":[],"links":[]
    }"#;
    let diagnostics = validate_bytes(control_name.as_bytes(), &limits, &cancel).unwrap_err();
    assert!(diagnostics.records.iter().any(|record| {
        record.pointer.as_deref() == Some("/nodes/0/name") && record.message.contains("control")
    }));

    let missing_group = r#"{
        "schema_version":"1.0","network_id":"x","name":"Good",
        "groups":[{"id":"g1","name":"G1","parent_id":"missing"}],
        "nodes":[],"ports":[],"links":[]
    }"#;
    let diagnostics = validate_bytes(missing_group.as_bytes(), &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_REF"], 1);
    assert_eq!(
        diagnostics.records[0].pointer.as_deref(),
        Some("/groups/0/parent_id")
    );

    let missing_node_group = r#"{
        "schema_version":"1.0","network_id":"x","name":"Good",
        "nodes":[{"id":"n1","name":"N1","layers":["physical"],"group_id":"missing"}],
        "ports":[],"links":[]
    }"#;
    let diagnostics = validate_bytes(missing_node_group.as_bytes(), &limits, &cancel).unwrap_err();
    assert!(diagnostics.records.iter().any(|record| {
        record.code == DiagnosticCode::Reference
            && record.pointer.as_deref() == Some("/nodes/0/group_id")
    }));

    let endpoint_layer = r#"{
        "schema_version":"1.0","network_id":"x","name":"Good",
        "nodes":[
            {"id":"n1","name":"N1","layers":["l3"]},
            {"id":"n2","name":"N2","layers":["l3"]}
        ],
        "ports":[
            {"id":"p1","node_id":"n1","name":"P1"},
            {"id":"p2","node_id":"n2","name":"P2"}
        ],
        "links":[
            {"id":"l1","layer":"physical","source_port":"p1","target_port":"p2","direction":"both"}
        ]
    }"#;
    let diagnostics = validate_bytes(endpoint_layer.as_bytes(), &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_LAYER"], 2);
    assert!(diagnostics
        .records
        .iter()
        .any(|record| { record.pointer.as_deref() == Some("/links/0/source_port") }));
}

#[test]
fn group_depth_overflow_is_reported_as_group_error() {
    let cancel = never_cancel();
    let limits = Limits::default();

    let thirty_two = synthetic_group_chain(32);
    validate_bytes(thirty_two.as_bytes(), &limits, &cancel).expect("depth 32 is valid");

    let thirty_three = synthetic_group_chain(33);
    let diagnostics = validate_bytes(thirty_three.as_bytes(), &limits, &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_GROUP"], 1);
    assert_eq!(
        diagnostics.records[0].pointer.as_deref(),
        Some("/groups/32/parent_id")
    );
    assert_eq!(
        diagnostics.records[0].entry.as_deref(),
        Some("depth=33,limit=32")
    );
}

fn synthetic_group_chain(length: usize) -> String {
    let mut groups = Vec::with_capacity(length);
    for index in 0..length {
        if index == 0 {
            groups.push(format!(
                "{{\"id\":\"g{index:02}\",\"name\":\"Group {index}\"}}"
            ));
        } else {
            groups.push(format!(
                "{{\"id\":\"g{index:02}\",\"name\":\"Group {index}\",\"parent_id\":\"g{:02}\"}}",
                index - 1
            ));
        }
    }
    format!(
        "{{\"schema_version\":\"1.0\",\"network_id\":\"chain\",\"name\":\"Chain\",\"groups\":[{}],\"nodes\":[],\"ports\":[],\"links\":[]}}",
        groups.join(",")
    )
}

#[test]
fn loops_isolated_nodes_and_coincident_positions_warn_without_errors() {
    let json = r#"{
        "schema_version":"1.0","network_id":"warnings","name":"Warnings",
        "nodes":[
            {"id":"n1","name":"N1","layers":["physical"],"position":{"x":0,"y":0}},
            {"id":"n2","name":"N2","layers":["physical"],"position":{"x":0,"y":0}},
            {"id":"n3","name":"N3","layers":["physical"]}
        ],
        "ports":[
            {"id":"p1","node_id":"n1","name":"P1"},
            {"id":"p2","node_id":"n2","name":"P2"},
            {"id":"p3","node_id":"n1","name":"P3"}
        ],
        "links":[
            {"id":"l1","layer":"physical","source_port":"p1","target_port":"p2","direction":"both"},
            {"id":"l2","layer":"physical","source_port":"p1","target_port":"p3","direction":"both"}
        ]
    }"#;
    let cancel = never_cancel();
    let package = validate_bytes(json.as_bytes(), &Limits::default(), &cancel).unwrap();
    assert_eq!(package.diagnostics.error_count, 0);
    assert_eq!(package.diagnostics.warning_count, 3);
    assert_eq!(package.diagnostics.counts_by_code["W_LOOP"], 1);
    assert_eq!(package.diagnostics.counts_by_code["W_ISOLATED"], 1);
    assert_eq!(package.diagnostics.counts_by_code["W_COINCIDENT"], 1);
    assert!(package
        .diagnostics
        .records
        .iter()
        .filter(|record| record.code == DiagnosticCode::Coincident)
        .all(|record| record.severity == Severity::Warning));
}

#[test]
fn limits_are_enforced_before_commit() {
    let sample = read_fixture("fixtures/sample/campus.topo.json");
    let cancel = never_cancel();

    let diagnostics = validate_bytes(&sample, &Limits::new(16, 2_000_000), &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_LIMIT"], 1);
    assert!(diagnostics.records[0].message.contains("bytes"));

    let diagnostics = validate_bytes(&sample, &Limits::new(1_000_000, 5), &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_LIMIT"], 1);
    assert!(diagnostics.records[0].message.contains("entity"));
    assert_eq!(diagnostics.records[0].pointer.as_deref(), Some("/ports/0"));
}

#[test]
fn cancellation_is_structured_and_reported_for_file_operations() {
    let sample = read_fixture("fixtures/sample/campus.topo.json");
    let always = || true;
    let diagnostics = validate_bytes(&sample, &Limits::default(), &always).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_CANCEL"], 1);
    assert!(diagnostics.records[0].message.contains("cancelled"));
    assert!(diagnostics.records[0]
        .entry
        .as_deref()
        .unwrap()
        .contains("retry"));

    let calls = AtomicUsize::new(0);
    let cancel_after_parse = || calls.fetch_add(1, Ordering::SeqCst) >= 2;
    let diagnostics = validate_bytes(&sample, &Limits::default(), &cancel_after_parse).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_CANCEL"], 1);
    assert!(diagnostics.records[0]
        .entry
        .as_deref()
        .unwrap()
        .contains("stage=validation"));

    let never = never_cancel();
    let missing = workspace_path("fixtures/invalid/does-not-exist.topo.json");
    let diagnostics = validate_file(&missing, &Limits::default(), &never).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_IO"], 1);
    assert!(diagnostics.records[0].message.contains("failed to read"));

    let sample_path = workspace_path("fixtures/sample/campus.topo.json");
    let package =
        validate_file(&sample_path, &Limits::default(), &never).expect("sample file reads");
    assert_eq!(package.snapshot.nodes.len(), 3);
}

#[test]
fn cancellation_is_polled_during_large_whitespace_and_long_numbers() {
    let limits = Limits::default();

    let mut whitespace = vec![b' '; 8 * 1_024];
    whitespace.extend_from_slice(
        br#"{"schema_version":"1.0","network_id":"ws","name":"WS","nodes":[],"ports":[],"links":[]}"#,
    );
    let whitespace_calls = AtomicUsize::new(0);
    let cancel_whitespace = || whitespace_calls.fetch_add(1, Ordering::SeqCst) >= 1;
    let diagnostics =
        validate_bytes(&whitespace, &limits, &cancel_whitespace).expect_err("cancel must stop");
    assert_eq!(diagnostics.counts_by_code["E_CANCEL"], 1);
    assert!(diagnostics.records[0]
        .entry
        .as_deref()
        .unwrap()
        .contains("stage=json"));

    let long_overflow = long_number_package(&"9".repeat(8 * 1_024));
    let number_calls = AtomicUsize::new(0);
    let cancel_number = || number_calls.fetch_add(1, Ordering::SeqCst) >= 1;
    let diagnostics = validate_bytes(long_overflow.as_bytes(), &limits, &cancel_number)
        .expect_err("cancel must stop during number scanning");
    assert_eq!(diagnostics.counts_by_code["E_CANCEL"], 1);
    assert!(diagnostics.records[0]
        .entry
        .as_deref()
        .unwrap()
        .contains("stage=json"));

    let never = never_cancel();
    let diagnostics = validate_bytes(long_overflow.as_bytes(), &limits, &never)
        .expect_err("an overflowing long number must still fail");
    assert_eq!(diagnostics.counts_by_code["E_JSON"], 1);
    assert!(diagnostics.records[0].message.contains("finite f64"));

    let long_finite = format!("1{}e-5000", "0".repeat(5_000));
    let long_finite_package = long_number_package(&long_finite);
    let conversion_calls = AtomicUsize::new(0);
    let cancel_conversion = || conversion_calls.fetch_add(1, Ordering::SeqCst) >= 2;
    let diagnostics = validate_bytes(long_finite_package.as_bytes(), &limits, &cancel_conversion)
        .expect_err("cancel must stop during bounded f64 conversion");
    assert_eq!(diagnostics.counts_by_code["E_CANCEL"], 1);
    assert!(diagnostics.records[0]
        .entry
        .as_deref()
        .unwrap()
        .contains("stage=json"));

    let package = validate_bytes(long_finite_package.as_bytes(), &limits, &never)
        .expect("a long but finite number remains valid");
    assert_eq!(
        package.snapshot.extensions["com.example.long"]["v"].as_f64(),
        Some(1.0)
    );
}

fn long_number_package(number: &str) -> String {
    format!(
        "{{\"schema_version\":\"1.0\",\"network_id\":\"long-number\",\"name\":\"Long number\",\"nodes\":[],\"ports\":[],\"links\":[],\"extensions\":{{\"com.example.long\":{{\"v\":{number}}}}}}}"
    )
}

#[test]
fn cancellation_is_polled_during_escape_dense_strings() {
    let limits = Limits::default();
    let cases = [
        ("unicode", "\\u0041".repeat(20_000)),
        ("surrogate", "\\uD83D\\uDE00".repeat(10_000)),
        ("simple", "\\n".repeat(60_000)),
    ];

    for (label, payload) in cases {
        assert_eq!(payload.len(), 120_000, "{label}");
        let json = format!(
            "{{\"schema_version\":\"1.0\",\"network_id\":\"escape-cancel\",\"name\":\"{payload}\",\"nodes\":[],\"ports\":[],\"links\":[]}}"
        );
        let calls = AtomicUsize::new(0);
        let cancel = || calls.fetch_add(1, Ordering::SeqCst) >= 1;
        let diagnostics = validate_bytes(json.as_bytes(), &limits, &cancel)
            .expect_err("cancellation must stop escape-dense parsing");

        assert_eq!(diagnostics.counts_by_code["E_CANCEL"], 1, "{label}");
        assert_eq!(diagnostics.total_count, 1, "{label}");
        assert_eq!(diagnostics.error_count, 1, "{label}");
        assert_eq!(diagnostics.omitted_count, 0, "{label}");
        assert_eq!(diagnostics.records.len(), 1, "{label}");
        let record = &diagnostics.records[0];
        assert_eq!(record.code, DiagnosticCode::Cancel, "{label}");
        assert_eq!(record.pointer.as_deref(), Some("/name"), "{label}");
        assert_eq!(record.entry.as_deref(), Some("stage=json"), "{label}");
        assert_eq!(record.line, Some(1), "{label}");
        assert!(record.column.is_some(), "{label}");
        assert!(record.message.len() < 256, "{label}");
        assert!(diagnostics
            .error_summary
            .as_ref()
            .is_some_and(|summary| summary.len() < 512));
        assert_eq!(calls.load(Ordering::SeqCst), 2, "{label}");
    }
}

#[test]
fn legal_escapes_and_surrogate_pairs_keep_decoded_values_and_error_locations() {
    let json = r#"{"schema_version":"1.0","network_id":"escape-valid","name":"Escape valid","nodes":[],"ports":[],"links":[],"extensions":{"com.example.escapes":{"value":"\u0041\u00e9\uD83D\uDE00\n\t\\\""}}}"#;
    let cancel = never_cancel();
    let package = validate_bytes(json.as_bytes(), &Limits::default(), &cancel)
        .expect("valid escapes and surrogate pair must decode");
    assert_eq!(
        package.snapshot.extensions["com.example.escapes"]["value"]
            .as_str()
            .unwrap(),
        "A\u{00e9}\u{1f600}\n\t\\\""
    );

    let invalid = r#"{"schema_version":"1.0","network_id":"x","name":"bad\q","nodes":[],"ports":[],"links":[]}"#;
    let diagnostics = validate_bytes(invalid.as_bytes(), &Limits::default(), &cancel).unwrap_err();
    assert_eq!(diagnostics.counts_by_code["E_JSON"], 1);
    let record = &diagnostics.records[0];
    assert_eq!(record.code, DiagnosticCode::Json);
    assert_eq!(record.pointer.as_deref(), Some("/name"));
    assert_eq!(record.line, Some(1));
    assert_eq!(record.column, Some(55));
    assert!(record.message.contains("invalid escape"));
}

#[test]
fn detailed_diagnostics_are_capped_while_totals_and_error_summary_remain_exact() {
    let mut nodes = Vec::with_capacity(1_001);
    for index in 0..1_001 {
        nodes.push(format!(
            "{{\"id\":\"n{index:05}\",\"name\":\"Node {index}\",\"layers\":[\"physical\"]}}"
        ));
    }
    let json = format!(
        "{{\"schema_version\":\"1.0\",\"network_id\":\"cap\",\"name\":\"Cap\",\"nodes\":[{}],\"ports\":[],\"links\":[{{\"id\":\"bad\",\"layer\":\"physical\",\"source_port\":\"missing-a\",\"target_port\":\"missing-b\",\"direction\":\"both\"}}]}}",
        nodes.join(",")
    );
    let cancel = never_cancel();
    let diagnostics = validate_bytes(json.as_bytes(), &Limits::default(), &cancel).unwrap_err();
    assert_eq!(diagnostics.records.len(), DETAIL_RECORD_LIMIT);
    assert_eq!(diagnostics.warning_count, 1_001);
    assert_eq!(diagnostics.error_count, 2);
    assert_eq!(diagnostics.total_count, 1_003);
    assert_eq!(diagnostics.omitted_count, 3);
    assert_eq!(diagnostics.counts_by_code["W_ISOLATED"], 1_001);
    assert_eq!(diagnostics.counts_by_code["E_REF"], 2);
    assert!(diagnostics
        .records
        .iter()
        .all(|record| record.severity == Severity::Warning));
    let summary = diagnostics.error_summary.as_deref().unwrap();
    assert!(summary.contains("2 error(s)"));
    assert!(summary.contains("E_REF"));
}
