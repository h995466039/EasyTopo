use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use iced::widget::image::Handle;
use iced::{keyboard, mouse, window, Element, Size, Subscription, Task, Theme};
use iced_tiny_skia::{renderer_timings, RendererTimings};
use serde_json::Value;
use sha2::{Digest, Sha256};
use topo_core::{Diagnostic, Layer, LayerMask, LinkIndex, NodeIndex, Point as WorldPoint};
use topo_plugin::PluginVersion;
use topo_render::{
    layout_labels, pick_at_default, Camera, DetailLevel, LabelBudget, LabelBudgetTier,
    LabelPriority, LogicalPoint, PickHit, Projection, ProjectionConfig, ProjectionStats, Scene,
    TileCache, TileCacheStats, TileContentKey, TileCoord, Viewport, WorldRect,
};

use crate::analysis::{
    link_visible_in_layers, original_positions, FocusTarget, IncidentAnalysis, IncidentDirection,
    IncidentSource, LayoutMode, NetworkSummary, ViewMode,
};
use crate::canvas::{
    CanvasEvent, CanvasModel, DragOverlay, Hover, MarqueeMode, PreviewModel, Selection,
    SelectionMarquee, TileDraw,
};
use crate::cli::{BenchCli, BenchMode, CliOptions};
use crate::icons;
use crate::pipeline::{
    compute_group_boxes, default_target_group_id, default_target_node_id,
    group_descendant_node_indices, load_builtin, load_pipeline, load_pipeline_cancellable,
    save_layout_copy, BuiltinNetwork, GroupBox, LoadFailure, LoadedScene,
};
use crate::replay::{
    anchor_zoom_center, clamp_zoom, detail_level_label, gesture_simplification_label,
    is_standard_protocol, p95_ms, preview_transform, render_timing_delta, sample_time_ms,
    samples_expected, simplification_label, target_zoom_for_s, track_displacement, track_sample,
    BenchRecord, InputFrameTracker, ProbeRecord, StartupPhasesMs, StartupProjectionRecord,
    StartupRecord, TrackKind, TrackRecord, WindowRecord, CLEAR_TIMEOUT_MS, INPUT_TIMEOUT_MS,
    PRESENTATION_PROXY,
};
use crate::samples::{SampleCategory, SampleId, SampleScale};
use crate::ui;
use crate::worker::{TileJob, TilePool, MAX_INFLIGHT_TILES};

mod arrange;
mod drill;
mod filters;
mod history;
mod plugin_ui;
mod search_shortcuts;
mod selection;
mod workbench;

const TOP_BAR_HEIGHT: f32 = 52.0;
const BOTTOM_BAR_HEIGHT: f32 = 28.0;
const LEFT_PANEL_WIDTH: f32 = 232.0;
const RIGHT_PANEL_WIDTH: f32 = 304.0;
static BENCH_EXIT_ERROR: AtomicBool = AtomicBool::new(false);

pub fn run() -> iced::Result {
    BENCH_EXIT_ERROR.store(false, Ordering::Release);
    let options = match crate::cli::parse(std::env::args_os().skip(1)) {
        Ok(options) => options,
        Err(crate::cli::CliError::Help) => {
            println!("{}", crate::cli::help_text());
            return Ok(());
        }
        Err(error) => {
            eprintln!("desktop: {error}");
            std::process::exit(2);
        }
    };

    let initial_options = options.clone();
    let benchmark = options.bench.is_some();
    let size = initial_window_size(benchmark);
    let min_size = if benchmark {
        Some(Size::new(1440.0, 900.0))
    } else {
        Some(Size::new(720.0, 480.0))
    };
    let result = iced::application(move || boot(initial_options.clone()), update, view)
        .title(window_title)
        .theme(|_: &AppState| Theme::Light)
        .window(window::Settings {
            size,
            min_size,
            decorations: !benchmark,
            ..window::Settings::default()
        })
        .subscription(subscription)
        .font(icons::ICON_FONT_BYTES)
        .default_font(ui::ui_font())
        .run();
    result?;
    if BENCH_EXIT_ERROR.load(Ordering::Acquire) {
        std::process::exit(1);
    }
    Ok(())
}

fn initial_window_size(benchmark: bool) -> Size {
    if benchmark {
        Size::new(1440.0, 900.0)
    } else {
        #[cfg(target_os = "macos")]
        {
            Size::new(1440.0, 974.0)
        }
        #[cfg(not(target_os = "macos"))]
        {
            Size::new(1440.0, 900.0)
        }
    }
}

fn boot(options: CliOptions) -> (AppState, Task<Message>) {
    let boot_instant = Instant::now();
    let boot_unix_ms = unix_ms();
    let drawn_revision = Arc::new(AtomicU64::new(0));
    let drawn_ready_revision = Arc::new(AtomicU64::new(0));
    let drawn_projection_generation = Arc::new(AtomicU64::new(0));
    let model = Arc::new(CanvasModel::empty(
        Arc::clone(&drawn_revision),
        Arc::clone(&drawn_ready_revision),
        Arc::clone(&drawn_projection_generation),
    ));

    let mut state = AppState {
        options: options.clone(),
        window_id: None,
        content_logical_size: initial_window_size(options.bench.is_some()),
        canvas_logical_size: None,
        dpi_scale: 1.0,
        package: None,
        initial_positions: Vec::new(),
        scene: None,
        camera: None,
        layers: ViewMode::Comprehensive.layer_mask(),
        link_plane: None,
        view_mode: ViewMode::Comprehensive,
        layout_mode: LayoutMode::Auto,
        summary: None,
        hierarchical_positions: None,
        circular_positions: None,
        original_positions: None,
        solution_positions: None,
        left_panel_open: true,
        right_panel_open: true,
        right_tab: RightTab::Details,
        collapsed_groups: HashSet::new(),
        incident: None,
        view_generation: 1,
        projection_sequence: 0,
        projection_generation: 0,
        projection: None,
        tiles: HashMap::new(),
        handle_cache: HashMap::new(),
        tile_cache: TileCache::new(),
        tile_pool: TilePool::new(),
        visible_tile_keys: None,
        session_id: 1,
        load_request_seq: 0,
        loading: false,
        load_cancel_requested: false,
        load_error: None,
        diagnostics: Vec::new(),
        fixture_path: None,
        fixture_sha256: String::new(),
        selection: Selection::None,
        selection_sources: selection::SelectionSources::default(),
        hover: Hover::None,
        labels: None,
        groups: Arc::new(Vec::new()),
        marquee: None,
        group_list: Vec::new(),
        scene_origin: None,
        load_request: None,
        load_cancel: None,
        retry_request: None,
        layout_request_seq: 0,
        pending_layout: None,
        geometry_history: history::GeometryHistory::default(),
        saved_positions: Vec::new(),
        document_generation: 0,
        edit_version: 0,
        modified: false,
        pending_replacement: None,
        pending_plugin_result: None,
        plugin_parse_info: None,
        plugin_ui: plugin_ui::PluginUiState::default(),
        save_request_seq: 0,
        save_in_flight: None,
        notice: None,
        temporary_returns: VecDeque::new(),
        aggregate_click_tracker: drill::AggregateClickTracker::default(),
        workbench: workbench::WorkbenchState::default(),
        pointer: None,
        space_down: false,
        modifiers: keyboard::Modifiers::default(),
        pan_gesture: None,
        drag_candidate: None,
        drag: None,
        zoom_preview: None,
        last_drag_report: None,
        revision: 1,
        drawn_revision,
        drawn_ready_revision,
        drawn_projection_generation,
        model,
        bench: options
            .bench
            .clone()
            .map(|config| BenchController::new(config, boot_instant, boot_unix_ms)),
        pending_screenshot: None,
        normal_capture_done: false,
        #[cfg(test)]
        layout_force_async: false,
        smoke_deadline: options
            .smoke_exit_ms
            .map(|ms| boot_instant + Duration::from_millis(ms)),
        closing: false,
        exit_code_error: false,
    };

    let mut tasks = Vec::new();
    if let Some(bench) = state.bench.as_ref() {
        if let Err(error) = prepare_output_file(&bench.config.output) {
            eprintln!(
                "desktop: 无法准备基准输出 {}: {error}",
                bench.config.output.display()
            );
            state.exit_code_error = true;
            BENCH_EXIT_ERROR.store(true, Ordering::Release);
        }
    }

    if state.bench.is_some() {
        let path = options.file.clone().unwrap_or_default();
        tasks.push(state.begin_bench_load(path, true));
    } else if let Some(path) = options.file.clone() {
        tasks.push(state.begin_normal_load(path));
    }
    state.sync_model();
    (state, Task::batch(tasks))
}

#[derive(Clone)]
struct TileEntry {
    key: TileContentKey,
    handle: Handle,
}

struct VisibleTileKeys {
    scene: Weak<Scene>,
    projection: Weak<Projection>,
    session_id: u64,
    entries: Vec<(TileCoord, TileContentKey)>,
}

impl VisibleTileKeys {
    fn matches(&self, scene: &Arc<Scene>, projection: &Arc<Projection>, session_id: u64) -> bool {
        self.session_id == session_id
            && std::ptr::eq(Weak::as_ptr(&self.scene), Arc::as_ptr(scene))
            && std::ptr::eq(Weak::as_ptr(&self.projection), Arc::as_ptr(projection))
    }

    fn key_for(&self, coord: TileCoord) -> Option<&TileContentKey> {
        self.entries
            .iter()
            .find_map(|(candidate, key)| (*candidate == coord).then_some(key))
    }
}

struct PanGesture {
    button: mouse::Button,
    start_pointer: LogicalPoint,
    start_camera: Camera,
    moved: bool,
    clear_on_click: bool,
}

enum DragCandidate {
    Node {
        node_id: String,
        start_pointer: LogicalPoint,
        start_position: WorldPoint,
    },
    Nodes {
        node_id: String,
        start_pointer: LogicalPoint,
        start_positions: Vec<(NodeIndex, WorldPoint)>,
        collapse_to_single: bool,
    },
    Group {
        group_id: String,
        start_pointer: LogicalPoint,
        start_positions: Vec<(NodeIndex, WorldPoint)>,
    },
}

struct DragState {
    group_id: Option<String>,
    start_pointer: LogicalPoint,
    start_positions: Vec<(NodeIndex, WorldPoint)>,
    moving_nodes: Vec<NodeIndex>,
    moving_links: Vec<LinkIndex>,
    delta_world: WorldPoint,
}

