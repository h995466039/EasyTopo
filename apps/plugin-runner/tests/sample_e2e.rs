use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use topo_plugin::{
    verify_bundle_file, ErrorCode, InputLimits, InputSnapshot, Manifest, PluginRunner, RunnerConfig,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn runner_config(timeout: Duration) -> RunnerConfig {
    RunnerConfig {
        executable: Some(PathBuf::from(env!("CARGO_BIN_EXE_plugin-runner"))),
        timeout,
        ..RunnerConfig::default()
    }
}

fn fixture_snapshot(name: &str) -> InputSnapshot {
    let path = repo_root()
        .join("samples/plugin-inputs/campus-dual-table")
        .join(name);
    InputSnapshot::from_path(path, &InputLimits::default()).expect("input snapshot")
}

fn wat_diagnostic_bytes(text: &str) -> String {
    text.as_bytes()
        .iter()
        .map(|byte| format!("\\{byte:02x}"))
        .collect()
}

#[test]
fn checked_in_sample_bundle_runs_both_input_shapes_through_child_process() {
    let root = repo_root();
    let bundle = verify_bundle_file(&root.join("samples/plugins/campus-dual-table.etplugin"))
        .expect("checked-in sample bundle");
    let runner = PluginRunner::new(runner_config(Duration::from_secs(10)));

    let dual = fixture_snapshot("dual-table");
    let merged = fixture_snapshot("merged");
    let dual_output = runner
        .run_bundle(&bundle, &dual, &|| false)
        .expect("dual-table parse");
    let merged_output = runner
        .run_bundle(&bundle, &merged, &|| false)
        .expect("merged parse");

    assert_eq!(dual_output.bytes, merged_output.bytes);
    assert_eq!(dual_output.progress, 1_000);
    assert!(dual_output.diagnostics.is_empty());
    assert!(dual_output.stats.calls >= 10);
    assert!(dual_output.stats.output_bytes > 0);

    let actual =
        topo_core::validate_bytes(&dual_output.bytes, &topo_core::Limits::default(), &|| false)
            .expect("plugin output must pass the shared validator");
    let expected_bytes =
        fs::read(root.join("samples/plugin-inputs/campus-dual-table/expected.topo.json"))
            .expect("expected fixture");
    let expected =
        topo_core::validate_bytes(&expected_bytes, &topo_core::Limits::default(), &|| false)
            .expect("expected fixture must pass the shared validator");
    assert_eq!(*actual.snapshot, *expected.snapshot);
    assert_eq!(actual.snapshot.nodes.len(), 2);
    assert_eq!(actual.snapshot.ports.len(), 2);
    assert_eq!(actual.snapshot.links.len(), 1);
    assert_eq!(actual.snapshot.links[0].id, "phy-2");
    assert_eq!(actual.snapshot.links[0].status.as_str(), "down");
}

#[test]
fn checked_in_sample_accepts_utf8_bom_in_campus_dump() {
    let root = repo_root();
    let bundle = verify_bundle_file(&root.join("samples/plugins/campus-dual-table.etplugin"))
        .expect("checked-in sample bundle");
    let merged = fs::read(root.join("samples/plugin-inputs/campus-dual-table/merged/campus.dump"))
        .expect("merged dump fixture");
    let input_dir = tempfile::tempdir().expect("input tempdir");
    let mut with_bom = Vec::with_capacity(merged.len() + 3);
    with_bom.extend_from_slice(&[0xef, 0xbb, 0xbf]);
    with_bom.extend_from_slice(&merged);
    fs::write(input_dir.path().join("campus.dump"), with_bom).expect("BOM dump");
    let input =
        InputSnapshot::from_path(input_dir.path(), &InputLimits::default()).expect("snapshot");

    let output = PluginRunner::new(runner_config(Duration::from_secs(10)))
        .run_bundle(&bundle, &input, &|| false)
        .expect("BOM dump parse");
    let actual = topo_core::validate_bytes(&output.bytes, &topo_core::Limits::default(), &|| false)
        .expect("BOM output must pass the shared validator");
    let expected_bytes =
        fs::read(root.join("samples/plugin-inputs/campus-dual-table/expected.topo.json"))
            .expect("expected fixture");
    let expected =
        topo_core::validate_bytes(&expected_bytes, &topo_core::Limits::default(), &|| false)
            .expect("expected fixture must pass the shared validator");
    assert_eq!(*actual.snapshot, *expected.snapshot);
}

#[test]
fn child_process_cancels_a_plugin_while_it_is_running() {
    let bundle =
        verify_bundle_file(&repo_root().join("samples/plugins/campus-dual-table.etplugin"))
            .expect("sample bundle");
    let input = fixture_snapshot("dual-table");
    let waiting_wasm = wat::parse_str(
        r#"(module
            (import "et_v1" "progress" (func $progress (param i32) (result i32)))
            (import "et_v1" "cancelled" (func $cancelled (result i32)))
            (memory (export "memory") 1 1)
            (func (export "parse") (result i32)
                (local $remaining i32)
                (if (i32.ne (call $progress (i32.const 100)) (i32.const 0))
                    (then (return (i32.const 4))))
                (loop $wait
                    (local.set $remaining (i32.const 20000))
                    (block $work_done
                        (loop $work
                            (br_if $work_done (i32.eqz (local.get $remaining)))
                            (local.set $remaining
                                (i32.sub (local.get $remaining) (i32.const 1)))
                            (br $work)))
                    (if (call $cancelled)
                        (then (return (i32.const 3))))
                    (br $wait))
                i32.const 0)
        )"#,
    )
    .expect("cancellation WAT");

    let cancel_requested = Arc::new(AtomicBool::new(false));
    let cancel_flag = Arc::clone(&cancel_requested);
    let cancel = move || cancel_flag.load(Ordering::SeqCst);
    let progress_flag = Arc::clone(&cancel_requested);
    let mut on_progress = move |permille| {
        if permille >= 100 {
            progress_flag.store(true, Ordering::SeqCst);
        }
    };

    let started = Instant::now();
    let error = PluginRunner::new(runner_config(Duration::from_secs(5)))
        .run_with_progress(
            &bundle.manifest,
            &waiting_wasm,
            &input,
            &cancel,
            &mut on_progress,
        )
        .expect_err("running plugin must be cancelled");
    assert_eq!(error.code, ErrorCode::Cancel);
    assert!(cancel_requested.load(Ordering::SeqCst));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn child_process_maps_timeout_trap_cancel_and_diagnostic_errors() {
    let bundle =
        verify_bundle_file(&repo_root().join("samples/plugins/campus-dual-table.etplugin"))
            .expect("sample bundle");
    let input = fixture_snapshot("dual-table");

    let timeout_wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 1 1)
            (func (export "parse") (result i32)
                (loop $spin br $spin)
                i32.const 0)
        )"#,
    )
    .expect("timeout WAT");
    let timeout_error = PluginRunner::new(runner_config(Duration::from_millis(150)))
        .run(&bundle.manifest, &timeout_wasm, &input, &|| false)
        .expect_err("spin loop must time out");
    assert_eq!(timeout_error.code, ErrorCode::Timeout);

    let trap_wasm = wat::parse_str(
        r#"(module
            (memory (export "memory") 1 1)
            (func (export "parse") (result i32) unreachable)
        )"#,
    )
    .expect("trap WAT");
    let trap_error = PluginRunner::new(runner_config(Duration::from_secs(5)))
        .run(&bundle.manifest, &trap_wasm, &input, &|| false)
        .expect_err("unreachable must trap");
    assert_eq!(trap_error.code, ErrorCode::Trap);

    let cancel_error = PluginRunner::new(runner_config(Duration::from_secs(5)))
        .run(&bundle.manifest, &bundle.wasm, &input, &|| true)
        .expect_err("pre-cancelled run must fail");
    assert_eq!(cancel_error.code, ErrorCode::Cancel);

    let diagnostic = r#"{"severity":"error","code":"P_INVALID","message":"bad input"}"#;
    let data = wat_diagnostic_bytes(diagnostic);
    let diagnostic_wasm = wat::parse_str(format!(
        r#"(module
            (import "et_v1" "diagnostic" (func $diag (param i32 i32) (result i32)))
            (memory (export "memory") 1 1)
            (data (i32.const 0) "{data}")
            (func (export "parse") (result i32)
                (drop (call $diag (i32.const 0) (i32.const {})))
                i32.const 2)
        )"#,
        diagnostic.len()
    ))
    .expect("diagnostic WAT");
    let diagnostic_error = PluginRunner::new(runner_config(Duration::from_secs(5)))
        .run(&bundle.manifest, &diagnostic_wasm, &input, &|| false)
        .expect_err("content error must fail");
    assert_eq!(diagnostic_error.code, ErrorCode::PluginDiagnostic);
    assert_eq!(diagnostic_error.diagnostics.len(), 1);
    assert_eq!(diagnostic_error.diagnostics[0].code, "P_INVALID");
    assert_eq!(diagnostic_error.diagnostics[0].message, "bad input");
}

