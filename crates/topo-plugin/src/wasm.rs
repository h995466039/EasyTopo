use crate::{PluginError, ABI_VERSION, MAX_WASM_BYTES};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use wasmparser::{
    ExternalKind, FuncType, MemoryType, Parser, Payload, TableType, TypeRef, ValType, Validator,
    WasmFeatures,
};

pub const MAX_MEMORY_PAGES: u32 = 4096;
pub const MAX_MEMORY_BYTES: usize = MAX_MEMORY_PAGES as usize * 64 * 1024;
pub const MAX_TABLES: usize = 1;
pub const MAX_TABLE_ELEMENTS: u32 = 16_384;

/// Host functions in the `et_v1` import namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostFunction {
    EntryCount,
    EntryMeta,
    ReadAt,
    Emit,
    Progress,
    Diagnostic,
    Cancelled,
}

impl HostFunction {
    pub const ALL: [Self; 7] = [
        Self::EntryCount,
        Self::EntryMeta,
        Self::ReadAt,
        Self::Emit,
        Self::Progress,
        Self::Diagnostic,
        Self::Cancelled,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::EntryCount => "entry_count",
            Self::EntryMeta => "entry_meta",
            Self::ReadAt => "read_at",
            Self::Emit => "emit",
            Self::Progress => "progress",
            Self::Diagnostic => "diagnostic",
            Self::Cancelled => "cancelled",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|function| function.name() == name)
    }

    fn signature(self) -> (&'static [ValType], &'static [ValType]) {
        const I32: ValType = ValType::I32;
        const I64: ValType = ValType::I64;
        const NO_PARAMS: &[ValType] = &[];
        const RESULT_I32: &[ValType] = &[I32];
        match self {
            Self::EntryCount => (NO_PARAMS, RESULT_I32),
            Self::EntryMeta => (&[I32, I32, I32], RESULT_I32),
            Self::ReadAt => (&[I32, I64, I32, I32], RESULT_I32),
            Self::Emit => (&[I32, I32], RESULT_I32),
            Self::Progress => (&[I32], RESULT_I32),
            Self::Diagnostic => (&[I32, I32], RESULT_I32),
            Self::Cancelled => (NO_PARAMS, RESULT_I32),
        }
    }
}

/// Static facts extracted from a validated Core Wasm plugin module.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleSummary {
    pub abi_version: String,
    pub imports: Vec<HostFunction>,
    pub memory_initial_pages: u32,
    pub memory_max_pages: u32,
    pub table_count: u8,
    pub table_initial: Option<u32>,
    pub table_max: Option<u32>,
}

