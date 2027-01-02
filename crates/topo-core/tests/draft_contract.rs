use topo_core::draft::{
    compile_draft, map_standard_diagnostic, DiagnosticMapping, DraftCompileOutcome, UnmappedReason,
};
use topo_core::{
    validate_bytes, Diagnostic, DiagnosticCode, Diagnostics, Direction, Layer, Limits, Severity,
    Status, Tier,
};

const A: &str = "ACC-01:GE0_0_48";
const B: &str = "CORE-01:GE1_0_1";

fn never_cancel() -> impl Fn() -> bool + Sync {
    || false
}

fn compile(json: &str) -> DraftCompileOutcome {
    compile_draft(json.as_bytes(), &Limits::default(), &never_cancel())
}

fn ab_draft(links: &str) -> String {
    format!(
        r#"{{
  "draft_version": "1.0",
  "network_id": "campus-lldp",
  "devices": [{{"id": "ACC-01"}}, {{"id": "CORE-01"}}],
  "endpoints": [
    {{"id": "{A}", "device": "ACC-01", "label": "GE0/0/48"}},
    {{"id": "{B}", "device": "CORE-01", "label": "GE1/0/1"}}
  ],
  "links": [{links}]
}}"#
    )
}

fn compile_single_link(link: &str) -> DraftCompileOutcome {
    compile(&ab_draft(link))
}

fn probe(pointer: Option<&str>, entity_id: Option<&str>) -> Diagnostic {
    let mut diagnostic = Diagnostic::error(DiagnosticCode::Reference, "probe");
    diagnostic.pointer = pointer.map(str::to_owned);
    diagnostic.entity_id = entity_id.map(str::to_owned);
    diagnostic
}

fn map_probe(outcome: &DraftCompileOutcome, pointer: &str) -> DiagnosticMapping {
    map_standard_diagnostic(&outcome.origin, &probe(Some(pointer), None))
}

fn find_record<'a>(
    diagnostics: &'a Diagnostics,
    code: DiagnosticCode,
    pointer: &str,
) -> &'a Diagnostic {
    diagnostics
        .records
        .iter()
        .find(|record| record.code == code && record.pointer.as_deref() == Some(pointer))
        .unwrap_or_else(|| {
            panic!(
                "missing diagnostic {code:?} at {pointer:?}; got {:#?}",
                diagnostics.records
            )
        })
}

fn assert_mapped(outcome: &DraftCompileOutcome, pointer: &str, expected: &[&str]) {
    let mapping = map_probe(outcome, pointer);
    assert_eq!(
        mapping.draft_pointers,
        expected
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<Vec<_>>(),
        "pointer {pointer}"
    );
    assert_eq!(mapping.unmapped_reason, None, "pointer {pointer}");
}

fn assert_unmapped(outcome: &DraftCompileOutcome, pointer: &str, reason: UnmappedReason) {
    let mapping = map_probe(outcome, pointer);
    assert!(mapping.draft_pointers.is_empty(), "pointer {pointer}");
    assert_eq!(mapping.unmapped_reason, Some(reason), "pointer {pointer}");
    assert_eq!(mapping.unmapped_reason.unwrap().as_str(), reason.as_str());
}

