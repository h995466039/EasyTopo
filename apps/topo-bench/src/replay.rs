use crate::cli::{BenchMode, ReplayArgs, MAX_ROUND_TIMEOUT_SECONDS};
use crate::records::{
    checked_f64_to_u64, claimed_round_index, parse_jsonl, parse_jsonl_line,
    parse_strict_json_bytes, validate_record, JsonlEntry, ParsedJsonl, RecordExpectation,
    ValidatedRecord, MAX_TRACK_SECONDS, PRESENTATION_PROXY, STANDARD_TRACKS,
};
use crate::report::{
    build_report, build_scenario_report, write_reports, EnvironmentReport,
    FixtureEnvironmentReport, FontCandidateReport, ProtocolReport, RoundOutcome, ScenarioReport,
};
use crate::sampling::{
    append_process_artifact, count_cpu_samples, run_sampled_process, summarize_all_samples,
    summarize_sample_window, ProcessRunResult, ProcessRunSpec, SampleWindowSummary, WarmOutputSpec,
    CPU_PERCENT_BASIS, SAMPLING_INTERVAL_MS,
};
use crate::util::{
    absolutize, command_version, relative_path, sha256_bytes, sha256_file, truncate_file,
    unix_now_ms, workspace_root,
};
use crate::{CliError, ExitCode};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
use topo_fixtures::{BenchmarkManifest, SetKind};

#[derive(Debug)]
struct FixtureCatalog {
    manifest_path: PathBuf,
    manifest_sha256: String,
    manifest_generator_version: String,
    manifest_seed: u64,
    manifest_standard: bool,
    manifest_standard_reasons: Vec<String>,
    fixtures: BTreeMap<String, FixtureFile>,
}

#[derive(Debug)]
struct FixtureFile {
    set: SetKind,
    path: PathBuf,
    sha256: String,
    byte_len: u64,
}

struct ReplayContext<'a> {
    out_dir: &'a Path,
    desktop_bin: &'a Path,
    fixtures: &'a BTreeMap<String, FixtureFile>,
    runs: usize,
    tracks: &'a [String],
    seconds: f64,
    round_timeout: Duration,
    bench_capture_dir: Option<&'a Path>,
    logical_cpus: usize,
}

pub fn run_replay(args: ReplayArgs) -> Result<ExitCode, CliError> {
    let workspace = workspace_root();
    let fixtures_dir = absolutize(&args.fixtures_dir).map_err(|error| {
        CliError::Runtime(format!("failed to resolve fixtures directory: {error}"))
    })?;
    let out_dir = absolutize(&args.out_dir).map_err(|error| {
        CliError::Runtime(format!("failed to resolve output directory: {error}"))
    })?;
    let desktop_bin = match &args.desktop_bin {
        Some(path) => absolutize(path).map_err(|error| {
            CliError::Runtime(format!("failed to resolve desktop binary path: {error}"))
        })?,
        None => workspace.join(format!(
            "target/release/desktop{}",
            std::env::consts::EXE_SUFFIX
        )),
    };
    if !desktop_bin.is_file() {
        return Err(CliError::Runtime(format!(
            "desktop binary not found at {}; build it first with `cargo build --release -p desktop`",
            desktop_bin.display()
        )));
    }

    let bench_capture_dir = match &args.bench_capture_dir {
        Some(path) => {
            fs::create_dir_all(path).map_err(|error| {
                CliError::Runtime(format!(
                    "failed to create capture directory {}: {error}",
                    path.display()
                ))
            })?;
            Some(path.clone())
        }
        None => None,
    };

    let catalog = load_fixture_catalog(&fixtures_dir, &args.sets)?;
    let mut environment = collect_environment(&workspace, &desktop_bin, &catalog)?;
    if !args.seconds.is_finite() || args.seconds <= 0.0 || args.seconds > MAX_TRACK_SECONDS {
        return Err(CliError::Usage(format!(
            "track seconds must be a finite number in (0, {MAX_TRACK_SECONDS}]"
        )));
    }
    let default_timeout_seconds = args.seconds * args.tracks.len() as f64 + 45.0;
    let timeout_seconds = args
        .round_timeout_seconds
        .unwrap_or(default_timeout_seconds);
    if !timeout_seconds.is_finite()
        || timeout_seconds <= 0.0
        || timeout_seconds > MAX_ROUND_TIMEOUT_SECONDS
    {
        return Err(CliError::Usage(format!(
            "round timeout must be a finite number in (0, {MAX_ROUND_TIMEOUT_SECONDS}]"
        )));
    }
    let round_timeout_ms_f64 = (timeout_seconds * 1_000.0).ceil();
    let round_timeout_ms = checked_f64_to_u64(round_timeout_ms_f64).ok_or_else(|| {
        CliError::Usage("round timeout milliseconds cannot be represented safely".to_owned())
    })?;
    let round_timeout = Duration::try_from_secs_f64(timeout_seconds).map_err(|error| {
        CliError::Usage(format!(
            "round timeout cannot be represented safely: {error}"
        ))
    })?;
    let round_timeout_source = if args.round_timeout_seconds.is_some() {
        "override".to_owned()
    } else {
        "default: seconds * tracks + 45s".to_owned()
    };
    let standard_protocol_reasons =
        standard_protocol_reasons(&args, &catalog.manifest_standard_reasons);
    let standard_protocol = standard_protocol_reasons.is_empty();
    let protocol = ProtocolReport {
        runs: args.runs,
        sets: args.sets.iter().map(|set| set.label().to_owned()).collect(),
        modes: args
            .modes
            .iter()
            .map(|mode| mode.label().to_owned())
            .collect(),
        tracks: args.tracks.clone(),
        seconds: args.seconds,
        standard_protocol,
        standard_protocol_reasons,
        round_timeout_ms,
        round_timeout_source,
        sampling_interval_ms: SAMPLING_INTERVAL_MS,
        cpu_percent_basis: CPU_PERCENT_BASIS,
        cpu_refresh_interval_ms: SAMPLING_INTERVAL_MS,
        presentation_proxy: PRESENTATION_PROXY,
        bench_capture_dir: bench_capture_dir
            .as_ref()
            .map(|path| path.display().to_string()),
    };

    prepare_output_tree(&out_dir)?;
    let context = ReplayContext {
        out_dir: &out_dir,
        desktop_bin: &desktop_bin,
        fixtures: &catalog.fixtures,
        runs: args.runs,
        tracks: &args.tracks,
        seconds: args.seconds,
        round_timeout,
        bench_capture_dir: bench_capture_dir.as_deref(),
        logical_cpus: environment.logical_cpus,
    };

    let mut scenarios = Vec::new();
    for &set in &args.sets {
        let fixture = context
            .fixtures
            .get(set.label())
            .expect("fixture catalog was verified for every requested set");
        for &mode in &args.modes {
            eprintln!(
                "[topo-bench] replay set={} mode={} runs={} tracks={} seconds={} timeout_ms={}",
                set.label(),
                mode.label(),
                args.runs,
                args.tracks.join(","),
                args.seconds,
                round_timeout_ms
            );
            let mut outcomes = match mode {
                BenchMode::Cold => run_cold_scenario(&context, set, fixture)?,
                BenchMode::Warm => run_warm_scenario(&context, set, fixture)?,
            };
            let report = finalize_scenario(&context, set, mode, &mut outcomes)?;
            eprintln!(
                "[topo-bench] finished set={} mode={} raw={} completed={} failed={}",
                set.label(),
                mode.label(),
                report.raw_record_count,
                report.completed_rounds,
                report.failed_rounds
            );
            scenarios.push(report);
        }
    }

    environment.power_source_at_end = collect_power_source();
    let report = build_report(environment, protocol, scenarios, unix_now_ms());
    write_reports(&out_dir, &report).map_err(|error| {
        CliError::Runtime(format!(
            "failed to write reports under {}: {error}",
            out_dir.display()
        ))
    })?;
    println!(
        "replay complete: expected_rounds={} raw_records={} completed={} failed={} report_json={} report_md={}",
        report.totals.expected_rounds,
        report.totals.raw_record_count,
        report.totals.completed_rounds,
        report.totals.failed_rounds,
        out_dir.join("report.json").display(),
        out_dir.join("report.md").display()
    );
    if report.totals.failed_rounds == 0 {
        Ok(ExitCode::Success)
    } else {
        Ok(ExitCode::ReplayHadFailures)
    }
}

#[derive(Clone, Copy)]
struct StandardFixtureSpec {
    set: SetKind,
    nodes: usize,
    ports: usize,
    links: usize,
    groups: usize,
    parent_groups: usize,
    child_groups: usize,
    physical_links: usize,
    l3_links: usize,
    byte_len: usize,
    sha256: &'static str,
}

