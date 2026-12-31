mod common;

use std::fs;
use std::sync::Arc;

use tempfile::tempdir;
use topo_plugin::{
    execute_in_process, validate_wasm_module, ErrorCode, HostFunction, InputLimits, InputSnapshot,
    RunLimits,
};

fn input_file(name: &str, bytes: &[u8]) -> InputSnapshot {
    let directory = tempdir().expect("tempdir");
    let path = directory.path().join(name);
    fs::write(&path, bytes).expect("write input");
    InputSnapshot::from_path(&path, &InputLimits::default()).expect("snapshot")
}

fn execute(
    wat: &str,
    limits: RunLimits,
    cancelled: bool,
) -> Result<topo_plugin::StagedJson, topo_plugin::PluginError> {
    let wasm = wat::parse_str(wat).expect("WAT");
    let input = input_file("sample.txt", b"hello");
    execute_in_process(
        &wasm,
        &input,
        &limits,
        Arc::new(move || cancelled),
        Box::new(|_| {}),
    )
}

fn execute_output(
    output: &[u8],
    limits: RunLimits,
) -> Result<topo_plugin::StagedJson, topo_plugin::PluginError> {
    let wat = format!(
        r#"(module
            (import "et_v1" "emit" (func $emit (param i32 i32) (result i32)))
            (memory (export "memory") 4 4096)
            (data (i32.const 0) "{data}")
            (func (export "parse") (result i32)
                (call $emit (i32.const 0) (i32.const {len})))
        )"#,
        data = wat_bytes(output),
        len = output.len(),
    );
    execute(&wat, limits, false)
}

fn wat_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("\\{byte:02x}")).collect()
}

fn deep_package(nested_objects: usize) -> String {
    let mut deep = String::from("0");
    for _ in 0..nested_objects {
        deep = format!("{{\"a\":{deep}}}");
    }
    format!(
        "{{\"schema_version\":\"1.0\",\"network_id\":\"depth\",\"name\":\"Depth\",\"nodes\":[],\"ports\":[],\"links\":[],\"extensions\":{{\"com.example.deep\":{deep}}}}}"
    )
}

#[test]
fn static_abi_accepts_all_host_imports_and_reports_limits() {
    let wasm = wat::parse_str(
        r#"(module
            (import "et_v1" "entry_count" (func (result i32)))
            (import "et_v1" "entry_meta" (func (param i32 i32 i32) (result i32)))
            (import "et_v1" "read_at" (func (param i32 i64 i32 i32) (result i32)))
            (import "et_v1" "emit" (func (param i32 i32) (result i32)))
            (import "et_v1" "progress" (func (param i32) (result i32)))
            (import "et_v1" "diagnostic" (func (param i32 i32) (result i32)))
            (import "et_v1" "cancelled" (func (result i32)))
            (memory (export "memory") 2 4096)
            (table 4 100 funcref)
            (func (export "parse") (result i32) i32.const 1)
        )"#,
    )
    .expect("WAT");
    let summary = validate_wasm_module(&wasm).expect("valid ABI");
    assert_eq!(summary.imports, HostFunction::ALL);
    assert_eq!(summary.memory_initial_pages, 2);
    assert_eq!(summary.memory_max_pages, 4096);
    assert_eq!(summary.table_count, 1);
    assert_eq!(summary.table_initial, Some(4));
    assert_eq!(summary.table_max, Some(100));
}

