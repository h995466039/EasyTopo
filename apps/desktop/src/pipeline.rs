use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use serde::Serialize;
use sha2::{Digest, Sha256};
use topo_core::{
    Diagnostic, DiagnosticCode, Diagnostics, Limits, Point, Snapshot, ValidatedPackage,
};
use topo_layout::{LayoutError, LayoutOptions, LayoutResult};
use topo_render::{LogicalRect, Projection, RenderError, Scene, WorldRect};

mod datacom_layout;
mod network_layout;

const DEMO_DISPLAY_PATH: &str = "fixtures/sample/operations.topo.json";
const BRANCH_HA_DISPLAY_PATH: &str = "fixtures/sample/branch-ha.topo.json";
const EVPN_FABRIC_DISPLAY_PATH: &str = "fixtures/sample/evpn-fabric.topo.json";
const PROVIDER_WAN_DISPLAY_PATH: &str = "fixtures/sample/provider-wan.topo.json";
const SAMPLE_DISPLAY_PATH: &str = "fixtures/sample/campus.topo.json";
const SPINE_LEAF_DISPLAY_PATH: &str = "fixtures/sample/spine-leaf.topo.json";
const RING_DISPLAY_PATH: &str = "fixtures/sample/ring.topo.json";
const HUB_SPOKE_DISPLAY_PATH: &str = "fixtures/sample/hub-spoke.topo.json";
const MESH_DISPLAY_PATH: &str = "fixtures/sample/mesh.topo.json";
const CHAIN_DISPLAY_PATH: &str = "fixtures/sample/chain.topo.json";
const MIXED_DISPLAY_PATH: &str = "fixtures/sample/mixed.topo.json";
const FILE_READ_CHUNK_BYTES: usize = 64 * 1024;
const HASH_CHUNK_BYTES: usize = 256 * 1024;
const TEMP_FILE_ATTEMPTS: usize = 128;
const CANCEL_STAGE_FILE_OPEN: &str = "文件打开";
const CANCEL_STAGE_FILE_READ: &str = "文件读取";
const CANCEL_STAGE_HASH: &str = "摘要计算";
const CANCEL_STAGE_LAYOUT: &str = "布局计算";
const CANCEL_STAGE_SCENE_BUILD: &str = "场景构建";
static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuiltinNetwork {
    Campus,
    BranchHa,
    EvpnFabric,
    ProviderWan,
    SpineLeaf,
    Ring,
    HubSpoke,
    Mesh,
    Chain,
    Mixed,
    Sample,
}

impl BuiltinNetwork {
    pub const ALL: [Self; 11] = [
        Self::Campus,
        Self::BranchHa,
        Self::EvpnFabric,
        Self::ProviderWan,
        Self::SpineLeaf,
        Self::Ring,
        Self::HubSpoke,
        Self::Mesh,
        Self::Chain,
        Self::Mixed,
        Self::Sample,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Campus => "园区综合",
            Self::BranchHa => "分支双机",
            Self::EvpnFabric => "EVPN 双活",
            Self::ProviderWan => "运营商双归",
            Self::SpineLeaf => "叶脊网络",
            Self::Ring => "环形网络",
            Self::HubSpoke => "星型网络",
            Self::Mesh => "网状网络",
            Self::Chain => "链式网络",
            Self::Mixed => "混合网络",
            Self::Sample => "北区园区",
        }
    }

    const fn display_path(self) -> &'static str {
        match self {
            Self::Campus => DEMO_DISPLAY_PATH,
            Self::BranchHa => BRANCH_HA_DISPLAY_PATH,
            Self::EvpnFabric => EVPN_FABRIC_DISPLAY_PATH,
            Self::ProviderWan => PROVIDER_WAN_DISPLAY_PATH,
            Self::SpineLeaf => SPINE_LEAF_DISPLAY_PATH,
            Self::Ring => RING_DISPLAY_PATH,
            Self::HubSpoke => HUB_SPOKE_DISPLAY_PATH,
            Self::Mesh => MESH_DISPLAY_PATH,
            Self::Chain => CHAIN_DISPLAY_PATH,
            Self::Mixed => MIXED_DISPLAY_PATH,
            Self::Sample => SAMPLE_DISPLAY_PATH,
        }
    }

    fn repository_path(self) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(self.display_path())
    }
}

#[cfg(test)]
mod fixture_bytes {
    use std::fs;
    use std::sync::LazyLock;

    use super::BuiltinNetwork;

    fn load(entry: BuiltinNetwork) -> Vec<u8> {
        let path = entry.repository_path();
        fs::read(&path).unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
    }

    static DEMO_DATA: LazyLock<Vec<u8>> = LazyLock::new(|| load(BuiltinNetwork::Campus));
    static SPINE_LEAF_DATA: LazyLock<Vec<u8>> = LazyLock::new(|| load(BuiltinNetwork::SpineLeaf));
    static RING_DATA: LazyLock<Vec<u8>> = LazyLock::new(|| load(BuiltinNetwork::Ring));
    static HUB_SPOKE_DATA: LazyLock<Vec<u8>> = LazyLock::new(|| load(BuiltinNetwork::HubSpoke));
    static MESH_DATA: LazyLock<Vec<u8>> = LazyLock::new(|| load(BuiltinNetwork::Mesh));
    static CHAIN_DATA: LazyLock<Vec<u8>> = LazyLock::new(|| load(BuiltinNetwork::Chain));
    static MIXED_DATA: LazyLock<Vec<u8>> = LazyLock::new(|| load(BuiltinNetwork::Mixed));
    static SAMPLE_DATA: LazyLock<Vec<u8>> = LazyLock::new(|| load(BuiltinNetwork::Sample));

