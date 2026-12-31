use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use iced::widget::scrollable::{Direction as ScrollDirection, Scrollbar};
use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, scrollable, space, text, Column, Row};
use iced::{Alignment, Color, Element, Length, Padding, Size, Task};
use topo_plugin::{
    Candidate, DiagnosticSeverity, ErrorCode, InputEntry, InputLimits, InputSnapshot,
    InstallOutcome, InstalledPlugin, PluginDiagnostic, PluginError, PluginRegistry, PluginRunner,
    PluginVersion, RunStats, RunnerConfig,
};

use super::search_shortcuts::PointerRegion;
use super::{Message, NoticeTone};
use crate::icons::Icon;
use crate::pipeline::{load_pipeline_bytes_cancellable, LoadFailure, LoadedScene};
use crate::ui;

const MODAL_MAX_WIDTH: f32 = 1_040.0;
const MODAL_MAX_HEIGHT: f32 = 820.0;
const MODAL_SCROLLBAR_CLEARANCE: f32 = 8.0;
const MAX_VISIBLE_INPUT_PATHS: usize = 6;
const MAX_VISIBLE_DIAGNOSTICS: usize = 8;
const SAMPLE_ASSETS_ENV: &str = "EASYTOPO_PLUGIN_ASSETS_DIR";
const SAMPLE_PLUGIN_REL: &str = "plugins/campus-dual-table.etplugin";
const SAMPLE_DUAL_TABLE_REL: &str = "plugin-inputs/campus-dual-table/dual-table";
const SAMPLE_DUMP_REL: &str = "plugin-inputs/campus-dual-table/merged/campus.dump";

