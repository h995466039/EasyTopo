use crate::{
    platform::{attach_runner_memory_budget, configure_runner_command},
    validate_wasm_module, DiagnosticSeverity, ErrorCode, InputSnapshot, LoadedPlugin, Manifest,
    PluginDiagnostic, PluginError, VerifiedBundle, MAX_MEMORY_BYTES, MODULE_FILE,
};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::Builder as TempBuilder;
use wasmi::{
    core::TrapCode, Caller, Config, Engine, Error as WasmiError, Extern, Linker, Memory, Module,
    Store, StoreLimits, StoreLimitsBuilder, TypedFunc,
};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
const MIN_TIMEOUT: Duration = Duration::from_millis(1);
pub const CANCEL_GRACE: Duration = Duration::from_millis(500);
pub const DEFAULT_FUEL: u64 = 5_000_000_000;
pub const MAX_HOST_CALLS: u64 = 1_000_000;
pub const MAX_READ_CHUNK: usize = 1024 * 1024;
pub const MAX_READ_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
pub const MAX_EMIT_CHUNK: usize = 1024 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_DIAGNOSTIC_BYTES: usize = 8 * 1024;
pub const MAX_DIAGNOSTICS: usize = 1_000;
pub const MAX_RESULT_BYTES: usize = 16 * 1024 * 1024;
pub const PLUGIN_RUNNER_ENV: &str = "EASYTOPO_PLUGIN_RUNNER";
const JOB_PROTOCOL_VERSION: &str = "1.0";
const REQUEST_FILE: &str = "request.json";
const EVENTS_FILE: &str = "events.ndjson";
const RESULT_FILE: &str = "result.json";
const OUTPUT_FILE: &str = "output.json";
const CANCEL_FILE: &str = "cancel.flag";

/// Runtime budgets that may be reduced by tests and embedding callers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RunLimits {
    pub fuel: u64,
    pub max_calls: u64,
    pub max_read_total: u64,
    pub max_output_bytes: usize,
    pub max_diagnostics: usize,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            fuel: DEFAULT_FUEL,
            max_calls: MAX_HOST_CALLS,
            max_read_total: MAX_READ_TOTAL,
            max_output_bytes: MAX_OUTPUT_BYTES,
            max_diagnostics: MAX_DIAGNOSTICS,
        }
    }
}

impl RunLimits {
    #[must_use]
    pub fn clamped(&self) -> Self {
        let defaults = Self::default();
        Self {
            fuel: self.fuel.min(defaults.fuel),
            max_calls: self.max_calls.min(defaults.max_calls),
            max_read_total: self.max_read_total.min(defaults.max_read_total),
            max_output_bytes: self.max_output_bytes.min(defaults.max_output_bytes),
            max_diagnostics: self.max_diagnostics.min(defaults.max_diagnostics),
        }
    }
}

/// Counters retained from one plugin execution.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunStats {
    pub calls: u64,
    pub read_bytes: u64,
    pub output_bytes: usize,
    pub diagnostics: usize,
    pub fuel_remaining: u64,
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_memory_bytes: Option<u64>,
}

/// Successful staged output returned only after a clean parse return.
#[derive(Clone, Debug)]
pub struct StagedJson {
    pub bytes: Vec<u8>,
    pub diagnostics: Vec<PluginDiagnostic>,
    pub progress: u32,
    pub stats: RunStats,
}

/// Parent-side configuration for launching an isolated runner process.
#[derive(Clone, Debug)]
pub struct RunnerConfig {
    pub executable: Option<PathBuf>,
    pub timeout: Duration,
    pub limits: RunLimits,
}

impl Default for RunnerConfig {
    fn default() -> Self {
        Self {
            executable: None,
            timeout: DEFAULT_TIMEOUT,
            limits: RunLimits::default(),
        }
    }
}

/// Parent API for running verified plugins in a separate process.
#[derive(Clone, Debug, Default)]
pub struct PluginRunner {
    config: RunnerConfig,
}

impl PluginRunner {
    #[must_use]
    pub fn new(mut config: RunnerConfig) -> Self {
        config.timeout = clamped_timeout(config.timeout);
        Self { config }
    }

    #[must_use]
    pub fn config(&self) -> &RunnerConfig {
        &self.config
    }

