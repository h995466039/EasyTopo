use crate::{
    validate_wasm_module, verify_bundle_bytes, verify_bundle_file, InputSnapshot, Manifest,
    PluginError, PluginVersion, VerifiedBundle, MANIFEST_FILE, MAX_MANIFEST_BYTES, MAX_WASM_BYTES,
    MODULE_FILE,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub const REGISTRY_FILE: &str = "registry.json";
pub const REGISTRY_SCHEMA_VERSION: u32 = 1;
pub const PLUGIN_DIR_ENV: &str = "EASYTOPO_PLUGIN_DIR";

/// One installed plugin version. At most one version per id is active.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstalledPlugin {
    pub manifest: Manifest,
    pub enabled: bool,
    pub active: bool,
    pub source: String,
    pub sha256: String,
    pub module_sha256: String,
}

impl InstalledPlugin {
    #[must_use]
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    #[must_use]
    pub fn version(&self) -> PluginVersion {
        self.manifest.version
    }
}

/// Result of an install request, including duplicate-content reuse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallOutcome {
    pub plugin: InstalledPlugin,
    pub reused: bool,
}

/// A verified module loaded from an installed plugin version.
#[derive(Clone, Debug)]
pub struct LoadedPlugin {
    pub manifest: Manifest,
    pub wasm: Vec<u8>,
    pub sha256: String,
    pub module_sha256: String,
}

/// Candidate returned by manifest-based matching. Matching never runs a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub version: PluginVersion,
    pub sha256: String,
    pub source: String,
    pub manifest: Manifest,
}