struct ZoomPreview {
    base_camera: Camera,
    base_projection: Arc<Projection>,
    current_camera: Camera,
    deadline: Instant,
    auto_commit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SaveIdentity {
    document_generation: u64,
    request_id: u64,
}

struct UiError {
    code: String,
    path: Option<String>,
    message: String,
    source_path: Option<String>,
}

struct ScreenshotTarget {
    png_path: PathBuf,
    summary_path: PathBuf,
    bench_round: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightTab {
    Details,
    Relations,
    Incident,
}

struct IncidentState {
    source: IncidentSource,
    radius: u8,
    direction: IncidentDirection,
    analysis: Arc<IncidentAnalysis>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneOrigin {
    Builtin(BuiltinNetwork),
    File,
    Plugin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LoadRequest {
    Builtin(BuiltinNetwork),
    File(PathBuf),
}

impl LoadRequest {
    fn origin(&self) -> SceneOrigin {
        match self {
            Self::Builtin(entry) => SceneOrigin::Builtin(*entry),
            Self::File(_) => SceneOrigin::File,
        }
    }

    fn display_path(&self) -> String {
        match self {
            Self::Builtin(entry) => builtin_display_name(*entry).to_owned(),
            Self::File(path) => path.display().to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PendingDestination {
    File(PathBuf),
    Builtin(BuiltinNetwork),
    Plugin,
    Close,
}

pub(super) fn builtin_display_name(entry: BuiltinNetwork) -> &'static str {
    if entry == BuiltinNetwork::Campus {
        "北区园区网"
    } else if entry == BuiltinNetwork::Sample {
        "3 台小样本"
    } else {
        entry.name()
    }
}

#[derive(Clone)]
pub(super) struct PendingReplacement {
    pub(super) destination: PendingDestination,
    pub(super) error: Option<String>,
}

#[derive(Clone, Debug)]
struct WorkbenchNotice {
    text: String,
    tone: NoticeTone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoticeTone {
    Neutral,
    Success,
    Danger,
}

#[cfg(test)]
fn search_focused_message(
    key: &keyboard::Key,
    physical_key: keyboard::key::Physical,
    modifiers: keyboard::Modifiers,
) -> Option<Message> {
    search_shortcuts::search_shortcut_message(key, physical_key, modifiers)
}

#[derive(Clone)]
struct RevealReturn {
    kind: TemporaryReturnKind,
    right_tab: RightTab,
    view_mode: ViewMode,
    layers: LayerMask,
    link_plane: Option<String>,
    selection: Selection,
    selection_sources: selection::SelectionSources,
    camera: Option<Camera>,
    collapsed_groups: HashSet<String>,
    group_tree_page: usize,
    group_tree_scroll_y: f32,
    pages: workbench::PageSnapshot,
    navigation_category: NavigationCategory,
    left_panel_open: bool,
    right_panel_open: bool,
    drawer: Option<DrawerSide>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TemporaryReturnKind {
    AggregateDrill,
    IncidentHop,
    Locate,
    Navigation,
}

#[cfg(test)]
const REPRESENTATIVE_GEOMETRY_RETURN_KINDS: [TemporaryReturnKind; 2] = [
    TemporaryReturnKind::AggregateDrill,
    TemporaryReturnKind::IncidentHop,
];

#[cfg(test)]
fn seed_representative_geometry_returns(state: &mut AppState) {
    for kind in REPRESENTATIVE_GEOMETRY_RETURN_KINDS {
        let previous = state.capture_reveal_return(kind);
        state.push_temporary_return(previous);
    }
}

#[cfg(test)]
fn assert_representative_geometry_returns(state: &AppState) {
    let kinds = state
        .temporary_returns
        .iter()
        .map(|previous| previous.kind)
        .collect::<Vec<_>>();
    assert_eq!(kinds, REPRESENTATIVE_GEOMETRY_RETURN_KINDS);
}

pub(super) const MAX_TEMPORARY_RETURNS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelPage {
    GroupTree,
    Anomalies,
    DatacomIssues,
    NodePorts,
    NodeRedundancy,
    NodeRedundancyPartners,
    NodeMultiMembers,
    GroupMembers,
    AggregateMembers,
    LinkSupports,
    LinkCarriers,
    PortLinks,
    RelationDirect,
    RelationUpstream,
    RelationDownstream,
    RelationSupports,
    RelationCarriers,
    RelationMembers,
    RelationParallelGroups,
    RelationParallel,
    IncidentQuick,
    IncidentBoundary,
    IncidentBusiness,
    IncidentReachable,
    IncidentLinks,
    IncidentSupport,
    IncidentSupportNodes,
    IncidentSupportGroups,
    IncidentUpstream,
    IncidentDownstream,
    IncidentBypass,
    IncidentGroups,
    NavigationLevels,
    NavigationRoles,
    NavigationDevices,
    NavigationRedundancy,
    NavigationDomains,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NavigationCategory {
    #[default]
    Levels,
    Roles,
    Devices,
    Redundancy,
    Domains,
}

impl NavigationCategory {
    pub const ALL: [Self; 5] = [
        Self::Levels,
        Self::Roles,
        Self::Devices,
        Self::Redundancy,
        Self::Domains,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Levels => "层级",
            Self::Roles => "角色",
            Self::Devices => "设备",
            Self::Redundancy => "双机",
            Self::Domains => "网络域",
        }
    }

    pub const fn page(self) -> PanelPage {
        match self {
            Self::Levels => PanelPage::NavigationLevels,
            Self::Roles => PanelPage::NavigationRoles,
            Self::Devices => PanelPage::NavigationDevices,
            Self::Redundancy => PanelPage::NavigationRedundancy,
            Self::Domains => PanelPage::NavigationDomains,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignmentAction {
    Left,
    Top,
    DistributeHorizontally,
    DistributeVertically,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrawerSide {
    Left,
    Right,
}

struct AppState {
    options: CliOptions,
    window_id: Option<window::Id>,
    content_logical_size: Size,
    canvas_logical_size: Option<Size>,
    dpi_scale: f64,
    package: Option<Arc<topo_core::ValidatedPackage>>,
    initial_positions: Vec<WorldPoint>,
    scene: Option<Arc<Scene>>,
    camera: Option<Camera>,
    layers: LayerMask,
    link_plane: Option<String>,
    view_mode: ViewMode,
    layout_mode: LayoutMode,
    summary: Option<NetworkSummary>,
    hierarchical_positions: Option<Vec<WorldPoint>>,
    circular_positions: Option<Vec<WorldPoint>>,
    original_positions: Option<Vec<WorldPoint>>,
    solution_positions: Option<Vec<WorldPoint>>,
    left_panel_open: bool,
    right_panel_open: bool,
    right_tab: RightTab,
    collapsed_groups: HashSet<String>,
    incident: Option<IncidentState>,
    view_generation: u64,
    projection_sequence: u64,
    projection_generation: u64,
    projection: Option<Arc<Projection>>,
    tiles: HashMap<TileCoord, TileEntry>,
    handle_cache: HashMap<TileContentKey, Handle>,
    tile_cache: TileCache,
    tile_pool: TilePool,
    visible_tile_keys: Option<VisibleTileKeys>,
    session_id: u64,
    load_request_seq: u64,
    loading: bool,
    load_cancel_requested: bool,
    load_error: Option<UiError>,
    diagnostics: Vec<Diagnostic>,
    fixture_path: Option<PathBuf>,
    fixture_sha256: String,
    selection: Selection,
    selection_sources: selection::SelectionSources,
    hover: Hover,
    labels: Option<Arc<topo_render::LabelLayout>>,
    groups: Arc<Vec<GroupBox>>,
    marquee: Option<SelectionMarquee>,
    group_list: Vec<GroupBox>,
    scene_origin: Option<SceneOrigin>,
    load_request: Option<LoadRequest>,
    load_cancel: Option<Arc<AtomicBool>>,
    retry_request: Option<LoadRequest>,
    layout_request_seq: u64,
    pending_layout: Option<arrange::PendingLayout>,
    geometry_history: history::GeometryHistory,
    saved_positions: Vec<WorldPoint>,
    document_generation: u64,
    edit_version: u64,
    modified: bool,
    pending_replacement: Option<PendingReplacement>,
    pending_plugin_result: Option<plugin_ui::PluginRunSuccess>,
    plugin_parse_info: Option<plugin_ui::PluginParseInfo>,
    plugin_ui: plugin_ui::PluginUiState,
    save_request_seq: u64,
    save_in_flight: Option<SaveIdentity>,
    notice: Option<WorkbenchNotice>,
    temporary_returns: VecDeque<RevealReturn>,
    aggregate_click_tracker: drill::AggregateClickTracker,
    workbench: workbench::WorkbenchState,
    pointer: Option<LogicalPoint>,
    space_down: bool,
    modifiers: keyboard::Modifiers,
    pan_gesture: Option<PanGesture>,
    drag_candidate: Option<DragCandidate>,
    drag: Option<DragState>,
    zoom_preview: Option<ZoomPreview>,
    last_drag_report: Option<topo_render::PositionUpdateReport>,
    revision: u64,
    drawn_revision: Arc<AtomicU64>,
    drawn_ready_revision: Arc<AtomicU64>,
    drawn_projection_generation: Arc<AtomicU64>,
    model: Arc<CanvasModel>,
    bench: Option<BenchController>,
    pending_screenshot: Option<ScreenshotTarget>,
    normal_capture_done: bool,
    #[cfg(test)]
    layout_force_async: bool,
    smoke_deadline: Option<Instant>,
    closing: bool,
    exit_code_error: bool,
}

#[derive(Clone)]
struct PreparedTrack {
    kind: TrackKind,
    hit_ok: bool,
    planned_members: usize,
    initial_projection: ProjectionStats,
    base_pointer: LogicalPoint,
}

struct TrackRuntime {
    kind: TrackKind,
    start: Instant,
    renderer_timings_start: RendererTimings,
    next_k: usize,
    total_samples: usize,
    tracker: InputFrameTracker,
    pointer_logical: Vec<[f64; 2]>,
    input_s: Vec<f64>,
    input_changed: Vec<bool>,
    cache_start: TileCacheStats,
    initial_projection: ProjectionStats,
    hit_ok: bool,
    planned_members: usize,
    moved_members: usize,
    base_pointer: LogicalPoint,
    duration_ms: f64,
    dirty_tile_ratio_peak: f64,
    raster_samples_ms: Vec<f64>,
    last_input_time: Option<Instant>,
}

enum BenchPhase {
    Working,
    Load {
        request_seq: u64,
    },
    AwaitCanvas {
        request_seq: u64,
    },
    FirstTiles {
        started: Instant,
        projection_generation: u64,
        projection_stats: ProjectionStats,
    },
    FirstDraw {
        ready_at: Instant,
        ready_revision: u64,
        projection_generation: u64,
        projection_stats: ProjectionStats,
    },
    ProbeFrame {
        click_at: Instant,
        target_revision: u64,
    },
    Screenshot,
    PrepareTrack {
        index: usize,
        prepared: PreparedTrack,
        ready_revision: Option<u64>,
        projection_generation: u64,
    },
    RunTrack {
        index: usize,
        runner: TrackRuntime,
    },
    ClearTrack {
        index: usize,
        runner: TrackRuntime,
        clear_start: Instant,
        ready_revision: Option<u64>,
        projection_generation: u64,
    },
    WarmEmpty {
        empty_revision: u64,
    },
    Write,
    Done,
}

struct BenchController {
    config: BenchCli,
    phase: BenchPhase,
    round_index: usize,
    round_start: Instant,
    round_started_unix_ms: u64,
    startup_phases: StartupPhasesMs,
    probe: Option<ProbeRecord>,
    startup_projection: Option<StartupProjectionRecord>,
    open_command_to_first_interactive_ms: Option<f64>,
    fixture_path: String,
    fixture_sha256: String,
    diagnostics: Vec<Diagnostic>,
    tracks: Vec<TrackRecord>,
    capture: Option<Value>,
    rounds_completed: usize,
}

impl BenchController {
    fn new(config: BenchCli, round_start: Instant, round_started_unix_ms: u64) -> Self {
        let round_index = config.round_index;
        Self {
            config,
            phase: BenchPhase::Done,
            round_index,
            round_start,
            round_started_unix_ms,
            startup_phases: StartupPhasesMs::default(),
            probe: None,
            startup_projection: None,
            open_command_to_first_interactive_ms: None,
            fixture_path: String::new(),
            fixture_sha256: String::new(),
            diagnostics: Vec::new(),
            tracks: Vec::new(),
            capture: None,
            rounds_completed: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    WindowEvent(window::Id, window::Event),
    Frame(Instant),
    Tick(Instant),
    Keyboard(keyboard::Event),
    CanvasSize {
        width: f64,
        height: f64,
    },
    CanvasEvent(CanvasEvent),
    Loaded {
        request_seq: u64,
        result: Box<Result<LoadedScene, LoadFailure>>,
    },
    LayoutReady {
        request_id: u64,
        result: Box<arrange::LayoutTaskResult>,
    },
    PickedFile(Option<PathBuf>),
    Screenshot(window::Screenshot),
    OpenFile,
    OpenSample(SampleId),
    OpenSampleLibrary,
    CloseSampleLibrary,
    OpenPluginCenter,
    OpenPluginImport,
    OpenPluginInstall,
    ClosePluginCenter,
    RefreshPlugins,
    PickPluginBundle,
    InstallBundledPlugin,
    PickPluginInputFile,
    PickPluginInputDirectory,
    PickPluginInputZip,
    UseSampleDualTable,
    UseSampleDump,
    SelectPluginCandidate(plugin_ui::PluginSelection),
    StartPluginRun,
    CancelPluginRun,
    PluginSetEnabled {
        id: String,
        enabled: bool,
    },
    PluginActivate {
        id: String,
        version: PluginVersion,
    },
    PluginRollback {
        id: String,
    },
    PluginRegistryFinished {
        request_id: u64,
        completion: Box<plugin_ui::PluginRegistryCompletion>,
    },
    PluginInputNormalized {
        generation: u64,
        result: Box<Result<plugin_ui::NormalizedInputData, String>>,
    },
    PluginRunFinished {
        run_id: u64,
        result: Box<Result<plugin_ui::PluginRunSuccess, plugin_ui::PluginRunFailure>>,
    },
    SelectSampleLibraryTab(workbench::SampleLibraryFilterTab),
    SetSampleLibraryCategory(Option<SampleCategory>),
    SetSampleLibraryScale(Option<SampleScale>),
    SetSampleLibrarySolutionLabel(Option<String>),
    SetSampleLibraryTopologyLabel(Option<String>),
    ClearSampleLibraryFilters,
    OpenBuiltin(BuiltinNetwork),
    ToggleBuiltinDropdown,
    ToggleViewMenu,
    ToggleDiagnostics,
    CancelLoad,
    CancelLayout,
    DismissLoadError,
    RetryLoad,
    SaveLayout,
    SaveAndContinue,
    DiscardChangesAndContinue,
    CancelPendingReplacement,
    LayoutSaved {
        path: PathBuf,
        result: Result<(), String>,
        document_generation: u64,
        request_id: u64,
        version: u64,
        saved_positions: Vec<WorldPoint>,
        resume: bool,
    },
    FitAll,
    FitSelection,
    FitIncident,
    Zoom100,
    ZoomIn,
    ZoomOut,
    SetView(ViewMode),
    SelectLayer(Layer),
    ToggleLayer(Layer),
    SetLinkPlane(Option<String>),
    ClearFilters,
    ToggleFilterPanel,
    CloseFilterPanel,
    PlanePage(isize),
    SetLayout(LayoutMode),
    RearrangeSolution,
    AlignSelection(AlignmentAction),
    UndoGeometry,
    RedoGeometry,
    ToggleLeftPanel,
    ToggleRightPanel,
    CloseDrawer,
    ToggleLegend,
    ToggleEvidence,
    ReturnFromLocate,
    SelectRightTab(RightTab),
    ToggleGroup(String),
    SelectGroup(String),
    Locate(FocusTarget),
    LocateIncidentLink(String),
    ShowIncidentBasis,
    ShowIncidentLinkBasis(String),
    SetIncidentFromSelection,
    SetIncidentSource(FocusTarget),
    SetIncidentRadius(u8),
    SetIncidentDirection(IncidentDirection),
    ClearIncident,
    SelectNavigationCategory(NavigationCategory),
    SelectNavigationBucket(usize),
    SelectPage(PanelPage, usize),
    SearchFocus,
    SearchChanged(String),
    SearchSubmit,
    SearchMove(isize),
    SearchPage(isize),
    SearchActivate(usize),
    SearchDismiss,
    KeepPointerRegion(workbench::PointerRegionKind),
    WorkbenchPointerPressed,
    SetCanvasTool(workbench::CanvasTool),
    ToggleShortcuts,
    GroupTreeScrolled(f32),
    DismissNotice,
    CloseWindow,
}

fn subscription(state: &AppState) -> Subscription<Message> {
    let mut subscriptions = vec![
        window::events().map(|(id, event)| Message::WindowEvent(id, event)),
        keyboard::listen().map(Message::Keyboard),
    ];
    if state.bench_active()
        || (state.bench.is_none()
            && state.options.capture_dir.is_some()
            && !state.normal_capture_done)
    {
        subscriptions.push(window::frames().map(Message::Frame));
    }
    if state.needs_tick() {
        let interval = if state.bench_active() {
            Duration::from_millis(4)
        } else {
            Duration::from_millis(8)
        };
        subscriptions.push(tick_subscription(interval));
    } else if state.plugin_ui.run_in_progress() {
        subscriptions.push(tick_subscription(Duration::from_millis(100)));
    }
    Subscription::batch(subscriptions)
}

fn tick_subscription(interval: Duration) -> Subscription<Message> {
    Subscription::run_with(interval, tick_stream)
}

fn tick_stream(interval: &Duration) -> impl iced::futures::Stream<Item = Message> {
    let interval = *interval;
    iced::stream::channel(8, async move |mut output| {
        std::thread::spawn(move || loop {
            std::thread::sleep(interval);
            if let Err(error) = output.try_send(Message::Tick(Instant::now())) {
                if error.is_disconnected() {
                    break;
                }
            }
        });
    })
}

fn scroll_group_tree_to(scroll_y: f32) -> Task<Message> {
    let scroll_y = if scroll_y.is_finite() {
        scroll_y.max(0.0)
    } else {
        0.0
    };
    iced::widget::operation::scroll_to::<Message>(
        workbench::GROUP_TREE_SCROLL_ID,
        iced::widget::operation::AbsoluteOffset {
            x: None,
            y: Some(scroll_y),
        },
    )
}

fn keeps_search_focus(message: &Message) -> bool {
    matches!(
        message,
        Message::SearchFocus
            | Message::SearchChanged(_)
            | Message::SearchSubmit
            | Message::SearchMove(_)
            | Message::SearchPage(_)
            | Message::SearchActivate(_)
            | Message::SearchDismiss
            | Message::KeepPointerRegion(_)
            | Message::WorkbenchPointerPressed
            | Message::OpenFile
            | Message::OpenSample(_)
            | Message::PickedFile(_)
            | Message::SaveLayout
            | Message::Keyboard(_)
            | Message::Frame(_)
            | Message::Tick(_)
            | Message::WindowEvent(_, _)
            | Message::Loaded { .. }
            | Message::LayoutReady { .. }
            | Message::CancelLayout
            | Message::Screenshot(_)
            | Message::LayoutSaved { .. }
            | Message::CloseWindow
            | Message::SaveAndContinue
            | Message::DiscardChangesAndContinue
            | Message::CancelPendingReplacement
            | Message::PluginRegistryFinished { .. }
            | Message::PluginInputNormalized { .. }
            | Message::PluginRunFinished { .. }
    )
}

fn preserves_aggregate_click(message: &Message) -> bool {
    matches!(
        message,
        Message::Frame(_)
            | Message::Tick(_)
            | Message::CanvasEvent(_)
            | Message::CanvasSize { .. }
            | Message::WindowEvent(_, _)
            | Message::Screenshot(_)
            | Message::KeepPointerRegion(_)
    )
}

fn request_picked_file(state: &mut AppState, path: Option<PathBuf>) -> Task<Message> {
    match path {
        Some(path) => state.request_normal_load(path),
        None => Task::none(),
    }
}

fn update(state: &mut AppState, message: Message) -> Task<Message> {
    if !keeps_search_focus(&message) {
        state.workbench.dismiss_keep_query();
    }
    if state.pending_replacement.is_some()
        && !matches!(
            &message,
            Message::WindowEvent(_, _)
                | Message::Frame(_)
                | Message::Tick(_)
                | Message::Keyboard(_)
                | Message::CanvasSize { .. }
                | Message::Loaded { .. }
                | Message::Screenshot(_)
                | Message::LayoutSaved { .. }
                | Message::CloseWindow
                | Message::SaveAndContinue
                | Message::DiscardChangesAndContinue
                | Message::CancelPendingReplacement
                | Message::PluginRegistryFinished { .. }
                | Message::PluginInputNormalized { .. }
                | Message::PluginRunFinished { .. }
        )
    {
        return Task::none();
    }
    if state.pending_layout.is_some()
        && !matches!(
            &message,
            Message::LayoutReady { .. }
                | Message::CancelLayout
                | Message::WindowEvent(_, _)
                | Message::Frame(_)
                | Message::Tick(_)
                | Message::Keyboard(_)
                | Message::CanvasSize { .. }
                | Message::Screenshot(_)
                | Message::CloseWindow
                | Message::StartPluginRun
                | Message::PluginRegistryFinished { .. }
        )
    {
        return Task::none();
    }
    if !preserves_aggregate_click(&message) {
        state.cancel_aggregate_click();
    }
    match message {
        Message::WindowEvent(id, event) => state.handle_window_event(id, event),
        Message::Frame(at) => state.handle_frame(at),
        Message::Tick(now) => state.handle_tick(now),
        Message::Keyboard(event) => state.handle_keyboard(&event),
        Message::CanvasSize { width, height } => {
            state.handle_canvas_size(width, height);
            Task::none()
        }
        Message::CanvasEvent(event) => {
            state.handle_canvas_event(event);
            Task::none()
        }
        Message::Loaded {
            request_seq,
            result,
        } => state.handle_loaded(request_seq, *result),
        Message::LayoutReady { request_id, result } => {
            state.handle_layout_ready(request_id, *result);
            Task::none()
        }
        Message::PickedFile(path) => request_picked_file(state, path),
        Message::Screenshot(screenshot) => state.handle_screenshot(screenshot),
        Message::OpenFile => {
            if state.plugin_ui.run_in_progress() {
                let task = state.open_plugin_center_with_error(
                    "插件解析正在运行，请等待完成或取消后再打开其他信息包。",
                );
                state.sync_model();
                return task;
            }
            let picked = rfd::FileDialog::new()
                .add_filter("EasyTopo 信息包", &["json"])
                .pick_file();
            request_picked_file(state, picked)
        }
        Message::OpenSample(sample) => {
            state.workbench.close_sample_library();
            state.plugin_ui.close();
            state.request_sample_load(sample)
        }
        Message::OpenSampleLibrary => {
            if workbench::uses_welcome_page(state) && !state.loading && state.load_error.is_none() {
                state.plugin_ui.close();
                state.workbench.open_sample_library();
            }
            Task::none()
        }
        Message::CloseSampleLibrary => {
            state.workbench.close_sample_library();
            Task::none()
        }
        Message::SelectSampleLibraryTab(tab) => {
            state.workbench.select_sample_library_tab(tab);
            Task::none()
        }
        Message::SetSampleLibraryCategory(category) => {
            state.workbench.set_sample_library_category(category);
            Task::none()
        }
        Message::SetSampleLibraryScale(scale) => {
            state.workbench.set_sample_library_scale(scale);
            Task::none()
        }
        Message::SetSampleLibrarySolutionLabel(label) => {
            state.workbench.set_sample_library_solution_label(label);
            Task::none()
        }
        Message::SetSampleLibraryTopologyLabel(label) => {
            state.workbench.set_sample_library_topology_label(label);
            Task::none()
        }
        Message::ClearSampleLibraryFilters => {
            state.workbench.clear_sample_library_filters();
            Task::none()
        }
        Message::OpenPluginCenter => {
            let task = state.open_plugin_center();
            state.sync_model();
            task
        }
        Message::OpenPluginImport => {
            let task = state.open_plugin_center();
            state.sync_model();
            task
        }
        Message::OpenPluginInstall => {
            if !state.open_plugin_center_for_action() {
                return Task::none();
            }
            state.sync_model();
            let picked = rfd::FileDialog::new()
                .add_filter("EasyTopo 解析插件", &["etplugin"])
                .pick_file();
            let task = match picked {
                Some(path) => state.plugin_ui.install_bundle_path(&path),
                None => state.plugin_ui.refresh_registry(false),
            };
            state.sync_model();
            task
        }
        Message::ClosePluginCenter => {
            state.plugin_ui.close();
            state.sync_model();
            Task::none()
        }
        Message::RefreshPlugins => {
            let task = state.plugin_ui.refresh_registry(true);
            state.sync_model();
            task
        }
        Message::PickPluginBundle => {
            let picked = rfd::FileDialog::new()
                .add_filter("EasyTopo 解析插件", &["etplugin"])
                .pick_file();
            let task = match picked {
                Some(path) => state.plugin_ui.install_bundle_path(&path),
                None => state.plugin_ui.refresh_registry(false),
            };
            state.sync_model();
            task
        }
        Message::InstallBundledPlugin => {
            let task = state.plugin_ui.install_bundled_plugin();
            state.sync_model();
            task
        }
        Message::PickPluginInputFile => {
            let picked = rfd::FileDialog::new().pick_file();
            if let Some(path) = picked {
                let label = path.display().to_string();
                let task = state.plugin_ui.begin_input(path, label);
                state.sync_model();
                return task.unwrap_or_else(Task::none);
            }
            Task::none()
        }
        Message::PickPluginInputDirectory => {
            let picked = rfd::FileDialog::new().pick_folder();
            if let Some(path) = picked {
                let label = path.display().to_string();
                let task = state.plugin_ui.begin_input(path, label);
                state.sync_model();
                return task.unwrap_or_else(Task::none);
            }
            Task::none()
        }
        Message::PickPluginInputZip => {
            let picked = rfd::FileDialog::new()
                .add_filter("ZIP 采集包", &["zip"])
                .pick_file();
            if let Some(path) = picked {
                let label = path.display().to_string();
                let task = state.plugin_ui.begin_input(path, label);
                state.sync_model();
                return task.unwrap_or_else(Task::none);
            }
            Task::none()
        }
        Message::UseSampleDualTable => {
            let task = state
                .plugin_ui
                .begin_sample_input(plugin_ui::SampleInputKind::DualTable);
            state.sync_model();
            task.unwrap_or_else(Task::none)
        }
        Message::UseSampleDump => {
            let task = state
                .plugin_ui
                .begin_sample_input(plugin_ui::SampleInputKind::Dump);
            state.sync_model();
            task.unwrap_or_else(Task::none)
        }
        Message::SelectPluginCandidate(selection) => {
            state.plugin_ui.select_candidate(selection);
            state.sync_model();
            Task::none()
        }
        Message::StartPluginRun => {
            if state.pending_layout.is_some() {
                state.notice = Some(WorkbenchNotice {
                    text: "正在重排布局，请等待完成或取消后再开始插件解析".to_owned(),
                    tone: NoticeTone::Neutral,
                });
                state.sync_model();
                return Task::none();
            }
            let task = state.plugin_ui.start_run();
            state.sync_model();
            task.unwrap_or_else(Task::none)
        }
        Message::CancelPluginRun => {
            state.plugin_ui.cancel_run();
            state.sync_model();
            Task::none()
        }
        Message::PluginSetEnabled { id, enabled } => {
            let task = state.plugin_ui.set_enabled(&id, enabled);
            state.sync_model();
            task
        }
        Message::PluginActivate { id, version } => {
            let task = state.plugin_ui.activate(&id, version);
            state.sync_model();
            task
        }
        Message::PluginRollback { id } => {
            let task = state.plugin_ui.rollback(&id);
            state.sync_model();
            task
        }
        Message::PluginRegistryFinished {
            request_id,
            completion,
        } => {
            if state
                .plugin_ui
                .handle_registry_finished(request_id, *completion)
            {
                state.sync_model();
            }
            Task::none()
        }
        Message::PluginInputNormalized { generation, result } => {
            state.plugin_ui.handle_input_normalized(generation, *result);
            state.sync_model();
            Task::none()
        }
        Message::PluginRunFinished { run_id, result } => {
            state.handle_plugin_run_finished(run_id, *result)
        }
        Message::OpenBuiltin(entry) => {
            state.workbench.builtin_dropdown_open = false;
            state.request_builtin_load(entry)
        }
        Message::ToggleBuiltinDropdown => {
            state.workbench.toggle_builtin_dropdown();
            Task::none()
        }
        Message::ToggleViewMenu => {
            state.workbench.toggle_view_menu();
            Task::none()
        }
        Message::ToggleDiagnostics => {
            state.workbench.toggle_diagnostics();
            Task::none()
        }
        Message::CancelLoad => {
            state.cancel_active_load();
            Task::none()
        }
        Message::CancelLayout => {
            state.cancel_pending_layout();
            Task::none()
        }
        Message::DismissLoadError => {
            state.load_error = None;
            state.retry_request = None;
            Task::none()
        }
        Message::RetryLoad => state.retry_last_load(),
        Message::SaveLayout => state.begin_save_layout(false),
        Message::SaveAndContinue => state.save_and_continue(),
        Message::DiscardChangesAndContinue => state.discard_changes_and_continue(),
        Message::CancelPendingReplacement => {
            state.cancel_pending_replacement();
            Task::none()
        }
        Message::LayoutSaved {
            path,
            result,
            document_generation,
            request_id,
            version,
            saved_positions,
            resume,
        } => state.handle_layout_saved(
            path,
            result,
            SaveIdentity {
                document_generation,
                request_id,
            },
            version,
            saved_positions,
            resume,
        ),
        Message::FitAll => {
            state.fit_all();
            Task::none()
        }
        Message::FitSelection => {
            state.fit_selection_or_all();
            Task::none()
        }
        Message::FitIncident => {
            let _ = state.fit_incident_scope();
            Task::none()
        }
        Message::Zoom100 => {
            state.zoom_to(1.0, None);
            Task::none()
        }
        Message::ZoomIn => {
            state.zoom_by(1.25);
            Task::none()
        }
        Message::ZoomOut => {
            state.zoom_by(0.8);
            Task::none()
        }
        Message::SetView(view) => {
            state.workbench.close_view_menu();
            state.set_view(view);
            Task::none()
        }
        Message::SelectLayer(layer) => {
            state.select_layer(layer);
            Task::none()
        }
        Message::ToggleLayer(layer) => {
            state.toggle_layer(layer);
            Task::none()
        }
        Message::SetLinkPlane(plane) => {
            state.set_link_plane(plane);
            Task::none()
        }
        Message::ClearFilters => {
            state.clear_link_filters();
            Task::none()
        }
        Message::ToggleFilterPanel => {
            state.workbench.toggle_filter_panel();
            Task::none()
        }
        Message::CloseFilterPanel => {
            state.workbench.close_filter_panel();
            Task::none()
        }
        Message::PlanePage(delta) => {
            state.move_plane_page(delta);
            Task::none()
        }
        Message::SetLayout(layout) => {
            if state.plugin_ui.run_in_progress() {
                state.notice = Some(WorkbenchNotice {
                    text: "插件解析正在运行，请等待完成或取消后再调整布局".to_owned(),
                    tone: NoticeTone::Neutral,
                });
                state.sync_model();
                return Task::none();
            }
            state.workbench.close_filter_panel();
            state.set_layout(layout)
        }
        Message::RearrangeSolution => {
            if state.plugin_ui.run_in_progress() {
                state.notice = Some(WorkbenchNotice {
                    text: "插件解析正在运行，请等待完成或取消后再调整布局".to_owned(),
                    tone: NoticeTone::Neutral,
                });
                state.sync_model();
                return Task::none();
            }
            state.workbench.close_filter_panel();
            state.rearrange_solution_layout()
        }
        Message::AlignSelection(action) => {
            state.align_selection(action);
            Task::none()
        }
        Message::UndoGeometry => {
            state.undo_geometry();
            Task::none()
        }
        Message::RedoGeometry => {
            state.redo_geometry();
            Task::none()
        }
        Message::ToggleLeftPanel => {
            state.toggle_left_panel();
            Task::none()
        }
        Message::ToggleRightPanel => {
            state.toggle_right_panel();
            Task::none()
        }
        Message::CloseDrawer => {
            state.workbench.close_drawer();
            Task::none()
        }
        Message::ToggleLegend => {
            state.workbench.legend_expanded = !state.workbench.legend_expanded;
            Task::none()
        }
        Message::SetCanvasTool(tool) => {
            state.workbench.set_canvas_tool(tool);
            state.sync_model();
            Task::none()
        }
        Message::ToggleShortcuts => {
            state.workbench.toggle_shortcuts();
            Task::none()
        }
        Message::ToggleEvidence => {
            state.workbench.evidence_expanded = !state.workbench.evidence_expanded;
            Task::none()
        }
        Message::ReturnFromLocate => state.return_from_locate(),
        Message::SelectRightTab(tab) => {
            state.clear_incident_hop_returns();
            state.right_tab = tab;
            Task::none()
        }
        Message::ToggleGroup(id) => {
            state.toggle_group(&id);
            Task::none()
        }
        Message::SelectGroup(id) => {
            state.select_group_by_id(&id);
            Task::none()
        }
        Message::Locate(target) => state.locate_focus_target(&target),
        Message::LocateIncidentLink(link_id) => state.locate_incident_link(&link_id),
        Message::ShowIncidentBasis => iced::widget::operation::scroll_to::<Message>(
            workbench::RIGHT_PANEL_SCROLL_ID,
            iced::widget::operation::AbsoluteOffset {
                x: None,
                y: Some(0.0),
            },
        ),
        Message::ShowIncidentLinkBasis(link_id) => {
            if state.show_incident_link_basis(&link_id) {
                iced::widget::operation::scroll_to::<Message>(
                    workbench::RIGHT_PANEL_SCROLL_ID,
                    iced::widget::operation::AbsoluteOffset {
                        x: None,
                        y: Some(0.0),
                    },
                )
            } else {
                Task::none()
            }
        }
        Message::SetIncidentFromSelection => {
            state.set_incident_from_selection();
            Task::none()
        }
        Message::SetIncidentSource(target) => {
            state.set_incident_from_target(&target);
            Task::none()
        }
        Message::SetIncidentRadius(radius) => {
            state.set_incident_radius(radius);
            Task::none()
        }
        Message::SetIncidentDirection(direction) => {
            state.set_incident_direction(direction);
            Task::none()
        }
        Message::ClearIncident => {
            state.clear_incident();
            Task::none()
        }
        Message::SelectNavigationCategory(category) => {
            state.workbench.set_navigation_category(category);
            Task::none()
        }
        Message::SelectNavigationBucket(index) => {
            state.select_navigation_bucket(index);
            Task::none()
        }
        Message::SelectPage(page, value) => {
            state.workbench.set_page(page, value);
            if page == PanelPage::GroupTree {
                state.workbench.set_group_tree_scroll_y(0.0);
                scroll_group_tree_to(0.0)
            } else {
                Task::none()
            }
        }
        Message::SearchFocus => {
            if state.loading || state.load_error.is_some() {
                return Task::none();
            }
            state.workbench.close_view_menu();
            state.workbench.close_diagnostics();
            state.workbench.close_filter_panel();
            state
                .workbench
                .begin_search(state.scene.as_deref(), state.summary.as_ref());
            Task::batch([
                iced::widget::operation::focus::<Message>(workbench::SEARCH_INPUT_ID),
                iced::widget::operation::select_all::<Message>(workbench::SEARCH_INPUT_ID),
            ])
        }
        Message::SearchChanged(query) => {
            state
                .workbench
                .set_query(query, state.scene.as_deref(), state.summary.as_ref());
            Task::none()
        }
        Message::SearchSubmit => state.activate_selected_search_result(),
        Message::SearchMove(delta) => {
            state.workbench.move_search_selection(delta);
            Task::none()
        }
        Message::SearchPage(delta) => {
            state.workbench.move_search_page(delta);
            Task::none()
        }
        Message::SearchActivate(index) => state.activate_search_result(index),
        Message::SearchDismiss => {
            state.workbench.dismiss_and_clear();
            Task::none()
        }
        Message::KeepPointerRegion(region) => {
            state.workbench.keep_pointer_region(region);
            if region == workbench::PointerRegionKind::Search && state.workbench.search_focused {
                iced::widget::operation::focus::<Message>(workbench::SEARCH_INPUT_ID)
            } else {
                Task::none()
            }
        }
        Message::WorkbenchPointerPressed => {
            state.workbench.handle_pointer_pressed();
            Task::none()
        }
        Message::GroupTreeScrolled(scroll_y) => {
            state.workbench.set_group_tree_scroll_y(scroll_y);
            Task::none()
        }
        Message::DismissNotice => {
            state.notice = None;
            Task::none()
        }
        Message::CloseWindow => state.request_close(),
    }
}

fn window_title(state: &AppState) -> String {
    if state.scene.is_none() {
        return "EasyTopo".to_owned();
    }
    let network_name = state.network_name();
    if state.modified {
        format!("{network_name}（未保存） · EasyTopo")
    } else {
        format!("{network_name} · EasyTopo")
    }
}

impl AppState {
    fn network_name(&self) -> String {
        self.scene
            .as_ref()
            .map(|scene| scene.snapshot().name.clone())
            .unwrap_or_else(|| "EasyTopo".to_owned())
    }

    fn bench_active(&self) -> bool {
        self.bench
            .as_ref()
            .is_some_and(|bench| !matches!(bench.phase, BenchPhase::Done))
    }

    fn needs_tick(&self) -> bool {
        self.loading
            || self.pending_layout.is_some()
            || self.bench_active()
            || self.zoom_preview.is_some()
            || self.pan_gesture.is_some()
            || self.drag.is_some()
            || self.tile_pool.has_work()
            || self.projection.is_some() && !self.tiles_ready()
            || self.smoke_deadline.is_some()
    }

    fn keep_redrawing(&self) -> bool {
        self.loading
            || self.bench_active()
            || self.zoom_preview.is_some()
            || self.pan_gesture.is_some()
            || self.drag.is_some()
            || self.projection.is_some() && !self.tiles_ready()
    }

    fn interactive_gesture(&self) -> bool {
        self.pan_gesture.is_some()
            || self.zoom_preview.is_some()
            || self.drag.is_some()
            || self.marquee.as_ref().is_some_and(|marquee| marquee.active)
    }

    fn filter_labels_for_gesture(&mut self) {
        let Some(labels) = self.labels.as_ref() else {
            return;
        };
        if !self.interactive_gesture()
            || !labels
                .labels
                .iter()
                .any(|label| label.priority == LabelPriority::Normal)
        {
            return;
        }
        let mut filtered = (**labels).clone();
        let before = filtered.labels.len();
        filtered
            .labels
            .retain(|label| label.priority <= LabelPriority::Abnormal);
        let suppressed = before.saturating_sub(filtered.labels.len());
        filtered.stats.actual = filtered.labels.len();
        filtered.stats.skipped_budget = filtered.stats.skipped_budget.saturating_add(suppressed);
        self.labels = Some(Arc::new(filtered));
    }

    fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(1);
    }

    fn sync_model(&mut self) {
        let tiles = self
            .tiles
            .values()
            .map(|entry| TileDraw {
                coord: entry.key.coord,
                key: entry.key.clone(),
                handle: entry.handle.clone(),
            })
            .collect::<Vec<_>>();
        let preview = self.zoom_preview.as_ref().map(|preview| {
            let viewport_size = preview.base_projection.viewport().logical_size();
            PreviewModel {
                base_projection: Arc::clone(&preview.base_projection),
                current_camera: preview.current_camera,
                transform: preview_transform(
                    preview.base_camera,
                    preview.current_camera,
                    viewport_size,
                ),
            }
        });
        let drag = self.drag.as_ref().map(|drag| DragOverlay {
            group_id: drag.group_id.clone(),
            moving_nodes: drag.moving_nodes.clone(),
            moving_links: drag.moving_links.clone(),
            delta_world: drag.delta_world,
        });
        let ready = self.tiles_ready();
        let keep_redrawing = self.keep_redrawing();
        let simplify_gesture = self.interactive_gesture();
        self.model = Arc::new(CanvasModel {
            scene: self.scene.clone(),
            projection: self.projection.clone(),
            tiles: Arc::new(tiles),
            labels: self.labels.clone(),
            groups: Arc::clone(&self.groups),
            preview,
            selection: self.selection.clone(),
            marquee: self.marquee,
            hover: self.hover.clone(),
            drag,
            incident: self
                .incident
                .as_ref()
                .map(|incident| Arc::clone(&incident.analysis)),
            revision: self.revision,
            projection_generation: self.projection_generation,
            ready,
            keep_redrawing,
            simplify_gesture,
            pan_tool: self.workbench.canvas_tool.is_pan(),
            drawn_revision: Arc::clone(&self.drawn_revision),
            drawn_ready_revision: Arc::clone(&self.drawn_ready_revision),
            drawn_projection_generation: Arc::clone(&self.drawn_projection_generation),
        });
    }

    fn tiles_ready(&self) -> bool {
        let (Some(projection), Some(scene)) = (self.projection.as_ref(), self.scene.as_ref())
        else {
            return false;
        };
        let Some(keys) = self
            .visible_tile_keys
            .as_ref()
            .filter(|keys| keys.matches(scene, projection, self.session_id))
        else {
            return false;
        };
        keys.entries
            .iter()
            .all(|(coord, key)| self.tiles.get(coord).is_some_and(|entry| entry.key == *key))
    }

    fn dirty_ratio(&self) -> f64 {
        let (Some(projection), Some(scene)) = (self.projection.as_ref(), self.scene.as_ref())
        else {
            return 0.0;
        };
        let Some(keys) = self
            .visible_tile_keys
            .as_ref()
            .filter(|keys| keys.matches(scene, projection, self.session_id))
        else {
            return if projection.visible_tiles().is_empty() {
                0.0
            } else {
                1.0
            };
        };
        if keys.entries.is_empty() {
            return 0.0;
        }
        let missing = keys
            .entries
            .iter()
            .filter(|(coord, key)| !self.tiles.get(coord).is_some_and(|entry| entry.key == *key))
            .count();
        missing as f64 / keys.entries.len() as f64
    }

    fn begin_normal_load(&mut self, path: PathBuf) -> Task<Message> {
        self.begin_load(LoadRequest::File(path))
    }

    fn begin_builtin_load(&mut self, entry: BuiltinNetwork) -> Task<Message> {
        self.begin_load(LoadRequest::Builtin(entry))
    }

    fn request_sample_load(&mut self, sample: SampleId) -> Task<Message> {
        self.workbench.close_sample_library();
        self.plugin_ui.close();
        if self.plugin_ui.run_in_progress() {
            let task = self
                .open_plugin_center_with_error("插件解析正在运行，请等待完成或取消后再切换网络。");
            self.sync_model();
            return task;
        }
        match crate::samples::resolve_sample(sample) {
            Ok(path) => self.request_normal_load(path),
            Err(error) => {
                self.record_sample_resolve_error(sample, &error);
                self.sync_model();
                Task::none()
            }
        }
    }

    fn record_sample_resolve_error(
        &mut self,
        sample: SampleId,
        error: &crate::samples::SampleResolveError,
    ) {
        self.loading = false;
        self.load_cancel_requested = false;
        self.load_cancel = None;
        self.retry_request = None;
        self.load_request = None;
        self.load_error = Some(UiError {
            code: "E_SAMPLE".to_owned(),
            path: None,
            message: error.to_string(),
            source_path: Some(format!(
                "{} / {}",
                crate::samples::definition(sample).title,
                sample.file_name()
            )),
        });
    }

    fn open_plugin_center(&mut self) -> Task<Message> {
        if self.loading || self.pending_layout.is_some() || self.pending_replacement.is_some() {
            return Task::none();
        }
        self.workbench.close_sample_library();
        self.workbench.close_builtin_dropdown();
        self.workbench.close_view_menu();
        self.workbench.close_shortcuts();
        self.workbench.close_filter_panel();
        self.workbench.close_diagnostics();
        self.workbench.dismiss_keep_query();
        self.plugin_ui.open()
    }

    fn open_plugin_center_for_action(&mut self) -> bool {
        if self.loading || self.pending_layout.is_some() || self.pending_replacement.is_some() {
            return false;
        }
        self.workbench.close_sample_library();
        self.workbench.close_builtin_dropdown();
        self.workbench.close_view_menu();
        self.workbench.close_shortcuts();
        self.workbench.close_filter_panel();
        self.workbench.close_diagnostics();
        self.workbench.dismiss_keep_query();
        self.plugin_ui.open_for_action();
        true
    }

    fn open_plugin_center_with_error(&mut self, message: &str) -> Task<Message> {
        let task = self.open_plugin_center();
        self.plugin_ui.show_error(message);
        task
    }

    fn handle_plugin_run_finished(
        &mut self,
        run_id: u64,
        result: Result<plugin_ui::PluginRunSuccess, plugin_ui::PluginRunFailure>,
    ) -> Task<Message> {
        let Some(completion) = self.plugin_ui.finish_run(run_id, result) else {
            return Task::none();
        };
        if self.pending_replacement.is_some() {
            self.plugin_ui.close();
            self.notice = Some(WorkbenchNotice {
                text: "插件解析已结束，但当前网络仍在等待未保存布局确认，本次结果未提交".to_owned(),
                tone: NoticeTone::Neutral,
            });
            self.sync_model();
            return Task::none();
        }
        match completion.result {
            Ok(success) => {
                self.abandon_pending_layout();
                let warning_count = completion.warning_count;
                if self.modified && self.bench.is_none() {
                    self.pending_plugin_result = Some(success);
                    self.pending_replacement = Some(PendingReplacement {
                        destination: PendingDestination::Plugin,
                        error: None,
                    });
                    self.plugin_ui.close();
                    self.workbench.close_builtin_dropdown();
                    self.workbench.close_shortcuts();
                    self.workbench.close_filter_panel();
                    self.workbench.dismiss_keep_query();
                    self.notice = None;
                    self.sync_model();
                    return Task::none();
                }
                self.accept_plugin_success(success);
                if warning_count > 0 && completion.was_open {
                    self.plugin_ui.keep_open_for_warnings();
                } else {
                    self.plugin_ui.close();
                }
                self.sync_model();
                Task::none()
            }
            Err(failure) => {
                let cancelled = failure.cancelled;
                let text = if cancelled {
                    "已取消解析，当前网络保持不变".to_owned()
                } else {
                    format!(
                        "解析失败（{}）：{}；当前网络保持不变",
                        failure.code, failure.message
                    )
                };
                self.notice = Some(WorkbenchNotice {
                    text,
                    tone: if cancelled {
                        NoticeTone::Neutral
                    } else {
                        NoticeTone::Danger
                    },
                });
                if !completion.was_open {
                    self.plugin_ui.close();
                }
                self.sync_model();
                Task::none()
            }
        }
    }

    fn accept_plugin_success(&mut self, success: plugin_ui::PluginRunSuccess) {
        let info = plugin_ui::PluginParseInfo {
            plugin_name: success.plugin_name.clone(),
            plugin_version: success.plugin_version,
            input_source: success.input_source.clone(),
            warning_count: success.warning_count,
        };
        self.accept_normal_loaded(success.loaded, Some(SceneOrigin::Plugin));
        self.plugin_parse_info = Some(info.clone());
        self.notice = Some(WorkbenchNotice {
            text: format!(
                "已通过 {} v{} 解析 · 输入 {}",
                info.plugin_name, info.plugin_version, info.input_source
            ),
            tone: if info.warning_count > 0 {
                NoticeTone::Neutral
            } else {
                NoticeTone::Success
            },
        });
    }

    fn request_normal_load(&mut self, path: PathBuf) -> Task<Message> {
        self.workbench.close_sample_library();
        self.plugin_ui.close();
        if self.plugin_ui.run_in_progress() {
            let task = self.open_plugin_center_with_error(
                "插件解析正在运行，请等待完成或取消后再打开其他信息包。",
            );
            self.sync_model();
            return task;
        }
        if self.pending_replacement.is_some() || self.pending_layout.is_some() {
            return Task::none();
        }
        if self.modified && self.bench.is_none() {
            self.pending_replacement = Some(PendingReplacement {
                destination: PendingDestination::File(path),
                error: None,
            });
            self.workbench.close_builtin_dropdown();
            self.workbench.close_shortcuts();
            self.workbench.close_filter_panel();
            self.workbench.dismiss_keep_query();
            return Task::none();
        }
        self.begin_normal_load(path)
    }

    fn request_builtin_load(&mut self, entry: BuiltinNetwork) -> Task<Message> {
        self.workbench.close_sample_library();
        self.plugin_ui.close();
        if self.plugin_ui.run_in_progress() {
            let task = self
                .open_plugin_center_with_error("插件解析正在运行，请等待完成或取消后再切换网络。");
            self.sync_model();
            return task;
        }
        if self.pending_replacement.is_some() || self.pending_layout.is_some() {
            return Task::none();
        }
        if self.modified && self.bench.is_none() {
            self.pending_replacement = Some(PendingReplacement {
                destination: PendingDestination::Builtin(entry),
                error: None,
            });
            self.workbench.close_builtin_dropdown();
            self.workbench.close_shortcuts();
            self.workbench.close_filter_panel();
            self.workbench.dismiss_keep_query();
            return Task::none();
        }
        self.begin_builtin_load(entry)
    }

    fn begin_load(&mut self, request: LoadRequest) -> Task<Message> {
        if self.pending_layout.is_some() {
            return Task::none();
        }
        if let Some(cancel) = self.load_cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        self.load_request_seq = self.load_request_seq.wrapping_add(1).max(1);
        let request_seq = self.load_request_seq;
        self.loading = true;
        self.load_cancel_requested = false;
        self.load_error = None;
        self.retry_request = None;
        self.notice = None;
        self.load_request = Some(request.clone());
        self.space_down = false;
        self.workbench.close_builtin_dropdown();
        self.workbench.close_shortcuts();
        self.workbench.close_filter_panel();
        self.workbench.dismiss_keep_query();
        let _ = self.cancel_active_pointer_interaction();
        self.pointer = None;
        let cancel = match &request {
            LoadRequest::File(_) => {
                let cancel = Arc::new(AtomicBool::new(false));
                self.load_cancel = Some(Arc::clone(&cancel));
                Some(cancel)
            }
            LoadRequest::Builtin(_) => {
                self.load_cancel = None;
                None
            }
        };
        self.sync_model();
        Task::perform(
            async move {
                let result = match request {
                    LoadRequest::Builtin(entry) => load_builtin(entry),
                    LoadRequest::File(path) => {
                        let cancel = cancel.expect("file load has a cancel flag");
                        let should_cancel = || cancel.load(Ordering::Relaxed);
                        load_pipeline_cancellable(&path, &should_cancel)
                    }
                };
                Message::Loaded {
                    request_seq,
                    result: Box::new(result),
                }
            },
            |message| message,
        )
    }

    fn cancel_active_load(&mut self) {
        if !self.loading || self.bench.is_some() {
            return;
        }
        let Some(cancel) = self.load_cancel.as_ref() else {
            return;
        };
        if self.load_cancel_requested {
            return;
        }
        cancel.store(true, Ordering::Release);
        self.load_cancel_requested = true;
        self.notice = Some(WorkbenchNotice {
            text: "正在取消加载，当前网络保持不变".to_owned(),
            tone: NoticeTone::Neutral,
        });
        self.sync_model();
    }

    fn retry_last_load(&mut self) -> Task<Message> {
        if self.pending_layout.is_some() {
            return Task::none();
        }
        let request = self
            .retry_request
            .take()
            .or_else(|| self.load_request.clone());
        match request {
            Some(LoadRequest::File(path)) => self.request_normal_load(path),
            Some(LoadRequest::Builtin(entry)) => self.request_builtin_load(entry),
            None => {
                self.load_error = None;
                Task::none()
            }
        }
    }

    fn handle_loaded(
        &mut self,
        request_seq: u64,
        result: Result<LoadedScene, LoadFailure>,
    ) -> Task<Message> {
        if request_seq != self.load_request_seq {
            return Task::none();
        }
        let cancel_requested = self.load_cancel_requested;
        self.load_cancel_requested = false;
        self.loading = false;
        self.load_cancel = None;
        let request = self.load_request.take();
        let cancelled = cancel_requested
            && match result.as_ref() {
                Ok(_) => true,
                Err(failure) => failure.code() == "E_CANCEL",
            };
        if cancelled {
            self.load_error = None;
            self.retry_request = None;
            self.notice = Some(WorkbenchNotice {
                text: "已取消加载，当前网络保持不变".to_owned(),
                tone: NoticeTone::Neutral,
            });
            self.sync_model();
            return Task::none();
        }
        match result {
            Ok(loaded) => {
                self.retry_request = None;
                if self.bench_active() {
                    self.accept_bench_loaded(loaded);
                    return self.tick_bench_state(Instant::now());
                }
                let origin = request.as_ref().map(LoadRequest::origin);
                self.accept_normal_loaded(loaded, origin);
                self.sync_model();
                Task::none()
            }
            Err(failure) => {
                self.notice = None;
                eprintln!(
                    "desktop: 加载失败 code={} path={} message={}",
                    failure.code(),
                    failure.pointer().unwrap_or_else(|| "<none>".to_owned()),
                    failure.message()
                );
                let error = UiError {
                    code: failure.code(),
                    path: failure.pointer(),
                    message: failure.message(),
                    source_path: request.as_ref().map(LoadRequest::display_path),
                };
                if self.bench_active() {
                    self.load_error = Some(error);
                    self.exit_code_error = true;
                    BENCH_EXIT_ERROR.store(true, Ordering::Release);
                    self.close_now()
                } else {
                    self.retry_request = request;
                    self.load_error = Some(error);
                    self.sync_model();
                    Task::none()
                }
            }
        }
    }

    fn accept_normal_loaded(&mut self, loaded: LoadedScene, origin: Option<SceneOrigin>) {
        self.abandon_pending_layout();
        self.tile_pool.cancel_all();
        self.tile_cache.clear();
        self.handle_cache.clear();
        self.tiles.clear();
        self.visible_tile_keys = None;
        self.session_id = self.session_id.wrapping_add(1).max(1);
        self.document_generation = self.document_generation.wrapping_add(1).max(1);
        self.save_in_flight = None;
        self.projection = None;
        self.camera = None;
        self.zoom_preview = None;
        self.drag = None;
        self.drag_candidate = None;
        self.marquee = None;
        self.pan_gesture = None;
        self.pointer = None;
        self.space_down = false;
        self.modifiers = keyboard::Modifiers::default();
        self.clear_selection();
        self.hover = Hover::None;
        self.last_drag_report = None;
        self.view_mode = ViewMode::Comprehensive;
        self.layers = self.view_mode.layer_mask();
        self.link_plane = None;
        self.layout_mode = LayoutMode::Auto;
        self.right_tab = RightTab::Details;
        self.incident = None;
        self.geometry_history.clear();
        self.clear_temporary_returns();
        self.cancel_aggregate_click();
        self.modified = false;
        self.pending_replacement = None;
        self.pending_plugin_result = None;
        self.plugin_parse_info = None;
        self.notice = None;
        self.scene_origin = origin.or(Some(SceneOrigin::File));
        self.fixture_path = Some(loaded.path);
        self.fixture_sha256 = loaded.fixture_sha256;
        let initial_positions = loaded.layout.positions;
        let summary = NetworkSummary::from_scene(&loaded.scene);
        self.collapsed_groups = workbench::default_collapsed_groups(&summary.group_tree);
        let original = original_positions(loaded.scene.snapshot(), &initial_positions);
        let package = Arc::new(loaded.package);
        let scene = loaded.scene;
        self.initial_positions = initial_positions;
        self.original_positions = Some(original);
        self.hierarchical_positions = None;
        self.circular_positions = None;
        self.solution_positions = None;
        self.summary = Some(summary);
        self.package = Some(package);
        self.scene = Some(Arc::new(scene));
        self.saved_positions = self
            .scene
            .as_ref()
            .map(|scene| scene.positions().to_vec())
            .unwrap_or_default();
        self.edit_version = self.edit_version.wrapping_add(1).max(1);
        self.diagnostics = self
            .package
            .as_ref()
            .map(|package| package.diagnostics.records.clone())
            .unwrap_or_default();
        if let (Some(scene), Some(size)) = (self.scene.as_ref(), self.canvas_logical_size) {
            if let Ok(camera) = Camera::fit_all(
                scene.bounds(),
                topo_render::LogicalSize::new(f64::from(size.width), f64::from(size.height)),
                72.0,
            ) {
                self.camera = Some(camera);
            }
        }
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        self.rebuild_groups();
        if self.camera.is_some() && self.canvas_logical_size.is_some() {
            self.rebuild_projection(self.base_projection_config(), None);
        }
        self.workbench.reset_scene();
        if let Some(summary) = self.summary.as_ref() {
            self.workbench.rebuild_navigation(summary);
        }
        self.rebuild_group_tree_index();
    }

    fn begin_save_layout(&mut self, resume: bool) -> Task<Message> {
        if self.pending_layout.is_some() {
            return Task::none();
        }
        if self.save_in_flight.is_some() {
            if resume {
                if let Some(pending) = self.pending_replacement.as_mut() {
                    pending.error = Some("正在保存，请稍候".to_owned());
                }
            }
            return Task::none();
        }
        let Some(scene) = self.scene.as_ref().map(Arc::clone) else {
            if resume {
                if let Some(pending) = self.pending_replacement.as_mut() {
                    pending.error = Some("尚无网络可保存".to_owned());
                }
            } else {
                self.notice = Some(WorkbenchNotice {
                    text: "尚无网络可保存".to_owned(),
                    tone: NoticeTone::Neutral,
                });
            }
            return Task::none();
        };
        let snapshot = scene.snapshot();
        let safe_id: String = snapshot
            .network_id
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                    character
                } else {
                    '-'
                }
            })
            .collect();
        let file_name = format!(
            "{}.topo.json",
            if safe_id.is_empty() {
                "easy-topo-layout"
            } else {
                safe_id.trim_matches('-')
            }
        );
        let Some(path) = rfd::FileDialog::new()
            .add_filter("EasyTopo 布局", &["json"])
            .set_file_name(&file_name)
            .save_file()
        else {
            if resume {
                if let Some(pending) = self.pending_replacement.as_mut() {
                    pending.error = Some("已取消保存，当前网络保持不变".to_owned());
                }
            }
            return Task::none();
        };
        self.begin_save_layout_to(path, scene, resume)
    }

    fn begin_save_layout_to(
        &mut self,
        path: PathBuf,
        scene: Arc<Scene>,
        resume: bool,
    ) -> Task<Message> {
        self.save_request_seq = self.save_request_seq.wrapping_add(1).max(1);
        let identity = SaveIdentity {
            document_generation: self.document_generation,
            request_id: self.save_request_seq,
        };
        let version = self.edit_version;
        let saved_positions = scene.positions().to_vec();
        self.save_in_flight = Some(identity);
        if let Some(pending) = self.pending_replacement.as_mut() {
            pending.error = None;
        }
        if !resume {
            self.notice = Some(WorkbenchNotice {
                text: "正在另存布局…".to_owned(),
                tone: NoticeTone::Neutral,
            });
        }
        self.sync_model();
        Task::perform(
            async move {
                let result = save_layout_copy(&path, &scene);
                Message::LayoutSaved {
                    path,
                    result,
                    document_generation: identity.document_generation,
                    request_id: identity.request_id,
                    version,
                    saved_positions,
                    resume,
                }
            },
            |message| message,
        )
    }

    fn save_and_continue(&mut self) -> Task<Message> {
        if self.pending_replacement.is_none() {
            return Task::none();
        }
        if self.save_in_flight.is_some() {
            if let Some(pending) = self.pending_replacement.as_mut() {
                pending.error = Some("正在保存，请稍候".to_owned());
            }
            return Task::none();
        }
        if !self.modified {
            return self.complete_pending_replacement();
        }
        self.begin_save_layout(true)
    }

    fn discard_changes_and_continue(&mut self) -> Task<Message> {
        if self.save_in_flight.is_some() {
            if let Some(pending) = self.pending_replacement.as_mut() {
                pending.error = Some("正在保存，请稍候再放弃更改".to_owned());
            }
            return Task::none();
        }
        let Some(pending) = self.pending_replacement.take() else {
            return Task::none();
        };
        self.complete_pending_destination(pending.destination)
    }

    fn cancel_pending_replacement(&mut self) {
        self.pending_replacement = None;
        self.pending_plugin_result = None;
    }

    fn complete_pending_replacement(&mut self) -> Task<Message> {
        let Some(pending) = self.pending_replacement.take() else {
            return Task::none();
        };
        self.complete_pending_destination(pending.destination)
    }

    fn complete_pending_destination(&mut self, destination: PendingDestination) -> Task<Message> {
        match destination {
            PendingDestination::File(path) => self.begin_normal_load(path),
            PendingDestination::Builtin(entry) => self.begin_builtin_load(entry),
            PendingDestination::Plugin => {
                if let Some(success) = self.pending_plugin_result.take() {
                    self.accept_plugin_success(success);
                    self.sync_model();
                }
                Task::none()
            }
            PendingDestination::Close => self.close_now(),
        }
    }

    fn handle_layout_saved(
        &mut self,
        path: PathBuf,
        result: Result<(), String>,
        identity: SaveIdentity,
        version: u64,
        saved_positions: Vec<WorldPoint>,
        resume: bool,
    ) -> Task<Message> {
        if self.save_in_flight != Some(identity) {
            return Task::none();
        }
        self.save_in_flight = None;
        let mut continue_after_save = false;
        match result {
            Ok(()) => {
                self.saved_positions = saved_positions;
                self.refresh_modified();
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map_or_else(|| path.display().to_string(), str::to_owned);
                let suffix = if version == self.edit_version {
                    ""
                } else {
                    "；保存后仍有新更改"
                };
                self.notice = Some(WorkbenchNotice {
                    text: format!("布局已保存至 {name}{suffix}"),
                    tone: if version == self.edit_version {
                        NoticeTone::Success
                    } else {
                        NoticeTone::Neutral
                    },
                });
                if resume && self.pending_replacement.is_some() {
                    if version == self.edit_version && !self.modified {
                        continue_after_save = true;
                    } else if let Some(pending) = self.pending_replacement.as_mut() {
                        pending.error =
                            Some("保存期间布局又有更改，请再次保存或放弃更改".to_owned());
                    }
                }
            }
            Err(error) => {
                self.notice = Some(WorkbenchNotice {
                    text: format!("保存失败：{error}"),
                    tone: NoticeTone::Danger,
                });
                if let Some(pending) = self.pending_replacement.as_mut() {
                    pending.error = Some(format!("保存失败：{error}"));
                }
            }
        }
        if continue_after_save {
            return self.complete_pending_replacement();
        }
        self.sync_model();
        Task::none()
    }

    fn refresh_modified(&mut self) {
        self.modified = self
            .scene
            .as_ref()
            .is_some_and(|scene| scene.positions() != self.saved_positions.as_slice());
    }

    fn toggle_left_panel(&mut self) {
        if self.content_logical_size.width >= 1200.0 {
            self.left_panel_open = !self.left_panel_open;
        } else {
            self.workbench.drawer = if self.workbench.drawer == Some(DrawerSide::Left) {
                None
            } else {
                Some(DrawerSide::Left)
            };
        }
    }

    fn toggle_right_panel(&mut self) {
        if self.content_logical_size.width >= 1200.0 {
            self.right_panel_open = !self.right_panel_open;
        } else {
            self.workbench.drawer = if self.workbench.drawer == Some(DrawerSide::Right) {
                None
            } else {
                Some(DrawerSide::Right)
            };
        }
    }

    fn base_projection_config(&self) -> ProjectionConfig {
        ProjectionConfig {
            layers: self.layers,
            link_plane: self.link_plane.clone(),
            ..ProjectionConfig::default()
        }
    }

    fn rebuild_projection(
        &mut self,
        config: ProjectionConfig,
        fallback_exclude: Option<&HashSet<TileCoord>>,
    ) -> Option<Arc<Projection>> {
        let had_drag = self.drag.take().is_some();
        let had_candidate = self.drag_candidate.take().is_some();
        let had_marquee = self.marquee.take().is_some();
        let cleared_gesture = had_drag || had_candidate || had_marquee;
        let projection = self.rebuild_projection_inner(config, fallback_exclude);
        if cleared_gesture && projection.is_none() {
            self.bump_revision();
            self.sync_model();
        }
        projection
    }

    fn rebuild_projection_for_drag(
        &mut self,
        config: ProjectionConfig,
        fallback_exclude: Option<&HashSet<TileCoord>>,
    ) -> Option<Arc<Projection>> {
        self.rebuild_projection_inner(config, fallback_exclude)
    }

    fn rebuild_projection_inner(
        &mut self,
        mut config: ProjectionConfig,
        fallback_exclude: Option<&HashSet<TileCoord>>,
    ) -> Option<Arc<Projection>> {
        self.zoom_preview = None;
        let scene = self.scene.clone()?;
        let camera = self.camera?;
        let size = self.canvas_logical_size?;
        let viewport = Viewport::new(
            f64::from(size.width),
            f64::from(size.height),
            self.dpi_scale,
        )
        .ok()?;
        config.view_generation = self.view_generation;
        self.projection_sequence = self.projection_sequence.wrapping_add(1).max(1);
        config.projection_sequence = self.projection_sequence;
        let projection =
            Arc::new(Projection::new(&scene, camera, viewport, config, &|| false).ok()?);
        self.projection_generation = self.projection_generation.wrapping_add(1).max(1);
        self.projection = Some(Arc::clone(&projection));
        self.reconcile_transient_selection();
        self.request_visible_tiles(fallback_exclude);
        self.rebuild_labels();
        self.bump_revision();
        self.sync_model();
        Some(projection)
    }

    fn reconcile_transient_selection(&mut self) {
        self.hover = Hover::None;
        let Selection::Aggregate { member_ids, .. } = &self.selection else {
            return;
        };
        let member_ids = member_ids.clone();
        let refreshed = self
            .scene
            .as_deref()
            .zip(self.projection.as_deref())
            .and_then(|(scene, projection)| {
                refreshed_aggregate_selection(scene, projection, &member_ids)
            });
        let next_selection = match refreshed {
            Some((key, member_ids, center_world)) => Selection::Aggregate {
                key,
                member_ids,
                center_world,
            },
            None => {
                let valid = self
                    .scene
                    .as_ref()
                    .map(|scene| {
                        member_ids
                            .into_iter()
                            .filter(|id| scene.node_index(id).is_some())
                            .collect()
                    })
                    .unwrap_or_default();
                selection::selection_from_node_ids(valid)
            }
        };
        if self.selection != next_selection {
            self.workbench.reset_selection_pages();
        }
        self.selection = next_selection;
        self.selection_sources.clear();
    }

    fn ensure_visible_tile_keys(&mut self) -> bool {
        let (Some(projection), Some(scene)) = (self.projection.clone(), self.scene.clone()) else {
            self.visible_tile_keys = None;
            return false;
        };
        if self
            .visible_tile_keys
            .as_ref()
            .is_some_and(|keys| keys.matches(&scene, &projection, self.session_id))
        {
            return true;
        }
        let entries = projection
            .visible_tiles()
            .iter()
            .copied()
            .map(|coord| (coord, projection.tile_key(&scene, coord)))
            .collect();
        self.visible_tile_keys = Some(VisibleTileKeys {
            scene: Arc::downgrade(&scene),
            projection: Arc::downgrade(&projection),
            session_id: self.session_id,
            entries,
        });
        true
    }

    fn request_visible_tiles(&mut self, fallback_exclude: Option<&HashSet<TileCoord>>) {
        let (Some(projection), Some(scene)) = (self.projection.clone(), self.scene.clone()) else {
            self.visible_tile_keys = None;
            return;
        };
        let mut visible = projection.visible_tiles().to_vec();
        let center = projection.viewport().logical_size();
        let center_world =
            projection.logical_to_world(LogicalPoint::new(center.width * 0.5, center.height * 0.5));
        visible.sort_by(|left, right| {
            let left_world = projection.tile_content_bounds_world(*left).center();
            let right_world = projection.tile_content_bounds_world(*right).center();
            let left_distance =
                (left_world.x - center_world.x).powi(2) + (left_world.y - center_world.y).powi(2);
            let right_distance =
                (right_world.x - center_world.x).powi(2) + (right_world.y - center_world.y).powi(2);
            left_distance.total_cmp(&right_distance)
        });

        let mut old_tiles = std::mem::take(&mut self.tiles);
        let mut new_tiles = HashMap::new();
        let mut visible_keys = HashSet::new();
        let mut visible_tile_keys = Vec::with_capacity(visible.len());
        for coord in visible {
            let key = projection.tile_key(&scene, coord);
            visible_tile_keys.push((coord, key.clone()));
            visible_keys.insert(key.clone());
            let allow_fallback =
                fallback_exclude.is_some_and(|excluded| !excluded.contains(&coord));
            if self.tile_pool.is_inflight(&key) {
                if allow_fallback {
                    if let Some(old) = old_tiles.remove(&coord) {
                        new_tiles.insert(coord, old);
                    }
                }
                continue;
            }
            if self.tile_pool.inflight_count() >= MAX_INFLIGHT_TILES {
                if allow_fallback {
                    if let Some(old) = old_tiles.remove(&coord) {
                        new_tiles.insert(coord, old);
                    }
                }
                continue;
            }
            if let Some(tile) = self.tile_cache.get(&key) {
                let handle = self.handle_for_tile(&key, &tile);
                new_tiles.insert(coord, TileEntry { key, handle });
            } else {
                let cancel = Arc::new(AtomicBool::new(false));
                let submitted = self.tile_pool.submit(TileJob {
                    session_id: self.session_id,
                    projection_generation: self.projection_generation,
                    key,
                    coord,
                    scene: Arc::clone(&scene),
                    projection: Arc::clone(&projection),
                    cancel,
                });
                if submitted || allow_fallback {
                    if let Some(old) = old_tiles.remove(&coord) {
                        if allow_fallback {
                            new_tiles.insert(coord, old);
                        }
                    }
                }
            }
        }
        self.tiles = new_tiles;
        self.visible_tile_keys = Some(VisibleTileKeys {
            scene: Arc::downgrade(&scene),
            projection: Arc::downgrade(&projection),
            session_id: self.session_id,
            entries: visible_tile_keys,
        });
        if self.handle_cache.len() > 192 {
            self.handle_cache
                .retain(|key, _| visible_keys.contains(key));
        }
    }

    fn pump_visible_tiles(&mut self) -> bool {
        let (Some(projection), Some(scene)) = (self.projection.clone(), self.scene.clone()) else {
            return false;
        };
        if !self.ensure_visible_tile_keys() {
            return false;
        }
        let entries = self
            .visible_tile_keys
            .as_ref()
            .map(|keys| keys.entries.clone())
            .unwrap_or_default();
        let mut changed = false;
        for (coord, key) in entries {
            if self.tiles.get(&coord).is_some_and(|entry| entry.key == key) {
                continue;
            }
            if self.tile_pool.is_inflight(&key) {
                continue;
            }
            if self.tile_pool.inflight_count() >= MAX_INFLIGHT_TILES {
                break;
            }
            if let Some(tile) = self.tile_cache.get(&key) {
                let handle = self.handle_for_tile(&key, &tile);
                self.tiles.insert(coord, TileEntry { key, handle });
                changed = true;
            } else {
                let cancel = Arc::new(AtomicBool::new(false));
                let _ = self.tile_pool.submit(TileJob {
                    session_id: self.session_id,
                    projection_generation: self.projection_generation,
                    key,
                    coord,
                    scene: Arc::clone(&scene),
                    projection: Arc::clone(&projection),
                    cancel,
                });
            }
        }
        if changed {
            self.bump_revision();
            self.sync_model();
        }
        changed
    }

    fn handle_for_tile(
        &mut self,
        key: &TileContentKey,
        tile: &Arc<topo_render::RenderedTile>,
    ) -> Handle {
        if let Some(handle) = self.handle_cache.get(key) {
            return handle.clone();
        }
        let handle = Handle::from_rgba(tile.width, tile.height, tile.rgba.clone());
        self.handle_cache.insert(key.clone(), handle.clone());
        handle
    }

    fn pump_tile_results(&mut self) {
        let results = self.tile_pool.drain_results();
        if results.is_empty() {
            return;
        }
        if !self.ensure_visible_tile_keys() {
            return;
        }
        let mut accepted = false;
        for result in results {
            if result.session_id != self.session_id {
                continue;
            }
            let expected = self
                .visible_tile_keys
                .as_ref()
                .and_then(|keys| keys.key_for(result.coord))
                .cloned();
            if expected.as_ref() != Some(&result.key) {
                continue;
            }
            let tile = Arc::clone(&result.tile);
            let _ = self
                .tile_cache
                .insert(result.key.clone(), Arc::clone(&tile));
            let handle = self.handle_for_tile(&result.key, &tile);
            self.tiles.insert(
                result.coord,
                TileEntry {
                    key: result.key,
                    handle,
                },
            );
            accepted = true;
            self.note_raster_sample(result.elapsed_ms);
        }
        if accepted {
            self.bump_revision();
            self.sync_model();
        }
    }

    fn note_raster_sample(&mut self, elapsed_ms: f64) {
        if let Some(bench) = self.bench.as_mut() {
            match &mut bench.phase {
                BenchPhase::RunTrack { runner, .. } | BenchPhase::ClearTrack { runner, .. } => {
                    runner.raster_samples_ms.push(elapsed_ms);
                }
                _ => {}
            }
        }
    }

    fn rebuild_labels(&mut self) {
        let (Some(scene), Some(projection)) = (self.scene.clone(), self.projection.clone()) else {
            self.labels = None;
            return;
        };
        let mut label_config = projection.config().clone();
        label_config.selected_nodes.clear();
        label_config.selected_links.clear();
        label_config.hovered_node = None;
        label_config.hovered_link = None;
        match &self.selection {
            Selection::Node { id } => label_config.selected_nodes.push(id.clone()),
            Selection::Nodes { ids } => {
                label_config.selected_nodes.extend(ids.iter().cloned());
            }
            Selection::Link { id } => label_config.selected_links.push(id.clone()),
            Selection::Group { member_ids, .. } => {
                label_config
                    .selected_nodes
                    .extend(member_ids.iter().cloned());
            }
            Selection::None | Selection::Aggregate { .. } | Selection::Port { .. } => {}
        }
        match &self.hover {
            Hover::Node { id } => label_config.hovered_node = Some(id.clone()),
            Hover::Link { id } => label_config.hovered_link = Some(id.clone()),
            _ => {}
        }
        let label_projection = if label_config.selected_nodes.is_empty()
            && label_config.selected_links.is_empty()
            && label_config.hovered_node.is_none()
            && label_config.hovered_link.is_none()
        {
            Arc::clone(&projection)
        } else {
            Projection::new(
                &scene,
                projection.camera(),
                projection.viewport(),
                label_config,
                &|| false,
            )
            .map(Arc::new)
            .unwrap_or_else(|_| Arc::clone(&projection))
        };
        let tier = match projection.detail_level() {
            DetailLevel::Overview => LabelBudgetTier::Compact,
            DetailLevel::Reduced => LabelBudgetTier::Standard,
            DetailLevel::Detailed => LabelBudgetTier::Expanded,
            DetailLevel::Inspection => LabelBudgetTier::Full,
        };
        let budget = LabelBudget::scaled(tier, projection.viewport().logical_size().area());
        let focus = match &self.selection {
            Selection::Node { id } => Some(id.as_str()),
            _ => None,
        };
        self.labels = Some(Arc::new(layout_labels(
            &scene,
            &label_projection,
            focus,
            budget,
        )));
        self.filter_labels_for_gesture();
    }

    fn rebuild_groups(&mut self) {
        let Some(scene) = self.scene.as_ref() else {
            self.groups = Arc::new(Vec::new());
            self.group_list.clear();
            return;
        };
        self.group_list = compute_group_boxes(scene.snapshot(), scene.positions(), false);
        self.groups = Arc::new(
            self.group_list
                .iter()
                .filter(|group| group.depth == 0)
                .cloned()
                .collect(),
        );
    }

    fn rebuild_group_tree_index(&mut self) {
        let Some(summary) = self.summary.as_ref() else {
            return;
        };
        self.workbench
            .rebuild_group_tree_index(&summary.group_tree, &self.collapsed_groups);
    }

    fn toggle_group(&mut self, id: &str) {
        if !self.collapsed_groups.remove(id) {
            self.collapsed_groups.insert(id.to_owned());
        }
        self.rebuild_group_tree_index();
        if let Some((page, _)) = self.group_tree_location(id) {
            self.workbench.set_page(PanelPage::GroupTree, page);
        }
    }

    fn handle_canvas_size(&mut self, width: f64, height: f64) {
        if !width.is_finite() || !height.is_finite() || width <= 1.0 || height <= 1.0 {
            return;
        }
        let size = Size::new(width as f32, height as f32);
        let changed = self.canvas_logical_size.is_none_or(|old| {
            (old.width - size.width).abs() > 0.25 || (old.height - size.height).abs() > 0.25
        });
        self.canvas_logical_size = Some(size);
        if changed {
            self.discard_pointer_interaction();
        }

        let awaiting_startup = self.bench.as_ref().is_some_and(|bench| {
            matches!(
                bench.phase,
                BenchPhase::AwaitCanvas { request_seq } if request_seq == self.load_request_seq
            )
        });
        if awaiting_startup {
            if self.bench_window_target_ready() {
                self.begin_startup_projection();
            }
            return;
        }

        if self.scene.is_some() && self.canvas_logical_size.is_some() {
            if self.projection.is_some() && changed {
                self.view_generation = self.view_generation.wrapping_add(1).max(1);
                self.rebuild_projection(self.base_projection_config(), None);
            } else if self.projection.is_none() {
                if self.camera.is_none() {
                    if let Some(scene) = self.scene.as_ref() {
                        if let Ok(camera) = Camera::fit_all(
                            scene.bounds(),
                            topo_render::LogicalSize::new(
                                f64::from(size.width),
                                f64::from(size.height),
                            ),
                            32.0,
                        ) {
                            self.camera = Some(camera);
                        }
                    }
                }
                if self.camera.is_some() {
                    self.rebuild_projection(self.base_projection_config(), None);
                }
            }
        } else if changed {
            self.bump_revision();
            self.sync_model();
        }
    }

    fn handle_window_event(&mut self, id: window::Id, event: window::Event) -> Task<Message> {
        match event {
            window::Event::Opened { size, .. } => {
                self.window_id = Some(id);
                self.content_logical_size = size;
                Task::none()
            }
            window::Event::Resized(size) => {
                self.content_logical_size = size;
                Task::none()
            }
            window::Event::Rescaled(scale_factor) => {
                self.dpi_scale = f64::from(scale_factor);
                if self.scene.is_some() && self.canvas_logical_size.is_some() {
                    self.discard_pointer_interaction();
                    self.view_generation = self.view_generation.wrapping_add(1).max(1);
                    self.rebuild_projection(self.base_projection_config(), None);
                }
                Task::none()
            }
            window::Event::Unfocused => {
                self.cancel_aggregate_click();
                self.modifiers = keyboard::Modifiers::default();
                self.space_down = false;
                let _ = self.cancel_active_pointer_interaction();
                Task::none()
            }
            window::Event::FileDropped(path) => {
                if self.bench.is_some() || self.pending_layout.is_some() {
                    Task::none()
                } else {
                    self.handle_dropped_file(path)
                }
            }
            window::Event::CloseRequested => self.request_close(),
            window::Event::Closed => {
                self.plugin_ui.cancel_run();
                self.abandon_pending_layout();
                self.closing = true;
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn request_close(&mut self) -> Task<Message> {
        if self.closing {
            return Task::none();
        }
        self.plugin_ui.cancel_run();
        if self.pending_layout.is_some() {
            self.cancel_pending_layout();
        }
        if self.pending_replacement.is_some() {
            return Task::none();
        }
        if self.modified && self.bench.is_none() {
            self.plugin_ui.close();
            self.pending_replacement = Some(PendingReplacement {
                destination: PendingDestination::Close,
                error: None,
            });
            self.workbench.close_builtin_dropdown();
            self.workbench.close_shortcuts();
            self.workbench.dismiss_keep_query();
            return Task::none();
        }
        self.close_now()
    }

    fn handle_dropped_file(&mut self, path: PathBuf) -> Task<Message> {
        if self.pending_replacement.is_some() || self.pending_layout.is_some() {
            return Task::none();
        }
        if self.plugin_ui.run_in_progress() {
            let task = self.open_plugin_center_with_error(
                "插件解析正在运行，请等待完成或取消后再拖入其他文件。",
            );
            self.sync_model();
            return task;
        }
        match plugin_ui::route_dropped_path(path) {
            plugin_ui::DropRoute::Standard(path) => self.request_normal_load(path),
            plugin_ui::DropRoute::PluginBundle(path) => {
                if !self.open_plugin_center_for_action() {
                    return Task::none();
                }
                let task = self.plugin_ui.install_bundle_path(&path);
                self.sync_model();
                task
            }
            plugin_ui::DropRoute::Collection(path) => {
                if !self.open_plugin_center_for_action() {
                    return Task::none();
                }
                let label = path.display().to_string();
                let task = self.plugin_ui.begin_input(path, label);
                self.sync_model();
                task.unwrap_or_else(Task::none)
            }
            plugin_ui::DropRoute::Unrecognized(path) => {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map_or_else(|| path.display().to_string(), str::to_owned);
                let task = self.open_plugin_center_with_error(&format!(
                    "无法识别拖入的文件 “{name}”。请拖入 .topo.json、.etplugin、采集目录、.zip 或常见采集文件（如 .csv/.dump）。"
                ));
                self.sync_model();
                task
            }
        }
    }

    fn close_now(&mut self) -> Task<Message> {
        self.plugin_ui.cancel_run();
        if self.closing {
            return Task::none();
        }
        self.closing = true;
        if let Some(id) = self.window_id {
            window::close(id)
        } else {
            iced::exit()
        }
    }

    fn handle_keyboard(&mut self, event: &keyboard::Event) -> Task<Message> {
        self.cancel_aggregate_click();
        if let keyboard::Event::ModifiersChanged(modifiers) = event {
            self.modifiers = *modifiers;
            return Task::none();
        }
        if self.pending_replacement.is_some() {
            if let keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat,
                ..
            } = event
            {
                self.modifiers = *modifiers;
                if !*repeat {
                    if matches!(
                        key.as_ref(),
                        keyboard::Key::Named(keyboard::key::Named::Escape)
                    ) {
                        self.cancel_pending_replacement();
                    } else if modifiers.command() {
                        if let keyboard::Key::Character(character) = key.as_ref() {
                            if character.eq_ignore_ascii_case("s") {
                                return Task::done(Message::SaveAndContinue);
                            }
                        }
                    }
                }
            }
            return Task::none();
        }
        if self.pending_layout.is_some() {
            if let keyboard::Event::KeyPressed {
                key, repeat: false, ..
            } = event
            {
                if matches!(
                    key.as_ref(),
                    keyboard::Key::Named(keyboard::key::Named::Escape)
                ) {
                    return self.handle_escape();
                }
            }
            if matches!(
                event,
                keyboard::Event::KeyReleased { key, .. }
                    if matches!(key.as_ref(), keyboard::Key::Named(keyboard::key::Named::Space))
            ) {
                self.space_down = false;
            }
            return Task::none();
        }
        if self.plugin_ui.is_open() {
            if let keyboard::Event::KeyPressed {
                key, repeat: false, ..
            } = event
            {
                if matches!(
                    key.as_ref(),
                    keyboard::Key::Named(keyboard::key::Named::Escape)
                ) {
                    self.plugin_ui.close();
                }
            }
            return Task::none();
        }
        if self.loading || self.load_error.is_some() {
            if let keyboard::Event::KeyPressed {
                key, repeat: false, ..
            } = event
            {
                if matches!(
                    key.as_ref(),
                    keyboard::Key::Named(keyboard::key::Named::Escape)
                ) {
                    return self.handle_escape();
                }
            }
            if matches!(
                event,
                keyboard::Event::KeyReleased {
                    key,
                    ..
                } if matches!(
                    key.as_ref(),
                    keyboard::Key::Named(keyboard::key::Named::Space)
                )
            ) {
                self.space_down = false;
            }
            return Task::none();
        }
        if workbench::uses_welcome_page(self) && self.workbench.sample_library_open() {
            if let keyboard::Event::KeyPressed {
                key, repeat: false, ..
            } = event
            {
                if matches!(
                    key.as_ref(),
                    keyboard::Key::Named(keyboard::key::Named::Escape)
                ) {
                    self.workbench.close_sample_library();
                }
            }
            return Task::none();
        }
        match event {
            keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat,
                ..
            } => {
                self.modifiers = *modifiers;
                if self.workbench.search_focused {
                    if let Some(action) = search_shortcuts::search_focused_action(event) {
                        return match action {
                            search_shortcuts::SearchFocusedAction::Suppress => Task::none(),
                            search_shortcuts::SearchFocusedAction::Publish(message) => {
                                Task::done(message)
                            }
                        };
                    }
                    match key.as_ref() {
                        keyboard::Key::Named(keyboard::key::Named::Escape) => {
                            self.workbench.dismiss_and_clear();
                        }
                        keyboard::Key::Named(keyboard::key::Named::Enter) => {
                            return self.activate_selected_search_result();
                        }
                        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                            self.workbench.move_search_selection(1);
                        }
                        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
                            self.workbench.move_search_selection(-1);
                        }
                        _ => {}
                    }
                    return Task::none();
                }
                if search_shortcuts::suppresses_repeat_command(event) {
                    return Task::none();
                }
                if modifiers.command() {
                    if let keyboard::Key::Character(character) = key.as_ref() {
                        match character.to_lowercase().as_str() {
                            "a" if !modifiers.shift() => {
                                self.select_all_visible_nodes();
                            }
                            "f" => {
                                self.workbench
                                    .begin_search(self.scene.as_deref(), self.summary.as_ref());
                                return Task::batch([
                                    iced::widget::operation::focus::<Message>(
                                        workbench::SEARCH_INPUT_ID,
                                    ),
                                    iced::widget::operation::select_all::<Message>(
                                        workbench::SEARCH_INPUT_ID,
                                    ),
                                ]);
                            }
                            "o" => return Task::done(Message::OpenFile),
                            "s" => return Task::done(Message::SaveLayout),
                            "z" if modifiers.shift() => {
                                self.redo_geometry();
                            }
                            "z" => self.undo_geometry(),
                            "0" | "1" => {
                                self.zoom_to(1.0, None);
                            }
                            "+" | "=" => {
                                self.zoom_by(1.25);
                            }
                            "-" | "_" => {
                                self.zoom_by(0.8);
                            }
                            _ => {}
                        }
                    }
                    return Task::none();
                }

                match key.as_ref() {
                    keyboard::Key::Named(keyboard::key::Named::Space) if !*repeat => {
                        self.space_down = true;
                    }
                    keyboard::Key::Named(keyboard::key::Named::Escape) if !*repeat => {
                        return self.handle_escape();
                    }
                    keyboard::Key::Character(character) => match character {
                        "f" | "F" => {
                            self.fit_selection_or_all();
                        }
                        "0" => self.zoom_to(1.0, None),
                        "+" | "=" => self.zoom_by(1.25),
                        "-" | "_" => self.zoom_by(0.8),
                        _ => {}
                    },
                    _ => {}
                }
                Task::none()
            }
            keyboard::Event::KeyReleased { key, modifiers, .. } => {
                self.modifiers = *modifiers;
                if matches!(
                    key.as_ref(),
                    keyboard::Key::Named(keyboard::key::Named::Space)
                ) {
                    self.space_down = false;
                }
                Task::none()
            }
            keyboard::Event::ModifiersChanged(_) => unreachable!("handled before match"),
        }
    }

    fn handle_escape(&mut self) -> Task<Message> {
        self.cancel_aggregate_click();
        if self.pending_layout.is_some() {
            self.cancel_pending_layout();
        } else if self.plugin_ui.is_open() {
            self.plugin_ui.close();
        } else if self.workbench.search_focused {
            self.workbench.dismiss_and_clear();
        } else if self.cancel_active_pointer_interaction() {
        } else if self.load_error.is_some() {
            self.load_error = None;
            self.retry_request = None;
        } else if self.loading {
            return Task::none();
        } else if workbench::uses_welcome_page(self) && self.workbench.sample_library_open() {
            self.workbench.close_sample_library();
        } else if self.workbench.filter_panel_open {
            self.workbench.close_filter_panel();
        } else if self.workbench.shortcuts_open {
            self.workbench.close_shortcuts();
        } else if self.workbench.builtin_dropdown_open {
            self.workbench.close_builtin_dropdown();
        } else if self.workbench.view_menu_open {
            self.workbench.close_view_menu();
        } else if self.workbench.diagnostics_open {
            self.workbench.close_diagnostics();
        } else if self.has_temporary_return() {
            return self.return_from_locate();
        } else if self.incident.is_some() {
            self.clear_incident();
        } else if !self.selection.is_none() {
            self.clear_selection();
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
        Task::none()
    }

    fn cancel_active_pointer_interaction(&mut self) -> bool {
        self.cancel_aggregate_click();
        if self.drag.is_some() {
            self.cancel_drag();
            self.pointer = None;
            return true;
        }

        let pan = self.pan_gesture.take();
        let had_marquee = self.marquee.take().is_some();
        let had_candidate = self.drag_candidate.take().is_some();
        if pan.is_none() && !had_marquee && !had_candidate {
            if self.zoom_preview.is_some() {
                self.pointer = None;
                self.hover = Hover::None;
                self.cancel_zoom_preview();
                return true;
            }
            return false;
        }
        let had_zoom_preview = self.zoom_preview.take();

        self.pointer = None;
        self.hover = Hover::None;
        if let Some(pan) = pan {
            self.camera = Some(pan.start_camera);
            self.view_generation = self.view_generation.wrapping_add(1).max(1);
            self.rebuild_projection(self.base_projection_config(), None);
        } else if let Some(preview) = had_zoom_preview {
            self.camera = Some(preview.base_camera);
            self.view_generation = self.view_generation.wrapping_add(1).max(1);
            self.rebuild_projection(self.base_projection_config(), None);
        } else {
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
        true
    }

    fn handle_canvas_event(&mut self, event: CanvasEvent) {
        match event {
            CanvasEvent::PointerMoved { x, y } => {
                self.handle_pointer_move(LogicalPoint::new(x, y));
            }
            CanvasEvent::PointerMovedOutside { x, y } => {
                self.cancel_aggregate_click();
                self.handle_pointer_move(LogicalPoint::new(x, y));
            }
            CanvasEvent::PointerLeft => {
                self.cancel_aggregate_click();
                if self.drag.is_none()
                    && self.drag_candidate.is_none()
                    && self.marquee.is_none()
                    && self.pan_gesture.is_none()
                {
                    self.pointer = None;
                }
                if self.drag.is_none()
                    && self.marquee.is_none()
                    && self.pan_gesture.is_none()
                    && !self.hover.is_none()
                {
                    self.hover = Hover::None;
                    self.rebuild_labels();
                    self.bump_revision();
                    self.sync_model();
                }
            }
            CanvasEvent::ButtonPressed { button, x, y } => {
                self.handle_pointer_press(LogicalPoint::new(x, y), button);
            }
            CanvasEvent::ButtonReleased { button, x, y } => {
                self.handle_pointer_release(LogicalPoint::new(x, y), button);
            }
            CanvasEvent::ButtonReleasedOutside { button, x, y } => {
                self.cancel_aggregate_click();
                self.handle_pointer_release(LogicalPoint::new(x, y), button);
            }
            CanvasEvent::Wheel {
                x,
                y,
                delta_x,
                delta_y,
                pixels,
            } => {
                self.handle_wheel_zoom(x, y, delta_x, delta_y, pixels);
            }
        }
    }

    fn handle_pointer_move(&mut self, pointer: LogicalPoint) {
        self.pointer = Some(pointer);
        self.aggregate_click_tracker.cancel_if_pressed_away(pointer);
        if let Some(pan) = self.pan_gesture.as_mut() {
            let dx = pointer.x - pan.start_pointer.x;
            let dy = pointer.y - pan.start_pointer.y;
            if dx.abs() > 0.5 || dy.abs() > 0.5 {
                pan.moved = true;
            }
            let zoom = pan.start_camera.zoom;
            let camera = Camera::new(
                WorldPoint::new(
                    pan.start_camera.center_world.x - dx / zoom,
                    pan.start_camera.center_world.y - dy / zoom,
                ),
                zoom,
            )
            .ok();
            if let Some(camera) = camera {
                if self.camera != Some(camera) {
                    self.camera = Some(camera);
                    self.view_generation = self.view_generation.wrapping_add(1).max(1);
                    self.rebuild_projection(self.base_projection_config(), None);
                }
            }
            return;
        }

        if let Some(marquee) = self.marquee.as_mut() {
            marquee.update(pointer);
            let active = marquee.active;
            if active {
                self.filter_labels_for_gesture();
                self.bump_revision();
                self.sync_model();
            }
            return;
        }

        if let Some(candidate) = self.drag_candidate.as_ref() {
            let distance = pointer_distance(candidate_start_pointer(candidate), pointer);
            if distance > 4.0 {
                self.begin_drag_from_candidate(pointer);
                return;
            }
            return;
        }

        if let Some(drag) = self.drag.as_mut() {
            let Some(projection) = self.projection.as_ref() else {
                return;
            };
            let zoom = projection.camera().zoom;
            let delta = WorldPoint::new(
                (pointer.x - drag.start_pointer.x) / zoom,
                (pointer.y - drag.start_pointer.y) / zoom,
            );
            if drag.delta_world != delta {
                drag.delta_world = delta;
                self.bump_revision();
                self.sync_model();
            }
            return;
        }

        if self.zoom_preview.is_some() || self.projection.is_none() {
            return;
        }
        let hit = self
            .scene
            .as_ref()
            .zip(self.projection.as_ref())
            .and_then(|(scene, projection)| pick_at_default(scene, projection, pointer));
        let hover = hit
            .zip(self.projection.as_ref())
            .map(|(hit, projection)| hover_from_pick(hit, projection))
            .unwrap_or(Hover::None);
        if hover != self.hover {
            self.hover = hover;
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
    }

    fn handle_pointer_press(&mut self, pointer: LogicalPoint, button: mouse::Button) {
        self.pointer = Some(pointer);
        if button == mouse::Button::Middle
            || self.space_down
            || (button == mouse::Button::Left && self.workbench.canvas_tool.is_pan())
        {
            self.cancel_aggregate_click();
            self.start_pan(pointer, button, false);
            return;
        }
        if button != mouse::Button::Left || self.drag.is_some() || self.zoom_preview.is_some() {
            self.cancel_aggregate_click();
            return;
        }
        let edit_mode = MarqueeMode::from_modifiers(self.modifiers);
        if !self.modifiers.is_empty() {
            self.cancel_aggregate_click();
        }
        if let Some(group) = self.hit_group_title(pointer) {
            self.cancel_aggregate_click();
            if edit_mode != MarqueeMode::Replace {
                self.apply_group_selection_hits(&group, edit_mode);
                self.drag_candidate = None;
                self.marquee = None;
                self.rebuild_labels();
                self.bump_revision();
                self.sync_model();
                return;
            }
            self.replace_selection(Selection::Group {
                id: group.id.clone(),
                name: group.name.clone(),
                member_ids: group.member_ids.clone(),
            });
            let start_positions = self.group_start_positions(&group.member_ids);
            self.drag_candidate = (!start_positions.is_empty()).then_some(DragCandidate::Group {
                group_id: group.id,
                start_pointer: pointer,
                start_positions,
            });
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
            return;
        }

        let hit = self
            .scene
            .as_ref()
            .zip(self.projection.as_ref())
            .and_then(|(scene, projection)| pick_at_default(scene, projection, pointer));
        match hit {
            Some(PickHit::Node(node)) => {
                self.cancel_aggregate_click();
                if edit_mode == MarqueeMode::Replace {
                    let preserve_multi = matches!(
                        &self.selection,
                        Selection::Nodes { ids }
                            if ids.len() > 1 && ids.iter().any(|id| id == &node.node_id)
                    );
                    if preserve_multi {
                        let start_positions = self.selected_start_positions(Some(&node.node_id));
                        self.drag_candidate = Some(DragCandidate::Nodes {
                            node_id: node.node_id,
                            start_pointer: pointer,
                            start_positions,
                            collapse_to_single: true,
                        });
                    } else {
                        self.replace_selection(Selection::Node {
                            id: node.node_id.clone(),
                        });
                        self.drag_candidate = Some(DragCandidate::Node {
                            node_id: node.node_id,
                            start_pointer: pointer,
                            start_position: node.position_world,
                        });
                    }
                } else {
                    let hit = [node.node_id.clone()];
                    self.apply_node_selection_hits(&hit, edit_mode, true);
                    let still_selected = selection::selection_node_ids(&self.selection)
                        .iter()
                        .any(|id| *id == node.node_id);
                    self.drag_candidate = still_selected.then(|| {
                        let start_positions = self.selected_start_positions(Some(&node.node_id));
                        DragCandidate::Nodes {
                            node_id: node.node_id,
                            start_pointer: pointer,
                            start_positions,
                            collapse_to_single: false,
                        }
                    });
                }
                self.marquee = None;
                self.rebuild_labels();
                self.bump_revision();
                self.sync_model();
            }
            Some(PickHit::Aggregate(aggregate)) => {
                if edit_mode == MarqueeMode::Replace && self.modifiers.is_empty() {
                    self.record_aggregate_click_press(pointer, &aggregate, Instant::now());
                    self.replace_selection(Selection::Aggregate {
                        key: aggregate.key,
                        member_ids: aggregate.member_ids,
                        center_world: aggregate.center_world,
                    });
                } else {
                    self.cancel_aggregate_click();
                    self.apply_node_selection_hits(&aggregate.member_ids, edit_mode, true);
                }
                self.drag_candidate = None;
                self.marquee = None;
                self.rebuild_labels();
                self.bump_revision();
                self.sync_model();
            }
            Some(PickHit::Link(link)) => {
                self.cancel_aggregate_click();
                self.replace_selection(Selection::Link { id: link.link_id });
                self.drag_candidate = None;
                self.marquee = None;
                self.rebuild_labels();
                self.bump_revision();
                self.sync_model();
            }
            Some(PickHit::Port(port)) => {
                self.cancel_aggregate_click();
                let world_position = self
                    .projection
                    .as_ref()
                    .map(|projection| projection.logical_to_world(port.position_logical))
                    .unwrap_or(WorldPoint::new(0.0, 0.0));
                self.replace_selection(Selection::Port {
                    id: port.port_id,
                    node_id: port.node_id,
                    world_position,
                });
                self.drag_candidate = None;
                self.marquee = None;
                self.rebuild_labels();
                self.bump_revision();
                self.sync_model();
            }
            None => {
                self.cancel_aggregate_click();
                self.drag_candidate = None;
                self.hover = Hover::None;
                self.marquee = Some(SelectionMarquee {
                    start: pointer,
                    current: pointer,
                    active: false,
                    mode: edit_mode,
                });
                self.bump_revision();
                self.sync_model();
            }
        }
    }

    fn handle_pointer_release(&mut self, pointer: LogicalPoint, button: mouse::Button) {
        if let Some(pan) = self.pan_gesture.as_ref() {
            if pan.button == button {
                self.cancel_aggregate_click();
                let pan = self.pan_gesture.take().expect("pan gesture checked above");
                if !pan.moved && pan.clear_on_click && !self.selection.is_none() {
                    self.clear_selection();
                }
                self.rebuild_labels();
                self.bump_revision();
                self.sync_model();
                return;
            }
        }
        if button != mouse::Button::Left {
            self.cancel_aggregate_click();
            return;
        }
        if let Some(mut marquee) = self.marquee.take() {
            self.cancel_aggregate_click();
            marquee.update(pointer);
            if marquee.active {
                self.apply_marquee_selection(marquee);
            } else if marquee.mode == MarqueeMode::Replace {
                self.clear_selection();
            }
            self.hover = Hover::None;
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
            return;
        }
        if self.drag.is_some() {
            self.cancel_aggregate_click();
            self.finish_drag(pointer);
            return;
        }
        if self.finish_aggregate_click_release(pointer, Instant::now()) {
            self.drag_candidate = None;
            return;
        }
        if let Some(DragCandidate::Nodes {
            node_id,
            collapse_to_single: true,
            ..
        }) = self.drag_candidate.take()
        {
            self.replace_selection(Selection::Node { id: node_id });
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        } else {
            self.drag_candidate = None;
        }
    }

    fn start_pan(&mut self, pointer: LogicalPoint, button: mouse::Button, clear_on_click: bool) {
        self.cancel_aggregate_click();
        self.finish_current_zoom_preview();
        let Some(camera) = self.camera else {
            return;
        };
        self.drag_candidate = None;
        self.marquee = None;
        self.pan_gesture = Some(PanGesture {
            button,
            start_pointer: pointer,
            start_camera: camera,
            moved: false,
            clear_on_click,
        });
        self.filter_labels_for_gesture();
        self.bump_revision();
        self.sync_model();
    }

    fn begin_drag_from_candidate(&mut self, pointer: LogicalPoint) {
        self.cancel_aggregate_click();
        let Some(candidate) = self.drag_candidate.take() else {
            return;
        };
        let Some(projection) = self.projection.clone() else {
            return;
        };
        let Some(scene) = self.scene.clone() else {
            return;
        };
        let (group_id, start_positions, start_pointer) = match candidate {
            DragCandidate::Node {
                node_id,
                start_pointer,
                start_position,
            } => {
                let Some(index) = scene.node_index(&node_id) else {
                    return;
                };
                (None, vec![(index, start_position)], start_pointer)
            }
            DragCandidate::Nodes {
                start_pointer,
                start_positions,
                ..
            } => (None, start_positions, start_pointer),
            DragCandidate::Group {
                group_id,
                start_pointer,
                start_positions,
            } => (Some(group_id), start_positions, start_pointer),
        };
        let mut moving_nodes = start_positions
            .iter()
            .map(|(index, _)| *index)
            .collect::<Vec<_>>();
        moving_nodes.sort_unstable();
        let moving_set = moving_nodes.iter().copied().collect::<HashSet<_>>();
        let mut moving_links = Vec::new();
        for (link_index, edge) in scene.network_index().link_edges.iter().enumerate() {
            if moving_set.contains(&edge.source_node) || moving_set.contains(&edge.target_node) {
                moving_links.push(link_index as LinkIndex);
            }
        }
        moving_links.sort_unstable();
        moving_links.dedup();
        let affected_tiles =
            self.affected_tiles_for_nodes(&scene, &projection, &moving_nodes, &moving_links);
        let moving_ids = start_positions
            .iter()
            .filter_map(|(index, _)| scene.snapshot().nodes.get(*index as usize))
            .map(|node| node.id.clone())
            .collect::<Vec<_>>();
        let zoom = projection.camera().zoom;
        let delta_world = WorldPoint::new(
            (pointer.x - start_pointer.x) / zoom,
            (pointer.y - start_pointer.y) / zoom,
        );
        self.drag = Some(DragState {
            group_id,
            start_pointer,
            start_positions,
            moving_nodes,
            moving_links,
            delta_world,
        });
        let mut config = self.base_projection_config();
        config.drag_excluded_nodes = moving_ids;
        self.rebuild_projection_for_drag(config, Some(&affected_tiles));
        self.bump_revision();
        self.sync_model();
    }

    fn affected_tiles_for_nodes(
        &self,
        scene: &Scene,
        projection: &Projection,
        moving_nodes: &[NodeIndex],
        moving_links: &[LinkIndex],
    ) -> HashSet<TileCoord> {
        let mut tiles = HashSet::new();
        for &node in moving_nodes {
            if let Some(bounds) = scene.node_bounds(node) {
                tiles.extend(projection.tiles_for_world_rect(bounds));
            }
        }
        for &link in moving_links {
            if let Some(geometry) = scene.link_geometry(link) {
                tiles.extend(projection.tiles_for_world_rect(geometry.bounds));
            }
        }
        tiles
    }

    fn finish_drag(&mut self, pointer: LogicalPoint) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let Some(projection) = self.projection.clone() else {
            return;
        };
        let zoom = projection.camera().zoom;
        drag.delta_world = WorldPoint::new(
            (pointer.x - drag.start_pointer.x) / zoom,
            (pointer.y - drag.start_pointer.y) / zoom,
        );
        let updates = drag
            .start_positions
            .iter()
            .map(|(index, start)| {
                (
                    *index,
                    WorldPoint::new(start.x + drag.delta_world.x, start.y + drag.delta_world.y),
                )
            })
            .collect::<Vec<_>>();
        let before_snapshot = self.geometry_snapshot();
        let geometry_changed = self.scene.as_ref().is_some_and(|scene| {
            updates.iter().any(|(index, next)| {
                scene
                    .node_position(*index)
                    .is_some_and(|previous| previous != *next)
            })
        });
        self.tile_pool.cancel_all();
        let report = if let Some(scene) = self.scene.as_mut() {
            let scene = Arc::make_mut(scene);
            match scene.update_positions(&updates) {
                Ok(report) => report,
                Err(error) => {
                    eprintln!("desktop: 更新位置失败: {error}");
                    self.view_generation = self.view_generation.wrapping_add(1).max(1);
                    self.rebuild_projection(self.base_projection_config(), None);
                    return;
                }
            }
        } else {
            return;
        };
        if geometry_changed {
            if let Some(snapshot) = before_snapshot {
                self.record_geometry_snapshot(snapshot);
            }
            self.edit_version = self.edit_version.wrapping_add(1).max(1);
            self.refresh_modified();
            let (moved_hidden, selected_hidden) = self.selected_hidden_counts();
            let skipped_hidden = selected_hidden.saturating_sub(moved_hidden);
            let hidden_note = match (moved_hidden, skipped_hidden) {
                (0, 0) => String::new(),
                (0, skipped) => format!("（另有 {skipped} 个隐藏成员未移动）"),
                (moved, 0) => format!("（含 {moved} 个隐藏成员）"),
                (moved, skipped) => {
                    format!("（含 {moved} 个隐藏成员，另有 {skipped} 个隐藏成员未移动）")
                }
            };
            self.notice = Some(WorkbenchNotice {
                text: format!(
                    "已移动 {} 个网元{hidden_note} · {}",
                    drag.start_positions.len(),
                    ui::shortcut_labels().undo_hint
                ),
                tone: NoticeTone::Success,
            });
        }
        self.last_drag_report = Some(report.clone());
        let final_projection = self.camera.and_then(|camera| {
            let size = self.canvas_logical_size?;
            let viewport = Viewport::new(
                f64::from(size.width),
                f64::from(size.height),
                self.dpi_scale,
            )
            .ok()?;
            let mut config = self.base_projection_config();
            config.view_generation = self.view_generation;
            self.projection_sequence = self.projection_sequence.wrapping_add(1).max(1);
            config.projection_sequence = self.projection_sequence;
            let scene = self.scene.as_ref()?;
            Projection::new(scene, camera, viewport, config, &|| false)
                .ok()
                .map(Arc::new)
        });
        if let Some(final_projection) = final_projection {
            self.tile_cache
                .invalidate_world_rects(&final_projection, &report.dirty_world_bounds);
            self.zoom_preview = None;
            self.projection_generation = self.projection_generation.wrapping_add(1).max(1);
            self.projection = Some(final_projection);
            self.reconcile_transient_selection();
            self.tiles.clear();
            self.visible_tile_keys = None;
            self.request_visible_tiles(None);
            self.rebuild_groups();
            self.rebuild_labels();
        }
        self.drag_candidate = None;
        self.bump_revision();
        self.sync_model();
    }

    fn cancel_drag(&mut self) {
        if self.drag.take().is_none() {
            return;
        }
        self.drag_candidate = None;
        self.marquee = None;
        self.pointer = None;
        self.hover = Hover::None;
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        self.rebuild_projection(self.base_projection_config(), None);
    }

    fn handle_wheel_zoom(&mut self, x: f64, y: f64, delta_x: f32, delta_y: f32, pixels: bool) {
        let delta = if delta_y.abs() > 0.001 {
            f64::from(delta_y)
        } else {
            f64::from(delta_x)
        };
        if delta.abs() < 0.001 {
            return;
        }
        let factor = if pixels {
            2.0_f64.powf(-delta / 240.0)
        } else {
            1.15_f64.powf(-delta)
        };
        self.update_zoom_preview(factor, LogicalPoint::new(x, y), true);
    }

    fn update_zoom_preview(
        &mut self,
        factor_or_zoom: f64,
        anchor: LogicalPoint,
        factor_is_relative: bool,
    ) {
        if self.drag.is_some() {
            return;
        }
        if self
            .zoom_preview
            .as_ref()
            .is_some_and(|preview| !self.zoom_preview_matches(preview))
        {
            self.zoom_preview = None;
        }
        let Some(base_projection) = self.projection.clone() else {
            return;
        };
        let Some(base_camera) = self.camera else {
            return;
        };
        self.pan_gesture = None;
        self.drag_candidate = None;
        self.marquee = None;
        let viewport_size = base_projection.viewport().logical_size();
        let current = self
            .zoom_preview
            .as_ref()
            .map_or(base_camera, |preview| preview.current_camera);
        let new_zoom = if factor_is_relative {
            clamp_zoom(current.zoom * factor_or_zoom)
        } else {
            clamp_zoom(factor_or_zoom)
        };
        let new_center = anchor_zoom_center(
            current.center_world,
            current.zoom,
            new_zoom,
            viewport_size,
            WorldPoint::new(anchor.x, anchor.y),
        );
        let Ok(new_camera) = Camera::new(new_center, new_zoom) else {
            return;
        };
        if (new_camera.zoom - current.zoom).abs() < 1.0e-12
            && new_camera.center_world == current.center_world
        {
            return;
        }
        let deadline = Instant::now() + Duration::from_millis(180);
        match self.zoom_preview.as_mut() {
            Some(preview) => {
                preview.current_camera = new_camera;
                preview.deadline = deadline;
                preview.auto_commit = factor_is_relative;
            }
            None => {
                self.zoom_preview = Some(ZoomPreview {
                    base_camera,
                    base_projection,
                    current_camera: new_camera,
                    deadline,
                    auto_commit: factor_is_relative,
                });
            }
        }
        self.filter_labels_for_gesture();
        self.camera = Some(new_camera);
        self.bump_revision();
        self.sync_model();
    }

    fn finish_zoom_preview(&mut self) {
        let Some(preview) = self.zoom_preview.take() else {
            return;
        };
        self.camera = Some(preview.current_camera);
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        self.rebuild_projection(self.base_projection_config(), None);
    }

    fn zoom_preview_matches(&self, preview: &ZoomPreview) -> bool {
        self.camera == Some(preview.current_camera)
            && self
                .projection
                .as_ref()
                .is_some_and(|projection| Arc::ptr_eq(projection, &preview.base_projection))
    }

    fn finish_current_zoom_preview(&mut self) -> bool {
        let Some(preview) = self.zoom_preview.as_ref() else {
            return false;
        };
        if !self.zoom_preview_matches(preview) {
            self.zoom_preview = None;
            return false;
        }
        self.finish_zoom_preview();
        true
    }

    fn finish_due_zoom_preview(&mut self, now: Instant) -> bool {
        let due = self
            .zoom_preview
            .as_ref()
            .is_some_and(|preview| preview.auto_commit && now >= preview.deadline);
        due && self.finish_current_zoom_preview()
    }

    fn cancel_zoom_preview(&mut self) {
        let Some(preview) = self.zoom_preview.take() else {
            return;
        };
        self.camera = Some(preview.base_camera);
        self.pointer = None;
        self.hover = Hover::None;
        self.rebuild_labels();
        self.bump_revision();
        self.sync_model();
    }

    fn zoom_to(&mut self, zoom: f64, anchor: Option<LogicalPoint>) {
        let Some(projection) = self.projection.clone() else {
            return;
        };
        let Some(camera) = self.camera else {
            return;
        };
        let anchor = anchor.unwrap_or_else(|| {
            let size = projection.viewport().logical_size();
            LogicalPoint::new(size.width * 0.5, size.height * 0.5)
        });
        let new_zoom = clamp_zoom(zoom);
        let new_center = anchor_zoom_center(
            camera.center_world,
            camera.zoom,
            new_zoom,
            projection.viewport().logical_size(),
            WorldPoint::new(anchor.x, anchor.y),
        );
        if let Ok(camera) = Camera::new(new_center, new_zoom) {
            self.zoom_preview = None;
            let _ = self.discard_pointer_interaction();
            self.camera = Some(camera);
            self.view_generation = self.view_generation.wrapping_add(1).max(1);
            self.rebuild_projection(self.base_projection_config(), None);
        }
    }

    fn zoom_by(&mut self, factor: f64) {
        let Some(camera) = self.camera else {
            return;
        };
        self.zoom_to(clamp_zoom(camera.zoom * factor), None);
    }

    fn fit_all(&mut self) {
        let (Some(scene), Some(size)) = (self.scene.as_ref(), self.canvas_logical_size) else {
            return;
        };
        let Ok(camera) = Camera::fit_all(
            scene.bounds(),
            topo_render::LogicalSize::new(f64::from(size.width), f64::from(size.height)),
            72.0,
        ) else {
            return;
        };
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        self.camera = Some(camera);
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        self.rebuild_projection(self.base_projection_config(), None);
    }

    fn fit_incident_scope(&mut self) -> bool {
        let (Some(scene), Some(incident), Some(size)) = (
            self.scene.clone(),
            self.incident.as_ref(),
            self.canvas_logical_size,
        ) else {
            return false;
        };
        let mut bounds = WorldRect::empty();
        for &node in &incident.analysis.affected_nodes {
            if let Some(node_bounds) = scene.node_bounds(node) {
                bounds = bounds.union(node_bounds);
            }
        }
        for &link in &incident.analysis.affected_links {
            let Some(link_record) = scene.snapshot().links.get(link as usize) else {
                continue;
            };
            if !incident.analysis.layers.contains(link_record.layer) {
                continue;
            }
            if let Some(geometry) = scene.link_geometry(link) {
                bounds = bounds.union(geometry.bounds);
            }
        }
        if bounds.is_empty() {
            return false;
        }
        let Ok(mut camera) = Camera::fit_all(
            bounds,
            topo_render::LogicalSize::new(f64::from(size.width), f64::from(size.height)),
            72.0,
        ) else {
            return false;
        };
        if camera.zoom > 2.0 {
            camera = Camera::new(bounds.center(), 2.0).unwrap_or(camera);
        }
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        self.camera = Some(camera);
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        self.rebuild_projection(self.base_projection_config(), None);
        true
    }

    fn selection_focus_target(&self) -> Option<FocusTarget> {
        match &self.selection {
            Selection::Node { id } => Some(FocusTarget::Node(id.clone())),
            Selection::Link { id } => Some(FocusTarget::Link(id.clone())),
            Selection::Port { id, .. } => Some(FocusTarget::Port(id.clone())),
            Selection::Group { id, .. } => Some(FocusTarget::Group(id.clone())),
            Selection::None | Selection::Nodes { .. } | Selection::Aggregate { .. } => None,
        }
    }

    fn incident_source_visible(&self, source: &IncidentSource) -> bool {
        let Some(scene) = self.scene.as_ref() else {
            return false;
        };
        match source {
            IncidentSource::Node(id) => scene
                .node_index(id)
                .and_then(|index| scene.snapshot().nodes.get(index as usize))
                .is_some_and(|node| node.layers.bits() & self.layers.bits() != 0),
            IncidentSource::Link(id) => scene.link_index(id).is_some_and(|index| {
                link_visible_in_layers(scene, index, self.layers, self.link_plane.as_deref())
            }),
        }
    }

    fn reconcile_incident_with_filters(&mut self) {
        if self
            .incident
            .as_ref()
            .is_some_and(|incident| !self.incident_source_visible(&incident.source))
        {
            self.incident = None;
            self.workbench.reset_incident_pages();
        } else if self.incident.is_some() {
            self.recompute_incident();
        }
    }

    fn recompute_incident(&mut self) {
        let Some(state) = self.incident.as_ref() else {
            return;
        };
        let source = state.source.clone();
        let radius = state.radius;
        let direction = state.direction;
        let Some(scene) = self.scene.as_ref() else {
            return;
        };
        let analysis = IncidentAnalysis::compute_filtered(
            scene,
            source,
            radius,
            direction,
            self.layers,
            self.link_plane.as_deref(),
        )
        .map(Arc::new);
        if let Some(analysis) = analysis {
            if let Some(state) = self.incident.as_mut() {
                state.analysis = analysis;
            }
        } else {
            self.incident = None;
            self.workbench.reset_incident_pages();
        }
        self.bump_revision();
        self.sync_model();
    }

    fn set_incident_source(&mut self, source: IncidentSource) {
        self.clear_incident_hop_returns();
        if !self.incident_source_visible(&source) {
            self.right_tab = RightTab::Incident;
            return;
        }
        let source_changed = self
            .incident
            .as_ref()
            .is_none_or(|incident| incident.source != source);
        let radius = self.incident.as_ref().map_or(1, |incident| incident.radius);
        let direction = self
            .incident
            .as_ref()
            .map_or(IncidentDirection::Both, |incident| incident.direction);
        let Some(scene) = self.scene.as_ref() else {
            return;
        };
        let Some(analysis) = IncidentAnalysis::compute_filtered(
            scene,
            source.clone(),
            radius,
            direction,
            self.layers,
            self.link_plane.as_deref(),
        ) else {
            return;
        };
        if source_changed {
            self.workbench.reset_incident_pages();
        }
        self.incident = Some(IncidentState {
            source,
            radius,
            direction,
            analysis: Arc::new(analysis),
        });
        self.right_tab = RightTab::Incident;
        if !self.fit_incident_scope() {
            self.bump_revision();
            self.sync_model();
        }
    }

    fn show_incident_link_basis(&mut self, link_id: &str) -> bool {
        let Some(scene) = self.scene.as_deref() else {
            return false;
        };
        let Some(link_index) = scene.link_index(link_id) else {
            return false;
        };
        let Some(incident) = self.incident.as_ref() else {
            return false;
        };
        if !incident.analysis.has_support_basis(link_index) {
            return false;
        }
        self.replace_selection(Selection::Link {
            id: link_id.to_owned(),
        });
        self.rebuild_labels();
        self.bump_revision();
        self.sync_model();
        true
    }

    fn set_incident_from_selection(&mut self) {
        let source = match &self.selection {
            Selection::Node { id } => Some(IncidentSource::Node(id.clone())),
            Selection::Link { id } => Some(IncidentSource::Link(id.clone())),
            _ => None,
        };
        self.right_tab = RightTab::Incident;
        if let Some(source) = source {
            self.set_incident_source(source);
        }
    }

    fn set_incident_from_target(&mut self, target: &FocusTarget) {
        let source = match target {
            FocusTarget::Node(id) => Some(IncidentSource::Node(id.clone())),
            FocusTarget::Link(id) => Some(IncidentSource::Link(id.clone())),
            _ => None,
        };
        let Some(source) = source else {
            return;
        };
        let _ = self.locate_focus_target(target);
        self.set_incident_source(source);
    }

    fn set_incident_radius(&mut self, radius: u8) {
        let radius = radius.clamp(1, 8);
        self.clear_incident_hop_returns();
        if let Some(incident) = self.incident.as_mut() {
            if incident.radius == radius {
                return;
            }
            incident.radius = radius;
        } else {
            return;
        }
        self.workbench.reset_incident_pages();
        self.recompute_incident();
    }

    fn set_incident_direction(&mut self, direction: IncidentDirection) {
        self.clear_incident_hop_returns();
        if let Some(incident) = self.incident.as_mut() {
            if incident.direction == direction {
                return;
            }
            incident.direction = direction;
        } else {
            return;
        }
        self.workbench.reset_incident_pages();
        self.recompute_incident();
    }

    fn clear_incident(&mut self) {
        self.clear_incident_hop_returns();
        if self.incident.take().is_some() {
            self.workbench.reset_incident_pages();
            self.bump_revision();
            self.sync_model();
        }
    }

    fn activate_selected_search_result(&mut self) -> Task<Message> {
        if let Some(index) = self.workbench.selected_search_index() {
            self.activate_search_result(index)
        } else {
            Task::none()
        }
    }

    fn activate_search_result(&mut self, index: usize) -> Task<Message> {
        if let Some(target) = self.workbench.take_search_target(index) {
            self.locate_focus_target(&target)
        } else {
            Task::none()
        }
    }

    fn focus_target_visible_in_layers(
        &self,
        scene: &Scene,
        layers: LayerMask,
        target: &FocusTarget,
    ) -> bool {
        let snapshot = scene.snapshot();
        match target {
            FocusTarget::Node(id) => scene
                .node_index(id)
                .and_then(|index| snapshot.nodes.get(index as usize))
                .is_some_and(|node| node.layers.bits() & layers.bits() != 0),
            FocusTarget::Link(id) => scene
                .link_index(id)
                .and_then(|index| snapshot.links.get(index as usize))
                .is_some_and(|link| layers.contains(link.layer)),
            FocusTarget::Port(id) => scene
                .port_index(id)
                .and_then(|index| snapshot.ports.get(index as usize))
                .and_then(|port| scene.node_index(&port.node_id))
                .and_then(|index| snapshot.nodes.get(index as usize))
                .is_some_and(|node| node.layers.bits() & layers.bits() != 0),
            FocusTarget::Group(id) => {
                snapshot.groups.iter().any(|group| group.id == *id) && {
                    let members = group_descendant_node_indices(snapshot, id);
                    members.is_empty()
                        || members.into_iter().any(|index| {
                            snapshot
                                .nodes
                                .get(index)
                                .is_some_and(|node| node.layers.bits() & layers.bits() != 0)
                        })
                }
            }
        }
    }

    fn focus_target_filter_hidden(&self, scene: &Scene, target: &FocusTarget) -> (bool, bool) {
        let hidden_in_layers = match target {
            FocusTarget::Link(id) => scene
                .link_index(id)
                .is_none_or(|index| !link_visible_in_layers(scene, index, self.layers, None)),
            _ => !self.focus_target_visible_in_layers(scene, self.layers, target),
        };
        let hidden_in_plane = match target {
            FocusTarget::Link(id) => {
                let Some(plane) = self.link_plane.as_deref() else {
                    return (hidden_in_layers, false);
                };
                scene.link_index(id).is_none_or(|index| {
                    !link_visible_in_layers(
                        scene,
                        index,
                        ViewMode::Comprehensive.layer_mask(),
                        Some(plane),
                    )
                })
            }
            _ => false,
        };
        (hidden_in_layers, hidden_in_plane)
    }

    fn locate_focus_target(&mut self, target: &FocusTarget) -> Task<Message> {
        self.locate_focus_target_with_return(target, false)
    }

    fn locate_focus_target_with_return(
        &mut self,
        target: &FocusTarget,
        preserve_incident_hop_return: bool,
    ) -> Task<Message> {
        if !preserve_incident_hop_return {
            self.clear_incident_hop_returns();
        }
        let Some(scene) = self.scene.clone() else {
            return Task::none();
        };
        let (hidden_in_current_layer, hidden_in_current_plane) =
            self.focus_target_filter_hidden(&scene, target);
        let hidden_by_filter = hidden_in_current_layer || hidden_in_current_plane;
        let mut group_reveal_id = None;
        let (selection, world) = match target {
            FocusTarget::Node(id) => {
                let Some(index) = scene.node_index(id) else {
                    return Task::none();
                };
                let Some(position) = scene.node_position(index) else {
                    return Task::none();
                };
                (Selection::Node { id: id.clone() }, Some(position))
            }
            FocusTarget::Link(id) => {
                let Some(geometry) = scene.link_geometry_by_id(id) else {
                    return Task::none();
                };
                let Some(point) = polyline_midpoint(&geometry.points) else {
                    return Task::none();
                };
                (Selection::Link { id: id.clone() }, Some(point))
            }
            FocusTarget::Group(id) => {
                let Some(group) = scene.snapshot().groups.iter().find(|group| group.id == *id)
                else {
                    return Task::none();
                };
                group_reveal_id = Some(id.clone());
                let member_ids = group_descendant_node_indices(scene.snapshot(), id)
                    .into_iter()
                    .map(|index| scene.snapshot().nodes[index].id.clone())
                    .collect::<Vec<_>>();
                let world = if member_ids.is_empty() {
                    None
                } else {
                    let Some(box_bounds) = self.group_list.iter().find(|group| group.id == *id)
                    else {
                        return Task::none();
                    };
                    Some(box_bounds.bounds_world.center())
                };
                let selection = Selection::Group {
                    id: group.id.clone(),
                    name: group.name.clone(),
                    member_ids,
                };
                (selection, world)
            }
            FocusTarget::Port(id) => {
                let snapshot = scene.snapshot();
                let Some(port) = scene
                    .port_index(id)
                    .and_then(|index| snapshot.ports.get(index as usize))
                else {
                    return Task::none();
                };
                let Some(node_index) = scene.node_index(&port.node_id) else {
                    return Task::none();
                };
                let Some(position) = scene.node_position(node_index) else {
                    return Task::none();
                };
                (
                    Selection::Port {
                        id: port.id.clone(),
                        node_id: port.node_id.clone(),
                        world_position: position,
                    },
                    Some(position),
                )
            }
        };
        let group_tree_reveal = group_reveal_id
            .as_deref()
            .is_some_and(|id| self.group_tree_reveal_requires_return(id));
        if (hidden_by_filter || group_tree_reveal) && !preserve_incident_hop_return {
            let previous = self.capture_reveal_return(TemporaryReturnKind::Locate);
            self.push_temporary_return(previous);
        }
        // Keep the preview camera for either the target projection or the return
        // snapshot, and leave the preview without rebuilding its obsolete projection.
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        if hidden_in_current_layer {
            self.view_mode = ViewMode::Comprehensive;
            self.layers = self.view_mode.layer_mask();
            self.hover = Hover::None;
        }
        if hidden_in_current_plane {
            self.link_plane = None;
            self.hover = Hover::None;
        }
        if hidden_by_filter {
            self.tile_pool.cancel_all();
            self.view_generation = self.view_generation.wrapping_add(1).max(1);
            if self.incident.is_some() {
                self.recompute_incident();
            }
        }
        self.replace_selection(selection);
        let reveal_task = group_reveal_id
            .as_deref()
            .map_or_else(Task::none, |id| self.reveal_group_in_tree(id));
        if hidden_in_current_layer && hidden_in_current_plane {
            self.notice = Some(WorkbenchNotice {
                text: "已临时解除图层与平面筛选并定位 · Esc 返回".to_owned(),
                tone: NoticeTone::Neutral,
            });
        } else if hidden_in_current_layer {
            self.notice = Some(WorkbenchNotice {
                text: "已跨图层定位并切换到综合视图 · Esc 返回".to_owned(),
                tone: NoticeTone::Neutral,
            });
        } else if hidden_in_current_plane {
            self.notice = Some(WorkbenchNotice {
                text: "已临时解除平面筛选并定位 · Esc 返回".to_owned(),
                tone: NoticeTone::Neutral,
            });
        } else if group_tree_reveal {
            self.notice = Some(WorkbenchNotice {
                text: "已定位到分组 · Esc 返回".to_owned(),
                tone: NoticeTone::Neutral,
            });
        }
        if let Some(world) = world {
            if let Some(camera) = self.camera {
                let zoom = camera.zoom.clamp(0.75, 2.0);
                if let Ok(camera) = Camera::new(world, zoom) {
                    self.camera = Some(camera);
                    self.view_generation = self.view_generation.wrapping_add(1).max(1);
                    self.rebuild_projection(self.base_projection_config(), None);
                    return reveal_task;
                }
            }
        }
        self.rebuild_labels();
        self.bump_revision();
        self.sync_model();
        reveal_task
    }

    fn capture_reveal_return(&self, kind: TemporaryReturnKind) -> RevealReturn {
        RevealReturn {
            kind,
            right_tab: self.right_tab,
            view_mode: self.view_mode,
            layers: self.layers,
            link_plane: self.link_plane.clone(),
            selection: self.selection.clone(),
            selection_sources: self.selection_sources.clone(),
            camera: self.camera,
            collapsed_groups: self.collapsed_groups.clone(),
            group_tree_page: self.workbench.page(PanelPage::GroupTree),
            group_tree_scroll_y: self.workbench.group_tree_scroll_y(),
            pages: self.workbench.page_snapshot(),
            navigation_category: self.workbench.navigation_category(),
            left_panel_open: self.left_panel_open,
            right_panel_open: self.right_panel_open,
            drawer: self.workbench.drawer,
        }
    }

    fn push_temporary_return(&mut self, previous: RevealReturn) {
        if self.temporary_returns.len() >= MAX_TEMPORARY_RETURNS {
            self.temporary_returns.pop_front();
        }
        self.temporary_returns.push_back(previous);
    }

    pub(super) fn clear_temporary_returns(&mut self) {
        self.temporary_returns.clear();
    }

    pub(super) fn clear_incident_hop_returns(&mut self) {
        self.temporary_returns
            .retain(|previous| previous.kind != TemporaryReturnKind::IncidentHop);
    }

    fn locate_incident_link(&mut self, link_id: &str) -> Task<Message> {
        if self.incident.is_none() {
            return Task::none();
        }
        let available = self.scene.as_ref().is_some_and(|scene| {
            scene.link_index(link_id).is_some() && scene.link_geometry_by_id(link_id).is_some()
        });
        if !available {
            return Task::none();
        }
        if !self
            .temporary_returns
            .iter()
            .any(|previous| previous.kind == TemporaryReturnKind::IncidentHop)
        {
            let previous = self.capture_reveal_return(TemporaryReturnKind::IncidentHop);
            self.push_temporary_return(previous);
        }
        let task =
            self.locate_focus_target_with_return(&FocusTarget::Link(link_id.to_owned()), true);
        self.right_tab = RightTab::Details;
        self.notice = Some(WorkbenchNotice {
            text: "已定位事故链路并打开详情 · Esc 返回事故依据".to_owned(),
            tone: NoticeTone::Neutral,
        });
        task
    }

    fn group_tree_reveal_requires_return(&self, id: &str) -> bool {
        let Some(entry) = self
            .workbench
            .group_tree_index(id)
            .and_then(|index| self.summary.as_ref()?.group_tree.get(index))
        else {
            return false;
        };
        if self.collapsed_groups.contains(id)
            || entry
                .ancestors
                .iter()
                .any(|ancestor| self.collapsed_groups.contains(ancestor))
        {
            return true;
        }
        let Some((page, row_in_page)) = self.group_tree_location(id) else {
            return true;
        };
        let target_scroll_y = row_in_page as f32 * workbench::GROUP_TREE_ROW_PITCH;
        let sidebar_will_change = if self.content_logical_size.width >= 1200.0 {
            !self.left_panel_open
        } else {
            self.workbench.drawer != Some(DrawerSide::Left)
        };
        page != self.workbench.page(PanelPage::GroupTree)
            || (target_scroll_y - self.workbench.group_tree_scroll_y()).abs() > 0.5
            || sidebar_will_change
    }

    fn reveal_group_in_tree(&mut self, id: &str) -> Task<Message> {
        let Some(ancestors) = self
            .workbench
            .group_tree_index(id)
            .and_then(|index| self.summary.as_ref()?.group_tree.get(index))
            .map(|entry| entry.ancestors.clone())
        else {
            return Task::none();
        };
        for ancestor in &ancestors {
            self.collapsed_groups.remove(ancestor);
        }
        self.rebuild_group_tree_index();
        let Some((page, row_in_page)) = self.group_tree_location(id) else {
            return Task::none();
        };
        self.workbench.set_page(PanelPage::GroupTree, page);
        let scroll_y = row_in_page as f32 * workbench::GROUP_TREE_ROW_PITCH;
        self.workbench.set_group_tree_scroll_y(scroll_y);
        if self.content_logical_size.width >= 1200.0 {
            self.left_panel_open = true;
        } else {
            self.workbench.drawer = Some(DrawerSide::Left);
        }
        scroll_group_tree_to(scroll_y)
    }

    fn group_tree_location(&self, id: &str) -> Option<(usize, usize)> {
        self.workbench.group_tree_location(id)
    }

    pub(super) fn temporary_return_kind(&self) -> Option<TemporaryReturnKind> {
        self.temporary_returns.back().map(|previous| previous.kind)
    }

    pub(super) fn has_temporary_return(&self) -> bool {
        self.temporary_return_kind().is_some()
    }

    fn return_from_locate(&mut self) -> Task<Message> {
        let Some(previous) = self.temporary_returns.pop_back() else {
            return Task::none();
        };
        let kind = previous.kind;
        let task = self.restore_reveal_return(previous);
        let text = match kind {
            TemporaryReturnKind::AggregateDrill => "已返回聚合详情与放大前镜头",
            TemporaryReturnKind::IncidentHop => "已返回事故链路依据",
            TemporaryReturnKind::Locate => "已返回定位前的视图与分组树",
            TemporaryReturnKind::Navigation => "已返回网元导航并恢复之前视图与镜头",
        };
        self.notice = Some(WorkbenchNotice {
            text: text.to_owned(),
            tone: NoticeTone::Neutral,
        });
        task
    }

    fn restore_reveal_return(&mut self, previous: RevealReturn) -> Task<Message> {
        let RevealReturn {
            kind: _,
            right_tab,
            view_mode,
            layers,
            link_plane,
            selection,
            selection_sources,
            camera,
            collapsed_groups,
            group_tree_page,
            group_tree_scroll_y,
            pages,
            navigation_category,
            left_panel_open,
            right_panel_open,
            drawer,
        } = previous;
        self.zoom_preview = None;
        let _ = self.discard_pointer_interaction();
        self.right_tab = right_tab;
        self.view_mode = view_mode;
        self.layers = layers;
        self.link_plane = link_plane;
        self.selection = selection;
        self.workbench.restore_page_snapshot(pages);
        self.selection_sources = selection_sources;
        self.camera = camera;
        self.workbench.set_navigation_category(navigation_category);
        self.collapsed_groups = collapsed_groups;
        self.rebuild_group_tree_index();
        self.workbench
            .set_page(PanelPage::GroupTree, group_tree_page);
        self.workbench.set_group_tree_scroll_y(group_tree_scroll_y);
        self.left_panel_open = left_panel_open;
        self.right_panel_open = right_panel_open;
        self.workbench.drawer = drawer;
        self.hover = Hover::None;
        self.tile_pool.cancel_all();
        self.reconcile_incident_with_filters();
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        if self.scene.is_some() && self.canvas_logical_size.is_some() {
            self.rebuild_projection(self.base_projection_config(), None);
        } else {
            self.rebuild_labels();
            self.bump_revision();
            self.sync_model();
        }
        scroll_group_tree_to(group_tree_scroll_y)
    }

    fn select_group_by_id(&mut self, id: &str) {
        let Some(scene) = self.scene.as_ref() else {
            return;
        };
        let Some(group) = scene.snapshot().groups.iter().find(|group| group.id == id) else {
            return;
        };
        let member_ids = group_descendant_node_indices(scene.snapshot(), id)
            .into_iter()
            .map(|index| scene.snapshot().nodes[index].id.clone())
            .collect();
        let group_id = group.id.clone();
        let group_name = group.name.clone();
        let _ = self.discard_pointer_interaction();
        self.replace_selection(Selection::Group {
            id: group_id,
            name: group_name,
            member_ids,
        });
        let group_bounds = self
            .group_list
            .iter()
            .find(|group| group.id == id)
            .map(|group| group.bounds_world);
        if let (Some(bounds), Some(size)) = (group_bounds, self.canvas_logical_size) {
            if let Ok(camera) = Camera::fit_all(
                bounds,
                topo_render::LogicalSize::new(f64::from(size.width), f64::from(size.height)),
                72.0,
            ) {
                self.zoom_preview = None;
                self.camera = Some(camera);
                self.view_generation = self.view_generation.wrapping_add(1).max(1);
                self.rebuild_projection(self.base_projection_config(), None);
                return;
            }
        }
        self.rebuild_labels();
        self.bump_revision();
        self.sync_model();
    }

    fn hit_group_title(&self, pointer: LogicalPoint) -> Option<GroupBox> {
        let projection = self.projection.as_ref()?;
        let scene = self.scene.as_ref()?;
        let index = crate::canvas::hit_group_title(
            &self.groups,
            scene,
            projection,
            &self.selection,
            pointer,
        )?;
        self.groups.get(index).cloned()
    }

    fn group_start_positions(&self, member_ids: &[String]) -> Vec<(NodeIndex, WorldPoint)> {
        let Some(scene) = self.scene.as_ref() else {
            return Vec::new();
        };
        member_ids
            .iter()
            .filter_map(|id| {
                let index = scene.node_index(id)?;
                let position = scene.node_position(index)?;
                Some((index, position))
            })
            .collect()
    }

    fn handle_tick(&mut self, now: Instant) -> Task<Message> {
        self.plugin_ui.poll_progress();
        self.expire_layout_task_if_due(now);
        if let Some(deadline) = self.smoke_deadline {
            if now >= deadline && !self.closing {
                self.plugin_ui.cancel_run();
                self.closing = true;
                return iced::exit();
            }
        }
        self.pump_tile_results();
        let _ = self.pump_visible_tiles();
        let _ = self.finish_due_zoom_preview(now);
        if self.bench_active() {
            return self.tick_bench_state(now);
        }
        Task::none()
    }

    fn handle_frame(&mut self, at: Instant) -> Task<Message> {
        let observed = Instant::now();
        let drawn_revision = self.drawn_revision.load(Ordering::Acquire);
        let drawn_ready_revision = self.drawn_ready_revision.load(Ordering::Acquire);
        let drawn_projection_generation = self.drawn_projection_generation.load(Ordering::Acquire);
        if self.bench_active() {
            return self.frame_bench_state(
                at,
                observed,
                drawn_revision,
                drawn_ready_revision,
                drawn_projection_generation,
            );
        }
        if !self.normal_capture_done
            && self.bench.is_none()
            && self.options.capture_dir.is_some()
            && if self.scene.is_some() {
                self.projection.is_some()
                    && self.tiles_ready()
                    && drawn_ready_revision >= self.revision
            } else {
                self.window_id.is_some() && !self.loading
            }
        {
            if let (Some(id), Some(capture_dir)) =
                (self.window_id, self.options.capture_dir.clone())
            {
                let _ = fs::create_dir_all(&capture_dir);
                self.pending_screenshot = Some(ScreenshotTarget {
                    png_path: capture_dir.join("normal.png"),
                    summary_path: capture_dir.join("normal-summary.json"),
                    bench_round: None,
                });
                self.normal_capture_done = true;
                return window::screenshot(id).map(Message::Screenshot);
            }
        }
        Task::none()
    }

    fn handle_screenshot(&mut self, screenshot: window::Screenshot) -> Task<Message> {
        let Some(target) = self.pending_screenshot.take() else {
            return Task::none();
        };
        let bench_screenshot = self
            .bench
            .as_ref()
            .is_some_and(|bench| matches!(bench.phase, BenchPhase::Screenshot));
        let summary = save_screenshot(&target, &screenshot);
        match summary {
            Ok(value) => {
                eprintln!(
                    "desktop: 截图已保存 {} {}x{} scale={} dark_pixels={}",
                    target.png_path.display(),
                    screenshot.size.width,
                    screenshot.size.height,
                    screenshot.scale_factor,
                    value
                        .get("dark_pixels")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                );
                if let Some(_round) = target.bench_round {
                    if let Some(bench) = self.bench.as_mut() {
                        bench.capture = Some(value);
                    }
                    if bench_screenshot {
                        self.prepare_track(0);
                        return self.tick_bench_state(Instant::now());
                    }
                }
            }
            Err(error) => {
                eprintln!(
                    "desktop: 截图保存失败 {}: {error}",
                    target.png_path.display()
                );
                self.exit_code_error = true;
                BENCH_EXIT_ERROR.store(true, Ordering::Release);
                if let Some(bench) = self.bench.as_mut() {
                    bench.capture = Some(serde_json::json!({
                        "error": error.to_string(),
                        "physical_size": [screenshot.size.width, screenshot.size.height]
                    }));
                }
                if bench_screenshot {
                    self.prepare_track(0);
                    return self.tick_bench_state(Instant::now());
                }
            }
        }
        Task::none()
    }

    fn begin_bench_load(&mut self, path: PathBuf, _initial_round: bool) -> Task<Message> {
        if path.as_os_str().is_empty() {
            return self.fail_bench("基准模式缺少夹具路径");
        }
        self.load_request_seq = self.load_request_seq.wrapping_add(1).max(1);
        self.loading = true;
        self.load_cancel_requested = false;
        self.load_error = None;
        let request_seq = self.load_request_seq;
        if let Some(bench) = self.bench.as_mut() {
            bench.phase = BenchPhase::Load { request_seq };
        }
        self.sync_model();
        Task::perform(
            async move {
                let result = load_pipeline(&path);
                Message::Loaded {
                    request_seq,
                    result: Box::new(result),
                }
            },
            |message| message,
        )
    }

    fn accept_bench_loaded(&mut self, loaded: LoadedScene) {
        self.abandon_pending_layout();
        self.tile_pool.cancel_all();
        self.tile_cache.clear();
        self.handle_cache.clear();
        self.tiles.clear();
        self.visible_tile_keys = None;
        self.session_id = self.session_id.wrapping_add(1).max(1);
        self.document_generation = self.document_generation.wrapping_add(1).max(1);
        self.save_in_flight = None;
        self.projection = None;
        self.camera = None;
        self.zoom_preview = None;
        self.pan_gesture = None;
        self.drag_candidate = None;
        self.drag = None;
        self.marquee = None;
        self.clear_selection();
        self.hover = Hover::None;
        self.labels = None;
        self.last_drag_report = None;
        self.space_down = false;
        self.modifiers = keyboard::Modifiers::default();
        self.pointer = None;
        self.view_mode = ViewMode::Comprehensive;
        self.layers = self.view_mode.layer_mask();
        self.link_plane = None;
        self.layout_mode = LayoutMode::Auto;
        self.right_tab = RightTab::Details;
        self.left_panel_open = true;
        self.right_panel_open = true;
        self.incident = None;
        self.scene_origin = None;
        self.geometry_history.clear();
        self.clear_temporary_returns();
        self.cancel_aggregate_click();
        self.modified = false;
        self.notice = None;
        self.fixture_path = Some(loaded.path.clone());
        self.fixture_sha256 = loaded.fixture_sha256.clone();
        let initial_positions = loaded.layout.positions;
        self.saved_positions = initial_positions.clone();
        let summary = NetworkSummary::from_scene(&loaded.scene);
        self.collapsed_groups = workbench::default_collapsed_groups(&summary.group_tree);
        let original = original_positions(loaded.scene.snapshot(), &initial_positions);
        self.initial_positions = initial_positions;
        self.original_positions = Some(original);
        self.hierarchical_positions = None;
        self.circular_positions = None;
        self.solution_positions = None;
        self.summary = Some(summary);
        self.diagnostics = loaded.package.diagnostics.records.clone();
        self.package = Some(Arc::new(loaded.package));
        self.scene = Some(Arc::new(loaded.scene));
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        self.rebuild_groups();
        self.workbench.reset_scene();
        if let Some(summary) = self.summary.as_ref() {
            self.workbench.rebuild_navigation(summary);
        }
        self.rebuild_group_tree_index();

        let fixture_path = loaded.path.to_string_lossy().into_owned();
        let diagnostics = self.diagnostics.clone();
        if let Some(bench) = self.bench.as_mut() {
            bench.startup_phases = StartupPhasesMs {
                read: loaded.phases.read_ms,
                validate: loaded.phases.validate_ms,
                layout: loaded.phases.layout_ms,
                scene_build: loaded.phases.scene_build_ms,
                ..StartupPhasesMs::default()
            };
            bench.fixture_path = fixture_path;
            bench.fixture_sha256 = loaded.fixture_sha256;
            bench.diagnostics = diagnostics;
            bench.probe = None;
            bench.startup_projection = None;
            bench.open_command_to_first_interactive_ms = None;
            bench.tracks.clear();
            bench.capture = None;
            bench.phase = BenchPhase::AwaitCanvas {
                request_seq: self.load_request_seq,
            };
        }
        self.bump_revision();
        self.sync_model();
    }

    fn bench_window_target_ready(&self) -> bool {
        let content_ok = (f64::from(self.content_logical_size.width) - 1440.0).abs() <= 2.0
            && (f64::from(self.content_logical_size.height) - 900.0).abs() <= 2.0;
        let canvas_ok = self.canvas_logical_size.is_some_and(|size| {
            (f64::from(size.width) - 904.0).abs() <= 2.0
                && (f64::from(size.height) - 820.0).abs() <= 2.0
        });
        let dpi_ok = !cfg!(target_os = "macos") || self.dpi_scale > 1.0;
        content_ok && canvas_ok && dpi_ok
    }

    fn begin_startup_projection(&mut self) {
        let Some(scene) = self.scene.clone() else {
            let _ = self.fail_bench("首屏投影缺少场景");
            return;
        };
        let Some(size) = self.canvas_logical_size else {
            let _ = self.fail_bench("首屏投影缺少 Canvas 尺寸");
            return;
        };
        let Ok(viewport) = Viewport::new(
            f64::from(size.width),
            f64::from(size.height),
            self.dpi_scale,
        ) else {
            let _ = self.fail_bench("首屏视口无效");
            return;
        };
        let Ok(camera) = Camera::fit_all(
            scene.bounds(),
            topo_render::LogicalSize::new(f64::from(size.width), f64::from(size.height)),
            32.0,
        ) else {
            let _ = self.fail_bench("无法计算首屏相机");
            return;
        };
        self.camera = Some(camera);
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        let mut config = self.base_projection_config();
        config.view_generation = self.view_generation;
        self.projection_sequence = self.projection_sequence.wrapping_add(1).max(1);
        config.projection_sequence = self.projection_sequence;

        let projection_started = Instant::now();
        let projection = match Projection::new(&scene, camera, viewport, config, &|| false) {
            Ok(projection) => Arc::new(projection),
            Err(error) => {
                let _ = self.fail_bench(&format!("首屏投影失败: {error}"));
                return;
            }
        };
        let first_projection_ms = duration_ms_between(projection_started, Instant::now());
        let projection_stats = projection.stats();
        self.projection_generation = self.projection_generation.wrapping_add(1).max(1);
        self.projection = Some(Arc::clone(&projection));
        self.reconcile_transient_selection();
        self.request_visible_tiles(None);
        self.rebuild_labels();
        self.bump_revision();
        self.sync_model();
        if let Some(bench) = self.bench.as_mut() {
            bench.startup_phases.first_projection = first_projection_ms;
            bench.phase = BenchPhase::FirstTiles {
                started: projection_started,
                projection_generation: self.projection_generation,
                projection_stats,
            };
        }
    }

    fn begin_probe(&mut self, observed: Instant) {
        let Some(scene) = self.scene.clone() else {
            let _ = self.fail_bench("首屏探针缺少场景");
            return;
        };
        let Some(projection) = self.projection.clone() else {
            let _ = self.fail_bench("首屏探针缺少投影");
            return;
        };
        let expected_node_id = default_target_node_id(scene.snapshot()).unwrap_or_default();
        let node_index = scene.node_index(&expected_node_id);
        let center = projection.viewport().logical_size();
        let center = LogicalPoint::new(center.width * 0.5, center.height * 0.5);
        let mut pointer = None;
        if let Some(node_index) = node_index {
            if let Ok(Some(view)) = projection.aggregate_view(&scene, &|| false) {
                if let Some(representation) = view.representation_for_node(node_index) {
                    pointer = Some(projection.world_to_logical(representation.center_world));
                }
            }
            if pointer.is_none() {
                if let Some(position) = scene.node_position(node_index) {
                    pointer = Some(projection.world_to_logical(position));
                }
            }
        }
        let pointer = pointer.unwrap_or(center);
        let hit = pick_at_default(&scene, &projection, pointer);
        let (hit_kind, member_ids) = match hit.as_ref() {
            Some(PickHit::Node(hit)) => ("node", vec![hit.node_id.clone()]),
            Some(PickHit::Aggregate(hit)) => ("aggregate", hit.member_ids.clone()),
            Some(PickHit::Link(hit)) => ("link", vec![hit.link_id.clone()]),
            Some(PickHit::Port(hit)) => ("port", vec![hit.port_id.clone()]),
            None => ("none", Vec::new()),
        };
        let member_count = member_ids.len();
        let contains_expected =
            !expected_node_id.is_empty() && member_ids.iter().any(|id| id == &expected_node_id);
        self.handle_pointer_press(pointer, mouse::Button::Left);
        self.handle_pointer_release(pointer, mouse::Button::Left);
        let selection_contains_expected = match &self.selection {
            Selection::Node { id } => id == &expected_node_id,
            Selection::Aggregate { member_ids, .. } => {
                member_ids.iter().any(|id| id == &expected_node_id)
            }
            _ => false,
        };
        let hit_ok = contains_expected
            && selection_contains_expected
            && matches!(hit_kind, "node" | "aggregate");
        let probe = ProbeRecord {
            pointer_logical: [pointer.x, pointer.y],
            expected_node_id,
            hit_kind: hit_kind.to_owned(),
            hit_sample_ids: member_ids.into_iter().take(8).collect(),
            member_count,
            contains_expected,
            hit_ok,
        };
        if let Some(bench) = self.bench.as_mut() {
            bench.probe = Some(probe);
            bench.phase = BenchPhase::ProbeFrame {
                click_at: observed,
                target_revision: self.revision,
            };
        }
    }

    fn begin_bench_screenshot(&mut self) -> Task<Message> {
        if let Some(capture_dir) = self.options.capture_dir.clone() {
            if let Some(id) = self.window_id {
                if let Err(error) = fs::create_dir_all(&capture_dir) {
                    eprintln!(
                        "desktop: 无法创建截图目录 {}: {error}",
                        capture_dir.display()
                    );
                    self.exit_code_error = true;
                    BENCH_EXIT_ERROR.store(true, Ordering::Release);
                }
                let round_index = self.bench.as_ref().map_or(0, |bench| bench.round_index);
                self.pending_screenshot = Some(ScreenshotTarget {
                    png_path: capture_dir.join(format!("round-{round_index:05}.png")),
                    summary_path: capture_dir.join(format!("round-{round_index:05}-summary.json")),
                    bench_round: Some(round_index),
                });
                if let Some(bench) = self.bench.as_mut() {
                    bench.phase = BenchPhase::Screenshot;
                }
                return window::screenshot(id).map(Message::Screenshot);
            }
        }
        if let Some(bench) = self.bench.as_mut() {
            bench.phase = BenchPhase::Screenshot;
        }
        self.prepare_track(0);
        self.tick_bench_state(Instant::now())
    }

    fn prepare_track(&mut self, index: usize) {
        self.abandon_pending_layout();
        let Some(kind) = self
            .bench
            .as_ref()
            .and_then(|bench| bench.config.tracks.get(index).copied())
        else {
            let _ = self.fail_bench("轨迹索引越界");
            return;
        };
        let Some(package) = self.package.clone() else {
            let _ = self.fail_bench("准备轨迹时缺少信息包");
            return;
        };
        let scene = match Scene::from_validated(&package, &self.initial_positions, &|| false) {
            Ok(scene) => scene,
            Err(error) => {
                let _ = self.fail_bench(&format!("重置轨迹场景失败: {error}"));
                return;
            }
        };

        self.tile_pool.cancel_all();
        self.tile_cache.clear();
        self.handle_cache.clear();
        self.tiles.clear();
        self.visible_tile_keys = None;
        self.session_id = self.session_id.wrapping_add(1).max(1);
        self.document_generation = self.document_generation.wrapping_add(1).max(1);
        self.save_in_flight = None;
        self.projection = None;
        self.camera = None;
        self.labels = None;
        self.zoom_preview = None;
        self.pan_gesture = None;
        self.drag_candidate = None;
        self.drag = None;
        self.marquee = None;
        self.clear_selection();
        self.hover = Hover::None;
        self.last_drag_report = None;
        self.pointer = None;
        self.space_down = false;
        self.modifiers = keyboard::Modifiers::default();
        self.view_mode = ViewMode::Comprehensive;
        self.layout_mode = LayoutMode::Auto;
        self.right_tab = RightTab::Details;
        self.incident = None;
        self.clear_temporary_returns();
        self.cancel_aggregate_click();
        self.layers = self.view_mode.layer_mask();
        self.link_plane = None;
        self.scene = Some(Arc::new(scene));
        self.rebuild_groups();

        let target_node_id = default_target_node_id(
            self.scene
                .as_ref()
                .expect("scene was just installed")
                .snapshot(),
        );
        let target_group_id = default_target_group_id(
            self.scene
                .as_ref()
                .expect("scene was just installed")
                .snapshot(),
        );
        let node_target = if kind.centers_on_group_title() {
            None
        } else {
            let scene = self.scene.as_ref().expect("scene was just installed");
            target_node_id.as_deref().and_then(|node_id| {
                let node_index = scene.node_index(node_id)?;
                let position = scene.node_position(node_index)?;
                Some((node_id.to_owned(), node_index, position))
            })
        };
        let group_target = if kind.centers_on_group_title() {
            target_group_id.as_deref().and_then(|group_id| {
                self.groups
                    .iter()
                    .find(|group| group.id == group_id)
                    .cloned()
            })
        } else {
            None
        };
        let world_center = group_target
            .as_ref()
            .map(|group| group.title_world)
            .or_else(|| node_target.as_ref().map(|(_, _, position)| *position))
            .unwrap_or(WorldPoint::new(0.0, 0.0));
        let planned_members = group_target
            .as_ref()
            .map(|group| group.member_ids.len())
            .or_else(|| (kind == TrackKind::NodeDrag && node_target.is_some()).then_some(1))
            .unwrap_or(0);
        let Ok(camera) = Camera::new(world_center, 1.0) else {
            let _ = self.fail_bench("无法创建轨迹相机");
            return;
        };
        self.camera = Some(camera);
        self.view_generation = self.view_generation.wrapping_add(1).max(1);
        let Some(projection) = self.rebuild_projection(self.base_projection_config(), None) else {
            let _ = self.fail_bench("无法创建轨迹投影");
            return;
        };
        let initial_projection = projection.stats();
        let canvas_size = self
            .canvas_logical_size
            .map(|size| {
                topo_render::LogicalSize::new(f64::from(size.width), f64::from(size.height))
            })
            .unwrap_or_else(|| projection.viewport().logical_size());
        let center = LogicalPoint::new(canvas_size.width * 0.5, canvas_size.height * 0.5);
        let base_pointer = match kind {
            TrackKind::Pan | TrackKind::Zoom => center,
            TrackKind::NodeDrag => node_target
                .as_ref()
                .map(|(_, _, position)| projection.world_to_logical(*position))
                .unwrap_or(center),
            TrackKind::GroupDrag => group_target
                .as_ref()
                .map(|group| group.title_rect_logical(&projection).center())
                .unwrap_or(center),
        };
        let hit_ok = if kind.centers_on_group_title() {
            self.hit_group_title(base_pointer)
                .is_some_and(|group| target_group_id.as_deref() == Some(group.id.as_str()))
        } else {
            self.scene
                .as_ref()
                .zip(self.projection.as_ref())
                .and_then(|(scene, projection)| pick_at_default(scene, projection, base_pointer))
                .is_some_and(|hit| {
                    target_node_id
                        .as_deref()
                        .is_some_and(|expected| hit.member_ids().iter().any(|id| id == expected))
                })
        };
        match kind {
            TrackKind::Pan => {
                self.space_down = true;
                self.handle_pointer_press(base_pointer, mouse::Button::Left);
            }
            TrackKind::NodeDrag | TrackKind::GroupDrag => {
                self.handle_pointer_press(base_pointer, mouse::Button::Left);
            }
            TrackKind::Zoom => {
                self.pointer = Some(base_pointer);
            }
        }
        let prepared = PreparedTrack {
            kind,
            hit_ok,
            planned_members,
            initial_projection,
            base_pointer,
        };
        let projection_generation = self.projection_generation;
        if let Some(bench) = self.bench.as_mut() {
            bench.phase = BenchPhase::PrepareTrack {
                index,
                prepared,
                ready_revision: None,
                projection_generation,
            };
        }
        self.sync_model();
    }

    fn start_track(&mut self, index: usize, prepared: PreparedTrack) {
        let Some(seconds) = self.bench.as_ref().map(|bench| bench.config.seconds) else {
            return;
        };
        let total_samples = samples_expected(seconds);
        let runner = TrackRuntime {
            kind: prepared.kind,
            start: Instant::now(),
            renderer_timings_start: renderer_timings(),
            next_k: 0,
            total_samples,
            tracker: InputFrameTracker::default(),
            pointer_logical: Vec::with_capacity(total_samples),
            input_s: Vec::with_capacity(total_samples),
            input_changed: Vec::with_capacity(total_samples),
            cache_start: self.tile_cache.stats(),
            initial_projection: prepared.initial_projection,
            hit_ok: prepared.hit_ok,
            planned_members: prepared.planned_members,
            moved_members: 0,
            base_pointer: prepared.base_pointer,
            duration_ms: 0.0,
            dirty_tile_ratio_peak: self.dirty_ratio(),
            raster_samples_ms: Vec::new(),
            last_input_time: None,
        };
        if let Some(bench) = self.bench.as_mut() {
            bench.phase = BenchPhase::RunTrack { index, runner };
        }
    }

    fn restore_bench_phase(&mut self, phase: BenchPhase) {
        if let Some(bench) = self.bench.as_mut() {
            bench.phase = phase;
        }
    }

    fn tick_bench_state(&mut self, _now: Instant) -> Task<Message> {
        let now = Instant::now();
        let Some(bench) = self.bench.as_mut() else {
            return Task::none();
        };
        if matches!(bench.phase, BenchPhase::Done | BenchPhase::Working) {
            return Task::none();
        }
        let phase = std::mem::replace(&mut bench.phase, BenchPhase::Working);
        match phase {
            BenchPhase::Working | BenchPhase::Done => {
                self.restore_bench_phase(phase);
                Task::none()
            }
            BenchPhase::Load { request_seq } => {
                self.restore_bench_phase(BenchPhase::Load { request_seq });
                Task::none()
            }
            BenchPhase::AwaitCanvas { request_seq } => {
                if request_seq != self.load_request_seq {
                    self.restore_bench_phase(BenchPhase::AwaitCanvas { request_seq });
                    return Task::none();
                }
                let round_start = self.bench.as_ref().map_or(now, |bench| bench.round_start);
                let elapsed = now.saturating_duration_since(round_start);
                let target_ready = self.bench_window_target_ready();
                let fallback_ready =
                    elapsed >= Duration::from_millis(500) && self.canvas_logical_size.is_some();
                if target_ready || fallback_ready {
                    self.begin_startup_projection();
                } else if elapsed >= Duration::from_secs(5) && self.canvas_logical_size.is_none() {
                    return self.fail_bench("等待 Canvas 尺寸超时");
                } else {
                    self.restore_bench_phase(BenchPhase::AwaitCanvas { request_seq });
                }
                Task::none()
            }
            BenchPhase::FirstTiles {
                started,
                projection_generation,
                projection_stats,
            } => {
                if self.tiles_ready() {
                    let first_tiles_ms = duration_ms_between(started, now);
                    let cache_bytes = self.tile_cache.stats().bytes;
                    let startup_projection = StartupProjectionRecord {
                        detail_level: detail_level_label(projection_stats.detail_level).to_owned(),
                        true_nodes: projection_stats.filtered_real_nodes,
                        true_links: projection_stats.filtered_real_links,
                        visible_nodes: projection_stats.visible_real_nodes,
                        visible_aggregates: projection_stats.visible_aggregates,
                        aggregate_members: projection_stats.visible_aggregate_members,
                        visible_links: projection_stats.visible_real_links,
                        aggregate_links: projection_stats.visible_aggregate_edges,
                        visible_tiles: projection_stats.visible_tiles,
                        cache_bytes,
                    };
                    let ready_revision = self.revision;
                    self.sync_model();
                    if let Some(bench) = self.bench.as_mut() {
                        bench.startup_phases.first_tiles = first_tiles_ms;
                        bench.startup_projection = Some(startup_projection);
                        bench.phase = BenchPhase::FirstDraw {
                            ready_at: now,
                            ready_revision,
                            projection_generation,
                            projection_stats,
                        };
                    }
                } else {
                    self.restore_bench_phase(BenchPhase::FirstTiles {
                        started,
                        projection_generation,
                        projection_stats,
                    });
                }
                Task::none()
            }
            BenchPhase::FirstDraw {
                ready_at,
                ready_revision,
                projection_generation,
                projection_stats,
            } => {
                self.restore_bench_phase(BenchPhase::FirstDraw {
                    ready_at,
                    ready_revision,
                    projection_generation,
                    projection_stats,
                });
                Task::none()
            }
            BenchPhase::ProbeFrame {
                click_at,
                target_revision,
            } => {
                self.restore_bench_phase(BenchPhase::ProbeFrame {
                    click_at,
                    target_revision,
                });
                Task::none()
            }
            BenchPhase::Screenshot => {
                self.restore_bench_phase(BenchPhase::Screenshot);
                Task::none()
            }
            BenchPhase::PrepareTrack {
                index,
                prepared,
                mut ready_revision,
                projection_generation,
            } => {
                if ready_revision.is_none() && self.tiles_ready() {
                    ready_revision = Some(self.revision);
                    self.sync_model();
                }
                self.restore_bench_phase(BenchPhase::PrepareTrack {
                    index,
                    prepared,
                    ready_revision,
                    projection_generation,
                });
                Task::none()
            }
            BenchPhase::RunTrack { index, mut runner } => {
                let elapsed_ms = duration_ms_between(runner.start, now);
                while runner.next_k < runner.total_samples
                    && sample_time_ms(runner.next_k) <= elapsed_ms
                {
                    let sample = track_sample(runner.next_k);
                    let (dx, dy) = track_displacement(runner.kind, sample.s);
                    let pointer =
                        LogicalPoint::new(runner.base_pointer.x + dx, runner.base_pointer.y + dy);
                    runner.pointer_logical.push([pointer.x, pointer.y]);
                    runner.input_s.push(sample.s);

                    let before_revision = self.revision;
                    match runner.kind {
                        TrackKind::Pan | TrackKind::NodeDrag | TrackKind::GroupDrag => {
                            self.handle_pointer_move(pointer);
                        }
                        TrackKind::Zoom => {
                            self.update_zoom_preview(
                                target_zoom_for_s(sample.s),
                                runner.base_pointer,
                                false,
                            );
                        }
                    }
                    let changed = self.revision != before_revision;
                    runner.input_changed.push(changed);
                    if changed {
                        runner.tracker.record_valid(elapsed_ms, self.revision);
                        runner.last_input_time = Some(now);
                        if let Some(drag) = self.drag.as_ref() {
                            runner.moved_members = drag.moving_nodes.len();
                        }
                    } else {
                        runner.tracker.record_no_change();
                    }
                    runner.dirty_tile_ratio_peak =
                        runner.dirty_tile_ratio_peak.max(self.dirty_ratio());
                    runner.next_k += 1;
                }
                runner.tracker.tick_timeouts(elapsed_ms, INPUT_TIMEOUT_MS);

                if runner.next_k >= runner.total_samples {
                    runner.duration_ms = duration_ms_between(runner.start, now);
                    let last_pointer = runner
                        .pointer_logical
                        .last()
                        .map(|pointer| LogicalPoint::new(pointer[0], pointer[1]))
                        .unwrap_or(runner.base_pointer);
                    match runner.kind {
                        TrackKind::Pan => {
                            self.handle_pointer_release(last_pointer, mouse::Button::Left);
                            self.space_down = false;
                        }
                        TrackKind::Zoom => {
                            self.finish_zoom_preview();
                        }
                        TrackKind::NodeDrag | TrackKind::GroupDrag => {
                            self.handle_pointer_release(last_pointer, mouse::Button::Left);
                        }
                    }
                    runner.dirty_tile_ratio_peak =
                        runner.dirty_tile_ratio_peak.max(self.dirty_ratio());
                    let clear_start = runner.last_input_time.unwrap_or(now);
                    let projection_generation = self.projection_generation;
                    self.restore_bench_phase(BenchPhase::ClearTrack {
                        index,
                        runner,
                        clear_start,
                        ready_revision: None,
                        projection_generation,
                    });
                } else {
                    self.restore_bench_phase(BenchPhase::RunTrack { index, runner });
                }
                Task::none()
            }
            BenchPhase::ClearTrack {
                index,
                mut runner,
                clear_start,
                mut ready_revision,
                projection_generation,
            } => {
                let elapsed_ms = duration_ms_between(runner.start, now);
                runner.tracker.tick_timeouts(elapsed_ms, INPUT_TIMEOUT_MS);
                runner.dirty_tile_ratio_peak = runner.dirty_tile_ratio_peak.max(self.dirty_ratio());
                if ready_revision.is_none() && self.tiles_ready() {
                    ready_revision = Some(self.revision);
                    self.sync_model();
                }
                let clear_elapsed_ms = duration_ms_between(clear_start, now);
                if clear_elapsed_ms >= CLEAR_TIMEOUT_MS {
                    runner
                        .tracker
                        .finalize_unresponsive(elapsed_ms, INPUT_TIMEOUT_MS);
                    if let Some(record) =
                        self.build_track_record(&runner, Some(CLEAR_TIMEOUT_MS), true)
                    {
                        self.finish_track_record(index, record);
                    }
                } else {
                    self.restore_bench_phase(BenchPhase::ClearTrack {
                        index,
                        runner,
                        clear_start,
                        ready_revision,
                        projection_generation,
                    });
                }
                Task::none()
            }
            BenchPhase::WarmEmpty { empty_revision } => {
                self.restore_bench_phase(BenchPhase::WarmEmpty { empty_revision });
                Task::none()
            }
            BenchPhase::Write => self.write_bench_round(),
        }
    }

    fn frame_bench_state(
        &mut self,
        _at: Instant,
        observed: Instant,
        drawn_revision: u64,
        drawn_ready_revision: u64,
        drawn_projection_generation: u64,
    ) -> Task<Message> {
        let Some(bench) = self.bench.as_mut() else {
            return Task::none();
        };
        if matches!(bench.phase, BenchPhase::Done | BenchPhase::Working) {
            return Task::none();
        }
        let phase = std::mem::replace(&mut bench.phase, BenchPhase::Working);
        match phase {
            BenchPhase::RunTrack { index, mut runner } => {
                let elapsed_ms = duration_ms_between(runner.start, observed);
                runner
                    .tracker
                    .observe_frame(elapsed_ms, drawn_revision, INPUT_TIMEOUT_MS);
                runner.tracker.tick_timeouts(elapsed_ms, INPUT_TIMEOUT_MS);
                self.restore_bench_phase(BenchPhase::RunTrack { index, runner });
                Task::none()
            }
            BenchPhase::ClearTrack {
                index,
                mut runner,
                clear_start,
                ready_revision,
                projection_generation,
            } => {
                let elapsed_ms = duration_ms_between(runner.start, observed);
                runner
                    .tracker
                    .observe_frame(elapsed_ms, drawn_revision, INPUT_TIMEOUT_MS);
                runner.tracker.tick_timeouts(elapsed_ms, INPUT_TIMEOUT_MS);
                let ready = ready_revision.is_some_and(|ready_revision| {
                    drawn_ready_revision >= ready_revision
                        && drawn_projection_generation >= projection_generation
                });
                if ready {
                    runner
                        .tracker
                        .finalize_unresponsive(elapsed_ms, INPUT_TIMEOUT_MS);
                    let recovery_ms = duration_ms_between(clear_start, observed);
                    let (clear_recovery_ms, clear_timed_out) = if recovery_ms > CLEAR_TIMEOUT_MS {
                        (Some(CLEAR_TIMEOUT_MS), true)
                    } else {
                        (Some(recovery_ms.max(0.0)), false)
                    };
                    if let Some(record) =
                        self.build_track_record(&runner, clear_recovery_ms, clear_timed_out)
                    {
                        self.finish_track_record(index, record);
                    }
                } else {
                    self.restore_bench_phase(BenchPhase::ClearTrack {
                        index,
                        runner,
                        clear_start,
                        ready_revision,
                        projection_generation,
                    });
                }
                Task::none()
            }
            BenchPhase::PrepareTrack {
                index,
                prepared,
                ready_revision: Some(ready_revision),
                projection_generation,
            } if drawn_ready_revision >= ready_revision
                && drawn_projection_generation >= projection_generation =>
            {
                self.start_track(index, prepared);
                Task::none()
            }
            BenchPhase::FirstDraw {
                ready_at,
                ready_revision,
                projection_generation,
                projection_stats: _,
            } if drawn_ready_revision >= ready_revision
                && drawn_projection_generation >= projection_generation =>
            {
                let elapsed_ms = duration_ms_between(ready_at, observed);
                if let Some(bench) = self.bench.as_mut() {
                    bench.startup_phases.first_draw_and_submit_proxy = elapsed_ms;
                }
                self.begin_probe(observed);
                Task::none()
            }
            BenchPhase::ProbeFrame {
                click_at,
                target_revision,
            } if drawn_revision >= target_revision => {
                let probe_ms = duration_ms_between(click_at, observed);
                let open_ms = self.bench.as_ref().map_or(probe_ms, |bench| {
                    duration_ms_between(bench.round_start, observed)
                });
                if let Some(bench) = self.bench.as_mut() {
                    bench.startup_phases.probe_click_to_frame_proxy = probe_ms;
                    bench.open_command_to_first_interactive_ms = Some(open_ms);
                }
                self.begin_bench_screenshot()
            }
            BenchPhase::WarmEmpty { empty_revision } if drawn_revision >= empty_revision => {
                self.start_next_warm_round()
            }
            other => {
                self.restore_bench_phase(other);
                Task::none()
            }
        }
    }

    fn build_track_record(
        &self,
        runner: &TrackRuntime,
        clear_recovery_ms: Option<f64>,
        clear_timed_out: bool,
    ) -> Option<TrackRecord> {
        let final_stats = self
            .projection
            .as_ref()
            .map(|projection| projection.stats())
            .unwrap_or_else(|| runner.initial_projection.clone());
        let cache_end = self.tile_cache.stats();
        let initial_projection =
            serde_json::to_value(&runner.initial_projection).unwrap_or(Value::Null);
        let final_projection = serde_json::to_value(&final_stats).unwrap_or(Value::Null);
        Some(TrackRecord {
            name: runner.kind.as_str().to_owned(),
            duration_ms: runner.duration_ms,
            samples_expected: runner.total_samples,
            inputs_total: runner.tracker.inputs_total(),
            inputs_valid: runner.tracker.inputs_valid,
            inputs_no_change: runner.tracker.inputs_no_change,
            inputs_merged: runner.tracker.inputs_merged,
            inputs_unresponsive: runner.tracker.inputs_unresponsive,
            timeout_limit_ms: CLEAR_TIMEOUT_MS,
            input_timeout_limit_ms: INPUT_TIMEOUT_MS,
            input_timeout_count: runner.tracker.input_timeout_count,
            frame_timeout_count: runner.tracker.frame_timeout_count,
            frame_observed_ms: runner.tracker.frame_observed_ms.clone(),
            frame_intervals_ms: runner.tracker.frame_intervals_ms.clone(),
            input_latencies_ms: runner.tracker.input_latencies_ms.clone(),
            effective_frame_count: runner.tracker.effective_frame_count,
            effective_frames: runner.tracker.effective_frames.clone(),
            clear_recovery_ms,
            clear_timed_out,
            hit_ok: runner.hit_ok,
            moved_members: runner.moved_members,
            planned_members: runner.planned_members,
            final_zoom: final_stats.zoom,
            cache_hits_delta: cache_end.hits.saturating_sub(runner.cache_start.hits),
            cache_misses_delta: cache_end.misses.saturating_sub(runner.cache_start.misses),
            cache_bytes_delta: cache_end.bytes as i64 - runner.cache_start.bytes as i64,
            cache_bytes_start: runner.cache_start.bytes,
            cache_bytes_end: cache_end.bytes,
            tile_rasters: runner.raster_samples_ms.len(),
            tile_raster_ms_total: runner.raster_samples_ms.iter().sum(),
            tile_raster_ms_p95: p95_ms(&runner.raster_samples_ms),
            dirty_tile_ratio_peak: runner.dirty_tile_ratio_peak,
            simplification: simplification_label(&final_stats),
            gesture_simplification: gesture_simplification_label(runner.kind).to_owned(),
            initial_projection,
            final_projection,
            input_times_ms: runner.tracker.input_times_ms.clone(),
            input_pointer_logical: runner.pointer_logical.clone(),
            input_s: runner.input_s.clone(),
            input_changed: runner.input_changed.clone(),
            render_timing: Some(render_timing_delta(
                runner.renderer_timings_start,
                renderer_timings(),
            )),
        })
    }

    fn finish_track_record(&mut self, index: usize, record: TrackRecord) {
        let total_tracks = if let Some(bench) = self.bench.as_mut() {
            bench.tracks.push(record);
            bench.config.tracks.len()
        } else {
            0
        };
        if index + 1 < total_tracks {
            self.prepare_track(index + 1);
        } else if let Some(bench) = self.bench.as_mut() {
            bench.phase = BenchPhase::Write;
        }
    }

    fn clear_loaded_state(&mut self) {
        self.abandon_pending_layout();
        self.tile_pool.cancel_all();
        self.tile_cache.clear();
        self.handle_cache.clear();
        self.tiles.clear();
        self.visible_tile_keys = None;
        self.session_id = self.session_id.wrapping_add(1).max(1);
        self.document_generation = self.document_generation.wrapping_add(1).max(1);
        self.package = None;
        self.initial_positions.clear();
        self.scene = None;
        self.camera = None;
        self.projection = None;
        self.labels = None;
        self.groups = Arc::new(Vec::new());
        self.group_list.clear();
        self.fixture_path = None;
        self.fixture_sha256.clear();
        self.diagnostics.clear();
        self.clear_selection();
        self.hover = Hover::None;
        self.pointer = None;
        self.space_down = false;
        self.pan_gesture = None;
        self.drag_candidate = None;
        self.drag = None;
        self.marquee = None;
        self.zoom_preview = None;
        self.last_drag_report = None;
        self.modifiers = keyboard::Modifiers::default();
        self.view_mode = ViewMode::Comprehensive;
        self.layers = self.view_mode.layer_mask();
        self.link_plane = None;
        self.layout_mode = LayoutMode::Auto;
        self.summary = None;
        self.hierarchical_positions = None;
        self.circular_positions = None;
        self.original_positions = None;
        self.solution_positions = None;
        self.right_tab = RightTab::Details;
        self.left_panel_open = true;
        self.right_panel_open = true;
        self.collapsed_groups.clear();
        self.incident = None;
        self.scene_origin = None;
        self.load_request = None;
        self.load_cancel = None;
        self.retry_request = None;
        self.geometry_history.clear();
        self.saved_positions.clear();
        self.modified = false;
        self.pending_replacement = None;
        self.save_in_flight = None;
        self.notice = None;
        self.clear_temporary_returns();
        self.cancel_aggregate_click();
        self.workbench.reset_scene();
        self.bump_revision();
        self.sync_model();
    }

    fn start_next_warm_round(&mut self) -> Task<Message> {
        if let Some(bench) = self.bench.as_mut() {
            bench.round_index = bench
                .config
                .round_index
                .saturating_add(bench.rounds_completed);
            bench.round_start = Instant::now();
            bench.round_started_unix_ms = unix_ms();
            bench.startup_phases = StartupPhasesMs::default();
            bench.probe = None;
            bench.startup_projection = None;
            bench.open_command_to_first_interactive_ms = None;
            bench.fixture_path.clear();
            bench.fixture_sha256.clear();
            bench.diagnostics.clear();
            bench.tracks.clear();
            bench.capture = None;
        }
        let path = self.options.file.clone().unwrap_or_default();
        self.begin_bench_load(path, false)
    }

    fn write_bench_round(&mut self) -> Task<Message> {
        let Some(bench) = self.bench.as_ref() else {
            return Task::none();
        };
        let output = bench.config.output.clone();
        let probe = bench.probe.clone().unwrap_or_else(|| ProbeRecord {
            pointer_logical: [0.0, 0.0],
            expected_node_id: String::new(),
            hit_kind: "none".to_owned(),
            hit_sample_ids: Vec::new(),
            member_count: 0,
            contains_expected: false,
            hit_ok: false,
        });
        let projection =
            bench
                .startup_projection
                .clone()
                .unwrap_or_else(|| StartupProjectionRecord {
                    detail_level: "unknown".to_owned(),
                    true_nodes: 0,
                    true_links: 0,
                    visible_nodes: 0,
                    visible_aggregates: 0,
                    aggregate_members: 0,
                    visible_links: 0,
                    aggregate_links: 0,
                    visible_tiles: 0,
                    cache_bytes: 0,
                });
        let startup = StartupRecord {
            open_command_to_first_interactive_ms: bench
                .open_command_to_first_interactive_ms
                .unwrap_or(0.0),
            phases_ms: bench.startup_phases.clone(),
            probe,
            projection,
        };
        let canvas = self.canvas_logical_size.unwrap_or(Size::ZERO);
        let window = WindowRecord {
            content_logical_px: [
                f64::from(self.content_logical_size.width),
                f64::from(self.content_logical_size.height),
            ],
            content_physical_px: [
                physical_dimension(self.content_logical_size.width, self.dpi_scale),
                physical_dimension(self.content_logical_size.height, self.dpi_scale),
            ],
            scale_factor: self.dpi_scale,
            canvas_logical_px: [f64::from(canvas.width), f64::from(canvas.height)],
        };
        let finished_unix_ms = unix_ms().max(bench.round_started_unix_ms);
        let record = BenchRecord {
            schema_version: "m0-bench-1".to_owned(),
            mode: bench.config.mode.as_str().to_owned(),
            set: bench.config.set.clone(),
            round_index: bench.round_index,
            round_started_unix_ms: bench.round_started_unix_ms,
            round_finished_unix_ms: finished_unix_ms,
            fixture_path: bench.fixture_path.clone(),
            fixture_sha256: bench.fixture_sha256.clone(),
            window,
            presentation_proxy: PRESENTATION_PROXY.to_owned(),
            startup,
            tracks: bench.tracks.clone(),
            diagnostics: bench.diagnostics.clone(),
            standard_protocol: is_standard_protocol(
                bench.config.mode.as_str(),
                bench.config.runs,
                &bench.config.tracks,
                bench.config.seconds,
            ),
            capture: bench.capture.clone(),
        };
        if let Err(error) = append_bench_record(&output, &record) {
            eprintln!("desktop: 写入基准输出失败 {}: {error}", output.display());
            return self.fail_bench("写入基准 JSONL 失败");
        }
        let (mode, runs, completed) = if let Some(bench) = self.bench.as_mut() {
            bench.rounds_completed = bench.rounds_completed.saturating_add(1);
            (bench.config.mode, bench.config.runs, bench.rounds_completed)
        } else {
            (BenchMode::Cold, 1, 1)
        };
        eprintln!(
            "desktop: 基准轮次完成 set={} mode={} round={} tracks={}",
            record.set,
            record.mode,
            record.round_index,
            record.tracks.len()
        );
        if mode == BenchMode::Warm && completed < runs {
            self.clear_loaded_state();
            let empty_revision = self.revision;
            if let Some(bench) = self.bench.as_mut() {
                bench.phase = BenchPhase::WarmEmpty { empty_revision };
            }
            Task::none()
        } else {
            if let Some(bench) = self.bench.as_mut() {
                bench.phase = BenchPhase::Done;
            }
            self.close_now()
        }
    }

    fn fail_bench(&mut self, message: &str) -> Task<Message> {
        eprintln!("desktop: 基准失败: {message}");
        self.exit_code_error = true;
        BENCH_EXIT_ERROR.store(true, Ordering::Release);
        if let Some(bench) = self.bench.as_mut() {
            bench.phase = BenchPhase::Done;
        }
        self.close_now()
    }
}

fn polyline_midpoint(points: &[WorldPoint]) -> Option<WorldPoint> {
    let first = *points.first()?;
    if points.len() == 1 {
        return Some(first);
    }
    let lengths = points
        .windows(2)
        .map(|segment| {
            let dx = segment[1].x - segment[0].x;
            let dy = segment[1].y - segment[0].y;
            dx.hypot(dy)
        })
        .collect::<Vec<_>>();
    let total = lengths.iter().sum::<f64>();
    if !total.is_finite() || total <= 0.0 {
        return points.get(points.len() / 2).copied();
    }
    let half = total * 0.5;
    let mut traversed = 0.0;
    for (segment, length) in points.windows(2).zip(lengths) {
        if length <= 0.0 {
            continue;
        }
        if traversed + length >= half {
            let ratio = ((half - traversed) / length).clamp(0.0, 1.0);
            return Some(WorldPoint::new(
                segment[0].x + (segment[1].x - segment[0].x) * ratio,
                segment[0].y + (segment[1].y - segment[0].y) * ratio,
            ));
        }
        traversed += length;
    }
    points.last().copied()
}

fn pointer_distance(left: LogicalPoint, right: LogicalPoint) -> f64 {
    (left.x - right.x).hypot(left.y - right.y)
}

fn candidate_start_pointer(candidate: &DragCandidate) -> LogicalPoint {
    match candidate {
        DragCandidate::Node { start_pointer, .. }
        | DragCandidate::Nodes { start_pointer, .. }
        | DragCandidate::Group { start_pointer, .. } => *start_pointer,
    }
}

fn refreshed_aggregate_selection(
    scene: &Scene,
    projection: &Projection,
    member_ids: &[String],
) -> Option<(String, Vec<String>, WorldPoint)> {
    if projection.detail_level() != DetailLevel::Overview || member_ids.is_empty() {
        return None;
    }
    let view = projection.aggregate_view(scene, &|| false).ok().flatten()?;
    let first_node = scene.node_index(member_ids.first()?)?;
    let representation = view.representation_for_node(first_node)?;
    if !representation.is_aggregate() || member_ids.len() != representation.member_ids.len() {
        return None;
    }
    let mut seen = HashSet::with_capacity(member_ids.len());
    for member_id in member_ids {
        if !seen.insert(member_id.as_str()) {
            return None;
        }
        let node_index = scene.node_index(member_id)?;
        let candidate = view.representation_for_node(node_index)?;
        if candidate.key != representation.key {
            return None;
        }
    }
    Some((
        representation.key.clone(),
        representation.member_ids.clone(),
        representation.center_world,
    ))
}

fn hover_from_pick(hit: PickHit, projection: &Projection) -> Hover {
    match hit {
        PickHit::Node(node) => Hover::Node { id: node.node_id },
        PickHit::Aggregate(aggregate) => Hover::Aggregate {
            key: aggregate.key,
            member_ids: aggregate.member_ids,
            center_world: aggregate.center_world,
        },
        PickHit::Link(link) => Hover::Link { id: link.link_id },
        PickHit::Port(port) => Hover::Port {
            id: port.port_id,
            node_id: port.node_id,
            world_position: projection.logical_to_world(port.position_logical),
        },
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn duration_ms_between(start: Instant, end: Instant) -> f64 {
    end.saturating_duration_since(start).as_secs_f64() * 1000.0
}

fn physical_dimension(logical: f32, scale: f64) -> u32 {
    (f64::from(logical) * scale)
        .round()
        .clamp(0.0, f64::from(u32::MAX)) as u32
}

fn prepare_output_file(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    File::create(path)?;
    Ok(())
}

fn append_bench_record(path: &Path, record: &BenchRecord) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    let mut line = serde_json::to_vec(record).map_err(std::io::Error::other)?;
    line.push(b'\n');
    file.write_all(&line)?;
    file.flush()?;
    file.sync_data()?;
    Ok(())
}

fn save_screenshot(
    target: &ScreenshotTarget,
    screenshot: &window::Screenshot,
) -> std::io::Result<Value> {
    if let Some(parent) = target.png_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(&target.png_path)?;
    let mut encoder = png::Encoder::new(file, screenshot.size.width, screenshot.size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&screenshot.rgba)?;
    writer.finish()?;

    let png_name = target
        .png_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("screenshot.png");
    let summary = screenshot_summary(screenshot, png_name);
    if let Some(parent) = target.summary_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        &target.summary_path,
        serde_json::to_vec_pretty(&summary).map_err(std::io::Error::other)?,
    )?;
    Ok(summary)
}

fn screenshot_summary(screenshot: &window::Screenshot, png_name: &str) -> Value {
    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    let mut non_background = 0u64;
    let mut non_white = 0u64;
    let mut dark_pixels = 0u64;
    let mut colored_pixels = 0u64;
    let mut sampled_colors = HashSet::new();
    let pixel_count = (screenshot.rgba.len() / 4) as u64;
    for (index, pixel) in screenshot.rgba.as_chunks::<4>().0.iter().enumerate() {
        let [r, g, b, _a] = [pixel[0], pixel[1], pixel[2], pixel[3]];
        sum_r += u64::from(r);
        sum_g += u64::from(g);
        sum_b += u64::from(b);
        let background_distance =
            (i32::from(r) - 244).abs() + (i32::from(g) - 246).abs() + (i32::from(b) - 248).abs();
        if background_distance > 12 {
            non_background += 1;
        }
        if !(r > 248 && g > 248 && b > 248) {
            non_white += 1;
        }
        let luminance = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
        if luminance < 90.0 {
            dark_pixels += 1;
        }
        let max_channel = r.max(g).max(b);
        let min_channel = r.min(g).min(b);
        if max_channel.saturating_sub(min_channel) > 24 {
            colored_pixels += 1;
        }
        if index % 257 == 0 {
            sampled_colors.insert([r, g, b]);
        }
    }
    let rgba_sha256 = {
        let digest = Sha256::digest(&screenshot.rgba);
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    serde_json::json!({
        "png": png_name,
        "physical_size": [screenshot.size.width, screenshot.size.height],
        "scale_factor": screenshot.scale_factor,
        "rgba_bytes": screenshot.rgba.len(),
        "rgba_sha256": rgba_sha256,
        "pixel_count": pixel_count,
        "mean_rgb": [
            sum_r as f64 / pixel_count.max(1) as f64,
            sum_g as f64 / pixel_count.max(1) as f64,
            sum_b as f64 / pixel_count.max(1) as f64,
        ],
        "non_background_pixels": non_background,
        "non_white_pixels": non_white,
        "dark_pixels": dark_pixels,
        "colored_pixels": colored_pixels,
        "sampled_unique_colors": sampled_colors.len(),
    })
}

fn view(state: &AppState) -> Element<'_, Message> {
    workbench::view(state)
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_owned();
    }
    let mut output = value
        .chars()
        .take(max_chars.saturating_sub(1))
        .collect::<String>();
    output.push('…');
    output
}

#[cfg(test)]
mod tests {
    use super::{
        boot, polyline_midpoint, refreshed_aggregate_selection, search_focused_message, update,
        window_title, workbench::CanvasTool, AppState, DragCandidate, DragState, DrawerSide,
        LoadRequest, Message, NavigationCategory, NoticeTone, PanelPage, PendingDestination,
        PendingReplacement, RightTab, SceneOrigin, TemporaryReturnKind, UiError, VisibleTileKeys,
        WorkbenchNotice,
    };
    use crate::analysis::{
        FocusTarget, GroupTreeEntry, IncidentDirection, IncidentSource, LayoutMode, ViewMode,
    };
    use crate::canvas::{CanvasEvent, MarqueeMode, Selection, SelectionMarquee};
    use crate::cli::CliOptions;
    use crate::pipeline::{
        load_builtin, load_demo, load_pipeline, load_pipeline_cancellable, load_sample,
        BuiltinNetwork, GroupBox, LoadedScene,
    };
    use crate::samples::{resolve_sample_in_directories, SampleId};
    use iced::{keyboard, mouse, window, Size};
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::Duration;
    use topo_core::Point as WorldPoint;
    use topo_plugin::{PluginVersion, RunStats};
    use topo_render::{
        Camera, DetailLevel, LogicalPoint, Projection, ProjectionConfig, Scene, Viewport, WorldRect,
    };

    static PLUGIN_TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    struct PluginTestDir(PathBuf);

    impl PluginTestDir {
        fn new(label: &str) -> Self {
            let sequence = PLUGIN_TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "easytopo-desktop-app-{label}-{}-{sequence}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn registry_root(&self) -> PathBuf {
            self.0.join("registry")
        }
    }

    impl Drop for PluginTestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn plugin_selection() -> super::plugin_ui::PluginSelection {
        super::plugin_ui::PluginSelection {
            id: "com.example.campus".to_owned(),
            version: PluginVersion::new(1, 2, 0),
        }
    }

    fn plugin_success(loaded: LoadedScene) -> super::plugin_ui::PluginRunSuccess {
        super::plugin_ui::PluginRunSuccess {
            loaded,
            plugin_id: "com.example.campus".to_owned(),
            plugin_name: "园区双表解析器".to_owned(),
            plugin_version: PluginVersion::new(1, 2, 0),
            input_source: "测试采集包".to_owned(),
            diagnostics: Vec::new(),
            total_diagnostics: 0,
            warning_count: 0,
            stats: RunStats::default(),
        }
    }

    fn plugin_failure(cancelled: bool) -> super::plugin_ui::PluginRunFailure {
        super::plugin_ui::PluginRunFailure {
            cancelled,
            code: if cancelled {
                "E_CANCEL".to_owned()
            } else {
                "E_PROCESS".to_owned()
            },
            message: if cancelled {
                "cancelled".to_owned()
            } else {
                "runner failed".to_owned()
            },
            plugin_name: "园区双表解析器".to_owned(),
            plugin_version: PluginVersion::new(1, 2, 0),
            input_source: "测试采集包".to_owned(),
            diagnostics: Vec::new(),
            total_diagnostics: 0,
        }
    }

    fn app_state() -> AppState {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state.canvas_logical_size = Some(Size::new(800.0, 600.0));
        state.content_logical_size = Size::new(1_440.0, 900.0);
        state.dpi_scale = 1.0;
        state.accept_normal_loaded(
            load_demo().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Campus)),
        );
        state.loading = false;
        state.load_cancel = None;
        state.tile_pool.cancel_all();
        state
    }

    #[test]
    fn no_argument_boot_starts_with_clean_landing_and_no_loaded_network() {
        let (state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });

        assert!(state.scene.is_none());
        assert!(state.package.is_none());
        assert!(state.summary.is_none());
        assert!(state.fixture_path.is_none());
        assert!(state.scene_origin.is_none());
        assert!(state.load_request.is_none());
        assert!(!state.loading);
        assert!(state.load_error.is_none());
        assert!(super::workbench::uses_welcome_page(&state));
        assert_eq!(window_title(&state), "EasyTopo");
        state.tile_pool.cancel_all();
    }

    #[test]
    fn landing_sample_action_loads_external_file_without_builtin_fallback() {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });

        let _ = update(&mut state, Message::OpenSample(SampleId::CampusWorkbench));
        assert!(state.loading);
        assert!(state.scene.is_none());
        match state.load_request.as_ref() {
            Some(LoadRequest::File(path)) => {
                assert_eq!(
                    path.file_name().and_then(|name| name.to_str()),
                    Some("campus-workbench.topo.json")
                );
                assert_eq!(
                    path.parent().and_then(|parent| parent.file_name()),
                    Some(std::ffi::OsStr::new("samples"))
                );
            }
            other => panic!("sample card did not request an external file: {other:?}"),
        }
        state.tile_pool.cancel_all();
    }

    #[test]
    fn missing_landing_sample_surfaces_visible_error_and_never_loads_builtin() {
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        let missing = vec![PathBuf::from("/definitely/missing/easytopo-samples")];
        let error = resolve_sample_in_directories(SampleId::BranchSecurity, &missing).unwrap_err();

        state.record_sample_resolve_error(SampleId::BranchSecurity, &error);

        assert!(state.scene.is_none());
        assert!(state.package.is_none());
        assert!(!state.loading);
        assert!(super::workbench::uses_welcome_page(&state));
        assert!(super::workbench::load_error_overlay_visible(&state));
        let load_error = state.load_error.as_ref().expect("visible load error");
        assert_eq!(load_error.code, "E_SAMPLE");
        assert!(load_error.message.contains("branch-security.topo.json"));
        assert!(load_error
            .source_path
            .as_deref()
            .is_some_and(|source| source.contains("branch-security.topo.json")));
        state.tile_pool.cancel_all();
    }

    fn empty_group_app_state() -> AppState {
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema_version": "1.0",
            "network_id": "empty-group-locate",
            "name": "Empty group locate",
            "groups": [
                {"id": "root", "name": "根分组"},
                {"id": "parent", "name": "父分组", "parent_id": "root"},
                {"id": "empty-target", "name": "空分组", "parent_id": "parent"}
            ],
            "nodes": [
                {"id": "n1", "name": "N1", "tier": "unknown", "status": "up", "layers": ["physical"]}
            ],
            "ports": [],
            "links": []
        }))
        .unwrap();
        let package =
            topo_core::validate_bytes(&bytes, &topo_core::Limits::default(), &|| false).unwrap();
        let layout = topo_layout::place(
            &package.snapshot,
            &topo_layout::LayoutOptions::default(),
            &|| false,
        )
        .unwrap();
        let positions = layout.positions.clone();
        let scene = Scene::from_validated(&package, &positions, &|| false).unwrap();
        let loaded = LoadedScene {
            path: PathBuf::from("empty-group-locate.topo.json"),
            fixture_sha256: String::new(),
            package,
            layout,
            scene,
            phases: Default::default(),
        };
        let mut state = app_state();
        state.accept_normal_loaded(loaded, None);
        state.tile_pool.cancel_all();
        state
    }