const COLLECTION_EXTENSIONS: &[&str] = &[
    "csv", "tsv", "txt", "log", "dump", "cfg", "conf", "xml", "yaml", "yml", "jsonl", "ndjson",
    "dat", "data", "in", "out", "sql", "db", "gz", "tar",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SampleInputKind {
    DualTable,
    Dump,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DropRoute {
    Standard(PathBuf),
    PluginBundle(PathBuf),
    Collection(PathBuf),
    Unrecognized(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSelection {
    pub(super) id: String,
    pub(super) version: PluginVersion,
}

impl PluginSelection {
    fn new(id: &str, version: PluginVersion) -> Self {
        Self {
            id: id.to_owned(),
            version,
        }
    }

    fn matches_candidate(&self, candidate: &Candidate) -> bool {
        candidate.id == self.id && candidate.version == self.version
    }

    fn matches_installed(&self, plugin: &InstalledPlugin) -> bool {
        plugin.id() == self.id && plugin.version() == self.version
    }
}

#[derive(Clone, Debug)]
pub(super) struct PluginIssue {
    severity: PluginIssueSeverity,
    code: String,
    message: String,
    location: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PluginIssueSeverity {
    Info,
    Warning,
    Error,
}

impl PluginIssueSeverity {
    const fn label(self) -> &'static str {
        match self {
            Self::Info => "信息",
            Self::Warning => "警告",
            Self::Error => "错误",
        }
    }

    const fn color(self) -> Color {
        match self {
            Self::Info => ui::PRIMARY,
            Self::Warning => ui::DEGRADED,
            Self::Error => ui::DANGER,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PluginRunSuccess {
    pub(super) loaded: LoadedScene,
    pub(super) plugin_id: String,
    pub(super) plugin_name: String,
    pub(super) plugin_version: PluginVersion,
    pub(super) input_source: String,
    pub(super) diagnostics: Vec<PluginIssue>,
    pub(super) total_diagnostics: usize,
    pub(super) warning_count: usize,
    pub(super) stats: RunStats,
}

#[derive(Clone, Debug)]
pub struct PluginRunFailure {
    pub(super) cancelled: bool,
    pub(super) code: String,
    pub(super) message: String,
    pub(super) plugin_name: String,
    pub(super) plugin_version: PluginVersion,
    pub(super) input_source: String,
    pub(super) diagnostics: Vec<PluginIssue>,
    pub(super) total_diagnostics: usize,
}

#[derive(Clone, Debug)]
pub(super) struct PluginParseInfo {
    pub(super) plugin_name: String,
    pub(super) plugin_version: PluginVersion,
    pub(super) input_source: String,
    pub(super) warning_count: usize,
}

#[derive(Clone, Debug)]
pub(super) struct PluginRunCompletion {
    pub(super) result: Result<PluginRunSuccess, PluginRunFailure>,
    pub(super) was_open: bool,
    pub(super) warning_count: usize,
}

#[derive(Clone, Debug)]
struct PluginFeedback {
    tone: NoticeTone,
    text: String,
}

#[derive(Clone, Debug)]
pub(super) struct PluginInputState {
    pub(super) source_label: String,
    pub(super) source_path: Option<PathBuf>,
    pub(super) snapshot: Arc<InputSnapshot>,
    pub(super) entries: Vec<InputEntry>,
    pub(super) total_bytes: u64,
    pub(super) candidates: Vec<Candidate>,
    pub(super) manual_candidates: Vec<InstalledPlugin>,
    pub(super) registry_error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct NormalizedInputData {
    input: PluginInputState,
    plugins: Vec<InstalledPlugin>,
    registry_root: Option<PathBuf>,
    registry_error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct SampleAssets {
    pub(super) plugin: Option<PathBuf>,
    pub(super) dual_table: Option<PathBuf>,
    pub(super) dump: Option<PathBuf>,
}

impl SampleAssets {
    fn from_roots(roots: &[PathBuf]) -> Self {
        let mut assets = Self::default();
        for root in roots {
            if assets.plugin.is_none() {
                assets.plugin = existing_file(root.join(SAMPLE_PLUGIN_REL));
            }
            if assets.dual_table.is_none() {
                assets.dual_table = existing_directory(root.join(SAMPLE_DUAL_TABLE_REL));
            }
            if assets.dump.is_none() {
                assets.dump = existing_file(root.join(SAMPLE_DUMP_REL));
            }
            if assets.plugin.is_some() && assets.dual_table.is_some() && assets.dump.is_some() {
                break;
            }
        }
        assets
    }

    pub(super) const fn plugin_missing(&self) -> bool {
        self.plugin.is_none()
    }

    pub(super) const fn dual_table_missing(&self) -> bool {
        self.dual_table.is_none()
    }

    pub(super) const fn dump_missing(&self) -> bool {
        self.dump.is_none()
    }
}

#[derive(Clone, Debug)]
struct ActivePluginRun {
    run_id: u64,
    selection: PluginSelection,
    plugin_name: String,
    input_source: String,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
    cancel_requested: bool,
    displayed_progress: u32,
}

#[derive(Clone, Debug)]
struct ActiveRegistryOperation {
    request_id: u64,
    label: String,
    show_success_feedback: bool,
}

#[derive(Clone, Debug)]
struct RegistrySnapshot {
    root: PathBuf,
    plugins: Vec<InstalledPlugin>,
}

impl RegistrySnapshot {
    fn from_registry(registry: &PluginRegistry) -> Self {
        Self {
            root: registry.root().to_path_buf(),
            plugins: registry.plugins().to_vec(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PluginRegistryCompletion {
    snapshot: Option<RegistrySnapshot>,
    feedback: String,
    clear_registry: bool,
}

impl PluginRegistryCompletion {
    fn success(registry: &PluginRegistry, feedback: String) -> Self {
        Self {
            snapshot: Some(RegistrySnapshot::from_registry(registry)),
            feedback,
            clear_registry: false,
        }
    }

    fn failure(feedback: String, clear_registry: bool) -> Self {
        Self {
            snapshot: None,
            feedback,
            clear_registry,
        }
    }
}

#[derive(Clone, Debug)]
enum RegistryCommand {
    Refresh,
    Install(PathBuf),
    SetEnabled { id: String, enabled: bool },
    Activate { id: String, version: PluginVersion },
    Rollback { id: String },
}

impl RegistryCommand {
    fn label(&self) -> String {
        match self {
            Self::Refresh => "刷新插件列表".to_owned(),
            Self::Install(_) => "验证并安装插件".to_owned(),
            Self::SetEnabled { enabled: true, .. } => "启用插件".to_owned(),
            Self::SetEnabled { enabled: false, .. } => "禁用插件".to_owned(),
            Self::Activate { .. } => "切换激活版本".to_owned(),
            Self::Rollback { .. } => "回退插件版本".to_owned(),
        }
    }
}

#[derive(Clone, Debug)]
enum PluginRunReport {
    Success {
        plugin_id: String,
        plugin_name: String,
        plugin_version: PluginVersion,
        input_source: String,
        stats: RunStats,
        diagnostics: Vec<PluginIssue>,
        total_diagnostics: usize,
        warning_count: usize,
    },
    Failed {
        cancelled: bool,
        code: String,
        message: String,
        plugin_name: String,
        plugin_version: PluginVersion,
        input_source: String,
        diagnostics: Vec<PluginIssue>,
        total_diagnostics: usize,
    },
}

impl PluginRunReport {
    fn from_result(result: &Result<PluginRunSuccess, PluginRunFailure>) -> Self {
        match result {
            Ok(success) => Self::Success {
                plugin_id: success.plugin_id.clone(),
                plugin_name: success.plugin_name.clone(),
                plugin_version: success.plugin_version,
                input_source: success.input_source.clone(),
                stats: success.stats.clone(),
                diagnostics: success.diagnostics.clone(),
                total_diagnostics: success.total_diagnostics,
                warning_count: success.warning_count,
            },
            Err(failure) => Self::Failed {
                cancelled: failure.cancelled,
                code: failure.code.clone(),
                message: failure.message.clone(),
                plugin_name: failure.plugin_name.clone(),
                plugin_version: failure.plugin_version,
                input_source: failure.input_source.clone(),
                diagnostics: failure.diagnostics.clone(),
                total_diagnostics: failure.total_diagnostics,
            },
        }
    }

    fn warning_count(&self) -> usize {
        match self {
            Self::Success { warning_count, .. } => *warning_count,
            Self::Failed { .. } => 0,
        }
    }
}

#[derive(Default)]
pub(super) struct PluginUiState {
    open: bool,
    registry_root_override: Option<PathBuf>,
    runner_config: RunnerConfig,
    registry_root: Option<PathBuf>,
    plugins: Vec<InstalledPlugin>,
    registry_error: Option<String>,
    sample_assets: SampleAssets,
    input: Option<PluginInputState>,
    input_loading: bool,
    input_generation: u64,
    input_error: Option<String>,
    selected: Option<PluginSelection>,
    feedback: Option<PluginFeedback>,
    registry_operation: Option<ActiveRegistryOperation>,
    next_registry_id: u64,
    active_run: Option<ActivePluginRun>,
    last_run: Option<PluginRunReport>,
    next_run_id: u64,
}

impl PluginUiState {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn open(&mut self) -> Task<Message> {
        self.open = true;
        self.sample_assets = resolve_sample_assets();
        self.refresh_registry(false)
    }

    pub(super) fn open_for_action(&mut self) {
        self.open = true;
        self.sample_assets = resolve_sample_assets();
    }

    pub(super) fn show_error(&mut self, message: impl Into<String>) {
        self.set_feedback(NoticeTone::Danger, message);
    }

    pub(super) fn close(&mut self) {
        self.open = false;
    }

    pub(super) fn run_in_progress(&self) -> bool {
        self.active_run.is_some()
    }

    pub(super) fn registry_busy(&self) -> bool {
        self.registry_operation.is_some()
    }

    pub(super) fn has_warning_badge(&self) -> bool {
        self.last_run
            .as_ref()
            .is_some_and(|report| report.warning_count() > 0)
    }

    pub(super) fn has_failure_badge(&self) -> bool {
        matches!(self.last_run, Some(PluginRunReport::Failed { .. }))
    }

    #[cfg(test)]
    pub(super) fn feedback_text(&self) -> Option<&str> {
        self.feedback
            .as_ref()
            .map(|feedback| feedback.text.as_str())
    }

    #[cfg(test)]
    pub(super) fn plugins(&self) -> &[InstalledPlugin] {
        &self.plugins
    }

    #[cfg(test)]
    pub(super) fn set_registry_root_for_test(&mut self, root: PathBuf) {
        self.registry_root_override = Some(root);
    }

    #[cfg(test)]
    fn run_registry_command_for_test(&mut self, command: RegistryCommand) {
        self.next_registry_id = self.next_registry_id.wrapping_add(1).max(1);
        let request_id = self.next_registry_id;
        self.registry_operation = Some(ActiveRegistryOperation {
            request_id,
            label: command.label(),
            show_success_feedback: true,
        });
        let completion = execute_registry_command(self.registry_root_override.as_deref(), command);
        assert!(self.handle_registry_finished(request_id, completion));
    }

    #[cfg(test)]
    pub(super) fn force_active_run_for_test(&mut self, selection: PluginSelection) -> u64 {
        self.next_run_id = self.next_run_id.wrapping_add(1).max(1);
        let run_id = self.next_run_id;
        self.active_run = Some(ActivePluginRun {
            run_id,
            selection,
            plugin_name: "测试插件".to_owned(),
            input_source: "测试输入".to_owned(),
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(AtomicU32::new(0)),
            cancel_requested: false,
            displayed_progress: 0,
        });
        run_id
    }

    #[cfg(test)]
    pub(super) fn active_run_cancel_requested_for_test(&self) -> bool {
        self.active_run
            .as_ref()
            .is_some_and(|run| run.cancel.load(Ordering::Acquire))
    }

    pub(super) fn refresh_registry(&mut self, show_success_feedback: bool) -> Task<Message> {
        self.begin_registry_command(
            RegistryCommand::Refresh,
            show_success_feedback,
            show_success_feedback,
        )
    }

    pub(super) fn handle_registry_finished(
        &mut self,
        request_id: u64,
        completion: PluginRegistryCompletion,
    ) -> bool {
        let Some(operation) = self.registry_operation.as_ref() else {
            return false;
        };
        if operation.request_id != request_id {
            return false;
        }
        let operation = self
            .registry_operation
            .take()
            .expect("checked active registry operation");
        if let Some(snapshot) = completion.snapshot {
            self.apply_registry_snapshot(snapshot);
            if operation.show_success_feedback {
                self.set_feedback(NoticeTone::Success, completion.feedback);
            }
        } else {
            if completion.clear_registry {
                self.clear_registry_with_error(completion.feedback.clone());
            }
            self.set_feedback(NoticeTone::Danger, completion.feedback);
        }
        true
    }

    fn clear_registry_with_error(&mut self, error: String) {
        self.plugins.clear();
        self.registry_error = Some(error);
        if let Some(input) = self.input.as_mut() {
            input.candidates.clear();
            input.manual_candidates.clear();
            input.registry_error = self.registry_error.clone();
        }
        self.selected = None;
    }

    fn apply_registry_snapshot(&mut self, snapshot: RegistrySnapshot) {
        self.registry_root = Some(snapshot.root);
        self.registry_error = None;
        self.plugins = snapshot.plugins;
        let manual_candidates = enabled_active_plugins(&self.plugins);
        if let Some(input) = self.input.as_mut() {
            input.candidates = matching_candidates(&self.plugins, &input.snapshot);
            input.manual_candidates = manual_candidates;
            input.registry_error = None;
        }
        self.reconcile_selection();
    }

    fn reconcile_selection(&mut self) {
        let Some(input) = self.input.as_ref() else {
            self.selected = None;
            return;
        };
        let still_available = self.selected.as_ref().is_some_and(|selection| {
            input
                .candidates
                .iter()
                .any(|candidate| selection.matches_candidate(candidate))
                || input
                    .manual_candidates
                    .iter()
                    .any(|plugin| selection.matches_installed(plugin))
        });
        if !still_available {
            self.selected = initial_candidate_selection(&input.candidates);
        }
    }

    fn begin_registry_command(
        &mut self,
        command: RegistryCommand,
        show_success_feedback: bool,
        report_blocker: bool,
    ) -> Task<Message> {
        let blocker = if self.run_in_progress() {
            Some("解析正在运行，请先完成或取消当前任务，再更新插件。")
        } else if self.input_loading {
            Some("正在规范化采集输入，请等待完成后再更新插件。")
        } else if self.registry_operation.is_some() {
            Some("插件登记正在后台更新，请等待当前操作完成。")
        } else {
            None
        };
        if let Some(blocker) = blocker {
            if report_blocker {
                self.set_feedback(NoticeTone::Danger, blocker);
            }
            return Task::none();
        }
        self.next_registry_id = self.next_registry_id.wrapping_add(1).max(1);
        let request_id = self.next_registry_id;
        let label = command.label();
        self.registry_operation = Some(ActiveRegistryOperation {
            request_id,
            label,
            show_success_feedback,
        });
        self.feedback = None;
        let registry_root = self.registry_root_override.clone();
        Task::perform(
            async move {
                let completion = execute_registry_command(registry_root.as_deref(), command);
                Message::PluginRegistryFinished {
                    request_id,
                    completion: Box::new(completion),
                }
            },
            |message| message,
        )
    }

    pub(super) fn install_bundle_path(&mut self, path: &Path) -> Task<Message> {
        self.begin_registry_command(RegistryCommand::Install(path.to_path_buf()), true, true)
    }

    pub(super) fn install_bundled_plugin(&mut self) -> Task<Message> {
        self.sample_assets = resolve_sample_assets();
        let Some(path) = self.sample_assets.plugin.clone() else {
            self.set_feedback(
                NoticeTone::Danger,
                format!(
                    "未找到随包示例插件。请设置 {SAMPLE_ASSETS_ENV} 指向 samples 目录，或使用“安装 .etplugin”选择本地文件。"
                ),
            );
            return Task::none();
        };
        self.install_bundle_path(&path)
    }

    pub(super) fn set_enabled(&mut self, id: &str, enabled: bool) -> Task<Message> {
        self.begin_registry_command(
            RegistryCommand::SetEnabled {
                id: id.to_owned(),
                enabled,
            },
            true,
            true,
        )
    }

    pub(super) fn activate(&mut self, id: &str, version: PluginVersion) -> Task<Message> {
        self.begin_registry_command(
            RegistryCommand::Activate {
                id: id.to_owned(),
                version,
            },
            true,
            true,
        )
    }

    pub(super) fn rollback(&mut self, id: &str) -> Task<Message> {
        self.begin_registry_command(RegistryCommand::Rollback { id: id.to_owned() }, true, true)
    }

    pub(super) fn begin_input(
        &mut self,
        path: PathBuf,
        source_label: String,
    ) -> Option<Task<Message>> {
        if self.run_in_progress() {
            self.set_feedback(NoticeTone::Danger, "解析正在运行，请先完成或取消当前任务。");
            return None;
        }
        if self.input_loading {
            self.set_feedback(
                NoticeTone::Danger,
                "正在规范化上一份采集输入，请等待完成后再导入。",
            );
            return None;
        }
        if self.registry_busy() {
            self.set_feedback(
                NoticeTone::Danger,
                "插件登记正在后台更新，请等待完成后再导入采集输入。",
            );
            return None;
        }
        self.input_generation = self.input_generation.wrapping_add(1).max(1);
        let generation = self.input_generation;
        self.input_loading = true;
        self.input_error = None;
        self.feedback = None;
        let registry_override = self.registry_root_override.clone();
        Some(Task::perform(
            async move {
                let result =
                    normalize_input_job(&path, &source_label, registry_override.as_deref());
                Message::PluginInputNormalized {
                    generation,
                    result: Box::new(result),
                }
            },
            |message| message,
        ))
    }

    pub(super) fn begin_sample_input(&mut self, kind: SampleInputKind) -> Option<Task<Message>> {
        self.sample_assets = resolve_sample_assets();
        let assets = self.sample_assets.clone();
        self.begin_sample_input_from_assets(kind, &assets)
    }

    fn begin_sample_input_from_assets(
        &mut self,
        kind: SampleInputKind,
        assets: &SampleAssets,
    ) -> Option<Task<Message>> {
        let (path, label, missing) = match kind {
            SampleInputKind::DualTable => (
                assets.dual_table.clone(),
                "随包示例采集包（双表）".to_owned(),
                "未找到随包示例双表输入。请设置 EASYTOPO_PLUGIN_ASSETS_DIR 指向 samples 目录，或使用“选择目录”导入本地输入。",
            ),
            SampleInputKind::Dump => (
                assets.dump.clone(),
                "随包示例 dump".to_owned(),
                "未找到随包示例 dump 输入。请设置 EASYTOPO_PLUGIN_ASSETS_DIR 指向 samples 目录，或使用“选择文件”导入本地输入。",
            ),
        };
        let Some(path) = path else {
            self.set_feedback(NoticeTone::Danger, missing);
            return None;
        };
        self.begin_input(path, label)
    }

    pub(super) fn handle_input_normalized(
        &mut self,
        generation: u64,
        result: Result<NormalizedInputData, String>,
    ) {
        if generation != self.input_generation || !self.input_loading {
            return;
        }
        self.input_loading = false;
        match result {
            Ok(data) => {
                self.registry_root = data.registry_root;
                self.registry_error = data.registry_error.clone();
                self.plugins = data.plugins;
                self.input_error = None;
                self.selected = initial_candidate_selection(&data.input.candidates);
                self.input = Some(data.input);
                self.feedback = None;
            }
            Err(error) => {
                self.input_error = Some(error.clone());
                self.set_feedback(NoticeTone::Danger, error);
            }
        }
    }

    pub(super) fn select_candidate(&mut self, selection: PluginSelection) {
        let Some(input) = self.input.as_ref() else {
            return;
        };
        let available = input
            .candidates
            .iter()
            .any(|candidate| selection.matches_candidate(candidate))
            || input
                .manual_candidates
                .iter()
                .any(|plugin| selection.matches_installed(plugin));
        if available {
            self.selected = Some(selection);
            self.feedback = None;
        }
    }

    pub(super) fn start_run(&mut self) -> Option<Task<Message>> {
        if self.active_run.is_some() {
            return None;
        }
        if self.registry_busy() {
            self.set_feedback(
                NoticeTone::Danger,
                "插件登记正在后台更新，请等待完成后再开始解析。",
            );
            return None;
        }
        if self.input_loading {
            self.set_feedback(
                NoticeTone::Danger,
                "采集输入仍在规范化，请等待完成后再开始解析。",
            );
            return None;
        }
        let Some(input) = self.input.as_ref() else {
            self.set_feedback(NoticeTone::Danger, "请先选择并规范化采集输入。");
            return None;
        };
        let Some(selection) = self.selected.clone() else {
            self.set_feedback(NoticeTone::Danger, "请先选择一个解析插件。");
            return None;
        };
        let plugin_name = input
            .candidates
            .iter()
            .find(|candidate| selection.matches_candidate(candidate))
            .map(|candidate| candidate.name.clone())
            .or_else(|| {
                input
                    .manual_candidates
                    .iter()
                    .find(|plugin| selection.matches_installed(plugin))
                    .map(|plugin| plugin.manifest.name.clone())
            })
            .unwrap_or_else(|| selection.id.clone());
        let input_source = input.source_label.clone();
        let snapshot = Arc::clone(&input.snapshot);
        let registry_override = self.registry_root_override.clone();
        let runner_config = self.runner_config.clone();
        self.next_run_id = self.next_run_id.wrapping_add(1).max(1);
        let run_id = self.next_run_id;
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0));
        self.active_run = Some(ActivePluginRun {
            run_id,
            selection: selection.clone(),
            plugin_name: plugin_name.clone(),
            input_source: input_source.clone(),
            cancel: Arc::clone(&cancel),
            progress: Arc::clone(&progress),
            cancel_requested: false,
            displayed_progress: 0,
        });
        self.feedback = None;
        Some(Task::perform(
            async move {
                let result = execute_plugin_run(PluginRunRequest {
                    registry_root: registry_override,
                    runner_config,
                    selection,
                    plugin_name,
                    input_source,
                    snapshot,
                    cancel,
                    progress,
                })
                .map_err(|failure| *failure);
                Message::PluginRunFinished {
                    run_id,
                    result: Box::new(result),
                }
            },
            |message| message,
        ))
    }

    pub(super) fn cancel_run(&mut self) {
        let Some(run) = self.active_run.as_mut() else {
            return;
        };
        if run.cancel_requested {
            return;
        }
        run.cancel.store(true, Ordering::Release);
        run.cancel_requested = true;
    }

    pub(super) fn poll_progress(&mut self) {
        let Some(run) = self.active_run.as_mut() else {
            return;
        };
        let progress = run.progress.load(Ordering::Relaxed).min(1_000);
        if progress > run.displayed_progress {
            run.displayed_progress = progress;
        }
    }

    pub(super) fn finish_run(
        &mut self,
        run_id: u64,
        result: Result<PluginRunSuccess, PluginRunFailure>,
    ) -> Option<PluginRunCompletion> {
        if self.active_run.as_ref().map(|run| run.run_id) != Some(run_id) {
            return None;
        }
        self.active_run = None;
        let was_open = self.open;
        let report = PluginRunReport::from_result(&result);
        let warning_count = report.warning_count();
        self.last_run = Some(report);
        self.feedback = None;
        Some(PluginRunCompletion {
            result,
            was_open,
            warning_count,
        })
    }

    pub(super) fn keep_open_for_warnings(&mut self) {
        self.open = true;
    }

    fn set_feedback(&mut self, tone: NoticeTone, text: impl Into<String>) {
        self.feedback = Some(PluginFeedback {
            tone,
            text: text.into(),
        });
    }
}

fn open_registry(root: Option<&Path>) -> Result<PluginRegistry, String> {
    let result = match root {
        Some(root) => PluginRegistry::open(root),
        None => PluginRegistry::open_default(),
    };
    result.map_err(|error| format!("无法打开插件登记目录：{error}"))
}

fn execute_registry_command(
    root: Option<&Path>,
    command: RegistryCommand,
) -> PluginRegistryCompletion {
    let mut registry = match open_registry(root) {
        Ok(registry) => registry,
        Err(error) => return PluginRegistryCompletion::failure(error, true),
    };
    let result = match command {
        RegistryCommand::Refresh => Ok("插件列表已刷新".to_owned()),
        RegistryCommand::Install(path) => registry
            .install_bundle(&path)
            .map(|outcome| install_feedback(&outcome))
            .map_err(|error| format!("安装失败：{error}")),
        RegistryCommand::SetEnabled { id, enabled } => registry
            .set_enabled(&id, enabled)
            .map(|()| {
                let action = if enabled { "已启用" } else { "已禁用" };
                format!("{action}插件 {id}")
            })
            .map_err(|error| format!("更新启用状态失败：{error}")),
        RegistryCommand::Activate { id, version } => registry
            .activate(&id, version)
            .map(|()| format!("已将 {id} 的 v{version} 设为激活版本"))
            .map_err(|error| format!("切换版本失败：{error}")),
        RegistryCommand::Rollback { id } => registry
            .rollback(&id)
            .map(|version| format!("已将 {id} 回退到 v{version}"))
            .map_err(|error| format!("回退失败：{error}")),
    };
    match result {
        Ok(feedback) => PluginRegistryCompletion::success(&registry, feedback),
        Err(feedback) => PluginRegistryCompletion::failure(feedback, false),
    }
}

fn enabled_active_plugins(plugins: &[InstalledPlugin]) -> Vec<InstalledPlugin> {
    plugins
        .iter()
        .filter(|plugin| plugin.enabled && plugin.active)
        .cloned()
        .collect()
}

fn matching_candidates(plugins: &[InstalledPlugin], snapshot: &InputSnapshot) -> Vec<Candidate> {
    let basenames = snapshot.basenames();
    let mut candidates: Vec<_> = plugins
        .iter()
        .filter(|plugin| plugin.enabled && plugin.active)
        .filter(|plugin| plugin.manifest.matches_names(&basenames))
        .map(|plugin| Candidate {
            id: plugin.manifest.id.clone(),
            name: plugin.manifest.name.clone(),
            version: plugin.manifest.version,
            sha256: plugin.sha256.clone(),
            source: plugin.source.clone(),
            manifest: plugin.manifest.clone(),
        })
        .collect();
    candidates.sort_by(|left, right| left.id.as_bytes().cmp(right.id.as_bytes()));
    candidates
}

fn manual_override_plugins<'a>(
    candidates: &[Candidate],
    manual_candidates: &'a [InstalledPlugin],
) -> Vec<&'a InstalledPlugin> {
    manual_candidates
        .iter()
        .filter(|plugin| {
            !candidates.iter().any(|candidate| {
                candidate.id == plugin.id() && candidate.version == plugin.version()
            })
        })
        .collect()
}

fn install_feedback(outcome: &InstallOutcome) -> String {
    let name = &outcome.plugin.manifest.name;
    let id = outcome.plugin.id();
    let version = outcome.plugin.version();
    if outcome.reused {
        format!("{name}（{id}）v{version} 已安装，复用现有副本")
    } else {
        format!("已安装插件 {name}（{id}）v{version}")
    }
}

fn initial_candidate_selection(candidates: &[Candidate]) -> Option<PluginSelection> {
    match candidates {
        [candidate] => Some(PluginSelection::new(&candidate.id, candidate.version)),
        _ => None,
    }
}

fn normalize_input_job(
    path: &Path,
    source_label: &str,
    registry_root: Option<&Path>,
) -> Result<NormalizedInputData, String> {
    let snapshot = Arc::new(
        InputSnapshot::from_path(path, &InputLimits::default())
            .map_err(|error| format!("采集输入规范化失败：{error}"))?,
    );
    let entries = snapshot.entries().to_vec();
    let total_bytes = entries
        .iter()
        .fold(0u64, |total, entry| total.saturating_add(entry.size));
    let (plugins, candidates, manual_candidates, registry_root, registry_error) =
        match open_registry(registry_root) {
            Ok(registry) => {
                let candidates = registry.match_candidates(&snapshot);
                let manual_candidates = enabled_active_plugins(registry.plugins());
                (
                    registry.plugins().to_vec(),
                    candidates,
                    manual_candidates,
                    Some(registry.root().to_path_buf()),
                    None,
                )
            }
            Err(error) => (Vec::new(), Vec::new(), Vec::new(), None, Some(error)),
        };
    let input = PluginInputState {
        source_label: source_label.to_owned(),
        source_path: Some(path.to_path_buf()),
        snapshot,
        entries,
        total_bytes,
        candidates,
        manual_candidates,
        registry_error: registry_error.clone(),
    };
    Ok(NormalizedInputData {
        input,
        plugins,
        registry_root,
        registry_error,
    })
}

struct PluginRunRequest {
    registry_root: Option<PathBuf>,
    runner_config: RunnerConfig,
    selection: PluginSelection,
    plugin_name: String,
    input_source: String,
    snapshot: Arc<InputSnapshot>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
}

struct PluginRunMetadata {
    plugin_name: String,
    plugin_version: PluginVersion,
    input_source: String,
}

impl PluginRunMetadata {
    fn failure(
        &self,
        cancelled: bool,
        code: String,
        message: String,
        diagnostics: Vec<PluginIssue>,
        total_diagnostics: usize,
    ) -> Box<PluginRunFailure> {
        Box::new(PluginRunFailure {
            cancelled,
            code,
            message,
            plugin_name: self.plugin_name.clone(),
            plugin_version: self.plugin_version,
            input_source: self.input_source.clone(),
            diagnostics,
            total_diagnostics,
        })
    }
}

fn execute_plugin_run(
    request: PluginRunRequest,
) -> Result<PluginRunSuccess, Box<PluginRunFailure>> {
    let PluginRunRequest {
        registry_root,
        runner_config,
        selection,
        plugin_name,
        input_source,
        snapshot,
        cancel,
        progress,
    } = request;
    let metadata = PluginRunMetadata {
        plugin_name,
        plugin_version: selection.version,
        input_source,
    };
    let should_cancel = || cancel.load(Ordering::Relaxed);
    let registry = match open_registry(registry_root.as_deref()) {
        Ok(registry) => registry,
        Err(message) => {
            return Err(metadata.failure(false, "E_PROCESS".to_owned(), message, Vec::new(), 0));
        }
    };
    let loaded = match registry.load(&selection.id, selection.version) {
        Ok(loaded) => loaded,
        Err(error) => {
            return Err(failure_from_plugin_error(error, &metadata, should_cancel()));
        }
    };
    let runner = PluginRunner::new(runner_config);
    let mut runner_progress = 0u32;
    let staged = match runner.run_with_progress(
        &loaded.manifest,
        &loaded.wasm,
        &snapshot,
        &should_cancel,
        &mut |permille| {
            runner_progress = permille.min(1_000);
            progress.store(
                runner_progress.saturating_mul(900) / 1_000,
                Ordering::Relaxed,
            );
        },
    ) {
        Ok(staged) => staged,
        Err(error) => {
            return Err(failure_from_plugin_error(error, &metadata, should_cancel()));
        }
    };
    progress.store(900, Ordering::Relaxed);
    let output_path = PathBuf::from(format!(
        "{}@{} ({})",
        selection.id, selection.version, metadata.input_source
    ));
    let loaded_scene =
        match load_pipeline_bytes_cancellable(&output_path, &staged.bytes, &should_cancel) {
            Ok(scene) => scene,
            Err(load_failure) => {
                return Err(failure_from_load(load_failure, &metadata, should_cancel()));
            }
        };
    progress.store(1_000, Ordering::Relaxed);

    let mut diagnostics = Vec::new();
    let mut warning_count = 0usize;
    for diagnostic in &staged.diagnostics {
        if diagnostic.severity == DiagnosticSeverity::Warning {
            warning_count += 1;
        }
        push_issue(&mut diagnostics, PluginIssue::from_plugin(diagnostic));
    }
    for diagnostic in &loaded_scene.package.diagnostics.records {
        if diagnostic.severity == topo_core::Severity::Warning {
            warning_count += 1;
        }
        push_issue(&mut diagnostics, PluginIssue::from_core(diagnostic));
    }
    let total_diagnostics = staged
        .diagnostics
        .len()
        .saturating_add(loaded_scene.package.diagnostics.total_count);
    Ok(PluginRunSuccess {
        loaded: loaded_scene,
        plugin_id: selection.id,
        plugin_name: metadata.plugin_name,
        plugin_version: metadata.plugin_version,
        input_source: metadata.input_source,
        diagnostics,
        total_diagnostics,
        warning_count,
        stats: staged.stats,
    })
}

fn failure_from_plugin_error(
    error: PluginError,
    metadata: &PluginRunMetadata,
    cancel_requested: bool,
) -> Box<PluginRunFailure> {
    let cancelled = cancel_requested || error.code == ErrorCode::Cancel;
    let code = error.code.as_str().to_owned();
    let message = if error.code == ErrorCode::Timeout {
        format!("插件运行超时：{}", error.message)
    } else if cancelled {
        "解析已取消，当前网络保持不变。".to_owned()
    } else {
        error.message
    };
    let mut diagnostics = Vec::new();
    for diagnostic in &error.diagnostics {
        push_issue(&mut diagnostics, PluginIssue::from_plugin(diagnostic));
    }
    let total_diagnostics = error.diagnostics.len();
    metadata.failure(cancelled, code, message, diagnostics, total_diagnostics)
}

fn failure_from_load(
    load_failure: LoadFailure,
    metadata: &PluginRunMetadata,
    cancel_requested: bool,
) -> Box<PluginRunFailure> {
    let code = load_failure.code();
    let cancelled = cancel_requested || code == "E_CANCEL";
    let message = if cancelled {
        "解析已取消，当前网络保持不变。".to_owned()
    } else {
        load_failure.message()
    };
    let mut diagnostics = Vec::new();
    let mut total_diagnostics = 0usize;
    if let Some(core_diagnostics) = load_failure.diagnostics() {
        total_diagnostics = core_diagnostics.total_count;
        for diagnostic in &core_diagnostics.records {
            push_issue(&mut diagnostics, PluginIssue::from_core(diagnostic));
        }
    }
    metadata.failure(cancelled, code, message, diagnostics, total_diagnostics)
}

fn push_issue(issues: &mut Vec<PluginIssue>, issue: PluginIssue) {
    if issues.len() < MAX_VISIBLE_DIAGNOSTICS {
        issues.push(issue);
    }
}

impl PluginIssue {
    fn from_plugin(diagnostic: &PluginDiagnostic) -> Self {
        Self {
            severity: match diagnostic.severity {
                DiagnosticSeverity::Info => PluginIssueSeverity::Info,
                DiagnosticSeverity::Warning => PluginIssueSeverity::Warning,
                DiagnosticSeverity::Error => PluginIssueSeverity::Error,
            },
            code: diagnostic.code.clone(),
            message: diagnostic.message.clone(),
            location: issue_location(
                diagnostic.pointer.as_deref(),
                diagnostic.entry.as_deref(),
                diagnostic.line,
                diagnostic.column,
                diagnostic.entity_id.as_deref(),
            ),
        }
    }

    fn from_core(diagnostic: &topo_core::Diagnostic) -> Self {
        Self {
            severity: match diagnostic.severity {
                topo_core::Severity::Info => PluginIssueSeverity::Info,
                topo_core::Severity::Warning => PluginIssueSeverity::Warning,
                topo_core::Severity::Error => PluginIssueSeverity::Error,
            },
            code: diagnostic.code.as_str().to_owned(),
            message: diagnostic.message.clone(),
            location: issue_location(
                diagnostic.pointer.as_deref(),
                diagnostic.entry.as_deref(),
                diagnostic.line,
                diagnostic.column,
                diagnostic.entity_id.as_deref(),
            ),
        }
    }
}

fn issue_location(
    pointer: Option<&str>,
    entry: Option<&str>,
    line: Option<u32>,
    column: Option<u32>,
    entity_id: Option<&str>,
) -> Option<String> {
    if let Some(entry) = entry {
        return Some(match (line, column) {
            (Some(line), Some(column)) => format!("{entry}:{line}:{column}"),
            (Some(line), None) => format!("{entry}:{line}"),
            _ => entry.to_owned(),
        });
    }
    if let Some(pointer) = pointer {
        return Some(pointer.to_owned());
    }
    entity_id.map(str::to_owned)
}

pub(super) fn route_dropped_path(path: PathBuf) -> DropRoute {
    if path.is_dir() {
        return DropRoute::Collection(path);
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return DropRoute::Unrecognized(path);
    };
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".etplugin") {
        return DropRoute::PluginBundle(path);
    }
    if lower.ends_with(".json") {
        return DropRoute::Standard(path);
    }
    let extension = Path::new(&lower)
        .extension()
        .and_then(|extension| extension.to_str());
    if lower.ends_with(".zip")
        || extension.is_some_and(|extension| COLLECTION_EXTENSIONS.contains(&extension))
    {
        return DropRoute::Collection(path);
    }
    DropRoute::Unrecognized(path)
}

fn resolve_sample_assets() -> SampleAssets {
    let env_root = std::env::var_os(SAMPLE_ASSETS_ENV)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let current_exe = std::env::current_exe().ok();
    let cwd = std::env::current_dir().ok();
    let workspace_samples = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("samples");
    let roots = sample_asset_roots(
        env_root.as_deref(),
        current_exe.as_deref(),
        cwd.as_deref(),
        &workspace_samples,
    );
    SampleAssets::from_roots(&roots)
}

#[cfg(test)]
fn resolve_sample_assets_in_roots(roots: &[PathBuf]) -> SampleAssets {
    SampleAssets::from_roots(roots)
}

fn sample_asset_roots(
    env_root: Option<&Path>,
    current_exe: Option<&Path>,
    cwd: Option<&Path>,
    workspace_samples: &Path,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(env_root) = env_root {
        push_unique(&mut roots, env_root.to_path_buf());
        push_unique(&mut roots, env_root.join("samples"));
    }
    if let Some(current_exe) = current_exe {
        if let Some(parent) = current_exe.parent() {
            push_unique(&mut roots, parent.join("samples"));
            push_unique(&mut roots, parent.join("Resources").join("samples"));
            push_unique(
                &mut roots,
                parent.join("..").join("Resources").join("samples"),
            );
        }
        for ancestor in current_exe.ancestors().skip(1) {
            push_unique(&mut roots, ancestor.join("samples"));
        }
    }
    if let Some(cwd) = cwd {
        for ancestor in cwd.ancestors() {
            push_unique(&mut roots, ancestor.join("samples"));
        }
    }
    push_unique(&mut roots, workspace_samples.to_path_buf());
    roots
}

fn push_unique(roots: &mut Vec<PathBuf>, path: PathBuf) {
    if !roots.iter().any(|existing| existing == &path) {
        roots.push(path);
    }
}

fn existing_file(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

fn existing_directory(path: PathBuf) -> Option<PathBuf> {
    path.is_dir().then_some(path)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ModalMetrics {
    outer_padding: f32,
    inner_padding: f32,
    modal_width: f32,
    modal_height: f32,
    inner_width: f32,
}

fn modal_metrics(viewport: Size) -> ModalMetrics {
    let compact = viewport.width < 900.0 || viewport.height < 640.0;
    let outer_padding = if compact { 8.0 } else { 16.0 };
    let modal_width = (viewport.width - outer_padding * 2.0).clamp(0.0, MODAL_MAX_WIDTH);
    let modal_height = (viewport.height - outer_padding * 2.0).clamp(0.0, MODAL_MAX_HEIGHT);
    let inner_padding = if compact || modal_width < 560.0 {
        12.0
    } else {
        16.0
    };
    ModalMetrics {
        outer_padding,
        inner_padding,
        modal_width,
        modal_height,
        inner_width: (modal_width - inner_padding * 2.0).max(0.0),
    }
}

pub(super) fn view(state: &PluginUiState, viewport: Size) -> Option<Element<'static, Message>> {
    if !state.is_open() {
        return None;
    }
    let metrics = modal_metrics(viewport);
    let mut body: Vec<Element<'static, Message>> = Vec::new();
    if let Some(feedback) = state.feedback.as_ref() {
        body.push(feedback_banner(feedback));
    }
    body.push(input_section(state, metrics.inner_width));
    if state.last_run.is_some() {
        body.push(run_report_section(state));
    }
    body.push(plugin_manager_section(state, metrics.inner_width));
    let scroll_body = scrollable(
        container(Column::with_children(body).spacing(12).width(Length::Fill))
            .padding(Padding::ZERO.right(MODAL_SCROLLBAR_CLEARANCE))
            .width(Length::Fill),
    )
    .direction(ScrollDirection::Vertical(modal_scrollbar()))
    .width(Length::Fill)
    .height(Length::Fill);
    let modal = container(
        Column::with_children(vec![modal_header(), ui::hairline(), scroll_body.into()])
            .spacing(10)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .padding(metrics.inner_padding)
    .width(Length::Fixed(metrics.modal_width))
    .height(Length::Fixed(metrics.modal_height))
    .style(|_| ui::modal_card_style());
    let scrim = container(modal)
        .padding(metrics.outer_padding)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| ui::modal_scrim_style());
    Some(PointerRegion::blocking(scrim).into())
}

fn modal_scrollbar() -> Scrollbar {
    Scrollbar::new()
        .width(6.0)
        .scroller_width(4.0)
        .margin(1.0)
        .spacing(4.0)
}

fn modal_header() -> Element<'static, Message> {
    let title = Column::with_children(vec![
        text("解析插件与采集导入")
            .size(18)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .into(),
        text("离线规范化采集输入、选择本地插件并隔离运行；结果进入同一严格校验、布局与场景管线。")
            .size(12)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ])
    .spacing(2)
    .width(Length::Fill);
    row![
        container(ui::icon(Icon::Workflow, 18.0, ui::PRIMARY))
            .width(Length::Fixed(36.0))
            .height(Length::Fixed(36.0))
            .center_x(Length::Fixed(36.0))
            .center_y(Length::Fixed(36.0))
            .style(|_| ui::result_icon_style()),
        title,
        button(ui::icon(Icon::X, 14.0, ui::TEXT_SECONDARY))
            .on_press(Message::ClosePluginCenter)
            .style(ui::ghost_button_style)
            .padding([6, 6]),
    ]
    .spacing(10)
    .align_y(Alignment::Start)
    .into()
}

fn feedback_banner(feedback: &PluginFeedback) -> Element<'static, Message> {
    let (color, icon, danger) = match feedback.tone {
        NoticeTone::Danger => (ui::DANGER, Icon::CircleAlert, true),
        NoticeTone::Success => (ui::NORMAL, Icon::Check, false),
        NoticeTone::Neutral => (ui::TEXT_SECONDARY, Icon::Workflow, false),
    };
    container(
        row![
            ui::icon(icon, 15.0, color),
            text(feedback.text.clone())
                .size(12)
                .color(color)
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
        ]
        .spacing(7)
        .align_y(Alignment::Start),
    )
    .padding([9, 11])
    .width(Length::Fill)
    .style(move |_| ui::soft_note_style(danger))
    .into()
}

fn section_header(
    icon: Icon,
    title: &'static str,
    meta: Option<String>,
) -> Element<'static, Message> {
    let mut children: Vec<Element<'static, Message>> = vec![
        container(ui::icon(icon, 16.0, ui::PRIMARY))
            .width(Length::Fixed(32.0))
            .height(Length::Fixed(32.0))
            .center_x(Length::Fixed(32.0))
            .center_y(Length::Fixed(32.0))
            .style(|_| ui::result_icon_style())
            .into(),
        text(title)
            .size(14)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .into(),
        space::horizontal().into(),
    ];
    if let Some(meta) = meta {
        children.push(
            text(meta)
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        );
    }
    Row::with_children(children)
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

fn input_section(state: &PluginUiState, width: f32) -> Element<'static, Message> {
    let mut children: Vec<Element<'static, Message>> = vec![section_header(
        Icon::Database,
        "采集导入",
        Some("本地规范化 · 运行前不加载插件".to_owned()),
    )];
    let compact = width < 620.0;
    if let Some(run) = state.active_run.as_ref() {
        children.push(run_progress_card(run, compact));
    } else {
        let locked = state.input_loading || state.registry_busy();
        let pickers = vec![
            secondary_action_button(
                Icon::FileText,
                "选择文件",
                Message::PickPluginInputFile,
                !locked,
            ),
            secondary_action_button(
                Icon::FolderOpen,
                "选择目录",
                Message::PickPluginInputDirectory,
                !locked,
            ),
            secondary_action_button(
                Icon::Database,
                "选择 ZIP",
                Message::PickPluginInputZip,
                !locked,
            ),
        ];
        children.push(action_grid(pickers, if compact { 1 } else { 3 }));
        let samples = vec![
            secondary_action_button(
                Icon::Workflow,
                "使用随包示例采集包（双表）",
                Message::UseSampleDualTable,
                !locked,
            ),
            secondary_action_button(
                Icon::FileText,
                "使用随包示例 dump",
                Message::UseSampleDump,
                !locked,
            ),
        ];
        children.push(action_grid(samples, if compact { 1 } else { 2 }));
        if state.sample_assets.dual_table_missing() || state.sample_assets.dump_missing() {
            children.push(info_note(
                format!(
                    "部分随包示例不可用：请设置 {SAMPLE_ASSETS_ENV} 指向 samples 目录，或使用本地文件/目录导入。"
                ),
                false,
            ));
        }
        if state.registry_busy() {
            children.push(info_note(
                "插件登记正在后台更新，采集导入会在更新完成后恢复。".to_owned(),
                false,
            ));
        }
    }

    if state.input_loading {
        children.push(
            container(
                row![
                    ui::icon(Icon::RefreshCw, 15.0, ui::PRIMARY),
                    text("正在后台规范化采集输入并读取本地候选…")
                        .size(12)
                        .color(ui::TEXT_SECONDARY)
                        .wrapping(Wrapping::WordOrGlyph),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(|_| ui::soft_group_style())
            .into(),
        );
    }
    if let Some(error) = state.input_error.as_ref() {
        children.push(info_note(error.clone(), true));
    }
    if let Some(input) = state.input.as_ref() {
        children.push(input_summary(input));
        children.push(candidate_selector(state, input, compact));
    } else if !state.input_loading && state.active_run.is_none() {
        children.push(info_note(
            "尚未选择采集输入。可选择单个文件、目录、ZIP，或显式使用随包示例。".to_owned(),
            false,
        ));
    }
    container(
        Column::with_children(children)
            .spacing(10)
            .width(Length::Fill),
    )
    .padding(14)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn run_progress_card(run: &ActivePluginRun, compact: bool) -> Element<'static, Message> {
    let percent = run.displayed_progress.min(1_000) / 10;
    let status = if run.cancel_requested {
        "正在取消解析，等待隔离运行器退出…".to_owned()
    } else if run.displayed_progress >= 900 {
        "正在执行严格校验、语义布局与场景构建…".to_owned()
    } else {
        format!(
            "正在隔离运行 {} v{}…",
            run.plugin_name, run.selection.version
        )
    };
    let content: Element<'static, Message> = if compact {
        Column::with_children(vec![
            text(status)
                .size(13)
                .font(ui::medium_font())
                .color(ui::TEXT)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
            text(format!("{percent}% · 输入：{}", run.input_source))
                .size(11)
                .color(ui::TEXT_SECONDARY)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
        ])
        .spacing(3)
        .width(Length::Fill)
        .into()
    } else {
        row![
            Column::with_children(vec![
                text(status)
                    .size(13)
                    .font(ui::medium_font())
                    .color(ui::TEXT)
                    .into(),
                text(format!("输入：{}", run.input_source))
                    .size(11)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
            ])
            .spacing(2)
            .width(Length::Fill),
            text(format!("{percent}%"))
                .size(13)
                .font(ui::semibold_font())
                .color(ui::PRIMARY),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    };
    let cancel = button(
        row![
            ui::icon(Icon::X, 13.0, ui::DANGER),
            text(if run.cancel_requested {
                "正在取消…"
            } else {
                "取消解析"
            })
            .size(12)
            .color(ui::DANGER),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .on_press_maybe((!run.cancel_requested).then_some(Message::CancelPluginRun))
    .style(ui::danger_outline_button_style)
    .padding([6, 10]);
    let bar = progress_bar(run.displayed_progress);
    container(
        Column::with_children(vec![content, bar, cancel.into()])
            .spacing(9)
            .width(Length::Fill),
    )
    .padding(12)
    .width(Length::Fill)
    .style(|_| ui::card_style())
    .into()
}

fn progress_bar(permille: u32) -> Element<'static, Message> {
    let filled = permille.clamp(1, 1_000) as u16;
    let remaining = 1_000u16.saturating_sub(filled);
    let fill: Element<'static, Message> = container(space::horizontal())
        .width(Length::FillPortion(filled))
        .height(Length::Fixed(6.0))
        .style(|_| container::Style {
            background: Some(ui::PRIMARY.into()),
            ..Default::default()
        })
        .into();
    let track: Element<'static, Message> = container(space::horizontal())
        .width(Length::FillPortion(remaining))
        .height(Length::Fixed(6.0))
        .style(|_| container::Style {
            background: Some(ui::BORDER.into()),
            ..Default::default()
        })
        .into();
    container(
        row![fill, track]
            .width(Length::Fill)
            .height(Length::Fixed(6.0)),
    )
    .width(Length::Fill)
    .height(Length::Fixed(6.0))
    .clip(true)
    .style(|_| container::Style {
        background: Some(ui::BORDER.into()),
        border: iced::Border {
            radius: 999.0.into(),
            ..Default::default()
        },
        ..Default::default()
    })
    .into()
}

fn input_summary(input: &PluginInputState) -> Element<'static, Message> {
    let mut children: Vec<Element<'static, Message>> = vec![row![
        text(input.source_label.clone())
            .size(13)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill),
        text(format!(
            "{} 个条目 · {}",
            input.entries.len(),
            format_bytes(input.total_bytes)
        ))
        .size(12)
        .color(ui::TEXT_SECONDARY),
    ]
    .spacing(8)
    .align_y(Alignment::Start)
    .into()];
    if let Some(path) = input.source_path.as_ref() {
        let path_text = path.display().to_string();
        if path_text != input.source_label {
            children.push(
                text(format!("路径：{path_text}"))
                    .size(11)
                    .color(ui::TEXT_MUTED)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
            );
        }
    }
    let shown = input
        .entries
        .iter()
        .take(MAX_VISIBLE_INPUT_PATHS)
        .collect::<Vec<_>>();
    for entry in &shown {
        children.push(
            row![
                ui::icon(Icon::FileText, 12.0, ui::TEXT_MUTED),
                text(entry.path.clone())
                    .size(11)
                    .font(ui::mono_font())
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                text(format_bytes(entry.size))
                    .size(11)
                    .color(ui::TEXT_MUTED),
            ]
            .spacing(6)
            .align_y(Alignment::Start)
            .into(),
        );
    }
    if input.entries.len() > shown.len() {
        children.push(info_note(
            format!(
                "仅显示前 {} 条规范路径，另有 {} 条。",
                shown.len(),
                input.entries.len() - shown.len()
            ),
            false,
        ));
    }
    container(
        Column::with_children(children)
            .spacing(5)
            .width(Length::Fill),
    )
    .padding(11)
    .width(Length::Fill)
    .style(|_| ui::card_style())
    .into()
}

fn candidate_selector(
    state: &PluginUiState,
    input: &PluginInputState,
    compact: bool,
) -> Element<'static, Message> {
    let mut children: Vec<Element<'static, Message>> = vec![ui::hairline()];
    let selectable = state.active_run.is_none() && !state.input_loading && !state.registry_busy();
    if let Some(error) = input.registry_error.as_ref() {
        children.push(info_note(error.clone(), true));
    }
    match input.candidates.len() {
        0 => {
            children.push(
                text("没有匹配的已启用插件")
                    .size(13)
                    .font(ui::semibold_font())
                    .color(ui::TEXT)
                    .into(),
            );
            children.push(info_note(
                "可在下方插件管理中启用已安装插件，或安装新的本地 .etplugin；也可显式手选已启用插件。"
                    .to_owned(),
                false,
            ));
            if input.manual_candidates.is_empty() {
                children.push(info_note(
                    "当前没有已启用且激活的插件可供手选。".to_owned(),
                    false,
                ));
            }
            children.push(action_grid(
                vec![secondary_action_button(
                    Icon::FileText,
                    "安装本地插件包",
                    Message::PickPluginBundle,
                    selectable,
                )],
                1,
            ));
        }
        1 => {
            let candidate = &input.candidates[0];
            children.push(
                text("已根据输入文件名预选唯一候选")
                    .size(12)
                    .font(ui::medium_font())
                    .color(ui::TEXT_SECONDARY)
                    .into(),
            );
            children.push(candidate_card(
                candidate,
                state.selected.as_ref()
                    == Some(&PluginSelection::new(&candidate.id, candidate.version)),
                true,
                selectable,
            ));
        }
        count => {
            children.push(
                text(format!("检测到 {count} 个候选，请明确选择一个"))
                    .size(13)
                    .font(ui::semibold_font())
                    .color(ui::TEXT)
                    .into(),
            );
            for candidate in &input.candidates {
                let selection = PluginSelection::new(&candidate.id, candidate.version);
                let selected = state.selected.as_ref() == Some(&selection);
                children.push(candidate_card(candidate, selected, false, selectable));
            }
        }
    }

    let alternatives = manual_override_plugins(&input.candidates, &input.manual_candidates);
    if !alternatives.is_empty() {
        children.push(ui::hairline());
        children.push(
            text(if input.candidates.is_empty() {
                "手选已启用插件"
            } else {
                "人工改选其他已启用插件"
            })
            .size(12)
            .font(ui::medium_font())
            .color(ui::TEXT_SECONDARY)
            .into(),
        );
        if !input.candidates.is_empty() {
            children.push(info_note(
                "当前输入存在匹配候选，也可人工改用下列已启用且激活的插件。".to_owned(),
                false,
            ));
        }
        for plugin in alternatives {
            let selection = PluginSelection::new(plugin.id(), plugin.version());
            let selected = state.selected.as_ref() == Some(&selection);
            children.push(selection_button(
                &plugin.manifest.name,
                plugin.id(),
                plugin.version(),
                &match_conditions(plugin),
                selection,
                selected,
                selectable,
            ));
        }
    }

    let start_enabled = state.selected.is_some()
        && state.active_run.is_none()
        && !state.input_loading
        && !state.registry_busy();
    let start_hint = if state.active_run.is_some() {
        "解析运行中，请等待完成或取消。"
    } else if state.input_loading {
        "采集输入仍在后台规范化，请稍候。"
    } else if state.registry_busy() {
        "插件登记正在后台更新，请稍候。"
    } else if state.selected.is_none() {
        if input.candidates.len() > 1 {
            "请先从上方候选列表中选择一个插件。"
        } else {
            "选择输入并确定插件后才能开始解析。"
        }
    } else {
        "仅在点击后从本地登记目录加载插件并启动隔离运行器。"
    };
    let footer: Vec<Element<'static, Message>> = vec![
        text(start_hint)
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .width(Length::Fill)
            .into(),
        button(
            row![
                ui::icon(Icon::Activity, 14.0, Color::WHITE),
                text("开始解析").size(13).color(Color::WHITE),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press_maybe(start_enabled.then_some(Message::StartPluginRun))
        .style(ui::primary_button_style)
        .padding([8, 13])
        .into(),
    ];
    let footer: Element<'static, Message> = if compact {
        Column::with_children(footer).spacing(8).into()
    } else {
        Row::with_children(footer)
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
    };
    children.push(footer);
    Column::with_children(children)
        .spacing(8)
        .width(Length::Fill)
        .into()
}

fn candidate_card(
    candidate: &Candidate,
    selected: bool,
    preselected: bool,
    enabled: bool,
) -> Element<'static, Message> {
    let selection = PluginSelection::new(&candidate.id, candidate.version);
    let mut title: Vec<Element<'static, Message>> = vec![
        text(candidate.name.clone())
            .size(13)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        ui::badge(
            format!("v{}", candidate.version),
            ui::SURFACE_SUBTLE,
            ui::TEXT_SECONDARY,
        ),
    ];
    if preselected {
        title.push(ui::badge("已预选", ui::SELECTED_BG, ui::PRIMARY));
    } else if selected {
        title.push(ui::badge("已选择", ui::SELECTED_BG, ui::PRIMARY));
    }
    let content = Column::with_children(vec![
        Row::with_children(title)
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        text(format!("{} · {}", candidate.id, candidate.source))
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        text(format!(
            "匹配条件：{}",
            match_groups(&candidate.manifest.match_any)
        ))
        .size(11)
        .color(ui::TEXT_SECONDARY)
        .wrapping(Wrapping::WordOrGlyph)
        .into(),
    ])
    .spacing(4)
    .width(Length::Fill);
    button(content)
        .on_press_maybe(enabled.then_some(Message::SelectPluginCandidate(selection)))
        .style(if selected {
            ui::toolbar_toggle_active_style
        } else {
            ui::secondary_toolbar_button_style
        })
        .padding(10)
        .width(Length::Fill)
        .into()
}