const STANDARD_FIXTURES: [StandardFixtureSpec; 2] = [
    StandardFixtureSpec {
        set: SetKind::D3,
        nodes: 3_000,
        ports: 18_000,
        links: 9_000,
        groups: 180,
        parent_groups: 30,
        child_groups: 150,
        physical_links: 6_000,
        l3_links: 3_000,
        byte_len: 2_837_413,
        sha256: "e85400b49964f240f8feacde5f028fc788fe7656a99a774d689332ed450c8eba",
    },
    StandardFixtureSpec {
        set: SetKind::D10,
        nodes: 10_000,
        ports: 60_000,
        links: 30_000,
        groups: 600,
        parent_groups: 100,
        child_groups: 500,
        physical_links: 20_000,
        l3_links: 10_000,
        byte_len: 9_457_735,
        sha256: "6e507647bfeb00a8aa5b84ebb1de1ca9368b61a3594f0d67f3b1169e1a63f35f",
    },
];

fn standard_protocol_reasons(
    args: &ReplayArgs,
    manifest_standard_reasons: &[String],
) -> Vec<String> {
    let mut reasons = manifest_standard_reasons.to_vec();
    let sets = args
        .sets
        .iter()
        .map(|set| set.label())
        .collect::<HashSet<_>>();
    if args.sets.len() != 2 || !sets.contains("D3") || !sets.contains("D10") {
        reasons.push("sets must be exactly D3,D10".to_owned());
    }
    if args.runs != 20 {
        reasons.push("runs must be 20".to_owned());
    }
    let modes = args.modes.iter().copied().collect::<HashSet<_>>();
    if modes.len() != 2 || !modes.contains(&BenchMode::Cold) || !modes.contains(&BenchMode::Warm) {
        reasons.push("modes must be cold,warm".to_owned());
    }
    let tracks = args
        .tracks
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    if tracks.len() != STANDARD_TRACKS.len()
        || !STANDARD_TRACKS.iter().all(|track| tracks.contains(track))
    {
        reasons.push("tracks must be pan,zoom,node_drag,group_drag".to_owned());
    }
    if (args.seconds - 15.0).abs() > 1.0e-9 {
        reasons.push("seconds must be 15".to_owned());
    }
    reasons
}

fn standard_manifest_reasons(manifest: &BenchmarkManifest) -> Vec<String> {
    let mut reasons = Vec::new();
    if manifest.generator_version != "1.0.0" {
        reasons.push(format!(
            "manifest generator_version must be 1.0.0, got {:?}",
            manifest.generator_version
        ));
    }
    if manifest.seed != 42 {
        reasons.push(format!("manifest seed must be 42, got {}", manifest.seed));
    }
    for expected in STANDARD_FIXTURES {
        let label = expected.set.label();
        let Some(entry) = manifest.sets.get(label) else {
            reasons.push(format!("manifest is missing standard fixture {label}"));
            continue;
        };
        let stats = &entry.stats;
        let mismatches = [
            ("generator_version", stats.generator_version != "1.0.0"),
            ("seed", stats.seed != 42),
            ("set", stats.set != expected.set),
            ("nodes", stats.nodes != expected.nodes),
            ("ports", stats.ports != expected.ports),
            ("links", stats.links != expected.links),
            ("groups", stats.groups != expected.groups),
            (
                "parent_groups",
                stats.parent_groups != expected.parent_groups,
            ),
            ("child_groups", stats.child_groups != expected.child_groups),
            (
                "physical_links",
                stats.physical_links != expected.physical_links,
            ),
            ("l3_links", stats.l3_links != expected.l3_links),
            ("byte_len", entry.byte_len != expected.byte_len),
            (
                "sha256",
                !entry.sha256.eq_ignore_ascii_case(expected.sha256),
            ),
        ];
        for (field, mismatch) in mismatches {
            if mismatch {
                reasons.push(format!(
                    "manifest {label}.{field} does not match the standard fixture"
                ));
            }
        }
    }
    reasons
}

fn load_fixture_catalog(fixtures_dir: &Path, sets: &[SetKind]) -> Result<FixtureCatalog, CliError> {
    let manifest_path = fixtures_dir.join("manifest.json");
    let manifest_bytes = fs::read(&manifest_path).map_err(|error| {
        CliError::Runtime(format!(
            "failed to read fixture manifest {}: {error}",
            manifest_path.display()
        ))
    })?;
    let manifest_sha256 = sha256_bytes(&manifest_bytes);
    let manifest_value = parse_strict_json_bytes(&manifest_bytes).map_err(|error| {
        CliError::Runtime(format!(
            "invalid fixture manifest {}: {error}",
            manifest_path.display()
        ))
    })?;
    let manifest: BenchmarkManifest = serde_json::from_value(manifest_value).map_err(|error| {
        CliError::Runtime(format!(
            "invalid fixture manifest {}: {error}",
            manifest_path.display()
        ))
    })?;
    let manifest_standard_reasons = standard_manifest_reasons(&manifest);
    let manifest_standard = manifest_standard_reasons.is_empty();
    let mut fixtures = BTreeMap::new();
    for &set in sets {
        let entry = manifest.sets.get(set.label()).ok_or_else(|| {
            CliError::Runtime(format!(
                "fixture manifest {} has no entry for {}",
                manifest_path.display(),
                set.label()
            ))
        })?;
        if entry.stats.set != set || entry.stats.seed != manifest.seed {
            return Err(CliError::Runtime(format!(
                "fixture manifest entry {} does not match set/seed",
                set.label()
            )));
        }
        let file_path = Path::new(&entry.file);
        let components = file_path.components().collect::<Vec<_>>();
        if components.len() != 1 || !matches!(components[0], Component::Normal(_)) {
            return Err(CliError::Runtime(format!(
                "fixture manifest entry {} has unsafe file path {:?}",
                set.label(),
                entry.file
            )));
        }
        let path = fixtures_dir.join(&entry.file);
        let metadata = fs::metadata(&path).map_err(|error| {
            CliError::Runtime(format!(
                "failed to inspect fixture {}: {error}",
                path.display()
            ))
        })?;
        if metadata.len() != entry.byte_len as u64 {
            return Err(CliError::Runtime(format!(
                "fixture size mismatch for {}: manifest={} actual={}",
                set.label(),
                entry.byte_len,
                metadata.len()
            )));
        }
        let actual_sha256 = sha256_file(&path).map_err(|error| {
            CliError::Runtime(format!(
                "failed to hash fixture {}: {error}",
                path.display()
            ))
        })?;
        if !actual_sha256.eq_ignore_ascii_case(&entry.sha256) {
            return Err(CliError::Runtime(format!(
                "fixture hash mismatch for {}: manifest={} actual={actual_sha256}",
                set.label(),
                entry.sha256
            )));
        }
        let canonical_path = fs::canonicalize(&path).map_err(|error| {
            CliError::Runtime(format!(
                "failed to canonicalize fixture {}: {error}",
                path.display()
            ))
        })?;
        fixtures.insert(
            set.label().to_owned(),
            FixtureFile {
                set,
                path: canonical_path,
                sha256: actual_sha256,
                byte_len: metadata.len(),
            },
        );
    }
    Ok(FixtureCatalog {
        manifest_path,
        manifest_sha256,
        manifest_generator_version: manifest.generator_version,
        manifest_seed: manifest.seed,
        manifest_standard,
        manifest_standard_reasons,
        fixtures,
    })
}

fn collect_environment(
    workspace: &Path,
    desktop_bin: &Path,
    catalog: &FixtureCatalog,
) -> Result<EnvironmentReport, CliError> {
    let system = System::new_with_specifics(
        RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::everything())
            .with_cpu(CpuRefreshKind::nothing()),
    );
    let cpu_model = system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_owned())
        .filter(|brand| !brand.is_empty())
        .unwrap_or_else(|| "unknown".to_owned());
    let logical_cpus = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .ok()
        .or_else(|| {
            let count = system.cpus().len();
            (count > 0).then_some(count)
        })
        .filter(|count| *count > 0)
        .unwrap_or(1);
    let total_memory_bytes = system.total_memory();
    let os = System::long_os_version()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| std::env::consts::OS.to_owned());
    let arch = System::cpu_arch();
    let desktop_bin_sha256 = sha256_file(desktop_bin).map_err(|error| {
        CliError::Runtime(format!(
            "failed to hash desktop binary {}: {error}",
            desktop_bin.display()
        ))
    })?;
    let desktop_bin_size_bytes = fs::metadata(desktop_bin)
        .map_err(|error| {
            CliError::Runtime(format!(
                "failed to inspect desktop binary {}: {error}",
                desktop_bin.display()
            ))
        })?
        .len();
    let system_load_1m = {
        let load = System::load_average().one;
        load.is_finite().then_some(load)
    };
    let thermal_state = collect_thermal_state();
    let power_source_at_start = collect_power_source();
    let font_candidates = collect_font_candidates();
    let cargo_lock_path = workspace.join("Cargo.lock");
    let cargo_lock_path_display = cargo_lock_path
        .is_file()
        .then(|| cargo_lock_path.display().to_string());
    let cargo_lock_sha256 = cargo_lock_path
        .is_file()
        .then(|| sha256_file(&cargo_lock_path).ok())
        .flatten();
    let fixtures = catalog
        .fixtures
        .values()
        .map(|fixture| {
            (
                fixture.set.label().to_owned(),
                FixtureEnvironmentReport {
                    path: fixture.path.display().to_string(),
                    sha256: fixture.sha256.clone(),
                    byte_len: fixture.byte_len,
                },
            )
        })
        .collect();
    Ok(EnvironmentReport {
        cpu_model,
        logical_cpus,
        total_memory_bytes,
        os,
        arch,
        system_load_1m,
        thermal_state,
        power_source_at_start,
        power_source_at_end: "unknown".to_owned(),
        filesystem_cache_policy: crate::report::FILESYSTEM_CACHE_POLICY,
        font_candidates,
        desktop_bin: desktop_bin.display().to_string(),
        desktop_bin_sha256,
        desktop_bin_size_bytes,
        fixture_manifest_path: catalog.manifest_path.display().to_string(),
        fixture_manifest_sha256: catalog.manifest_sha256.clone(),
        fixture_manifest_generator_version: catalog.manifest_generator_version.clone(),
        fixture_manifest_seed: catalog.manifest_seed,
        fixture_manifest_standard: catalog.manifest_standard,
        fixtures,
        cargo_lock_path: cargo_lock_path_display,
        cargo_lock_sha256,
        rust_version: command_version("rustc", "-V"),
        cargo_version: command_version("cargo", "-V"),
    })
}