    pub fn run(
        &self,
        manifest: &Manifest,
        wasm: &[u8],
        input: &InputSnapshot,
        cancel: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<StagedJson, PluginError> {
        self.run_with_progress(manifest, wasm, input, cancel, &mut |_| {})
    }

    pub fn run_bundle(
        &self,
        bundle: &VerifiedBundle,
        input: &InputSnapshot,
        cancel: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<StagedJson, PluginError> {
        self.run(&bundle.manifest, &bundle.wasm, input, cancel)
    }

    pub fn run_loaded(
        &self,
        plugin: &LoadedPlugin,
        input: &InputSnapshot,
        cancel: &(dyn Fn() -> bool + Send + Sync),
    ) -> Result<StagedJson, PluginError> {
        self.run(&plugin.manifest, &plugin.wasm, input, cancel)
    }

    pub fn run_with_progress(
        &self,
        manifest: &Manifest,
        wasm: &[u8],
        input: &InputSnapshot,
        cancel: &(dyn Fn() -> bool + Send + Sync),
        on_progress: &mut dyn FnMut(u32),
    ) -> Result<StagedJson, PluginError> {
        manifest.validate()?;
        validate_wasm_module(wasm)?;
        let job_dir = TempBuilder::new()
            .prefix("easytopo-plugin-job-")
            .tempdir()
            .map_err(|error| {
                PluginError::process(format!("cannot create private job directory: {error}"))
            })?;
        set_private_dir_permissions(job_dir.path())?;
        write_synced_file(&job_dir.path().join(MODULE_FILE), wasm)?;
        let timeout = clamped_timeout(self.config.timeout);
        let request = JobRequest {
            protocol_version: JOB_PROTOCOL_VERSION.to_owned(),
            plugin_id: manifest.id.clone(),
            plugin_version: manifest.version.to_string(),
            sha256: VerifiedBundle::digest_bytes(wasm),
            timeout_ms: duration_millis(timeout),
            limits: self.config.limits.clamped(),
        };
        let request_bytes = serde_json::to_vec_pretty(&request)
            .map_err(|error| PluginError::process(format!("cannot encode job request: {error}")))?;
        atomic_write(&job_dir.path().join(REQUEST_FILE), &request_bytes)?;
        input.materialize_to(job_dir.path())?;
        let executable = resolve_runner_executable(self.config.executable.as_deref())?;
        supervise_runner(
            &executable,
            job_dir.path(),
            timeout,
            &request.limits,
            cancel,
            on_progress,
        )
    }
}

/// Executes a validated module in-process for tests and embedding helpers.
pub fn execute_in_process(
    wasm: &[u8],
    input: &InputSnapshot,
    limits: &RunLimits,
    cancel: Arc<dyn Fn() -> bool + Send + Sync>,
    on_progress: Box<dyn FnMut(u32) + Send + 'static>,
) -> Result<StagedJson, PluginError> {
    validate_wasm_module(wasm)?;
    if cancel() {
        return Err(PluginError::new(
            ErrorCode::Cancel,
            "plugin execution was cancelled",
        ));
    }
    let limits = limits.clamped();
    let started = Instant::now();
    let entries: Vec<HostEntry> = input
        .open_entries()?
        .into_iter()
        .map(|(entry, file)| HostEntry {
            path: entry.path,
            size: entry.size,
            file,
        })
        .collect();
    let entry_meta = entries
        .iter()
        .map(|entry| {
            serde_json::to_vec(&EntryMeta {
                path: &entry.path,
                size: entry.size,
            })
            .map_err(|error| PluginError::process(format!("cannot encode entry metadata: {error}")))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut config = Config::default();
    config.consume_fuel(true);
    config.wasm_multi_memory(false);
    config.wasm_memory64(false);
    config.wasm_tail_call(false);
    config.wasm_extended_const(false);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, wasm)
        .map_err(|error| PluginError::abi(format!("wasmi cannot compile parser.wasm: {error}")))?;

    let mut store = Store::new(
        &engine,
        ExecutionState {
            entries,
            entry_meta,
            store_limits: StoreLimitsBuilder::new()
                .memory_size(MAX_MEMORY_BYTES)
                .table_elements(crate::MAX_TABLE_ELEMENTS as usize)
                .memories(1)
                .tables(1)
                .instances(1)
                .build(),
            host: HostState {
                output: Vec::new(),
                diagnostics: Vec::new(),
                progress: 0,
                calls: 0,
                read_total: 0,
                limits: limits.clone(),
                cancel: Arc::clone(&cancel),
                on_progress,
                fatal: None,
            },
        },
    );
    store.limiter(|state| &mut state.store_limits);
    store
        .set_fuel(limits.fuel)
        .map_err(|error| PluginError::process(format!("cannot set wasmi fuel: {error}")))?;
    let mut linker = <Linker<ExecutionState>>::new(&engine);
    define_host_functions(&mut linker)?;
    let instance = linker
        .instantiate(&mut store, &module)
        .map_err(|error| PluginError::abi(format!("cannot instantiate parser.wasm: {error}")))?
        .start(&mut store)
        .map_err(|error| map_wasmi_error(&error, store.data().host.diagnostics.clone()))?;
    let parse: TypedFunc<(), i32> = instance
        .get_typed_func::<(), i32>(&store, "parse")
        .map_err(|error| PluginError::abi(format!("cannot resolve export parse: {error}")))?;

    let call_result = parse.call(&mut store, ());
    let fuel_remaining = store.get_fuel().unwrap_or(0);
    let elapsed_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    let state = store.into_data();
    let HostState {
        output,
        diagnostics,
        progress,
        calls,
        read_total,
        fatal,
        ..
    } = state.host;
    let stats = RunStats {
        calls,
        read_bytes: read_total,
        output_bytes: output.len(),
        diagnostics: diagnostics.len(),
        fuel_remaining,
        elapsed_ms,
        peak_memory_bytes: None,
    };

    if let Some(fatal) = fatal {
        return Err(fatal.error.with_diagnostics(diagnostics));
    }
    let parse_result = match call_result {
        Ok(code) => code,
        Err(error) => {
            return Err(map_wasmi_error(&error, diagnostics));
        }
    };
    if cancel() {
        return Err(
            PluginError::new(ErrorCode::Cancel, "plugin execution was cancelled")
                .with_diagnostics(diagnostics),
        );
    }
    match parse_result {
        0 => {
            if diagnostics
                .iter()
                .any(|diagnostic| diagnostic.severity == DiagnosticSeverity::Error)
            {
                return Err(PluginError::new(
                    ErrorCode::PluginDiagnostic,
                    "plugin emitted an error diagnostic while returning success",
                )
                .with_diagnostics(diagnostics));
            }
            if output.is_empty() {
                return Err(PluginError::abi(
                    "plugin returned success without emitting a JSON document",
                )
                .with_diagnostics(diagnostics));
            }
            let validation_cancel = || cancel();
            validate_standard_output(&output, &diagnostics, &validation_cancel)?;
            Ok(StagedJson {
                bytes: output,
                diagnostics,
                progress,
                stats,
            })
        }
        1 => Err(PluginError::new(
            ErrorCode::PluginDiagnostic,
            "plugin reported that the input does not match",
        )
        .with_diagnostics(diagnostics)),
        2 => Err(PluginError::new(
            ErrorCode::PluginDiagnostic,
            "plugin reported a content error",
        )
        .with_diagnostics(diagnostics)),
        3 => Err(
            PluginError::new(ErrorCode::Cancel, "plugin reported cancellation")
                .with_diagnostics(diagnostics),
        ),
        4 => Err(PluginError::new(
            ErrorCode::PluginDiagnostic,
            "plugin reported an internal failure",
        )
        .with_diagnostics(diagnostics)),
        code => Err(
            PluginError::abi(format!("plugin parse returned unknown status {code}"))
                .with_diagnostics(diagnostics),
        ),
    }
}

fn validate_standard_output(
    output: &[u8],
    plugin_diagnostics: &[PluginDiagnostic],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), PluginError> {
    validate_standard_output_with_limits(
        output,
        plugin_diagnostics,
        &topo_core::Limits::default(),
        cancel,
    )
}

fn validate_standard_output_with_limits(
    output: &[u8],
    plugin_diagnostics: &[PluginDiagnostic],
    limits: &topo_core::Limits,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<(), PluginError> {
    match topo_core::validate_bytes(output, limits, cancel) {
        Ok(_) => Ok(()),
        Err(standard_diagnostics) => {
            let code = if standard_diagnostics
                .counts_by_code
                .get("E_CANCEL")
                .copied()
                .unwrap_or(0)
                > 0
            {
                ErrorCode::Cancel
            } else if standard_diagnostics
                .counts_by_code
                .get("E_LIMIT")
                .copied()
                .unwrap_or(0)
                > 0
            {
                ErrorCode::Limit
            } else {
                ErrorCode::Abi
            };
            Err(PluginError::new(
                code,
                format!(
                    "plugin output failed standard information-package validation: {standard_diagnostics}"
                ),
            )
            .with_diagnostics(plugin_diagnostics.to_vec()))
        }
    }
}

/// Executes one job directory and atomically writes `result.json`.
pub fn execute_job_directory(job_dir: &Path) -> Result<RunnerResult, PluginError> {
    let inner = execute_job_directory_inner(job_dir);
    let result = match inner {
        Ok(staged) => {
            atomic_write(&job_dir.join(OUTPUT_FILE), &staged.bytes)?;
            RunnerResult {
                protocol_version: JOB_PROTOCOL_VERSION.to_owned(),
                ok: true,
                error: None,
                progress: staged.progress,
                diagnostics: staged.diagnostics,
                stats: Some(staged.stats),
                output_file: Some(OUTPUT_FILE.to_owned()),
            }
        }
        Err(error) => RunnerResult {
            protocol_version: JOB_PROTOCOL_VERSION.to_owned(),
            ok: false,
            diagnostics: error.diagnostics.clone(),
            error: Some(error),
            progress: 0,
            stats: None,
            output_file: None,
        },
    };
    let result_bytes = serde_json::to_vec_pretty(&result)
        .map_err(|error| PluginError::process(format!("cannot encode runner result: {error}")))?;
    atomic_write(&job_dir.join(RESULT_FILE), &result_bytes)?;
    Ok(result)
}

fn execute_job_directory_inner(job_dir: &Path) -> Result<StagedJson, PluginError> {
    let metadata = fs::symlink_metadata(job_dir)
        .map_err(|error| PluginError::process(format!("cannot inspect job directory: {error}")))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(PluginError::process(
            "job directory must be a real directory",
        ));
    }
    let request_path = job_dir.join(REQUEST_FILE);
    let request_bytes = read_bounded_file(&request_path, 64 * 1024)?;
    let request: JobRequest = serde_json::from_slice(&request_bytes)
        .map_err(|error| PluginError::process(format!("invalid request.json: {error}")))?;
    if request.protocol_version != JOB_PROTOCOL_VERSION {
        return Err(PluginError::process(format!(
            "unsupported job protocol version {:?}",
            request.protocol_version
        )));
    }
    if request.plugin_id.is_empty()
        || request.plugin_version.is_empty()
        || !is_sha256(&request.sha256)
        || request.timeout_ms == 0
    {
        return Err(PluginError::process("job request metadata is invalid"));
    }
    let wasm = read_bounded_file(&job_dir.join(MODULE_FILE), crate::MAX_WASM_BYTES)?;
    let module_sha256 = VerifiedBundle::digest_bytes(&wasm);
    if module_sha256 != request.sha256 {
        return Err(PluginError::abi(
            "parser.wasm digest does not match the job request",
        ));
    }
    let input = InputSnapshot::from_materialized(job_dir, &crate::InputLimits::default())?;
    let cancel_path = job_dir.join(CANCEL_FILE);
    let cancel: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(move || cancel_path.exists());
    if cancel() {
        return Err(PluginError::new(
            ErrorCode::Cancel,
            "plugin execution was cancelled",
        ));
    }

    let events_path = job_dir.join(EVENTS_FILE);
    let mut events = File::create(&events_path)
        .map_err(|error| PluginError::process(format!("cannot create events file: {error}")))?;
    let stop_watchdog = Arc::new((Mutex::new(false), Condvar::new()));
    let watchdog_state = Arc::clone(&stop_watchdog);
    let timeout = Duration::from_millis(request.timeout_ms.min(DEFAULT_TIMEOUT.as_millis() as u64));
    let watchdog = thread::spawn(move || {
        let (lock, wake) = &*watchdog_state;
        let guard = lock.lock().expect("watchdog lock poisoned");
        let (guard, _) = wake
            .wait_timeout_while(guard, timeout, |stopped| !*stopped)
            .expect("watchdog wait poisoned");
        if !*guard {
            std::process::exit(124);
        }
    });

    let progress_write_failed = Arc::new(AtomicBool::new(false));
    let last_progress = Arc::new(AtomicU32::new(0));
    let write_failed = Arc::clone(&progress_write_failed);
    let observed_progress = Arc::clone(&last_progress);
    let on_progress = move |permille: u32| {
        observed_progress.store(permille, Ordering::Relaxed);
        let event = RunnerEvent {
            event: "progress".to_owned(),
            permille,
        };
        match serde_json::to_vec(&event) {
            Ok(mut bytes) => {
                bytes.push(b'\n');
                if events.write_all(&bytes).is_err() || events.flush().is_err() {
                    write_failed.store(true, Ordering::Relaxed);
                }
            }
            Err(_) => write_failed.store(true, Ordering::Relaxed),
        }
    };

    let execution = execute_in_process(
        &wasm,
        &input,
        &request.limits,
        cancel,
        Box::new(on_progress),
    );
    {
        let (lock, wake) = &*stop_watchdog;
        let mut stopped = lock.lock().expect("watchdog lock poisoned");
        *stopped = true;
        wake.notify_all();
    }
    let _ = watchdog.join();
    if progress_write_failed.load(Ordering::Relaxed) {
        return Err(PluginError::process("cannot write progress events"));
    }
    execution.map(|mut staged| {
        staged.progress = last_progress.load(Ordering::Relaxed);
        staged
    })
}

/// Parent-side supervision of one isolated `plugin-runner` child.
fn supervise_runner(
    executable: &Path,
    job_dir: &Path,
    timeout: Duration,
    limits: &RunLimits,
    cancel: &(dyn Fn() -> bool + Send + Sync),
    on_progress: &mut dyn FnMut(u32),
) -> Result<StagedJson, PluginError> {
    let timeout = clamped_timeout(timeout);
    let mut command = Command::new(executable);
    command
        .arg("--job-dir")
        .arg(job_dir)
        .current_dir(job_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    configure_runner_command(&mut command)?;
    let child = command.spawn().map_err(|error| {
        PluginError::process(format!(
            "cannot start plugin runner {}: {error}",
            executable.display()
        ))
    })?;
    let mut child = ChildGuard::new(child);
    let mut memory_budget = attach_runner_memory_budget(child.id())?;

    let events_path = job_dir.join(EVENTS_FILE);
    let result_path = job_dir.join(RESULT_FILE);
    let cancel_path = job_dir.join(CANCEL_FILE);
    let started = Instant::now();
    let mut events_offset = 0u64;
    let mut pending_event = Vec::new();
    let mut last_progress = 0u32;
    let mut cancel_started = None;
    let mut cancellation_observed = false;
    let mut timed_out = false;
    let status = loop {
        drain_progress_events(
            &events_path,
            &mut events_offset,
            &mut pending_event,
            &mut last_progress,
            on_progress,
        )?;
        if let Some(exit) = child
            .try_wait()
            .map_err(|error| PluginError::process(format!("cannot poll plugin runner: {error}")))?
        {
            break exit;
        }
        memory_budget.check_limit()?;
        if cancel() {
            cancellation_observed = true;
            if cancel_started.is_none() {
                let _ = fs::write(&cancel_path, b"cancel\n");
                cancel_started = Some(Instant::now());
            }
            if cancel_started.is_some_and(|at| at.elapsed() >= CANCEL_GRACE) {
                break child.terminate_and_wait()?;
            }
        }
        if started.elapsed() >= timeout {
            timed_out = true;
            break child.terminate_and_wait()?;
        }
        thread::sleep(Duration::from_millis(10));
    };
    let peak_memory_bytes = memory_budget.peak_memory_bytes();

    drain_progress_events(
        &events_path,
        &mut events_offset,
        &mut pending_event,
        &mut last_progress,
        on_progress,
    )?;
    if cancellation_observed || cancel() {
        return Err(PluginError::new(
            ErrorCode::Cancel,
            "plugin execution was cancelled",
        ));
    }
    if timed_out || status.code() == Some(124) {
        return Err(PluginError::new(
            ErrorCode::Timeout,
            "plugin runner exceeded the wall-clock timeout",
        ));
    }
    let result_bytes = match read_bounded_file(&result_path, MAX_RESULT_BYTES) {
        Ok(bytes) => bytes,
        Err(_) => {
            return Err(PluginError::process(format!(
                "plugin runner exited without a result (status {status})"
            )));
        }
    };
    let result: RunnerResult = serde_json::from_slice(&result_bytes)
        .map_err(|error| PluginError::process(format!("invalid runner result: {error}")))?;
    if result.protocol_version != JOB_PROTOCOL_VERSION {
        return Err(PluginError::process(
            "plugin runner returned an unsupported protocol version",
        ));
    }
    if !result.ok {
        return Err(result.error.unwrap_or_else(|| {
            PluginError::process("plugin runner reported failure without details")
        }));
    }
    if !status.success() {
        return Err(PluginError::process(format!(
            "plugin runner failed with status {status}"
        )));
    }
    if result.output_file.as_deref() != Some(OUTPUT_FILE) {
        return Err(PluginError::process(
            "plugin runner returned an invalid output file reference",
        ));
    }
    validate_diagnostics(&result.diagnostics, limits.max_diagnostics)?;
    if result.progress != last_progress {
        return Err(PluginError::process(
            "plugin runner progress events are inconsistent with its result",
        ));
    }
    let output = read_bounded_file(&job_dir.join(OUTPUT_FILE), limits.max_output_bytes)?;
    if output.is_empty() {
        return Err(PluginError::abi(
            "plugin returned success without emitting a JSON document",
        ));
    }
    let validation_cancel = || cancel();
    validate_standard_output(&output, &result.diagnostics, &validation_cancel)?;
    let mut stats = result.stats.unwrap_or_default();
    if peak_memory_bytes.is_some() {
        stats.peak_memory_bytes = peak_memory_bytes;
    }
    Ok(StagedJson {
        bytes: output,
        diagnostics: result.diagnostics,
        progress: result.progress,
        stats,
    })
}

struct ChildGuard {
    child: Child,
    finished: bool,
}

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self {
            child,
            finished: false,
        }
    }

    fn id(&self) -> u32 {
        self.child.id()
    }

    fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        let status = self.child.try_wait()?;
        if status.is_some() {
            self.finished = true;
        }
        Ok(status)
    }

    fn terminate_and_wait(&mut self) -> Result<ExitStatus, PluginError> {
        terminate_child(&mut self.child)?;
        let status = wait_child(&mut self.child)?;
        self.finished = true;
        Ok(status)
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !self.finished && terminate_child(&mut self.child).is_ok() {
            let _ = wait_child(&mut self.child);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JobRequest {
    protocol_version: String,
    plugin_id: String,
    plugin_version: String,
    sha256: String,
    timeout_ms: u64,
    limits: RunLimits,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RunnerEvent {
    event: String,
    permille: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerResult {
    protocol_version: String,
    ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<PluginError>,
    progress: u32,
    #[serde(default)]
    diagnostics: Vec<PluginDiagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stats: Option<RunStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output_file: Option<String>,
}

impl RunnerResult {
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.ok
    }

    #[must_use]
    pub fn error(&self) -> Option<&PluginError> {
        self.error.as_ref()
    }
}

#[derive(Serialize)]
struct EntryMeta<'a> {
    path: &'a str,
    size: u64,
}

struct HostEntry {
    path: String,
    size: u64,
    file: File,
}

struct ExecutionState {
    entries: Vec<HostEntry>,
    entry_meta: Vec<Vec<u8>>,
    store_limits: StoreLimits,
    host: HostState,
}

struct HostState {
    output: Vec<u8>,
    diagnostics: Vec<PluginDiagnostic>,
    progress: u32,
    calls: u64,
    read_total: u64,
    limits: RunLimits,
    cancel: Arc<dyn Fn() -> bool + Send + Sync>,
    on_progress: Box<dyn FnMut(u32) + Send + 'static>,
    fatal: Option<FatalFailure>,
}

struct FatalFailure {
    error: PluginError,
    return_code: i32,
}

fn define_host_functions(linker: &mut Linker<ExecutionState>) -> Result<(), PluginError> {
    linker
        .func_wrap("et_v1", "entry_count", host_entry_count)
        .and_then(|linker| linker.func_wrap("et_v1", "entry_meta", host_entry_meta))
        .and_then(|linker| linker.func_wrap("et_v1", "read_at", host_read_at))
        .and_then(|linker| linker.func_wrap("et_v1", "emit", host_emit))
        .and_then(|linker| linker.func_wrap("et_v1", "progress", host_progress))
        .and_then(|linker| linker.func_wrap("et_v1", "diagnostic", host_diagnostic))
        .and_then(|linker| linker.func_wrap("et_v1", "cancelled", host_cancelled))
        .map_err(|error| PluginError::process(format!("cannot define host functions: {error}")))?;
    Ok(())
}

fn host_entry_count(mut caller: Caller<'_, ExecutionState>) -> i32 {
    if let Err(code) = begin_call(caller.data_mut()) {
        return code;
    }
    caller.data().entries.len() as i32
}

fn host_entry_meta(mut caller: Caller<'_, ExecutionState>, index: i32, dst: i32, cap: i32) -> i32 {
    if let Err(code) = begin_call(caller.data_mut()) {
        return code;
    }
    if index < 0 || cap < 0 {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("entry_meta received a negative index or capacity"),
            -1,
        );
    }
    let Some(memory) = exported_memory(&caller) else {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("export memory is unavailable"),
            -6,
        );
    };
    let (memory_bytes, state) = memory.data_and_store_mut(&mut caller);
    let Some(meta) = state.entry_meta.get(index as usize) else {
        return fail_host(
            &mut state.host,
            PluginError::abi(format!("entry_meta index {index} is out of range")),
            -2,
        );
    };
    let required = meta.len();
    if cap == 0 || (cap as usize) < required {
        return required as i32;
    }
    let Some(range) = checked_range(dst, cap as usize, memory_bytes.len()) else {
        return fail_host(
            &mut state.host,
            PluginError::abi("entry_meta destination range is outside linear memory"),
            -1,
        );
    };
    memory_bytes[range.start..range.start + required].copy_from_slice(meta);
    required as i32
}

fn host_read_at(
    mut caller: Caller<'_, ExecutionState>,
    index: i32,
    offset: i64,
    dst: i32,
    cap: i32,
) -> i32 {
    if let Err(code) = begin_call(caller.data_mut()) {
        return code;
    }
    if cap <= 0 {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("read_at capacity must be positive"),
            -1,
        );
    }
    if cap as usize > MAX_READ_CHUNK {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::limit(format!(
                "read_at capacity {} exceeds {MAX_READ_CHUNK} bytes",
                cap
            )),
            -4,
        );
    }
    if index < 0 || offset < 0 {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("read_at received a negative entry or offset"),
            -2,
        );
    }
    let Some(memory) = exported_memory(&caller) else {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("export memory is unavailable"),
            -6,
        );
    };
    let (memory_bytes, state) = memory.data_and_store_mut(&mut caller);
    let Some(range) = checked_range(dst, cap as usize, memory_bytes.len()) else {
        return fail_host(
            &mut state.host,
            PluginError::abi("read_at destination range is outside linear memory"),
            -1,
        );
    };
    let Some(entry) = state.entries.get_mut(index as usize) else {
        return fail_host(
            &mut state.host,
            PluginError::abi(format!("read_at index {index} is out of range")),
            -2,
        );
    };
    let offset_u64 = offset as u64;
    if offset_u64 > entry.size {
        return fail_host(
            &mut state.host,
            PluginError::abi(format!(
                "read_at offset {offset} exceeds entry size {}",
                entry.size
            )),
            -2,
        );
    }
    let actual = (entry.size - offset_u64).min(cap as u64) as usize;
    let Some(total) = state.host.read_total.checked_add(actual as u64) else {
        return fail_host(
            &mut state.host,
            PluginError::limit("read_at total byte counter overflowed"),
            -4,
        );
    };
    if total > state.host.limits.max_read_total {
        let limit = state.host.limits.max_read_total;
        return fail_host(
            &mut state.host,
            PluginError::limit(format!("read_at total {} exceeds {} bytes", total, limit)),
            -4,
        );
    }
    if actual > 0 {
        if let Err(error) = entry.file.seek(SeekFrom::Start(offset_u64)).and_then(|_| {
            entry
                .file
                .read_exact(&mut memory_bytes[range.start..range.start + actual])
        }) {
            return fail_host(
                &mut state.host,
                PluginError::process(format!("read_at input read failed: {error}")),
                -3,
            );
        }
    }
    state.host.read_total = total;
    actual as i32
}

