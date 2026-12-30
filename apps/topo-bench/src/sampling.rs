use crate::util::{read_tail, unix_now_ms};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

pub const SAMPLING_INTERVAL_MS: u64 = 50;
pub const CPU_PERCENT_BASIS: &str = "percent_of_all_logical_cores (process-tree CPU-time delta / wall-time delta / logical CPU count)";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcessSample {
    pub unix_ms: u64,
    pub rss_bytes: u64,
    pub cpu_percent: f64,
    pub cpu_percent_single_core_equivalent: f64,
    pub process_count: usize,
    pub pids: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SampleWindowSummary {
    pub sample_count: usize,
    pub rss_bytes_peak: Option<u64>,
    pub cpu_percent_peak: Option<f64>,
    pub cpu_percent_single_core_equivalent_peak: Option<f64>,
}

type WarmLineValidator<'a> = Box<dyn FnMut(usize, &[u8]) -> bool + 'a>;

pub struct WarmOutputSpec<'a> {
    path: PathBuf,
    accept_line: WarmLineValidator<'a>,
    offset: u64,
    pending: Vec<u8>,
    line_number: usize,
}

impl<'a> WarmOutputSpec<'a> {
    pub fn new(path: PathBuf, accept_line: impl FnMut(usize, &[u8]) -> bool + 'a) -> Self {
        Self {
            path,
            accept_line: Box::new(accept_line),
            offset: 0,
            pending: Vec::new(),
            line_number: 0,
        }
    }

    fn poll_complete_lines(&mut self) -> io::Result<Vec<(usize, Vec<u8>)>> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let length = file.metadata()?.len();
        if length < self.offset {
            self.offset = 0;
            self.pending.clear();
            self.line_number = 0;
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        self.offset = self.offset.saturating_add(bytes.len() as u64);
        self.pending.extend_from_slice(&bytes);

        let mut complete = Vec::new();
        while let Some(newline) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut line = self.pending.drain(..=newline).collect::<Vec<_>>();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            self.line_number += 1;
            complete.push((self.line_number, line));
        }
        Ok(complete)
    }

    fn accept(&mut self, line_number: usize, line: &[u8]) -> bool {
        (self.accept_line)(line_number, line)
    }
}

pub struct ProcessRunSpec<'a> {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub stdout_path: PathBuf,
    pub stderr_path: PathBuf,
    pub round_timeout: Duration,
    pub warm_output: Option<WarmOutputSpec<'a>>,
    pub logical_cpus: usize,
    pub sampling_interval: Duration,
}

#[derive(Clone, Debug)]
pub struct ProcessRunResult {
    pub pid: Option<u32>,
    pub started_unix_ms: u64,
    pub finished_unix_ms: u64,
    pub exit_code: Option<i32>,
    pub termination_signal: Option<i32>,
    pub timed_out: bool,
    pub spawn_error: Option<String>,
    pub runtime_error: Option<String>,
    pub sampling_error: Option<String>,
    pub sampling_error_times_unix_ms: Vec<u64>,
    pub samples: Vec<ProcessSample>,
    pub stdout_path: PathBuf,
    pub stderr_path: PathBuf,
}

impl ProcessRunResult {
    #[must_use]
    pub fn exited_successfully(&self) -> bool {
        self.spawn_error.is_none()
            && self.runtime_error.is_none()
            && !self.timed_out
            && self.exit_code == Some(0)
            && self.termination_signal.is_none()
    }

    #[must_use]
    pub fn stderr_excerpt(&self) -> Option<String> {
        read_tail(&self.stderr_path, 8 * 1024)
    }
}

