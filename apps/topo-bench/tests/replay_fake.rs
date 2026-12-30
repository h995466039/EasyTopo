#![cfg(unix)]

use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use topo_fixtures::sha256_hex;

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestEnvironment {
    root: PathBuf,
    fixtures: PathBuf,
    fake_desktop: PathBuf,
    args_log: PathBuf,
    fixture_sha256: String,
}

impl TestEnvironment {
    fn new(name: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("topo-bench-it-{name}-{}-{id}", std::process::id()));
        let fixtures = root.join("fixtures");
        fs::create_dir_all(&fixtures).unwrap();
        let fixture_bytes = b"fake-fixture";
        let fixture_sha256 = sha256_hex(fixture_bytes);
        fs::write(fixtures.join("D3.topo.json"), fixture_bytes).unwrap();
        write_manifest(&fixtures, &fixture_sha256, fixture_bytes.len() as u64);

        let fake_desktop = fake_desktop_binary().to_path_buf();

        Self {
            args_log: root.join("args.log"),
            root,
            fixtures,
            fake_desktop,
            fixture_sha256,
        }
    }

    fn run_replay(
        &self,
        scenario: &str,
        out_name: &str,
        extra_arguments: &[&str],
    ) -> std::process::Output {
        self.run_replay_with_sleep(scenario, out_name, extra_arguments, 120)
    }

    fn run_replay_with_sleep(
        &self,
        scenario: &str,
        out_name: &str,
        extra_arguments: &[&str],
        sleep_ms: u64,
    ) -> std::process::Output {
        self.run_replay_with_sets_and_sleep(scenario, out_name, extra_arguments, sleep_ms, "D3")
    }

    fn run_replay_with_sets_and_sleep(
        &self,
        scenario: &str,
        out_name: &str,
        extra_arguments: &[&str],
        sleep_ms: u64,
        sets: &str,
    ) -> std::process::Output {
        let _ = fs::write(&self.args_log, b"");
        let mut command = Command::new(env!("CARGO_BIN_EXE_topo-bench"));
        command
            .arg("replay")
            .arg("--sets")
            .arg(sets)
            .arg("--fixtures")
            .arg(&self.fixtures)
            .arg("--desktop-bin")
            .arg(&self.fake_desktop)
            .arg("--out")
            .arg(self.root.join("out").join(out_name))
            .args(extra_arguments)
            .env("FAKE_SCENARIO", scenario)
            .env("FAKE_FIXTURE_SHA", &self.fixture_sha256)
            .env("FAKE_ARGS_LOG", &self.args_log)
            .env("FAKE_SLEEP_MS", sleep_ms.to_string());
        command.output().unwrap()
    }

    fn invocations(&self) -> Vec<Vec<String>> {
        let log = fs::read_to_string(&self.args_log).unwrap_or_default();
        let mut invocations = Vec::new();
        let mut current = Vec::new();
        for line in log.lines() {
            if line == "--- invocation ---" {
                if !current.is_empty() {
                    invocations.push(std::mem::take(&mut current));
                }
            } else if !line.is_empty() {
                current.push(line.to_owned());
            }
        }
        if !current.is_empty() {
            invocations.push(current);
        }
        invocations
    }
}

fn fake_desktop_binary() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let fake_desktop =
            std::env::temp_dir().join(format!("topo-bench-fake-desktop-{}", std::process::id()));
        let source =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/support/fake_desktop.rs");
        let compile = Command::new("rustc")
            .arg("--edition=2021")
            .arg("--crate-name")
            .arg("fake_desktop")
            .arg("-o")
            .arg(&fake_desktop)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "failed to compile fake desktop:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&compile.stdout),
            String::from_utf8_lossy(&compile.stderr)
        );
        fake_desktop
    })
}