fn host_emit(mut caller: Caller<'_, ExecutionState>, src: i32, len: i32) -> i32 {
    if let Err(code) = begin_call(caller.data_mut()) {
        return code;
    }
    if len <= 0 {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("emit length must be positive"),
            -1,
        );
    }
    if len as usize > MAX_EMIT_CHUNK {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::limit(format!("emit chunk {len} exceeds {MAX_EMIT_CHUNK} bytes")),
            -4,
        );
    }
    let Some(memory) = exported_memory(&caller) else {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("export memory is unavailable"),
            -6,
        );
    };
    let (memory_bytes, state) = memory.data_and_store_mut(&mut caller);
    let Some(range) = checked_range(src, len as usize, memory_bytes.len()) else {
        return fail_host(
            &mut state.host,
            PluginError::abi("emit source range is outside linear memory"),
            -1,
        );
    };
    let Some(total) = state.host.output.len().checked_add(len as usize) else {
        return fail_host(
            &mut state.host,
            PluginError::limit("emit total output counter overflowed"),
            -4,
        );
    };
    if total > state.host.limits.max_output_bytes || total > MAX_OUTPUT_BYTES {
        let limit = state.host.limits.max_output_bytes;
        return fail_host(
            &mut state.host,
            PluginError::limit(format!("emit total {} exceeds {} bytes", total, limit)),
            -4,
        );
    }
    state.host.output.extend_from_slice(&memory_bytes[range]);
    0
}