#[test]
fn minimal_draft_expands_with_defaults_evidence_and_repeatable_output() {
    let json = r#"{
  "draft_version": "1.0",
  "network_id": "campus-lldp",
  "devices": [{"id": "ACC-01"}, {"id": "CORE-01"}],
  "endpoints": [
    {"id": "ACC-01:GE0_0_48", "device": "ACC-01", "label": "GE0/0/48"},
    {"id": "CORE-01:GE1_0_1", "device": "CORE-01", "label": "GE1/0/1"}
  ],
  "links": [
    {"id": "lldp-556ab3c7ff21893d", "from": "ACC-01:GE0_0_48", "to": "CORE-01:GE1_0_1", "layer": "physical"}
  ],
  "evidence": {
    "claims": [
      {
        "id": "claim:lldp-1",
        "subject": {"kind": "link", "id": "lldp-556ab3c7ff21893d"},
        "state": "confirmed",
        "sources": [
          {"file": "lldp_neighbors.csv", "line": 2, "side": "a", "record": "ACC-01,GE0/0/48,CORE-01,GE1/0/1"},
          {"file": "lldp_neighbors.csv", "line": 3, "side": "b", "record": "CORE-01,GE1/0/1,ACC-01,GE0/0/48"}
        ]
      }
    ]
  }
}"#;
    let outcome = compile(json);
    assert_eq!(outcome.diagnostics.error_count, 0);
    let package = outcome.package.as_ref().expect("valid draft compiles");
    assert_eq!(outcome.diagnostics, package.diagnostics);
    assert_eq!(outcome.diagnostics.warning_count, 0);
    assert_eq!(package.snapshot.network_id, "campus-lldp");
    assert_eq!(package.snapshot.name, "campus-lldp");
    assert!(package.snapshot.groups.is_empty());

    assert_eq!(package.snapshot.nodes.len(), 2);
    assert_eq!(package.snapshot.nodes[0].id, "ACC-01");
    assert_eq!(package.snapshot.nodes[0].name, "ACC-01");
    assert_eq!(package.snapshot.nodes[0].tier, Tier::Unknown);
    assert_eq!(package.snapshot.nodes[0].status, Status::Unknown);
    assert_eq!(
        package.snapshot.nodes[0].layers.bits(),
        Layer::Physical.bit()
    );
    assert_eq!(package.snapshot.nodes[1].id, "CORE-01");
    assert_eq!(package.snapshot.nodes[1].name, "CORE-01");

    assert_eq!(package.snapshot.ports.len(), 2);
    assert_eq!(package.snapshot.ports[0].id, "ACC-01:GE0_0_48");
    assert_eq!(package.snapshot.ports[0].node_id, "ACC-01");
    assert_eq!(package.snapshot.ports[0].name, "GE0/0/48");
    assert_eq!(package.snapshot.ports[0].status, Status::Unknown);
    assert_eq!(package.snapshot.ports[1].id, "CORE-01:GE1_0_1");
    assert_eq!(package.snapshot.ports[1].name, "GE1/0/1");

    assert_eq!(package.snapshot.links.len(), 1);
    let link = &package.snapshot.links[0];
    assert_eq!(link.id, "lldp-556ab3c7ff21893d");
    assert_eq!(link.name, "lldp-556ab3c7ff21893d");
    assert_eq!(link.layer, Layer::Physical);
    assert_eq!(link.source_port, "ACC-01:GE0_0_48");
    assert_eq!(link.target_port, "CORE-01:GE1_0_1");
    assert_eq!(link.direction, Direction::Both);
    assert_eq!(link.status, Status::Unknown);
    assert!(link.supports.is_empty());
    assert_eq!(
        package.snapshot.extensions["org.easytopo.evidence"]["claims"][0]["id"],
        "claim:lldp-1"
    );

    assert_eq!(outcome.origin.node_id_at(0), Some("ACC-01"));
    assert_eq!(outcome.origin.node_id_at(1), Some("CORE-01"));
    assert_eq!(outcome.origin.port_id_at(0), Some("ACC-01:GE0_0_48"));
    assert_eq!(outcome.origin.port_id_at(1), Some("CORE-01:GE1_0_1"));
    assert_eq!(outcome.origin.link_id_at(0), Some("lldp-556ab3c7ff21893d"));
    assert_eq!(outcome.origin.link_id_at(1), None);

    assert_mapped(&outcome, "/network_id", &["/network_id"]);
    assert_mapped(&outcome, "/name", &["/name"]);
    assert_mapped(&outcome, "/nodes/0/id", &["/devices/0/id"]);
    assert_mapped(&outcome, "/nodes/0/name", &["/devices/0/name"]);
    assert_mapped(&outcome, "/ports/0/id", &["/endpoints/0/id"]);
    assert_mapped(&outcome, "/ports/0/node_id", &["/endpoints/0/device"]);
    assert_mapped(&outcome, "/ports/0/name", &["/endpoints/0/label"]);
    assert_mapped(&outcome, "/links/0/id", &["/links/0/id"]);
    assert_mapped(&outcome, "/links/0/layer", &["/links/0/layer"]);
    assert_mapped(&outcome, "/links/0/source_port", &["/links/0/from"]);
    assert_mapped(&outcome, "/links/0/target_port", &["/links/0/to"]);
    assert_unmapped(&outcome, "/schema_version", UnmappedReason::HostDefault);
    assert_unmapped(&outcome, "/links/0/name", UnmappedReason::HostDefault);
    assert_unmapped(&outcome, "/nodes/0/tier", UnmappedReason::HostDefault);
    assert_unmapped(&outcome, "/nodes/0/status", UnmappedReason::HostDefault);

    let repeated = compile(json);
    assert_eq!(
        outcome.package.as_ref().unwrap().snapshot,
        repeated.package.as_ref().unwrap().snapshot
    );
    assert_eq!(outcome.diagnostics, repeated.diagnostics);
}

#[test]
fn default_layer_warning_only_targets_spec_conforming_isolated_devices() {
    let json = r#"{
  "draft_version": "1.0",
  "network_id": "layers",
  "devices": [
    {"id": "edge"},
    {"id": "core"},
    {"id": "island"},
    {"id": "explicit", "layers": ["l2"]}
  ],
  "endpoints": [
    {"id": "edge:p1", "device": "edge", "label": "P1"},
    {"id": "core:p1", "device": "core", "label": "P1"}
  ],
  "links": [{"id": "l1", "from": "edge:p1", "to": "core:p1"}]
}"#;
    let outcome = compile(json);
    let package = outcome
        .package
        .as_ref()
        .expect("draft compiles with warnings");
    assert_eq!(outcome.diagnostics.error_count, 0);
    assert_eq!(
        outcome.diagnostics.counts_by_code["W_DRAFT_DEFAULT_LAYER"],
        1
    );
    assert_eq!(outcome.diagnostics.counts_by_code["W_ISOLATED"], 2);
    let warning = find_record(
        &outcome.diagnostics,
        DiagnosticCode::DraftDefaultLayer,
        "/devices/2",
    );
    assert_eq!(warning.severity, Severity::Warning);
    assert_eq!(warning.entry.as_deref(), Some("layers=default"));
    assert_eq!(warning.entity_id.as_deref(), Some("island"));
    assert_eq!(warning.code.as_str(), "W_DRAFT_DEFAULT_LAYER");
    assert!(warning.line.is_some() && warning.column.is_some());
    assert!(outcome
        .diagnostics
        .records
        .iter()
        .all(|record| record.pointer.as_deref() != Some("/devices/3")));

    let node = |id: &str| {
        package
            .snapshot
            .nodes
            .iter()
            .find(|node| node.id == id)
            .expect("node exists")
    };
    assert!(node("edge").layers.contains(Layer::Physical));
    assert!(node("core").layers.contains(Layer::Physical));
    assert!(node("island").layers.contains(Layer::Physical));
    assert!(node("explicit").layers.contains(Layer::L2));
    assert!(!node("explicit").layers.contains(Layer::Physical));

    // Sorted node indices: core=0, edge=1, explicit=2, island=3.
    assert_eq!(outcome.origin.node_id_at(0), Some("core"));
    assert_eq!(outcome.origin.node_id_at(3), Some("island"));
    assert_mapped(&outcome, "/nodes/3", &["/devices/2"]);
    assert_mapped(&outcome, "/nodes/2", &["/devices/3"]);
    assert_unmapped(&outcome, "/nodes/3/layers", UnmappedReason::HostDefault);
    assert_unmapped(&outcome, "/nodes/3/layers/0", UnmappedReason::HostDefault);
    assert_mapped(&outcome, "/nodes/2/layers", &["/devices/3/layers"]);
    assert_mapped(&outcome, "/nodes/2/layers/0", &["/devices/3/layers/0"]);
    assert_mapped(&outcome, "/nodes/1/name", &["/devices/0/name"]);
    assert_mapped(&outcome, "/nodes/1/layers", &["/links/0/layer"]);
    assert_mapped(&outcome, "/nodes/1/layers/0", &["/links/0/layer"]);

    let loop_draft = r#"{
      "draft_version": "1.0",
      "network_id": "loop",
      "devices": [{"id": "loop"}],
      "endpoints": [
        {"id": "loop:p1", "device": "loop"},
        {"id": "loop:p2", "device": "loop"}
      ],
      "links": [{"id": "l1", "from": "loop:p1", "to": "loop:p2"}]
    }"#;
    let loop_outcome = compile(loop_draft);
    let loop_package = loop_outcome.package.as_ref().expect("loop is valid");
    assert_eq!(loop_outcome.diagnostics.counts_by_code["W_LOOP"], 1);
    assert!(!loop_outcome
        .diagnostics
        .counts_by_code
        .contains_key("W_DRAFT_DEFAULT_LAYER"));
    assert_eq!(
        loop_outcome
            .diagnostics
            .counts_by_code
            .get("W_ISOLATED")
            .copied()
            .unwrap_or(0),
        0
    );
    assert!(loop_package.snapshot.nodes[0]
        .layers
        .contains(Layer::Physical));
    // A link looping on the same device contributes its layer pointer once.
    let mapping = map_probe(&loop_outcome, "/nodes/0/layers/0");
    assert_eq!(mapping.draft_pointers, vec!["/links/0/layer".to_owned()]);
}