/// Validates the Core Wasm ABI v1 import, export, feature, and memory/table constraints.
pub fn validate_wasm_module(wasm: &[u8]) -> Result<ModuleSummary, PluginError> {
    validate_core_wasm(wasm)?;

    let mut types = Vec::new();
    let mut imported_functions = Vec::new();
    let mut defined_functions = Vec::new();
    let mut imports = HashSet::new();
    let mut memories = Vec::new();
    let mut tables = Vec::new();
    let mut exports = HashMap::new();
    let mut saw_start = false;

    for payload in Parser::new(0).parse_all(wasm) {
        let payload = payload
            .map_err(|error| PluginError::abi(format!("cannot parse WebAssembly: {error}")))?;
        match payload {
            Payload::Version { encoding, .. } => {
                if encoding != wasmparser::Encoding::Module {
                    return Err(PluginError::abi(
                        "component-model binaries are not valid parser modules",
                    ));
                }
            }
            Payload::TypeSection(reader) => {
                for function_type in reader.into_iter_err_on_gc_types() {
                    types.push(
                        function_type
                            .map_err(|error| PluginError::abi(format!("invalid type: {error}")))?,
                    );
                }
            }
            Payload::ImportSection(reader) => {
                for import in reader {
                    let import = import
                        .map_err(|error| PluginError::abi(format!("invalid import: {error}")))?;
                    if import.module != "et_v1" {
                        return Err(PluginError::abi(format!(
                            "unknown import {}.{}; only et_v1 is permitted",
                            import.module, import.name
                        )));
                    }
                    let function = HostFunction::parse(import.name).ok_or_else(|| {
                        PluginError::abi(format!("unknown et_v1 import {:?}", import.name))
                    })?;
                    if !imports.insert(function) {
                        return Err(PluginError::abi(format!(
                            "duplicate et_v1 import {:?}",
                            import.name
                        )));
                    }
                    let TypeRef::Func(type_index) = import.ty else {
                        return Err(PluginError::abi(format!(
                            "et_v1 import {:?} must be a function",
                            import.name
                        )));
                    };
                    let function_type = types.get(type_index as usize).ok_or_else(|| {
                        PluginError::abi(format!(
                            "et_v1 import {:?} references missing type {type_index}",
                            import.name
                        ))
                    })?;
                    validate_host_signature(function, function_type)?;
                    imported_functions.push(type_index);
                }
            }
            Payload::FunctionSection(reader) => {
                for type_index in reader {
                    defined_functions.push(
                        type_index.map_err(|error| {
                            PluginError::abi(format!("invalid function: {error}"))
                        })?,
                    );
                }
            }
            Payload::MemorySection(reader) => {
                for memory in reader {
                    memories.push(
                        memory.map_err(|error| {
                            PluginError::abi(format!("invalid memory: {error}"))
                        })?,
                    );
                }
            }
            Payload::TableSection(reader) => {
                for table in reader {
                    let table = table
                        .map_err(|error| PluginError::abi(format!("invalid table: {error}")))?;
                    tables.push(table.ty);
                }
            }
            Payload::StartSection { .. } => {
                saw_start = true;
            }
            Payload::ExportSection(reader) => {
                for export in reader {
                    let export = export
                        .map_err(|error| PluginError::abi(format!("invalid export: {error}")))?;
                    if exports.insert(export.name.to_owned(), export).is_some() {
                        return Err(PluginError::abi(format!(
                            "duplicate export {:?}",
                            export.name
                        )));
                    }
                }
            }
            Payload::End(_) => {}
            Payload::CodeSectionEntry(_) => {}
            _ => {}
        }
    }

    if saw_start {
        return Err(PluginError::abi("start sections are forbidden"));
    }
    if memories.len() != 1 {
        return Err(PluginError::abi(format!(
            "module must define exactly one memory; found {}",
            memories.len()
        )));
    }
    validate_memory(&memories[0])?;
    if tables.len() > MAX_TABLES {
        return Err(PluginError::abi(format!(
            "module defines {} tables; maximum is {MAX_TABLES}",
            tables.len()
        )));
    }
    let mut table_initial = None;
    let mut table_max = None;
    if let Some(table) = tables.first() {
        validate_table(table)?;
        table_initial = Some(table.initial as u32);
        table_max = table.maximum.map(|maximum| maximum as u32);
    }

    if exports.len() != 2 || !exports.contains_key("memory") || !exports.contains_key("parse") {
        let mut names: Vec<_> = exports.keys().cloned().collect();
        names.sort();
        return Err(PluginError::abi(format!(
            "module must export exactly memory and parse; found {names:?}"
        )));
    }
    let memory_export = exports
        .get("memory")
        .expect("export set was checked for memory");
    if memory_export.kind != ExternalKind::Memory || memory_export.index != 0 {
        return Err(PluginError::abi(
            "export memory must reference the module's only memory",
        ));
    }
    let parse_export = exports
        .get("parse")
        .expect("export set was checked for parse");
    if parse_export.kind != ExternalKind::Func {
        return Err(PluginError::abi("export parse must be a function"));
    }
    if (parse_export.index as usize) < imported_functions.len() {
        return Err(PluginError::abi("export parse must be a defined function"));
    }
    let mut all_functions = imported_functions;
    all_functions.extend(defined_functions);
    let parse_type_index = all_functions
        .get(parse_export.index as usize)
        .ok_or_else(|| PluginError::abi("export parse references a missing function"))?;
    let parse_type = types
        .get(*parse_type_index as usize)
        .ok_or_else(|| PluginError::abi("export parse references a missing type"))?;
    if !parse_type.params().is_empty() || parse_type.results() != [ValType::I32] {
        return Err(PluginError::abi("export parse must have type () -> i32"));
    }

    let mut imported: Vec<_> = imports.into_iter().collect();
    imported.sort();
    Ok(ModuleSummary {
        abi_version: ABI_VERSION.to_owned(),
        imports: imported,
        memory_initial_pages: memories[0].initial as u32,
        memory_max_pages: memories[0].maximum.expect("memory maximum was validated") as u32,
        table_count: tables.len() as u8,
        table_initial,
        table_max,
    })
}