#[test]
fn static_abi_rejects_unknown_imports_start_exports_and_resource_shapes() {
    let cases = [
        (
            "unknown import",
            r#"(module
                (import "wasi_snapshot_preview1" "fd_read" (func))
                (memory (export "memory") 1 1)
                (func (export "parse") (result i32) i32.const 1)
            )"#,
        ),
        (
            "wrong host signature",
            r#"(module
                (import "et_v1" "entry_count" (func (param i32)))
                (memory (export "memory") 1 1)
                (func (export "parse") (result i32) i32.const 1)
            )"#,
        ),
        (
            "start section",
            r#"(module
                (memory (export "memory") 1 1)
                (func $start)
                (start $start)
                (func (export "parse") (result i32) i32.const 1)
            )"#,
        ),
        (
            "extra export",
            r#"(module
                (memory (export "memory") 1 1)
                (func (export "parse") (result i32) i32.const 1)
                (global (export "__heap_base") i32 (i32.const 0))
            )"#,
        ),
        (
            "missing memory maximum",
            r#"(module
                (memory (export "memory") 1)
                (func (export "parse") (result i32) i32.const 1)
            )"#,
        ),
        (
            "memory maximum too large",
            r#"(module
                (memory (export "memory") 1 4097)
                (func (export "parse") (result i32) i32.const 1)
            )"#,
        ),
        (
            "two memories",
            r#"(module
                (memory (export "memory") 1 1)
                (memory 1 1)
                (func (export "parse") (result i32) i32.const 1)
            )"#,
        ),
        (
            "table too large",
            r#"(module
                (memory (export "memory") 1 1)
                (table 16385 funcref)
                (func (export "parse") (result i32) i32.const 1)
            )"#,
        ),
        (
            "parse wrong signature",
            r#"(module
                (memory (export "memory") 1 1)
                (func (export "parse") (result i64) i64.const 0)
            )"#,
        ),
        (
            "parse imported",
            r#"(module
                (import "et_v1" "cancelled" (func $parse (result i32)))
                (memory (export "memory") 1 1)
                (export "parse" (func $parse))
            )"#,
        ),
    ];
    for (label, wat) in cases {
        let wasm = wat::parse_str(wat).unwrap_or_else(|error| panic!("{label}: {error}"));
        let error = validate_wasm_module(&wasm).expect_err(label);
        assert_eq!(error.code, ErrorCode::Abi, "{label}: {}", error.message);
    }
}

#[test]
fn host_callbacks_copy_meta_read_chunked_output_progress_and_warning() {
    let meta = br#"{"path":"sample.txt","size":5}"#;
    let output =
        br#"{"schema_version":"1.0","network_id":"n","name":"n","groups":[],"nodes":[],"ports":[],"links":[]}"#;
    let diagnostic =
        br#"{"severity":"warning","code":"P_WARN","message":"checked","entry":"sample.txt"}"#;
    let split = 17usize;
    let wat = format!(
        r#"(module
            (import "et_v1" "entry_count" (func $count (result i32)))
            (import "et_v1" "entry_meta" (func $meta (param i32 i32 i32) (result i32)))
            (import "et_v1" "read_at" (func $read (param i32 i64 i32 i32) (result i32)))
            (import "et_v1" "emit" (func $emit (param i32 i32) (result i32)))
            (import "et_v1" "progress" (func $progress (param i32) (result i32)))
            (import "et_v1" "diagnostic" (func $diagnostic (param i32 i32) (result i32)))
            (import "et_v1" "cancelled" (func $cancelled (result i32)))
            (memory (export "memory") 1 1)
            (data (i32.const 0) "{meta}")
            (data (i32.const 128) "hello")
            (data (i32.const 256) "{out_a}")
            (data (i32.const 512) "{out_b}")
            (data (i32.const 1024) "{diagnostic}")
            (func (export "parse") (result i32)
                (if (i32.ne (call $count) (i32.const 1)) (then (return (i32.const 4))))
                (if (i32.ne (call $meta (i32.const 0) (i32.const 0) (i32.const 0)) (i32.const {meta_len}))
                    (then (return (i32.const 4))))
                (if (i32.ne (call $meta (i32.const 0) (i32.const 64) (i32.const {meta_len})) (i32.const {meta_len}))
                    (then (return (i32.const 4))))
                (if (i32.ne (call $read (i32.const 0) (i64.const 0) (i32.const 128) (i32.const 5)) (i32.const 5))
                    (then (return (i32.const 4))))
                (if (i32.ne (call $progress (i32.const 0)) (i32.const 0))
                    (then (return (i32.const 4))))
                (if (i32.ne (call $diagnostic (i32.const 1024) (i32.const {diag_len})) (i32.const 0))
                    (then (return (i32.const 4))))
                (if (i32.ne (call $emit (i32.const 256) (i32.const {split})) (i32.const 0))
                    (then (return (i32.const 4))))
                (if (i32.ne (call $cancelled) (i32.const 0))
                    (then (return (i32.const 3))))
                (if (i32.ne (call $emit (i32.const 512) (i32.const {rest})) (i32.const 0))
                    (then (return (i32.const 4))))
                (if (i32.ne (call $progress (i32.const 1000)) (i32.const 0))
                    (then (return (i32.const 4))))
                i32.const 0)
        )"#,
        meta = wat_bytes(meta),
        out_a = wat_bytes(&output[..split]),
        out_b = wat_bytes(&output[split..]),
        diagnostic = wat_bytes(diagnostic),
        meta_len = meta.len(),
        diag_len = diagnostic.len(),
        rest = output.len() - split,
    );
    let staged = execute(&wat, RunLimits::default(), false).expect("successful parse");
    assert_eq!(staged.bytes, output);
    assert_eq!(staged.progress, 1_000);
    assert_eq!(staged.diagnostics.len(), 1);
    assert_eq!(staged.diagnostics[0].code, "P_WARN");
    assert_eq!(staged.stats.read_bytes, 5);
    assert_eq!(staged.stats.output_bytes, output.len());
    assert_eq!(staged.stats.calls, 10);
    topo_core::validate_bytes(&staged.bytes, &topo_core::Limits::default(), &|| false)
        .expect("valid standard package");
}