#[test]
fn derived_link_ids_match_documented_constants_and_direction_rules() {
    let cases = [
        (
            format!(r#"{{"from":"{A}","to":"{B}"}}"#),
            "draft-6df35055b85b850b",
            A,
            B,
            Layer::Physical,
            Direction::Both,
        ),
        (
            format!(r#"{{"from":"{A}","to":"{B}","layer":"physical","direction":"both"}}"#),
            "draft-6df35055b85b850b",
            A,
            B,
            Layer::Physical,
            Direction::Both,
        ),
        (
            format!(r#"{{"from":"{B}","to":"{A}"}}"#),
            "draft-6df35055b85b850b",
            A,
            B,
            Layer::Physical,
            Direction::Both,
        ),
        (
            format!(r#"{{"from":"{A}","to":"{B}","layer":"physical","direction":"forward"}}"#),
            "draft-ebcbe8f9b368a8ae",
            A,
            B,
            Layer::Physical,
            Direction::Forward,
        ),
        (
            format!(r#"{{"from":"{B}","to":"{A}","layer":"physical","direction":"forward"}}"#),
            "draft-00334b103d1bb702",
            B,
            A,
            Layer::Physical,
            Direction::Forward,
        ),
        (
            format!(r#"{{"from":"{A}","to":"{B}","layer":"l2"}}"#),
            "draft-2e1c47eaf9ba7edf",
            A,
            B,
            Layer::L2,
            Direction::Both,
        ),
    ];
    for (link, expected_id, expected_source, expected_target, layer, direction) in cases {
        let outcome = compile_single_link(&link);
        let package = outcome
            .package
            .as_ref()
            .unwrap_or_else(|| panic!("valid link {link} must compile: {:?}", outcome.diagnostics));
        assert_eq!(package.snapshot.links.len(), 1, "link {link}");
        let normalized = &package.snapshot.links[0];
        assert_eq!(normalized.id, expected_id, "link {link}");
        assert_eq!(normalized.source_port, expected_source, "link {link}");
        assert_eq!(normalized.target_port, expected_target, "link {link}");
        assert_eq!(normalized.layer, layer, "link {link}");
        assert_eq!(normalized.direction, direction, "link {link}");
        assert_eq!(
            outcome.origin.link_id_at(0),
            Some(expected_id),
            "link {link}"
        );
    }

    let forward_both_ways = ab_draft(&format!(
        r#"{{"from":"{A}","to":"{B}","direction":"forward"}},{{"from":"{B}","to":"{A}","direction":"forward"}}"#
    ));
    let outcome = compile(&forward_both_ways);
    let package = outcome
        .package
        .as_ref()
        .expect("forward reverse links valid");
    assert_eq!(package.snapshot.links.len(), 2);
    assert_eq!(
        package
            .snapshot
            .links
            .iter()
            .map(|link| link.id.as_str())
            .collect::<Vec<_>>(),
        vec!["draft-00334b103d1bb702", "draft-ebcbe8f9b368a8ae"]
    );
    assert_eq!(package.snapshot.links[0].source_port, B);
    assert_eq!(package.snapshot.links[0].target_port, A);
    assert_eq!(package.snapshot.links[0].direction, Direction::Forward);
    assert_eq!(package.snapshot.links[1].source_port, A);
    assert_eq!(package.snapshot.links[1].target_port, B);
    assert_eq!(package.snapshot.links[1].direction, Direction::Forward);
}

#[test]
fn derived_link_id_uses_utf8_byte_length_for_multibyte_endpoint_ids() {
    let json = r#"{
      "draft_version": "1.0",
      "network_id": "multi",
      "devices": [{"id": "d"}],
      "endpoints": [
        {"id": "é", "device": "d"},
        {"id": "b", "device": "d"}
      ],
      "links": [{"from": "é", "to": "b"}]
    }"#;
    let outcome = compile(json);
    assert!(outcome.package.is_none());
    assert!(outcome.diagnostics.has_errors());
    // Payload: easytopo.draft-link.v1\n1:b2:é8:physical4:both
    // sha256 first 16 hex chars = e4232abb3cf4a217 (computed independently).
    assert_eq!(outcome.origin.link_id_at(0), Some("draft-e4232abb3cf4a217"));
    assert_eq!(outcome.origin.port_id_at(0), Some("b"));
    assert_eq!(outcome.origin.port_id_at(1), Some("é"));
    let schema_error = find_record(&outcome.diagnostics, DiagnosticCode::Schema, "/ports/1/id");
    assert_eq!(schema_error.entity_id, None);
}

#[test]
fn explicit_derived_and_derived_derived_link_collisions_report_once() {
    let cases = [
        (
            format!(
                r#"{{"id":"dup","from":"{A}","to":"{B}"}},{{"id":"dup","from":"{B}","to":"{A}"}}"#
            ),
            "dup",
        ),
        (
            format!(r#"{{"from":"{A}","to":"{B}"}},{{"from":"{B}","to":"{A}"}}"#),
            "draft-6df35055b85b850b",
        ),
        (
            format!(
                r#"{{"id":"draft-6df35055b85b850b","from":"{A}","to":"{B}"}},{{"from":"{A}","to":"{B}"}}"#
            ),
            "draft-6df35055b85b850b",
        ),
        (
            format!(
                r#"{{"from":"{A}","to":"{B}"}},{{"id":"draft-6df35055b85b850b","from":"{A}","to":"{B}"}}"#
            ),
            "draft-6df35055b85b850b",
        ),
    ];
    for (links, expected_id) in cases {
        let outcome = compile(&ab_draft(&links));
        assert!(outcome.package.is_none(), "links {links}");
        assert_eq!(outcome.diagnostics.error_count, 1, "links {links}");
        assert_eq!(outcome.diagnostics.total_count, 1, "links {links}");
        assert_eq!(
            outcome.diagnostics.counts_by_code.get("E_DUP"),
            Some(&1),
            "links {links}"
        );
        assert!(
            !outcome
                .diagnostics
                .counts_by_code
                .contains_key("W_ISOLATED"),
            "standard validation must not run after a draft-layer collision"
        );
        let record = &outcome.diagnostics.records[0];
        assert_eq!(record.code, DiagnosticCode::Duplicate);
        assert_eq!(record.severity, Severity::Error);
        assert_eq!(record.pointer.as_deref(), Some("/links/1/id"));
        assert_eq!(record.entry.as_deref(), Some("/links/0/id"));
        assert_eq!(record.entity_id.as_deref(), Some(expected_id));
        assert!(record.line.is_some() && record.column.is_some());
    }
}

#[test]
fn draft_layer_missing_references_and_wrong_types_locate_the_draft() {
    let missing_refs = r#"{
      "draft_version": "1.0",
      "network_id": "refs",
      "devices": [{"id": "d"}],
      "endpoints": [{"id": "e1", "device": "missing"}],
      "links": [{"id": "l1", "from": "e1", "to": "nope"}]
    }"#;
    let outcome = compile(missing_refs);
    assert!(outcome.package.is_none());
    assert_eq!(outcome.diagnostics.counts_by_code["E_REF"], 2);
    let device_ref = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Reference,
        "/endpoints/0/device",
    );
    assert_eq!(device_ref.entry.as_deref(), Some("missing"));
    assert_eq!(device_ref.entity_id.as_deref(), Some("e1"));
    assert!(device_ref.line.is_some() && device_ref.column.is_some());
    let endpoint_ref = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Reference,
        "/links/0/to",
    );
    assert_eq!(endpoint_ref.entry.as_deref(), Some("nope"));
    assert_eq!(endpoint_ref.entity_id.as_deref(), Some("l1"));
    assert!(endpoint_ref.line.is_some() && endpoint_ref.column.is_some());

    let devices_type = r#"{
      "draft_version": "1.0",
      "network_id": "bad",
      "devices": {},
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(devices_type);
    assert!(outcome.package.is_none());
    let record = find_record(&outcome.diagnostics, DiagnosticCode::Schema, "/devices");
    assert_eq!(record.entry.as_deref(), Some("expected=array"));

    let device_id_type = r#"{
      "draft_version": "1.0",
      "network_id": "bad",
      "devices": [{"id": 7}],
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(device_id_type);
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/devices/0/id",
    );
    assert_eq!(record.entry.as_deref(), Some("expected=string"));
    assert!(record.line.is_some() && record.column.is_some());

    let endpoint_device_missing = r#"{
      "draft_version": "1.0",
      "network_id": "bad",
      "devices": [{"id": "d"}],
      "endpoints": [{"id": "e1"}],
      "links": []
    }"#;
    let outcome = compile(endpoint_device_missing);
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/endpoints/0/device",
    );
    assert_eq!(record.entry.as_deref(), Some("required=device"));

    let link_from_type = ab_draft(r#"{"id":"l1","from":123,"to":"CORE-01:GE1_0_1"}"#);
    let outcome = compile(&link_from_type);
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/links/0/from",
    );
    assert_eq!(record.entry.as_deref(), Some("expected=string"));

    let invalid_layer = ab_draft(&format!(
        r#"{{"id":"l1","from":"{A}","to":"{B}","layer":"bogus"}}"#
    ));
    let outcome = compile(&invalid_layer);
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/links/0/layer",
    );
    assert_eq!(record.entry.as_deref(), Some("enum=physical,l2,l3"));
    assert_eq!(outcome.diagnostics.total_count, 1);

    let invalid_direction = ab_draft(&format!(
        r#"{{"id":"l1","from":"{A}","to":"{B}","direction":"sideways"}}"#
    ));
    let outcome = compile(&invalid_direction);
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/links/0/direction",
    );
    assert_eq!(record.entry.as_deref(), Some("enum=forward,both"));
    assert_eq!(outcome.diagnostics.total_count, 1);

    let root_unknown = r#"{
      "draft_version": "1.0",
      "network_id": "bad",
      "vendor": {},
      "devices": [],
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(root_unknown);
    let record = find_record(&outcome.diagnostics, DiagnosticCode::Schema, "/vendor");
    assert_eq!(record.entry.as_deref(), Some("unknown=vendor"));

    let device_unknown = r#"{
      "draft_version": "1.0",
      "network_id": "bad",
      "devices": [{"id": "d", "bogus": 1}],
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(device_unknown);
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/devices/0/bogus",
    );
    assert_eq!(record.entry.as_deref(), Some("unknown=bogus"));

    let bad_version = r#"{
      "draft_version": "2.0",
      "network_id": "bad",
      "devices": [],
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(bad_version);
    assert!(outcome.package.is_none());
    assert_eq!(outcome.diagnostics.total_count, 1);
    let record = &outcome.diagnostics.records[0];
    assert_eq!(record.code.as_str(), "P_OUTPUT_VERSION");
    assert_eq!(record.pointer.as_deref(), Some("/draft_version"));
    assert_eq!(
        record.entry.as_deref(),
        Some("encountered=2.0,supported=1.0")
    );

    let non_string_version = r#"{
      "draft_version": 5,
      "network_id": "bad",
      "devices": [],
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(non_string_version);
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/draft_version",
    );
    assert_eq!(record.entry.as_deref(), Some("expected=string,const=1.0"));
}