fn collect_thermal_state() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("pmset")
            .args(["-g", "therm"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

fn collect_power_source() -> String {
    #[cfg(target_os = "macos")]
    {
        let Ok(output) = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output()
        else {
            return "unknown".to_owned();
        };
        if !output.status.success() {
            return "unknown".to_owned();
        }
        let first_line = output
            .stdout
            .split(|byte| *byte == b'\n')
            .next()
            .unwrap_or_default();
        classify_power_source_line(&String::from_utf8_lossy(first_line)).to_owned()
    }
    #[cfg(not(target_os = "macos"))]
    {
        "unknown".to_owned()
    }
}

#[cfg(any(target_os = "macos", test))]
fn classify_power_source_line(line: &str) -> &'static str {
    let normalized = line.to_ascii_lowercase();
    if normalized.contains("ac power") {
        "AC"
    } else if normalized.contains("battery power") {
        "Battery"
    } else {
        "unknown"
    }
}

#[cfg(target_os = "windows")]
fn collect_font_candidates() -> Vec<FontCandidateReport> {
    let Some(root) = std::env::var_os("WINDIR")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("SystemRoot").filter(|value| !value.is_empty()))
    else {
        return Vec::new();
    };
    let fonts_dir = PathBuf::from(root).join("Fonts");
    ["msyh.ttc", "msyhbd.ttc", "msyhl.ttc"]
        .into_iter()
        .map(|name| {
            let path = fonts_dir.join(name);
            FontCandidateReport {
                path: path.display().to_string(),
                exists: path.is_file(),
            }
        })
        .collect()
}

