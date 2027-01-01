use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_easytopo");
const CAMPUS_SHA256: &str = "314a9b3dddc02f4ea4d874e3b29ddb304fc25c1bc2dcdf4ad1a6af0e49afef5a";

#[derive(Debug, Clone, Copy)]
struct FixtureExpectation {
    file: &'static str,
    code: &'static str,
    pointer: &'static str,
    entry: Option<&'static str>,
    line: u64,
    column: u64,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn repo_path(relative: &str) -> PathBuf {
    workspace_root().join(relative)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        write!(&mut output, "{byte:02x}").expect("hex formatting cannot fail");
    }
    output
}

fn check_command(path: &Path) -> Command {
    let mut command = Command::new(BIN);
    command.arg("package").arg("check").arg(path);
    command
}

fn check_json(path: &Path, extra: &[&str]) -> (i32, Value, String) {
    let mut command = check_command(path);
    command.arg("--json");
    command.args(extra);
    let output = command.output().expect("easytopo binary executes");
    let stdout = String::from_utf8(output.stdout).expect("stdout is UTF-8");
    let stderr = String::from_utf8(output.stderr).expect("stderr is UTF-8");
    assert!(
        stdout.ends_with('\n') && !stdout.ends_with("\n\n"),
        "JSON document must end with exactly one LF: {stdout:?}"
    );
    let value: Value = serde_json::from_str(&stdout).expect("stdout is one JSON document");
    (
        output.status.code().expect("process exited with a code"),
        value,
        stderr,
    )
}

fn diagnostics_of<'a>(value: &'a Value, code: &str) -> Vec<&'a Value> {
    value["diagnostics"]
        .as_array()
        .expect("diagnostics array")
        .iter()
        .filter(|record| record["code"] == code)
        .collect()
}

fn find_record<'a>(value: &'a Value, code: &str) -> &'a Value {
    let matches = diagnostics_of(value, code);
    assert_eq!(
        matches.len(),
        1,
        "expected exactly one {code} record, got {matches:?}"
    );
    matches[0]
}