fn selection_button(
    name: &str,
    id: &str,
    version: PluginVersion,
    conditions: &str,
    selection: PluginSelection,
    selected: bool,
    enabled: bool,
) -> Element<'static, Message> {
    let content = Column::with_children(vec![
        Row::with_children(vec![
            text(name.to_owned())
                .size(13)
                .font(ui::semibold_font())
                .color(ui::TEXT)
                .wrapping(Wrapping::WordOrGlyph)
                .into(),
            ui::badge(
                format!("v{version}"),
                ui::SURFACE_SUBTLE,
                ui::TEXT_SECONDARY,
            ),
            if selected {
                ui::badge("已手选", ui::SELECTED_BG, ui::PRIMARY)
            } else {
                ui::badge("手选", ui::SURFACE_SUBTLE, ui::TEXT_SECONDARY)
            },
        ])
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        text(format!("{id} · {conditions}"))
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ])
    .spacing(4)
    .width(Length::Fill);
    button(content)
        .on_press_maybe(enabled.then_some(Message::SelectPluginCandidate(selection)))
        .style(if selected {
            ui::toolbar_toggle_active_style
        } else {
            ui::secondary_toolbar_button_style
        })
        .padding(10)
        .width(Length::Fill)
        .into()
}

fn run_report_section(state: &PluginUiState) -> Element<'static, Message> {
    let Some(report) = state.last_run.as_ref() else {
        return space::horizontal().into();
    };
    let (title, color, icon, details): (String, Color, Icon, Vec<Element<'static, Message>>) =
        match report {
            PluginRunReport::Success {
                plugin_id,
                plugin_name,
                plugin_version,
                input_source,
                stats,
                total_diagnostics,
                warning_count,
                ..
            } => {
                let mut details: Vec<Element<'static, Message>> = vec![
                    text(format!(
                        "{} · v{} · 输入：{}",
                        plugin_name, plugin_version, input_source
                    ))
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
                    text(format!(
                        "插件 {plugin_id} · 运行 {} ms · 宿主调用 {} · 诊断 {total_diagnostics} 条",
                        stats.elapsed_ms, stats.calls
                    ))
                    .size(11)
                    .color(ui::TEXT_MUTED)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
                    info_note(
                        "结果已通过标准信息包严格校验、语义布局与场景构建。".to_owned(),
                        false,
                    ),
                ];
                if *warning_count > 0 {
                    details.push(info_note(
                        format!("保留 {warning_count} 条警告诊断，可在本插件中心查看。"),
                        false,
                    ));
                }
                (
                    format!("解析成功 · {} v{}", plugin_name, plugin_version),
                    ui::NORMAL,
                    Icon::Check,
                    details,
                )
            }
            PluginRunReport::Failed {
                cancelled,
                code,
                message,
                plugin_name,
                plugin_version,
                input_source,
                ..
            } => {
                let title = if *cancelled {
                    "已取消解析".to_owned()
                } else {
                    format!("解析失败 · {code}")
                };
                let color = if *cancelled {
                    ui::TEXT_SECONDARY
                } else {
                    ui::DANGER
                };
                let icon = if *cancelled {
                    Icon::X
                } else {
                    Icon::CircleAlert
                };
                (
                    title,
                    color,
                    icon,
                    vec![
                        text(format!(
                            "{} · v{} · 输入：{}",
                            plugin_name, plugin_version, input_source
                        ))
                        .size(12)
                        .color(ui::TEXT_SECONDARY)
                        .wrapping(Wrapping::WordOrGlyph)
                        .into(),
                        info_note(message.clone(), !*cancelled),
                        info_note("当前网络保持不变。".to_owned(), false),
                    ],
                )
            }
        };
    let diagnostics = match report {
        PluginRunReport::Success {
            diagnostics,
            total_diagnostics,
            ..
        }
        | PluginRunReport::Failed {
            diagnostics,
            total_diagnostics,
            ..
        } => diagnostic_block(diagnostics, *total_diagnostics),
    };
    let mut children = vec![row![
        container(ui::icon(icon, 18.0, color))
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0))
            .center_x(Length::Fixed(34.0))
            .center_y(Length::Fixed(34.0))
            .style(move |_| container::Style {
                background: Some(
                    if color == ui::DANGER {
                        Color::from_rgb8(253, 237, 239)
                    } else if color == ui::NORMAL {
                        Color::from_rgb8(232, 247, 239)
                    } else {
                        ui::SURFACE_SUBTLE
                    }
                    .into()
                ),
                border: iced::Border {
                    color,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            }),
        text(title)
            .size(14)
            .font(ui::semibold_font())
            .color(color)
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()];
    children.extend(details);
    if let Some(diagnostics) = diagnostics {
        children.push(diagnostics);
    }
    container(
        Column::with_children(children)
            .spacing(7)
            .width(Length::Fill),
    )
    .padding(14)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn diagnostic_block(
    diagnostics: &[PluginIssue],
    total: usize,
) -> Option<Element<'static, Message>> {
    if total == 0 {
        return None;
    }
    let mut children: Vec<Element<'static, Message>> = vec![ui::hairline()];
    children.push(
        text(format!("诊断（共 {total} 条）"))
            .size(12)
            .font(ui::medium_font())
            .color(ui::TEXT_SECONDARY)
            .into(),
    );
    for issue in diagnostics.iter().take(MAX_VISIBLE_DIAGNOSTICS) {
        let mut meta = format!("{} · {}", issue.severity.label(), issue.code);
        if let Some(location) = issue.location.as_ref() {
            meta.push_str(&format!(" · {location}"));
        }
        children.push(
            container(
                Column::with_children(vec![
                    text(meta)
                        .size(11)
                        .font(ui::mono_font())
                        .color(issue.severity.color())
                        .wrapping(Wrapping::WordOrGlyph)
                        .into(),
                    text(issue.message.clone())
                        .size(12)
                        .color(ui::TEXT)
                        .wrapping(Wrapping::WordOrGlyph)
                        .into(),
                ])
                .spacing(2)
                .width(Length::Fill),
            )
            .padding([7, 9])
            .width(Length::Fill)
            .style(|_| ui::card_style())
            .into(),
        );
    }
    if total > diagnostics.len().min(MAX_VISIBLE_DIAGNOSTICS) {
        children.push(info_note(
            format!(
                "仅显示前 {} 条，共 {total} 条诊断。",
                diagnostics.len().min(MAX_VISIBLE_DIAGNOSTICS)
            ),
            false,
        ));
    }
    Some(Column::with_children(children).spacing(6).into())
}