#[cfg(not(target_os = "windows"))]
fn collect_font_candidates() -> Vec<FontCandidateReport> {
    let mut candidates = BTreeMap::<String, bool>::new();
    let mut known = vec![
        PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
        PathBuf::from("/System/Library/Fonts/Supplemental/PingFang.ttc"),
        PathBuf::from("/Library/Fonts/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/System/Library/Fonts/Supplemental/NotoSansCJK-Regular.ttc"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        known.push(PathBuf::from(home).join("Library/Fonts/NotoSansCJK-Regular.ttc"));
    }
    let mut directories = vec![
        PathBuf::from("/System/Library/Fonts"),
        PathBuf::from("/System/Library/Fonts/Supplemental"),
        PathBuf::from("/Library/Fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        directories.push(PathBuf::from(home).join("Library/Fonts"));
    }
    for path in known {
        candidates.insert(path.display().to_string(), path.is_file());
    }
    for directory in directories {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let extension = path
                .extension()
                .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let is_font = matches!(extension.as_str(), "ttf" | "ttc" | "otf");
            if is_font && (name.contains("pingfang") || name.contains("noto")) {
                candidates.insert(path.display().to_string(), true);
            }
        }
    }
    candidates
        .into_iter()
        .map(|(path, exists)| FontCandidateReport { path, exists })
        .collect()
}

fn prepare_output_tree(out_dir: &Path) -> Result<(), CliError> {
    fs::create_dir_all(out_dir).map_err(|error| {
        CliError::Runtime(format!(
            "failed to create output directory {}: {error}",
            out_dir.display()
        ))
    })?;
    for directory in ["raw", "process", "failures", "desktop", "logs"] {
        let path = out_dir.join(directory);
        if path.exists() {
            fs::remove_dir_all(&path).map_err(|error| {
                CliError::Runtime(format!(
                    "failed to clean previous artifact directory {}: {error}",
                    path.display()
                ))
            })?;
        }
        fs::create_dir_all(&path).map_err(|error| {
            CliError::Runtime(format!(
                "failed to create artifact directory {}: {error}",
                path.display()
            ))
        })?;
    }
    Ok(())
}

fn run_cold_scenario(
    context: &ReplayContext<'_>,
    set: SetKind,
    fixture: &FixtureFile,
) -> Result<Vec<RoundOutcome>, CliError> {
    let stem = format!("{}-cold", set.label());
    let process_path = context
        .out_dir
        .join("process")
        .join(format!("{stem}.jsonl"));
    let process_rel = relative_path(context.out_dir, &process_path);
    truncate_file(&process_path).map_err(|error| {
        CliError::Runtime(format!(
            "failed to prepare process artifact {}: {error}",
            process_path.display()
        ))
    })?;
    let desktop_dir = context.out_dir.join("desktop").join(&stem);
    fs::create_dir_all(&desktop_dir).map_err(|error| {
        CliError::Runtime(format!(
            "failed to create desktop output directory {}: {error}",
            desktop_dir.display()
        ))
    })?;
    let mut outcomes = Vec::with_capacity(context.runs);
    for round_index in 0..context.runs {
        let output_path = desktop_dir.join(format!("round-{round_index:05}.jsonl"));
        let _ = fs::remove_file(&output_path);
        let stdout_path = context
            .out_dir
            .join("logs")
            .join(format!("{stem}-round-{round_index:05}.stdout.log"));
        let stderr_path = context
            .out_dir
            .join("logs")
            .join(format!("{stem}-round-{round_index:05}.stderr.log"));
        let args = desktop_arguments(
            context,
            BenchMode::Cold,
            set,
            fixture,
            &output_path,
            round_index,
            1,
        );
        let mut run_spec = ProcessRunSpec {
            program: context.desktop_bin.to_path_buf(),
            args,
            stdout_path,
            stderr_path,
            round_timeout: context.round_timeout,
            warm_output: None,
            logical_cpus: context.logical_cpus,
            sampling_interval: Duration::from_millis(SAMPLING_INTERVAL_MS),
        };
        let run = run_sampled_process(&mut run_spec)
            .map_err(|error| CliError::Runtime(format!("failed to launch desktop: {error}")))?;
        let process_id = format!("{}-cold-round-{round_index:05}", set.label());
        append_process_artifact(
            &process_path,
            set.label(),
            "cold",
            &process_id,
            run.pid,
            Some(round_index),
            &run.samples,
        )
        .map_err(|error| {
            CliError::Runtime(format!(
                "failed to append process samples {}: {error}",
                process_path.display()
            ))
        })?;

        let (bytes, output_size, output_sha, read_error) = read_desktop_output(&output_path);
        let lifetime = summarize_all_samples(&run.samples);
        let lifetime_cpu_sample_count = count_cpu_samples(&run.samples, None);
        let mut reasons = Vec::new();
        reasons.extend(collect_process_failure_reasons(&run));
        if let Some(error) = read_error {
            push_reason(&mut reasons, format!("desktop_output_read_error: {error}"));
        }
        let parsed = parse_jsonl(&bytes);
        let record = evaluate_cold_jsonl(&parsed, context, set, fixture, round_index, &mut reasons);
        if record.is_some() && lifetime.sample_count == 0 {
            push_reason(&mut reasons, "missing_process_samples".to_owned());
        }
        let mut record = record;
        if let Some(validated) = record.as_mut() {
            let round_window = Some((
                validated.round_started_unix_ms,
                validated.round_finished_unix_ms,
            ));
            let process_field = build_process_field(ProcessFieldContext {
                run: &run,
                process_id: &process_id,
                samples_artifact: &process_rel,
                matched: &lifetime,
                matched_cpu_sample_count: lifetime_cpu_sample_count,
                lifetime: &lifetime,
                lifetime_cpu_sample_count,
                round_window,
                association: "process_lifetime",
                logical_cpus: context.logical_cpus,
                sampling_error_times_unix_ms: &run.sampling_error_times_unix_ms,
            });
            attach_runner_fields(validated, process_field, &reasons);
        }
        let stderr_excerpt = if reasons.is_empty() {
            None
        } else {
            run.stderr_excerpt()
        };
        outcomes.push(RoundOutcome {
            round_index,
            record,
            raw_line: None,
            reasons,
            process_summary: lifetime,
            cpu_sample_count: lifetime_cpu_sample_count,
            exit_code: run.exit_code,
            termination_signal: run.termination_signal,
            timed_out: run.timed_out,
            desktop_output: relative_path(context.out_dir, &output_path),
            stdout_log: relative_path(context.out_dir, &run.stdout_path),
            stderr_log: relative_path(context.out_dir, &run.stderr_path),
            desktop_output_bytes: output_size,
            desktop_output_sha256: output_sha,
            stderr_excerpt,
        });
    }
    Ok(outcomes)
}

fn evaluate_cold_jsonl(
    parsed: &ParsedJsonl,
    context: &ReplayContext<'_>,
    set: SetKind,
    fixture: &FixtureFile,
    round_index: usize,
    reasons: &mut Vec<String>,
) -> Option<ValidatedRecord> {
    if let Some(tail) = &parsed.incomplete_tail {
        push_reason(
            reasons,
            format!(
                "incomplete_jsonl(line {}): {}; excerpt={:?}",
                tail.line_number, tail.error, tail.raw_excerpt
            ),
        );
    }
    match parsed.entries.as_slice() {
        [] => {
            push_reason(
                reasons,
                "missing_record: desktop produced no complete JSONL record".to_owned(),
            );
            None
        }
        [JsonlEntry::Complete { value, .. }] => {
            let expectation = record_expectation(context, set, fixture, "cold", round_index);
            match validate_record(value.clone(), &expectation) {
                Ok(record) => {
                    for failure in &record.failures {
                        push_reason(reasons, failure.clone());
                    }
                    Some(record)
                }
                Err(error) => {
                    push_reason(reasons, format!("validation_error: {error}"));
                    None
                }
            }
        }
        [JsonlEntry::Invalid {
            line_number,
            error,
            raw_excerpt,
        }] => {
            push_reason(
                reasons,
                format!("invalid_jsonl(line {line_number}): {error}; excerpt={raw_excerpt:?}"),
            );
            None
        }
        entries => {
            push_reason(
                reasons,
                format!(
                    "invalid_jsonl: expected exactly 1 complete record, found {}",
                    entries.len()
                ),
            );
            None
        }
    }
}

fn run_warm_scenario(
    context: &ReplayContext<'_>,
    set: SetKind,
    fixture: &FixtureFile,
) -> Result<Vec<RoundOutcome>, CliError> {
    let stem = format!("{}-warm", set.label());
    let process_path = context
        .out_dir
        .join("process")
        .join(format!("{stem}.jsonl"));
    let process_rel = relative_path(context.out_dir, &process_path);
    truncate_file(&process_path).map_err(|error| {
        CliError::Runtime(format!(
            "failed to prepare process artifact {}: {error}",
            process_path.display()
        ))
    })?;
    let desktop_dir = context.out_dir.join("desktop").join(&stem);
    fs::create_dir_all(&desktop_dir).map_err(|error| {
        CliError::Runtime(format!(
            "failed to create desktop output directory {}: {error}",
            desktop_dir.display()
        ))
    })?;
    let output_path = desktop_dir.join("rounds.jsonl");
    let _ = fs::remove_file(&output_path);
    let stdout_path = context
        .out_dir
        .join("logs")
        .join(format!("{stem}.stdout.log"));
    let stderr_path = context
        .out_dir
        .join("logs")
        .join(format!("{stem}.stderr.log"));
    let args = desktop_arguments(
        context,
        BenchMode::Warm,
        set,
        fixture,
        &output_path,
        0,
        context.runs,
    );
    let mut next_expected_round = 0_usize;
    let warm_output = WarmOutputSpec::new(output_path.clone(), move |line_number, line| {
        if next_expected_round >= context.runs {
            return false;
        }
        let JsonlEntry::Complete { value, .. } = parse_jsonl_line(line_number, line) else {
            return false;
        };
        let expectation = record_expectation(context, set, fixture, "warm", next_expected_round);
        match validate_record(value, &expectation) {
            Ok(record) if record.failures.is_empty() => {
                next_expected_round += 1;
                true
            }
            _ => false,
        }
    });
    let mut run_spec = ProcessRunSpec {
        program: context.desktop_bin.to_path_buf(),
        args,
        stdout_path,
        stderr_path,
        round_timeout: context.round_timeout,
        warm_output: Some(warm_output),
        logical_cpus: context.logical_cpus,
        sampling_interval: Duration::from_millis(SAMPLING_INTERVAL_MS),
    };
    let run = run_sampled_process(&mut run_spec)
        .map_err(|error| CliError::Runtime(format!("failed to launch desktop: {error}")))?;
    let process_id = format!("{}-warm", set.label());
    append_process_artifact(
        &process_path,
        set.label(),
        "warm",
        &process_id,
        run.pid,
        None,
        &run.samples,
    )
    .map_err(|error| {
        CliError::Runtime(format!(
            "failed to append process samples {}: {error}",
            process_path.display()
        ))
    })?;

    let (bytes, output_size, output_sha, read_error) = read_desktop_output(&output_path);
    let parsed = parse_jsonl(&bytes);
    let lifetime = summarize_all_samples(&run.samples);
    let lifetime_cpu_sample_count = count_cpu_samples(&run.samples, None);
    let mut process_reasons = collect_process_failure_reasons(&run);
    let mut records = (0..context.runs).map(|_| None).collect::<Vec<_>>();
    let mut raw_lines = (0..context.runs).map(|_| None).collect::<Vec<_>>();
    let mut round_reasons = (0..context.runs).map(|_| Vec::new()).collect::<Vec<_>>();
    let mut seen = vec![false; context.runs];
    let mut next_expected = 0_usize;
    let mut orphan_issues = Vec::new();
    if let Some(error) = read_error {
        orphan_issues.push(format!("desktop_output_read_error: {error}"));
    }
    for entry in &parsed.entries {
        match entry {
            JsonlEntry::Invalid {
                line_number,
                error,
                raw_excerpt,
            } => {
                let target = next_expected.min(context.runs.saturating_sub(1));
                push_reason(
                    &mut round_reasons[target],
                    format!("invalid_jsonl(line {line_number}): {error}; excerpt={raw_excerpt:?}"),
                );
            }
            JsonlEntry::Complete { line_number, value } => {
                let Some(round_index) = claimed_round_index(value) else {
                    let target = next_expected.min(context.runs.saturating_sub(1));
                    push_reason(
                        &mut round_reasons[target],
                        format!(
                            "validation_error(line {line_number}): missing or invalid round_index"
                        ),
                    );
                    continue;
                };
                if round_index >= context.runs {
                    let target = next_expected.min(context.runs.saturating_sub(1));
                    push_reason(
                        &mut round_reasons[target],
                        format!(
                            "validation_error(line {line_number}): round_index {round_index} is outside 0..{}",
                            context.runs
                        ),
                    );
                    continue;
                }
                if seen[round_index] {
                    push_reason(
                        &mut round_reasons[round_index],
                        format!("duplicate_round_record(line {line_number})"),
                    );
                    continue;
                }
                if round_index != next_expected {
                    push_reason(
                        &mut round_reasons[round_index],
                        format!(
                            "out_of_order_round_record(line {line_number}): expected {next_expected}, got {round_index}"
                        ),
                    );
                }
                seen[round_index] = true;
                let expectation = record_expectation(context, set, fixture, "warm", round_index);
                match validate_record(value.clone(), &expectation) {
                    Ok(record) => {
                        for failure in &record.failures {
                            push_reason(&mut round_reasons[round_index], failure.clone());
                        }
                        records[round_index] = Some(record);
                        raw_lines[round_index] = Some(*line_number);
                        if round_index == next_expected {
                            next_expected += 1;
                        }
                    }
                    Err(error) => {
                        push_reason(
                            &mut round_reasons[round_index],
                            format!("validation_error(line {line_number}): {error}"),
                        );
                        if round_index == next_expected {
                            next_expected += 1;
                        }
                    }
                }
            }
        }
    }
    if let Some(tail) = &parsed.incomplete_tail {
        orphan_issues.push(format!(
            "incomplete_jsonl(line {}): {}; excerpt={:?}",
            tail.line_number, tail.error, tail.raw_excerpt
        ));
    }
    for issue in orphan_issues {
        let target = next_expected.min(context.runs.saturating_sub(1));
        push_reason(&mut round_reasons[target], issue);
    }

    let round_windows = records
        .iter()
        .map(|record| {
            record.as_ref().map(|validated| {
                (
                    validated.round_started_unix_ms,
                    validated.round_finished_unix_ms,
                )
            })
        })
        .collect::<Vec<_>>();
    let mut round_sampling_error_times_unix_ms = vec![Vec::new(); context.runs];
    let sampling_error_fallback = route_targeted_sampling_errors(
        &run,
        &round_windows,
        &mut round_sampling_error_times_unix_ms,
        &mut process_reasons,
    );
    let process_failure_round = attach_process_level_failure(
        &process_reasons,
        sampling_error_fallback.required,
        &round_windows,
        &mut round_reasons,
        run.timed_out,
    );
    apply_warm_sampling_errors(
        &run,
        sampling_error_fallback,
        process_failure_round,
        &mut round_sampling_error_times_unix_ms,
        &mut round_reasons,
    );

    for index in 0..context.runs {
        if records[index].is_none() && round_reasons[index].is_empty() {
            push_reason(
                &mut round_reasons[index],
                format!(
                    "missing_record: expected {} complete JSONL records, found {}",
                    context.runs,
                    parsed
                        .entries
                        .iter()
                        .filter(|entry| matches!(entry, JsonlEntry::Complete { .. }))
                        .count()
                ),
            );
        }
    }

    let any_failure = round_reasons.iter().any(|reasons| !reasons.is_empty());
    let stderr_excerpt = if any_failure {
        run.stderr_excerpt()
    } else {
        None
    };
    let desktop_output = relative_path(context.out_dir, &output_path);
    let stdout_log = relative_path(context.out_dir, &run.stdout_path);
    let stderr_log = relative_path(context.out_dir, &run.stderr_path);
    let mut outcomes = Vec::with_capacity(context.runs);
    for round_index in 0..context.runs {
        let mut reasons = round_reasons[round_index].clone();
        let mut record = records[round_index].take();
        let round_window = record.as_ref().map(|validated| {
            (
                validated.round_started_unix_ms,
                validated.round_finished_unix_ms,
            )
        });
        let matched = record
            .as_ref()
            .map_or_else(SampleWindowSummary::default, |validated| {
                summarize_sample_window(
                    &run.samples,
                    Some((
                        validated.round_started_unix_ms,
                        validated.round_finished_unix_ms,
                    )),
                )
            });
        let cpu_sample_count =
            round_window.map_or(0, |window| count_cpu_samples(&run.samples, Some(window)));
        if record.is_some() && matched.sample_count == 0 {
            push_reason(&mut reasons, "missing_process_samples".to_owned());
        }
        if let Some(validated) = record.as_mut() {
            let process_field = build_process_field(ProcessFieldContext {
                run: &run,
                process_id: &process_id,
                samples_artifact: &process_rel,
                matched: &matched,
                matched_cpu_sample_count: cpu_sample_count,
                lifetime: &lifetime,
                lifetime_cpu_sample_count,
                round_window,
                association: "round_started_unix_ms..=round_finished_unix_ms",
                logical_cpus: context.logical_cpus,
                sampling_error_times_unix_ms: &round_sampling_error_times_unix_ms[round_index],
            });
            attach_runner_fields(validated, process_field, &reasons);
        }
        outcomes.push(RoundOutcome {
            round_index,
            record,
            raw_line: raw_lines[round_index],
            reasons: reasons.clone(),
            process_summary: matched,
            cpu_sample_count,
            exit_code: if process_failure_round == Some(round_index) {
                run.exit_code
            } else {
                None
            },
            termination_signal: if process_failure_round == Some(round_index) {
                run.termination_signal
            } else {
                None
            },
            timed_out: process_failure_round == Some(round_index) && run.timed_out,
            desktop_output: desktop_output.clone(),
            stdout_log: stdout_log.clone(),
            stderr_log: stderr_log.clone(),
            desktop_output_bytes: output_size,
            desktop_output_sha256: output_sha.clone(),
            stderr_excerpt: if reasons.is_empty() {
                None
            } else {
                stderr_excerpt.clone()
            },
        });
    }
    Ok(outcomes)
}

fn desktop_arguments(
    context: &ReplayContext<'_>,
    mode: BenchMode,
    set: SetKind,
    fixture: &FixtureFile,
    output_path: &Path,
    round_index: usize,
    bench_runs: usize,
) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--file"),
        fixture.path.as_os_str().to_os_string(),
        OsString::from("--bench-mode"),
        OsString::from(mode.label()),
        OsString::from("--bench-runs"),
        OsString::from(bench_runs.to_string()),
        OsString::from("--bench-round-index"),
        OsString::from(round_index.to_string()),
        OsString::from("--bench-set"),
        OsString::from(set.label()),
        OsString::from("--bench-output"),
        output_path.as_os_str().to_os_string(),
        OsString::from("--bench-tracks"),
        OsString::from(context.tracks.join(",")),
        OsString::from("--bench-seconds"),
        OsString::from(format_seconds(context.seconds)),
    ];
    if let Some(capture_dir) = context.bench_capture_dir {
        args.push(OsString::from("--bench-capture-dir"));
        args.push(capture_dir_for_run(capture_dir, set, mode, round_index).into_os_string());
    }
    args
}