pub(crate) fn validate_core_wasm(wasm: &[u8]) -> Result<(), PluginError> {
    if wasm.is_empty() {
        return Err(PluginError::abi("parser.wasm is empty"));
    }
    if wasm.len() > MAX_WASM_BYTES {
        return Err(PluginError::manifest(format!(
            "parser.wasm is {} bytes; maximum is {MAX_WASM_BYTES}",
            wasm.len()
        )));
    }

    let mut features = WasmFeatures::WASM1;
    features.insert(WasmFeatures::BULK_MEMORY);
    features.insert(WasmFeatures::REFERENCE_TYPES);
    features.insert(WasmFeatures::SIGN_EXTENSION);
    features.insert(WasmFeatures::SATURATING_FLOAT_TO_INT);
    features.insert(WasmFeatures::MULTI_VALUE);
    Validator::new_with_features(features)
        .validate_all(wasm)
        .map_err(|error| PluginError::abi(format!("invalid WebAssembly module: {error}")))
        .map(|_| ())
}

fn validate_host_signature(function: HostFunction, actual: &FuncType) -> Result<(), PluginError> {
    let (expected_params, expected_results) = function.signature();
    if actual.params() != expected_params || actual.results() != expected_results {
        return Err(PluginError::abi(format!(
            "et_v1.{} has the wrong signature; expected ({expected_params:?}) -> ({expected_results:?})",
            function.name()
        )));
    }
    Ok(())
}

fn validate_memory(memory: &MemoryType) -> Result<(), PluginError> {
    if memory.memory64 {
        return Err(PluginError::abi("memory64 is forbidden"));
    }
    if memory.shared {
        return Err(PluginError::abi("shared memories are forbidden"));
    }
    if memory.page_size_log2.is_some() {
        return Err(PluginError::abi("custom memory page sizes are forbidden"));
    }
    let Some(maximum) = memory.maximum else {
        return Err(PluginError::abi(
            "memory must declare a maximum of at most 4096 pages",
        ));
    };
    if maximum > u64::from(MAX_MEMORY_PAGES) || memory.initial > u64::from(MAX_MEMORY_PAGES) {
        return Err(PluginError::abi(format!(
            "memory limits initial={} maximum={maximum} exceed {MAX_MEMORY_PAGES} pages",
            memory.initial
        )));
    }
    Ok(())
}

fn validate_table(table: &TableType) -> Result<(), PluginError> {
    if table.table64 {
        return Err(PluginError::abi("table64 is forbidden"));
    }
    if table.shared {
        return Err(PluginError::abi("shared tables are forbidden"));
    }
    if table.initial > u64::from(MAX_TABLE_ELEMENTS)
        || table
            .maximum
            .is_some_and(|maximum| maximum > u64::from(MAX_TABLE_ELEMENTS))
    {
        return Err(PluginError::abi(format!(
            "table limits exceed {MAX_TABLE_ELEMENTS} elements"
        )));
    }
    Ok(())
}