#[test]
fn valid_lldp_package_passes_with_exact_json_and_default_output() {
    let expected = repo_path("samples/open-parser/lldp/expected/campus-lldp.topo.json");
    let bytes = fs::read(&expected).expect("campus-lldp expected fixture exists");
    assert_eq!(bytes.len(), 1_303);
    assert_eq!(bytes.iter().filter(|byte| **byte == b'\n').count(), 65);
    assert_eq!(sha256_hex(&bytes), CAMPUS_SHA256);

    let (code, value, stderr) = check_json(&expected, &[]);
    assert_eq!(code, 0);
    assert!(
        stderr.is_empty(),
        "stderr must be empty for --json: {stderr:?}"
    );
    assert_eq!(
        value,
        json!({
            "ok": true,
            "summary": {
                "total_count": 0,
                "omitted_count": 0,
                "error_count": 0,
                "warning_count": 0,
                "info_count": 0,
                "counts_by_code": {},
                "error_summary": null
            },
            "diagnostics": []
        })
    );

    let output = check_command(&expected)
        .output()
        .expect("easytopo binary executes");
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "errors=0 warnings=0\n"
    );

    let temp = TempDir::new().unwrap();
    let spaced = temp.path().join("campus lldp sample.topo.json");
    fs::write(&spaced, &bytes).unwrap();
    let before = fs::read(&spaced).unwrap();
    let (code, value, _) = check_json(&spaced, &[]);
    assert_eq!(code, 0);
    assert_eq!(value["ok"], true);
    assert_eq!(
        fs::read(&spaced).unwrap(),
        before,
        "input must stay read-only"
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_path_argument_is_treated_as_file_path() {
    use std::os::unix::ffi::OsStringExt;

    let expected = repo_path("samples/open-parser/lldp/expected/campus-lldp.topo.json");
    let bytes = fs::read(&expected).unwrap();
    let temp = TempDir::new().unwrap();
    let name = OsString::from_vec(b"campus-\xff.topo.json".to_vec());
    let path = temp.path().join(name);
    let writable = fs::write(&path, &bytes).is_ok();
    let output = Command::new(BIN)
        .arg("package")
        .arg("check")
        .arg(&path)
        .arg("--json")
        .output()
        .unwrap();
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    if writable {
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(value["ok"], true);
        assert!(output.stderr.is_empty());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    } else {
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(value["ok"], false);
        assert_eq!(value["summary"]["counts_by_code"]["E_IO"], 1);
        let record = &value["diagnostics"][0];
        assert_eq!(record["code"], "E_IO");
        assert!(record.get("pointer").is_none());
        assert!(record["entry"]
            .as_str()
            .unwrap()
            .starts_with("stage=file-read,path="));
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn broken_target_reports_ref_and_isolated_then_repairs() {
    let broken = repo_path("samples/open-parser/lldp/expected/broken-target.topo.json");
    let broken_bytes = fs::read(&broken).unwrap();

    let (code, value, stderr) = check_json(&broken, &[]);
    assert_eq!(code, 1);
    assert!(
        stderr.is_empty(),
        "stderr must be empty for --json: {stderr:?}"
    );
    assert_eq!(value["ok"], false);
    assert_eq!(value["summary"]["total_count"], 2);
    assert_eq!(value["summary"]["omitted_count"], 0);
    assert_eq!(value["summary"]["error_count"], 1);
    assert_eq!(value["summary"]["warning_count"], 1);
    assert_eq!(value["summary"]["info_count"], 0);
    assert_eq!(
        value["summary"]["counts_by_code"],
        json!({"E_REF": 1, "W_ISOLATED": 1})
    );
    assert_eq!(value["diagnostics"].as_array().unwrap().len(), 2);

    let reference = find_record(&value, "E_REF");
    assert_eq!(reference["severity"], "error");
    assert_eq!(
        reference["message"],
        "link \"lldp-556ab3c7ff21893d\" references missing target_port port \"CORE-01:GE9_9_9\""
    );
    assert_eq!(reference["pointer"], "/links/0/target_port");
    assert_eq!(reference["entry"], "CORE-01:GE9_9_9");
    assert_eq!(reference["entity_id"], "lldp-556ab3c7ff21893d");
    assert_eq!(reference["line"], 38);
    assert_eq!(reference["column"], 22);

    let isolated = find_record(&value, "W_ISOLATED");
    assert_eq!(isolated["severity"], "warning");
    assert_eq!(isolated["pointer"], "/nodes/1");
    assert_eq!(isolated["entry"], "links=0");
    assert_eq!(isolated["entity_id"], "CORE-01");
    assert_eq!(isolated["line"], 13);
    assert_eq!(isolated["column"], 5);

    let summary = value["summary"]["error_summary"]
        .as_str()
        .expect("error summary present");
    assert!(
        summary.starts_with("1 error(s); first E_REF at /links/0/target_port: "),
        "unexpected error summary: {summary}"
    );

    let output = check_command(&broken)
        .output()
        .expect("easytopo binary executes");
    assert_eq!(output.status.code(), Some(1));
    let lines: Vec<&str> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(lines.len(), 2);
    let codes: BTreeSet<String> = lines
        .iter()
        .map(|line| {
            let record: Value = serde_json::from_str(line).unwrap();
            record["code"].as_str().unwrap().to_owned()
        })
        .collect();
    assert_eq!(
        codes,
        BTreeSet::from(["E_REF".to_owned(), "W_ISOLATED".to_owned()])
    );
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "errors=1 warnings=1\n"
    );

    let temp = TempDir::new().unwrap();
    let fixed_path = temp.path().join("campus-lldp-fixed.topo.json");
    let fixed_text = String::from_utf8(broken_bytes)
        .unwrap()
        .replace("CORE-01:GE9_9_9", "CORE-01:GE1_0_1");
    assert_ne!(
        fixed_text,
        String::from_utf8(fs::read(&broken).unwrap()).unwrap()
    );
    fs::write(&fixed_path, fixed_text).unwrap();
    let before = fs::read(&fixed_path).unwrap();
    let (code, value, _) = check_json(&fixed_path, &[]);
    assert_eq!(code, 0);
    assert_eq!(value["ok"], true);
    assert_eq!(value["summary"]["total_count"], 0);
    assert_eq!(fs::read(&fixed_path).unwrap(), before);
}

#[test]
fn warnings_and_strict_only_change_verdict_and_exit_code() {
    let temp = TempDir::new().unwrap();
    let loop_path = temp.path().join("loop.topo.json");
    let loop_package = json!({
        "schema_version": "1.0",
        "network_id": "loop",
        "name": "Loop",
        "nodes": [
            {"id": "ACC-01", "name": "ACC-01", "layers": ["physical"]}
        ],
        "ports": [
            {"id": "ACC-01:GE0_0_1", "node_id": "ACC-01", "name": "GE0/0/1"},
            {"id": "ACC-01:GE0_0_2", "node_id": "ACC-01", "name": "GE0/0/2"}
        ],
        "links": [
            {
                "id": "l1",
                "layer": "physical",
                "source_port": "ACC-01:GE0_0_1",
                "target_port": "ACC-01:GE0_0_2",
                "direction": "both"
            }
        ]
    });
    fs::write(
        &loop_path,
        serde_json::to_vec_pretty(&loop_package).unwrap(),
    )
    .unwrap();

    let (code, default_value, _) = check_json(&loop_path, &[]);
    assert_eq!(code, 0);
    assert_eq!(default_value["ok"], true);
    assert_eq!(default_value["summary"]["error_count"], 0);
    assert_eq!(default_value["summary"]["warning_count"], 1);
    assert_eq!(default_value["summary"]["total_count"], 1);
    assert_eq!(
        default_value["summary"]["counts_by_code"],
        json!({"W_LOOP": 1})
    );
    let warning = find_record(&default_value, "W_LOOP");
    assert_eq!(warning["severity"], "warning");
    assert_eq!(warning["pointer"], "/links/0/target_port");
    assert_eq!(warning["entry"], "ACC-01:GE0_0_1->ACC-01:GE0_0_2");
    assert_eq!(warning["entity_id"], "l1");

    let (strict_code, strict_value, strict_stderr) = check_json(&loop_path, &["--strict"]);
    assert_eq!(strict_code, 1);
    assert!(strict_stderr.is_empty());
    assert_eq!(strict_value["ok"], false);
    assert_eq!(
        strict_value["summary"], default_value["summary"],
        "strict must not change diagnostics or counts"
    );
    assert_eq!(
        strict_value["diagnostics"], default_value["diagnostics"],
        "strict must not change diagnostic records"
    );

    let default_plain = check_command(&loop_path).output().unwrap();
    let strict_plain = check_command(&loop_path).arg("--strict").output().unwrap();
    assert_eq!(default_plain.status.code(), Some(0));
    assert_eq!(strict_plain.status.code(), Some(1));
    assert_eq!(default_plain.stdout, strict_plain.stdout);
    assert_eq!(
        String::from_utf8(default_plain.stderr).unwrap(),
        "errors=0 warnings=1\n"
    );
    assert_eq!(
        String::from_utf8(strict_plain.stderr).unwrap(),
        "errors=0 warnings=1\n"
    );

    let broken = repo_path("samples/open-parser/lldp/expected/broken-target.topo.json");
    let (plain_code, plain_value, _) = check_json(&broken, &[]);
    let (strict_code, strict_value, _) = check_json(&broken, &["--strict"]);
    assert_eq!(plain_code, 1);
    assert_eq!(strict_code, 1);
    assert_eq!(plain_value, strict_value);
}

#[test]
fn invalid_fixtures_report_manifest_and_top_core_locations() {
    let manifest_path = repo_path("fixtures/invalid/manifest.json");
    let manifest: Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).expect("manifest JSON");
    let cases = manifest["cases"].as_array().expect("manifest cases");
    assert_eq!(cases.len(), 15);

    for case in cases {
        let file = case["file"].as_str().unwrap();
        let fixture = repo_path(&format!("fixtures/invalid/{file}"));
        let before = fs::read(&fixture).unwrap();
        let (code, value, stderr) = check_json(&fixture, &[]);
        assert_eq!(code, 1, "{file}");
        assert!(stderr.is_empty(), "{file}: {stderr:?}");
        assert_eq!(value["ok"], false, "{file}");
        assert!(
            value["summary"]["error_count"].as_u64().unwrap() >= 1,
            "{file}"
        );

        for expected_code in case["expected_codes"].as_array().unwrap() {
            let expected_code = expected_code.as_str().unwrap();
            assert!(
                value["summary"]["counts_by_code"][expected_code]
                    .as_u64()
                    .unwrap_or(0)
                    >= 1,
                "{file}: missing expected code {expected_code}"
            );
            assert!(
                value["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|record| record["code"] == expected_code),
                "{file}: expected code {expected_code} not in retained diagnostics"
            );
        }
        if let Some(pointer) = case.get("pointer") {
            let expected_pointer = pointer.as_str().unwrap();
            let matching = value["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .find(|record| {
                    record.get("pointer").and_then(Value::as_str) == Some(expected_pointer)
                });
            assert!(
                matching.is_some(),
                "{file}: expected pointer {expected_pointer:?}, got {:#?}",
                value["diagnostics"]
            );
        }
        if let Some(entry) = case.get("entry") {
            let expected_entry = entry.as_str().unwrap();
            assert!(
                value["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|record| record.get("entry").and_then(Value::as_str)
                        == Some(expected_entry)),
                "{file}: expected entry {expected_entry:?}, got {:#?}",
                value["diagnostics"]
            );
        }
        if let Some(offset) = case.get("byte_offset") {
            let expected_fragment = format!("byte_offset={}", offset.as_u64().unwrap());
            assert!(
                value["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|record| {
                        record
                            .get("entry")
                            .and_then(Value::as_str)
                            .is_some_and(|entry| entry.contains(&expected_fragment))
                    }),
                "{file}: expected entry containing {expected_fragment:?}, got {:#?}",
                value["diagnostics"]
            );
        }
        assert_eq!(
            fs::read(&fixture).unwrap(),
            before,
            "{file}: input modified"
        );
    }

    let expectations: [FixtureExpectation; 15] = [
        FixtureExpectation {
            file: "duplicate-key.json",
            code: "E_DUP",
            pointer: "/network_id",
            entry: Some("/network_id"),
            line: 1,
            column: 42,
        },
        FixtureExpectation {
            file: "duplicate-id.json",
            code: "E_DUP",
            pointer: "/ports/1/id",
            entry: Some("/ports/0/id"),
            line: 11,
            column: 12,
        },
        FixtureExpectation {
            file: "missing-endpoint.json",
            code: "E_REF",
            pointer: "/links/1/target_port",
            entry: Some("missing"),
            line: 15,
            column: 75,
        },
        FixtureExpectation {
            file: "invalid-layer.json",
            code: "E_SCHEMA",
            pointer: "/nodes/0/layers/1",
            entry: Some("enum=physical,l2,l3"),
            line: 6,
            column: 59,
        },
        FixtureExpectation {
            file: "group-cycle.json",
            code: "E_GROUP",
            pointer: "/groups/0/parent_id",
            entry: Some("cycle=g1 -> g2 -> g1"),
            line: 6,
            column: 50,
        },
        FixtureExpectation {
            file: "unknown-version.json",
            code: "E_VERSION",
            pointer: "/schema_version",
            entry: Some("encountered=2.0,supported=1.0"),
            line: 1,
            column: 19,
        },
        FixtureExpectation {
            file: "same-port-self-loop.json",
            code: "E_ENDPOINT",
            pointer: "/links/0/target_port",
            entry: Some("p1"),
            line: 12,
            column: 75,
        },
        FixtureExpectation {
            file: "invalid-utf8.bin",
            code: "E_JSON",
            pointer: "",
            entry: Some("stage=decode,byte_offset=52"),
            line: 1,
            column: 53,
        },
        FixtureExpectation {
            file: "bom.bin",
            code: "E_JSON",
            pointer: "",
            entry: Some("stage=decode,byte_offset=0"),
            line: 1,
            column: 1,
        },
        FixtureExpectation {
            file: "entity-id-trailing-lf.json",
            code: "E_SCHEMA",
            pointer: "/groups/0/id",
            entry: Some("pattern=^[A-Za-z0-9][A-Za-z0-9._:-]*$,maxLength=128"),
            line: 6,
            column: 12,
        },
        FixtureExpectation {
            file: "extension-namespace-trailing-lf.json",
            code: "E_SCHEMA",
            pointer: "/extensions/com.example\n",
            entry: Some("maxLength=128,pattern=reverse-domain"),
            line: 9,
            column: 5,
        },
        FixtureExpectation {
            file: "multiple-roots.json",
            code: "E_JSON",
            pointer: "",
            entry: Some("{\"schema_version\":\"1.0\"}\n"),
            line: 1,
            column: 26,
        },
        FixtureExpectation {
            file: "number-overflow.json",
            code: "E_JSON",
            pointer: "/extensions/com.example.number/value",
            entry: None,
            line: 1,
            column: 158,
        },
        FixtureExpectation {
            file: "unknown-field.json",
            code: "E_SCHEMA",
            pointer: "/vendor",
            entry: Some("unknown=vendor"),
            line: 1,
            column: 110,
        },
        FixtureExpectation {
            file: "reverse-support.json",
            code: "E_LAYER",
            pointer: "/links/1/supports/0",
            entry: Some("l2(physical)->l1(physical)"),
            line: 14,
            column: 115,
        },
    ];

    for FixtureExpectation {
        file,
        code,
        pointer,
        entry,
        line,
        column,
    } in expectations
    {
        let fixture = repo_path(&format!("fixtures/invalid/{file}"));
        let (exit_code, value, _) = check_json(&fixture, &[]);
        assert_eq!(exit_code, 1, "{file}");
        let record = find_record(&value, code);
        assert_eq!(record["pointer"], pointer, "{file}");
        assert_eq!(record["line"], line, "{file}");
        assert_eq!(record["column"], column, "{file}");
        if let Some(entry) = entry {
            assert_eq!(record["entry"], entry, "{file}");
        } else {
            assert!(
                record.get("entry").is_none(),
                "{file}: entry must be omitted: {record:?}"
            );
        }
        match file {
            "duplicate-id.json" => {
                assert_eq!(record["entity_id"], "p1");
                assert_eq!(value["summary"]["warning_count"], 0);
            }
            "missing-endpoint.json" => assert_eq!(record["entity_id"], "l2"),
            "group-cycle.json" => {
                assert_eq!(record["entity_id"], "g1");
                assert_eq!(value["summary"]["error_count"], 1);
            }
            "same-port-self-loop.json" => assert_eq!(record["entity_id"], "l1"),
            "reverse-support.json" => {
                assert_eq!(record["entity_id"], "l2");
                assert_eq!(value["summary"]["warning_count"], 2);
                assert_eq!(value["summary"]["counts_by_code"]["W_LOOP"], 2);
            }
            "bom.bin" | "invalid-utf8.bin" | "multiple-roots.json" => {
                assert_eq!(
                    record["pointer"], "",
                    "{file}: root pointer is an empty string"
                );
            }
            _ => {}
        }
    }
}