#[test]
fn standard_revalidation_errors_map_back_to_draft_fields_and_types() {
    let json = r#"{
  "draft_version": "1.0",
  "network_id": "std-fields",
  "name": 7,
  "devices": [
    {"id": "a", "name": 7},
    {"id": "b"}
  ],
  "endpoints": [
    {"id": "a:p", "device": "a", "status": 5},
    {"id": "b:p", "device": "b"}
  ],
  "links": [
    {"id": "l", "from": "a:p", "to": "b:p", "status": true, "supports": "x", "extensions": 5}
  ]
}"#;
    let outcome = compile(json);
    assert!(outcome.package.is_none());
    assert!(outcome.diagnostics.has_errors());
    assert!(
        outcome
            .diagnostics
            .records
            .iter()
            .any(|record| record.code == DiagnosticCode::Schema
                && record.pointer.as_deref() == Some("/name")),
        "missing standard error at /name"
    );

    let expectations = [
        ("/name", "/name"),
        ("/nodes/0/name", "/devices/0/name"),
        ("/ports/0/status", "/endpoints/0/status"),
        ("/links/0/status", "/links/0/status"),
        ("/links/0/supports", "/links/0/supports"),
        ("/links/0/extensions", "/links/0/extensions"),
    ];
    for (standard_pointer, draft_pointer) in expectations {
        let record = find_record(
            &outcome.diagnostics,
            DiagnosticCode::Schema,
            standard_pointer,
        );
        let mapping = map_standard_diagnostic(&outcome.origin, record);
        assert_eq!(
            mapping.draft_pointers,
            vec![draft_pointer.to_owned()],
            "standard pointer {standard_pointer}"
        );
        assert_eq!(mapping.unmapped_reason, None);
    }
}