    #[test]
    fn incident_path_locates_link_details_and_escape_restores_incident_state() {
        let mut state = app_state();
        state.set_view(ViewMode::Physical);
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
        );
        let incident = state.incident.as_ref().unwrap();
        assert_eq!(incident.radius, 1);
        assert_eq!(incident.direction, IncidentDirection::Both);
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("ag-01".to_owned())),
        );
        let _ = update(&mut state, Message::SelectPage(PanelPage::IncidentLinks, 1));
        let camera_before = state.camera;
        let selection_before = state.selection.clone();
        let layers_before = state.layers;
        let plane_before = state.link_plane.clone();
        let pages_before = state.workbench.page_snapshot();

        let _ = update(&mut state, Message::LocateIncidentLink("phy-1".to_owned()));
        assert_eq!(
            state.selection,
            Selection::Link {
                id: "phy-1".to_owned()
            }
        );
        assert_eq!(state.right_tab, RightTab::Details);
        assert_ne!(state.camera, camera_before);
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::IncidentHop)
        );

        let _ = state.handle_escape();
        assert_eq!(state.selection, selection_before);
        assert_eq!(state.camera, camera_before);
        assert_eq!(state.right_tab, RightTab::Incident);
        assert_eq!(state.layers, layers_before);
        assert_eq!(state.link_plane, plane_before);
        assert_eq!(
            state.workbench.page(PanelPage::IncidentLinks),
            pages_before
                .panel_pages
                .get(&PanelPage::IncidentLinks)
                .copied()
                .unwrap_or_default()
        );
        assert_eq!(
            state.workbench.page(PanelPage::GroupTree),
            pages_before
                .panel_pages
                .get(&PanelPage::GroupTree)
                .copied()
                .unwrap_or_default()
        );
        assert!(state.temporary_returns.is_empty());
        assert_eq!(state.incident.as_ref().unwrap().radius, 1);

        let pointer = node_logical_point(&state, "ag-01");
        let _ = update(
            &mut state,
            Message::CanvasEvent(CanvasEvent::ButtonPressed {
                button: mouse::Button::Left,
                x: pointer.x,
                y: pointer.y,
            }),
        );
        let _ = update(
            &mut state,
            Message::CanvasEvent(CanvasEvent::ButtonReleased {
                button: mouse::Button::Left,
                x: pointer.x,
                y: pointer.y,
            }),
        );
        assert_eq!(
            state.selection,
            Selection::Node {
                id: "ag-01".to_owned()
            }
        );
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("pe-01".to_owned())),
        );
        assert_eq!(
            state.selection,
            Selection::Node {
                id: "pe-01".to_owned()
            }
        );
        state.tile_pool.cancel_all();
    }

    #[test]
    fn incident_basis_action_preserves_filters_and_escape_restores_the_located_step() {
        let mut state = app_state();
        let loaded = load_pipeline(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/sample/operations.topo.json"),
        )
        .unwrap();
        state.accept_normal_loaded(loaded, Some(SceneOrigin::File));
        state.loading = false;
        state.load_cancel = None;
        state.tile_pool.cancel_all();

        let _ = update(&mut state, Message::SetView(ViewMode::Physical));
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Link("phy-1".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::SetLinkPlane(Some("underlay".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("ag-01".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::SelectPage(PanelPage::IncidentSupport, 1),
        );
        let _ = update(
            &mut state,
            Message::SelectPage(PanelPage::IncidentBusiness, 1),
        );

        let selection_before = state.selection.clone();
        let camera_before = state.camera;
        let layers_before = state.layers;
        let plane_before = state.link_plane.clone();
        let pages_before = state.workbench.page_snapshot();
        let analysis_before = Arc::clone(&state.incident.as_ref().unwrap().analysis);

        let _ = update(
            &mut state,
            Message::ShowIncidentLinkBasis("phy-1".to_owned()),
        );
        assert_eq!(state.selection, selection_before);
        assert_eq!(state.right_tab, RightTab::Incident);

        let _ = update(
            &mut state,
            Message::ShowIncidentLinkBasis("l3-office-10".to_owned()),
        );
        assert_eq!(
            state.selection,
            Selection::Link {
                id: "l3-office-10".to_owned()
            }
        );
        assert_eq!(state.right_tab, RightTab::Incident);
        assert_eq!(state.layers, layers_before);
        assert_eq!(state.link_plane, plane_before);
        assert_eq!(state.camera, camera_before);
        assert_eq!(state.workbench.page_snapshot(), pages_before);
        assert_eq!(state.incident.as_ref().unwrap().radius, 1);
        assert!(Arc::ptr_eq(
            &analysis_before,
            &state.incident.as_ref().unwrap().analysis
        ));

        let _ = update(
            &mut state,
            Message::LocateIncidentLink("vpn-100".to_owned()),
        );
        assert_eq!(
            state.selection,
            Selection::Link {
                id: "vpn-100".to_owned()
            }
        );
        assert_eq!(state.right_tab, RightTab::Details);
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert_eq!(state.layers, ViewMode::Comprehensive.layer_mask());
        assert_eq!(state.link_plane, None);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::IncidentHop)
        );
        assert!(state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.text.contains("事故链路")));

        let _ = state.handle_escape();
        assert_eq!(state.view_mode, ViewMode::Physical);
        assert_eq!(state.layers, layers_before);
        assert_eq!(state.link_plane, plane_before);
        assert_eq!(
            state.selection,
            Selection::Link {
                id: "l3-office-10".to_owned()
            }
        );
        assert_eq!(state.camera, camera_before);
        assert_eq!(state.right_tab, RightTab::Incident);
        assert_eq!(
            state.workbench.page(PanelPage::IncidentBusiness),
            pages_before
                .panel_pages
                .get(&PanelPage::IncidentBusiness)
                .copied()
                .unwrap_or_default()
        );
        assert_eq!(
            state.workbench.page(PanelPage::IncidentSupport),
            pages_before
                .panel_pages
                .get(&PanelPage::IncidentSupport)
                .copied()
                .unwrap_or_default()
        );
        let incident = state.incident.as_ref().unwrap();
        assert_eq!(incident.source, IncidentSource::Link("phy-1".to_owned()));
        assert_eq!(incident.radius, 1);
        assert_eq!(incident.direction, IncidentDirection::Both);
        assert_eq!(incident.analysis.layers, layers_before);
        assert!(incident
            .analysis
            .support_chain(
                state
                    .scene
                    .as_ref()
                    .unwrap()
                    .link_index("l3-office-10")
                    .unwrap()
            )
            .is_some());
        assert!(state.temporary_returns.is_empty());
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("已返回事故链路依据")
        );
        state.tile_pool.cancel_all();
    }

    #[test]
    fn incident_path_return_keeps_an_existing_temporary_return() {
        let mut state = app_state();
        state.set_view(ViewMode::L3);
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("as-01".to_owned())),
        );
        let existing = state
            .temporary_returns
            .back()
            .expect("cross-layer locate should retain a return snapshot");
        let existing_kind = existing.kind;
        let existing_camera = existing.camera;
        let existing_layers = existing.layers;
        let existing_selection = existing.selection.clone();
        let existing_right_tab = existing.right_tab;

        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
        );
        let _ = update(
            &mut state,
            Message::Locate(FocusTarget::Node("ag-01".to_owned())),
        );
        let incident_camera = state.camera;
        let incident_selection = state.selection.clone();
        let _ = update(
            &mut state,
            Message::LocateIncidentLink("l2-vlan-10".to_owned()),
        );
        assert_eq!(state.temporary_returns.len(), 2);
        let existing = &state.temporary_returns[0];
        assert_eq!(existing.kind, existing_kind);
        assert_eq!(existing.camera, existing_camera);
        assert_eq!(existing.selection, existing_selection);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::IncidentHop)
        );

        let _ = state.handle_escape();
        assert_eq!(state.right_tab, RightTab::Incident);
        assert_eq!(state.selection, incident_selection);
        assert_eq!(state.camera, incident_camera);
        assert_eq!(state.temporary_returns.len(), 1);
        assert_eq!(state.temporary_return_kind(), Some(existing_kind));

        let _ = state.handle_escape();
        assert_eq!(state.right_tab, existing_right_tab);
        assert_eq!(state.selection, existing_selection);
        assert_eq!(state.camera, existing_camera);
        assert_eq!(state.layers, existing_layers);
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn incident_state_resynchronizes_on_source_radius_direction_layer_and_reload() {
        let mut state = app_state();
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("ag-01".to_owned())),
        );
        assert_eq!(state.incident.as_ref().unwrap().radius, 1);
        assert_eq!(
            state.incident.as_ref().unwrap().direction,
            IncidentDirection::Both
        );
        let _ = update(&mut state, Message::SetIncidentRadius(8));
        let _ = update(
            &mut state,
            Message::SetIncidentDirection(IncidentDirection::Upstream),
        );
        assert_eq!(state.incident.as_ref().unwrap().radius, 8);
        assert_eq!(
            state.incident.as_ref().unwrap().direction,
            IncidentDirection::Upstream
        );

        let _ = update(&mut state, Message::SelectLayer(topo_core::Layer::L2));
        assert_eq!(state.layers, ViewMode::L2.layer_mask());
        assert_eq!(
            state.incident.as_ref().unwrap().analysis.layers,
            ViewMode::L2.layer_mask()
        );
        let _ = update(
            &mut state,
            Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
        );
        assert_eq!(
            state.incident.as_ref().unwrap().source,
            IncidentSource::Node("pe-01".to_owned())
        );
        assert_eq!(state.incident.as_ref().unwrap().radius, 8);

        state.accept_normal_loaded(
            load_sample().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Sample)),
        );
        assert!(state.incident.is_none());
        assert!(state.temporary_returns.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn incident_hop_return_clears_on_filter_layout_tab_clear_and_reload() {
        fn state_with_hop_return() -> AppState {
            let mut state = app_state();
            state.set_view(ViewMode::Physical);
            let _ = update(
                &mut state,
                Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
            );
            let _ = update(
                &mut state,
                Message::Locate(FocusTarget::Node("ag-01".to_owned())),
            );
            let _ = update(&mut state, Message::LocateIncidentLink("phy-1".to_owned()));
            assert_eq!(
                state.temporary_return_kind(),
                Some(TemporaryReturnKind::IncidentHop)
            );
            state
        }

        let mut filtered = state_with_hop_return();
        let _ = update(&mut filtered, Message::SetView(ViewMode::L2));
        assert!(filtered.temporary_returns.is_empty());

        let mut laid_out = state_with_hop_return();
        let _ = update(&mut laid_out, Message::SetLayout(LayoutMode::Hierarchical));
        assert!(laid_out.temporary_returns.is_empty());

        let mut tabbed = state_with_hop_return();
        let _ = update(&mut tabbed, Message::SelectRightTab(RightTab::Incident));
        assert!(tabbed.temporary_returns.is_empty());

        let mut cleared = state_with_hop_return();
        let _ = update(&mut cleared, Message::ClearIncident);
        assert!(cleared.temporary_returns.is_empty());

        let mut reloaded = state_with_hop_return();
        reloaded.accept_normal_loaded(
            load_sample().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Sample)),
        );
        assert!(reloaded.temporary_returns.is_empty());
        for state in [filtered, laid_out, tabbed, cleared, reloaded] {
            state.tile_pool.cancel_all();
        }
    }

    #[test]
    fn page_resets_follow_selection_and_incident_changes_without_touching_globals() {
        let mut state = app_state();
        state.workbench.set_page(PanelPage::GroupTree, 2);
        state.workbench.set_page(PanelPage::Anomalies, 1);
        state.workbench.set_page(PanelPage::DatacomIssues, 3);
        state.workbench.set_page(PanelPage::NodePorts, 4);
        state.workbench.set_page(PanelPage::RelationDirect, 2);
        state.workbench.set_page(PanelPage::IncidentLinks, 3);

        state.replace_selection(Selection::Node {
            id: "pe-01".to_owned(),
        });
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 2);
        assert_eq!(state.workbench.page(PanelPage::Anomalies), 1);
        assert_eq!(state.workbench.page(PanelPage::DatacomIssues), 3);
        assert_eq!(state.workbench.page(PanelPage::NodePorts), 0);
        assert_eq!(state.workbench.page(PanelPage::RelationDirect), 0);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 3);

        state.workbench.set_page(PanelPage::NodePorts, 4);
        state.workbench.set_page(PanelPage::RelationDirect, 2);
        state.replace_selection(Selection::Node {
            id: "pe-01".to_owned(),
        });
        assert_eq!(state.workbench.page(PanelPage::NodePorts), 4);
        assert_eq!(state.workbench.page(PanelPage::RelationDirect), 2);

        state.replace_selection(Selection::Node {
            id: "ag-01".to_owned(),
        });
        assert_eq!(state.workbench.page(PanelPage::NodePorts), 0);
        assert_eq!(state.workbench.page(PanelPage::RelationDirect), 0);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 3);

        state.set_incident_source(IncidentSource::Node("pe-01".to_owned()));
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 0);
        assert_eq!(state.workbench.page(PanelPage::NodePorts), 0);
        state.workbench.set_page(PanelPage::IncidentLinks, 3);
        state.set_incident_source(IncidentSource::Node("pe-01".to_owned()));
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 3);

        state.set_incident_radius(3);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 0);
        state.workbench.set_page(PanelPage::IncidentLinks, 2);
        state.set_incident_direction(IncidentDirection::Upstream);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 0);
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 2);
        assert_eq!(state.workbench.page(PanelPage::Anomalies), 1);
        assert_eq!(state.workbench.page(PanelPage::DatacomIssues), 3);
        state.tile_pool.cancel_all();
    }

    fn camera_after_pan(
        start: Camera,
        start_pointer: LogicalPoint,
        pointer: LogicalPoint,
    ) -> Camera {
        let dx = pointer.x - start_pointer.x;
        let dy = pointer.y - start_pointer.y;
        Camera::new(
            WorldPoint::new(
                start.center_world.x - dx / start.zoom,
                start.center_world.y - dy / start.zoom,
            ),
            start.zoom,
        )
        .unwrap()
    }

    fn start_node_drag(state: &mut AppState) -> (String, Vec<WorldPoint>) {
        let positions = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .positions()
            .to_vec();
        let physical = ViewMode::Physical.layer_mask();
        let scene = state.scene.as_ref().expect("scene should exist");
        let (node_id, position) = scene
            .snapshot()
            .nodes
            .iter()
            .find_map(|node| {
                if node.layers.bits() & physical.bits() == 0 {
                    return None;
                }
                let index = scene.node_index(&node.id)?;
                Some((node.id.clone(), scene.node_position(index)?))
            })
            .expect("demo should contain a physical node");
        state.selection = Selection::Node {
            id: node_id.clone(),
        };
        state.drag_candidate = Some(DragCandidate::Node {
            node_id: node_id.clone(),
            start_pointer: LogicalPoint::new(120.0, 120.0),
            start_position: position,
        });
        state.begin_drag_from_candidate(LogicalPoint::new(155.0, 145.0));
        assert!(state.drag.is_some());
        assert_eq!(
            state
                .projection
                .as_ref()
                .expect("projection should exist")
                .config()
                .drag_excluded_nodes,
            vec![node_id.clone()]
        );
        assert!(state.model.drag.is_some());
        assert_eq!(
            state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions(),
            positions.as_slice()
        );
        (node_id, positions)
    }

    fn assert_drag_cancelled(state: &AppState, node_id: &str, positions: &[WorldPoint]) {
        assert!(state.drag.is_none());
        assert!(state.drag_candidate.is_none());
        assert!(state.model.drag.is_none());
        assert!(matches!(
            &state.selection,
            Selection::Node { id } if id == node_id
        ));
        assert!(matches!(
            &state.model.selection,
            Selection::Node { id } if id == node_id
        ));
        assert_eq!(
            state
                .scene
                .as_ref()
                .expect("scene should exist")
                .positions(),
            positions
        );
        assert!(state
            .projection
            .as_ref()
            .expect("projection should exist")
            .config()
            .drag_excluded_nodes
            .is_empty());
    }

    fn synthetic_group_tree() -> Vec<GroupTreeEntry> {
        let mut tree = vec![GroupTreeEntry {
            id: "root".to_owned(),
            name: "Root".to_owned(),
            parent_id: None,
            ancestors: Vec::new(),
            depth: 0,
            direct_nodes: 0,
            descendant_nodes: 40,
            child_count: 40,
        }];
        tree.extend((1..=40).map(|index| GroupTreeEntry {
            id: format!("child{index:03}"),
            name: format!("Child {index}"),
            parent_id: Some("root".to_owned()),
            ancestors: vec!["root".to_owned()],
            depth: 1,
            direct_nodes: 0,
            descendant_nodes: 20,
            child_count: 0,
        }));
        tree
    }

    fn projection_for(scene: &Scene, zoom: f64) -> Projection {
        let camera = Camera::new(scene.bounds().center(), zoom).unwrap();
        let viewport = Viewport::new(800.0, 600.0, 1.0).unwrap();
        Projection::new(
            scene,
            camera,
            viewport,
            ProjectionConfig::default(),
            &|| false,
        )
        .unwrap()
    }

    fn node_position(state: &AppState, id: &str) -> WorldPoint {
        let scene = state.scene.as_ref().expect("scene should exist");
        let index = scene.node_index(id).expect("node should exist");
        scene
            .node_position(index)
            .expect("node should have a position")
    }

    fn node_logical_point(state: &AppState, id: &str) -> LogicalPoint {
        let position = node_position(state, id);
        state
            .projection
            .as_ref()
            .expect("projection should exist")
            .world_to_logical(position)
    }

    fn selected_node_ids(selection: &Selection) -> Vec<&str> {
        match selection {
            Selection::Node { id } => vec![id.as_str()],
            Selection::Nodes { ids } => ids.iter().map(String::as_str).collect(),
            Selection::Group { member_ids, .. } => member_ids.iter().map(String::as_str).collect(),
            _ => Vec::new(),
        }
    }

    fn key_press(
        key: keyboard::Key,
        physical_key: keyboard::key::Physical,
        modifiers: keyboard::Modifiers,
    ) -> keyboard::Event {
        keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key,
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }
    }

    fn group_title_point(state: &AppState, group_id: &str) -> LogicalPoint {
        let group = state
            .groups
            .iter()
            .find(|group| group.id == group_id)
            .expect("group should have a visible box");
        group
            .title_rect_logical(state.projection.as_ref().expect("projection should exist"))
            .center()
    }

    #[test]
    fn aggregate_selection_refreshes_only_for_an_unchanged_current_representation() {
        let loaded = load_demo().unwrap();
        let scene = loaded.scene;
        let overview = projection_for(&scene, 0.1);
        assert_eq!(overview.detail_level(), DetailLevel::Overview);
        let view = overview.aggregate_view(&scene, &|| false).unwrap().unwrap();
        let representation = view
            .representations
            .iter()
            .find(|representation| representation.is_aggregate())
            .expect("demo should contain an overview aggregate");

        let refreshed =
            refreshed_aggregate_selection(&scene, &overview, &representation.member_ids).unwrap();
        assert_eq!(refreshed.0, representation.key);
        assert_eq!(refreshed.1, representation.member_ids);
        assert_eq!(refreshed.2, representation.center_world);

        let mut shorter = representation.member_ids.clone();
        shorter.pop();
        assert!(refreshed_aggregate_selection(&scene, &overview, &shorter).is_none());

        let mut duplicate = representation.member_ids.clone();
        duplicate[1] = duplicate[0].clone();
        assert!(refreshed_aggregate_selection(&scene, &overview, &duplicate).is_none());

        let detailed = projection_for(&scene, 1.0);
        assert_eq!(detailed.detail_level(), DetailLevel::Detailed);
        assert!(
            refreshed_aggregate_selection(&scene, &detailed, &representation.member_ids).is_none()
        );
    }

    #[test]
    fn visible_tile_keys_are_bound_to_scene_projection_and_session() {
        let loaded = load_demo().unwrap();
        let scene = Arc::new(loaded.scene);
        let projection = Arc::new(projection_for(&scene, 0.1));
        let keys = VisibleTileKeys {
            scene: Arc::downgrade(&scene),
            projection: Arc::downgrade(&projection),
            session_id: 7,
            entries: projection
                .visible_tiles()
                .iter()
                .copied()
                .map(|coord| (coord, projection.tile_key(&scene, coord)))
                .collect(),
        };

        assert!(keys.matches(&scene, &projection, 7));
        assert!(!keys.matches(&scene, &projection, 8));
        let next_projection = Arc::new(projection_for(&scene, 0.1));
        assert!(!keys.matches(&scene, &next_projection, 7));
        let next_scene = Arc::new((*scene).clone());
        assert!(!keys.matches(&next_scene, &projection, 7));
    }

    #[test]
    fn zoom_preview_commits_before_pan_and_survives_gesture_reordering() {
        let mut state = app_state();
        let base_camera = state.camera.unwrap();
        state.update_zoom_preview(1.5, LogicalPoint::new(420.0, 310.0), true);
        let zoomed_camera = state.camera.unwrap();
        let first_deadline = state.zoom_preview.as_ref().unwrap().deadline;
        assert_ne!(zoomed_camera, base_camera);

        let first_start = LogicalPoint::new(500.0, 400.0);
        let first_end = LogicalPoint::new(460.0, 380.0);
        state.handle_pointer_press(first_start, mouse::Button::Middle);
        assert!(state.zoom_preview.is_none());
        assert_eq!(state.projection.as_ref().unwrap().camera(), zoomed_camera);
        state.handle_pointer_move(first_end);
        let first_pan_camera = camera_after_pan(zoomed_camera, first_start, first_end);
        assert_eq!(state.camera, Some(first_pan_camera));
        state.handle_pointer_release(first_end, mouse::Button::Middle);
        assert!(!state.finish_due_zoom_preview(first_deadline + Duration::from_millis(500)));
        assert_eq!(state.camera, Some(first_pan_camera));

        state.handle_pointer_press(first_start, mouse::Button::Middle);
        state.handle_pointer_move(first_end);
        let second_pan_camera = camera_after_pan(first_pan_camera, first_start, first_end);
        assert_eq!(state.camera, Some(second_pan_camera));

        state.update_zoom_preview(1.25, LogicalPoint::new(400.0, 300.0), true);
        assert!(state.pan_gesture.is_none());
        assert!(state.zoom_preview.is_some());
        let zoomed_again = state.camera.unwrap();
        let second_deadline = state.zoom_preview.as_ref().unwrap().deadline;
        state.handle_pointer_release(first_end, mouse::Button::Middle);

        let next_start = LogicalPoint::new(480.0, 390.0);
        let next_end = LogicalPoint::new(435.0, 415.0);
        state.handle_pointer_press(next_start, mouse::Button::Middle);
        assert!(state.zoom_preview.is_none());
        assert_eq!(state.projection.as_ref().unwrap().camera(), zoomed_again);
        state.handle_pointer_move(next_end);
        let final_pan_camera = camera_after_pan(zoomed_again, next_start, next_end);
        assert_eq!(state.camera, Some(final_pan_camera));
        state.handle_pointer_release(next_end, mouse::Button::Middle);
        assert!(!state.finish_due_zoom_preview(second_deadline + Duration::from_millis(500)));
        assert_eq!(state.camera, Some(final_pan_camera));
        assert_eq!(
            state.projection.as_ref().unwrap().camera(),
            final_pan_camera
        );
    }

    #[test]
    fn resize_layer_layout_and_stale_preview_never_restore_old_camera() {
        let mut state = app_state();
        state.update_zoom_preview(1.3, LogicalPoint::new(400.0, 300.0), true);
        let resized_camera = state.camera.unwrap();
        let resize_deadline = state.zoom_preview.as_ref().unwrap().deadline;
        state.handle_canvas_size(1_024.0, 768.0);
        assert!(state.zoom_preview.is_none());
        assert_eq!(state.camera, Some(resized_camera));
        let projection = state.projection.as_ref().unwrap();
        assert_eq!(projection.camera(), resized_camera);
        assert_eq!(projection.viewport().logical_size().width, 1_024.0);
        assert_eq!(projection.viewport().logical_size().height, 768.0);
        assert!(!state.finish_due_zoom_preview(resize_deadline + Duration::from_millis(500)));
        assert_eq!(state.camera, Some(resized_camera));

        state.update_zoom_preview(1.2, LogicalPoint::new(450.0, 350.0), true);
        let layer_camera = state.camera.unwrap();
        let layer_deadline = state.zoom_preview.as_ref().unwrap().deadline;
        state.set_view(ViewMode::Physical);
        assert!(state.zoom_preview.is_none());
        assert_eq!(state.view_mode, ViewMode::Physical);
        assert_eq!(
            state.projection.as_ref().unwrap().config().layers,
            ViewMode::Physical.layer_mask()
        );
        assert_eq!(state.projection.as_ref().unwrap().camera(), layer_camera);
        assert!(!state.finish_due_zoom_preview(layer_deadline + Duration::from_millis(500)));
        assert_eq!(state.camera, Some(layer_camera));

        state.update_zoom_preview(1.15, LogicalPoint::new(420.0, 280.0), true);
        let layout_deadline = state.zoom_preview.as_ref().unwrap().deadline;
        let _ = state.set_layout(LayoutMode::Hierarchical);
        assert!(state.zoom_preview.is_none());
        assert_eq!(state.layout_mode, LayoutMode::Hierarchical);
        let layout_camera = state.camera.unwrap();
        assert_eq!(state.projection.as_ref().unwrap().camera(), layout_camera);
        assert!(!state.finish_due_zoom_preview(layout_deadline + Duration::from_millis(500)));
        assert_eq!(state.camera, Some(layout_camera));

        state.update_zoom_preview(1.1, LogicalPoint::new(400.0, 300.0), true);
        let stale_deadline = state.zoom_preview.as_ref().unwrap().deadline;
        let external_camera = Camera::new(WorldPoint::new(125.0, -240.0), 1.75).unwrap();
        state.camera = Some(external_camera);
        assert!(!state.finish_due_zoom_preview(stale_deadline + Duration::from_millis(500)));
        assert!(state.zoom_preview.is_none());
        assert_eq!(state.camera, Some(external_camera));
    }

    #[test]
    fn empty_group_search_reveals_ancestors_and_locates_without_camera_or_drag_changes() {
        let mut state = empty_group_app_state();
        state.content_logical_size = Size::new(1_440.0, 900.0);
        state.set_view(ViewMode::L3);
        state.left_panel_open = false;
        state.workbench.drawer = Some(DrawerSide::Right);
        state.collapsed_groups = HashSet::from(["root".to_owned(), "parent".to_owned()]);
        state.rebuild_group_tree_index();
        assert_eq!(state.workbench.group_tree_visible_indices(), &[0]);
        assert_eq!(state.group_tree_location("empty-target"), None);

        let scene = state.scene.clone().expect("scene should exist");
        let target = FocusTarget::Group("empty-target".to_owned());
        assert!(
            state.focus_target_visible_in_layers(&scene, state.layers, &target),
            "an empty group must not be treated as hidden by the current layer"
        );

        let camera_before_select = state.camera;
        let projection_generation_before_select = state.projection_generation;
        let _ = update(&mut state, Message::SelectGroup("empty-target".to_owned()));
        assert_eq!(
            state.selection,
            Selection::Group {
                id: "empty-target".to_owned(),
                name: "空分组".to_owned(),
                member_ids: Vec::new(),
            }
        );
        assert_eq!(state.camera, camera_before_select);
        assert_eq!(state.view_mode, ViewMode::L3);
        assert_eq!(
            state.projection_generation,
            projection_generation_before_select
        );

        state.left_panel_open = false;
        state.workbench.drawer = Some(DrawerSide::Right);
        state.collapsed_groups = HashSet::from(["root".to_owned(), "parent".to_owned()]);
        state.rebuild_group_tree_index();
        assert_eq!(state.group_tree_location("empty-target"), None);

        let camera_before_search = state.camera;
        let projection_generation_before_search = state.projection_generation;
        let _ = update(
            &mut state,
            Message::SearchChanged("empty-target".to_owned()),
        );
        assert_eq!(state.workbench.selected_search_index(), Some(0));
        let _ = update(&mut state, Message::SearchSubmit);

        assert_eq!(
            state.selection,
            Selection::Group {
                id: "empty-target".to_owned(),
                name: "空分组".to_owned(),
                member_ids: Vec::new(),
            }
        );
        assert_eq!(state.camera, camera_before_search);
        assert_eq!(state.view_mode, ViewMode::L3);
        assert_eq!(
            state.projection_generation,
            projection_generation_before_search
        );
        assert!(!state.collapsed_groups.contains("root"));
        assert!(!state.collapsed_groups.contains("parent"));
        assert_eq!(state.workbench.group_tree_visible_indices(), &[0, 1, 2]);
        assert_eq!(state.group_tree_location("empty-target"), Some((0, 2)));
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 0);
        assert_eq!(
            state.workbench.group_tree_scroll_y(),
            2.0 * super::workbench::GROUP_TREE_ROW_PITCH
        );
        assert!(state.left_panel_open);
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Locate)
        );

        let node_position = node_position(&state, "n1");
        let bounds = WorldRect::point(node_position).expand(30.0);
        let group_box = GroupBox {
            id: "empty-target".to_owned(),
            name: "空分组".to_owned(),
            depth: 2,
            member_ids: Vec::new(),
            bounds_world: bounds,
            title_world: node_position,
            title_width_logical: 80.0,
        };
        state.group_list = vec![group_box.clone()];
        state.groups = Arc::new(vec![group_box]);
        state.selection = Selection::None;
        state.modifiers = keyboard::Modifiers::empty();
        let pointer = group_title_point(&state, "empty-target");
        assert!(
            state.hit_group_title(pointer).is_some(),
            "injected empty group title must be hit-testable at {pointer:?}"
        );
        state.handle_pointer_press(pointer, mouse::Button::Left);
        assert!(
            matches!(
                &state.selection,
                Selection::Group { id, member_ids, .. }
                    if id == "empty-target" && member_ids.is_empty()
            ),
            "an empty group box should still be selectable"
        );
        assert!(
            state.drag_candidate.is_none(),
            "an empty group must never create a drag candidate"
        );
        state.handle_pointer_move(LogicalPoint::new(pointer.x + 20.0, pointer.y + 10.0));
        assert!(state.drag.is_none());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn polyline_midpoint_uses_cumulative_length_and_safe_fallbacks() {
        let empty: [WorldPoint; 0] = [];
        assert_eq!(polyline_midpoint(&empty), None);

        let single = [WorldPoint::new(4.0, 5.0)];
        assert_eq!(polyline_midpoint(&single), Some(WorldPoint::new(4.0, 5.0)));

        let bent = [
            WorldPoint::new(0.0, 0.0),
            WorldPoint::new(4.0, 0.0),
            WorldPoint::new(4.0, 6.0),
        ];
        assert_eq!(polyline_midpoint(&bent), Some(WorldPoint::new(4.0, 1.0)));

        let zero_segment_then_bend = [
            WorldPoint::new(0.0, 0.0),
            WorldPoint::new(0.0, 0.0),
            WorldPoint::new(0.0, 10.0),
        ];
        assert_eq!(
            polyline_midpoint(&zero_segment_then_bend),
            Some(WorldPoint::new(0.0, 5.0))
        );

        let zero_length = [
            WorldPoint::new(7.0, 8.0),
            WorldPoint::new(7.0, 8.0),
            WorldPoint::new(7.0, 8.0),
        ];
        assert_eq!(
            polyline_midpoint(&zero_length),
            Some(WorldPoint::new(7.0, 8.0))
        );
    }

    #[test]
    fn port_locate_uses_the_scene_port_index() {
        let mut state = app_state();
        let scene = state.scene.clone().expect("scene should exist");
        let port = scene
            .snapshot()
            .ports
            .first()
            .expect("demo should contain ports")
            .clone();
        let target = FocusTarget::Port(port.id.clone());
        assert!(state.focus_target_visible_in_layers(&scene, state.layers, &target));
        let _ = state.locate_focus_target(&target);
        assert!(matches!(
            &state.selection,
            Selection::Port { id, node_id, .. }
                if id == &port.id && node_id == &port.node_id
        ));
        state.tile_pool.cancel_all();
    }

    #[test]
    fn group_tree_cache_tracks_collapse_pages_locate_and_scene_reload() {
        let mut state = app_state();
        state.summary.as_mut().unwrap().group_tree = synthetic_group_tree();
        state.collapsed_groups = HashSet::from(["root".to_owned()]);
        state.rebuild_group_tree_index();
        assert_eq!(state.workbench.group_tree_visible_indices(), &[0]);
        assert_eq!(state.group_tree_location("child035"), None);

        state.toggle_group("root");
        assert_eq!(state.collapsed_groups.len(), 0);
        assert_eq!(
            state.workbench.group_tree_visible_indices(),
            (0..=40).collect::<Vec<_>>()
        );
        assert_eq!(state.workbench.page(super::PanelPage::GroupTree), 0);
        assert_eq!(state.group_tree_location("child035"), Some((1, 5)));

        state.workbench.set_page(super::PanelPage::GroupTree, 1);
        state.toggle_group("root");
        assert!(state.collapsed_groups.contains("root"));
        assert_eq!(state.workbench.group_tree_visible_indices(), &[0]);
        assert_eq!(state.workbench.page(super::PanelPage::GroupTree), 0);
        assert_eq!(state.group_tree_location("child035"), None);

        state.workbench.set_page(super::PanelPage::GroupTree, 1);
        let _ = state.reveal_group_in_tree("child035");
        assert!(!state.collapsed_groups.contains("root"));
        assert_eq!(state.workbench.page(super::PanelPage::GroupTree), 1);
        assert_eq!(state.group_tree_location("child035"), Some((1, 5)));

        state.accept_normal_loaded(
            load_sample().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Sample)),
        );
        state.tile_pool.cancel_all();
        assert_eq!(state.workbench.page(super::PanelPage::GroupTree), 0);
        assert_eq!(state.group_tree_location("child035"), None);
        assert_eq!(
            state.workbench.group_tree_visible_indices().len(),
            state.summary.as_ref().unwrap().group_tree.len()
        );
        assert!(state.group_tree_location("north").is_some());
        assert!(state.group_tree_location("room-a").is_some());
    }

    #[test]
    fn external_reprojection_cancels_uncommitted_drag_without_moving_or_ghosting() {
        fn run_case(operation: impl FnOnce(&mut AppState, &str)) {
            let mut state = app_state();
            let (node_id, positions) = start_node_drag(&mut state);
            operation(&mut state, &node_id);
            assert_drag_cancelled(&state, &node_id, &positions);
            state.tile_pool.cancel_all();
        }

        run_case(|state, _| state.handle_canvas_size(1_024.0, 768.0));
        run_case(|state, _| {
            let _ = state.handle_window_event(window::Id::unique(), window::Event::Rescaled(1.5));
            assert_eq!(state.dpi_scale, 1.5);
        });
        run_case(|state, _| state.set_view(ViewMode::Physical));
        run_case(|state, _| state.zoom_to(1.4, None));
        run_case(|state, node_id| {
            let _ = state.locate_focus_target(&FocusTarget::Node(node_id.to_owned()));
        });
        run_case(|state, _| {
            state.view_generation = state.view_generation.wrapping_add(1).max(1);
            let _ = state.rebuild_projection(state.base_projection_config(), None);
        });
    }

    #[test]
    fn search_locate_uses_preview_camera_for_return_and_builds_one_target_projection() {
        let mut state = app_state();
        state.accept_normal_loaded(
            load_sample().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Sample)),
        );
        state.tile_pool.cancel_all();
        state.set_view(ViewMode::L3);
        let l3 = ViewMode::L3.layer_mask();
        let target_id = state
            .scene
            .as_ref()
            .expect("scene should exist")
            .snapshot()
            .nodes
            .iter()
            .find(|node| node.layers.bits() & l3.bits() == 0)
            .expect("sample should contain a physical-only node")
            .id
            .clone();
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };
        let old_selection = state.selection.clone();
        state.update_zoom_preview(1.35, LogicalPoint::new(400.0, 300.0), true);
        let preview_camera = state.camera.expect("preview camera should exist");
        let generation_before = state.projection_generation;
        assert!(state.zoom_preview.is_some());

        state.workbench.set_query(
            target_id.clone(),
            state.scene.as_deref(),
            state.summary.as_ref(),
        );
        assert_eq!(state.workbench.selected_search_index(), Some(0));
        let _ = state.activate_search_result(0);

        assert!(state.zoom_preview.is_none());
        assert!(state.model.preview.is_none());
        assert_eq!(state.projection_generation, generation_before + 1);
        let saved = state
            .temporary_returns
            .back()
            .expect("cross-layer search should retain a return snapshot");
        assert_eq!(saved.kind, TemporaryReturnKind::Locate);
        assert_eq!(saved.camera, Some(preview_camera));
        assert_eq!(saved.selection, old_selection);
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        let target_camera = state.camera.expect("target camera should exist");
        assert!((target_camera.zoom - preview_camera.zoom.clamp(0.75, 2.0)).abs() < 1.0e-12);
        assert_eq!(
            state
                .projection
                .as_ref()
                .expect("projection should exist")
                .camera(),
            target_camera
        );
        state.tile_pool.cancel_all();
    }

    #[test]
    fn filtered_search_reveals_hidden_link_and_escape_restores_every_workbench_field() {
        let mut state = app_state();
        state.accept_normal_loaded(
            load_builtin(BuiltinNetwork::BranchHa).unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::BranchHa)),
        );
        state.loading = false;
        state.load_cancel = None;
        state.tile_pool.cancel_all();
        state.content_logical_size = Size::new(1_440.0, 900.0);
        state.right_tab = RightTab::Relations;
        state.left_panel_open = false;
        state.workbench.drawer = Some(DrawerSide::Right);
        state.selection = Selection::Node {
            id: "n01".to_owned(),
        };
        state.workbench.set_page(PanelPage::GroupTree, 1);
        state.workbench.set_group_tree_scroll_y(37.5);
        state.workbench.set_page(PanelPage::NodePorts, 2);
        state.workbench.set_page(PanelPage::RelationDirect, 2);
        state.workbench.set_page(PanelPage::IncidentLinks, 1);
        state.workbench.move_plane_page(1, 7);
        state
            .workbench
            .set_navigation_category(NavigationCategory::Roles);
        state.set_link_plane(Some("underlay".to_owned()));
        state.select_layer(topo_core::Layer::L2);
        let saved_layers = state.layers;
        let saved_plane = state.link_plane.clone();
        let saved_selection = state.selection.clone();
        let saved_camera = Camera::new(WorldPoint::new(-1_234.0, 567.0), 1.15).unwrap();
        state.camera = Some(saved_camera);
        state.view_generation = state.view_generation.wrapping_add(1).max(1);
        let _ = state.rebuild_projection(state.base_projection_config(), None);
        let saved_pages = state.workbench.page_snapshot();
        let generation_before = state.projection_generation;
        let target_id = "br-l3-ac-ap1-tunnel".to_owned();

        let _ = update(&mut state, Message::SearchChanged(target_id.clone()));
        let _ = update(&mut state, Message::SearchSubmit);

        assert_eq!(
            state.selection,
            Selection::Link {
                id: target_id.clone()
            }
        );
        let saved = state
            .temporary_returns
            .back()
            .expect("filtered search should retain a return snapshot");
        assert_eq!(saved.kind, TemporaryReturnKind::Locate);
        assert_eq!(saved.layers, saved_layers);
        assert_eq!(saved.link_plane, saved_plane);
        assert_eq!(saved.selection, saved_selection);
        assert_eq!(saved.camera, Some(saved_camera));
        assert_eq!(saved.right_tab, RightTab::Relations);
        assert!(saved.right_panel_open);
        assert_eq!(saved.pages, saved_pages);
        assert_eq!(saved.pages.plane_page, 1);
        assert_eq!(state.view_mode, ViewMode::Comprehensive);
        assert_eq!(state.layers, ViewMode::Comprehensive.layer_mask());
        assert_eq!(state.link_plane, None);
        state.workbench.move_plane_page(-1, 7);
        state.right_panel_open = false;
        assert_eq!(state.workbench.plane_page(7), 0);
        assert_eq!(
            state
                .projection
                .as_ref()
                .expect("projection should exist")
                .config()
                .link_plane,
            None
        );
        assert!(state.projection_generation > generation_before);
        assert!(!state.workbench.search_focused);

        let _ = state.handle_escape();
        assert_eq!(state.view_mode, ViewMode::L2);
        assert_eq!(state.layers, saved_layers);
        assert_eq!(state.link_plane, saved_plane);
        assert_eq!(state.selection, saved_selection);
        assert_eq!(state.camera, Some(saved_camera));
        assert_eq!(state.right_tab, RightTab::Relations);
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 1);
        assert_eq!(state.workbench.group_tree_scroll_y(), 37.5);
        assert_eq!(state.workbench.page(PanelPage::NodePorts), 2);
        assert_eq!(state.workbench.page(PanelPage::RelationDirect), 2);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 1);
        assert_eq!(state.workbench.plane_page(7), 1);
        assert_eq!(
            state.workbench.navigation_category(),
            NavigationCategory::Roles
        );
        assert!(state.right_panel_open);
        assert!(!state.left_panel_open);
        assert_eq!(state.workbench.drawer, Some(DrawerSide::Right));
        assert_eq!(
            state
                .projection
                .as_ref()
                .expect("restored projection should exist")
                .config()
                .link_plane,
            saved_plane
        );
        assert!(state.temporary_returns.is_empty());

        state.set_link_plane(Some("underlay".to_owned()));
        state.select_layer(topo_core::Layer::Physical);
        let physical_camera = state.camera;
        let plane_target = "br-phy-fw-hb".to_owned();
        let _ = update(&mut state, Message::SearchChanged(plane_target.clone()));
        let _ = update(&mut state, Message::SearchSubmit);
        assert_eq!(state.selection, Selection::Link { id: plane_target });
        assert_eq!(state.view_mode, ViewMode::Physical);
        assert_eq!(state.layers, ViewMode::Physical.layer_mask());
        assert_eq!(state.link_plane, None);
        let _ = state.handle_escape();
        assert_eq!(state.view_mode, ViewMode::Physical);
        assert_eq!(state.layers, ViewMode::Physical.layer_mask());
        assert_eq!(state.link_plane.as_deref(), Some("underlay"));
        assert_eq!(state.camera, physical_camera);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn collapsed_group_search_restores_camera_selection_tree_pages_scroll_and_sidebars() {
        let mut state = app_state();
        state.accept_normal_loaded(
            load_sample().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Sample)),
        );
        state.tile_pool.cancel_all();
        state.content_logical_size = Size::new(1_440.0, 900.0);
        state.left_panel_open = false;
        state.workbench.drawer = Some(DrawerSide::Right);
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };
        let old_selection = state.selection.clone();
        let old_camera = Camera::new(WorldPoint::new(-12_345.0, 23_456.0), 0.91).unwrap();
        state.camera = Some(old_camera);
        state.view_generation = state.view_generation.wrapping_add(1).max(1);
        let _ = state.rebuild_projection(state.base_projection_config(), None);
        let original_collapsed = HashSet::from(["north".to_owned(), "room-a".to_owned()]);
        state.collapsed_groups = original_collapsed.clone();
        state.rebuild_group_tree_index();
        let original_visible = state.workbench.group_tree_visible_indices().to_vec();
        assert_eq!(original_visible, vec![0]);
        state.workbench.set_page(PanelPage::GroupTree, 1);
        state.workbench.set_group_tree_scroll_y(111.5);
        state.workbench.set_page(PanelPage::DatacomIssues, 1);
        state.workbench.set_page(PanelPage::NodePorts, 2);
        state.workbench.set_page(PanelPage::RelationDirect, 2);
        state.workbench.set_page(PanelPage::IncidentLinks, 2);
        let scene = state.scene.clone().expect("scene should exist");
        let target = FocusTarget::Group("room-a".to_owned());
        assert!(state.focus_target_visible_in_layers(&scene, state.layers, &target));

        state.workbench.set_query(
            "room-a".to_owned(),
            state.scene.as_deref(),
            state.summary.as_ref(),
        );
        assert_eq!(state.workbench.selected_search_index(), Some(0));
        let _ = state.activate_search_result(0);

        let saved = state
            .temporary_returns
            .back()
            .expect("collapsed group search should retain a return snapshot");
        assert_eq!(saved.kind, TemporaryReturnKind::Locate);
        assert_eq!(saved.camera, Some(old_camera));
        assert_eq!(saved.selection, old_selection);
        assert_eq!(saved.collapsed_groups, original_collapsed);
        assert_eq!(saved.group_tree_page, 1);
        assert_eq!(saved.group_tree_scroll_y, 111.5);
        assert_eq!(saved.pages.panel_pages.get(&PanelPage::NodePorts), Some(&2));
        assert_eq!(
            saved.pages.relation_pages.get(&PanelPage::RelationDirect),
            Some(&2)
        );
        assert!(!saved.left_panel_open);
        assert_eq!(saved.drawer, Some(DrawerSide::Right));
        assert!(!state.collapsed_groups.contains("north"));
        assert!(state.collapsed_groups.contains("room-a"));
        assert_eq!(state.workbench.group_tree_visible_indices(), &[0, 1]);
        let (target_page, target_row) = state
            .group_tree_location("room-a")
            .expect("target group should be visible");
        assert_eq!(target_page, 0);
        assert_eq!(
            state.workbench.group_tree_scroll_y(),
            target_row as f32 * super::workbench::GROUP_TREE_ROW_PITCH
        );
        assert!(state.left_panel_open);
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 0);
        assert_eq!(state.workbench.page(PanelPage::DatacomIssues), 1);
        assert_eq!(state.workbench.page(PanelPage::NodePorts), 0);
        assert_eq!(state.workbench.page(PanelPage::RelationDirect), 0);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 2);
        assert!(matches!(
            &state.selection,
            Selection::Group { id, .. } if id == "room-a"
        ));
        assert_ne!(state.camera, Some(old_camera));

        let _ = state.handle_escape();
        assert_eq!(state.camera, Some(old_camera));
        assert_eq!(state.selection, old_selection);
        assert_eq!(state.collapsed_groups, original_collapsed);
        assert_eq!(
            state.workbench.group_tree_visible_indices(),
            original_visible
        );
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 1);
        assert_eq!(state.workbench.group_tree_scroll_y(), 111.5);
        assert_eq!(state.workbench.page(PanelPage::DatacomIssues), 1);
        assert_eq!(state.workbench.page(PanelPage::NodePorts), 2);
        assert_eq!(state.workbench.page(PanelPage::RelationDirect), 2);
        assert_eq!(state.workbench.page(PanelPage::IncidentLinks), 2);
        assert!(!state.left_panel_open);
        assert_eq!(state.workbench.drawer, Some(DrawerSide::Right));
        assert!(state.temporary_returns.is_empty());

        let visible_target_collapsed = HashSet::from(["north".to_owned()]);
        state.collapsed_groups = visible_target_collapsed.clone();
        state.rebuild_group_tree_index();
        state.content_logical_size = Size::new(1_000.0, 900.0);
        state.left_panel_open = false;
        state.workbench.drawer = None;
        state.workbench.set_page(PanelPage::GroupTree, 1);
        state.workbench.set_group_tree_scroll_y(77.0);
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };
        let second_selection = state.selection.clone();
        state.workbench.set_query(
            "north".to_owned(),
            state.scene.as_deref(),
            state.summary.as_ref(),
        );
        assert_eq!(state.workbench.selected_search_index(), Some(0));
        let _ = state.activate_search_result(0);

        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::Locate)
        );
        assert_eq!(state.collapsed_groups, visible_target_collapsed);
        assert_eq!(state.workbench.group_tree_visible_indices(), &[0]);
        assert!(state.collapsed_groups.contains("north"));
        assert_eq!(state.workbench.drawer, Some(DrawerSide::Left));
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 0);
        assert_eq!(state.workbench.group_tree_scroll_y(), 0.0);

        let _ = state.return_from_locate();
        assert_eq!(state.camera, Some(old_camera));
        assert_eq!(state.selection, second_selection);
        assert_eq!(state.collapsed_groups, visible_target_collapsed);
        assert_eq!(state.workbench.page(PanelPage::GroupTree), 1);
        assert_eq!(state.workbench.group_tree_scroll_y(), 77.0);
        assert!(!state.left_panel_open);
        assert_eq!(state.workbench.drawer, None);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn modifier_clicks_add_and_toggle_nodes_through_the_pointer_pipeline() {
        let mut state = app_state();
        let pe = node_logical_point(&state, "pe-01");
        let ag = node_logical_point(&state, "ag-01");
        let as07 = node_logical_point(&state, "as-07");
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };

        state.modifiers = keyboard::Modifiers::SHIFT;
        state.handle_pointer_press(ag, mouse::Button::Left);
        state.handle_pointer_release(ag, mouse::Button::Left);
        assert_eq!(selected_node_ids(&state.selection), vec!["pe-01", "ag-01"]);

        state.modifiers = keyboard::Modifiers::CTRL;
        state.handle_pointer_press(pe, mouse::Button::Left);
        state.handle_pointer_release(pe, mouse::Button::Left);
        assert_eq!(
            state.selection,
            Selection::Node {
                id: "ag-01".to_owned()
            }
        );

        state.modifiers = keyboard::Modifiers::COMMAND;
        state.handle_pointer_press(as07, mouse::Button::Left);
        state.handle_pointer_release(as07, mouse::Button::Left);
        assert_eq!(selected_node_ids(&state.selection), vec!["ag-01", "as-07"]);
    }

    #[test]
    fn marquee_is_reverse_safe_center_based_and_select_all_is_layer_aware() {
        let mut state = app_state();
        let scene = state.scene.as_ref().expect("scene should exist");
        let projection = state.projection.as_ref().expect("projection should exist");
        let pe_index = scene.node_index("pe-01").unwrap();
        let pe_center = projection.world_to_logical(node_position(&state, "pe-01"));
        let forward = super::selection::marquee_node_indices(
            scene,
            projection,
            LogicalPoint::new(pe_center.x - 0.01, pe_center.y - 0.01),
            LogicalPoint::new(pe_center.x + 0.01, pe_center.y + 0.01),
        );
        let reverse = super::selection::marquee_node_indices(
            scene,
            projection,
            LogicalPoint::new(pe_center.x + 0.01, pe_center.y + 0.01),
            LogicalPoint::new(pe_center.x - 0.01, pe_center.y - 0.01),
        );
        assert_eq!(forward, reverse);
        assert!(forward.contains(&pe_index));

        let edge_only = super::selection::marquee_node_indices(
            scene,
            projection,
            LogicalPoint::new(pe_center.x - 24.0, pe_center.y - 0.01),
            LogicalPoint::new(pe_center.x - 0.01, pe_center.y + 0.01),
        );
        assert!(!edge_only.contains(&pe_index));

        state.set_view(ViewMode::L3);
        let l3 = ViewMode::L3.layer_mask();
        let expected = state
            .scene
            .as_ref()
            .unwrap()
            .snapshot()
            .nodes
            .iter()
            .filter(|node| node.layers.bits() & l3.bits() != 0)
            .map(|node| node.id.clone())
            .collect::<Vec<_>>();
        assert!(state.select_all_visible_nodes());
        let selected = selected_node_ids(&state.selection);
        assert_eq!(
            selected,
            expected.iter().map(String::as_str).collect::<Vec<_>>()
        );
        assert!(selected.contains(&"pe-01"));
        assert!(selected.contains(&"ag-01"));
    }

    #[test]
    fn overview_marquee_hits_proxy_centers_and_returns_unique_real_members() {
        let loaded = load_demo().unwrap();
        let scene = loaded.scene;
        let projection = projection_for(&scene, 0.1);
        assert_eq!(projection.detail_level(), DetailLevel::Overview);
        let view = projection
            .aggregate_view(&scene, &|| false)
            .unwrap()
            .unwrap();
        let representation = view
            .representations
            .iter()
            .find(|representation| representation.is_aggregate())
            .expect("demo should contain an overview aggregate");
        let center = projection.world_to_logical(representation.center_world);
        let start = LogicalPoint::new(center.x + 0.25, center.y + 0.25);
        let end = LogicalPoint::new(center.x - 0.25, center.y - 0.25);
        let hits = super::selection::marquee_node_indices(&scene, &projection, start, end);
        let mut expected = representation
            .member_indices
            .iter()
            .copied()
            .filter(|index| projection.node_draw_visible(*index))
            .collect::<Vec<_>>();
        expected.sort_unstable();
        expected.dedup();
        assert_eq!(hits, expected);
        assert!(hits.windows(2).all(|pair| pair[0] < pair[1]));

        let missed_center = super::selection::marquee_node_indices(
            &scene,
            &projection,
            LogicalPoint::new(center.x + 0.25, center.y + 0.25),
            LogicalPoint::new(center.x + 0.75, center.y + 0.75),
        );
        assert!(expected
            .iter()
            .all(|member| !missed_center.contains(member)));
    }

    #[test]
    fn hidden_members_stay_selected_and_plain_multi_drag_only_moves_visible_nodes() {
        let mut state = app_state();
        state.set_view(ViewMode::L3);
        let helper_member_ids = vec!["pe-01".to_owned(), "ag-01".to_owned(), "as-07".to_owned()];
        state.selection = Selection::Nodes {
            ids: helper_member_ids.clone().into(),
        };
        let counts = state.selection_counts();
        assert_eq!((counts.total, counts.hidden), (3, 1));

        let initial = state.scene.as_ref().unwrap().positions().to_vec();
        let starts = state.selected_start_positions(None);
        assert_eq!(starts.len(), 2);
        assert!(starts.iter().all(|(index, _)| {
            *index != state.scene.as_ref().unwrap().node_index("as-07").unwrap()
        }));

        let start_pointer = LogicalPoint::new(120.0, 120.0);
        let end_pointer = LogicalPoint::new(140.0, 130.0);
        state.drag_candidate = Some(DragCandidate::Nodes {
            node_id: "pe-01".to_owned(),
            start_pointer,
            start_positions: starts,
            collapse_to_single: true,
        });
        state.begin_drag_from_candidate(end_pointer);
        state.finish_drag(end_pointer);

        let scene = state.scene.as_ref().unwrap();
        let zoom = state.projection.as_ref().unwrap().camera().zoom;
        let delta = WorldPoint::new(20.0 / zoom, 10.0 / zoom);
        for id in ["pe-01", "ag-01"] {
            let index = scene.node_index(id).unwrap();
            let before = initial[index as usize];
            assert_eq!(
                scene.node_position(index).unwrap(),
                WorldPoint::new(before.x + delta.x, before.y + delta.y)
            );
        }
        let hidden_index = scene.node_index("as-07").unwrap();
        assert_eq!(
            scene.node_position(hidden_index),
            Some(initial[hidden_index as usize])
        );
        assert_eq!(
            selected_node_ids(&state.selection),
            vec!["pe-01", "ag-01", "as-07"]
        );
        assert_eq!(state.selection_counts().hidden, 1);
        assert!(state
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains("另有 1 个隐藏成员未移动"));
        assert!(state.geometry_history.can_undo());

        state.undo_geometry();
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
    }

    #[test]
    fn group_drag_still_moves_hidden_descendants() {
        let mut state = app_state();
        state.set_view(ViewMode::L3);
        let member_ids = vec!["ag-01".to_owned(), "as-07".to_owned()];
        state.selection = Selection::Group {
            id: "room-a".to_owned(),
            name: "A 机房".to_owned(),
            member_ids: member_ids.clone(),
        };
        let initial = state.scene.as_ref().unwrap().positions().to_vec();
        let starts = state.group_start_positions(&member_ids);
        assert_eq!(starts.len(), 2);
        let pointer = LogicalPoint::new(90.0, 70.0);
        state.drag_candidate = Some(DragCandidate::Group {
            group_id: "room-a".to_owned(),
            start_pointer: pointer,
            start_positions: starts,
        });
        state.begin_drag_from_candidate(LogicalPoint::new(110.0, 85.0));
        state.finish_drag(LogicalPoint::new(110.0, 85.0));

        let scene = state.scene.as_ref().unwrap();
        for id in ["ag-01", "as-07"] {
            let index = scene.node_index(id).unwrap();
            assert_ne!(
                scene.node_position(index),
                Some(initial[index as usize]),
                "{id} should move even when hidden by the current layer"
            );
        }
        assert_eq!(state.selection_counts().hidden, 1);
    }

    #[test]
    fn explicit_group_selection_survives_shift_and_hidden_members_follow_only_whole_groups() {
        let mut state = app_state();
        state.set_view(ViewMode::L3);
        let office_title = group_title_point(&state, "grp-office");
        state.modifiers = keyboard::Modifiers::empty();
        state.handle_pointer_press(office_title, mouse::Button::Left);
        state.handle_pointer_release(office_title, mouse::Button::Left);
        let office_selection = state.selection.clone();
        assert!(matches!(
            &office_selection,
            Selection::Group { id, .. } if id == "grp-office"
        ));

        state.modifiers = keyboard::Modifiers::SHIFT;
        state.handle_pointer_press(office_title, mouse::Button::Left);
        state.handle_pointer_release(office_title, mouse::Button::Left);
        assert_eq!(state.selection, office_selection);
        assert_eq!(state.selected_group_source_ids(), vec!["grp-office"]);

        let production_title = group_title_point(&state, "grp-production");
        state.handle_pointer_press(production_title, mouse::Button::Left);
        state.handle_pointer_release(production_title, mouse::Button::Left);
        assert_eq!(
            state.selected_group_source_ids(),
            vec!["grp-office", "grp-production"]
        );
        assert_eq!(selected_node_ids(&state.selection).len(), 12);
        assert_eq!(state.selected_start_positions(None).len(), 12);

        let initial = state.scene.as_ref().unwrap().positions().to_vec();
        let ag01 = node_logical_point(&state, "ag-01");
        state.modifiers = keyboard::Modifiers::empty();
        state.handle_pointer_press(ag01, mouse::Button::Left);
        let moved_to = LogicalPoint::new(ag01.x + 12.0, ag01.y + 8.0);
        state.handle_pointer_move(moved_to);
        state.handle_pointer_release(moved_to, mouse::Button::Left);

        let scene = state.scene.as_ref().unwrap();
        let zoom = state.projection.as_ref().unwrap().camera().zoom;
        let delta = WorldPoint::new(12.0 / zoom, 8.0 / zoom);
        for id in [
            "ag-01", "ag-02", "ag-03", "ag-04", "as-01", "as-02", "as-03", "as-04", "as-05",
            "as-06", "as-07", "as-08",
        ] {
            let index = scene.node_index(id).unwrap();
            let before = initial[index as usize];
            assert_eq!(
                scene.node_position(index).unwrap(),
                WorldPoint::new(before.x + delta.x, before.y + delta.y),
                "{id} should move as part of an explicit whole group"
            );
        }
        assert!(state
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains("含 10 个隐藏成员"));

        state.undo_geometry();
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
        state.modifiers = keyboard::Modifiers::COMMAND;
        let ag01 = node_logical_point(&state, "ag-01");
        state.handle_pointer_press(ag01, mouse::Button::Left);
        state.handle_pointer_release(ag01, mouse::Button::Left);
        assert_eq!(state.selected_group_source_ids(), vec!["grp-production"]);
        assert!(!selected_node_ids(&state.selection).contains(&"ag-01"));

        let before_partial_drag = state.scene.as_ref().unwrap().positions().to_vec();
        let ag03 = node_logical_point(&state, "ag-03");
        state.modifiers = keyboard::Modifiers::empty();
        state.handle_pointer_press(ag03, mouse::Button::Left);
        let moved_to = LogicalPoint::new(ag03.x + 9.0, ag03.y + 7.0);
        state.handle_pointer_move(moved_to);
        state.handle_pointer_release(moved_to, mouse::Button::Left);

        let scene = state.scene.as_ref().unwrap();
        let zoom = state.projection.as_ref().unwrap().camera().zoom;
        let delta = WorldPoint::new(9.0 / zoom, 7.0 / zoom);
        for id in ["ag-03", "ag-04", "as-05", "as-06", "as-07", "as-08"] {
            let index = scene.node_index(id).unwrap();
            let before = before_partial_drag[index as usize];
            assert_eq!(
                scene.node_position(index).unwrap(),
                WorldPoint::new(before.x + delta.x, before.y + delta.y),
                "{id} belongs to the remaining explicit group"
            );
        }
        for id in ["ag-01", "ag-02", "as-01", "as-02", "as-03", "as-04"] {
            let index = scene.node_index(id).unwrap();
            assert_eq!(
                scene.node_position(index).unwrap(),
                before_partial_drag[index as usize],
                "{id} must not move after its group membership was changed"
            );
        }
        assert!(state
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains("含 5 个隐藏成员，另有 5 个隐藏成员未移动"));
    }

    #[test]
    fn undo_redo_tracks_saved_positions_and_keeps_the_latest_camera() {
        let mut state = app_state();
        let initial = state.scene.as_ref().unwrap().positions().to_vec();
        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(155.0, 145.0));
        let moved = state.scene.as_ref().unwrap().positions().to_vec();
        assert_ne!(moved, initial);
        assert!(state.modified);
        assert!(state.geometry_history.can_undo());

        state.saved_positions = moved.clone();
        state.refresh_modified();
        assert!(!state.modified);

        let latest_camera = state.camera.unwrap();
        let outside_camera = Camera::new(
            WorldPoint::new(
                latest_camera.center_world.x + 321.0,
                latest_camera.center_world.y - 123.0,
            ),
            latest_camera.zoom * 1.1,
        )
        .unwrap();
        state.camera = Some(outside_camera);
        state.view_generation = state.view_generation.wrapping_add(1).max(1);
        assert!(state
            .rebuild_projection(state.base_projection_config(), None)
            .is_some());

        state.undo_geometry();
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
        assert_eq!(state.camera, Some(outside_camera));
        assert!(state.modified);
        assert!(state.geometry_history.can_redo());
        assert!(!state.geometry_history.can_undo());
        assert_eq!(
            state.model.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );

        state.redo_geometry();
        assert_eq!(state.scene.as_ref().unwrap().positions(), moved.as_slice());
        assert_eq!(state.camera, Some(outside_camera));
        assert!(!state.modified);
        assert!(state.geometry_history.can_undo());
        assert!(!state.geometry_history.can_redo());
        assert_eq!(
            state.model.scene.as_ref().unwrap().positions(),
            moved.as_slice()
        );
    }

    #[test]
    fn stale_layout_saved_callback_cannot_mutate_a_new_or_replacing_document() {
        let mut state = app_state();
        let positions_a = state.scene.as_ref().unwrap().positions().to_vec();
        let generation_a = state.document_generation;
        let _ = state.begin_save_layout_to(
            PathBuf::from("a.topo.json"),
            state.scene.clone().unwrap(),
            false,
        );
        let identity_a = state.save_in_flight.unwrap();
        assert_eq!(identity_a.document_generation, generation_a);

        state.accept_normal_loaded(
            load_sample().unwrap(),
            Some(SceneOrigin::Builtin(BuiltinNetwork::Sample)),
        );
        let generation_b = state.document_generation;
        assert_ne!(generation_b, generation_a);
        assert!(state.save_in_flight.is_none());
        let baseline_b = state.saved_positions.clone();
        let _ = state.begin_save_layout_to(
            PathBuf::from("b.topo.json"),
            state.scene.clone().unwrap(),
            true,
        );
        let identity_b = state.save_in_flight.unwrap();
        assert_eq!(identity_b.document_generation, generation_b);
        state.pending_replacement = Some(PendingReplacement {
            destination: PendingDestination::Builtin(BuiltinNetwork::Campus),
            error: Some("B 仍在等待".to_owned()),
        });
        state.notice = Some(WorkbenchNotice {
            text: "B 的提示".to_owned(),
            tone: NoticeTone::Neutral,
        });

        let _ = state.handle_layout_saved(
            PathBuf::from("a.topo.json"),
            Ok(()),
            identity_a,
            state.edit_version,
            positions_a,
            true,
        );

        assert_eq!(state.save_in_flight, Some(identity_b));
        assert_eq!(state.saved_positions, baseline_b);
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("B 的提示")
        );
        assert_eq!(
            state
                .pending_replacement
                .as_ref()
                .and_then(|pending| pending.error.as_deref()),
            Some("B 仍在等待")
        );
    }

    #[test]
    fn same_document_save_survives_undo_and_records_newer_unsaved_positions() {
        let mut state = app_state();
        let initial = state.scene.as_ref().unwrap().positions().to_vec();
        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(155.0, 145.0));
        let saved_positions = state.scene.as_ref().unwrap().positions().to_vec();
        assert_ne!(saved_positions, initial);

        let version = state.edit_version;
        let _ = state.begin_save_layout_to(
            PathBuf::from("same.topo.json"),
            state.scene.clone().unwrap(),
            false,
        );
        let identity = state.save_in_flight.unwrap();
        assert_eq!(identity.document_generation, state.document_generation);

        let session_before_undo = state.session_id;
        state.undo_geometry();
        assert_ne!(state.session_id, session_before_undo);
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
        assert_eq!(identity.document_generation, state.document_generation);

        let _ = state.handle_layout_saved(
            PathBuf::from("same.topo.json"),
            Ok(()),
            identity,
            version,
            saved_positions.clone(),
            false,
        );

        assert!(state.save_in_flight.is_none());
        assert_eq!(state.saved_positions, saved_positions);
        assert!(state.modified);
        assert!(state
            .notice
            .as_ref()
            .unwrap()
            .text
            .contains("保存后仍有新更改"));
    }

    #[test]
    fn layout_undo_redo_restores_positions_and_mode_without_rewinding_camera() {
        let mut state = app_state();
        let initial = state.scene.as_ref().unwrap().positions().to_vec();
        let _ = state.set_layout(LayoutMode::Circular);
        let circular = state.scene.as_ref().unwrap().positions().to_vec();
        assert_ne!(circular, initial);
        assert_eq!(state.layout_mode, LayoutMode::Circular);
        assert!(state.geometry_history.can_undo());

        let fitted = state.camera.unwrap();
        let latest_camera = Camera::new(
            WorldPoint::new(fitted.center_world.x - 420.0, fitted.center_world.y + 240.0),
            fitted.zoom,
        )
        .unwrap();
        state.camera = Some(latest_camera);
        state.view_generation = state.view_generation.wrapping_add(1).max(1);
        assert!(state
            .rebuild_projection(state.base_projection_config(), None)
            .is_some());

        state.undo_geometry();
        assert_eq!(state.layout_mode, LayoutMode::Auto);
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
        assert_eq!(state.camera, Some(latest_camera));
        assert!(!state.modified);
        assert!(state.geometry_history.can_redo());

        state.redo_geometry();
        assert_eq!(state.layout_mode, LayoutMode::Circular);
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            circular.as_slice()
        );
        assert_eq!(state.camera, Some(latest_camera));
        assert!(state.modified);
        assert!(!state.geometry_history.can_redo());
    }

    #[test]
    fn no_change_cancel_and_failed_drags_do_not_pollute_history_or_redo() {
        let mut state = app_state();
        let initial = state.scene.as_ref().unwrap().positions().to_vec();
        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(155.0, 145.0));
        let moved = state.scene.as_ref().unwrap().positions().to_vec();
        assert_ne!(moved, initial);
        state.undo_geometry();
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
        assert!(state.geometry_history.can_redo());
        assert_eq!(state.geometry_history.undo_len(), 0);

        let edit_version = state.edit_version;
        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(120.0, 120.0));
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
        assert_eq!(state.edit_version, edit_version);
        assert_eq!(state.geometry_history.undo_len(), 0);
        assert!(state.geometry_history.can_redo());
        assert!(!state.modified);

        let (_, _) = start_node_drag(&mut state);
        state.cancel_drag();
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
        assert_eq!(state.edit_version, edit_version);
        assert_eq!(state.geometry_history.undo_len(), 0);
        assert!(state.geometry_history.can_redo());

        state.drag = Some(DragState {
            group_id: None,
            start_pointer: LogicalPoint::new(0.0, 0.0),
            start_positions: vec![(u32::MAX, initial[0])],
            moving_nodes: vec![u32::MAX],
            moving_links: Vec::new(),
            delta_world: WorldPoint::new(0.0, 0.0),
        });
        state.finish_drag(LogicalPoint::new(10.0, 0.0));
        assert!(state.drag.is_none());
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            initial.as_slice()
        );
        assert_eq!(state.edit_version, edit_version);
        assert_eq!(state.geometry_history.undo_len(), 0);
        assert!(state.geometry_history.can_redo());

        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(155.0, 145.0));
        assert!(state.geometry_history.can_undo());
        assert!(!state.geometry_history.can_redo());
    }

    #[test]
    fn fit_selection_uses_member_bounds_and_without_selection_fits_the_scene() {
        let mut state = app_state();
        let scene = state.scene.as_ref().unwrap();
        let mut expected = WorldRect::empty();
        for id in ["pe-01", "ag-01"] {
            let index = scene.node_index(id).unwrap();
            expected = expected.union(scene.node_bounds(index).unwrap());
        }
        let viewport = topo_render::LogicalSize::new(800.0, 600.0);
        let expected_camera = Camera::fit_all(expected, viewport, 72.0).unwrap();

        state.selection = Selection::Nodes {
            ids: vec!["pe-01".to_owned(), "ag-01".to_owned()].into(),
        };
        assert!(state.fit_selection());
        assert_eq!(state.camera, Some(expected_camera));

        state.selection = Selection::Group {
            id: "north".to_owned(),
            name: "北区".to_owned(),
            member_ids: vec!["pe-01".to_owned(), "ag-01".to_owned()],
        };
        assert!(state.fit_selection());
        assert_eq!(state.camera, Some(expected_camera));

        let aggregate_selection = Selection::Aggregate {
            key: "test".to_owned(),
            member_ids: vec!["pe-01".to_owned(), "ag-01".to_owned()],
            center_world: WorldPoint::new(-9_999.0, 9_999.0),
        };
        state.selection = aggregate_selection.clone();
        let aggregate_camera = Camera::new(expected.center(), expected_camera.zoom * 0.5).unwrap();
        state.camera = Some(aggregate_camera);
        state.view_generation = state.view_generation.wrapping_add(1).max(1);
        assert!(state.fit_selection());
        assert_eq!(state.camera, Some(expected_camera));
        assert_eq!(
            state.temporary_return_kind(),
            Some(TemporaryReturnKind::AggregateDrill)
        );

        let _ = state.return_from_locate();
        assert_eq!(state.camera, Some(aggregate_camera));
        assert_eq!(selected_node_ids(&state.selection), vec!["pe-01", "ag-01"]);
        assert!(state.temporary_returns.is_empty());

        state.selection = Selection::None;
        let expected_all =
            Camera::fit_all(state.scene.as_ref().unwrap().bounds(), viewport, 72.0).unwrap();
        assert!(state.fit_selection_or_all());
        assert_eq!(state.camera, Some(expected_all));
    }

    #[test]
    fn unfocused_restores_middle_and_space_pan_to_their_starting_camera_and_labels() {
        for use_space in [false, true] {
            let mut state = app_state();
            let base_camera = state.camera.unwrap();
            let base_labels = state.labels.as_ref().unwrap().labels.len();
            let start = LogicalPoint::new(320.0, 260.0);
            let end = LogicalPoint::new(365.0, 300.0);

            if use_space {
                let _ = state.handle_keyboard(&key_press(
                    keyboard::Key::Named(keyboard::key::Named::Space),
                    keyboard::key::Physical::Code(keyboard::key::Code::Space),
                    keyboard::Modifiers::empty(),
                ));
                assert!(state.space_down);
                state.handle_pointer_press(start, mouse::Button::Left);
            } else {
                state.handle_pointer_press(start, mouse::Button::Middle);
            }
            assert!(state.pan_gesture.is_some());
            state.handle_pointer_move(end);
            assert_ne!(state.camera, Some(base_camera));
            assert!(state.model.preview.is_none());
            assert!(state.model.marquee.is_none());

            let _ = state.handle_window_event(window::Id::unique(), window::Event::Unfocused);

            assert!(state.pan_gesture.is_none());
            assert!(state.pointer.is_none());
            assert!(!state.space_down);
            assert_eq!(state.modifiers, keyboard::Modifiers::empty());
            assert_eq!(state.camera, Some(base_camera));
            assert_eq!(state.projection.as_ref().unwrap().camera(), base_camera);
            assert_eq!(
                state.model.projection.as_ref().unwrap().camera(),
                base_camera
            );
            assert!(state.model.preview.is_none());
            assert!(state.model.marquee.is_none());
            assert!(state.model.drag.is_none());
            assert_eq!(state.labels.as_ref().unwrap().labels.len(), base_labels);
            let visible = state.visible_tile_keys.as_ref().unwrap();
            assert!(visible.matches(
                state.scene.as_ref().unwrap(),
                state.projection.as_ref().unwrap(),
                state.session_id
            ));
            assert!(state
                .tiles
                .iter()
                .all(|(coord, entry)| { visible.key_for(*coord) == Some(&entry.key) }));
            assert_eq!(state.model.tiles.len(), state.tiles.len());
            state.tile_pool.cancel_all();
        }
    }

    #[test]
    fn pan_tool_left_drag_moves_from_node_or_blank_without_editing_or_clearing_selection() {
        for target in [true, false] {
            let mut state = app_state();
            let node_id = "pe-01".to_owned();
            let selection = Selection::Node {
                id: node_id.clone(),
            };
            state.selection = selection.clone();
            state.workbench.set_canvas_tool(CanvasTool::Pan);
            state.sync_model();
            assert!(state.model.pan_tool);
            let base_camera = state.camera.unwrap();
            let positions = state.scene.as_ref().unwrap().positions().to_vec();
            let edit_version = state.edit_version;
            let start = if target {
                node_logical_point(&state, &node_id)
            } else {
                LogicalPoint::new(5.0, 5.0)
            };
            let end = LogicalPoint::new(start.x + 36.0, start.y - 24.0);

            state.handle_pointer_press(start, mouse::Button::Left);
            assert!(state.pan_gesture.is_some());
            assert!(state.drag_candidate.is_none());
            assert!(state.drag.is_none());
            assert!(state.marquee.is_none());
            assert_eq!(state.selection, selection);

            state.handle_pointer_move(end);
            let moved_camera = camera_after_pan(base_camera, start, end);
            assert_eq!(state.camera, Some(moved_camera));
            let _ = state.handle_escape();
            assert!(state.pan_gesture.is_none());
            assert_eq!(state.camera, Some(base_camera));
            assert_eq!(state.selection, selection);

            state.handle_pointer_press(start, mouse::Button::Left);
            state.handle_pointer_release(start, mouse::Button::Left);
            assert_eq!(state.selection, selection);

            state.handle_pointer_press(start, mouse::Button::Left);
            state.handle_pointer_move(end);
            state.handle_pointer_release(end, mouse::Button::Left);
            assert!(state.pan_gesture.is_none());
            assert_eq!(state.camera, Some(moved_camera));
            assert_eq!(state.selection, selection);
            assert_eq!(state.scene.as_ref().unwrap().positions(), positions);
            assert_eq!(state.edit_version, edit_version);
            assert!(!state.modified);
            assert!(!state.geometry_history.can_undo());
            assert_eq!(state.model.selection, selection);
        }
    }

    #[test]
    fn workbench_pointer_regions_keep_or_exit_search_and_dropdown_consistently() {
        let mut state = app_state();
        state.workbench.search_focused = true;
        state.workbench.query = "edge".to_owned();
        state.workbench.builtin_dropdown_open = true;

        let input_pointer = update(
            &mut state,
            Message::KeepPointerRegion(super::workbench::PointerRegionKind::SearchInput),
        );
        assert_eq!(input_pointer.units(), 0);
        let menu_pointer = update(
            &mut state,
            Message::KeepPointerRegion(super::workbench::PointerRegionKind::Search),
        );
        assert_eq!(menu_pointer.units(), 1);
        let _ = update(
            &mut state,
            Message::KeepPointerRegion(super::workbench::PointerRegionKind::Builtin),
        );
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(state.workbench.search_focused);
        assert!(state.workbench.builtin_dropdown_open);
        assert_eq!(state.workbench.query, "edge");

        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(!state.workbench.search_focused);
        assert!(!state.workbench.builtin_dropdown_open);
        assert_eq!(state.workbench.query, "edge");

        state.workbench.view_menu_open = true;
        let _ = update(
            &mut state,
            Message::KeepPointerRegion(super::workbench::PointerRegionKind::ViewMenu),
        );
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(state.workbench.view_menu_open);
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(!state.workbench.view_menu_open);

        state.workbench.diagnostics_open = true;
        let _ = update(
            &mut state,
            Message::KeepPointerRegion(super::workbench::PointerRegionKind::Diagnostics),
        );
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(state.workbench.diagnostics_open);
        let _ = update(&mut state, Message::WorkbenchPointerPressed);
        assert!(!state.workbench.diagnostics_open);
    }

    #[test]
    fn compact_menus_are_mutually_exclusive_and_escape_keeps_the_underlying_context() {
        let mut state = app_state();
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };
        state.workbench.builtin_dropdown_open = true;

        let _ = update(&mut state, Message::ToggleViewMenu);
        assert!(state.workbench.view_menu_open);
        assert!(!state.workbench.builtin_dropdown_open);
        assert!(!state.workbench.diagnostics_open);

        let _ = update(&mut state, Message::ToggleDiagnostics);
        assert!(state.workbench.diagnostics_open);
        assert!(!state.workbench.view_menu_open);
        let _ = state.handle_escape();
        assert!(!state.workbench.diagnostics_open);
        assert!(matches!(
            &state.selection,
            Selection::Node { id } if id == "pe-01"
        ));

        let _ = update(&mut state, Message::ToggleViewMenu);
        assert!(state.workbench.view_menu_open);
        let _ = state.handle_escape();
        assert!(!state.workbench.view_menu_open);
        assert!(matches!(
            &state.selection,
            Selection::Node { id } if id == "pe-01"
        ));
        assert!(!super::keeps_search_focus(&Message::ToggleViewMenu));
        assert!(!super::keeps_search_focus(&Message::ToggleDiagnostics));
    }

    #[test]
    fn search_focus_survives_save_and_canceled_open_then_resets_for_a_new_scene() {
        assert!(super::keeps_search_focus(&Message::SaveLayout));
        assert!(super::keeps_search_focus(&Message::OpenFile));
        assert!(super::keeps_search_focus(&Message::PickedFile(None)));
        assert!(!super::keeps_search_focus(&Message::OpenBuiltin(
            BuiltinNetwork::SpineLeaf
        )));

        let mut state = app_state();
        state.workbench.set_query(
            "edge".to_owned(),
            state.scene.as_deref(),
            state.summary.as_ref(),
        );
        assert!(state.workbench.search_focused);

        let _ = update(&mut state, Message::PickedFile(None));
        assert!(state.workbench.search_focused);
        assert_eq!(state.workbench.query, "edge");

        let identity = super::SaveIdentity {
            document_generation: state.document_generation,
            request_id: 77,
        };
        state.save_in_flight = Some(identity);
        let _ = update(&mut state, Message::SaveLayout);
        assert!(state.workbench.search_focused);
        assert_eq!(state.workbench.query, "edge");

        let version = state.edit_version;
        let saved_positions = state.saved_positions.clone();
        let _ = update(
            &mut state,
            Message::LayoutSaved {
                path: PathBuf::from("edge.topo.json"),
                result: Ok(()),
                document_generation: identity.document_generation,
                request_id: identity.request_id,
                version,
                saved_positions,
                resume: false,
            },
        );
        assert!(state.save_in_flight.is_none());
        assert!(state.workbench.search_focused);
        assert_eq!(state.workbench.query, "edge");

        let _ = update(
            &mut state,
            Message::PickedFile(Some(PathBuf::from("next.topo.json"))),
        );
        assert!(state.loading);
        assert!(!state.workbench.search_focused);
        assert_eq!(state.workbench.query, "edge");

        let request_seq = state.load_request_seq;
        let _ = update(
            &mut state,
            Message::Loaded {
                request_seq,
                result: Box::new(Ok(load_sample().unwrap())),
            },
        );
        assert!(!state.loading);
        assert!(!state.workbench.search_focused);
        assert!(state.workbench.query.is_empty());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn loading_and_error_layers_block_search_and_escape_keeps_selection_on_error() {
        let mut state = app_state();
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };
        let selection = state.selection.clone();
        state.loading = true;
        let command_f = keyboard::Event::KeyPressed {
            key: keyboard::Key::Character("f".into()),
            modified_key: keyboard::Key::Character("f".into()),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyF),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::COMMAND,
            text: Some("f".into()),
            repeat: false,
        };
        let _ = state.handle_keyboard(&command_f);
        let _ = update(&mut state, Message::SearchFocus);
        assert!(!state.workbench.search_focused);
        assert_eq!(state.selection, selection);

        state.loading = false;
        state.load_error = Some(UiError {
            code: "E_TEST".to_owned(),
            path: None,
            message: "load failed".to_owned(),
            source_path: None,
        });
        let _ = state.handle_keyboard(&command_f);
        assert!(!state.workbench.search_focused);
        assert!(state.load_error.is_some());
        let _ = state.handle_keyboard(&key_press(
            keyboard::Key::Named(keyboard::key::Named::Escape),
            keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            keyboard::Modifiers::empty(),
        ));
        assert!(state.load_error.is_none());
        assert_eq!(state.selection, selection);
    }

    #[test]
    fn non_search_repeat_search_shortcut_does_not_reopen_focus_after_guard_unmounts() {
        let mut state = app_state();
        assert!(!state.workbench.search_focused);
        let repeated = keyboard::Event::KeyPressed {
            key: keyboard::Key::Character("f".into()),
            modified_key: keyboard::Key::Character("f".into()),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyF),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::COMMAND,
            text: Some("f".into()),
            repeat: true,
        };
        let _ = state.handle_keyboard(&repeated);
        assert!(!state.workbench.search_focused);
    }

    #[test]
    fn modified_builtin_switch_uses_pending_destination_and_cancel_keeps_document() {
        let mut state = app_state();
        state.modified = true;
        state.workbench.search_focused = true;
        state.workbench.shortcuts_open = true;
        let origin = state.scene_origin;
        let _ = state.request_builtin_load(BuiltinNetwork::SpineLeaf);
        assert_eq!(
            state
                .pending_replacement
                .as_ref()
                .map(|pending| &pending.destination),
            Some(&PendingDestination::Builtin(BuiltinNetwork::SpineLeaf))
        );
        assert!(!state.workbench.search_focused);
        assert!(!state.workbench.shortcuts_open);
        state.cancel_pending_replacement();
        assert!(state.pending_replacement.is_none());
        assert!(state.modified);
        assert_eq!(state.scene_origin, origin);
    }

    #[test]
    fn bench_scene_reset_restores_select_tool_and_closed_workbench_popovers() {
        let mut state = app_state();
        state.workbench.set_canvas_tool(CanvasTool::Pan);
        state.workbench.shortcuts_open = true;
        state.workbench.builtin_dropdown_open = true;
        state.workbench.legend_expanded = true;
        state.sync_model();
        assert!(state.model.pan_tool);

        state.accept_bench_loaded(load_demo().unwrap());

        assert_eq!(state.workbench.canvas_tool, CanvasTool::Select);
        assert!(!state.workbench.shortcuts_open);
        assert!(!state.workbench.builtin_dropdown_open);
        assert!(!state.workbench.legend_expanded);
        assert!(!state.model.pan_tool);
        assert_eq!(state.scene_origin, None);
    }

    #[test]
    fn bench_track_reset_clears_incident_hop_and_earlier_reveal_returns() {
        let mut state = app_state();
        state.bench = Some(super::BenchController::new(
            crate::cli::BenchCli {
                mode: crate::cli::BenchMode::Cold,
                runs: 1,
                round_index: 0,
                set: "demo".to_owned(),
                output: PathBuf::from("bench-track-reset.jsonl"),
                tracks: vec![
                    crate::replay::TrackKind::Pan,
                    crate::replay::TrackKind::Zoom,
                ],
                seconds: 1.0,
            },
            std::time::Instant::now(),
            0,
        ));

        for track_index in 0..2 {
            state.set_view(ViewMode::L3);
            state.selection = Selection::Node {
                id: "pe-01".to_owned(),
            };
            let _ = update(
                &mut state,
                Message::Locate(FocusTarget::Node("as-01".to_owned())),
            );
            assert_eq!(
                state.temporary_return_kind(),
                Some(TemporaryReturnKind::Locate)
            );
            let _ = update(
                &mut state,
                Message::SetIncidentSource(FocusTarget::Node("pe-01".to_owned())),
            );
            let _ = update(
                &mut state,
                Message::Locate(FocusTarget::Node("ag-01".to_owned())),
            );
            let _ = update(
                &mut state,
                Message::LocateIncidentLink("l2-vlan-10".to_owned()),
            );
            assert_eq!(state.temporary_returns.len(), 2);
            assert_eq!(
                state.temporary_return_kind(),
                Some(TemporaryReturnKind::IncidentHop)
            );
            assert_eq!(state.temporary_returns[0].kind, TemporaryReturnKind::Locate);
            assert!(state.incident.is_some());

            state.prepare_track(track_index);

            assert!(state.incident.is_none());
            assert!(state.temporary_returns.is_empty());
            assert!(state.selection.is_none());
            assert_eq!(state.right_tab, RightTab::Details);
        }
        state.tile_pool.cancel_all();
    }

    #[test]
    fn unfocused_cancels_marquee_and_zoom_preview_without_stale_render_state() {
        let mut state = app_state();
        let base_labels = state.labels.as_ref().unwrap().labels.len();
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };
        let selection = state.selection.clone();
        let blank_start = LogicalPoint::new(795.0, 595.0);
        let blank_end = LogicalPoint::new(700.0, 500.0);
        state.handle_pointer_press(blank_start, mouse::Button::Left);
        assert!(state.marquee.is_some());
        state.handle_pointer_move(blank_end);
        assert!(state.marquee.as_ref().is_some_and(|marquee| marquee.active));
        assert!(state.model.marquee.is_some());

        let _ = state.handle_window_event(window::Id::unique(), window::Event::Unfocused);

        assert!(state.marquee.is_none());
        assert!(state.model.marquee.is_none());
        assert_eq!(state.selection, selection);
        assert_eq!(state.labels.as_ref().unwrap().labels.len(), base_labels);
        assert!(state.hover.is_none());
        assert!(state.model.hover.is_none());
        assert!(state.visible_tile_keys.as_ref().unwrap().matches(
            state.scene.as_ref().unwrap(),
            state.projection.as_ref().unwrap(),
            state.session_id
        ));

        let base_camera = state.camera.unwrap();
        state.update_zoom_preview(1.5, LogicalPoint::new(420.0, 310.0), true);
        assert!(state.zoom_preview.is_some());
        assert!(state.model.preview.is_some());
        assert_ne!(state.camera, Some(base_camera));

        let _ = state.handle_window_event(window::Id::unique(), window::Event::Unfocused);

        assert!(state.zoom_preview.is_none());
        assert!(state.model.preview.is_none());
        assert_eq!(state.camera, Some(base_camera));
        assert_eq!(state.projection.as_ref().unwrap().camera(), base_camera);
        assert_eq!(state.labels.as_ref().unwrap().labels.len(), base_labels);
        assert!(state.tiles.iter().all(|(coord, entry)| {
            state
                .visible_tile_keys
                .as_ref()
                .and_then(|visible| visible.key_for(*coord))
                == Some(&entry.key)
        }));
        assert_eq!(state.model.tiles.len(), state.tiles.len());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn active_load_cancellation_keeps_document_history_and_selection_clean() {
        let mut state = app_state();
        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(155.0, 145.0));
        let positions = state.scene.as_ref().unwrap().positions().to_vec();
        let selection = state.selection.clone();
        let can_undo = state.geometry_history.can_undo();
        let can_redo = state.geometry_history.can_redo();

        let path = PathBuf::from("cancel-me.topo.json");
        let _ = state.begin_load(LoadRequest::File(path.clone()));
        state.cancel_active_load();
        let failure = load_pipeline_cancellable(Path::new("missing-cancel.topo.json"), &|| true)
            .expect_err("cancelled load should return E_CANCEL");
        assert_eq!(failure.code(), "E_CANCEL");
        let request_seq = state.load_request_seq;
        let _ = state.handle_loaded(request_seq, Err(failure));

        assert!(!state.loading);
        assert!(!state.load_cancel_requested);
        assert!(state.load_cancel.is_none());
        assert!(state.load_error.is_none());
        assert!(state.retry_request.is_none());
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            positions.as_slice()
        );
        assert_eq!(state.selection, selection);
        assert_eq!(state.geometry_history.can_undo(), can_undo);
        assert_eq!(state.geometry_history.can_redo(), can_redo);
        let notice = state.notice.as_ref().expect("cancellation notice");
        assert_eq!(notice.text, "已取消加载，当前网络保持不变");
        assert_eq!(notice.tone, NoticeTone::Neutral);
    }

    #[test]
    fn window_title_and_search_focus_shortcuts_keep_dirty_and_text_editing_clear() {
        let mut state = app_state();
        assert_eq!(window_title(&state), "北区园区网 · EasyTopo");
        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(155.0, 145.0));
        state.notice = Some(WorkbenchNotice {
            text: "错误/提示也不能遮住未保存标记".to_owned(),
            tone: NoticeTone::Danger,
        });
        assert!(state.modified);
        assert_eq!(window_title(&state), "北区园区网（未保存） · EasyTopo");

        let mut state = app_state();
        state.workbench.search_focused = true;
        state.workbench.query = "edge".to_owned();
        state.selection = Selection::Node {
            id: "pe-01".to_owned(),
        };
        let selection = state.selection.clone();
        let positions = state.scene.as_ref().unwrap().positions().to_vec();
        let edit_version = state.edit_version;
        let _ = state.handle_keyboard(&key_press(
            keyboard::Key::Character("a".into()),
            keyboard::key::Physical::Code(keyboard::key::Code::KeyA),
            keyboard::Modifiers::COMMAND,
        ));
        let _ = state.handle_keyboard(&key_press(
            keyboard::Key::Character("z".into()),
            keyboard::key::Physical::Code(keyboard::key::Code::KeyZ),
            keyboard::Modifiers::COMMAND,
        ));
        let _ = state.handle_keyboard(&key_press(
            keyboard::Key::Character("f".into()),
            keyboard::key::Physical::Code(keyboard::key::Code::KeyF),
            keyboard::Modifiers::COMMAND,
        ));
        assert_eq!(state.selection, selection);
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            positions.as_slice()
        );
        assert_eq!(state.edit_version, edit_version);
        assert!(state.workbench.search_focused);
        assert_eq!(state.workbench.query, "edge");

        assert!(matches!(
            search_focused_message(
                &keyboard::Key::Character("s".into()),
                keyboard::key::Physical::Code(keyboard::key::Code::KeyS),
                keyboard::Modifiers::COMMAND
            ),
            Some(Message::SaveLayout)
        ));
        assert!(matches!(
            search_focused_message(
                &keyboard::Key::Character("o".into()),
                keyboard::key::Physical::Code(keyboard::key::Code::KeyO),
                keyboard::Modifiers::COMMAND
            ),
            Some(Message::OpenFile)
        ));
        assert!(matches!(
            search_focused_message(
                &keyboard::Key::Character("f".into()),
                keyboard::key::Physical::Code(keyboard::key::Code::KeyF),
                keyboard::Modifiers::COMMAND
            ),
            Some(Message::SearchFocus)
        ));
        assert!(search_focused_message(
            &keyboard::Key::Character("a".into()),
            keyboard::key::Physical::Code(keyboard::key::Code::KeyA),
            keyboard::Modifiers::COMMAND
        )
        .is_none());
        assert!(search_focused_message(
            &keyboard::Key::Character("z".into()),
            keyboard::key::Physical::Code(keyboard::key::Code::KeyZ),
            keyboard::Modifiers::COMMAND
        )
        .is_none());
    }

    #[test]
    fn clearing_loaded_state_removes_transient_gestures_modifiers_and_history() {
        let mut state = app_state();
        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(155.0, 145.0));
        assert!(state.geometry_history.can_undo());
        state.marquee = Some(SelectionMarquee {
            start: LogicalPoint::new(10.0, 10.0),
            current: LogicalPoint::new(30.0, 30.0),
            active: true,
            mode: MarqueeMode::Add,
        });
        state.modifiers = keyboard::Modifiers::SHIFT;
        state.space_down = true;
        state.pointer = Some(LogicalPoint::new(20.0, 20.0));

        state.clear_loaded_state();

        assert!(state.scene.is_none());
        assert!(state.selection.is_none());
        assert!(state.marquee.is_none());
        assert!(state.model.marquee.is_none());
        assert!(state.drag.is_none());
        assert!(state.drag_candidate.is_none());
        assert!(!state.space_down);
        assert_eq!(state.modifiers, keyboard::Modifiers::empty());
        assert!(!state.geometry_history.can_undo());
        assert!(!state.geometry_history.can_redo());
    }

    #[test]
    fn plugin_center_escape_close_and_sample_library_are_mutually_exclusive() {
        let temp = PluginTestDir::new("center");
        let (mut state, _) = boot(CliOptions {
            file: None,
            capture_dir: None,
            bench: None,
            smoke_exit_ms: None,
        });
        state
            .plugin_ui
            .set_registry_root_for_test(temp.registry_root());

        state.workbench.diagnostics_open = true;
        let _ = update(&mut state, Message::OpenSampleLibrary);
        assert!(state.workbench.sample_library_open());
        let _ = update(&mut state, Message::OpenPluginCenter);
        assert!(state.plugin_ui.is_open());
        assert!(!state.workbench.sample_library_open());
        assert!(!state.workbench.diagnostics_open);

        let _ = update(&mut state, Message::ClosePluginCenter);
        assert!(!state.plugin_ui.is_open());

        let _ = update(&mut state, Message::OpenPluginCenter);
        let _ = state.handle_escape();
        assert!(!state.plugin_ui.is_open());

        let _ = update(&mut state, Message::OpenPluginCenter);
        let _ = update(&mut state, Message::OpenSampleLibrary);
        assert!(state.workbench.sample_library_open());
        assert!(!state.plugin_ui.is_open());
        state.tile_pool.cancel_all();
    }

    #[test]
    fn closing_cancels_an_active_plugin_run() {
        let mut state = app_state();
        state.modified = true;
        let _ = state
            .plugin_ui
            .force_active_run_for_test(plugin_selection());

        let _ = state.request_close();

        assert!(state.plugin_ui.active_run_cancel_requested_for_test());
        assert!(matches!(
            state
                .pending_replacement
                .as_ref()
                .map(|pending| &pending.destination),
            Some(PendingDestination::Close)
        ));
        assert!(!state.plugin_ui.is_open());
        state.tile_pool.cancel_all();

        let mut state = app_state();
        let _ = state
            .plugin_ui
            .force_active_run_for_test(plugin_selection());

        let _ = state.close_now();

        assert!(state.plugin_ui.active_run_cancel_requested_for_test());
        assert!(state.closing);
        state.tile_pool.cancel_all();
    }

    #[test]
    fn plugin_run_rejects_layout_changes_and_success_abandons_pending_layout() {
        let mut state = app_state();
        let original_mode = state.layout_mode;
        let run_id = state
            .plugin_ui
            .force_active_run_for_test(plugin_selection());

        let _ = update(&mut state, Message::SetLayout(LayoutMode::Circular));
        assert_eq!(state.layout_mode, original_mode);
        assert!(state.pending_layout.is_none());
        assert!(state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.text.contains("插件解析正在运行")));

        let _ = update(&mut state, Message::RearrangeSolution);
        assert_eq!(state.layout_mode, original_mode);
        assert!(state.pending_layout.is_none());
        assert!(state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.text.contains("插件解析正在运行")));

        state.layout_force_async = true;
        let _ = state.set_layout(LayoutMode::Hierarchical);
        assert!(state.pending_layout.is_some());
        let _ =
            state.handle_plugin_run_finished(run_id, Ok(plugin_success(load_sample().unwrap())));
        assert!(state.pending_layout.is_none());
        assert_eq!(state.scene_origin, Some(SceneOrigin::Plugin));
        state.tile_pool.cancel_all();
    }

    #[test]
    fn plugin_run_start_is_rejected_while_layout_is_pending() {
        let mut state = app_state();
        state.layout_force_async = true;
        let _ = state.set_layout(LayoutMode::Hierarchical);
        assert!(state.pending_layout.is_some());

        let _ = update(&mut state, Message::StartPluginRun);

        assert!(state.pending_layout.is_some());
        assert!(!state.plugin_ui.run_in_progress());
        assert!(state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.text.contains("正在重排布局")));
        state.abandon_pending_layout();
        state.tile_pool.cancel_all();
    }

    #[test]
    fn failed_or_cancelled_plugin_run_preserves_current_scene() {
        for cancelled in [false, true] {
            let temp = PluginTestDir::new("failure");
            let mut state = app_state();
            state
                .plugin_ui
                .set_registry_root_for_test(temp.registry_root());
            let _ = update(&mut state, Message::OpenPluginCenter);
            let scene_before = state.scene.clone().expect("current scene");
            let origin_before = state.scene_origin;
            let run_id = state
                .plugin_ui
                .force_active_run_for_test(plugin_selection());

            let _ = state.handle_plugin_run_finished(run_id, Err(plugin_failure(cancelled)));

            assert!(Arc::ptr_eq(
                state.scene.as_ref().expect("scene remains"),
                &scene_before
            ));
            assert_eq!(state.scene_origin, origin_before);
            assert!(!state.modified);
            assert!(state.pending_replacement.is_none());
            assert!(state.plugin_ui.is_open());
            let notice = state.notice.as_ref().expect("plugin failure notice");
            assert!(notice.text.contains("当前网络保持不变"));
            assert_eq!(
                notice.tone,
                if cancelled {
                    NoticeTone::Neutral
                } else {
                    NoticeTone::Danger
                }
            );
            state.tile_pool.cancel_all();
        }
    }

    #[test]
    fn modified_network_plugin_result_waits_and_cancel_discard_or_save_continue() {
        let temp = PluginTestDir::new("pending");
        let mut state = app_state();
        state
            .plugin_ui
            .set_registry_root_for_test(temp.registry_root());
        state.modified = true;
        let original = state.scene.clone().expect("current scene");
        let run_id = state
            .plugin_ui
            .force_active_run_for_test(plugin_selection());
        let _ =
            state.handle_plugin_run_finished(run_id, Ok(plugin_success(load_sample().unwrap())));

        assert_eq!(
            state
                .pending_replacement
                .as_ref()
                .map(|pending| &pending.destination),
            Some(&PendingDestination::Plugin)
        );
        assert!(state.pending_plugin_result.is_some());
        assert!(Arc::ptr_eq(
            state.scene.as_ref().expect("current scene"),
            &original
        ));

        state.cancel_pending_replacement();
        assert!(state.pending_replacement.is_none());
        assert!(state.pending_plugin_result.is_none());
        assert!(state.modified);
        assert!(Arc::ptr_eq(
            state.scene.as_ref().expect("current scene"),
            &original
        ));

        let run_id = state
            .plugin_ui
            .force_active_run_for_test(plugin_selection());
        let _ =
            state.handle_plugin_run_finished(run_id, Ok(plugin_success(load_sample().unwrap())));
        let _ = state.discard_changes_and_continue();
        assert!(state.pending_replacement.is_none());
        assert!(!state.modified);
        assert_eq!(state.scene_origin, Some(SceneOrigin::Plugin));
        assert_eq!(
            state.scene.as_ref().unwrap().snapshot().network_id,
            "campus-north"
        );
        assert!(state.plugin_parse_info.is_some());
        state.tile_pool.cancel_all();

        let mut state = app_state();
        state
            .plugin_ui
            .set_registry_root_for_test(temp.registry_root());
        state.modified = true;
        let run_id = state
            .plugin_ui
            .force_active_run_for_test(plugin_selection());
        let _ =
            state.handle_plugin_run_finished(run_id, Ok(plugin_success(load_sample().unwrap())));
        let positions = state
            .scene
            .as_ref()
            .expect("current scene")
            .positions()
            .to_vec();
        let _ = state.begin_save_layout_to(
            PathBuf::from("unsaved-layout.topo.json"),
            state.scene.clone().expect("current scene"),
            true,
        );
        let identity = state.save_in_flight.expect("pending save");
        let _ = state.handle_layout_saved(
            PathBuf::from("unsaved-layout.topo.json"),
            Ok(()),
            identity,
            state.edit_version,
            positions,
            true,
        );

        assert!(state.pending_replacement.is_none());
        assert!(!state.modified);
        assert_eq!(state.scene_origin, Some(SceneOrigin::Plugin));
        assert_eq!(
            state.scene.as_ref().unwrap().snapshot().network_id,
            "campus-north"
        );
        state.tile_pool.cancel_all();
    }

    #[test]
    fn failed_direct_open_preserves_scene_history_selection_until_error_dismissed() {
        let mut state = app_state();
        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(155.0, 145.0));
        let scene_before = state.scene.clone().expect("current scene");
        let positions_before = scene_before.positions().to_vec();
        let selection_before = state.selection.clone();
        assert!(!matches!(selection_before, Selection::None));
        let package_before = state.package.clone().expect("current package");
        let document_generation = state.document_generation;
        let edit_version = state.edit_version;
        let can_undo = state.geometry_history.can_undo();
        let can_redo = state.geometry_history.can_redo();
        let modified = state.modified;
        assert!(can_undo && modified);
        let origin_before = state.scene_origin;

        let broken_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/open-parser/lldp/expected/broken-target.topo.json");
        let failure = load_pipeline(&broken_path).expect_err("broken target must fail");
        assert!(matches!(
            failure,
            crate::pipeline::LoadFailure::Diagnostics(_)
        ));

        let _ = state.begin_load(LoadRequest::File(broken_path.clone()));
        assert!(state.loading);
        let failed_seq = state.load_request_seq;
        let _ = state.handle_loaded(failed_seq, Err(failure));

        assert!(!state.loading);
        assert!(state.load_request.is_none());
        assert!(state.retry_request.is_some());
        let error = state.load_error.as_ref().expect("visible load error");
        assert_eq!(error.code, "E_REF");
        assert_eq!(error.path.as_deref(), Some("/links/0/target_port"));
        assert!(error.message.contains("CORE-01:GE9_9_9"));
        assert!(error
            .source_path
            .as_deref()
            .is_some_and(|source| source.contains("broken-target.topo.json")));

        assert!(Arc::ptr_eq(
            state.scene.as_ref().expect("scene remains"),
            &scene_before
        ));
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            positions_before.as_slice()
        );
        assert!(Arc::ptr_eq(
            state.package.as_ref().expect("package remains"),
            &package_before
        ));
        assert_eq!(state.selection, selection_before);
        assert_eq!(state.geometry_history.can_undo(), can_undo);
        assert_eq!(state.geometry_history.can_redo(), can_redo);
        assert_eq!(state.document_generation, document_generation);
        assert_eq!(state.edit_version, edit_version);
        assert_eq!(state.modified, modified);
        assert_eq!(state.scene_origin, origin_before);

        let _ = update(&mut state, Message::SearchFocus);
        assert!(
            !state.workbench.search_focused,
            "load error overlay must block interaction"
        );
        let _ = state.handle_keyboard(&key_press(
            keyboard::Key::Character("a".into()),
            keyboard::key::Physical::Code(keyboard::key::Code::KeyA),
            keyboard::Modifiers::COMMAND,
        ));
        assert_eq!(
            state.selection, selection_before,
            "shortcuts must not act behind the load error overlay"
        );

        let _ = update(&mut state, Message::DismissLoadError);
        assert!(state.load_error.is_none());
        assert!(state.retry_request.is_none());
        let _ = update(&mut state, Message::SearchFocus);
        assert!(
            state.workbench.search_focused,
            "interaction resumes after dismissing the error overlay"
        );
        state.workbench.dismiss_and_clear();

        let (_, _) = start_node_drag(&mut state);
        state.finish_drag(LogicalPoint::new(165.0, 155.0));
        assert_ne!(
            state.scene.as_ref().unwrap().positions(),
            positions_before.as_slice(),
            "old graph must remain editable after the failed open"
        );
        let edited_positions = state.scene.as_ref().unwrap().positions().to_vec();
        state.undo_geometry();
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            positions_before.as_slice()
        );
        state.redo_geometry();
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            edited_positions.as_slice()
        );

        let version = state.edit_version;
        let saved_positions = state.scene.as_ref().unwrap().positions().to_vec();
        let _ = state.begin_save_layout_to(
            PathBuf::from("preserved.topo.json"),
            state.scene.clone().expect("current scene"),
            false,
        );
        let identity = state.save_in_flight.expect("save in flight");
        let _ = state.handle_layout_saved(
            PathBuf::from("preserved.topo.json"),
            Ok(()),
            identity,
            version,
            saved_positions,
            false,
        );
        assert!(
            state.save_in_flight.is_none(),
            "old graph can still be saved"
        );

        let _ = state.begin_load(LoadRequest::File(PathBuf::from("next-load.topo.json")));
        assert!(state.loading);
        let next_seq = state.load_request_seq;
        assert_ne!(next_seq, failed_seq);
        let scene_during_reload = state.scene.clone().expect("scene remains");
        let _ = update(
            &mut state,
            Message::Loaded {
                request_seq: failed_seq,
                result: Box::new(Ok(load_sample().unwrap())),
            },
        );
        assert!(state.loading, "stale load result must be ignored");
        assert!(Arc::ptr_eq(
            state.scene.as_ref().expect("scene remains"),
            &scene_during_reload
        ));
        assert_eq!(state.selection, selection_before);
        assert_eq!(state.document_generation, document_generation);

        let second_failure =
            load_pipeline(&broken_path).expect_err("broken target must fail again");
        let _ = state.handle_loaded(next_seq, Err(second_failure));
        assert!(state.load_error.is_some());
        assert!(Arc::ptr_eq(
            state.scene.as_ref().expect("scene remains"),
            &scene_during_reload
        ));
        assert_eq!(
            state.scene.as_ref().unwrap().positions(),
            edited_positions.as_slice()
        );
        let _ = update(&mut state, Message::DismissLoadError);
        assert!(state.load_error.is_none());
        state.tile_pool.cancel_all();
    }
}