fn capture_dir_for_run(
    capture_dir: &Path,
    set: SetKind,
    mode: BenchMode,
    round_index: usize,
) -> PathBuf {
    let scenario_dir = capture_dir.join(set.label()).join(mode.label());
    match mode {
        BenchMode::Cold => scenario_dir.join(format!("round-{round_index:05}")),
        BenchMode::Warm => scenario_dir,
    }
}

fn format_seconds(seconds: f64) -> String {
    if seconds.fract() == 0.0 {
        format!("{seconds:.0}")
    } else {
        seconds.to_string()
    }
}

fn record_expectation<'a>(
    context: &'a ReplayContext<'_>,
    set: SetKind,
    fixture: &'a FixtureFile,
    mode: &'a str,
    round_index: usize,
) -> RecordExpectation<'a> {
    RecordExpectation {
        set: set.label(),
        mode,
        fixture_sha256: &fixture.sha256,
        tracks: context.tracks,
        seconds: context.seconds,
        expected_round_index: Some(round_index),
    }
}

fn read_desktop_output(path: &Path) -> (Vec<u8>, Option<u64>, Option<String>, Option<String>) {
    match fs::read(path) {
        Ok(bytes) => {
            let byte_len = bytes.len() as u64;
            let sha256 = sha256_bytes(&bytes);
            (bytes, Some(byte_len), Some(sha256), None)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (Vec::new(), None, None, None)
        }
        Err(error) => (
            Vec::new(),
            None,
            None,
            Some(format!("{}: {error}", path.display())),
        ),
    }
}

fn collect_process_failure_reasons(run: &ProcessRunResult) -> Vec<String> {
    let mut reasons = Vec::new();
    if let Some(error) = &run.sampling_error {
        push_reason(
            &mut reasons,
            process_sampling_error_reason(error, &run.sampling_error_times_unix_ms),
        );
    }
    if run.exited_successfully() {
        return reasons;
    }
    if let Some(error) = &run.spawn_error {
        push_reason(&mut reasons, format!("spawn_error: {error}"));
    }
    if let Some(error) = &run.runtime_error {
        push_reason(&mut reasons, format!("runtime_error: {error}"));
    }
    if run.timed_out {
        push_reason(&mut reasons, "timeout".to_owned());
    }
    if !run.timed_out {
        if let Some(signal) = run.termination_signal {
            push_reason(&mut reasons, format!("terminated_by_signal: {signal}"));
        } else if run.spawn_error.is_none() && run.exit_code != Some(0) {
            push_reason(
                &mut reasons,
                match run.exit_code {
                    Some(code) => format!("nonzero_exit: {code}"),
                    None => "exit_status_unknown".to_owned(),
                },
            );
        }
    }
    reasons
}

fn process_sampling_error_reason(error: &str, times_unix_ms: &[u64]) -> String {
    let base = format!("process_sampling_error: {error}");
    if times_unix_ms.is_empty() {
        return base;
    }
    let times = times_unix_ms
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!("{base}; sampling_error_times_unix_ms=[{times}]")
}

#[derive(Debug, Default, PartialEq, Eq)]
struct SamplingErrorFallback {
    required: bool,
    times_unix_ms: Vec<u64>,
}

fn route_targeted_sampling_errors(
    run: &ProcessRunResult,
    round_windows: &[Option<(u64, u64)>],
    round_sampling_error_times_unix_ms: &mut [Vec<u64>],
    process_reasons: &mut Vec<String>,
) -> SamplingErrorFallback {
    if run.sampling_error.is_none() {
        return SamplingErrorFallback::default();
    }
    process_reasons.retain(|reason| !reason.starts_with("process_sampling_error:"));
    if run.sampling_error_times_unix_ms.is_empty() {
        return SamplingErrorFallback {
            required: true,
            times_unix_ms: Vec::new(),
        };
    }

    let mut unmatched_times = Vec::new();
    for &error_unix_ms in &run.sampling_error_times_unix_ms {
        let mut matched = false;
        for (round_index, window) in round_windows.iter().enumerate() {
            if window.is_some_and(|(started, finished)| {
                error_unix_ms >= started && error_unix_ms <= finished
            }) {
                round_sampling_error_times_unix_ms[round_index].push(error_unix_ms);
                matched = true;
            }
        }
        if !matched {
            unmatched_times.push(error_unix_ms);
        }
    }
    SamplingErrorFallback {
        required: !unmatched_times.is_empty(),
        times_unix_ms: unmatched_times,
    }
}