fn host_progress(mut caller: Caller<'_, ExecutionState>, permille: i32) -> i32 {
    if let Err(code) = begin_call(caller.data_mut()) {
        return code;
    }
    let state = caller.data_mut();
    if !(0..=1_000).contains(&permille) {
        return fail_host(
            &mut state.host,
            PluginError::abi(format!("progress {permille} is outside 0..=1000")),
            -1,
        );
    }
    let permille = permille as u32;
    if permille < state.host.progress {
        let previous = state.host.progress;
        return fail_host(
            &mut state.host,
            PluginError::abi(format!(
                "progress {permille} is not monotonic after {}",
                previous
            )),
            -1,
        );
    }
    state.host.progress = permille;
    (state.host.on_progress)(permille);
    0
}

fn host_diagnostic(mut caller: Caller<'_, ExecutionState>, src: i32, len: i32) -> i32 {
    if let Err(code) = begin_call(caller.data_mut()) {
        return code;
    }
    if len <= 0 {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("diagnostic length must be positive"),
            -1,
        );
    }
    if len as usize > MAX_DIAGNOSTIC_BYTES {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::limit(format!(
                "diagnostic {len} exceeds {MAX_DIAGNOSTIC_BYTES} bytes"
            )),
            -4,
        );
    }
    let Some(memory) = exported_memory(&caller) else {
        return fail_host(
            &mut caller.data_mut().host,
            PluginError::abi("export memory is unavailable"),
            -6,
        );
    };
    let (memory_bytes, state) = memory.data_and_store_mut(&mut caller);
    let Some(range) = checked_range(src, len as usize, memory_bytes.len()) else {
        return fail_host(
            &mut state.host,
            PluginError::abi("diagnostic source range is outside linear memory"),
            -1,
        );
    };
    if state.host.diagnostics.len() >= state.host.limits.max_diagnostics {
        let limit = state.host.limits.max_diagnostics;
        return fail_host(
            &mut state.host,
            PluginError::limit(format!("diagnostic count exceeds {}", limit)),
            -4,
        );
    }
    let bytes = memory_bytes[range].to_vec();
    let diagnostic: PluginDiagnostic = match serde_json::from_slice(&bytes) {
        Ok(diagnostic) => diagnostic,
        Err(error) => {
            return fail_host(
                &mut state.host,
                PluginError::abi(format!("diagnostic is not valid JSON: {error}")),
                -6,
            );
        }
    };
    if let Err(error) = validate_diagnostic(&diagnostic, &state.entries) {
        return fail_host(&mut state.host, error, -6);
    }
    state.host.diagnostics.push(diagnostic);
    0
}