fn plugin_manager_section(state: &PluginUiState, width: f32) -> Element<'static, Message> {
    let compact = width < 620.0;
    let locked = state.run_in_progress() || state.input_loading || state.registry_busy();
    let root_label = state
        .registry_root
        .as_ref()
        .map(|root| format!("登记目录：{}", root.display()));
    let mut children: Vec<Element<'static, Message>> = vec![row![
        section_header(Icon::Workflow, "插件管理", root_label),
        button(
            row![
                ui::icon(Icon::RefreshCw, 13.0, ui::TEXT_SECONDARY),
                text("刷新").size(12).color(ui::TEXT),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!locked).then_some(Message::RefreshPlugins))
        .style(ui::secondary_toolbar_button_style)
        .padding([6, 9]),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()];
    if let Some(operation) = state.registry_operation.as_ref() {
        children.push(info_note(format!("正在后台{}…", operation.label), false));
    }
    children.push(action_grid(
        vec![
            secondary_action_button(
                Icon::FileText,
                "安装 .etplugin",
                Message::PickPluginBundle,
                !locked,
            ),
            secondary_action_button(
                Icon::Workflow,
                "安装随包示例插件",
                Message::InstallBundledPlugin,
                !locked,
            ),
        ],
        if compact { 1 } else { 2 },
    ));
    if state.sample_assets.plugin_missing() {
        children.push(info_note(
            format!(
                "未找到随包示例插件。请设置 {SAMPLE_ASSETS_ENV} 指向 samples 目录，或从本地安装 .etplugin。"
            ),
            false,
        ));
    }
    if let Some(error) = state.registry_error.as_ref() {
        children.push(info_note(error.clone(), true));
    }
    if state.plugins.is_empty() {
        children.push(
            container(
                Column::with_children(vec![
                    ui::icon(Icon::Database, 22.0, ui::TEXT_MUTED).into(),
                    text("尚未安装解析插件")
                        .size(13)
                        .font(ui::medium_font())
                        .color(ui::TEXT)
                        .into(),
                    text(
                        "安装本地 .etplugin，或显式点击“安装随包示例插件”。安装不会自动运行插件。",
                    )
                    .size(12)
                    .color(ui::TEXT_SECONDARY)
                    .wrapping(Wrapping::WordOrGlyph)
                    .into(),
                ])
                .spacing(6)
                .align_x(Alignment::Center),
            )
            .padding(16)
            .width(Length::Fill)
            .style(|_| ui::card_style())
            .into(),
        );
    } else {
        let groups = group_plugins(&state.plugins);
        for (id, versions) in groups {
            children.push(plugin_group(&id, &versions, locked));
        }
    }
    container(
        Column::with_children(children)
            .spacing(10)
            .width(Length::Fill),
    )
    .padding(14)
    .width(Length::Fill)
    .style(|_| ui::soft_group_style())
    .into()
}