/// Local installed-plugin registry rooted at a caller-provided or environment path.
#[derive(Debug)]
pub struct PluginRegistry {
    root: PathBuf,
    state: RegistryState,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RegistryState {
    schema_version: u32,
    plugins: Vec<InstalledPlugin>,
}

impl RegistryState {
    fn empty() -> Self {
        Self {
            schema_version: REGISTRY_SCHEMA_VERSION,
            plugins: Vec::new(),
        }
    }
}

impl PluginRegistry {
    /// Opens or creates a registry at an explicit root.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, PluginError> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root).map_err(|error| {
            PluginError::process(format!(
                "cannot create plugin registry {}: {error}",
                root.display()
            ))
        })?;
        set_private_dir_permissions(&root)?;
        let registry_path = root.join(REGISTRY_FILE);
        let state = if registry_path.exists() {
            let bytes = fs::read(&registry_path).map_err(|error| {
                PluginError::manifest(format!("cannot read {}: {error}", registry_path.display()))
            })?;
            let state: RegistryState = serde_json::from_slice(&bytes).map_err(|error| {
                PluginError::manifest(format!("invalid registry.json: {error}"))
            })?;
            validate_state(state)?
        } else {
            RegistryState::empty()
        };
        Ok(Self { root, state })
    }

    /// Opens the registry selected by `EASYTOPO_PLUGIN_DIR` or the platform default.
    pub fn open_default() -> Result<Self, PluginError> {
        Self::open(default_registry_root()?)
    }

    /// Opens a registry from an explicit root or `EASYTOPO_PLUGIN_DIR`.
    pub fn open_from_env() -> Result<Self, PluginError> {
        Self::open_default()
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn plugins(&self) -> &[InstalledPlugin] {
        &self.state.plugins
    }

    #[must_use]
    pub fn active_plugin(&self, id: &str) -> Option<&InstalledPlugin> {
        self.state
            .plugins
            .iter()
            .find(|plugin| plugin.active && plugin.id() == id)
    }

    /// Verifies and installs a local `.etplugin`. Installation never executes it.
    pub fn install_bundle(
        &mut self,
        path: impl AsRef<Path>,
    ) -> Result<InstallOutcome, PluginError> {
        let path = path.as_ref();
        let source = path.to_string_lossy().into_owned();
        let bundle = verify_bundle_file(path)?;
        self.install_verified(&bundle, source)
    }

    /// Verifies and installs in-memory `.etplugin` bytes. Installation never executes it.
    pub fn install_bytes(
        &mut self,
        bytes: &[u8],
        source: impl Into<String>,
    ) -> Result<InstallOutcome, PluginError> {
        let bundle = verify_bundle_bytes(bytes)?;
        self.install_verified(&bundle, source.into())
    }

    /// Installs an already verified bundle without running it.
    pub fn install_verified(
        &mut self,
        bundle: &VerifiedBundle,
        source: String,
    ) -> Result<InstallOutcome, PluginError> {
        let manifest = bundle.manifest.clone().normalized();
        manifest.validate()?;
        validate_wasm_module(&bundle.wasm)?;
        if source.is_empty() {
            return Err(PluginError::manifest(
                "installed plugin source must not be empty",
            ));
        }
        let id = manifest.id.clone();
        let version = manifest.version;
        let module_sha256 = VerifiedBundle::digest_bytes(&bundle.wasm);
        if let Some(existing) = self
            .state
            .plugins
            .iter()
            .find(|plugin| plugin.id() == id && plugin.version() == version)
        {
            if existing.sha256 != bundle.sha256 {
                return Err(PluginError::manifest(format!(
                    "plugin {} version {} is already installed with different content (sha256 {} != {})",
                    id, version, existing.sha256, bundle.sha256
                )));
            }
            self.verify_installed_files(existing)?;
            return Ok(InstallOutcome {
                plugin: existing.clone(),
                reused: true,
            });
        }

        let final_dir = self.install_dir(&id, version);
        let mut created_dir = false;
        if final_dir.exists() {
            verify_installed_directory(&final_dir, &manifest, &module_sha256)?;
        } else {
            write_installed_directory(&final_dir, &manifest, &bundle.wasm)?;
            created_dir = true;
        }

        let mut next = self.state.clone();
        let existing_for_id: Vec<_> = next
            .plugins
            .iter()
            .filter(|plugin| plugin.id() == id)
            .map(|plugin| (plugin.enabled, plugin.active, plugin.version()))
            .collect();
        let has_existing = !existing_for_id.is_empty();
        let was_enabled = existing_for_id.iter().any(|(enabled, _, _)| *enabled);
        let current_active_version = existing_for_id
            .iter()
            .find(|(_, active, _)| *active)
            .map(|(_, _, version)| *version);
        let becomes_active = match current_active_version {
            None => true,
            Some(current) => version > current,
        };
        if becomes_active {
            for plugin in &mut next.plugins {
                if plugin.id() == id {
                    plugin.active = false;
                }
            }
        }
        let installed = InstalledPlugin {
            manifest,
            enabled: if has_existing { was_enabled } else { true },
            active: becomes_active,
            source,
            sha256: bundle.sha256.clone(),
            module_sha256,
        };
        next.plugins.push(installed.clone());
        next.plugins.sort_by(|left, right| {
            left.id()
                .as_bytes()
                .cmp(right.id().as_bytes())
                .then_with(|| left.version().cmp(&right.version()))
        });
        if let Err(error) = self.persist_state(&next) {
            if created_dir {
                let _ = fs::remove_dir_all(&final_dir);
            }
            return Err(error);
        }
        self.state = next;
        Ok(InstallOutcome {
            plugin: installed,
            reused: false,
        })
    }

    /// Loads and re-verifies an installed version, locking its bytes for a task.
    pub fn load(&self, id: &str, version: PluginVersion) -> Result<LoadedPlugin, PluginError> {
        let plugin = self
            .state
            .plugins
            .iter()
            .find(|plugin| plugin.id() == id && plugin.version() == version)
            .ok_or_else(|| {
                PluginError::manifest(format!("plugin {id} version {version} is not installed"))
            })?;
        let dir = self.install_dir(id, version);
        let manifest_bytes = read_bounded(&dir.join(MANIFEST_FILE), MAX_MANIFEST_BYTES)?;
        let manifest = Manifest::parse(&manifest_bytes)?.normalized();
        if manifest != plugin.manifest {
            return Err(PluginError::manifest(format!(
                "installed plugin {id} version {version} has mismatched manifest"
            )));
        }
        let wasm = read_bounded(&dir.join(MODULE_FILE), MAX_WASM_BYTES)?;
        validate_wasm_module(&wasm)?;
        let module_sha256 = VerifiedBundle::digest_bytes(&wasm);
        if module_sha256 != plugin.module_sha256 {
            return Err(PluginError::manifest(format!(
                "installed plugin {id} version {version} module digest does not match registry"
            )));
        }
        Ok(LoadedPlugin {
            manifest,
            wasm,
            sha256: plugin.sha256.clone(),
            module_sha256,
        })
    }

    /// Activates an installed version for future tasks.
    pub fn activate(&mut self, id: &str, version: PluginVersion) -> Result<(), PluginError> {
        let mut next = self.state.clone();
        let mut found = false;
        for plugin in &mut next.plugins {
            if plugin.id() == id && plugin.version() == version {
                found = true;
            }
        }
        if !found {
            return Err(PluginError::manifest(format!(
                "plugin {id} version {version} is not installed"
            )));
        }
        for plugin in &mut next.plugins {
            if plugin.id() == id {
                plugin.active = plugin.version() == version;
            }
        }
        self.persist_state(&next)?;
        self.state = next;
        Ok(())
    }

    /// Rolls back to the highest installed version below the active version.
    pub fn rollback(&mut self, id: &str) -> Result<PluginVersion, PluginError> {
        let active = self
            .active_plugin(id)
            .ok_or_else(|| PluginError::manifest(format!("plugin {id} has no active version")))?
            .version();
        let target = self
            .state
            .plugins
            .iter()
            .filter(|plugin| plugin.id() == id && plugin.version() < active)
            .map(InstalledPlugin::version)
            .max()
            .ok_or_else(|| {
                PluginError::manifest(format!(
                    "plugin {id} has no installed version below active version {active}"
                ))
            })?;
        self.activate(id, target)?;
        Ok(target)
    }

    /// Enables or disables every installed version of an id for future tasks.
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), PluginError> {
        let mut next = self.state.clone();
        let mut found = false;
        for plugin in &mut next.plugins {
            if plugin.id() == id {
                plugin.enabled = enabled;
                found = true;
            }
        }
        if !found {
            return Err(PluginError::manifest(format!(
                "plugin {id} is not installed"
            )));
        }
        self.persist_state(&next)?;
        self.state = next;
        Ok(())
    }

    pub fn disable(&mut self, id: &str) -> Result<(), PluginError> {
        self.set_enabled(id, false)
    }

    pub fn enable(&mut self, id: &str) -> Result<(), PluginError> {
        self.set_enabled(id, true)
    }

    /// Returns enabled, active plugins matching the input basenames, sorted by id.
    #[must_use]
    pub fn match_candidates(&self, input: &InputSnapshot) -> Vec<Candidate> {
        let basenames = input.basenames();
        let mut candidates: Vec<_> = self
            .state
            .plugins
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

    fn install_dir(&self, id: &str, version: PluginVersion) -> PathBuf {
        self.root
            .join("installed")
            .join(id)
            .join(version.to_string())
    }

    fn verify_installed_files(&self, plugin: &InstalledPlugin) -> Result<(), PluginError> {
        let dir = self.install_dir(plugin.id(), plugin.version());
        verify_installed_directory(&dir, &plugin.manifest, &plugin.module_sha256)
    }

    fn persist_state(&self, state: &RegistryState) -> Result<(), PluginError> {
        let mut bytes = serde_json::to_vec_pretty(state)
            .map_err(|error| PluginError::process(format!("cannot encode registry: {error}")))?;
        bytes.push(b'\n');
        atomic_write(&self.root.join(REGISTRY_FILE), &bytes)
    }
}