    pub(super) const DEMO_BYTES: &LazyLock<Vec<u8>> = &DEMO_DATA;
    pub(super) const SPINE_LEAF_BYTES: &LazyLock<Vec<u8>> = &SPINE_LEAF_DATA;
    pub(super) const RING_BYTES: &LazyLock<Vec<u8>> = &RING_DATA;
    pub(super) const HUB_SPOKE_BYTES: &LazyLock<Vec<u8>> = &HUB_SPOKE_DATA;
    pub(super) const MESH_BYTES: &LazyLock<Vec<u8>> = &MESH_DATA;
    pub(super) const CHAIN_BYTES: &LazyLock<Vec<u8>> = &CHAIN_DATA;
    pub(super) const MIXED_BYTES: &LazyLock<Vec<u8>> = &MIXED_DATA;
    pub(super) const SAMPLE_BYTES: &LazyLock<Vec<u8>> = &SAMPLE_DATA;
}

#[cfg(test)]
use fixture_bytes::{
    CHAIN_BYTES, DEMO_BYTES, HUB_SPOKE_BYTES, MESH_BYTES, MIXED_BYTES, RING_BYTES, SAMPLE_BYTES,
    SPINE_LEAF_BYTES,
};

#[derive(Clone, Debug, Default, Serialize)]
pub struct LoadPhases {
    pub read_ms: f64,
    pub validate_ms: f64,
    pub layout_ms: f64,
    pub scene_build_ms: f64,
}

#[derive(Clone, Debug)]
pub struct LoadedScene {
    pub path: PathBuf,
    pub fixture_sha256: String,
    pub package: ValidatedPackage,
    pub layout: LayoutResult,
    pub scene: Scene,
    pub phases: LoadPhases,
}

#[derive(Clone, Debug)]
pub enum LoadFailure {
    Io { path: PathBuf, message: String },
    Diagnostics(Diagnostics),
    Layout(String),
    Render(String),
}

impl LoadFailure {
    pub fn code(&self) -> String {
        match self {
            Self::Io { .. } => "E_IO".to_owned(),
            Self::Diagnostics(diagnostics) => diagnostics
                .records
                .iter()
                .find(|record| record.severity == topo_core::Severity::Error)
                .map_or_else(
                    || {
                        diagnostics
                            .error_summary
                            .clone()
                            .unwrap_or_else(|| "E_UNKNOWN".to_owned())
                    },
                    |record| record.code.as_str().to_owned(),
                ),
            Self::Layout(_) => "E_LAYOUT".to_owned(),
            Self::Render(_) => "E_RENDER".to_owned(),
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Io { path, message } => format!("{}: {message}", path.display()),
            Self::Diagnostics(diagnostics) => diagnostics
                .records
                .iter()
                .find(|record| record.severity == topo_core::Severity::Error)
                .map_or_else(
                    || {
                        diagnostics
                            .error_summary
                            .clone()
                            .unwrap_or_else(|| "信息包校验失败".to_owned())
                    },
                    |record| {
                        let mut message = record.message.clone();
                        if let Some(pointer) = &record.pointer {
                            message.push_str(&format!(" @ {pointer}"));
                        }
                        message
                    },
                ),
            Self::Layout(message) | Self::Render(message) => message.clone(),
        }
    }

    pub fn pointer(&self) -> Option<String> {
        match self {
            Self::Diagnostics(diagnostics) => diagnostics
                .records
                .iter()
                .find(|record| record.severity == topo_core::Severity::Error)
                .and_then(|record| record.pointer.clone()),
            Self::Io { path, .. } => Some(path.display().to_string()),
            _ => None,
        }
    }

    pub fn diagnostics(&self) -> Option<&Diagnostics> {
        match self {
            Self::Diagnostics(diagnostics) => Some(diagnostics),
            _ => None,
        }
    }
}

pub fn load_pipeline(path: &Path) -> Result<LoadedScene, LoadFailure> {
    let cancel = || false;
    load_pipeline_cancellable(path, &cancel)
}

pub fn load_pipeline_bytes(path: &Path, bytes: &[u8]) -> Result<LoadedScene, LoadFailure> {
    let cancel = || false;
    load_pipeline_bytes_cancellable(path, bytes, &cancel)
}