#[test]
fn json_depth_over_limit_reports_limit_with_depth_entry() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("nested-depth.topo.json");
    let mut nested = String::new();
    for _ in 0..64 {
        nested.push_str("{\"a\":");
    }
    nested.push_str("null");
    for _ in 0..64 {
        nested.push('}');
    }
    fs::write(&path, &nested).unwrap();
    let before = fs::read(&path).unwrap();

    let (code, value, stderr) = check_json(&path, &[]);
    assert_eq!(code, 1);
    assert!(
        stderr.is_empty(),
        "stderr must be empty for --json: {stderr:?}"
    );
    assert_eq!(value["ok"], false);
    assert_eq!(value["summary"]["total_count"], 1);
    assert_eq!(value["summary"]["omitted_count"], 0);
    assert_eq!(value["summary"]["error_count"], 1);
    assert_eq!(value["summary"]["warning_count"], 0);
    assert_eq!(value["summary"]["counts_by_code"], json!({"E_LIMIT": 1}));
    let record = find_record(&value, "E_LIMIT");
    assert_eq!(record["severity"], "error");
    assert_eq!(
        record["message"],
        "JSON nesting depth 65 exceeds the limit of 64; reduce nesting before retrying"
    );
    let expected_pointer = "/a".repeat(64);
    assert_eq!(record["pointer"].as_str(), Some(expected_pointer.as_str()));
    assert_eq!(record["entry"], "stage=json,json_depth=65,limit=64");
    assert_eq!(record["line"], 1);
    assert!(record["column"].as_u64().is_some());
    assert!(record.get("entity_id").is_none());
    assert_eq!(fs::read(&path).unwrap(), before);

    let output = check_command(&path).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(lines.len(), 1);
    let plain: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(plain["code"], "E_LIMIT");
    assert_eq!(plain["entry"], "stage=json,json_depth=65,limit=64");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "errors=1 warnings=0\n"
    );
}