#[test]
fn explicit_empty_layers_reach_standard_validation_and_map_using_entity_ids() {
    let json = r#"{
      "draft_version": "1.0",
      "network_id": "empty-layers",
      "devices": [
        {"id": "z"},
        {"id": "b", "layers": []}
      ],
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(json);
    assert!(outcome.package.is_none());
    assert_eq!(outcome.origin.node_id_at(0), Some("b"));
    assert_eq!(outcome.origin.node_id_at(1), Some("z"));
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/nodes/0/layers",
    );
    assert_eq!(record.entry.as_deref(), Some("minItems=1"));
    let mapping = map_standard_diagnostic(&outcome.origin, record);
    assert_eq!(mapping.draft_pointers, vec!["/devices/1/layers".to_owned()]);
    assert_eq!(mapping.unmapped_reason, None);
    assert_eq!(
        outcome.diagnostics.counts_by_code["W_DRAFT_DEFAULT_LAYER"],
        1
    );
    let default_warning = find_record(
        &outcome.diagnostics,
        DiagnosticCode::DraftDefaultLayer,
        "/devices/0",
    );
    assert_eq!(default_warning.entity_id.as_deref(), Some("z"));
    assert_eq!(outcome.diagnostics.counts_by_code["W_ISOLATED"], 2);
}