fn group_plugins(plugins: &[InstalledPlugin]) -> BTreeMap<String, Vec<InstalledPlugin>> {
    let mut groups: BTreeMap<String, Vec<InstalledPlugin>> = BTreeMap::new();
    for plugin in plugins {
        groups
            .entry(plugin.id().to_owned())
            .or_default()
            .push(plugin.clone());
    }
    groups
}

fn plugin_group(id: &str, versions: &[InstalledPlugin], locked: bool) -> Element<'static, Message> {
    let any_enabled = versions.iter().any(|plugin| plugin.enabled);
    let active_version = versions
        .iter()
        .find(|plugin| plugin.active)
        .map(InstalledPlugin::version);
    let can_rollback = active_version
        .is_some_and(|active| versions.iter().any(|plugin| plugin.version() < active));
    let display_name = active_version
        .and_then(|active| {
            versions
                .iter()
                .find(|plugin| plugin.version() == active)
                .map(|plugin| plugin.manifest.name.clone())
        })
        .or_else(|| versions.first().map(|plugin| plugin.manifest.name.clone()))
        .unwrap_or_else(|| id.to_owned());
    let mut actions: Vec<Element<'static, Message>> = vec![secondary_action_button(
        if any_enabled { Icon::X } else { Icon::Check },
        if any_enabled {
            "禁用插件"
        } else {
            "启用插件"
        },
        Message::PluginSetEnabled {
            id: id.to_owned(),
            enabled: !any_enabled,
        },
        !locked,
    )];
    if can_rollback {
        actions.push(secondary_action_button(
            Icon::ArrowUp,
            "回退到上一版本",
            Message::PluginRollback { id: id.to_owned() },
            !locked,
        ));
    }
    let title_column: Element<'static, Message> = Column::with_children(vec![
        text(display_name)
            .size(14)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        text(format!("插件 ID：{id}"))
            .size(11)
            .font(ui::mono_font())
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ])
    .spacing(2)
    .width(Length::Fill)
    .into();
    let mut children: Vec<Element<'static, Message>> = vec![row![
        title_column,
        ui::badge(
            if any_enabled {
                "已启用"
            } else {
                "已禁用"
            },
            if any_enabled {
                ui::SELECTED_BG
            } else {
                ui::SURFACE_SUBTLE
            },
            if any_enabled {
                ui::PRIMARY
            } else {
                ui::TEXT_SECONDARY
            },
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Start)
    .into()];
    let action_columns = if actions.len() > 1 { 2 } else { 1 };
    children.push(action_grid(actions, action_columns));
    for plugin in versions {
        children.push(installed_plugin_row(plugin, locked));
    }
    container(
        Column::with_children(children)
            .spacing(8)
            .width(Length::Fill),
    )
    .padding(12)
    .width(Length::Fill)
    .style(|_| ui::card_style())
    .into()
}