#[test]
fn truncation_keeps_exact_totals_and_first_error_summary() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("many-diagnostics.topo.json");
    let mut nodes = Vec::with_capacity(1_200);
    nodes.push(json!({"id": "n0", "name": "N0", "layers": ["physical"]}));
    for index in 1..1_200 {
        nodes.push(json!({
            "id": format!("n{index}"),
            "name": format!("N{index}"),
            "layers": ["physical"]
        }));
    }
    let nodes_json = serde_json::to_string(&nodes).unwrap();
    let package = format!(
        concat!(
            "{{\"schema_version\":\"1.0\",\"network_id\":\"many-diagnostics\",",
            "\"name\":\"Many diagnostics\",\"nodes\":{},",
            "\"ports\":[{{\"id\":\"p0\",\"node_id\":\"n0\",\"name\":\"P0\"}}],",
            "\"links\":[{{\"id\":\"l1\",\"layer\":\"physical\",\"source_port\":\"p0\",",
            "\"target_port\":\"missing\",\"direction\":\"both\"}}]}}"
        ),
        nodes_json
    );
    fs::write(&path, package).unwrap();

    let (code, value, stderr) = check_json(&path, &[]);
    assert_eq!(code, 1);
    assert!(stderr.is_empty());
    assert_eq!(value["ok"], false);
    let summary = &value["summary"];
    assert_eq!(summary["total_count"], 1_200);
    assert_eq!(summary["error_count"], 1);
    assert_eq!(summary["warning_count"], 1_199);
    assert_eq!(summary["info_count"], 0);
    assert_eq!(summary["counts_by_code"]["E_REF"], 1);
    assert_eq!(summary["counts_by_code"]["W_ISOLATED"], 1_199);
    assert_eq!(summary["omitted_count"], 200);

    let diagnostics = value["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1_000);
    let retained_codes: BTreeSet<&str> = diagnostics
        .iter()
        .map(|record| record["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        retained_codes,
        BTreeSet::from(["W_ISOLATED"]),
        "the trailing E_REF detail must be truncated behind earlier warnings"
    );
    assert!(diagnostics_of(&value, "E_REF").is_empty());
    let error_summary = summary["error_summary"].as_str().unwrap();
    assert!(
        error_summary.starts_with("1 error(s); first E_REF at /links/0/target_port: "),
        "unexpected error summary: {error_summary}"
    );
    assert!(error_summary.contains("missing"));

    let plain = check_command(&path).output().unwrap();
    assert_eq!(plain.status.code(), Some(1));
    let plain_stdout = String::from_utf8(plain.stdout.clone()).unwrap();
    assert!(
        plain_stdout.ends_with('\n') && !plain_stdout.ends_with("\n\n"),
        "JSONL output must end with one LF"
    );
    let plain_lines: Vec<&str> = plain_stdout.lines().collect();
    assert_eq!(plain_lines.len(), 1_000);
    for line in &plain_lines {
        let record: Value = serde_json::from_str(line).expect("JSONL record parses");
        assert_eq!(record["code"], "W_ISOLATED");
    }
    assert_eq!(
        String::from_utf8(plain.stderr.clone()).unwrap(),
        "errors=1 warnings=1199\n"
    );
    let repeat = check_command(&path).output().unwrap();
    assert_eq!(repeat.status.code(), Some(1));
    assert_eq!(repeat.stdout, plain.stdout);
    assert_eq!(repeat.stderr, plain.stderr);
}

#[test]
fn io_failures_exit_2_without_pointer_and_usage_errors_use_stderr() {
    let temp = TempDir::new().unwrap();
    let missing = temp.path().join("does-not-exist.topo.json");
    let (code, value, stderr) = check_json(&missing, &[]);
    assert_eq!(code, 2);
    assert!(
        stderr.is_empty(),
        "E_IO --json stderr must stay empty: {stderr:?}"
    );
    assert_eq!(value["ok"], false);
    assert_eq!(value["summary"]["total_count"], 1);
    assert_eq!(value["summary"]["error_count"], 1);
    assert_eq!(value["summary"]["warning_count"], 0);
    assert_eq!(value["summary"]["counts_by_code"], json!({"E_IO": 1}));
    let record = find_record(&value, "E_IO");
    assert_eq!(record["severity"], "error");
    assert!(
        record.get("pointer").is_none(),
        "E_IO must not carry a pointer: {record:?}"
    );
    let entry = record["entry"].as_str().expect("E_IO entry");
    assert!(
        entry.starts_with("stage=file-read,path="),
        "unexpected E_IO entry: {entry}"
    );
    assert!(entry.contains("does-not-exist.topo.json"));
    let summary = value["summary"]["error_summary"].as_str().unwrap();
    assert!(
        summary.starts_with("1 error(s); first E_IO at stage=file-read,path="),
        "unexpected error summary: {summary}"
    );

    let output = check_command(&missing).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let lines: Vec<&str> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(lines.len(), 1);
    let plain: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(plain["code"], "E_IO");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "errors=1 warnings=0\n"
    );

    let (dir_code, dir_value, dir_stderr) = check_json(temp.path(), &[]);
    assert_eq!(dir_code, 2);
    assert!(dir_stderr.is_empty());
    let dir_record = find_record(&dir_value, "E_IO");
    assert!(dir_record.get("pointer").is_none());
    assert!(dir_record["entry"]
        .as_str()
        .unwrap()
        .starts_with("stage=file-read,path="));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let unreadable = temp.path().join("no-read.topo.json");
        fs::write(&unreadable, b"{}").unwrap();
        fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::File::open(&unreadable).is_err() {
            let (unreadable_code, value, stderr) = check_json(&unreadable, &[]);
            assert_eq!(unreadable_code, 2);
            assert!(stderr.is_empty());
            find_record(&value, "E_IO");
        }
        fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o600)).unwrap();
    }

    let valid = repo_path("samples/open-parser/lldp/expected/campus-lldp.topo.json");
    let valid_text = valid.to_string_lossy().into_owned();
    let usage_cases: Vec<Vec<&OsStr>> = vec![
        vec![],
        vec![OsStr::new("package")],
        vec![OsStr::new("package"), OsStr::new("check")],
        vec![
            OsStr::new("package"),
            OsStr::new("preview"),
            OsStr::new(&valid_text),
        ],
        vec![
            OsStr::new("package"),
            OsStr::new("check"),
            OsStr::new(&valid_text),
            OsStr::new("--strict=true"),
        ],
        vec![
            OsStr::new("package"),
            OsStr::new("check"),
            OsStr::new(&valid_text),
            OsStr::new("--json=true"),
        ],
        vec![
            OsStr::new("package"),
            OsStr::new("check"),
            OsStr::new(&valid_text),
            OsStr::new("--unknown"),
        ],
        vec![
            OsStr::new("package"),
            OsStr::new("check"),
            OsStr::new(&valid_text),
            OsStr::new("extra.topo.json"),
        ],
        vec![
            OsStr::new("package"),
            OsStr::new("check"),
            OsStr::new("--json"),
            OsStr::new("--strict"),
        ],
    ];
    for args in usage_cases {
        let output = Command::new(BIN).args(&args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(
            output.stdout.is_empty(),
            "usage errors must not write stdout"
        );
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains("用法: easytopo package check <path> [--json] [--strict]"),
            "missing usage text for {args:?}: {stderr:?}"
        );
    }

    let isolated = TempDir::new().unwrap();
    let copy = isolated.path().join("campus-lldp.topo.json");
    fs::copy(&valid, &copy).unwrap();
    let before = fs::read(&copy).unwrap();
    let names_before: BTreeSet<OsString> = fs::read_dir(isolated.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(check_json(&copy, &[]).0, 0);
    assert_eq!(
        check_command(&copy).output().unwrap().status.code(),
        Some(0)
    );
    let names_after: BTreeSet<OsString> = fs::read_dir(isolated.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names_before, names_after);
    assert_eq!(fs::read(&copy).unwrap(), before);
}