fn host_cancelled(mut caller: Caller<'_, ExecutionState>) -> i32 {
    let state = caller.data_mut();
    state.host.calls = state.host.calls.saturating_add(1);
    if state.host.calls > state.host.limits.max_calls {
        return fail_host(
            &mut state.host,
            PluginError::limit("host call count exceeded its limit"),
            -4,
        );
    }
    if let Some(fatal) = &state.host.fatal {
        return fatal.return_code;
    }
    i32::from((state.host.cancel)())
}

fn begin_call(state: &mut ExecutionState) -> Result<(), i32> {
    state.host.calls = state.host.calls.saturating_add(1);
    if state.host.calls > state.host.limits.max_calls {
        return Err(fail_host(
            &mut state.host,
            PluginError::limit("host call count exceeded its limit"),
            -4,
        ));
    }
    if let Some(fatal) = &state.host.fatal {
        return Err(fatal.return_code);
    }
    if (state.host.cancel)() {
        return Err(fail_host(
            &mut state.host,
            PluginError::new(ErrorCode::Cancel, "plugin execution was cancelled"),
            -5,
        ));
    }
    Ok(())
}

fn fail_host(state: &mut HostState, error: PluginError, return_code: i32) -> i32 {
    if state.fatal.is_none() {
        state.fatal = Some(FatalFailure { error, return_code });
    }
    state
        .fatal
        .as_ref()
        .map_or(return_code, |failure| failure.return_code)
}