#[test]
fn manifest_from_sample_matches_both_input_shapes() {
    let manifest = Manifest::parse(
        &fs::read(repo_root().join("plugins/examples/campus-dual-table/manifest.json"))
            .expect("sample manifest"),
    )
    .expect("valid sample manifest");
    assert!(manifest.matches_names(&fixture_snapshot("dual-table").basenames()));
    assert!(manifest.matches_names(&fixture_snapshot("merged").basenames()));
}

#[test]
fn sample_rejects_invalid_device_key_and_emits_entry_diagnostic() {
    let bundle =
        verify_bundle_file(&repo_root().join("samples/plugins/campus-dual-table.etplugin"))
            .expect("sample bundle");
    let input_dir = tempfile::tempdir().expect("input tempdir");
    fs::write(
        input_dir.path().join("inventory.csv"),
        "network,device_id,display,role,port_key,if_name,state\n\
         campus-north,pe-01X,PE-01,C,p2,GE0/0/2,D\n",
    )
    .expect("inventory");
    fs::write(
        input_dir.path().join("circuits.csv"),
        "circuit_id,left_device,left_key,right_device,right_key,type,state\n",
    )
    .expect("circuits");
    let input =
        InputSnapshot::from_path(input_dir.path(), &InputLimits::default()).expect("snapshot");
    let error = PluginRunner::new(runner_config(Duration::from_secs(5)))
        .run_bundle(&bundle, &input, &|| false)
        .expect_err("uppercase tail in device key must fail");
    assert_eq!(error.code, ErrorCode::PluginDiagnostic);
    assert_eq!(error.diagnostics.len(), 1);
    assert_eq!(error.diagnostics[0].code, "P_INVALID");
    assert_eq!(error.diagnostics[0].entry.as_deref(), Some("inventory.csv"));
    assert!(error.diagnostics[0].message.contains("invalid device_id"));
}