#[test]
fn both_endpoint_swap_and_forward_preserve_original_from_to_mapping() {
    let json = r#"{
      "draft_version": "1.0",
      "network_id": "directions",
      "devices": [{"id": "a"}, {"id": "b"}],
      "endpoints": [
        {"id": "a:p1", "device": "a"},
        {"id": "b:p1", "device": "b"}
      ],
      "links": [
        {"id": "phy-z", "from": "a:p1", "to": "b:p1", "direction": "both"},
        {"id": "phy-b", "from": "b:p1", "to": "a:p1", "direction": "both"},
        {"id": "phy-f", "from": "b:p1", "to": "a:p1", "direction": "forward"}
      ]
    }"#;
    let outcome = compile(json);
    let package = outcome.package.as_ref().expect("directions draft is valid");
    assert_eq!(outcome.diagnostics.error_count, 0);
    // Draft order: 0 phy-z, 1 phy-b, 2 phy-f. Standard order: phy-b, phy-f, phy-z.
    assert_eq!(package.snapshot.links.len(), 3);
    assert_eq!(package.snapshot.links[0].id, "phy-b");
    assert_eq!(package.snapshot.links[0].source_port, "a:p1");
    assert_eq!(package.snapshot.links[0].target_port, "b:p1");
    assert_eq!(package.snapshot.links[0].direction, Direction::Both);
    assert_eq!(package.snapshot.links[1].id, "phy-f");
    assert_eq!(package.snapshot.links[1].source_port, "b:p1");
    assert_eq!(package.snapshot.links[1].target_port, "a:p1");
    assert_eq!(package.snapshot.links[1].direction, Direction::Forward);
    assert_eq!(package.snapshot.links[2].id, "phy-z");
    assert_eq!(package.snapshot.links[2].source_port, "a:p1");
    assert_eq!(package.snapshot.links[2].target_port, "b:p1");
    assert_eq!(outcome.origin.link_id_at(0), Some("phy-b"));
    assert_eq!(outcome.origin.link_id_at(1), Some("phy-f"));
    assert_eq!(outcome.origin.link_id_at(2), Some("phy-z"));

    // phy-b /links/1 both with from=b,to=a and a<b:
    assert_mapped(&outcome, "/links/0/source_port", &["/links/1/to"]);
    assert_mapped(&outcome, "/links/0/target_port", &["/links/1/from"]);
    // phy-f /links/1 forward with from=b,to=a keeps source/target as written.
    assert_mapped(&outcome, "/links/1/source_port", &["/links/2/from"]);
    assert_mapped(&outcome, "/links/1/target_port", &["/links/2/to"]);
    // phy-z /links/2 both with from=a,to=b.
    assert_mapped(&outcome, "/links/2/source_port", &["/links/0/from"]);
    assert_mapped(&outcome, "/links/2/target_port", &["/links/0/to"]);
    assert_mapped(&outcome, "/links/0/id", &["/links/1/id"]);
    assert_mapped(&outcome, "/links/0/layer", &["/links/1/layer"]);
    assert_mapped(&outcome, "/links/0/direction", &["/links/1/direction"]);
    assert_mapped(&outcome, "/links/0/status", &["/links/1/status"]);
    assert_mapped(&outcome, "/links/0/supports", &["/links/1/supports"]);
}

#[test]
fn layer_multi_sources_are_sorted_deduplicated_and_union_with_explicit_layers() {
    let json = r#"{
      "draft_version": "1.0",
      "network_id": "multi-layer",
      "devices": [{"id": "d0"}, {"id": "d1"}],
      "endpoints": [
        {"id": "d0:p1", "device": "d0"},
        {"id": "d0:p2", "device": "d0"},
        {"id": "d1:p1", "device": "d1"},
        {"id": "d1:p2", "device": "d1"}
      ],
      "links": [
        {"id": "l0", "from": "d0:p1", "to": "d1:p1"},
        {"id": "l1", "from": "d0:p2", "to": "d1:p2", "layer": "physical"}
      ]
    }"#;
    let outcome = compile(json);
    assert!(outcome.package.is_some(), "{:?}", outcome.diagnostics);
    assert_mapped(
        &outcome,
        "/nodes/0/layers",
        &["/links/0/layer", "/links/1/layer"],
    );
    assert_mapped(
        &outcome,
        "/nodes/0/layers/0",
        &["/links/0/layer", "/links/1/layer"],
    );

    let union_json = r#"{
      "draft_version": "1.0",
      "network_id": "union-layers",
      "devices": [
        {"id": "d0", "layers": ["l3"]},
        {"id": "d1"}
      ],
      "endpoints": [
        {"id": "d0:p", "device": "d0"},
        {"id": "d1:p", "device": "d1"}
      ],
      "links": [{"id": "l0", "from": "d0:p", "to": "d1:p", "layer": "l2"}]
    }"#;
    let outcome = compile(union_json);
    let package = outcome.package.as_ref().expect("union layers valid");
    let d0 = package
        .snapshot
        .nodes
        .iter()
        .find(|node| node.id == "d0")
        .expect("d0 node");
    assert!(d0.layers.contains(Layer::L2));
    assert!(d0.layers.contains(Layer::L3));
    assert!(!d0.layers.contains(Layer::Physical));
    // Sorted layers for d0: index 0 = l2 (link contribution), index 1 = l3 (explicit).
    assert_mapped(
        &outcome,
        "/nodes/0/layers",
        &["/devices/0/layers", "/links/0/layer"],
    );
    assert_mapped(&outcome, "/nodes/0/layers/0", &["/links/0/layer"]);
    assert_mapped(&outcome, "/nodes/0/layers/1", &["/devices/0/layers/0"]);
}