fn installed_plugin_row(plugin: &InstalledPlugin, locked: bool) -> Element<'static, Message> {
    let mut title: Vec<Element<'static, Message>> = vec![
        text(format!("v{}", plugin.version()))
            .size(13)
            .font(ui::semibold_font())
            .color(ui::TEXT)
            .into(),
        if plugin.active {
            ui::badge("已激活", ui::SELECTED_BG, ui::PRIMARY)
        } else {
            ui::badge("已安装", ui::SURFACE_SUBTLE, ui::TEXT_SECONDARY)
        },
        if plugin.enabled {
            ui::badge("已启用", ui::SELECTED_BG, ui::PRIMARY)
        } else {
            ui::badge("已禁用", ui::SURFACE_SUBTLE, ui::TEXT_SECONDARY)
        },
    ];
    if !plugin.active {
        title.push(
            button(text("设为激活").size(12).color(ui::PRIMARY))
                .on_press_maybe((!locked).then_some(Message::PluginActivate {
                    id: plugin.id().to_owned(),
                    version: plugin.version(),
                }))
                .style(ui::ghost_button_style)
                .padding([3, 7])
                .into(),
        );
    }
    let digest = plugin
        .sha256
        .get(..12)
        .unwrap_or(plugin.sha256.as_str())
        .to_owned();
    Column::with_children(vec![
        Row::with_children(title)
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        text(format!("来源：{}", plugin.source))
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
        text(format!("摘要：{digest}"))
            .size(11)
            .font(ui::mono_font())
            .color(ui::TEXT_MUTED)
            .into(),
        text(format!("匹配条件：{}", match_conditions(plugin)))
            .size(11)
            .color(ui::TEXT_SECONDARY)
            .wrapping(Wrapping::WordOrGlyph)
            .into(),
    ])
    .spacing(4)
    .width(Length::Fill)
    .into()
}