#[test]
fn standard_output_validation_rejects_invalid_schema_references_semantics_and_limits() {
    let invalid_documents = [
        ("null", b"null".as_slice()),
        ("empty object", b"{}".as_slice()),
        (
            "unsupported schema",
            br#"{"schema_version":"2.0","network_id":"x","name":"X","nodes":[],"ports":[],"links":[]}"#
                .as_slice(),
        ),
        (
            "broken references",
            br#"{"schema_version":"1.0","network_id":"x","name":"X","nodes":[],"ports":[],"links":[{"id":"l1","layer":"physical","source_port":"missing-a","target_port":"missing-b","direction":"both"}]}"#
                .as_slice(),
        ),
        (
            "invalid endpoint layer",
            br#"{"schema_version":"1.0","network_id":"x","name":"X","nodes":[{"id":"n1","name":"N1","layers":["l3"]},{"id":"n2","name":"N2","layers":["l3"]}],"ports":[{"id":"p1","node_id":"n1","name":"P1"},{"id":"p2","node_id":"n2","name":"P2"}],"links":[{"id":"l1","layer":"physical","source_port":"p1","target_port":"p2","direction":"both"}]}"#
                .as_slice(),
        ),
    ];
    for (label, output) in invalid_documents {
        let error = execute_output(output, RunLimits::default()).expect_err(label);
        assert_eq!(error.code, ErrorCode::Abi, "{label}: {}", error.message);
        assert!(
            error
                .message
                .contains("standard information-package validation"),
            "{label}: {}",
            error.message
        );
    }

    let too_deep = deep_package(topo_core::MAX_JSON_DEPTH - 2);
    let error =
        execute_output(too_deep.as_bytes(), RunLimits::default()).expect_err("JSON depth limit");
    assert_eq!(error.code, ErrorCode::Limit);
    assert!(error.message.contains("depth"));

    let output =
        br#"{"schema_version":"1.0","network_id":"x","name":"X","nodes":[],"ports":[],"links":[]}"#;
    let error = execute_output(
        output,
        RunLimits {
            max_output_bytes: 16,
            ..RunLimits::default()
        },
    )
    .expect_err("output byte budget");
    assert_eq!(error.code, ErrorCode::Limit);
}