fn python_binary() -> String {
    for candidate in ["python3", "python"] {
        if Command::new(candidate)
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
        {
            return candidate.to_owned();
        }
    }
    panic!("python3 is required to run the D0.2 LLDP reference converter tests");
}

fn converter_command(python: &str, optimize: bool) -> Command {
    let mut command = Command::new(python);
    command.arg("-B");
    if optimize {
        command.arg("-O");
    }
    command.env("PYTHONIOENCODING", "utf-8");
    command.env("PYTHONDONTWRITEBYTECODE", "1");
    command
}

fn run_converter(python: &str, csv: &Path, output: &Path, optimize: bool) -> Output {
    converter_command(python, optimize)
        .arg(repo_path("samples/open-parser/lldp/lldp_to_package.py"))
        .arg(csv)
        .arg(output)
        .output()
        .expect("python reference converter executes")
}

fn converter_diagnostic(stderr: &[u8]) -> Value {
    let text = std::str::from_utf8(stderr).expect("converter stderr is UTF-8");
    assert!(!text.contains("Traceback"), "no traceback allowed: {text}");
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "converter errors must be exactly one JSON line: {text:?}"
    );
    serde_json::from_str(lines[0]).expect("diagnostic is valid JSON")
}

fn assert_no_temp_files(directory: &Path) {
    let leftovers: Vec<OsString> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| {
            name.to_string_lossy().starts_with(".lldp-") && name.to_string_lossy().ends_with(".tmp")
        })
        .collect();
    assert!(
        leftovers.is_empty(),
        "temporary files left behind: {leftovers:?}"
    );
}