#[test]
fn root_extensions_evidence_and_argument_defaults_map_precisely() {
    let json = r#"{
      "draft_version": "1.0",
      "network_id": "extensions",
      "devices": [{"id": "ACC-01"}, {"id": "CORE-01"}],
      "endpoints": [
        {"id": "ACC-01:GE0_0_48", "device": "ACC-01"},
        {"id": "CORE-01:GE1_0_1", "device": "CORE-01"}
      ],
      "links": [
        {"id": "l1", "from": "ACC-01:GE0_0_48", "to": "CORE-01:GE1_0_1"}
      ],
      "extensions": {
        "com.example.vendor": {"x": 1},
        "org.easytopo.evidence": {"fromRoot": true}
      },
      "evidence": {
        "claims": [{"id": "c1", "state": "candidate"}]
      }
    }"#;
    let outcome = compile(json);
    let package = outcome.package.as_ref().expect("extensions draft valid");
    assert_eq!(package.snapshot.extensions["com.example.vendor"]["x"], 1);
    assert_eq!(
        package.snapshot.extensions["org.easytopo.evidence"]["fromRoot"],
        true
    );
    assert_eq!(
        package.snapshot.extensions["org.easytopo.evidence"]["claims"][0]["id"],
        "c1"
    );

    assert_mapped(
        &outcome,
        "/extensions/com.example.vendor/x",
        &["/extensions/com.example.vendor/x"],
    );
    assert_mapped(
        &outcome,
        "/extensions/org.easytopo.evidence/claims/0/state",
        &[
            "/evidence/claims/0/state",
            "/extensions/org.easytopo.evidence/claims/0/state",
        ],
    );
    assert_mapped(&outcome, "/ports/0/status", &["/endpoints/0/status"]);
    assert_mapped(&outcome, "/ports/0/name", &["/endpoints/0/label"]);
    assert_mapped(&outcome, "/nodes/0/name", &["/devices/0/name"]);
    assert_mapped(&outcome, "/links/0/direction", &["/links/0/direction"]);
    assert_mapped(&outcome, "/links/0/supports", &["/links/0/supports"]);
    assert_mapped(&outcome, "/links/0/supports/0", &["/links/0/supports/0"]);
    assert_mapped(
        &outcome,
        "/links/0/extensions/com.example.lease/id",
        &["/links/0/extensions/com.example.lease/id"],
    );
    assert_mapped(
        &outcome,
        "/links/0/extensions/com.example.vendor/a~1b~0c",
        &["/links/0/extensions/com.example.vendor/a~1b~0c"],
    );
    assert_mapped(
        &outcome,
        "/extensions/org.easytopo.evidence/a~1b",
        &["/evidence/a~1b", "/extensions/org.easytopo.evidence/a~1b"],
    );
    assert_unmapped(&outcome, "/nodes/0/position", UnmappedReason::HostDefault);
    assert_unmapped(
        &outcome,
        "/nodes/0/extensions/com.example.vendor",
        UnmappedReason::HostDefault,
    );
    assert_unmapped(
        &outcome,
        "/ports/0/extensions/com.example.vendor",
        UnmappedReason::HostDefault,
    );
    assert_unmapped(&outcome, "/links/0/name", UnmappedReason::HostDefault);
    assert_unmapped(&outcome, "/schema_version", UnmappedReason::HostDefault);
    assert_unmapped(
        &outcome,
        "/groups/0/parent_id",
        UnmappedReason::UnknownEntity,
    );
    assert_unmapped(&outcome, "/nodes/99/id", UnmappedReason::UnknownEntity);

    let no_pointer = map_standard_diagnostic(&outcome.origin, &probe(None, None));
    assert!(no_pointer.draft_pointers.is_empty());
    assert_eq!(no_pointer.unmapped_reason, Some(UnmappedReason::NoPointer));
    assert_eq!(no_pointer.unmapped_reason.unwrap().as_str(), "no-pointer");
    let empty_pointer = map_probe(&outcome, "");
    assert_eq!(
        empty_pointer.unmapped_reason,
        Some(UnmappedReason::NoPointer)
    );
    let root_pointer = map_probe(&outcome, "/");
    assert_eq!(
        root_pointer.unmapped_reason,
        Some(UnmappedReason::NoPointer)
    );

    let by_entity = map_standard_diagnostic(&outcome.origin, &probe(None, Some("ACC-01")));
    assert_eq!(by_entity.draft_pointers, vec!["/devices/0".to_owned()]);
    assert_eq!(by_entity.unmapped_reason, None);
    let missing_entity =
        map_standard_diagnostic(&outcome.origin, &probe(Some(""), Some("missing")));
    assert!(missing_entity.draft_pointers.is_empty());
    assert_eq!(
        missing_entity.unmapped_reason,
        Some(UnmappedReason::UnknownEntity)
    );
    let pointer_wins = map_standard_diagnostic(
        &outcome.origin,
        &probe(Some("/nodes/0/id"), Some("CORE-01")),
    );
    assert_eq!(
        pointer_wins.draft_pointers,
        vec!["/devices/0/id".to_owned()]
    );
}

#[test]
fn sorted_index_tables_trace_to_stable_ids_not_draft_positions() {
    let json = r#"{
      "draft_version": "1.0",
      "network_id": "sorted",
      "devices": [{"id": "z"}, {"id": "a"}],
      "endpoints": [
        {"id": "p-z", "device": "z"},
        {"id": "p-a", "device": "a"}
      ],
      "links": [
        {"id": "l-z", "from": "p-z", "to": "p-a"},
        {"id": "l-a", "from": "p-a", "to": "p-z"}
      ]
    }"#;
    let outcome = compile(json);
    assert!(outcome.package.is_some(), "{:?}", outcome.diagnostics);
    assert_eq!(outcome.origin.node_id_at(0), Some("a"));
    assert_eq!(outcome.origin.node_id_at(1), Some("z"));
    assert_eq!(outcome.origin.port_id_at(0), Some("p-a"));
    assert_eq!(outcome.origin.port_id_at(1), Some("p-z"));
    assert_eq!(outcome.origin.link_id_at(0), Some("l-a"));
    assert_eq!(outcome.origin.link_id_at(1), Some("l-z"));
    assert_mapped(&outcome, "/nodes/0/id", &["/devices/1/id"]);
    assert_mapped(&outcome, "/ports/0/id", &["/endpoints/1/id"]);
    assert_mapped(&outcome, "/links/0/source_port", &["/links/1/from"]);
    assert_mapped(&outcome, "/links/0/target_port", &["/links/1/to"]);
}