#[test]
fn terminal_statuses_limits_and_protocol_failures_are_mapped() {
    let diagnostic = br#"{"severity":"error","code":"P_BAD","message":"bad"}"#;
    let truncated = br#"{"schema_version""#;
    let minimal = |body: &str| {
        format!(
            r#"(module
                (import "et_v1" "emit" (func $emit (param i32 i32) (result i32)))
                (import "et_v1" "diagnostic" (func $diagnostic (param i32 i32) (result i32)))
                (import "et_v1" "progress" (func $progress (param i32) (result i32)))
                (import "et_v1" "cancelled" (func $cancelled (result i32)))
                (memory (export "memory") 1 1)
                (data (i32.const 0) "{data}")
                (data (i32.const 128) "{truncated}")
                (func (export "parse") (result i32) {body})
            )"#,
            data = wat_bytes(diagnostic),
            truncated = wat_bytes(truncated)
        )
    };

    assert_eq!(
        execute(&minimal("i32.const 1"), RunLimits::default(), false)
            .expect_err("unmatched")
            .code,
        ErrorCode::PluginDiagnostic
    );
    assert_eq!(
        execute(&minimal("i32.const 7"), RunLimits::default(), false)
            .expect_err("unknown code")
            .code,
        ErrorCode::Abi
    );
    assert_eq!(
        execute(&minimal("i32.const 0"), RunLimits::default(), false)
            .expect_err("empty output")
            .code,
        ErrorCode::Abi
    );
    assert_eq!(
        execute(
            &minimal(&format!(
                "(drop (call $emit (i32.const 128) (i32.const {}))) i32.const 0",
                truncated.len()
            )),
            RunLimits::default(),
            false
        )
        .expect_err("truncated JSON")
        .code,
        ErrorCode::Abi
    );
    assert_eq!(
        execute(
            &minimal(&format!(
                "(drop (call $diagnostic (i32.const 0) (i32.const {}))) i32.const 0",
                diagnostic.len()
            )),
            RunLimits::default(),
            false
        )
        .expect_err("error diagnostic")
        .code,
        ErrorCode::PluginDiagnostic
    );
    assert_eq!(
        execute(&minimal("i32.const 0"), RunLimits::default(), true)
            .expect_err("cancelled")
            .code,
        ErrorCode::Cancel
    );
    assert_eq!(
        execute(
            &minimal("(drop (call $emit (i32.const 0) (i32.const 1))) i32.const 0"),
            RunLimits {
                max_output_bytes: 0,
                ..RunLimits::default()
            },
            false
        )
        .expect_err("output budget")
        .code,
        ErrorCode::Limit
    );
    let diagnostic_call = format!(
        "(drop (call $diagnostic (i32.const 0) (i32.const {})))",
        diagnostic.len()
    );
    assert_eq!(
        execute(
            &minimal(&format!("{diagnostic_call} {diagnostic_call} i32.const 0")),
            RunLimits {
                max_diagnostics: 1,
                ..RunLimits::default()
            },
            false
        )
        .expect_err("diagnostic count budget")
        .code,
        ErrorCode::Limit
    );
    let bad_pointer = br#"{"severity":"error","code":"P_BAD","message":"bad","pointer":"/bad~2"}"#;
    let bad_pointer_wat = format!(
        r#"(module
            (import "et_v1" "diagnostic" (func $diagnostic (param i32 i32) (result i32)))
            (memory (export "memory") 1 1)
            (data (i32.const 0) "{}")
            (func (export "parse") (result i32)
                (drop (call $diagnostic (i32.const 0) (i32.const {})))
                i32.const 2)
        )"#,
        wat_bytes(bad_pointer),
        bad_pointer.len()
    );
    assert_eq!(
        execute(&bad_pointer_wat, RunLimits::default(), false)
            .expect_err("invalid JSON pointer")
            .code,
        ErrorCode::Abi
    );
    assert_eq!(
        execute(
            &minimal("(drop (call $progress (i32.const 10))) (drop (call $progress (i32.const 9))) i32.const 0"),
            RunLimits::default(),
            false
        )
        .expect_err("non-monotonic progress")
        .code,
        ErrorCode::Abi
    );
    assert_eq!(
        execute(
            &minimal("(drop (call $emit (i32.const 65000) (i32.const 1000))) i32.const 0"),
            RunLimits::default(),
            false
        )
        .expect_err("out-of-bounds memory")
        .code,
        ErrorCode::Abi
    );

    let call_limit = r#"(module
        (import "et_v1" "cancelled" (func $cancelled (result i32)))
        (memory (export "memory") 1 1)
        (func (export "parse") (result i32)
            (drop (call $cancelled))
            (drop (call $cancelled))
            i32.const 0)
    )"#;
    assert_eq!(
        execute(
            call_limit,
            RunLimits {
                max_calls: 1,
                ..RunLimits::default()
            },
            false
        )
        .expect_err("host call budget")
        .code,
        ErrorCode::Limit
    );

    let spin = r#"(module
        (memory (export "memory") 1 1)
        (func (export "parse") (result i32)
            (loop $spin br $spin)
            i32.const 0)
    )"#;
    assert_eq!(
        execute(
            spin,
            RunLimits {
                fuel: 10,
                ..RunLimits::default()
            },
            false
        )
        .expect_err("fuel")
        .code,
        ErrorCode::Limit
    );

    let read_limit = r#"(module
        (import "et_v1" "read_at" (func $read (param i32 i64 i32 i32) (result i32)))
        (memory (export "memory") 1 1)
        (func (export "parse") (result i32)
            (drop (call $read (i32.const 0) (i64.const 0) (i32.const 0) (i32.const 5)))
            i32.const 0)
    )"#;
    assert_eq!(
        execute(
            read_limit,
            RunLimits {
                max_read_total: 2,
                ..RunLimits::default()
            },
            false
        )
        .expect_err("read budget")
        .code,
        ErrorCode::Limit
    );
}