fn exported_memory(caller: &Caller<'_, ExecutionState>) -> Option<Memory> {
    caller.get_export("memory").and_then(Extern::into_memory)
}

fn checked_range(pointer: i32, length: usize, memory_len: usize) -> Option<std::ops::Range<usize>> {
    let start = u64::from(pointer as u32);
    let end = start.checked_add(length as u64)?;
    if end > memory_len as u64 {
        return None;
    }
    Some(start as usize..end as usize)
}

fn validate_diagnostic(
    diagnostic: &PluginDiagnostic,
    entries: &[HostEntry],
) -> Result<(), PluginError> {
    if !is_valid_plugin_code(&diagnostic.code) {
        return Err(PluginError::abi(format!(
            "diagnostic code {:?} must match P_[A-Z0-9_]+",
            diagnostic.code
        )));
    }
    if diagnostic.message.trim().is_empty() {
        return Err(PluginError::abi(
            "diagnostic message must contain non-whitespace content",
        ));
    }
    if diagnostic
        .pointer
        .as_deref()
        .is_some_and(|pointer| !is_valid_json_pointer(pointer))
    {
        return Err(PluginError::abi(
            "diagnostic pointer must be empty or a valid JSON Pointer",
        ));
    }
    if let Some(entry) = &diagnostic.entry {
        if !entries.iter().any(|candidate| candidate.path == *entry) {
            return Err(PluginError::abi(format!(
                "diagnostic entry {entry:?} is not a canonical input path"
            )));
        }
    }
    if diagnostic.line == Some(0) || diagnostic.column == Some(0) {
        return Err(PluginError::abi(
            "diagnostic line and column are one-based and must be positive",
        ));
    }
    Ok(())
}

fn validate_diagnostics(
    diagnostics: &[PluginDiagnostic],
    max_count: usize,
) -> Result<(), PluginError> {
    if diagnostics.len() > max_count {
        return Err(PluginError::limit(format!(
            "runner returned {} diagnostics; maximum is {max_count}",
            diagnostics.len()
        )));
    }
    for diagnostic in diagnostics {
        if !is_valid_plugin_code(&diagnostic.code)
            || serde_json::to_vec(diagnostic)
                .map(|bytes| bytes.len() > MAX_DIAGNOSTIC_BYTES)
                .unwrap_or(true)
        {
            return Err(PluginError::abi(
                "runner returned an invalid plugin diagnostic",
            ));
        }
    }
    Ok(())
}