fn attach_process_level_failure(
    process_reasons: &[String],
    sampling_failure_required: bool,
    round_windows: &[Option<(u64, u64)>],
    round_reasons: &mut [Vec<String>],
    timed_out: bool,
) -> Option<usize> {
    if (process_reasons.is_empty() && !sampling_failure_required) || round_reasons.is_empty() {
        return None;
    }
    let failure_round = round_windows
        .iter()
        .position(Option::is_none)
        .unwrap_or(round_reasons.len() - 1);
    for reason in process_reasons {
        push_reason(&mut round_reasons[failure_round], reason.clone());
    }
    let not_run_reason = if timed_out {
        "not_run_after_timeout"
    } else {
        "not_run_after_process_failure"
    };
    for index in failure_round + 1..round_reasons.len() {
        if round_windows[index].is_none() && round_reasons[index].is_empty() {
            push_reason(&mut round_reasons[index], not_run_reason.to_owned());
        }
    }
    Some(failure_round)
}

fn apply_warm_sampling_errors(
    run: &ProcessRunResult,
    sampling_error_fallback: SamplingErrorFallback,
    process_failure_round: Option<usize>,
    round_sampling_error_times_unix_ms: &mut [Vec<u64>],
    round_reasons: &mut [Vec<String>],
) {
    let SamplingErrorFallback {
        required,
        times_unix_ms,
    } = sampling_error_fallback;
    let has_unmatched_times = !times_unix_ms.is_empty();
    if required {
        let failure_round = process_failure_round.expect("sampling failure has a failure round");
        round_sampling_error_times_unix_ms[failure_round].extend(times_unix_ms);
    }
    for times in round_sampling_error_times_unix_ms.iter_mut() {
        times.sort_unstable();
    }
    let Some(error) = &run.sampling_error else {
        return;
    };
    for (round_index, times) in round_sampling_error_times_unix_ms.iter().enumerate() {
        if !times.is_empty() {
            push_reason(
                &mut round_reasons[round_index],
                process_sampling_error_reason(error, times),
            );
        }
    }
    if required && !has_unmatched_times {
        let failure_round = process_failure_round.expect("sampling failure has a failure round");
        push_reason(
            &mut round_reasons[failure_round],
            process_sampling_error_reason(error, &[]),
        );
    }
}

struct ProcessFieldContext<'a> {
    run: &'a ProcessRunResult,
    process_id: &'a str,
    samples_artifact: &'a str,
    matched: &'a SampleWindowSummary,
    matched_cpu_sample_count: usize,
    lifetime: &'a SampleWindowSummary,
    lifetime_cpu_sample_count: usize,
    round_window: Option<(u64, u64)>,
    association: &'a str,
    logical_cpus: usize,
    sampling_error_times_unix_ms: &'a [u64],
}

fn build_process_field(context: ProcessFieldContext<'_>) -> Value {
    let ProcessFieldContext {
        run,
        process_id,
        samples_artifact,
        matched,
        matched_cpu_sample_count,
        lifetime,
        lifetime_cpu_sample_count,
        round_window,
        association,
        logical_cpus,
        sampling_error_times_unix_ms,
    } = context;
    let mut process = json!({
        "process_id": process_id,
        "root_pid": run.pid,
        "samples_artifact": samples_artifact,
        "sampling_interval_ms": SAMPLING_INTERVAL_MS,
        "cpu_refresh_interval_ms": SAMPLING_INTERVAL_MS,
        "cpu_percent_basis": CPU_PERCENT_BASIS,
        "logical_cpus": logical_cpus,
        "association": association,
        "round_window": round_window.map(|(started, finished)| {
            json!({
                "started_unix_ms": started,
                "finished_unix_ms": finished
            })
        }),
        "process_started_unix_ms": run.started_unix_ms,
        "process_finished_unix_ms": run.finished_unix_ms,
        "exit_code": run.exit_code,
        "termination_signal": run.termination_signal,
        "timed_out": run.timed_out,
        "spawn_error": run.spawn_error,
        "runtime_error": run.runtime_error,
        "sampling_error": run.sampling_error,
        "sample_count": matched.sample_count,
        "cpu_sample_count": matched_cpu_sample_count,
        "cpu_sample_missing_count": matched
            .sample_count
            .saturating_sub(matched_cpu_sample_count),
        "rss_bytes_peak": matched.rss_bytes_peak,
        "cpu_percent_peak": matched.cpu_percent_peak,
        "cpu_percent_single_core_equivalent_peak": matched.cpu_percent_single_core_equivalent_peak,
        "total_sample_count": run.samples.len(),
        "process_lifetime_cpu_sample_count": lifetime_cpu_sample_count,
        "process_lifetime_rss_bytes_peak": lifetime.rss_bytes_peak,
        "process_lifetime_cpu_percent_peak": lifetime.cpu_percent_peak
    });
    if !sampling_error_times_unix_ms.is_empty() {
        process
            .as_object_mut()
            .expect("process field is an object")
            .insert(
                "sampling_error_times_unix_ms".to_owned(),
                json!(sampling_error_times_unix_ms),
            );
    }
    process
}

fn attach_runner_fields(record: &mut ValidatedRecord, process: Value, reasons: &[String]) {
    if let Some(object) = record.value.as_object_mut() {
        object.insert("process".to_owned(), process);
        object.insert(
            "runner".to_owned(),
            json!({
                "schema_version": "m0-bench-runner-1",
                "status": if reasons.is_empty() { "ok" } else { "failed" },
                "failure_reasons": reasons
            }),
        );
    }
}

fn finalize_scenario(
    context: &ReplayContext<'_>,
    set: SetKind,
    mode: BenchMode,
    outcomes: &mut [RoundOutcome],
) -> Result<ScenarioReport, CliError> {
    let stem = format!("{}-{}", set.label(), mode.label());
    let raw_path = context.out_dir.join("raw").join(format!("{stem}.jsonl"));
    let failures_path = context
        .out_dir
        .join("failures")
        .join(format!("{stem}.jsonl"));
    let process_path = context
        .out_dir
        .join("process")
        .join(format!("{stem}.jsonl"));
    truncate_file(&raw_path).map_err(|error| {
        CliError::Runtime(format!(
            "failed to prepare raw file {}: {error}",
            raw_path.display()
        ))
    })?;
    truncate_file(&failures_path).map_err(|error| {
        CliError::Runtime(format!(
            "failed to prepare failures file {}: {error}",
            failures_path.display()
        ))
    })?;

    let raw_file = File::create(&raw_path).map_err(|error| {
        CliError::Runtime(format!("failed to open {}: {error}", raw_path.display()))
    })?;
    let mut raw_writer = BufWriter::new(raw_file);
    let mut raw_line = 0_usize;
    for outcome in outcomes.iter_mut() {
        if let Some(record) = &outcome.record {
            raw_line += 1;
            outcome.raw_line = Some(raw_line);
            serde_json::to_writer(&mut raw_writer, &record.value).map_err(|error| {
                CliError::Runtime(format!(
                    "failed to serialize raw record {}: {error}",
                    raw_path.display()
                ))
            })?;
            raw_writer.write_all(b"\n").map_err(|error| {
                CliError::Runtime(format!(
                    "failed to write raw record {}: {error}",
                    raw_path.display()
                ))
            })?;
        }
    }
    raw_writer.flush().map_err(|error| {
        CliError::Runtime(format!("failed to flush {}: {error}", raw_path.display()))
    })?;

    let failure_file = File::create(&failures_path).map_err(|error| {
        CliError::Runtime(format!(
            "failed to open {}: {error}",
            failures_path.display()
        ))
    })?;
    let mut failure_writer = BufWriter::new(failure_file);
    for outcome in outcomes.iter().filter(|outcome| !outcome.succeeded()) {
        let failure = json!({
            "schema_version": "m0-bench-failure-1",
            "set": set.label(),
            "mode": mode.label(),
            "round_index": outcome.round_index,
            "reasons": outcome.reasons,
            "exit_code": outcome.exit_code,
            "termination_signal": outcome.termination_signal,
            "timed_out": outcome.timed_out,
            "raw_line": outcome.raw_line,
            "desktop_output": outcome.desktop_output,
            "desktop_output_bytes": outcome.desktop_output_bytes,
            "desktop_output_sha256": outcome.desktop_output_sha256,
            "stdout_log": outcome.stdout_log,
            "stderr_log": outcome.stderr_log,
            "stderr_excerpt": outcome.stderr_excerpt,
            "process_rss_bytes_peak": outcome.process_summary.rss_bytes_peak,
            "process_cpu_percent_peak": outcome.process_summary.cpu_percent_peak
        });
        serde_json::to_writer(&mut failure_writer, &failure).map_err(|error| {
            CliError::Runtime(format!(
                "failed to serialize failure record {}: {error}",
                failures_path.display()
            ))
        })?;
        failure_writer.write_all(b"\n").map_err(|error| {
            CliError::Runtime(format!(
                "failed to write failure record {}: {error}",
                failures_path.display()
            ))
        })?;
    }
    failure_writer.flush().map_err(|error| {
        CliError::Runtime(format!(
            "failed to flush {}: {error}",
            failures_path.display()
        ))
    })?;

    Ok(build_scenario_report(
        set.label(),
        mode.label(),
        context.tracks,
        relative_path(context.out_dir, &raw_path),
        relative_path(context.out_dir, &process_path),
        relative_path(context.out_dir, &failures_path),
        outcomes,
    ))
}

