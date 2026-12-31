//! Offline parsing-plugin packages, deterministic inputs, local version
//! registration, and sandboxed Core Wasm execution for EasyTopo.

mod bundle;
mod error;
mod input;
mod manifest;
mod packager;
mod platform;
mod registry;
mod runner;
mod wasm;
mod zip_support;

pub use bundle::{verify_bundle_bytes, verify_bundle_file, VerifiedBundle, MAX_PACKAGE_BYTES};
pub use error::{DiagnosticSeverity, ErrorCode, PluginDiagnostic, PluginError};
pub use input::{
    InputEntry, InputLimits, InputSnapshot, MAX_INPUT_ENTRIES, MAX_INPUT_FILE_BYTES,
    MAX_INPUT_PATH_BYTES, MAX_INPUT_TOTAL_BYTES, MAX_INPUT_ZIP_BYTES,
};
pub use manifest::{
    Manifest, PluginVersion, ABI_VERSION, MANIFEST_FILE, MANIFEST_VERSION, MAX_MANIFEST_BYTES,
    MAX_MATCH_GROUPS, MAX_MATCH_NAMES, MAX_MATCH_NAME_BYTES, MODULE_FILE, OUTPUT_VERSION,
};
pub use packager::{package_bundle, prepare_sdk_module, PackagedBundle, PreparedModule};
pub use registry::{
    default_registry_root, Candidate, InstallOutcome, InstalledPlugin, LoadedPlugin,
    PluginRegistry, PLUGIN_DIR_ENV, REGISTRY_FILE, REGISTRY_SCHEMA_VERSION,
};
pub use runner::{
    execute_in_process, execute_job_directory, PluginRunner, RunLimits, RunStats, RunnerConfig,
    RunnerResult, StagedJson, CANCEL_GRACE, DEFAULT_FUEL, DEFAULT_TIMEOUT, MAX_DIAGNOSTICS,
    MAX_DIAGNOSTIC_BYTES, MAX_EMIT_CHUNK, MAX_HOST_CALLS, MAX_OUTPUT_BYTES, MAX_READ_CHUNK,
    MAX_READ_TOTAL, PLUGIN_RUNNER_ENV,
};
pub use wasm::{
    validate_wasm_module, HostFunction, ModuleSummary, MAX_MEMORY_BYTES, MAX_MEMORY_PAGES,
    MAX_TABLES, MAX_TABLE_ELEMENTS,
};
pub use zip::CompressionMethod;

pub const MAX_WASM_BYTES: usize = 32 * 1024 * 1024;