#[test]
fn lldp_converter_matches_expected_snapshots_and_variants() {
    let python = python_binary();
    let temp = TempDir::new().unwrap();
    let script = repo_path("samples/open-parser/lldp/lldp_to_package.py");
    let csv = repo_path("samples/open-parser/lldp/lldp_neighbors.csv");

    let output_a = temp.path().join("campus-a.topo.json");
    let output_b = temp.path().join("campus-b.topo.json");
    let result = run_converter(&python, &csv, &output_a, false);
    assert_eq!(result.status.code(), Some(0), "{:?}", result.stderr);
    assert!(result.stdout.is_empty());
    assert!(result.stderr.is_empty());
    let campus_expected = fs::read(repo_path(
        "samples/open-parser/lldp/expected/campus-lldp.topo.json",
    ))
    .unwrap();
    let campus_bytes = fs::read(&output_a).unwrap();
    assert_eq!(campus_bytes, campus_expected);
    assert_eq!(campus_bytes.len(), 1_303);
    assert_eq!(
        campus_bytes.iter().filter(|byte| **byte == b'\n').count(),
        65
    );
    assert_eq!(sha256_hex(&campus_bytes), CAMPUS_SHA256);
    assert!(run_converter(&python, &csv, &output_b, false)
        .status
        .success());
    assert_eq!(
        fs::read(&output_b).unwrap(),
        campus_bytes,
        "repeat conversion must be byte-identical"
    );

    let campus: Value = serde_json::from_slice(&campus_bytes).unwrap();
    assert_eq!(campus["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(campus["ports"].as_array().unwrap().len(), 2);
    assert_eq!(campus["links"].as_array().unwrap().len(), 1);
    let link = &campus["links"][0];
    assert_eq!(link["id"], "lldp-556ab3c7ff21893d");
    assert_eq!(link["direction"], "both");
    assert_eq!(
        BTreeSet::from([
            link["source_port"].as_str().unwrap(),
            link["target_port"].as_str().unwrap()
        ]),
        BTreeSet::from(["ACC-01:GE0_0_48", "CORE-01:GE1_0_1"])
    );
    let evidence = &link["extensions"]["org.easytopo.evidence"];
    assert_eq!(evidence["state"], "confirmed");
    assert_eq!(evidence["sides"], json!(["a", "b"]));
    assert_eq!(
        evidence["sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|source| (
                source["file"].as_str().unwrap(),
                source["line"].as_u64().unwrap()
            ))
            .collect::<Vec<_>>(),
        vec![("lldp_neighbors.csv", 2), ("lldp_neighbors.csv", 3)]
    );
    let (code, value, _) = check_json(&output_a, &[]);
    assert_eq!(code, 0);
    assert_eq!(value["summary"]["total_count"], 0);
    assert_eq!(
        script,
        repo_path("samples/open-parser/lldp/lldp_to_package.py")
    );

    let duplicate_out = temp.path().join("duplicate.topo.json");
    let duplicate_csv = repo_path("samples/open-parser/lldp/inputs/duplicate-sources.csv");
    assert!(
        run_converter(&python, &duplicate_csv, &duplicate_out, false)
            .status
            .success()
    );
    let duplicate_expected = fs::read(repo_path(
        "samples/open-parser/lldp/expected/duplicate-sources.topo.json",
    ))
    .unwrap();
    assert_eq!(fs::read(&duplicate_out).unwrap(), duplicate_expected);
    let duplicate: Value = serde_json::from_slice(&duplicate_expected).unwrap();
    assert_eq!(duplicate["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(duplicate["ports"].as_array().unwrap().len(), 2);
    assert_eq!(duplicate["links"].as_array().unwrap().len(), 1);
    assert_eq!(duplicate["links"][0]["id"], "lldp-556ab3c7ff21893d");
    let sources = duplicate["links"][0]["extensions"]["org.easytopo.evidence"]["sources"]
        .as_array()
        .unwrap();
    assert_eq!(sources.len(), 4);
    assert_eq!(
        sources
            .iter()
            .map(|source| source["line"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![2, 3, 4, 5]
    );

    let parallel_out = temp.path().join("parallel.topo.json");
    let parallel_csv = repo_path("samples/open-parser/lldp/inputs/parallel.csv");
    assert!(run_converter(&python, &parallel_csv, &parallel_out, false)
        .status
        .success());
    let parallel_expected = fs::read(repo_path(
        "samples/open-parser/lldp/expected/parallel.topo.json",
    ))
    .unwrap();
    assert_eq!(fs::read(&parallel_out).unwrap(), parallel_expected);
    let parallel: Value = serde_json::from_slice(&parallel_expected).unwrap();
    assert_eq!(parallel["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(parallel["ports"].as_array().unwrap().len(), 4);
    assert_eq!(parallel["links"].as_array().unwrap().len(), 2);
    let parallel_ids: BTreeSet<&str> = parallel["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| link["id"].as_str().unwrap())
        .collect();
    assert_eq!(parallel_ids.len(), 2);
    assert!(parallel_ids.contains("lldp-e4eb31764fde6167"));
    assert!(parallel_ids.contains("lldp-556ab3c7ff21893d"));
    assert_eq!(check_json(&parallel_out, &[]).0, 0);

    let conflict_out = temp.path().join("conflict.topo.json");
    let conflict_csv = repo_path("samples/open-parser/lldp/inputs/port-id-conflict.csv");
    assert!(run_converter(&python, &conflict_csv, &conflict_out, false)
        .status
        .success());
    let conflict_expected = fs::read(repo_path(
        "samples/open-parser/lldp/expected/port-id-conflict.topo.json",
    ))
    .unwrap();
    assert_eq!(fs::read(&conflict_out).unwrap(), conflict_expected);
    let conflict: Value = serde_json::from_slice(&conflict_expected).unwrap();
    let port_ids: BTreeMap<(String, String), String> = conflict["ports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|port| {
            (
                (
                    port["node_id"].as_str().unwrap().to_owned(),
                    port["name"].as_str().unwrap().to_owned(),
                ),
                port["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        port_ids,
        BTreeMap::from([
            (
                ("ACC-01".to_owned(), "GE0/0/1".to_owned()),
                "ACC-01:GE0_0_1".to_owned()
            ),
            (
                ("ACC-01".to_owned(), "GE0_0_1".to_owned()),
                "ACC-01:GE0_0_1.2".to_owned()
            ),
            (
                ("ACC-01".to_owned(), "GE0_0_1.2".to_owned()),
                "ACC-01:GE0_0_1.2.2".to_owned()
            ),
            (
                ("CORE-01".to_owned(), "GE1/0/1".to_owned()),
                "CORE-01:GE1_0_1".to_owned()
            ),
        ])
    );
    let conflict_endpoints: BTreeSet<(String, String)> = conflict["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| {
            (
                link["source_port"].as_str().unwrap().to_owned(),
                link["target_port"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        conflict_endpoints,
        BTreeSet::from([
            ("ACC-01:GE0_0_1".to_owned(), "CORE-01:GE1_0_1".to_owned()),
            ("ACC-01:GE0_0_1.2".to_owned(), "CORE-01:GE1_0_1".to_owned()),
            (
                "ACC-01:GE0_0_1.2.2".to_owned(),
                "CORE-01:GE1_0_1".to_owned()
            ),
        ])
    );
    assert_eq!(check_json(&conflict_out, &[]).0, 0);

    let shuffled_csv = temp.path().join("port-id-conflict-shuffled.csv");
    fs::write(
        &shuffled_csv,
        "local_device,local_port,remote_device,remote_port\n\
         ACC-01,GE0_0_1.2,CORE-01,GE1/0/1\n\
         ACC-01,GE0/0/1,CORE-01,GE1/0/1\n\
         ACC-01,GE0_0_1,CORE-01,GE1/0/1\n",
    )
    .unwrap();
    let shuffled_out = temp.path().join("conflict-shuffled.topo.json");
    assert!(run_converter(&python, &shuffled_csv, &shuffled_out, false)
        .status
        .success());
    let shuffled: Value = serde_json::from_slice(&fs::read(&shuffled_out).unwrap()).unwrap();
    let shuffled_port_ids: BTreeMap<(String, String), String> = shuffled["ports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|port| {
            (
                (
                    port["node_id"].as_str().unwrap().to_owned(),
                    port["name"].as_str().unwrap().to_owned(),
                ),
                port["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        shuffled_port_ids, port_ids,
        "port IDs must not depend on row order"
    );
    let shuffled_endpoints: BTreeSet<(String, String)> = shuffled["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| {
            (
                link["source_port"].as_str().unwrap().to_owned(),
                link["target_port"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(shuffled_endpoints, conflict_endpoints);
    let shuffled_link_ids: BTreeSet<&str> = shuffled["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| link["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        shuffled_link_ids,
        conflict["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|link| link["id"].as_str().unwrap())
            .collect::<BTreeSet<_>>()
    );
    assert_eq!(check_json(&shuffled_out, &[]).0, 0);
}

#[test]
fn lldp_converter_errors_are_atomic_and_match_diagnostics() {
    let python = python_binary();
    let temp = TempDir::new().unwrap();
    let work = temp.path();
    let keep = work.join("keep.topo.json");
    let old_bytes = b"{\"old\": true}\n";
    fs::write(&keep, old_bytes).unwrap();

    let write_csv = |name: &str, content: &str| -> PathBuf {
        let path = work.join(name);
        fs::write(&path, content).unwrap();
        path
    };
    let header = "local_device,local_port,remote_device,remote_port\n";

    let cases: Vec<(&str, PathBuf, &str)> = vec![
        (
            "P_SELF_ENDPOINT",
            write_csv(
                "self-loop.csv",
                &format!("{header}ACC-01,GE0/0/1,ACC-01,GE0/0/1\n"),
            ),
            "self-loop.csv",
        ),
        ("P_EMPTY_INPUT", write_csv("empty.csv", header), "empty.csv"),
        (
            "P_MISSING_HEADER",
            write_csv(
                "missing-header.csv",
                "local_device,local_port,remote_device\nACC-01,GE0/0/1,CORE-01,GE1/0/1\n",
            ),
            "missing-header.csv",
        ),
        (
            "P_INVALID_ROW",
            write_csv("bad-row.csv", &format!("{header}ACC-01,GE0/0/1,CORE-01\n")),
            "bad-row.csv",
        ),
        (
            "P_CSV",
            write_csv(
                "bad-quote.csv",
                &format!("{header}ACC-01,\"GE0/0/1,CORE-01,GE1/0/1\n"),
            ),
            "bad-quote.csv",
        ),
        (
            "P_CSV",
            write_csv(
                "nul-after-row.csv",
                &format!("{header}ACC-01,GE0/0/48,CORE-01,GE1/0/1\0\n"),
            ),
            "nul-after-row.csv",
        ),
        (
            "P_CSV",
            write_csv(
                "nul-later-row.csv",
                &format!(
                    "{header}ACC-01,GE0/0/48,CORE-01,GE1/0/1\nCORE-01,GE1/0/1,ACC-01,GE0/0/48\0\n"
                ),
            ),
            "nul-later-row.csv",
        ),
        (
            "P_INVALID_ID",
            write_csv(
                "bad-id.csv",
                &format!("{header}ACC 01,GE0/0/1,CORE-01,GE1/0/1\n"),
            ),
            "local_device",
        ),
    ];

    for (expected_code, csv_path, expected_entry) in &cases {
        let mut diagnostics = Vec::new();
        for optimize in [false, true] {
            let result = run_converter(&python, csv_path, &keep, optimize);
            assert_eq!(
                result.status.code(),
                Some(2),
                "{expected_code} optimize={optimize}"
            );
            assert!(result.stdout.is_empty(), "{expected_code}");
            let diagnostic = converter_diagnostic(&result.stderr);
            assert_eq!(diagnostic["code"], *expected_code);
            assert_eq!(diagnostic["severity"], "error");
            assert_eq!(diagnostic["entry"], *expected_entry, "{expected_code}");
            match *expected_code {
                "P_MISSING_HEADER" => assert_eq!(diagnostic["line"], 1),
                "P_SELF_ENDPOINT" | "P_INVALID_ROW" | "P_INVALID_ID" => {
                    assert_eq!(diagnostic["line"], 2);
                }
                "P_CSV" => {
                    assert!(diagnostic.get("line").is_none(), "{expected_code}");
                    if expected_entry.starts_with("nul-") {
                        assert_eq!(
                            diagnostic["message"], "CSV 语法错误: line contains NUL",
                            "{expected_code}"
                        );
                    }
                }
                _ => {}
            }
            assert_eq!(
                fs::read(&keep).unwrap(),
                old_bytes,
                "{expected_code} optimize={optimize}"
            );
            assert_no_temp_files(work);
            diagnostics.push(diagnostic);
        }
        assert_eq!(
            diagnostics[0], diagnostics[1],
            "{expected_code}: python3 -O must match normal mode"
        );
    }

    let partial_empty_csv = write_csv(
        "partial-empty-after-empty-fields.csv",
        &format!("{header}ACC-01,GE0/0/48,CORE-01,GE1/0/1\n,,,\nCORE-01,GE1/0/1,ACC-01,\n"),
    );
    let mut partial_empty_diagnostics = Vec::new();
    for optimize in [false, true] {
        let result = run_converter(&python, &partial_empty_csv, &keep, optimize);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        let diagnostic = converter_diagnostic(&result.stderr);
        assert_eq!(diagnostic["code"], "P_INVALID_ROW");
        assert_eq!(diagnostic["severity"], "error");
        assert_eq!(diagnostic["line"], 4);
        assert_eq!(diagnostic["entry"], "partial-empty-after-empty-fields.csv");
        assert_eq!(fs::read(&keep).unwrap(), old_bytes);
        assert_no_temp_files(work);
        partial_empty_diagnostics.push(diagnostic);
    }
    assert_eq!(
        partial_empty_diagnostics[0], partial_empty_diagnostics[1],
        "P_INVALID_ROW with skipped empty-fields line: python3 -O must match normal mode"
    );

    let invalid_utf8 = work.join("invalid-utf8.csv");
    fs::write(&invalid_utf8, b"\xff\xfe\x00bad").unwrap();
    let result = run_converter(&python, &invalid_utf8, &keep, false);
    assert_eq!(result.status.code(), Some(2));
    let diagnostic = converter_diagnostic(&result.stderr);
    assert_eq!(diagnostic["code"], "P_DECODE");
    assert_eq!(diagnostic["entry"], "invalid-utf8.csv");
    assert!(diagnostic["message"].as_str().unwrap().contains("字节偏移"));
    assert_eq!(fs::read(&keep).unwrap(), old_bytes);

    let missing_input = work.join("nope.csv");
    let result = run_converter(&python, &missing_input, &keep, false);
    assert_eq!(result.status.code(), Some(2));
    let diagnostic = converter_diagnostic(&result.stderr);
    assert_eq!(diagnostic["code"], "P_INPUT_IO");
    assert_eq!(diagnostic["entry"], "nope.csv");
    assert_eq!(fs::read(&keep).unwrap(), old_bytes);

    let valid_csv = write_csv(
        "valid.csv",
        &format!("{header}ACC-01,GE0/0/48,CORE-01,GE1/0/1\nCORE-01,GE1/0/1,ACC-01,GE0/0/48\n"),
    );
    let missing_dir_output = work.join("missing-dir").join("x.topo.json");
    let result = run_converter(&python, &valid_csv, &missing_dir_output, false);
    assert_eq!(result.status.code(), Some(2));
    let diagnostic = converter_diagnostic(&result.stderr);
    assert_eq!(diagnostic["code"], "P_OUTPUT_IO");
    assert_eq!(
        diagnostic["entry"],
        missing_dir_output.to_string_lossy().as_ref()
    );
    assert_eq!(fs::read(&keep).unwrap(), old_bytes);
    assert_no_temp_files(work);

    let directory_output = work.join("output-target-directory");
    fs::create_dir(&directory_output).unwrap();
    let directory_keep = directory_output.join("keep.txt");
    let directory_keep_bytes = b"existing output directory content\n";
    fs::write(&directory_keep, directory_keep_bytes).unwrap();
    let mut directory_diagnostics = Vec::new();
    for optimize in [false, true] {
        let result = run_converter(&python, &valid_csv, &directory_output, optimize);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        let diagnostic = converter_diagnostic(&result.stderr);
        assert_eq!(diagnostic["code"], "P_OUTPUT_IO");
        assert_eq!(
            diagnostic["entry"],
            directory_output.to_string_lossy().as_ref()
        );
        assert_eq!(fs::read(&directory_keep).unwrap(), directory_keep_bytes);
        assert_eq!(fs::read_dir(&directory_output).unwrap().count(), 1);
        assert_no_temp_files(work);
        directory_diagnostics.push(diagnostic);
    }
    assert_eq!(directory_diagnostics[0], directory_diagnostics[1]);
    assert_eq!(fs::read(&keep).unwrap(), old_bytes);

    let long_port = "A".repeat(130);
    let long_port_csv = write_csv(
        "long-port.csv",
        &format!("{header}ACC-01,{long_port},CORE-01,GE1/0/1\n"),
    );
    let result = run_converter(&python, &long_port_csv, &keep, false);
    assert_eq!(result.status.code(), Some(2));
    let diagnostic = converter_diagnostic(&result.stderr);
    assert_eq!(diagnostic["code"], "P_INVALID_ID");
    assert!(diagnostic.get("line").is_none());
    assert_eq!(diagnostic["entry"], format!("ACC-01:{long_port}"));
    assert_eq!(fs::read(&keep).unwrap(), old_bytes);

    let result = converter_command(&python, false)
        .arg(repo_path("samples/open-parser/lldp/lldp_to_package.py"))
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    let diagnostic = converter_diagnostic(&result.stderr);
    assert_eq!(diagnostic["code"], "P_USAGE");

    let loop_csv = write_csv(
        "same-device-loop.csv",
        &format!("{header}ACC-01,GE0/0/1,ACC-01,GE0/0/2\n"),
    );
    let loop_out = work.join("loop.topo.json");
    let loop_run = run_converter(&python, &loop_csv, &loop_out, false);
    assert_eq!(loop_run.status.code(), Some(0), "{:?}", loop_run.stderr);
    assert!(loop_run.stderr.is_empty());
    let loop_bytes = fs::read(&loop_out).unwrap();
    let loop_optimized = work.join("loop-optimized.topo.json");
    let optimized_run = run_converter(&python, &loop_csv, &loop_optimized, true);
    assert_eq!(optimized_run.status.code(), Some(0));
    assert_eq!(fs::read(&loop_optimized).unwrap(), loop_bytes);
    let loop_package: Value = serde_json::from_slice(&loop_bytes).unwrap();
    assert_eq!(loop_package["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(loop_package["ports"].as_array().unwrap().len(), 2);
    assert_eq!(loop_package["links"].as_array().unwrap().len(), 1);
    let (code, value, _) = check_json(&loop_out, &[]);
    assert_eq!(code, 0);
    assert_eq!(value["ok"], true);
    assert_eq!(value["summary"]["error_count"], 0);
    assert_eq!(value["summary"]["warning_count"], 1);
    assert_eq!(value["summary"]["counts_by_code"], json!({"W_LOOP": 1}));
    assert_no_temp_files(work);
}