pub fn load_pipeline_bytes_cancellable(
    path: &Path,
    bytes: &[u8],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<LoadedScene, LoadFailure> {
    let limits = Limits::default();
    if bytes.len() > limits.max_bytes {
        return Err(input_limit_failure(
            bytes.len(),
            limits.max_bytes,
            "bytes-input",
        ));
    }
    finish_load(path.to_path_buf(), bytes, cancel, 0.0)
}

pub fn load_pipeline_cancellable(
    path: &Path,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<LoadedScene, LoadFailure> {
    let limits = Limits::default();
    if cancel() {
        return Err(cancelled_failure(CANCEL_STAGE_FILE_OPEN));
    }

    let read_started = Instant::now();
    let mut file = File::open(path).map_err(|error| LoadFailure::Io {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    let metadata_len = file.metadata().ok().map(|metadata| metadata.len());
    if let Some(len) = metadata_len {
        if len > limits.max_bytes as u64 {
            return Err(input_limit_failure(
                usize::try_from(len).unwrap_or(usize::MAX),
                limits.max_bytes,
                "file-read",
            ));
        }
    }

    let initial_capacity = metadata_len
        .and_then(|len| usize::try_from(len).ok())
        .unwrap_or(0)
        .min(limits.max_bytes);
    let mut bytes = Vec::with_capacity(initial_capacity);
    let mut buffer = [0u8; FILE_READ_CHUNK_BYTES];
    loop {
        if cancel() {
            return Err(cancelled_failure(CANCEL_STAGE_FILE_READ));
        }
        let read = file.read(&mut buffer).map_err(|error| LoadFailure::Io {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
        if read == 0 {
            break;
        }
        let Some(new_len) = bytes.len().checked_add(read) else {
            return Err(input_limit_failure(
                usize::MAX,
                limits.max_bytes,
                "file-read",
            ));
        };
        if new_len > limits.max_bytes {
            return Err(input_limit_failure(new_len, limits.max_bytes, "file-read"));
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    let read_ms = elapsed_ms(read_started);

    finish_load(path.to_path_buf(), &bytes, cancel, read_ms)
}

pub fn load_demo() -> Result<LoadedScene, LoadFailure> {
    load_builtin(BuiltinNetwork::Campus)
}

pub fn load_sample() -> Result<LoadedScene, LoadFailure> {
    load_builtin(BuiltinNetwork::Sample)
}

pub fn load_builtin(entry: BuiltinNetwork) -> Result<LoadedScene, LoadFailure> {
    let display_path = entry.display_path();
    let source_path = entry.repository_path();
    let cancel = || false;
    let mut loaded = load_pipeline_cancellable(&source_path, &cancel)?;
    loaded.path = PathBuf::from(display_path);
    Ok(loaded)
}

pub fn solution_positions(
    package: &ValidatedPackage,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    datacom_layout::solution_positions(package, datacom_layout::AnchorMode::Preserve, cancel)
}

pub fn rearrange_solution_positions(
    package: &ValidatedPackage,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    match datacom_layout::rearrange_solution_positions(package, cancel)? {
        datacom_layout::SolutionRearrangeOutcome::Unavailable => Ok(None),
        datacom_layout::SolutionRearrangeOutcome::Positions(positions) => Ok(Some(positions)),
        datacom_layout::SolutionRearrangeOutcome::Physical => {
            network_layout::rearrange_if_applicable(&package.snapshot, &package.index, cancel)
                .map(|layout| layout.map(|layout| layout.positions))
        }
    }
}

pub fn rearrange_layered_positions(
    package: &ValidatedPackage,
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<Option<Vec<Point>>, LayoutError> {
    datacom_layout::layered_positions(package, cancel)
}

fn finish_load(
    path: PathBuf,
    bytes: &[u8],
    cancel: &(dyn Fn() -> bool + Sync),
    read_ms: f64,
) -> Result<LoadedScene, LoadFailure> {
    let fixture_sha256 = sha256_hex_cancellable(bytes, cancel)?;

    let validate_started = Instant::now();
    let package = topo_core::validate_bytes(bytes, &Limits::default(), cancel)
        .map_err(LoadFailure::Diagnostics)?;
    let validate_ms = elapsed_ms(validate_started);

    let layout_started = Instant::now();
    let layout = match datacom_layout::place_if_applicable(&package, cancel)
        .map_err(map_layout_error)?
    {
        Some(layout) => layout,
        None => {
            match network_layout::place_if_applicable(&package.snapshot, &package.index, cancel)
                .map_err(map_layout_error)?
            {
                Some(layout) => layout,
                None => topo_layout::place(&package.snapshot, &LayoutOptions::default(), cancel)
                    .map_err(map_layout_error)?,
            }
        }
    };
    let layout_ms = elapsed_ms(layout_started);

    let scene_started = Instant::now();
    let scene =
        Scene::from_validated(&package, &layout.positions, cancel).map_err(map_render_error)?;
    let scene_build_ms = elapsed_ms(scene_started);

    Ok(LoadedScene {
        path,
        fixture_sha256,
        package,
        layout,
        scene,
        phases: LoadPhases {
            read_ms,
            validate_ms,
            layout_ms,
            scene_build_ms,
        },
    })
}

fn cancelled_failure(stage: &str) -> LoadFailure {
    let diagnostic = Diagnostic::error(
        DiagnosticCode::Cancel,
        format!("{stage}阶段已取消；本次草稿已丢弃，请清除取消状态后重试。"),
    )
    .with_entry(format!("stage={stage},retry=after-cancel-cleared"));
    LoadFailure::Diagnostics(Diagnostics::single(diagnostic))
}

fn map_layout_error(error: LayoutError) -> LoadFailure {
    match error {
        LayoutError::Cancelled => cancelled_failure(CANCEL_STAGE_LAYOUT),
        error => LoadFailure::Layout(error.to_string()),
    }
}

fn map_render_error(error: RenderError) -> LoadFailure {
    match error {
        RenderError::Cancelled => cancelled_failure(CANCEL_STAGE_SCENE_BUILD),
        error => LoadFailure::Render(error.to_string()),
    }
}

fn input_limit_failure(actual: usize, limit: usize, stage: &str) -> LoadFailure {
    let diagnostic = Diagnostic::error(
        DiagnosticCode::Limit,
        format!(
            "input reached {actual} bytes, exceeding the configured limit of {limit} bytes during {stage}; reduce the package or raise the configured limit before retrying"
        ),
    )
    .with_entry(format!("stage={stage},bytes={actual},limit={limit}"));
    LoadFailure::Diagnostics(Diagnostics::single(diagnostic))
}

pub fn save_layout_copy(path: &Path, scene: &Scene) -> Result<(), String> {
    let snapshot = scene.snapshot();
    let positions = scene.positions();
    if positions.len() != snapshot.nodes.len() {
        return Err(format!(
            "scene position count {} does not match snapshot node count {}",
            positions.len(),
            snapshot.nodes.len()
        ));
    }

    let mut nodes = snapshot.nodes.to_vec();
    for (node, position) in nodes.iter_mut().zip(positions.iter().copied()) {
        node.position = Some(position);
    }
    let output = Snapshot {
        schema_version: snapshot.schema_version.clone(),
        network_id: snapshot.network_id.clone(),
        name: snapshot.name.clone(),
        groups: snapshot.groups.clone(),
        nodes: std::sync::Arc::from(nodes),
        ports: snapshot.ports.clone(),
        links: snapshot.links.clone(),
        extensions: snapshot.extensions.clone(),
    };

    let mut bytes = serde_json::to_vec_pretty(&output)
        .map_err(|error| format!("failed to serialize layout copy: {error}"))?;
    bytes.push(b'\n');
    topo_core::validate_bytes(&bytes, &Limits::default(), &|| false).map_err(|diagnostics| {
        let message = diagnostics
            .error_summary
            .as_deref()
            .map_or_else(|| diagnostics.to_string(), str::to_owned);
        format!("generated layout copy failed strict validation: {message}")
    })?;

    persist_atomic(path, &bytes)
}

fn persist_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    persist_atomic_with_directory_sync(path, bytes, sync_parent_directory)
}

fn persist_atomic_with_directory_sync<F>(
    path: &Path,
    bytes: &[u8],
    sync_directory: F,
) -> Result<(), String>
where
    F: FnOnce(&Path) -> io::Result<()>,
{
    let (temporary_path, mut file) = create_temporary_file(path)?;
    let write_result = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()
    })();
    drop(file);

    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&temporary_path);
        return Err(format!(
            "failed to write temporary file {}: {error}",
            temporary_path.display()
        ));
    }

    if let Err(error) = std::fs::rename(&temporary_path, path) {
        let _ = std::fs::remove_file(&temporary_path);
        return Err(format!(
            "failed to install {} atomically: {error}",
            path.display()
        ));
    }

    let parent = parent_directory(path);
    if let Err(error) = sync_directory(parent) {
        return Err(format!(
            "目录同步失败：{} 的原子替换已完成，但父目录 {} 同步失败，目标可能已写入；请核对目标文件后重试：{error}",
            path.display(),
            parent.display()
        ));
    }
    Ok(())
}

fn parent_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

#[cfg(unix)]
fn sync_parent_directory(parent: &Path) -> io::Result<()> {
    File::open(parent)?.sync_all()
}

#[cfg(not(unix))]
fn sync_parent_directory(_parent: &Path) -> io::Result<()> {
    Ok(())
}

fn create_temporary_file(path: &Path) -> Result<(PathBuf, File), String> {
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("destination {} has no file name", path.display()))?;
    let parent = parent_directory(path);

    for _ in 0..TEMP_FILE_ATTEMPTS {
        let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let mut temporary_name = OsString::from(".");
        temporary_name.push(file_name);
        temporary_name.push(format!(".tmp-{}-{sequence}", process::id()));
        let temporary_path = parent.join(temporary_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)
        {
            Ok(file) => return Ok((temporary_path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(format!(
                    "failed to create temporary file beside {}: {error}",
                    path.display()
                ));
            }
        }
    }

    Err(format!(
        "failed to allocate a unique temporary file beside {}",
        path.display()
    ))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    encode_digest(&digest)
}

fn sha256_hex_cancellable(
    bytes: &[u8],
    cancel: &(dyn Fn() -> bool + Sync),
) -> Result<String, LoadFailure> {
    if cancel() {
        return Err(cancelled_failure(CANCEL_STAGE_HASH));
    }
    let mut hasher = Sha256::new();
    for chunk in bytes.chunks(HASH_CHUNK_BYTES) {
        if cancel() {
            return Err(cancelled_failure(CANCEL_STAGE_HASH));
        }
        hasher.update(chunk);
    }
    if cancel() {
        return Err(cancelled_failure(CANCEL_STAGE_HASH));
    }
    Ok(encode_digest(hasher.finalize().as_slice()))
}

fn encode_digest(digest: &[u8]) -> String {
    let mut output = String::with_capacity(digest.len() * 2);
    for &byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

pub fn group_descendant_node_indices(snapshot: &Snapshot, group_id: &str) -> Vec<usize> {
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for group in snapshot.groups.iter() {
        if let Some(parent) = group.parent_id.as_deref() {
            children.entry(parent).or_default().push(group.id.as_str());
        }
    }

    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    let mut groups = HashSet::new();
    queue.push_back(group_id);
    visited.insert(group_id);
    while let Some(current) = queue.pop_front() {
        groups.insert(current);
        if let Some(next) = children.get(current) {
            for &child in next {
                if visited.insert(child) {
                    queue.push_back(child);
                }
            }
        }
    }

    let mut indices = snapshot
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            node.group_id
                .as_deref()
                .is_some_and(|id| groups.contains(id))
                .then_some(index)
        })
        .collect::<Vec<_>>();
    indices.sort_by(|&left, &right| snapshot.nodes[left].id.cmp(&snapshot.nodes[right].id));
    indices
}

pub fn group_descendant_ids(snapshot: &Snapshot, group_id: &str) -> Vec<String> {
    group_descendant_node_indices(snapshot, group_id)
        .into_iter()
        .map(|index| snapshot.nodes[index].id.clone())
        .collect()
}

pub fn default_target_node_id(snapshot: &Snapshot) -> Option<String> {
    if snapshot.nodes.iter().any(|node| node.id == "n00001") {
        return Some("n00001".to_owned());
    }
    snapshot.nodes.first().map(|node| node.id.clone())
}

pub fn default_target_group_id(snapshot: &Snapshot) -> Option<String> {
    if snapshot.groups.iter().any(|group| group.id == "g00001") {
        return Some("g00001".to_owned());
    }
    snapshot
        .groups
        .iter()
        .find(|group| group.parent_id.is_none())
        .or_else(|| snapshot.groups.first())
        .map(|group| group.id.clone())
}

pub const GROUP_PADDING_WORLD: f64 = 30.0;

#[derive(Clone, Debug)]
pub struct GroupBox {
    pub id: String,
    pub name: String,
    pub depth: usize,
    pub member_ids: Vec<String>,
    pub bounds_world: WorldRect,
    pub title_world: Point,
    pub title_width_logical: f32,
}

impl GroupBox {
    pub fn logical_bounds(&self, projection: &Projection) -> LogicalRect {
        projection.world_rect_to_logical(self.bounds_world)
    }

    pub fn title_anchor_logical(&self, projection: &Projection) -> topo_render::LogicalPoint {
        projection.world_to_logical(self.title_world)
    }

    pub fn title_rect_logical(&self, projection: &Projection) -> LogicalRect {
        let anchor = self.title_anchor_logical(projection);
        LogicalRect::new(
            anchor.x - 4.0,
            anchor.y - 20.0,
            f64::from(self.title_width_logical) + 8.0,
            22.0,
        )
    }
}

pub fn compute_group_boxes(
    snapshot: &Snapshot,
    positions: &[Point],
    top_level_only: bool,
) -> Vec<GroupBox> {
    let mut group_by_id = HashMap::<&str, usize>::with_capacity(snapshot.groups.len());
    for (index, group) in snapshot.groups.iter().enumerate() {
        group_by_id.entry(group.id.as_str()).or_insert(index);
    }

    let mut depths = vec![0usize; snapshot.groups.len()];
    for (index, group) in snapshot.groups.iter().enumerate() {
        let mut depth = 0usize;
        let mut parent = group.parent_id.as_deref();
        let mut guard = 0usize;
        while let Some(parent_id) = parent {
            depth += 1;
            guard += 1;
            if guard > snapshot.groups.len() {
                break;
            }
            let Some(&parent_index) = group_by_id.get(parent_id) else {
                break;
            };
            parent = snapshot.groups[parent_index].parent_id.as_deref();
        }
        depths[index] = depth;
    }

    let mut ancestors = Vec::with_capacity(snapshot.groups.len());
    for (group_index, _) in snapshot.groups.iter().enumerate() {
        let mut chain = Vec::new();
        let mut current = Some(group_index);
        while let Some(index) = current {
            if chain.contains(&index) {
                break;
            }
            chain.push(index);
            current = snapshot.groups[index]
                .parent_id
                .as_deref()
                .and_then(|parent_id| group_by_id.get(parent_id).copied());
        }
        ancestors.push(chain);
    }

    let mut members = vec![Vec::new(); snapshot.groups.len()];
    for (node_index, node) in snapshot.nodes.iter().enumerate() {
        let Some(group_index) = node
            .group_id
            .as_deref()
            .and_then(|group_id| group_by_id.get(group_id).copied())
        else {
            continue;
        };
        for &ancestor_index in &ancestors[group_index] {
            members[ancestor_index].push(node_index);
        }
    }
    for indices in &mut members {
        indices.sort_by(|&left, &right| snapshot.nodes[left].id.cmp(&snapshot.nodes[right].id));
    }

    let mut boxes = Vec::new();
    for (group_index, group) in snapshot.groups.iter().enumerate() {
        let depth = depths[group_index];
        if top_level_only && depth != 0 {
            continue;
        }
        let indices = &members[group_index];
        if indices.is_empty() {
            continue;
        }
        let mut bounds = WorldRect::empty();
        for &index in indices {
            if let Some(position) = positions.get(index) {
                bounds = bounds.union(WorldRect::point(*position));
            }
        }
        if bounds.is_empty() {
            continue;
        }
        let bounds = bounds.expand(GROUP_PADDING_WORLD);
        boxes.push(GroupBox {
            id: group.id.clone(),
            name: group.name.clone(),
            depth,
            member_ids: indices
                .iter()
                .map(|&index| snapshot.nodes[index].id.clone())
                .collect(),
            bounds_world: bounds,
            title_world: Point::new(bounds.min_x, bounds.min_y),
            title_width_logical: estimate_group_title_width(&group.name),
        });
    }
    boxes.sort_by(|left, right| {
        left.depth
            .cmp(&right.depth)
            .then_with(|| left.id.cmp(&right.id))
    });
    boxes
}

pub fn estimate_group_title_width(name: &str) -> f32 {
    let units: f32 = name
        .chars()
        .map(|character| if character.is_ascii() { 7.2 } else { 12.0 })
        .sum();
    (units + 16.0).max(36.0)
}

#[cfg(test)]
mod tests {
    use super::{
        compute_group_boxes, group_descendant_node_indices, load_demo, load_pipeline,
        load_pipeline_cancellable, load_sample, map_layout_error, map_render_error,
        parent_directory, persist_atomic_with_directory_sync, save_layout_copy,
        sha256_hex_cancellable, LoadFailure, CANCEL_STAGE_FILE_OPEN, CANCEL_STAGE_FILE_READ,
        CANCEL_STAGE_HASH, CANCEL_STAGE_LAYOUT, CANCEL_STAGE_SCENE_BUILD, HASH_CHUNK_BYTES,
    };
    use std::collections::HashSet;
    use std::fs::{self, File};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use topo_core::{Direction, Layer, Link, Point, Snapshot, Status, Tier, DEFAULT_MAX_BYTES};
    use topo_fixtures::{generate, SetKind};
    use topo_layout::LayoutError;
    use topo_render::{ProjectionConfig, RenderError};

    static TEST_DIRECTORY_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    struct TestDirectory {
        path: PathBuf,
    }

    impl TestDirectory {
        fn new() -> Self {
            loop {
                let sequence = TEST_DIRECTORY_SEQUENCE.fetch_add(1, Ordering::Relaxed);
                let path = std::env::temp_dir().join(format!(
                    "easytopo-pipeline-{}-{sequence}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Self { path },
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => panic!("failed to create test directory: {error}"),
                }
            }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn workspace_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap()
    }

    fn find_link<'a>(snapshot: &'a Snapshot, id: &str) -> &'a Link {
        snapshot
            .links
            .iter()
            .find(|link| link.id == id)
            .unwrap_or_else(|| panic!("missing link {id}"))
    }

    fn assert_cancelled_stage(failure: &LoadFailure, stage: &str) {
        assert_eq!(failure.code(), "E_CANCEL");
        let LoadFailure::Diagnostics(diagnostics) = failure else {
            panic!("expected cancellation diagnostics, got {failure:?}");
        };
        assert_eq!(diagnostics.error_count, 1);
        let record = diagnostics.records.first().unwrap();
        assert_eq!(record.code, topo_core::DiagnosticCode::Cancel);
        assert_eq!(
            record.message,
            format!("{stage}阶段已取消；本次草稿已丢弃，请清除取消状态后重试。")
        );
        let expected_entry = format!("stage={stage},retry=after-cancel-cleared");
        assert_eq!(record.entry.as_deref(), Some(expected_entry.as_str()));
    }

    #[test]
    fn demo_fixture_passes_strict_pipeline_and_preserves_layout() {
        let loaded = load_demo().unwrap();
        assert_eq!(
            loaded.path,
            PathBuf::from("fixtures/sample/operations.topo.json")
        );
        let fixture_bytes =
            fs::read(workspace_root().join("fixtures/sample/operations.topo.json")).unwrap();
        assert_eq!(loaded.fixture_sha256, super::sha256_hex(&fixture_bytes));

        let snapshot = &loaded.package.snapshot;
        assert_eq!(snapshot.schema_version, "1.0");
        assert_eq!(snapshot.network_id, "easy-campus-demo");
        assert_eq!(snapshot.name, "北区园区网");
        assert_eq!(snapshot.groups.len(), 3);
        assert_eq!(snapshot.nodes.len(), 14);
        assert_eq!(snapshot.ports.len(), 46);
        assert_eq!(snapshot.links.len(), 23);
        assert_eq!(loaded.scene.node_count(), 14);
        assert_eq!(loaded.scene.port_count(), 46);
        assert_eq!(loaded.scene.link_count(), 23);
        assert_eq!(loaded.scene.stats().metadata.position_generation, 1);
        assert!(snapshot
            .nodes
            .iter()
            .all(|node| node.name.eq_ignore_ascii_case(&node.id)));

        let tiers = snapshot.nodes.iter().fold([0usize; 4], |mut counts, node| {
            counts[match node.tier {
                Tier::Core => 0,
                Tier::Aggregation => 1,
                Tier::Access => 2,
                Tier::Unknown => 3,
            }] += 1;
            counts
        });
        assert_eq!(tiers, [2, 4, 8, 0]);
        assert_eq!(
            snapshot
                .nodes
                .iter()
                .filter(|node| node.status != Status::Up)
                .map(|node| node.id.as_str())
                .collect::<Vec<_>>(),
            vec!["ag-01"]
        );
        assert_eq!(
            snapshot
                .nodes
                .iter()
                .find(|node| node.id == "ag-01")
                .unwrap()
                .status,
            Status::Degraded
        );

        let expected_positions = [
            ("pe-01", 160.0, 0.0),
            ("pe-02", 610.0, 0.0),
            ("ag-01", 66.0, 185.0),
            ("ag-02", 264.0, 185.0),
            ("ag-03", 506.0, 185.0),
            ("ag-04", 704.0, 185.0),
            ("as-01", 12.0, 387.0),
            ("as-02", 120.0, 387.0),
            ("as-03", 210.0, 387.0),
            ("as-04", 318.0, 387.0),
            ("as-05", 452.0, 387.0),
            ("as-06", 560.0, 387.0),
            ("as-07", 650.0, 387.0),
            ("as-08", 758.0, 387.0),
        ];
        for (id, x, y) in expected_positions {
            let index = loaded.scene.node_index(id).unwrap();
            assert_eq!(
                loaded.scene.node_position(index),
                Some(Point::new(x, y)),
                "unexpected position for {id}"
            );
        }

        let boxes = compute_group_boxes(snapshot, loaded.scene.positions(), false);
        assert_eq!(boxes.len(), 3);
        assert_eq!(
            boxes
                .iter()
                .map(|group| group.name.as_str())
                .collect::<HashSet<_>>(),
            HashSet::from(["骨干核心", "A 区 · 办公网", "B 区 · 生产网"])
        );
        for (index, group) in boxes.iter().enumerate() {
            let expected_members = group_descendant_node_indices(snapshot, &group.id)
                .into_iter()
                .map(|node_index| snapshot.nodes[node_index].id.clone())
                .collect::<Vec<_>>();
            assert_eq!(group.member_ids, expected_members);
            assert_eq!(
                group.title_world,
                Point::new(group.bounds_world.min_x, group.bounds_world.min_y)
            );
            for other in boxes.iter().skip(index + 1) {
                assert!(
                    !group.bounds_world.intersects(other.bounds_world),
                    "group boxes {} and {} overlap",
                    group.id,
                    other.id
                );
            }
        }

        assert!(snapshot
            .links
            .iter()
            .any(|link| link.layer == Layer::Physical));
        assert!(snapshot.links.iter().any(|link| link.layer == Layer::L2));
        assert!(snapshot.links.iter().any(|link| link.layer == Layer::L3));
        assert!(snapshot
            .links
            .iter()
            .any(|link| link.direction == Direction::Forward));
        assert!(snapshot.links.iter().any(|link| {
            link.layer == Layer::L2
                && link.name.contains("VLAN")
                && link
                    .supports
                    .iter()
                    .any(|support| find_link(snapshot, support).layer == Layer::Physical)
        }));

        let mut used_ports = HashSet::new();
        for link in snapshot.links.iter() {
            for port_id in [&link.source_port, &link.target_port] {
                assert!(
                    used_ports.insert(port_id.as_str()),
                    "port {port_id} is used by more than one link"
                );
                let port = snapshot
                    .ports
                    .iter()
                    .find(|port| port.id == *port_id)
                    .unwrap();
                let node = snapshot
                    .nodes
                    .iter()
                    .find(|node| node.id == port.node_id)
                    .unwrap();
                assert!(
                    node.layers.contains(link.layer),
                    "link {} layer {} is not declared by endpoint {}",
                    link.id,
                    link.layer.as_str(),
                    node.id
                );
            }
        }

        let physical_down = snapshot
            .links
            .iter()
            .filter(|link| link.layer == Layer::Physical && link.status != Status::Up)
            .map(|link| link.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(physical_down, vec!["phy-2"]);
        let phy_2 = find_link(snapshot, "phy-2");
        assert_eq!(phy_2.status, Status::Down);
        for port_id in [&phy_2.source_port, &phy_2.target_port] {
            let port = snapshot
                .ports
                .iter()
                .find(|port| port.id == *port_id)
                .unwrap();
            assert_eq!(port.name, "GE0/0/2");
            assert_eq!(port.status, Status::Down);
        }

        let vpn = find_link(snapshot, "vpn-100");
        assert_eq!(vpn.name, "VPN 100");
        assert_eq!(vpn.layer, Layer::L3);
        assert_eq!(vpn.direction, Direction::Forward);
        assert_eq!(vpn.status, Status::Degraded);
        assert_eq!(vpn.supports, vec!["phy-1".to_owned(), "phy-2".to_owned()]);

        let l3 = find_link(snapshot, "l3-office-10");
        assert_eq!(l3.layer, Layer::L3);
        assert_eq!(l3.supports, vec!["l2-vlan-10".to_owned()]);
        let l2 = find_link(snapshot, "l2-vlan-10");
        assert_eq!(l2.layer, Layer::L2);
        assert_eq!(l2.supports, vec!["phy-1".to_owned()]);
        assert_eq!(find_link(snapshot, "phy-1").layer, Layer::Physical);
    }

    #[test]
    fn sample_helper_loads_repository_fixture() {
        let loaded = load_sample().unwrap();
        assert_eq!(
            loaded.path,
            PathBuf::from("fixtures/sample/campus.topo.json")
        );
        assert_eq!(loaded.package.snapshot.nodes.len(), 3);
        assert_eq!(loaded.package.snapshot.ports.len(), 8);
        assert_eq!(loaded.package.snapshot.links.len(), 4);
        assert_eq!(loaded.package.snapshot.groups.len(), 2);
    }

    #[test]
    fn save_layout_copy_round_trips_moved_positions_and_preserves_metadata() {
        let mut loaded = load_demo().unwrap();
        let original = loaded.package.snapshot.clone();
        let ag_index = loaded.scene.node_index("ag-01").unwrap();
        let moved = Point::new(91.25, 231.5);
        loaded.scene.update_positions(&[(ag_index, moved)]).unwrap();

        let directory = TestDirectory::new();
        let destination = directory.path().join("moved.topo.json");
        fs::write(&destination, b"replace-me").unwrap();
        save_layout_copy(&destination, &loaded.scene).unwrap();

        let entries = fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(entries, vec![std::ffi::OsString::from("moved.topo.json")]);

        let bytes = fs::read(&destination).unwrap();
        topo_core::validate_bytes(&bytes, &topo_core::Limits::default(), &|| false).unwrap();
        let reopened = load_pipeline(&destination).unwrap();
        let reopened_ag = reopened.scene.node_index("ag-01").unwrap();
        assert_eq!(reopened.scene.node_position(reopened_ag), Some(moved));
        assert_eq!(
            reopened.package.snapshot.schema_version,
            original.schema_version
        );
        assert_eq!(reopened.package.snapshot.network_id, original.network_id);
        assert_eq!(reopened.package.snapshot.name, original.name);
        assert_eq!(
            reopened.package.snapshot.groups.as_ref(),
            original.groups.as_ref()
        );
        assert_eq!(
            reopened.package.snapshot.ports.as_ref(),
            original.ports.as_ref()
        );
        assert_eq!(
            reopened.package.snapshot.links.as_ref(),
            original.links.as_ref()
        );
        assert_eq!(reopened.package.snapshot.extensions, original.extensions);

        let mut expected_nodes = original.nodes.to_vec();
        expected_nodes
            .iter_mut()
            .find(|node| node.id == "ag-01")
            .unwrap()
            .position = Some(moved);
        assert_eq!(
            reopened.package.snapshot.nodes.as_ref(),
            expected_nodes.as_slice()
        );
    }

    #[test]
    fn save_layout_copy_failure_preserves_existing_data_and_cleans_temp() {
        let loaded = load_demo().unwrap();
        let directory = TestDirectory::new();
        let existing_file = directory.path().join("existing.topo.json");
        fs::write(&existing_file, b"prior-data").unwrap();

        let invalid_child = existing_file.join("copy.topo.json");
        let error = save_layout_copy(&invalid_child, &loaded.scene).unwrap_err();
        assert!(error.contains("temporary file"));
        assert_eq!(fs::read(&existing_file).unwrap(), b"prior-data");

        let occupied = directory.path().join("occupied.topo.json");
        fs::create_dir(&occupied).unwrap();
        fs::write(occupied.join("sentinel"), b"keep").unwrap();
        let error = save_layout_copy(&occupied, &loaded.scene).unwrap_err();
        assert!(error.contains("install"));
        assert_eq!(fs::read(occupied.join("sentinel")).unwrap(), b"keep");

        let mut entries = fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        entries.sort();
        assert_eq!(
            entries,
            vec![
                std::ffi::OsString::from("existing.topo.json"),
                std::ffi::OsString::from("occupied.topo.json")
            ]
        );
    }

    #[test]
    fn save_layout_copy_normalizes_empty_parent_to_current_directory() {
        assert_eq!(
            parent_directory(Path::new("layout.topo.json")),
            Path::new(".")
        );
        assert_eq!(
            parent_directory(Path::new("layouts/layout.topo.json")),
            Path::new("layouts")
        );
    }

    #[test]
    fn save_layout_copy_directory_sync_failure_keeps_installed_target_and_cleans_temp() {
        let directory = TestDirectory::new();
        let destination = directory.path().join("layout.topo.json");
        fs::write(&destination, b"prior-data").unwrap();
        let expected_parent = directory.path().to_path_buf();

        let error = persist_atomic_with_directory_sync(&destination, b"installed-data", |parent| {
            assert_eq!(parent, expected_parent);
            assert_eq!(fs::read(&destination).unwrap(), b"installed-data");
            Err(std::io::Error::other("injected directory sync failure"))
        })
        .unwrap_err();

        assert!(error.contains("目录同步失败"));
        assert!(error.contains("目标可能已写入"));
        assert_eq!(fs::read(&destination).unwrap(), b"installed-data");
        let entries = fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(entries, vec![std::ffi::OsString::from("layout.topo.json")]);
    }

    #[test]
    fn cancellable_pipeline_honors_cancel_and_bounded_reads() {
        let fixture_path = workspace_root().join("fixtures/sample/operations.topo.json");
        let canceled = load_pipeline_cancellable(&fixture_path, &|| true).unwrap_err();
        assert_cancelled_stage(&canceled, CANCEL_STAGE_FILE_OPEN);

        let checks = AtomicUsize::new(0);
        let cancel_during_read = || checks.fetch_add(1, Ordering::Relaxed) > 0;
        let canceled = load_pipeline_cancellable(&fixture_path, &cancel_during_read).unwrap_err();
        assert_cancelled_stage(&canceled, CANCEL_STAGE_FILE_READ);

        let directory = TestDirectory::new();
        let oversized_path = directory.path().join("oversized.topo.json");
        let oversized_file = File::create(&oversized_path).unwrap();
        oversized_file
            .set_len(u64::try_from(DEFAULT_MAX_BYTES).unwrap() + 1)
            .unwrap();
        drop(oversized_file);
        let oversized = load_pipeline_cancellable(&oversized_path, &|| false).unwrap_err();
        assert_eq!(oversized.code(), "E_LIMIT");

        let loaded = load_pipeline_cancellable(&fixture_path, &|| false).unwrap();
        assert_eq!(loaded.package.snapshot.network_id, "easy-campus-demo");
        assert_eq!(loaded.scene.node_count(), 14);
    }

    #[test]
    fn layout_and_render_cancellation_stages_are_specific() {
        let layout = map_layout_error(LayoutError::Cancelled);
        assert_cancelled_stage(&layout, CANCEL_STAGE_LAYOUT);

        let render = map_render_error(RenderError::Cancelled);
        assert_cancelled_stage(&render, CANCEL_STAGE_SCENE_BUILD);
        assert_ne!(layout.message(), render.message());

        let layout_error = map_layout_error(LayoutError::InvalidOptions("test"));
        assert_eq!(layout_error.code(), "E_LAYOUT");
        assert_eq!(layout_error.message(), "invalid layout options: test");

        let render_error = map_render_error(RenderError::NonFiniteCamera);
        assert_eq!(render_error.code(), "E_RENDER");
        assert_eq!(render_error.message(), "camera contains a non-finite value");
    }

    #[test]
    fn hashing_cancels_between_chunks_of_large_input() {
        let bytes = vec![0u8; HASH_CHUNK_BYTES * 8];
        let polls = AtomicUsize::new(0);
        let cancel_during_hash = || polls.fetch_add(1, Ordering::Relaxed) >= 2;

        let canceled = sha256_hex_cancellable(&bytes, &cancel_during_hash).unwrap_err();
        assert_cancelled_stage(&canceled, CANCEL_STAGE_HASH);
        assert_eq!(polls.load(Ordering::Relaxed), 3);

        let expected = super::sha256_hex(&bytes);
        assert_eq!(sha256_hex_cancellable(&bytes, &|| false).unwrap(), expected);
    }

    #[test]
    fn sample_pipeline_preserves_counts_and_coordinates() {
        let path = workspace_root().join("fixtures/sample/campus.topo.json");
        let loaded = load_pipeline(&path).unwrap();
        let snapshot = &loaded.package.snapshot;
        assert_eq!(snapshot.nodes.len(), 3);
        assert_eq!(snapshot.ports.len(), 8);
        assert_eq!(snapshot.links.len(), 4);
        assert_eq!(snapshot.groups.len(), 2);
        assert_eq!(loaded.scene.node_count(), 3);
        assert_eq!(loaded.scene.port_count(), 8);
        assert_eq!(loaded.scene.link_count(), 4);

        let pe = loaded.scene.node_index("pe-01").unwrap();
        let ag = loaded.scene.node_index("ag-01").unwrap();
        let as_node = loaded.scene.node_index("as-07").unwrap();
        assert_eq!(
            loaded.scene.node_position(pe),
            Some(topo_core::Point::new(0.0, 0.0))
        );
        assert_eq!(
            loaded.scene.node_position(ag),
            Some(topo_core::Point::new(0.0, 180.0))
        );
        assert!(loaded.scene.node_position(as_node).is_some());
        assert_eq!(loaded.scene.stats().metadata.position_generation, 1);

        let camera = topo_render::Camera::fit_all(
            loaded.scene.bounds(),
            topo_render::LogicalSize::new(904.0, 820.0),
            32.0,
        )
        .unwrap();
        let projection = topo_render::Projection::new(
            &loaded.scene,
            camera,
            topo_render::Viewport::new(904.0, 820.0, 2.0).unwrap(),
            ProjectionConfig::default(),
            &|| false,
        )
        .unwrap();
        let pointer = projection.world_to_logical(topo_core::Point::new(0.0, 0.0));
        let hit = topo_render::pick_at_default(&loaded.scene, &projection, pointer);
        assert!(hit.is_some());
    }

    #[test]
    fn d3_g00001_has_one_hundred_descendants() {
        let fixture = generate(42, SetKind::D3);
        let package =
            topo_core::validate_bytes(&fixture.json, &topo_core::Limits::default(), &|| false)
                .unwrap();
        let positions = vec![topo_core::Point::new(0.0, 0.0); package.snapshot.nodes.len()];
        let indices = group_descendant_node_indices(&package.snapshot, "g00001");
        assert_eq!(indices.len(), 100);
        let top_level = compute_group_boxes(&package.snapshot, &positions, true);
        assert_eq!(top_level.len(), 30);
        let root = top_level.iter().find(|group| group.id == "g00001").unwrap();
        assert_eq!(root.depth, 0);
        assert_eq!(root.member_ids.len(), 100);
        assert_eq!(
            root.bounds_world,
            topo_render::WorldRect::new(-30.0, -30.0, 30.0, 30.0)
        );
        assert_eq!(root.title_world, topo_core::Point::new(-30.0, -30.0));

        let all = compute_group_boxes(&package.snapshot, &positions, false);
        assert_eq!(all.len(), 180);
        let child = all.iter().find(|group| group.id == "sg00001").unwrap();
        assert_eq!(child.depth, 1);
        assert_eq!(child.member_ids.len(), 20);
        assert_eq!(
            child.member_ids,
            group_descendant_node_indices(&package.snapshot, "sg00001")
                .into_iter()
                .map(|index| package.snapshot.nodes[index].id.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            child.title_world,
            topo_core::Point::new(child.bounds_world.min_x, child.bounds_world.min_y)
        );
    }
}