fn is_valid_plugin_code(code: &str) -> bool {
    let Some(rest) = code.strip_prefix("P_") else {
        return false;
    };
    !rest.is_empty()
        && code.len() <= 128
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

fn is_valid_json_pointer(pointer: &str) -> bool {
    if pointer.is_empty() {
        return true;
    }
    if !pointer.starts_with('/') {
        return false;
    }
    let bytes = pointer.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'~' {
            if !matches!(bytes.get(index + 1), Some(b'0' | b'1')) {
                return false;
            }
            index += 2;
        } else {
            index += 1;
        }
    }
    true
}

fn map_wasmi_error(error: &WasmiError, diagnostics: Vec<PluginDiagnostic>) -> PluginError {
    let (code, message) = if error.as_trap_code() == Some(TrapCode::OutOfFuel) {
        (ErrorCode::Limit, "plugin exhausted its wasmi fuel budget")
    } else {
        (ErrorCode::Trap, "plugin trapped during execution")
    };
    PluginError::new(code, format!("{message}: {error}")).with_diagnostics(diagnostics)
}

fn resolve_runner_executable(override_path: Option<&Path>) -> Result<PathBuf, PluginError> {
    if let Some(path) = override_path {
        if path.is_file() {
            return fs::canonicalize(path).map_err(|error| {
                PluginError::process(format!(
                    "cannot resolve plugin runner {}: {error}",
                    path.display()
                ))
            });
        }
        return Err(PluginError::process(format!(
            "configured plugin runner does not exist: {}",
            path.display()
        )));
    }
    if let Some(path) = std::env::var_os(PLUGIN_RUNNER_ENV) {
        if !path.is_empty() {
            let path = PathBuf::from(path);
            if path.is_file() {
                return fs::canonicalize(&path).map_err(|error| {
                    PluginError::process(format!(
                        "cannot resolve {PLUGIN_RUNNER_ENV} {}: {error}",
                        path.display()
                    ))
                });
            }
            return Err(PluginError::process(format!(
                "{PLUGIN_RUNNER_ENV} does not point to a file: {}",
                path.display()
            )));
        }
    }
    let current = std::env::current_exe().map_err(|error| {
        PluginError::process(format!("cannot resolve current executable: {error}"))
    })?;
    let parent = current
        .parent()
        .ok_or_else(|| PluginError::process("current executable has no parent directory"))?;
    let name = if cfg!(windows) {
        "plugin-runner.exe"
    } else {
        "plugin-runner"
    };
    let candidate = parent.join(name);
    if candidate.is_file() {
        Ok(candidate)
    } else {
        Err(PluginError::process(format!(
            "plugin-runner was not found next to {}; set {PLUGIN_RUNNER_ENV} or RunnerConfig::executable",
            current.display()
        )))
    }
}

fn drain_progress_events(
    path: &Path,
    offset: &mut u64,
    pending: &mut Vec<u8>,
    last_progress: &mut u32,
    on_progress: &mut dyn FnMut(u32),
) -> Result<(), PluginError> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(PluginError::process(format!(
                "cannot read runner events: {error}"
            )));
        }
    };
    file.seek(SeekFrom::Start(*offset))
        .map_err(|error| PluginError::process(format!("cannot seek runner events: {error}")))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| PluginError::process(format!("cannot read runner events: {error}")))?;
    if bytes.is_empty() {
        return Ok(());
    }
    *offset += bytes.len() as u64;
    pending.extend_from_slice(&bytes);
    let Some(last_newline) = pending.iter().rposition(|byte| *byte == b'\n') else {
        return Ok(());
    };
    let complete = pending[..=last_newline].to_vec();
    pending.drain(..=last_newline);
    for line in complete.split(|byte| *byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let event: RunnerEvent = serde_json::from_slice(line)
            .map_err(|error| PluginError::process(format!("invalid runner event: {error}")))?;
        if event.event != "progress" || event.permille > 1_000 || event.permille < *last_progress {
            return Err(PluginError::process(
                "invalid or non-monotonic runner progress",
            ));
        }
        *last_progress = event.permille;
        on_progress(event.permille);
    }
    Ok(())
}

fn terminate_child(child: &mut Child) -> Result<(), PluginError> {
    match child.kill() {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::InvalidInput => Ok(()),
        Err(error) => Err(PluginError::process(format!(
            "cannot terminate plugin runner: {error}"
        ))),
    }
}

fn wait_child(child: &mut Child) -> Result<ExitStatus, PluginError> {
    child
        .wait()
        .map_err(|error| PluginError::process(format!("cannot reap plugin runner: {error}")))
}

fn read_bounded_file(path: &Path, limit: usize) -> Result<Vec<u8>, PluginError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        PluginError::process(format!("cannot inspect {}: {error}", path.display()))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(PluginError::limit(format!(
            "{} is missing, not a regular file, or exceeds {limit} bytes",
            path.display()
        )));
    }
    let file = File::open(path).map_err(|error| {
        PluginError::process(format!("cannot open {}: {error}", path.display()))
    })?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            PluginError::process(format!("cannot read {}: {error}", path.display()))
        })?;
    if bytes.len() > limit {
        return Err(PluginError::limit(format!(
            "{} exceeds {limit} bytes",
            path.display()
        )));
    }
    Ok(bytes)
}

fn write_synced_file(path: &Path, bytes: &[u8]) -> Result<(), PluginError> {
    let mut file = File::create(path).map_err(|error| {
        PluginError::process(format!("cannot create {}: {error}", path.display()))
    })?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|error| PluginError::process(format!("cannot write {}: {error}", path.display())))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), PluginError> {
    let parent = path
        .parent()
        .ok_or_else(|| PluginError::process("output path has no parent directory"))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| PluginError::process(format!("cannot create temporary file: {error}")))?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file_mut().sync_all())
        .map_err(|error| PluginError::process(format!("cannot write temporary file: {error}")))?;
    temp.persist(path).map_err(|error| {
        PluginError::process(format!("cannot atomically replace file: {error}"))
    })?;
    Ok(())
}