pub fn run_sampled_process(spec: &mut ProcessRunSpec<'_>) -> io::Result<ProcessRunResult> {
    if let Some(parent) = spec.stdout_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(parent) = spec.stderr_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let stdout = File::create(&spec.stdout_path)?;
    let stderr = File::create(&spec.stderr_path)?;
    let started_unix_ms = unix_now_ms();
    let started = Instant::now();
    let round_timeout = spec.round_timeout;
    let sampling_interval = spec.sampling_interval;
    let logical_cpus = spec.logical_cpus;
    let is_warm = spec.warm_output.is_some();

    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return Ok(ProcessRunResult {
                pid: None,
                started_unix_ms,
                finished_unix_ms: unix_now_ms(),
                exit_code: None,
                termination_signal: None,
                timed_out: false,
                spawn_error: Some(error.to_string()),
                runtime_error: None,
                sampling_error: None,
                sampling_error_times_unix_ms: Vec::new(),
                samples: Vec::new(),
                stdout_path: spec.stdout_path.clone(),
                stderr_path: spec.stderr_path.clone(),
            });
        }
    };
    let pid = child.id();

    let mut system = Some(System::new());
    let mut sampling_error = None;
    let mut sampling_error_times_unix_ms = Vec::new();
    let mut samples = Vec::new();
    let mut previous_cpu = HashMap::<u32, u64>::new();
    let mut previous_sample_instant = None;
    let mut next_sample = started;
    let mut exit_status = None;
    let mut runtime_error = None;
    let mut timed_out = false;
    let mut warm_deadline = started + round_timeout;
    let mut last_pids = vec![pid];

    loop {
        let now = Instant::now();
        let mut missing_sample_unix_ms = None;
        if now >= next_sample {
            if let Some(system) = system.as_mut() {
                let refresh_kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
                system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind);
                if let Some(sample) = sample_process_tree(
                    system,
                    pid,
                    &mut previous_cpu,
                    &mut previous_sample_instant,
                    now,
                    logical_cpus,
                ) {
                    last_pids.clone_from(&sample.pids);
                    samples.push(sample);
                } else {
                    missing_sample_unix_ms = Some(unix_now_ms());
                }
            }
            next_sample += sampling_interval;
            if next_sample <= now {
                next_sample = now + sampling_interval;
            }
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                if let Some(error_unix_ms) = missing_sample_unix_ms {
                    settle_missing_sample(
                        &mut sampling_error,
                        &mut sampling_error_times_unix_ms,
                        pid,
                        if status.success() {
                            MissingSampleWaitOutcome::ExitedSuccessfully
                        } else {
                            MissingSampleWaitOutcome::ExitedUnsuccessfully
                        },
                        error_unix_ms,
                    );
                }
                exit_status = Some(status);
                break;
            }
            Ok(None) => {
                if let Some(error_unix_ms) = missing_sample_unix_ms {
                    settle_missing_sample(
                        &mut sampling_error,
                        &mut sampling_error_times_unix_ms,
                        pid,
                        MissingSampleWaitOutcome::StillRunning,
                        error_unix_ms,
                    );
                }
            }
            Err(error) => {
                if let Some(error_unix_ms) = missing_sample_unix_ms {
                    settle_missing_sample(
                        &mut sampling_error,
                        &mut sampling_error_times_unix_ms,
                        pid,
                        MissingSampleWaitOutcome::WaitFailed,
                        error_unix_ms,
                    );
                }
                runtime_error = Some(format!("try_wait failed: {error}"));
                let _ = terminate_process_group(&mut child, pid, Duration::from_millis(500));
                break;
            }
        }

        if let Some(warm_output) = spec.warm_output.as_mut() {
            match warm_output.poll_complete_lines() {
                Ok(lines) => {
                    for (line_number, line) in lines {
                        if warm_output.accept(line_number, &line) {
                            warm_deadline = Instant::now() + round_timeout;
                        }
                    }
                }
                Err(error) => {
                    runtime_error
                        .get_or_insert_with(|| format!("failed to inspect warm output: {error}"));
                }
            }
        }

        let deadline = if is_warm {
            warm_deadline
        } else {
            started + round_timeout
        };
        let now = Instant::now();
        if now >= deadline {
            timed_out = true;
            exit_status = terminate_process_group(&mut child, pid, Duration::from_millis(1_500));
            break;
        }

        let next_wake = next_sample
            .min(deadline)
            .min(now + Duration::from_millis(10));
        std::thread::sleep(
            next_wake
                .saturating_duration_since(now)
                .max(Duration::from_millis(1)),
        );
    }

    if exit_status.is_some() && last_pids.len() > 1 {
        signal_process_group(pid, Signal::Terminate);
    }

    let (exit_code, termination_signal) = match exit_status {
        Some(status) => exit_status_parts(status),
        None => (None, None),
    };
    Ok(ProcessRunResult {
        pid: Some(pid),
        started_unix_ms,
        finished_unix_ms: unix_now_ms(),
        exit_code,
        termination_signal,
        timed_out,
        spawn_error: None,
        runtime_error,
        sampling_error,
        sampling_error_times_unix_ms,
        samples,
        stdout_path: spec.stdout_path.clone(),
        stderr_path: spec.stderr_path.clone(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MissingSampleWaitOutcome {
    StillRunning,
    ExitedSuccessfully,
    ExitedUnsuccessfully,
    WaitFailed,
}

fn settle_missing_sample(
    sampling_error: &mut Option<String>,
    sampling_error_times_unix_ms: &mut Vec<u64>,
    pid: u32,
    wait_outcome: MissingSampleWaitOutcome,
    error_unix_ms: u64,
) {
    if wait_outcome == MissingSampleWaitOutcome::ExitedSuccessfully {
        return;
    }
    sampling_error.get_or_insert_with(|| {
        format!("root process {pid} was missing during process-tree sample")
    });
    sampling_error_times_unix_ms.push(error_unix_ms);
}

#[must_use]
pub fn summarize_all_samples(samples: &[ProcessSample]) -> SampleWindowSummary {
    summarize_sample_window(samples, None)
}

#[must_use]
pub fn summarize_sample_window(
    samples: &[ProcessSample],
    window: Option<(u64, u64)>,
) -> SampleWindowSummary {
    let mut summary = SampleWindowSummary::default();
    for (index, sample) in samples.iter().enumerate() {
        if !sample_is_in_window(sample, window) {
            continue;
        }
        summary.sample_count += 1;
        summary.rss_bytes_peak = Some(
            summary
                .rss_bytes_peak
                .map_or(sample.rss_bytes, |current| current.max(sample.rss_bytes)),
        );
        if !cpu_interval_is_complete(samples, index, window) {
            continue;
        }
        summary.cpu_percent_peak = Some(
            summary
                .cpu_percent_peak
                .map_or(sample.cpu_percent, |current| {
                    current.max(sample.cpu_percent)
                }),
        );
        summary.cpu_percent_single_core_equivalent_peak = Some(
            summary
                .cpu_percent_single_core_equivalent_peak
                .map_or(sample.cpu_percent_single_core_equivalent, |current| {
                    current.max(sample.cpu_percent_single_core_equivalent)
                }),
        );
    }
    summary
}

#[must_use]
pub fn count_cpu_samples(samples: &[ProcessSample], window: Option<(u64, u64)>) -> usize {
    (0..samples.len())
        .filter(|index| cpu_interval_is_complete(samples, *index, window))
        .count()
}

fn sample_is_in_window(sample: &ProcessSample, window: Option<(u64, u64)>) -> bool {
    window.is_none_or(|(started, finished)| sample.unix_ms >= started && sample.unix_ms <= finished)
}

fn cpu_interval_is_complete(
    samples: &[ProcessSample],
    index: usize,
    window: Option<(u64, u64)>,
) -> bool {
    let Some(current) = samples.get(index) else {
        return false;
    };
    let Some(previous) = index
        .checked_sub(1)
        .and_then(|previous| samples.get(previous))
    else {
        return false;
    };
    if previous.unix_ms > current.unix_ms || !sample_is_in_window(current, window) {
        return false;
    }
    window.is_none_or(|(started, finished)| {
        previous.unix_ms >= started
            && sample_is_in_window(previous, window)
            && current.unix_ms <= finished
    })
}

pub fn append_process_artifact(
    path: &Path,
    set: &str,
    mode: &str,
    process_id: &str,
    root_pid: Option<u32>,
    round_index: Option<usize>,
    samples: &[ProcessSample],
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let mut writer = BufWriter::new(file);
    for (index, sample) in samples.iter().enumerate() {
        let cpu_interval_start_unix_ms = index
            .checked_sub(1)
            .and_then(|previous| samples.get(previous))
            .map(|previous| previous.unix_ms);
        let line = json!({
            "schema_version": "m0-process-1",
            "set": set,
            "mode": mode,
            "round_index": round_index,
            "process_id": process_id,
            "root_pid": root_pid,
            "unix_ms": sample.unix_ms,
            "rss_bytes": sample.rss_bytes,
            "cpu_percent": sample.cpu_percent,
            "cpu_percent_single_core_equivalent": sample.cpu_percent_single_core_equivalent,
            "cpu_percent_has_baseline": cpu_interval_start_unix_ms.is_some(),
            "cpu_interval_start_unix_ms": cpu_interval_start_unix_ms,
            "process_count": sample.process_count,
            "pids": sample.pids,
            "cpu_percent_basis": CPU_PERCENT_BASIS,
            "sampling_interval_ms": SAMPLING_INTERVAL_MS
        });
        serde_json::to_writer(&mut writer, &line)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()
}

fn sample_process_tree(
    system: &System,
    root_pid: u32,
    previous_cpu: &mut HashMap<u32, u64>,
    previous_sample_instant: &mut Option<Instant>,
    now: Instant,
    logical_cpus: usize,
) -> Option<ProcessSample> {
    let root = Pid::from_u32(root_pid);
    system.process(root)?;
    let (elapsed_ms, first_sample) = sample_elapsed_ms(*previous_sample_instant, now);

    let mut tree = HashSet::from([root]);
    loop {
        let before = tree.len();
        for (pid, process) in system.processes() {
            if process
                .parent()
                .is_some_and(|parent| tree.contains(&parent))
            {
                tree.insert(*pid);
            }
        }
        if tree.len() == before {
            break;
        }
    }

    let mut pids = tree.into_iter().map(Pid::as_u32).collect::<Vec<_>>();
    pids.sort_unstable();

    let mut rss_bytes = 0_u64;
    let mut cpu_delta_ms = 0_u64;
    let mut current_cpu = HashMap::with_capacity(pids.len());
    for pid in &pids {
        let Some(process) = system.process(Pid::from_u32(*pid)) else {
            continue;
        };
        rss_bytes = rss_bytes.saturating_add(process.memory());
        let accumulated = process.accumulated_cpu_time();
        current_cpu.insert(*pid, accumulated);
        if first_sample {
            continue;
        }
        let delta = previous_cpu.get(pid).map_or(accumulated, |previous| {
            accumulated.saturating_sub(*previous)
        });
        cpu_delta_ms = cpu_delta_ms.saturating_add(delta);
    }
    *previous_cpu = current_cpu;

    let (single_core, normalized) = normalized_cpu_percent(cpu_delta_ms, elapsed_ms, logical_cpus);
    *previous_sample_instant = Some(now);
    Some(ProcessSample {
        unix_ms: unix_now_ms(),
        rss_bytes,
        cpu_percent: normalized,
        cpu_percent_single_core_equivalent: single_core,
        process_count: pids.len(),
        pids,
    })
}

fn sample_elapsed_ms(previous_sample_instant: Option<Instant>, now: Instant) -> (f64, bool) {
    previous_sample_instant.map_or((0.0, true), |previous| {
        (now.duration_since(previous).as_secs_f64() * 1_000.0, false)
    })
}

fn normalized_cpu_percent(cpu_delta_ms: u64, elapsed_ms: f64, logical_cpus: usize) -> (f64, f64) {
    if elapsed_ms <= 0.0 || !elapsed_ms.is_finite() {
        return (0.0, 0.0);
    }
    let single_core = (cpu_delta_ms as f64 / elapsed_ms * 100.0).max(0.0);
    let normalized = single_core / logical_cpus.max(1) as f64;
    (round_milli(single_core), round_milli(normalized))
}

fn round_milli(value: f64) -> f64 {
    let rounded = (value * 1_000.0).round() / 1_000.0;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

fn exit_status_parts(status: ExitStatus) -> (Option<i32>, Option<i32>) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        (status.code(), status.signal())
    }
    #[cfg(not(unix))]
    {
        (status.code(), None)
    }
}

fn terminate_process_group(child: &mut Child, pid: u32, grace: Duration) -> Option<ExitStatus> {
    signal_process_group(pid, Signal::Terminate);
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                signal_process_group(pid, Signal::Kill);
                return Some(status);
            }
            Ok(None) => {}
            Err(_) => break,
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    signal_process_group(pid, Signal::Kill);
    #[cfg(not(unix))]
    let _ = child.kill();
    child.wait().ok()
}

#[derive(Clone, Copy)]
enum Signal {
    Terminate,
    Kill,
}

#[cfg(unix)]
fn signal_process_group(pid: u32, signal: Signal) {
    let Ok(pid) = i32::try_from(pid) else {
        return;
    };
    let signal_number = match signal {
        Signal::Terminate => libc::SIGTERM,
        Signal::Kill => libc::SIGKILL,
    };
    // SAFETY: `kill` has no memory-safety preconditions; the negative pid targets
    // the process group created by `CommandExt::process_group(0)` for this run.
    unsafe {
        libc::kill(-pid, signal_number);
    }
}

#[cfg(not(unix))]
fn signal_process_group(_pid: u32, _signal: Signal) {}

#[cfg(test)]
mod tests {
    use super::{
        append_process_artifact, count_cpu_samples, normalized_cpu_percent, sample_elapsed_ms,
        sample_process_tree, settle_missing_sample, summarize_all_samples, summarize_sample_window,
        MissingSampleWaitOutcome, ProcessSample,
    };
    use serde_json::Value;
    use std::collections::HashMap;
    use std::fs;
    use std::time::{Duration, Instant};
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

    fn sample(unix_ms: u64, rss: u64, cpu: f64) -> ProcessSample {
        ProcessSample {
            unix_ms,
            rss_bytes: rss,
            cpu_percent: cpu,
            cpu_percent_single_core_equivalent: cpu * 4.0,
            process_count: 1,
            pids: vec![42],
        }
    }

    #[test]
    fn rss_and_cpu_window_is_inclusive_on_round_boundaries() {
        let samples = vec![
            sample(999, 10, 1.0),
            sample(1_000, 20, 2.0),
            sample(1_100, 30, 3.0),
            sample(1_200, 40, 4.0),
            sample(1_201, 50, 5.0),
        ];
        let summary = summarize_sample_window(&samples, Some((1_000, 1_200)));
        assert_eq!(summary.sample_count, 3);
        assert_eq!(summary.rss_bytes_peak, Some(40));
        assert_eq!(summary.cpu_percent_peak, Some(4.0));
        assert_eq!(summary.cpu_percent_single_core_equivalent_peak, Some(16.0));
    }

    #[test]
    fn empty_process_window_returns_nulls() {
        let samples = vec![sample(1_000, 20, 2.0)];
        let summary = summarize_sample_window(&samples, Some((2_000, 3_000)));
        assert_eq!(summary.sample_count, 0);
        assert_eq!(summary.rss_bytes_peak, None);
        assert_eq!(summary.cpu_percent_peak, None);
        assert_eq!(summary.cpu_percent_single_core_equivalent_peak, None);
    }

    #[test]
    fn first_sample_without_cpu_baseline_only_contributes_rss() {
        let samples = vec![sample(1_000, 20, 0.0), sample(1_050, 30, 12.5)];
        let first_only = summarize_sample_window(&samples, Some((1_000, 1_000)));
        assert_eq!(first_only.sample_count, 1);
        assert_eq!(first_only.rss_bytes_peak, Some(20));
        assert_eq!(first_only.cpu_percent_peak, None);
        assert_eq!(first_only.cpu_percent_single_core_equivalent_peak, None);
        assert_eq!(count_cpu_samples(&samples, Some((1_000, 1_000))), 0);

        let lifetime = summarize_all_samples(&samples);
        assert_eq!(lifetime.sample_count, 2);
        assert_eq!(lifetime.rss_bytes_peak, Some(30));
        assert_eq!(lifetime.cpu_percent_peak, Some(12.5));
        assert_eq!(count_cpu_samples(&samples, None), 1);
    }

    #[test]
    fn warm_window_excludes_cross_boundary_cpu_and_includes_equal_boundaries() {
        let samples = vec![
            sample(950, 10, 10.0),
            sample(1_000, 20, 99.0),
            sample(1_100, 30, 3.0),
            sample(1_200, 40, 4.0),
            sample(1_201, 50, 5.0),
        ];
        let summary = summarize_sample_window(&samples, Some((1_000, 1_200)));
        assert_eq!(summary.sample_count, 3);
        assert_eq!(summary.rss_bytes_peak, Some(40));
        assert_eq!(summary.cpu_percent_peak, Some(4.0));
        assert_eq!(summary.cpu_percent_single_core_equivalent_peak, Some(16.0));
        assert_eq!(count_cpu_samples(&samples, Some((1_000, 1_200))), 2);
    }

    #[test]
    fn shared_warm_boundary_starts_the_next_complete_interval() {
        let samples = vec![
            sample(1_000, 10, 0.0),
            sample(1_100, 20, 2.0),
            sample(1_200, 30, 50.0),
            sample(1_300, 40, 3.0),
            sample(1_400, 50, 4.0),
        ];
        let first = summarize_sample_window(&samples, Some((1_000, 1_200)));
        assert_eq!(first.sample_count, 3);
        assert_eq!(first.cpu_percent_peak, Some(50.0));
        assert_eq!(count_cpu_samples(&samples, Some((1_000, 1_200))), 2);

        let second = summarize_sample_window(&samples, Some((1_200, 1_400)));
        assert_eq!(second.sample_count, 3);
        assert_eq!(second.cpu_percent_peak, Some(4.0));
        assert_eq!(count_cpu_samples(&samples, Some((1_200, 1_400))), 2);
    }

    #[test]
    fn missed_successful_point_and_round_gap_cannot_seed_cpu_peak() {
        let samples = vec![
            sample(1_000, 10, 0.0),
            sample(1_100, 20, 25.0),
            sample(1_250, 30, 80.0),
            sample(1_300, 40, 90.0),
            sample(1_350, 50, 2.0),
            sample(1_400, 60, 3.0),
        ];
        let recovery_window = summarize_sample_window(&samples, Some((1_100, 1_100)));
        assert_eq!(recovery_window.sample_count, 1);
        assert_eq!(recovery_window.cpu_percent_peak, None);

        let next_round = summarize_sample_window(&samples, Some((1_300, 1_400)));
        assert_eq!(next_round.sample_count, 3);
        assert_eq!(next_round.rss_bytes_peak, Some(60));
        assert_eq!(next_round.cpu_percent_peak, Some(3.0));
        assert_eq!(count_cpu_samples(&samples, Some((1_300, 1_400))), 2);
    }

    #[test]
    fn process_artifact_marks_baseline_while_preserving_raw_values() {
        let path = std::env::temp_dir().join(format!(
            "topo-bench-process-artifact-{}-{}.jsonl",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        let samples = vec![sample(1_000, 20, 0.0), sample(1_050, 30, 12.5)];
        append_process_artifact(&path, "D3", "warm", "D3-warm", Some(42), None, &samples).unwrap();
        let rows = fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["cpu_percent"], 0.0);
        assert_eq!(rows[0]["cpu_percent_has_baseline"], false);
        assert_eq!(rows[0]["cpu_interval_start_unix_ms"], Value::Null);
        assert_eq!(rows[1]["cpu_percent"], 12.5);
        assert_eq!(rows[1]["cpu_percent_has_baseline"], true);
        assert_eq!(rows[1]["cpu_interval_start_unix_ms"], 1_000);
        assert_eq!(rows[1]["sampling_interval_ms"], 50);
        assert_eq!(
            rows[1]["cpu_percent_basis"],
            "percent_of_all_logical_cores (process-tree CPU-time delta / wall-time delta / logical CPU count)"
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn cpu_percent_is_normalized_by_logical_cpu_count() {
        let (single_core, normalized) = normalized_cpu_percent(50, 50.0, 10);
        assert_eq!(single_core, 100.0);
        assert_eq!(normalized, 10.0);
    }

    #[test]
    fn cpu_elapsed_clock_waits_for_first_success_and_spans_missing_samples() {
        let empty_system = System::new();
        let mut live_system = System::new();
        let refresh_kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
        let pid = std::process::id();
        let started = Instant::now();
        let mut previous_cpu = HashMap::new();
        let mut previous_sample_instant = None;

        for offset_ms in [0, 50] {
            assert!(sample_process_tree(
                &empty_system,
                pid,
                &mut previous_cpu,
                &mut previous_sample_instant,
                started + Duration::from_millis(offset_ms),
                4,
            )
            .is_none());
            assert_eq!(previous_sample_instant, None);
            assert!(previous_cpu.is_empty());
        }

        live_system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind);
        let first_success = started + Duration::from_millis(150);
        let first_sample = sample_process_tree(
            &live_system,
            pid,
            &mut previous_cpu,
            &mut previous_sample_instant,
            first_success,
            4,
        )
        .expect("running test process should be sampled");
        assert_eq!(first_sample.cpu_percent, 0.0);
        assert_eq!(first_sample.cpu_percent_single_core_equivalent, 0.0);
        assert_eq!(previous_sample_instant, Some(first_success));
        assert_eq!(
            count_cpu_samples(std::slice::from_ref(&first_sample), None),
            0
        );

        for offset_ms in [200, 250, 300] {
            assert!(sample_process_tree(
                &empty_system,
                pid,
                &mut previous_cpu,
                &mut previous_sample_instant,
                started + Duration::from_millis(offset_ms),
                4,
            )
            .is_none());
            assert_eq!(previous_sample_instant, Some(first_success));
        }

        let recovery = first_success + Duration::from_millis(250);
        assert_eq!(
            sample_elapsed_ms(previous_sample_instant, recovery),
            (250.0, false)
        );
        live_system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind);
        let recovery_sample = sample_process_tree(
            &live_system,
            pid,
            &mut previous_cpu,
            &mut previous_sample_instant,
            recovery,
            4,
        )
        .expect("recovered test process should be sampled");
        assert_eq!(previous_sample_instant, Some(recovery));
        let recovered_samples = vec![first_sample, recovery_sample];
        assert_eq!(count_cpu_samples(&recovered_samples, None), 1);
        assert_eq!(
            summarize_all_samples(&recovered_samples).cpu_percent_peak,
            Some(recovered_samples[1].cpu_percent)
        );
    }

    #[test]
    fn missing_sample_at_normal_exit_is_not_an_error() {
        let mut sampling_error = None;
        let mut sampling_error_times_unix_ms = Vec::new();
        settle_missing_sample(
            &mut sampling_error,
            &mut sampling_error_times_unix_ms,
            42,
            MissingSampleWaitOutcome::ExitedSuccessfully,
            1_000,
        );
        assert_eq!(sampling_error, None);
        assert!(sampling_error_times_unix_ms.is_empty());
    }

    #[test]
    fn missing_sample_is_preserved_when_running_wait_fails_or_exit_is_unsuccessful() {
        for outcome in [
            MissingSampleWaitOutcome::StillRunning,
            MissingSampleWaitOutcome::ExitedUnsuccessfully,
            MissingSampleWaitOutcome::WaitFailed,
        ] {
            let mut sampling_error = None;
            let mut sampling_error_times_unix_ms = Vec::new();
            settle_missing_sample(
                &mut sampling_error,
                &mut sampling_error_times_unix_ms,
                42,
                outcome,
                1_000,
            );
            assert_eq!(
                sampling_error.as_deref(),
                Some("root process 42 was missing during process-tree sample")
            );
            assert_eq!(sampling_error_times_unix_ms, vec![1_000]);
        }
    }

    #[test]
    fn successful_exit_does_not_clear_an_earlier_sampling_error() {
        let mut sampling_error = Some("earlier sampling error".to_owned());
        let mut sampling_error_times_unix_ms = vec![900];
        settle_missing_sample(
            &mut sampling_error,
            &mut sampling_error_times_unix_ms,
            42,
            MissingSampleWaitOutcome::ExitedSuccessfully,
            1_000,
        );
        assert_eq!(sampling_error.as_deref(), Some("earlier sampling error"));
        assert_eq!(sampling_error_times_unix_ms, vec![900]);
    }

    #[test]
    fn repeated_real_missing_samples_keep_every_timestamp() {
        let mut sampling_error = Some("first sampling error".to_owned());
        let mut sampling_error_times_unix_ms = vec![900];
        settle_missing_sample(
            &mut sampling_error,
            &mut sampling_error_times_unix_ms,
            42,
            MissingSampleWaitOutcome::StillRunning,
            1_000,
        );
        settle_missing_sample(
            &mut sampling_error,
            &mut sampling_error_times_unix_ms,
            42,
            MissingSampleWaitOutcome::ExitedUnsuccessfully,
            1_100,
        );
        assert_eq!(sampling_error.as_deref(), Some("first sampling error"));
        assert_eq!(sampling_error_times_unix_ms, vec![900, 1_000, 1_100]);
    }
}