impl Drop for TestEnvironment {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn cold_and_warm_fake_desktop_end_to_end_report() {
    let env = TestEnvironment::new("end-to-end");
    let capture_dir = env.root.join("capture");
    let capture = capture_dir.to_string_lossy().into_owned();
    let output = env.run_replay(
        "ok",
        "report",
        &[
            "--runs",
            "2",
            "--modes",
            "cold,warm",
            "--tracks",
            "pan,zoom,node_drag,group_drag",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
            "--bench-capture-dir",
            &capture,
        ],
    );
    assert!(
        output.status.success(),
        "replay failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let out = env.root.join("out/report");

    let cold_raw = read_jsonl(&out.join("raw/D3-cold.jsonl"));
    let warm_raw = read_jsonl(&out.join("raw/D3-warm.jsonl"));
    assert_eq!(cold_raw.len(), 2);
    assert_eq!(warm_raw.len(), 2);
    for record in cold_raw.iter().chain(&warm_raw) {
        assert_eq!(record["runner"]["status"], "ok");
        assert!(record["process"]["sample_count"].as_u64().unwrap() >= 1);
        assert!(record["process"]["rss_bytes_peak"].as_u64().unwrap() > 0);
        let cpu_sample_count = record["process"]["cpu_sample_count"].as_u64().unwrap();
        if cpu_sample_count == 0 {
            assert!(record["process"]["cpu_percent_peak"].is_null());
        } else {
            assert!(record["process"]["cpu_percent_peak"].as_f64().unwrap() >= 0.0);
        }
    }

    let cold_process = read_jsonl(&out.join("process/D3-cold.jsonl"));
    let warm_process = read_jsonl(&out.join("process/D3-warm.jsonl"));
    assert!(!cold_process.is_empty());
    assert!(!warm_process.is_empty());
    for sample in cold_process.iter().chain(&warm_process) {
        assert!(sample["cpu_percent"].is_number());
        assert_eq!(
            sample["cpu_percent_has_baseline"],
            sample["cpu_interval_start_unix_ms"].is_u64()
        );
    }
    assert!(cold_process
        .iter()
        .chain(&warm_process)
        .any(|sample| sample["process_count"].as_u64().unwrap() >= 2));

    for record in &cold_raw {
        let round = record["round_index"].as_u64().unwrap();
        let count = record["process"]["sample_count"].as_u64().unwrap();
        let matching = cold_process
            .iter()
            .filter(|sample| sample["round_index"].as_u64() == Some(round))
            .collect::<Vec<_>>();
        assert_eq!(count, matching.len() as u64);
        assert_eq!(matching[0]["cpu_percent_has_baseline"], false);
        let cpu_sample_count = matching
            .iter()
            .filter(|sample| sample["cpu_percent_has_baseline"] == true)
            .count() as u64;
        assert!(matching
            .iter()
            .skip(1)
            .all(|sample| sample["cpu_percent_has_baseline"] == true));
        assert_eq!(record["process"]["cpu_sample_count"], cpu_sample_count);
        assert_eq!(
            record["process"]["cpu_sample_missing_count"],
            count - cpu_sample_count
        );
        let expected_rss = matching
            .iter()
            .filter_map(|sample| sample["rss_bytes"].as_u64())
            .max();
        assert_eq!(record["process"]["rss_bytes_peak"].as_u64(), expected_rss);
        assert_eq!(
            record["process"]["samples_artifact"],
            "process/D3-cold.jsonl"
        );
    }
    for record in &warm_raw {
        let started = record["round_started_unix_ms"].as_u64().unwrap();
        let finished = record["round_finished_unix_ms"].as_u64().unwrap();
        let count = record["process"]["sample_count"].as_u64().unwrap();
        let matching = warm_process
            .iter()
            .filter(|sample| {
                let time = sample["unix_ms"].as_u64().unwrap();
                time >= started && time <= finished
            })
            .collect::<Vec<_>>();
        assert!(count >= 1);
        assert_eq!(count, matching.len() as u64);
        let eligible_cpu = matching
            .iter()
            .filter(|sample| {
                sample["cpu_interval_start_unix_ms"]
                    .as_u64()
                    .is_some_and(|start| start >= started)
            })
            .collect::<Vec<_>>();
        assert_eq!(record["process"]["cpu_sample_count"], eligible_cpu.len());
        assert_eq!(
            record["process"]["cpu_sample_missing_count"],
            count - eligible_cpu.len() as u64
        );
        let expected_cpu_peak = eligible_cpu
            .iter()
            .filter_map(|sample| sample["cpu_percent"].as_f64())
            .fold(None, |peak: Option<f64>, value| {
                Some(peak.map_or(value, |current| current.max(value)))
            });
        assert_eq!(
            record["process"]["cpu_percent_peak"].as_f64(),
            expected_cpu_peak
        );
        let expected_rss = matching
            .iter()
            .filter_map(|sample| sample["rss_bytes"].as_u64())
            .max();
        assert_eq!(record["process"]["rss_bytes_peak"].as_u64(), expected_rss);
        assert_eq!(
            record["process"]["association"],
            "round_started_unix_ms..=round_finished_unix_ms"
        );
        assert_eq!(
            record["process"]["samples_artifact"],
            "process/D3-warm.jsonl"
        );
    }

    let report: Value =
        serde_json::from_slice(&fs::read(out.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["schema_version"], "m0-report-1");
    assert_eq!(report["protocol"]["standard_protocol"], false);
    assert_eq!(report["protocol"]["round_timeout_ms"], 2_000);
    assert_eq!(report["protocol"]["sampling_interval_ms"], 50);
    assert_eq!(
        report["protocol"]["presentation_proxy"],
        "iced_frame_observed_after_draw_and_present_call; not platform scanout"
    );
    assert_eq!(report["totals"]["expected_rounds"], 4);
    assert_eq!(report["totals"]["completed_rounds"], 4);
    assert_eq!(report["totals"]["failed_rounds"], 0);
    assert_eq!(
        report["environment"]["fixtures"]["D3"]["sha256"],
        env.fixture_sha256
    );
    assert_eq!(
        report["environment"]["desktop_bin_sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    assert!(
        report["environment"]["desktop_bin_size_bytes"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(
        report["environment"]["cargo_lock_sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    for field in ["power_source_at_start", "power_source_at_end"] {
        let source = report["environment"][field].as_str().unwrap();
        assert!(matches!(source, "AC" | "Battery" | "unknown"));
    }
    assert_eq!(
        report["environment"]["filesystem_cache_policy"],
        "系统管理；topo-bench 未主动清理"
    );
    assert!(report["environment"]["font_candidates"]
        .as_array()
        .is_some_and(|candidates| !candidates.is_empty()));
    assert!(report["environment"]["system_load_1m"].is_number());
    assert_eq!(
        report["environment"]["fixture_manifest_generator_version"],
        "1.0.0"
    );
    assert_eq!(report["environment"]["fixture_manifest_seed"], 42);
    assert_eq!(report["environment"]["fixture_manifest_standard"], false);
    assert!(!report["protocol"]["standard_protocol_reasons"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(report["scenarios"].as_array().unwrap().len(), 2);
    let cold_report = &report["scenarios"][0];
    assert_eq!(cold_report["set"], "D3");
    assert_eq!(cold_report["mode"], "cold");
    assert_eq!(cold_report["summary"]["first_interactive_ms"]["count"], 2);
    assert_eq!(
        cold_report["summary"]["tracks"]["pan"]["frame_intervals_ms"]["count"],
        8
    );
    assert_eq!(
        cold_report["summary"]["tracks"]["pan"]["frame_intervals_ms"]["p95"],
        19.0
    );
    assert_eq!(
        cold_report["summary"]["tracks"]["pan"]["frame_observed_ms"]["count"],
        10
    );
    assert_eq!(
        cold_report["summary"]["tracks"].as_object().unwrap().len(),
        4
    );
    assert_eq!(
        cold_report["summary"]["startup_projection"]["aggregate_members"]["p50"],
        3000.0
    );
    assert_eq!(
        cold_report["summary"]["tracks"]["pan"]["final_projection"]["visible_nodes"]["p50"],
        100.0
    );
    assert_eq!(
        cold_report["summary"]["tracks"]["pan"]["labels"]["p50"],
        25.0
    );
    assert_eq!(
        cold_report["summary"]["tracks"]["pan"]["render_timing"]["image_conversion_ms"]["count"],
        2
    );
    assert_eq!(
        cold_report["summary"]["process"]["missing_sample_rounds"],
        0
    );
    assert_eq!(
        cold_report["summary"]["process"]["matched_cpu_sample_count"]["count"],
        2
    );
    assert!(cold_report["summary"]["process"]["missing_cpu_rounds"]
        .as_u64()
        .is_some());

    let markdown = fs::read_to_string(out.join("report.md")).unwrap();
    assert!(markdown.contains("提交侧代理、非平台扫描输出"));
    assert!(markdown.contains("`sample_count` / `cpu_sample_count` / `missing_cpu_rounds`"));
    assert!(markdown.contains("- 供电：开始 "));
    assert!(markdown.contains("文件系统缓存：系统管理；topo-bench 未主动清理。"));
    assert!(markdown.contains("| D3 | cold | 2 | 2 | 2 | 0 |"));
    assert!(markdown.contains("## 启动阶段"));
    assert!(markdown.contains("## 投影观测"));
    assert!(markdown.contains("## 渲染计时"));
    assert!(markdown.contains("## 输入、缓存与简化"));

    let invocations = env.invocations();
    assert_eq!(invocations.len(), 3);
    let cold_invocations = invocations
        .iter()
        .filter(|args| option(args, "--bench-mode") == Some("cold"))
        .collect::<Vec<_>>();
    let warm_invocations = invocations
        .iter()
        .filter(|args| option(args, "--bench-mode") == Some("warm"))
        .collect::<Vec<_>>();
    assert_eq!(cold_invocations.len(), 2);
    assert_eq!(warm_invocations.len(), 1);
    for (expected_round, args) in cold_invocations.iter().enumerate() {
        let expected_round_text = expected_round.to_string();
        let expected_capture = capture_dir
            .join("D3")
            .join("cold")
            .join(format!("round-{expected_round:05}"));
        assert_eq!(option(args, "--bench-runs"), Some("1"));
        assert_eq!(
            option(args, "--bench-round-index"),
            Some(expected_round_text.as_str())
        );
        assert_eq!(option(args, "--bench-set"), Some("D3"));
        assert!(option(args, "--bench-output")
            .unwrap()
            .ends_with(&format!("round-{expected_round:05}.jsonl")));
        assert_eq!(
            option(args, "--bench-tracks"),
            Some("pan,zoom,node_drag,group_drag")
        );
        assert_eq!(option(args, "--bench-seconds"), Some("0.1"));
        assert_eq!(
            option(args, "--bench-capture-dir").map(Path::new),
            Some(expected_capture.as_path())
        );
    }
    let warm = warm_invocations[0];
    assert_eq!(option(warm, "--bench-runs"), Some("2"));
    assert_eq!(option(warm, "--bench-round-index"), Some("0"));
    assert!(option(warm, "--bench-output")
        .unwrap()
        .ends_with("rounds.jsonl"));
    let expected_warm_capture = capture_dir.join("D3").join("warm");
    assert_eq!(
        option(warm, "--bench-capture-dir").map(Path::new),
        Some(expected_warm_capture.as_path())
    );
}

#[test]
fn capture_directories_isolate_sets_modes_and_rounds() {
    let env = TestEnvironment::new("capture-isolation");
    fs::write(env.fixtures.join("D10.topo.json"), b"fake-fixture").unwrap();
    let mut manifest: Value =
        serde_json::from_slice(&fs::read(env.fixtures.join("manifest.json")).unwrap()).unwrap();
    let mut d10 = manifest["sets"]["D3"].clone();
    d10["file"] = Value::String("D10.topo.json".to_owned());
    d10["set"] = Value::String("D10".to_owned());
    manifest["sets"]["D10"] = d10;
    fs::write(
        env.fixtures.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let capture_dir = env.root.join("capture");
    let capture = capture_dir.to_string_lossy().into_owned();
    let output = env.run_replay_with_sets_and_sleep(
        "ok",
        "capture-isolation",
        &[
            "--runs",
            "2",
            "--modes",
            "cold,warm",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
            "--bench-capture-dir",
            &capture,
        ],
        120,
        "D3,D10",
    );
    assert!(
        output.status.success(),
        "replay failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let invocations = env.invocations();
    assert_eq!(invocations.len(), 6);
    let mut seen = HashSet::new();
    for args in &invocations {
        let set = option(args, "--bench-set").unwrap();
        let mode = option(args, "--bench-mode").unwrap();
        let round = option(args, "--bench-round-index").unwrap();
        let expected = if mode == "cold" {
            capture_dir
                .join(set)
                .join(mode)
                .join(format!("round-{round:0>5}"))
        } else {
            capture_dir.join(set).join(mode)
        };
        let actual = PathBuf::from(option(args, "--bench-capture-dir").unwrap());
        assert_eq!(actual, expected);
        assert!(seen.insert(actual), "capture directory was reused");
    }

    for set in ["D3", "D10"] {
        for mode in ["cold", "warm"] {
            let raw = read_jsonl(
                &env.root
                    .join("out/capture-isolation/raw")
                    .join(format!("{set}-{mode}.jsonl")),
            );
            assert_eq!(raw.len(), 2);
            for record in raw {
                let round = record["round_index"].as_u64().unwrap();
                let expected = if mode == "cold" {
                    capture_dir
                        .join(set)
                        .join(mode)
                        .join(format!("round-{round:05}"))
                } else {
                    capture_dir.join(set).join(mode)
                };
                assert_eq!(record["capture_dir"], expected.to_string_lossy().as_ref());
            }
        }
    }
}

#[test]
fn failures_are_recorded_preserved_and_never_retried() {
    let env = TestEnvironment::new("failures");

    let nonzero = env.run_replay(
        "nonzero",
        "nonzero",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(nonzero.status.code(), Some(1));
    assert_eq!(env.invocations().len(), 1);
    let nonzero_out = env.root.join("out/nonzero");
    let raw = read_jsonl(&nonzero_out.join("raw/D3-cold.jsonl"));
    assert_eq!(raw.len(), 1);
    assert_eq!(raw[0]["runner"]["status"], "failed");
    assert_eq!(raw[0]["process"]["exit_code"], 7);
    let failures = read_jsonl(&nonzero_out.join("failures/D3-cold.jsonl"));
    assert_eq!(failures.len(), 1);
    assert!(failure_reasons(&failures[0])
        .iter()
        .any(|reason| reason.starts_with("nonzero_exit:")));
    let report = read_report(&nonzero_out);
    assert_eq!(report["scenarios"][0]["completed_rounds"], 0);
    assert_eq!(report["scenarios"][0]["failed_rounds"], 1);
    assert_eq!(report["scenarios"][0]["raw_record_count"], 1);

    let corrupt = env.run_replay(
        "corrupt",
        "corrupt",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(corrupt.status.code(), Some(1));
    assert_eq!(env.invocations().len(), 1);
    let corrupt_out = env.root.join("out/corrupt");
    assert!(read_jsonl(&corrupt_out.join("raw/D3-cold.jsonl")).is_empty());
    let corrupt_failures = read_jsonl(&corrupt_out.join("failures/D3-cold.jsonl"));
    assert_eq!(corrupt_failures.len(), 1);
    assert!(failure_reasons(&corrupt_failures[0])
        .iter()
        .any(|reason| reason.starts_with("invalid_jsonl")));
    assert_eq!(
        fs::read(corrupt_out.join("desktop/D3-cold/round-00000.jsonl")).unwrap(),
        b"{not-json\n"
    );
    let corrupt_report = read_report(&corrupt_out);
    assert_eq!(
        corrupt_report["scenarios"][0]["rounds"][0]["first_interactive_ms"],
        Value::Null
    );

    let started = Instant::now();
    let hang = env.run_replay(
        "hang",
        "hang",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "0.25",
        ],
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(hang.status.code(), Some(1));
    assert_eq!(env.invocations().len(), 1);
    let hang_out = env.root.join("out/hang");
    let hang_failures = read_jsonl(&hang_out.join("failures/D3-cold.jsonl"));
    assert_eq!(hang_failures.len(), 1);
    assert_eq!(hang_failures[0]["timed_out"], true);
    assert!(failure_reasons(&hang_failures[0])
        .iter()
        .any(|reason| reason.as_str() == "timeout"));
    assert!(fs::read(hang_out.join("desktop/D3-cold/round-00000.jsonl"))
        .unwrap()
        .starts_with(b"{\"partial\":true"));
    assert!(!read_jsonl(&hang_out.join("process/D3-cold.jsonl")).is_empty());

    let warm_incomplete = env.run_replay(
        "warm_incomplete",
        "warm-incomplete",
        &[
            "--runs",
            "2",
            "--modes",
            "warm",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(warm_incomplete.status.code(), Some(1));
    assert_eq!(env.invocations().len(), 1);
    let warm_out = env.root.join("out/warm-incomplete");
    assert_eq!(read_jsonl(&warm_out.join("raw/D3-warm.jsonl")).len(), 1);
    let warm_failures = read_jsonl(&warm_out.join("failures/D3-warm.jsonl"));
    assert_eq!(warm_failures.len(), 1);
    assert_eq!(warm_failures[0]["round_index"], 1);
    assert!(failure_reasons(&warm_failures[0])
        .iter()
        .any(|reason| reason.starts_with("incomplete_jsonl")));
    let warm_report = read_report(&warm_out);
    assert_eq!(warm_report["scenarios"][0]["raw_record_count"], 1);
    assert_eq!(warm_report["scenarios"][0]["completed_rounds"], 1);
    assert_eq!(warm_report["scenarios"][0]["failed_rounds"], 1);
    assert_eq!(
        warm_report["scenarios"][0]["rounds"][1]["first_interactive_ms"],
        Value::Null
    );

    let missing_metric = env.run_replay(
        "missing_metric",
        "missing-metric",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan,zoom",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(missing_metric.status.code(), Some(1));
    let missing_out = env.root.join("out/missing-metric");
    let missing_report = read_report(&missing_out);
    assert_eq!(
        missing_report["scenarios"][0]["summary"]["tracks"]["pan"]["clear_recovery_ms"]["count"],
        0
    );
    assert_eq!(
        missing_report["scenarios"][0]["summary"]["tracks"]["pan"]["clear_recovery_ms"]["p50"],
        Value::Null
    );
    assert!(
        failure_reasons(&read_jsonl(&missing_out.join("failures/D3-cold.jsonl"))[0])
            .iter()
            .any(|reason| reason.contains("missing_metric:pan.clear_recovery_ms"))
    );
    let missing_md = fs::read_to_string(missing_out.join("report.md")).unwrap();
    assert!(missing_md.contains("null / null / null"));

    let track_timeout = env.run_replay(
        "track_timeout",
        "track-timeout",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(track_timeout.status.code(), Some(1));
    let track_timeout_out = env.root.join("out/track-timeout");
    let track_failures = read_jsonl(&track_timeout_out.join("failures/D3-cold.jsonl"));
    let reasons = failure_reasons(&track_failures[0]);
    assert!(reasons
        .iter()
        .any(|reason| reason.as_str() == "clear_recovery_timeout:pan"));
    assert!(reasons
        .iter()
        .any(|reason| reason.as_str() == "unresponsive_inputs:pan"));
    let track_report = read_report(&track_timeout_out);
    assert_eq!(
        track_report["scenarios"][0]["summary"]["tracks"]["pan"]["inputs_unresponsive"]["p50"],
        1.0
    );
}

#[test]
fn fixture_hash_mismatch_aborts_before_launching_desktop() {
    let env = TestEnvironment::new("hash-mismatch");
    write_manifest(&env.fixtures, &"0".repeat(64), 12);
    let output = env.run_replay(
        "ok",
        "hash",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("fixture hash mismatch"));
    assert!(env.invocations().is_empty());
}

#[test]
fn warm_round_timeout_resets_after_each_incrementally_flushed_record() {
    let env = TestEnvironment::new("warm-reset");
    let output = env.run_replay_with_sleep(
        "ok",
        "warm-reset",
        &[
            "--runs",
            "2",
            "--modes",
            "warm",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "4",
        ],
        2500,
    );
    assert!(
        output.status.success(),
        "warm incremental timeout test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let out = env.root.join("out/warm-reset");
    assert_eq!(read_jsonl(&out.join("raw/D3-warm.jsonl")).len(), 2);
    let report = read_report(&out);
    assert_eq!(report["scenarios"][0]["completed_rounds"], 2);
    assert_eq!(report["scenarios"][0]["failed_rounds"], 0);
    assert_eq!(env.invocations().len(), 1);
}

#[test]
fn warm_bad_and_empty_lines_do_not_extend_deadline() {
    let env = TestEnvironment::new("warm-bad-lines");
    let started = Instant::now();
    let output = env.run_replay_with_sleep(
        "warm_bad_lines_hang",
        "warm-bad-lines",
        &[
            "--runs",
            "1",
            "--modes",
            "warm",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "0.8",
        ],
        100,
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "bad warm lines extended the deadline: {:?}",
        started.elapsed()
    );
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(env.invocations().len(), 1);
    let out = env.root.join("out/warm-bad-lines");
    assert!(read_jsonl(&out.join("raw/D3-warm.jsonl")).is_empty());
    let failures = read_jsonl(&out.join("failures/D3-warm.jsonl"));
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0]["timed_out"], true);
    let reasons = failure_reasons(&failures[0]);
    assert!(reasons.iter().any(|reason| reason == "timeout"));
    assert!(reasons
        .iter()
        .any(|reason| reason.starts_with("invalid_jsonl")));
    assert!(reasons
        .iter()
        .any(|reason| reason.contains("empty JSONL line")));
    let desktop_bytes = fs::read(out.join("desktop/D3-warm/rounds.jsonl")).unwrap();
    assert!(desktop_bytes.starts_with(b"\n{\"partial\":\n"));
}

#[test]
fn strict_contract_and_parser_negatives_are_rejected() {
    let env = TestEnvironment::new("strict-negatives");
    let cases = [
        ("duplicate_key", "duplicate object key", false),
        ("trailing_data", "trailing data", false),
        ("empty_projection", "projection_empty_scene", true),
        ("forged_hit_ok", "probe_hit_inconsistent", true),
        ("empty_frames", "frame_observed_count_mismatch", true),
        ("bad_window", "window_physical_scale_mismatch", true),
        (
            "missing_phase",
            "missing_metric:startup.phases_ms.layout",
            true,
        ),
        (
            "missing_projection_count",
            "missing_metric:startup.projection.aggregate_members",
            true,
        ),
        ("missing_diagnostics", "missing_metric:diagnostics", true),
    ];
    for (scenario, expected_reason, keeps_raw) in cases {
        let output = env.run_replay(
            scenario,
            scenario,
            &[
                "--runs",
                "1",
                "--modes",
                "cold",
                "--tracks",
                "pan",
                "--seconds",
                "0.1",
                "--round-timeout-seconds",
                "2",
            ],
        );
        assert_eq!(
            output.status.code(),
            Some(1),
            "scenario {scenario} unexpectedly succeeded"
        );
        let out = env.root.join("out").join(scenario);
        let raw = read_jsonl(&out.join("raw/D3-cold.jsonl"));
        assert_eq!(
            raw.len(),
            usize::from(keeps_raw),
            "unexpected raw count for {scenario}"
        );
        if keeps_raw {
            assert_eq!(raw[0]["runner"]["status"], "failed");
        }
        let failures = read_jsonl(&out.join("failures/D3-cold.jsonl"));
        assert_eq!(failures.len(), 1, "missing failure for {scenario}");
        let reasons = failure_reasons(&failures[0]);
        assert!(
            reasons
                .iter()
                .any(|reason| reason.contains(expected_reason)),
            "scenario {scenario} missing {expected_reason:?} in {reasons:?}"
        );
    }
}

#[test]
fn duration_mismatch_is_rejected_and_preserved_as_failed_round() {
    let env = TestEnvironment::new("duration-mismatch");
    let output = env.run_replay(
        "duration_mismatch",
        "duration-mismatch",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(1),
        "duration mismatch unexpectedly succeeded:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let out = env.root.join("out/duration-mismatch");
    let raw = read_jsonl(&out.join("raw/D3-cold.jsonl"));
    assert_eq!(raw.len(), 1);
    assert_eq!(raw[0]["runner"]["status"], "failed");
    assert_eq!(raw[0]["tracks"][0]["duration_ms"], 1.0);
    assert_eq!(raw[0]["tracks"][0]["samples_expected"], 7);
    assert!(raw[0]["runner"]["failure_reasons"]
        .as_array()
        .unwrap()
        .iter()
        .any(|reason| reason == "duration_mismatch:pan"));

    let failures = read_jsonl(&out.join("failures/D3-cold.jsonl"));
    assert_eq!(failures.len(), 1);
    assert!(failure_reasons(&failures[0])
        .iter()
        .any(|reason| reason == "duration_mismatch:pan"));

    let report = read_report(&out);
    assert_eq!(report["scenarios"][0]["expected_rounds"], 1);
    assert_eq!(report["scenarios"][0]["raw_record_count"], 1);
    assert_eq!(report["scenarios"][0]["completed_rounds"], 0);
    assert_eq!(report["scenarios"][0]["failed_rounds"], 1);
}

#[test]
fn warm_duplicate_round_records_are_rejected() {
    let env = TestEnvironment::new("warm-duplicate-round");
    let output = env.run_replay(
        "warm_duplicate_round",
        "warm-duplicate-round",
        &[
            "--runs",
            "2",
            "--modes",
            "warm",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let out = env.root.join("out/warm-duplicate-round");
    assert_eq!(read_jsonl(&out.join("raw/D3-warm.jsonl")).len(), 1);
    let failures = read_jsonl(&out.join("failures/D3-warm.jsonl"));
    assert!(failures
        .iter()
        .flat_map(failure_reasons)
        .any(|reason| reason.starts_with("duplicate_round_record")));
    let report = read_report(&out);
    assert_eq!(report["scenarios"][0]["raw_record_count"], 1);
    assert_eq!(report["scenarios"][0]["completed_rounds"], 0);
    assert_eq!(report["scenarios"][0]["failed_rounds"], 2);
}

#[test]
fn manifest_seed_and_wrong_stats_mark_standard_protocol_false() {
    let env = TestEnvironment::new("manifest-standard");
    write_manifest_with(&env.fixtures, &env.fixture_sha256, 12, 43, 3000, 6000);
    let seed_output = env.run_replay(
        "ok",
        "seed-43",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(seed_output.status.code(), Some(0));
    let seed_report = read_report(&env.root.join("out/seed-43"));
    assert_eq!(seed_report["protocol"]["standard_protocol"], false);
    assert!(seed_report["protocol"]["standard_protocol_reasons"]
        .as_array()
        .unwrap()
        .iter()
        .any(|reason| reason
            .as_str()
            .unwrap()
            .contains("manifest seed must be 42")));

    write_manifest_with(&env.fixtures, &env.fixture_sha256, 12, 42, 2999, 5999);
    let stats_output = env.run_replay(
        "ok",
        "wrong-stats",
        &[
            "--runs",
            "1",
            "--modes",
            "cold",
            "--tracks",
            "pan",
            "--seconds",
            "0.1",
            "--round-timeout-seconds",
            "2",
        ],
    );
    assert_eq!(stats_output.status.code(), Some(0));
    let stats_report = read_report(&env.root.join("out/wrong-stats"));
    assert_eq!(stats_report["protocol"]["standard_protocol"], false);
    let reasons = stats_report["protocol"]["standard_protocol_reasons"]
        .as_array()
        .unwrap();
    assert!(reasons
        .iter()
        .any(|reason| reason.as_str().unwrap().contains("D3.nodes")));
    assert!(reasons
        .iter()
        .any(|reason| reason.as_str().unwrap().contains("D3.physical_links")));
}

fn write_manifest(fixtures: &Path, sha256: &str, byte_len: u64) {
    write_manifest_with(fixtures, sha256, byte_len, 42, 3000, 6000);
}

fn write_manifest_with(
    fixtures: &Path,
    sha256: &str,
    byte_len: u64,
    seed: u64,
    nodes: u64,
    physical_links: u64,
) {
    let links = nodes * 3;
    let ports = nodes * 6;
    let groups = nodes / 100 * 6;
    let parent_groups = nodes / 100;
    let child_groups = parent_groups * 5;
    let l3_links = links / 3;
    let manifest = serde_json::json!({
        "generator_version": "1.0.0",
        "seed": seed,
        "sets": {
            "D3": {
                "file": "D3.topo.json",
                "generator_version": "1.0.0",
                "seed": seed,
                "set": "D3",
                "nodes": nodes,
                "ports": ports,
                "links": links,
                "groups": groups,
                "parent_groups": parent_groups,
                "child_groups": child_groups,
                "physical_links": physical_links,
                "l3_links": l3_links,
                "byte_len": byte_len,
                "sha256": sha256
            }
        }
    });
    fs::write(
        fixtures.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

fn read_jsonl(path: &Path) -> Vec<Value> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn read_report(out: &Path) -> Value {
    serde_json::from_slice(&fs::read(out.join("report.json")).unwrap()).unwrap()
}

fn option<'a>(arguments: &'a [String], name: &str) -> Option<&'a str> {
    arguments
        .windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].as_str())
}

fn failure_reasons(failure: &Value) -> Vec<String> {
    failure["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|reason| reason.as_str().unwrap().to_owned())
        .collect()
}