fn set_private_dir_permissions(path: &Path) -> Result<(), PluginError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|error| {
            PluginError::process(format!(
                "cannot restrict permissions on {}: {error}",
                path.display()
            ))
        })?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn duration_millis(duration: Duration) -> u64 {
    duration.as_millis().max(1).min(u128::from(u64::MAX)) as u64
}

fn clamped_timeout(timeout: Duration) -> Duration {
    timeout.clamp(MIN_TIMEOUT, DEFAULT_TIMEOUT)
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_codes_are_strict() {
        assert!(is_valid_plugin_code("P_UNMATCHED"));
        assert!(is_valid_plugin_code("P_INVALID_2"));
        assert!(!is_valid_plugin_code("P_"));
        assert!(!is_valid_plugin_code("E_INPUT"));
        assert!(!is_valid_plugin_code("P_lower"));
    }

    #[test]
    fn json_pointers_are_strict() {
        assert!(is_valid_json_pointer(""));
        assert!(is_valid_json_pointer("/"));
        assert!(is_valid_json_pointer("/nodes/0/name"));
        assert!(is_valid_json_pointer("/a~1b/~0c"));
        assert!(!is_valid_json_pointer("nodes/0"));
        assert!(!is_valid_json_pointer("/bad~2escape"));
        assert!(!is_valid_json_pointer("/trailing~"));
    }

    #[test]
    fn checked_ranges_reject_overflow() {
        assert_eq!(checked_range(0, 4, 8), Some(0..4));
        assert_eq!(checked_range(4, 4, 8), Some(4..8));
        assert_eq!(checked_range(7, 2, 8), None);
        assert_eq!(checked_range(-1, 1, 8), None);
    }

    #[test]
    fn limits_never_exceed_contract() {
        let limits = RunLimits {
            fuel: u64::MAX,
            max_calls: u64::MAX,
            max_read_total: u64::MAX,
            max_output_bytes: usize::MAX,
            max_diagnostics: usize::MAX,
        }
        .clamped();
        assert_eq!(limits, RunLimits::default());
    }

    #[test]
    fn configured_timeout_is_clamped_to_the_contract() {
        let runner = PluginRunner::new(RunnerConfig {
            timeout: Duration::MAX,
            ..RunnerConfig::default()
        });
        assert_eq!(runner.config().timeout, DEFAULT_TIMEOUT);
        assert_eq!(clamped_timeout(Duration::ZERO), MIN_TIMEOUT);
    }

    #[test]
    fn events_file_failure_does_not_start_the_watchdog() {
        let job_dir = tempfile::tempdir().expect("job dir");
        let wasm = wat::parse_str(
            r#"(module
                (memory (export "memory") 1 1)
                (func (export "parse") (result i32) i32.const 0)
            )"#,
        )
        .expect("WAT");
        fs::write(job_dir.path().join(MODULE_FILE), &wasm).expect("write module");
        let request = JobRequest {
            protocol_version: JOB_PROTOCOL_VERSION.to_owned(),
            plugin_id: "com.example.watchdog".to_owned(),
            plugin_version: "1.0.0".to_owned(),
            sha256: VerifiedBundle::digest_bytes(&wasm),
            timeout_ms: 1,
            limits: RunLimits::default(),
        };
        fs::write(
            job_dir.path().join(REQUEST_FILE),
            serde_json::to_vec(&request).expect("request JSON"),
        )
        .expect("write request");
        let input_dir = tempfile::tempdir().expect("input dir");
        InputSnapshot::from_directory(input_dir.path(), &crate::InputLimits::default())
            .expect("input snapshot")
            .materialize_to(job_dir.path())
            .expect("materialize input");
        fs::create_dir(job_dir.path().join(EVENTS_FILE)).expect("blocking events directory");

        let error =
            execute_job_directory_inner(job_dir.path()).expect_err("events file cannot be created");
        assert_eq!(error.code, ErrorCode::Process);
        thread::sleep(Duration::from_millis(50));
    }

    #[test]
    fn standard_validation_uses_the_shared_byte_depth_and_entity_limits() {
        let output = br#"{"schema_version":"1.0","network_id":"limits","name":"Limits","nodes":[{"id":"n1","name":"N1","layers":["physical"]},{"id":"n2","name":"N2","layers":["physical"]}],"ports":[],"links":[]}"#;
        let cancel = || false;

        let byte_limited =
            topo_core::Limits::new(output.len() - 1, topo_core::DEFAULT_MAX_ENTITIES);
        let error = validate_standard_output_with_limits(output, &[], &byte_limited, &cancel)
            .expect_err("byte limit");
        assert_eq!(error.code, ErrorCode::Limit);

        let entity_limited = topo_core::Limits::new(output.len(), 1);
        let error = validate_standard_output_with_limits(output, &[], &entity_limited, &cancel)
            .expect_err("entity limit");
        assert_eq!(error.code, ErrorCode::Limit);

        let defaults = topo_core::Limits::default();
        assert_eq!(defaults.max_bytes, MAX_OUTPUT_BYTES);
        assert_eq!(defaults.max_bytes, topo_core::DEFAULT_MAX_BYTES);
        assert_eq!(defaults.max_entities, 2_000_000);
        assert_eq!(topo_core::MAX_JSON_DEPTH, 64);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_child_memory_limit_is_applied_before_exec() {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("ulimit -v");
        configure_runner_command(&mut command).expect("configure rlimit");
        let output = command.output().expect("run shell");
        assert!(output.status.success());
        let limit = String::from_utf8(output.stdout)
            .expect("UTF-8")
            .trim()
            .parse::<u64>()
            .expect("numeric KiB limit");
        assert_eq!(limit, crate::platform::CHILD_MEMORY_LIMIT_BYTES / 1024);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_memory_budget_samples_the_child_footprint() {
        let mut child = Command::new("/bin/sleep")
            .arg("1")
            .spawn()
            .expect("spawn sleep");
        let mut budget = attach_runner_memory_budget(child.id()).expect("attach memory monitor");
        budget.check_limit().expect("sample footprint");
        let peak = budget.peak_memory_bytes().expect("footprint sample");
        child.kill().expect("kill sleep");
        child.wait().expect("reap sleep");
        assert!(peak > 0);
        assert!(peak <= crate::platform::CHILD_MEMORY_LIMIT_BYTES);
    }
}