/// Returns the configured registry root, honoring `EASYTOPO_PLUGIN_DIR`.
pub fn default_registry_root() -> Result<PathBuf, PluginError> {
    if let Some(path) = std::env::var_os(PLUGIN_DIR_ENV) {
        if !path.is_empty() {
            return Ok(PathBuf::from(path));
        }
    }
    #[cfg(windows)]
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA") {
            return Ok(PathBuf::from(base).join("EasyTopo").join("plugins"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return Ok(PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("EasyTopo")
                .join("plugins"));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(base) = std::env::var_os("XDG_DATA_HOME") {
            return Ok(PathBuf::from(base).join("easytopo").join("plugins"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            return Ok(PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("easytopo")
                .join("plugins"));
        }
    }
    Err(PluginError::process(
        "cannot determine the local plugin registry directory; set EASYTOPO_PLUGIN_DIR",
    ))
}

fn validate_state(mut state: RegistryState) -> Result<RegistryState, PluginError> {
    if state.schema_version != REGISTRY_SCHEMA_VERSION {
        return Err(PluginError::manifest(format!(
            "unsupported registry schema_version {}",
            state.schema_version
        )));
    }
    let mut keys = HashSet::new();
    let mut active_by_id: BTreeMap<String, Vec<PluginVersion>> = BTreeMap::new();
    let mut enabled_by_id: BTreeMap<String, BTreeSet<bool>> = BTreeMap::new();
    for plugin in &mut state.plugins {
        plugin.manifest = plugin.manifest.clone().normalized();
        plugin.manifest.validate()?;
        if !keys.insert((plugin.id().to_owned(), plugin.version())) {
            return Err(PluginError::manifest(format!(
                "registry contains duplicate plugin {} version {}",
                plugin.id(),
                plugin.version()
            )));
        }
        if !is_sha256(&plugin.sha256) || !is_sha256(&plugin.module_sha256) {
            return Err(PluginError::manifest(format!(
                "registry entry {} version {} has an invalid SHA-256 digest",
                plugin.id(),
                plugin.version()
            )));
        }
        if plugin.source.is_empty() {
            return Err(PluginError::manifest(format!(
                "registry entry {} version {} is missing its source",
                plugin.id(),
                plugin.version()
            )));
        }
        if plugin.active {
            active_by_id
                .entry(plugin.id().to_owned())
                .or_default()
                .push(plugin.version());
        }
        enabled_by_id
            .entry(plugin.id().to_owned())
            .or_default()
            .insert(plugin.enabled);
    }
    for (id, active_versions) in &active_by_id {
        if active_versions.len() != 1 {
            return Err(PluginError::manifest(format!(
                "plugin {id} has {} active versions; expected exactly one",
                active_versions.len()
            )));
        }
    }
    for (id, enabled_values) in &enabled_by_id {
        if !active_by_id.contains_key(id) {
            return Err(PluginError::manifest(format!(
                "plugin {id} has no active version"
            )));
        }
        if enabled_values.len() != 1 {
            return Err(PluginError::manifest(format!(
                "plugin {id} has inconsistent enabled flags across versions"
            )));
        }
    }
    state.plugins.sort_by(|left, right| {
        left.id()
            .as_bytes()
            .cmp(right.id().as_bytes())
            .then_with(|| left.version().cmp(&right.version()))
    });
    Ok(state)
}

fn write_installed_directory(
    final_dir: &Path,
    manifest: &Manifest,
    wasm: &[u8],
) -> Result<(), PluginError> {
    let parent = final_dir
        .parent()
        .ok_or_else(|| PluginError::process("installed plugin path has no parent"))?;
    fs::create_dir_all(parent).map_err(|error| {
        PluginError::process(format!(
            "cannot create installed plugin directory {}: {error}",
            parent.display()
        ))
    })?;
    set_private_dir_permissions(parent)?;
    let staging = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(parent)
        .map_err(|error| PluginError::process(format!("cannot create install staging: {error}")))?;
    set_private_dir_permissions(staging.path())?;
    let mut manifest_bytes = serde_json::to_vec_pretty(manifest)
        .map_err(|error| PluginError::process(format!("cannot encode manifest: {error}")))?;
    manifest_bytes.push(b'\n');
    write_synced_file(&staging.path().join(MANIFEST_FILE), &manifest_bytes)?;
    write_synced_file(&staging.path().join(MODULE_FILE), wasm)?;
    let staging_path = staging.keep();
    fs::rename(&staging_path, final_dir).map_err(|error| {
        let _ = fs::remove_dir_all(&staging_path);
        PluginError::process(format!(
            "cannot atomically publish installed plugin {}: {error}",
            final_dir.display()
        ))
    })?;
    sync_parent(parent)?;
    Ok(())
}

fn verify_installed_directory(
    dir: &Path,
    manifest: &Manifest,
    expected_module_sha256: &str,
) -> Result<(), PluginError> {
    let manifest_bytes = read_bounded(&dir.join(MANIFEST_FILE), MAX_MANIFEST_BYTES)?;
    let stored_manifest = Manifest::parse(&manifest_bytes)?.normalized();
    if stored_manifest != *manifest {
        return Err(PluginError::manifest(format!(
            "installed plugin directory {} contains a different manifest",
            dir.display()
        )));
    }
    let wasm = read_bounded(&dir.join(MODULE_FILE), MAX_WASM_BYTES)?;
    validate_wasm_module(&wasm)?;
    if VerifiedBundle::digest_bytes(&wasm) != expected_module_sha256 {
        return Err(PluginError::manifest(format!(
            "installed plugin directory {} contains a different parser.wasm",
            dir.display()
        )));
    }
    Ok(())
}

fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, PluginError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        PluginError::manifest(format!("cannot inspect {}: {error}", path.display()))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(PluginError::manifest(format!(
            "installed file {} is not a regular file within the size limit",
            path.display()
        )));
    }
    let mut file = File::open(path).map_err(|error| {
        PluginError::manifest(format!("cannot open {}: {error}", path.display()))
    })?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    (&mut file)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            PluginError::manifest(format!("cannot read {}: {error}", path.display()))
        })?;
    if bytes.len() > limit {
        return Err(PluginError::manifest(format!(
            "{} exceeds the {limit}-byte limit",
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
        .ok_or_else(|| PluginError::process("registry path has no parent"))?;
    let mut temp = NamedTempFile::new_in(parent).map_err(|error| {
        PluginError::process(format!("cannot create temporary registry file: {error}"))
    })?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file_mut().sync_all())
        .map_err(|error| {
            PluginError::process(format!("cannot write temporary registry file: {error}"))
        })?;
    temp.persist(path).map_err(|error| {
        PluginError::process(format!("cannot atomically replace registry.json: {error}"))
    })?;
    sync_parent(parent)?;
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

fn sync_parent(path: &Path) -> Result<(), PluginError> {
    #[cfg(unix)]
    {
        File::open(path)
            .and_then(|file| file.sync_all())
            .map_err(|error| {
                PluginError::process(format!(
                    "cannot sync registry directory {}: {error}",
                    path.display()
                ))
            })?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}