fn push_reason(reasons: &mut Vec<String>, reason: String) {
    if !reasons.contains(&reason) {
        reasons.push(reason);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_warm_sampling_errors, attach_process_level_failure, build_process_field,
        classify_power_source_line, collect_process_failure_reasons, load_fixture_catalog,
        route_targeted_sampling_errors, standard_manifest_reasons, standard_protocol_reasons,
        ProcessFieldContext,
    };
    use crate::cli::{BenchMode, ReplayArgs};
    use crate::report::{build_scenario_report, RoundOutcome};
    use crate::sampling::{
        count_cpu_samples, summarize_all_samples, summarize_sample_window, ProcessRunResult,
        ProcessSample, SampleWindowSummary,
    };
    use crate::util::sha256_bytes;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use topo_fixtures::{BenchmarkManifest, FixtureStats, ManifestSet, SetKind};

    fn temp_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "topo-bench-replay-{name}-{}-{}",
            std::process::id(),
            crate::util::unix_now_ms()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn write_manifest(dir: &Path, sha256: &str) {
        let manifest = json!({
            "generator_version": "1.0.0",
            "seed": 42,
            "sets": {
                "D3": {
                    "file": "D3.topo.json",
                    "generator_version": "1.0.0",
                    "seed": 42,
                    "set": "D3",
                    "nodes": 3000,
                    "ports": 18000,
                    "links": 9000,
                    "groups": 180,
                    "parent_groups": 30,
                    "child_groups": 150,
                    "physical_links": 6000,
                    "l3_links": 3000,
                    "byte_len": 7,
                    "sha256": sha256
                }
            }
        });
        fs::write(
            dir.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn fixture_hash_mismatch_is_rejected_before_replay() {
        let dir = temp_dir("hash");
        fs::write(dir.join("D3.topo.json"), b"fixture").unwrap();
        write_manifest(
            &dir,
            "0000000000000000000000000000000000000000000000000000000000000000",
        );
        let error = load_fixture_catalog(&dir, &[SetKind::D3]).unwrap_err();
        assert!(error.to_string().contains("fixture hash mismatch"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn fixture_hash_match_is_accepted() {
        let dir = temp_dir("hash-ok");
        let bytes = b"fixture";
        fs::write(dir.join("D3.topo.json"), bytes).unwrap();
        write_manifest(&dir, &sha256_bytes(bytes));
        let catalog = load_fixture_catalog(&dir, &[SetKind::D3]).unwrap();
        assert_eq!(catalog.fixtures["D3"].byte_len, 7);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn standard_protocol_requires_standard_sets_manifest_modes_runs_tracks_and_seconds() {
        let mut args = ReplayArgs {
            sets: vec![SetKind::D3, SetKind::D10],
            runs: 20,
            modes: vec![BenchMode::Cold, BenchMode::Warm],
            fixtures_dir: PathBuf::new(),
            desktop_bin: None,
            out_dir: PathBuf::new(),
            tracks: crate::records::STANDARD_TRACKS
                .iter()
                .map(|track| (*track).to_owned())
                .collect(),
            seconds: 15.0,
            round_timeout_seconds: None,
            bench_capture_dir: None,
        };
        assert!(standard_protocol_reasons(&args, &[]).is_empty());
        assert!(!standard_protocol_reasons(&args, &["bad manifest".to_owned()]).is_empty());
        args.sets = vec![SetKind::D3];
        assert!(!standard_protocol_reasons(&args, &[]).is_empty());
        args.sets = vec![SetKind::D3, SetKind::D10];
        args.seconds = 14.9;
        assert!(!standard_protocol_reasons(&args, &[]).is_empty());
        args.seconds = 15.0;
        args.runs = 19;
        assert!(!standard_protocol_reasons(&args, &[]).is_empty());
        args.runs = 20;
        args.modes.pop();
        assert!(!standard_protocol_reasons(&args, &[]).is_empty());
        args.modes.push(BenchMode::Warm);
        args.tracks.pop();
        assert!(!standard_protocol_reasons(&args, &[]).is_empty());
    }

    #[test]
    fn standard_manifest_checks_generator_seed_counts_and_hashes() {
        let manifest = standard_manifest(42);
        assert!(standard_manifest_reasons(&manifest).is_empty());

        let wrong_seed = standard_manifest(43);
        assert!(standard_manifest_reasons(&wrong_seed)
            .iter()
            .any(|reason| reason.contains("seed")));

        let mut wrong_stats = standard_manifest(42);
        wrong_stats.sets.get_mut("D10").unwrap().stats.nodes = 9_999;
        wrong_stats
            .sets
            .get_mut("D10")
            .unwrap()
            .stats
            .physical_links = 19_999;
        let reasons = standard_manifest_reasons(&wrong_stats);
        assert!(reasons.iter().any(|reason| reason.contains("D10.nodes")));
        assert!(reasons
            .iter()
            .any(|reason| reason.contains("D10.physical_links")));
    }

    fn sample(unix_ms: u64) -> ProcessSample {
        ProcessSample {
            unix_ms,
            rss_bytes: 1_024,
            cpu_percent: 1.0,
            cpu_percent_single_core_equivalent: 2.0,
            process_count: 1,
            pids: vec![42],
        }
    }

    fn process_run(
        sampling_error: Option<&str>,
        sampling_error_times_unix_ms: Vec<u64>,
        samples: Vec<ProcessSample>,
    ) -> ProcessRunResult {
        ProcessRunResult {
            pid: Some(42),
            started_unix_ms: 900,
            finished_unix_ms: 3_100,
            exit_code: Some(0),
            termination_signal: None,
            timed_out: false,
            spawn_error: None,
            runtime_error: None,
            sampling_error: sampling_error.map(str::to_owned),
            sampling_error_times_unix_ms,
            samples,
            stdout_path: PathBuf::from("stdout.log"),
            stderr_path: PathBuf::from("stderr.log"),
        }
    }

    fn outcome(round_index: usize, reasons: Vec<String>) -> RoundOutcome {
        RoundOutcome {
            round_index,
            record: None,
            raw_line: None,
            reasons,
            process_summary: SampleWindowSummary::default(),
            cpu_sample_count: 0,
            exit_code: None,
            termination_signal: None,
            timed_out: false,
            desktop_output: "desktop/round.jsonl".to_owned(),
            stdout_log: "logs/stdout.log".to_owned(),
            stderr_log: "logs/stderr.log".to_owned(),
            desktop_output_bytes: Some(0),
            desktop_output_sha256: None,
            stderr_excerpt: None,
        }
    }

    fn apply_warm_process_failures(
        run: &ProcessRunResult,
        round_windows: &[Option<(u64, u64)>],
        round_reasons: &mut [Vec<String>],
        round_sampling_error_times_unix_ms: &mut [Vec<u64>],
        process_reasons: &mut Vec<String>,
    ) -> Option<usize> {
        let sampling_error_fallback = route_targeted_sampling_errors(
            run,
            round_windows,
            round_sampling_error_times_unix_ms,
            process_reasons,
        );
        let failure_round = attach_process_level_failure(
            process_reasons,
            sampling_error_fallback.required,
            round_windows,
            round_reasons,
            run.timed_out,
        );
        apply_warm_sampling_errors(
            run,
            sampling_error_fallback,
            failure_round,
            round_sampling_error_times_unix_ms,
            round_reasons,
        );
        failure_round
    }

    #[test]
    fn cold_successful_exit_with_samples_preserves_all_sampling_failures() {
        let error = "root process 42 was missing during process-tree sample";
        let run = process_run(Some(error), vec![1_000, 1_100], vec![sample(950)]);

        let reasons = collect_process_failure_reasons(&run);
        assert_eq!(
            reasons,
            vec![format!(
                "process_sampling_error: {error}; sampling_error_times_unix_ms=[1000,1100]"
            )]
        );

        let summary = SampleWindowSummary::default();
        let process = build_process_field(ProcessFieldContext {
            run: &run,
            process_id: "D3-cold-round-00000",
            samples_artifact: "process/D3-cold.jsonl",
            matched: &summary,
            matched_cpu_sample_count: 0,
            lifetime: &summary,
            lifetime_cpu_sample_count: 0,
            round_window: Some((900, 3_100)),
            association: "process_lifetime",
            logical_cpus: 1,
            sampling_error_times_unix_ms: &run.sampling_error_times_unix_ms,
        });
        assert_eq!(process["sampling_error"], error);
        assert_eq!(
            process["sampling_error_times_unix_ms"],
            json!([1_000, 1_100])
        );

        let report = build_scenario_report(
            "D3",
            "cold",
            &[],
            "raw/D3-cold.jsonl".to_owned(),
            "process/D3-cold.jsonl".to_owned(),
            "failures/D3-cold.jsonl".to_owned(),
            &[outcome(0, reasons)],
        );
        assert_eq!(report.failed_rounds, 1);
        assert_eq!(
            report.failure_code_counts.get("process_sampling_error"),
            Some(&1)
        );
    }

    #[test]
    fn process_field_omits_sampling_times_when_no_sampling_error_exists() {
        let run = process_run(None, Vec::new(), vec![sample(950)]);
        let summary = SampleWindowSummary::default();
        let process = build_process_field(ProcessFieldContext {
            run: &run,
            process_id: "D3-cold-round-00000",
            samples_artifact: "process/D3-cold.jsonl",
            matched: &summary,
            matched_cpu_sample_count: 0,
            lifetime: &summary,
            lifetime_cpu_sample_count: 0,
            round_window: Some((900, 3_100)),
            association: "process_lifetime",
            logical_cpus: 1,
            sampling_error_times_unix_ms: &run.sampling_error_times_unix_ms,
        });
        assert_eq!(process["sampling_error"], json!(null));
        assert!(process.get("sampling_error_times_unix_ms").is_none());
    }

    #[test]
    fn process_field_exposes_cpu_sample_denominators_without_imputing_zero() {
        let run = process_run(None, Vec::new(), vec![sample(950)]);
        let round_window = Some((900, 1_000));
        let matched = summarize_sample_window(&run.samples, round_window);
        let lifetime = summarize_all_samples(&run.samples);
        assert_eq!(matched.sample_count, 1);
        assert_eq!(matched.cpu_percent_peak, None);
        assert_eq!(count_cpu_samples(&run.samples, round_window), 0);
        assert_eq!(count_cpu_samples(&run.samples, None), 0);

        let process = build_process_field(ProcessFieldContext {
            run: &run,
            process_id: "D3-warm",
            samples_artifact: "process/D3-warm.jsonl",
            matched: &matched,
            matched_cpu_sample_count: 0,
            lifetime: &lifetime,
            lifetime_cpu_sample_count: 0,
            round_window,
            association: "round_started_unix_ms..=round_finished_unix_ms",
            logical_cpus: 1,
            sampling_error_times_unix_ms: &run.sampling_error_times_unix_ms,
        });
        assert_eq!(process["sample_count"], 1);
        assert_eq!(process["cpu_sample_count"], 0);
        assert_eq!(process["cpu_sample_missing_count"], 1);
        assert_eq!(process["cpu_percent_peak"], json!(null));
        assert_eq!(process["total_sample_count"], 1);
        assert_eq!(process["process_lifetime_cpu_sample_count"], 0);
    }

    #[test]
    fn power_source_classification_accepts_only_documented_categories() {
        assert_eq!(
            classify_power_source_line("Now drawing from 'AC Power'"),
            "AC"
        );
        assert_eq!(
            classify_power_source_line("Now drawing from 'Battery Power'"),
            "Battery"
        );
        assert_eq!(
            classify_power_source_line("Now drawing from 'UPS Power'"),
            "unknown"
        );
        assert_eq!(classify_power_source_line(""), "unknown");
    }

    #[test]
    fn warm_sampling_errors_target_each_matching_round_and_deduplicate_repeated_misses() {
        let error = "root process 42 was missing during process-tree sample";
        let run = process_run(
            Some(error),
            vec![1_500, 1_600, 2_500],
            vec![sample(1_100), sample(1_700), sample(2_200), sample(2_700)],
        );
        let round_windows = vec![
            Some((1_000, 2_000)),
            Some((2_100, 2_300)),
            Some((2_400, 3_000)),
        ];
        let mut round_reasons = vec![Vec::new(), Vec::new(), Vec::new()];
        let mut round_sampling_error_times_unix_ms = vec![Vec::new(), Vec::new(), Vec::new()];
        let mut process_reasons = collect_process_failure_reasons(&run);

        let process_failure_round = apply_warm_process_failures(
            &run,
            &round_windows,
            &mut round_reasons,
            &mut round_sampling_error_times_unix_ms,
            &mut process_reasons,
        );

        assert_eq!(process_failure_round, None);
        assert!(process_reasons.is_empty());
        assert_eq!(
            round_reasons[0],
            vec![format!(
                "process_sampling_error: {error}; sampling_error_times_unix_ms=[1500,1600]"
            )]
        );
        assert!(round_reasons[1].is_empty());
        assert_eq!(
            round_reasons[2],
            vec![format!(
                "process_sampling_error: {error}; sampling_error_times_unix_ms=[2500]"
            )]
        );
        assert_eq!(
            round_sampling_error_times_unix_ms,
            vec![vec![1_500, 1_600], Vec::new(), vec![2_500]]
        );

        let outcomes = round_reasons
            .into_iter()
            .enumerate()
            .map(|(round_index, reasons)| outcome(round_index, reasons))
            .collect::<Vec<_>>();
        let report = build_scenario_report(
            "D3",
            "warm",
            &[],
            "raw/D3-warm.jsonl".to_owned(),
            "process/D3-warm.jsonl".to_owned(),
            "failures/D3-warm.jsonl".to_owned(),
            &outcomes,
        );
        assert_eq!(report.failed_rounds, 2);
        assert_eq!(
            report.failure_code_counts.get("process_sampling_error"),
            Some(&2)
        );
        assert_eq!(report.failures.len(), 2);
        assert_eq!(report.rounds[0].status, "failed");
        assert!(report.rounds[0].reasons[0].contains("sampling_error_times_unix_ms=[1500,1600]"));
        assert_eq!(report.rounds[1].status, "ok");
        assert_eq!(report.rounds[2].status, "failed");
        assert!(report.rounds[2].reasons[0].contains("sampling_error_times_unix_ms=[2500]"));
    }

    #[test]
    fn warm_unmatched_sampling_error_merges_with_a_matching_round_failure() {
        let error = "root process 42 was missing during process-tree sample";
        let run = process_run(
            Some(error),
            vec![1_500, 2_050, 2_500],
            vec![sample(1_100), sample(1_700), sample(2_200), sample(2_700)],
        );
        let round_windows = vec![
            Some((1_000, 2_000)),
            Some((2_100, 2_300)),
            Some((2_400, 3_000)),
        ];
        let mut round_reasons = vec![Vec::new(), Vec::new(), Vec::new()];
        let mut round_sampling_error_times_unix_ms = vec![Vec::new(), Vec::new(), Vec::new()];
        let mut process_reasons = collect_process_failure_reasons(&run);

        let process_failure_round = apply_warm_process_failures(
            &run,
            &round_windows,
            &mut round_reasons,
            &mut round_sampling_error_times_unix_ms,
            &mut process_reasons,
        );

        assert_eq!(process_failure_round, Some(2));
        assert!(process_reasons.is_empty());
        assert_eq!(
            round_reasons[0],
            vec![format!(
                "process_sampling_error: {error}; sampling_error_times_unix_ms=[1500]"
            )]
        );
        assert!(round_reasons[1].is_empty());
        assert_eq!(
            round_reasons[2],
            vec![format!(
                "process_sampling_error: {error}; sampling_error_times_unix_ms=[2050,2500]"
            )]
        );
        assert_eq!(
            round_sampling_error_times_unix_ms,
            vec![vec![1_500], Vec::new(), vec![2_050, 2_500]]
        );
        let outcomes = round_reasons
            .into_iter()
            .enumerate()
            .map(|(round_index, reasons)| outcome(round_index, reasons))
            .collect::<Vec<_>>();
        let report = build_scenario_report(
            "D3",
            "warm",
            &[],
            "raw/D3-warm.jsonl".to_owned(),
            "process/D3-warm.jsonl".to_owned(),
            "failures/D3-warm.jsonl".to_owned(),
            &outcomes,
        );
        assert_eq!(report.failed_rounds, 2);
        assert_eq!(
            report.failure_code_counts.get("process_sampling_error"),
            Some(&2)
        );
        assert!(report.rounds[2].reasons[0].contains("sampling_error_times_unix_ms=[2050,2500]"));
    }

    fn standard_manifest(seed: u64) -> BenchmarkManifest {
        let d3 = FixtureStats {
            generator_version: "1.0.0".to_owned(),
            seed,
            set: SetKind::D3,
            nodes: 3_000,
            ports: 18_000,
            links: 9_000,
            groups: 180,
            parent_groups: 30,
            child_groups: 150,
            physical_links: 6_000,
            l3_links: 3_000,
        };
        let d10 = FixtureStats {
            generator_version: "1.0.0".to_owned(),
            seed,
            set: SetKind::D10,
            nodes: 10_000,
            ports: 60_000,
            links: 30_000,
            groups: 600,
            parent_groups: 100,
            child_groups: 500,
            physical_links: 20_000,
            l3_links: 10_000,
        };
        let mut sets = BTreeMap::new();
        sets.insert(
            "D3".to_owned(),
            ManifestSet {
                file: "D3.topo.json".to_owned(),
                stats: d3,
                byte_len: 2_837_413,
                sha256: "e85400b49964f240f8feacde5f028fc788fe7656a99a774d689332ed450c8eba"
                    .to_owned(),
            },
        );
        sets.insert(
            "D10".to_owned(),
            ManifestSet {
                file: "D10.topo.json".to_owned(),
                stats: d10,
                byte_len: 9_457_735,
                sha256: "6e507647bfeb00a8aa5b84ebb1de1ca9368b61a3594f0d67f3b1169e1a63f35f"
                    .to_owned(),
            },
        );
        BenchmarkManifest {
            generator_version: "1.0.0".to_owned(),
            seed,
            sets,
        }
    }
}