#[test]
fn diagnostic_cap_and_standard_warnings_are_preserved_for_large_drafts() {
    let device_count = 1_001usize;
    let devices = (0..device_count)
        .map(|index| format!(r#"{{"id":"d{index:04}"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let json = format!(
        r#"{{"draft_version":"1.0","network_id":"cap","devices":[{devices}],"endpoints":[],"links":[]}}"#
    );
    let outcome = compile(&json);
    let package = outcome.package.as_ref().expect("warnings only");
    assert_eq!(outcome.diagnostics.error_count, 0);
    assert_eq!(outcome.diagnostics.warning_count, 2_002);
    assert_eq!(outcome.diagnostics.total_count, 2_002);
    assert_eq!(outcome.diagnostics.records.len(), 1_000);
    assert_eq!(outcome.diagnostics.omitted_count, 1_002);
    assert_eq!(
        outcome.diagnostics.counts_by_code["W_DRAFT_DEFAULT_LAYER"],
        device_count
    );
    assert_eq!(
        outcome.diagnostics.counts_by_code["W_ISOLATED"],
        device_count
    );
    assert!(outcome.diagnostics.error_summary.is_none());
    assert!(outcome
        .diagnostics
        .records
        .iter()
        .all(|record| record.severity == Severity::Warning));
    assert!(outcome
        .diagnostics
        .records
        .iter()
        .all(|record| record.code == DiagnosticCode::DraftDefaultLayer));
    assert_eq!(outcome.diagnostics, package.diagnostics);
}

#[test]
fn compiler_reuses_standard_decode_limits_duplicate_keys_and_pointer_escaping() {
    let valid = ab_draft(&format!(r#"{{"from":"{A}","to":"{B}"}}"#));
    let cancel = never_cancel();

    let mut bom = vec![0xef, 0xbb, 0xbf];
    bom.extend_from_slice(valid.as_bytes());
    let outcome = compile_draft(&bom, &Limits::default(), &cancel);
    assert!(outcome.package.is_none());
    let record = &outcome.diagnostics.records[0];
    assert_eq!(record.code, DiagnosticCode::Json);
    assert_eq!(record.pointer.as_deref(), Some(""));
    assert_eq!(record.entry.as_deref(), Some("stage=decode,byte_offset=0"));
    assert_eq!((record.line, record.column), (Some(1), Some(1)));

    let duplicate_key = r#"{
      "draft_version": "1.0",
      "network_id": "a",
      "network_id": "b",
      "devices": [],
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(duplicate_key);
    assert!(outcome.package.is_none());
    let record = &outcome.diagnostics.records[0];
    assert_eq!(record.code, DiagnosticCode::Duplicate);
    assert_eq!(record.pointer.as_deref(), Some("/network_id"));
    assert!(record.line.is_some() && record.column.is_some());

    let byte_limit = compile_draft(valid.as_bytes(), &Limits::new(10, 2_000_000), &cancel);
    assert!(byte_limit.package.is_none());
    let record = &byte_limit.diagnostics.records[0];
    assert_eq!(record.code, DiagnosticCode::Limit);
    assert_eq!(record.pointer, None);
    assert!(record
        .entry
        .as_deref()
        .is_some_and(|entry| entry.starts_with("stage=read,bytes=")));

    let oversized = r#"{
      "draft_version": "1.0",
      "network_id": "limit",
      "devices": [{"id": "d1"}, {"id": "d2"}],
      "endpoints": [{"id": "e1", "device": "d1"}],
      "links": []
    }"#;
    let outcome = compile_draft(oversized.as_bytes(), &Limits::new(1_000_000, 2), &cancel);
    assert!(outcome.package.is_none());
    let record = &outcome.diagnostics.records[0];
    assert_eq!(record.code, DiagnosticCode::Limit);
    assert_eq!(record.pointer.as_deref(), Some("/endpoints/0"));
    assert_eq!(
        record.entry.as_deref(),
        Some("stage=json,entities=3,limit=2")
    );

    let cancelled = compile_draft(valid.as_bytes(), &Limits::default(), &|| true);
    assert!(cancelled.package.is_none());
    assert_eq!(
        cancelled.diagnostics.records[0].code,
        DiagnosticCode::Cancel
    );

    let escaped = r#"{
      "draft_version": "1.0",
      "network_id": "escape",
      "devices": [{"id": "d", "bad/key~x": 1}],
      "endpoints": [],
      "links": []
    }"#;
    let outcome = compile(escaped);
    assert!(outcome.package.is_none());
    let record = find_record(
        &outcome.diagnostics,
        DiagnosticCode::Schema,
        "/devices/0/bad~1key~0x",
    );
    assert_eq!(record.entry.as_deref(), Some("unknown=bad/key~x"));
}

#[test]
fn standard_direct_open_path_remains_compatible_and_rejects_draft_files() {
    let draft = ab_draft(&format!(r#"{{"from":"{A}","to":"{B}"}}"#));
    let cancel = never_cancel();
    let diagnostics = validate_bytes(draft.as_bytes(), &Limits::default(), &cancel)
        .expect_err("direct open must reject a draft as E_SCHEMA");
    assert!(diagnostics.has_errors());
    assert!(
        diagnostics
            .counts_by_code
            .get("E_SCHEMA")
            .copied()
            .unwrap_or(0)
            >= 1
    );
    assert!(diagnostics.records.iter().any(|record| {
        record.code == DiagnosticCode::Schema && record.pointer.as_deref() == Some("/draft_version")
    }));
    assert!(diagnostics.records.iter().any(|record| {
        record.code == DiagnosticCode::Schema
            && record.pointer.as_deref() == Some("/schema_version")
    }));

    let standard = r#"{
      "schema_version": "1.0",
      "network_id": "standard",
      "name": "Standard",
      "nodes": [
        {"id": "n1", "name": "N1", "layers": ["physical"]}
      ],
      "ports": [],
      "links": []
    }"#;
    let package = validate_bytes(standard.as_bytes(), &Limits::default(), &cancel)
        .expect("standard direct open path still validates");
    assert_eq!(package.snapshot.network_id, "standard");
    assert_eq!(package.snapshot.nodes.len(), 1);
    assert_eq!(package.diagnostics.counts_by_code["W_ISOLATED"], 1);
}