fn match_conditions(plugin: &InstalledPlugin) -> String {
    match_groups(&plugin.manifest.match_any)
}

fn match_groups(groups: &[Vec<String>]) -> String {
    groups
        .iter()
        .map(|group| group.join(" + "))
        .collect::<Vec<_>>()
        .join("  |  ")
}

fn action_grid(
    actions: Vec<Element<'static, Message>>,
    columns: usize,
) -> Element<'static, Message> {
    let columns = columns.max(1);
    let mut rows = Vec::new();
    let mut actions = actions.into_iter();
    loop {
        let mut cells = Vec::with_capacity(columns);
        for _ in 0..columns {
            if let Some(action) = actions.next() {
                cells.push(action);
            }
        }
        if cells.is_empty() {
            break;
        }
        while cells.len() < columns {
            cells.push(space::horizontal().width(Length::Fill).into());
        }
        rows.push(
            Row::with_children(cells)
                .spacing(8)
                .width(Length::Fill)
                .into(),
        );
    }
    Column::with_children(rows)
        .spacing(8)
        .width(Length::Fill)
        .into()
}

fn secondary_action_button(
    icon: Icon,
    label: &'static str,
    message: Message,
    enabled: bool,
) -> Element<'static, Message> {
    button(
        row![
            ui::icon(icon, 13.0, ui::PRIMARY),
            text(label)
                .size(12)
                .font(ui::medium_font())
                .color(ui::TEXT)
                .wrapping(Wrapping::WordOrGlyph),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press_maybe(enabled.then_some(message))
    .style(ui::secondary_toolbar_button_style)
    .padding([8, 10])
    .width(Length::Fill)
    .height(Length::Fixed(38.0))
    .into()
}

fn info_note(message: String, danger: bool) -> Element<'static, Message> {
    container(
        row![
            ui::icon(
                if danger {
                    Icon::CircleAlert
                } else {
                    Icon::CircleDot
                },
                13.0,
                if danger {
                    ui::DANGER
                } else {
                    ui::TEXT_SECONDARY
                },
            ),
            text(message)
                .size(11)
                .color(if danger {
                    ui::DANGER
                } else {
                    ui::TEXT_SECONDARY
                })
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Start),
    )
    .padding([7, 9])
    .width(Length::Fill)
    .style(move |_| ui::soft_note_style(danger))
    .into()
}

fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let value = bytes as f64;
    if value >= GIB {
        format!("{:.2} GiB", value / GIB)
    } else if value >= MIB {
        format!("{:.2} MiB", value / MIB)
    } else if value >= KIB {
        format!("{:.1} KiB", value / KIB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        execute_registry_command, initial_candidate_selection, manual_override_plugins,
        resolve_sample_assets_in_roots, route_dropped_path, sample_asset_roots, DropRoute,
        PluginRegistryCompletion, PluginSelection, PluginUiState, RegistryCommand, SampleAssets,
        SampleInputKind,
    };
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use topo_plugin::{
        package_bundle, verify_bundle_file, Candidate, InstalledPlugin, PluginVersion,
    };

    static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let sequence = TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "easytopo-desktop-{label}-{}-{sequence}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_plugin_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("samples/plugins/campus-dual-table.etplugin")
    }

    fn write_versions(directory: &Path) -> (PathBuf, PathBuf) {
        let bundle = verify_bundle_file(&sample_plugin_path()).unwrap();
        let mut manifest = bundle.manifest.clone();
        manifest.version = PluginVersion::new(1, 2, 0);
        let v1 = package_bundle(&serde_json::to_vec(&manifest).unwrap(), &bundle.wasm).unwrap();
        manifest.version = PluginVersion::new(1, 3, 0);
        let v2 = package_bundle(&serde_json::to_vec(&manifest).unwrap(), &bundle.wasm).unwrap();
        let first = directory.join("campus-v1.2.0.etplugin");
        let second = directory.join("campus-v1.3.0.etplugin");
        fs::write(&first, v1.bytes).unwrap();
        fs::write(&second, v2.bytes).unwrap();
        (first, second)
    }

    #[test]
    fn candidate_selection_preselects_only_single_candidate() {
        let manifest = verify_bundle_file(&sample_plugin_path()).unwrap().manifest;
        let candidate = Candidate {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version,
            sha256: "a".repeat(64),
            source: "sample.etplugin".to_owned(),
            manifest,
        };
        let selected = initial_candidate_selection(std::slice::from_ref(&candidate)).unwrap();
        assert_eq!(selected.id, candidate.id);
        assert_eq!(selected.version, candidate.version);
        assert!(initial_candidate_selection(&[]).is_none());
        assert!(initial_candidate_selection(&[candidate.clone(), candidate]).is_none());
    }

    #[test]
    fn dropped_paths_route_standard_plugin_and_collection_inputs() {
        let temp = TempDir::new("drop");
        let directory = temp.path().join("input-dir");
        fs::create_dir_all(&directory).unwrap();
        assert_eq!(
            route_dropped_path(PathBuf::from("network.topo.json")),
            DropRoute::Standard(PathBuf::from("network.topo.json"))
        );
        assert_eq!(
            route_dropped_path(PathBuf::from("network.JSON")),
            DropRoute::Standard(PathBuf::from("network.JSON"))
        );
        assert_eq!(
            route_dropped_path(PathBuf::from("campus.etplugin")),
            DropRoute::PluginBundle(PathBuf::from("campus.etplugin"))
        );
        assert_eq!(
            route_dropped_path(PathBuf::from("inventory.csv")),
            DropRoute::Collection(PathBuf::from("inventory.csv"))
        );
        assert_eq!(
            route_dropped_path(PathBuf::from("campus.dump")),
            DropRoute::Collection(PathBuf::from("campus.dump"))
        );
        assert_eq!(
            route_dropped_path(PathBuf::from("input.zip")),
            DropRoute::Collection(PathBuf::from("input.zip"))
        );
        assert_eq!(
            route_dropped_path(directory.clone()),
            DropRoute::Collection(directory)
        );
        assert_eq!(
            route_dropped_path(PathBuf::from("payload.exe")),
            DropRoute::Unrecognized(PathBuf::from("payload.exe"))
        );
    }

    #[test]
    fn sample_assets_resolve_plugin_and_both_inputs() {
        let temp = TempDir::new("assets");
        let plugin = temp.path().join("plugins/campus-dual-table.etplugin");
        let dual = temp
            .path()
            .join("plugin-inputs/campus-dual-table/dual-table");
        let dump = temp
            .path()
            .join("plugin-inputs/campus-dual-table/merged/campus.dump");
        fs::create_dir_all(plugin.parent().unwrap()).unwrap();
        fs::create_dir_all(&dual).unwrap();
        fs::create_dir_all(dump.parent().unwrap()).unwrap();
        fs::write(&plugin, b"plugin").unwrap();
        fs::write(&dump, b"dump").unwrap();

        let assets = resolve_sample_assets_in_roots(&[temp.path().to_path_buf()]);
        assert_eq!(assets.plugin.as_deref(), Some(plugin.as_path()));
        assert_eq!(assets.dual_table.as_deref(), Some(dual.as_path()));
        assert_eq!(assets.dump.as_deref(), Some(dump.as_path()));
    }

    #[test]
    fn sample_asset_roots_cover_env_executable_resources_and_workspace() {
        let env = PathBuf::from("/env/assets");
        let exe = PathBuf::from("/Applications/EasyTopo.app/Contents/MacOS/desktop");
        let cwd = PathBuf::from("/work/project/subdir");
        let workspace = PathBuf::from("/workspace/EasyTopo/samples");
        let roots = sample_asset_roots(Some(&env), Some(&exe), Some(&cwd), &workspace);
        assert!(roots.contains(&env));
        assert!(roots.contains(&env.join("samples")));
        assert!(roots.contains(&PathBuf::from(
            "/Applications/EasyTopo.app/Contents/MacOS/samples"
        )));
        assert!(roots.contains(&PathBuf::from(
            "/Applications/EasyTopo.app/Contents/MacOS/../Resources/samples"
        )));
        assert!(roots.contains(&PathBuf::from("/work/samples")));
        assert!(roots.contains(&workspace));
    }

    #[test]
    fn registry_install_disable_version_switch_and_rollback_use_temp_directory() {
        let temp = TempDir::new("registry");
        let registry_root = temp.path().join("registry");
        let (v1, v2) = write_versions(temp.path());
        let mut state = PluginUiState::default();
        state.set_registry_root_for_test(registry_root.clone());
        state.open_for_action();

        state.run_registry_command_for_test(RegistryCommand::Install(v1));
        assert_eq!(state.plugins().len(), 1);
        assert_eq!(state.plugins()[0].version(), PluginVersion::new(1, 2, 0));
        assert!(state.plugins()[0].enabled);
        assert!(state.plugins()[0].active);

        state.run_registry_command_for_test(RegistryCommand::Install(v2));
        assert_eq!(state.plugins().len(), 2);
        assert!(state
            .plugins()
            .iter()
            .any(|plugin| plugin.version() == PluginVersion::new(1, 3, 0) && plugin.active));

        state.run_registry_command_for_test(RegistryCommand::Rollback {
            id: "com.example.campus".to_owned(),
        });
        assert!(state
            .plugins()
            .iter()
            .any(|plugin| plugin.version() == PluginVersion::new(1, 2, 0) && plugin.active));

        state.run_registry_command_for_test(RegistryCommand::Activate {
            id: "com.example.campus".to_owned(),
            version: PluginVersion::new(1, 3, 0),
        });
        assert!(state
            .plugins()
            .iter()
            .any(|plugin| plugin.version() == PluginVersion::new(1, 3, 0) && plugin.active));

        state.run_registry_command_for_test(RegistryCommand::SetEnabled {
            id: "com.example.campus".to_owned(),
            enabled: false,
        });
        assert!(state.plugins().iter().all(|plugin| !plugin.enabled));
        assert!(state.feedback_text().is_some());
    }

    #[test]
    fn registry_operations_are_single_flight_and_ignore_stale_completion() {
        let temp = TempDir::new("registry-single-flight");
        let registry_root = temp.path().join("registry");
        let mut state = PluginUiState::default();
        state.set_registry_root_for_test(registry_root.clone());
        state.open_for_action();

        let _ = state.refresh_registry(false);
        let request_id = state
            .registry_operation
            .as_ref()
            .expect("refresh should start")
            .request_id;
        assert!(state.registry_busy());

        let _ = state.install_bundle_path(&sample_plugin_path());
        assert_eq!(
            state
                .registry_operation
                .as_ref()
                .expect("refresh should remain active")
                .request_id,
            request_id
        );
        assert!(state
            .feedback_text()
            .is_some_and(|text| text.contains("后台更新")));

        let stale = PluginRegistryCompletion::failure("过期结果".to_owned(), false);
        assert!(!state.handle_registry_finished(request_id.wrapping_sub(1), stale));
        assert!(state.registry_busy());

        let completion =
            execute_registry_command(Some(registry_root.as_path()), RegistryCommand::Refresh);
        assert!(state.handle_registry_finished(request_id, completion));
        assert!(!state.registry_busy());
    }

    #[test]
    fn input_normalization_rejects_concurrent_requests_and_stale_results() {
        let mut state = PluginUiState::default();
        state.open_for_action();

        let task = state.begin_input(PathBuf::from("first-input"), "first-input".to_owned());
        assert!(task.is_some());
        let generation = state.input_generation;

        let second = state.begin_input(PathBuf::from("second-input"), "second-input".to_owned());
        assert!(second.is_none());
        assert_eq!(state.input_generation, generation);
        assert!(state
            .feedback_text()
            .is_some_and(|text| text.contains("正在规范化")));

        state.handle_input_normalized(generation.wrapping_sub(1), Err("stale result".to_owned()));
        assert!(state.input_loading);
        assert!(state.input_error.is_none());

        state.handle_input_normalized(generation, Err("current result".to_owned()));
        assert!(!state.input_loading);
        assert_eq!(state.input_error.as_deref(), Some("current result"));
        state.handle_input_normalized(
            generation.wrapping_sub(1),
            Err("stale after current".to_owned()),
        );
        assert_eq!(state.input_error.as_deref(), Some("current result"));
    }

    #[test]
    fn input_normalization_is_rejected_during_an_active_run() {
        let mut state = PluginUiState::default();
        state.open_for_action();
        state.force_active_run_for_test(PluginSelection::new(
            "com.example.campus",
            PluginVersion::new(1, 2, 0),
        ));

        let task = state.begin_input(
            PathBuf::from("input-while-running"),
            "input-while-running".to_owned(),
        );
        assert!(task.is_none());
        assert!(!state.input_loading);
        assert!(state
            .feedback_text()
            .is_some_and(|text| text.contains("解析正在运行")));
    }

    #[test]
    fn manual_override_plugins_excludes_matching_installed_versions() {
        let manifest = verify_bundle_file(&sample_plugin_path()).unwrap().manifest;
        let candidate = Candidate {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version,
            sha256: "a".repeat(64),
            source: "matched.etplugin".to_owned(),
            manifest: manifest.clone(),
        };
        let matched = InstalledPlugin {
            manifest: manifest.clone(),
            enabled: true,
            active: true,
            source: "matched.etplugin".to_owned(),
            sha256: "a".repeat(64),
            module_sha256: "b".repeat(64),
        };
        let mut other_manifest = manifest;
        other_manifest.version = PluginVersion::new(1, 3, 0);
        let other = InstalledPlugin {
            manifest: other_manifest,
            enabled: true,
            active: true,
            source: "other.etplugin".to_owned(),
            sha256: "c".repeat(64),
            module_sha256: "d".repeat(64),
        };

        let installed = [matched, other.clone()];
        let alternatives = manual_override_plugins(std::slice::from_ref(&candidate), &installed);

        assert_eq!(alternatives.len(), 1);
        assert_eq!(alternatives[0].version(), other.version());
    }

    #[test]
    fn missing_sample_input_sets_explicit_feedback_without_starting_work() {
        let mut state = PluginUiState::default();
        state.open_for_action();
        let task =
            state.begin_sample_input_from_assets(SampleInputKind::Dump, &SampleAssets::default());
        assert!(task.is_none());
        assert!(!state.input_loading);
        assert!(state
            .feedback_text()
            .is_some_and(|text| text.contains("EASYTOPO_PLUGIN_ASSETS_DIR")));
    }
}
