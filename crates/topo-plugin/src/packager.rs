use crate::wasm::validate_core_wasm;
use crate::{
    validate_wasm_module, verify_bundle_bytes, Manifest, ModuleSummary, PluginError,
    VerifiedBundle, MANIFEST_FILE, MAX_MANIFEST_BYTES, MODULE_FILE,
};
use std::collections::HashSet;
use std::io::{Cursor, Write};
use wasmparser::{BinaryReader, ExportSectionReader, ExternalKind};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

const SDK_REDUNDANT_EXPORTS: [&str; 2] = ["__heap_base", "__data_end"];

/// A validated Core Wasm module after SDK-only global exports are removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedModule {
    pub bytes: Vec<u8>,
    pub summary: ModuleSummary,
    pub removed_exports: Vec<String>,
}

/// A deterministic, fully verified `.etplugin` package ready to install.
#[derive(Clone, Debug)]
pub struct PackagedBundle {
    pub bytes: Vec<u8>,
    pub manifest: Manifest,
    pub module: ModuleSummary,
    pub sha256: String,
    pub module_sha256: String,
    pub removed_exports: Vec<String>,
}

/// Removes only the Rust SDK's whitelisted global exports and revalidates the ABI.
pub fn prepare_sdk_module(wasm: &[u8]) -> Result<PreparedModule, PluginError> {
    validate_core_wasm(wasm)?;
    if wasm.len() < 8 {
        return Err(PluginError::abi("WebAssembly header is truncated"));
    }

    let mut output = Vec::with_capacity(wasm.len());
    output.extend_from_slice(&wasm[..8]);
    let mut cursor = 8usize;
    let mut saw_export_section = false;
    let mut removed_exports = Vec::new();

    while cursor < wasm.len() {
        let section_start = cursor;
        let section_id = wasm[cursor];
        cursor += 1;
        let (section_size, payload_start) = read_u32_leb(wasm, cursor)?;
        let payload_end = payload_start
            .checked_add(section_size as usize)
            .filter(|end| *end <= wasm.len())
            .ok_or_else(|| PluginError::abi("WebAssembly section extends past the module"))?;
        let payload = &wasm[payload_start..payload_end];
        cursor = payload_end;

        if section_id != 7 {
            output.extend_from_slice(&wasm[section_start..payload_end]);
            continue;
        }
        if saw_export_section {
            return Err(PluginError::abi(
                "WebAssembly module contains duplicate export sections",
            ));
        }
        saw_export_section = true;
        let rewritten = rewrite_export_section(payload, payload_start, &mut removed_exports)?;
        output.push(7);
        write_u32_leb(&mut output, rewritten.len() as u32);
        output.extend_from_slice(&rewritten);
    }

    if !saw_export_section {
        return Err(PluginError::abi(
            "module must export exactly memory and parse; no export section found",
        ));
    }

    let summary = validate_wasm_module(&output)?;
    Ok(PreparedModule {
        bytes: output,
        summary,
        removed_exports,
    })
}

/// Builds a deterministic `.etplugin` containing only `manifest.json` and
/// `parser.wasm`, then independently verifies the finished package.
pub fn package_bundle(manifest_bytes: &[u8], wasm: &[u8]) -> Result<PackagedBundle, PluginError> {
    let manifest = Manifest::parse(manifest_bytes)?.normalized();
    let prepared = prepare_sdk_module(wasm)?;
    let normalized_manifest = serde_json::to_vec(&manifest)
        .map_err(|error| PluginError::process(format!("cannot encode manifest: {error}")))?;
    if normalized_manifest.len() > MAX_MANIFEST_BYTES {
        return Err(PluginError::manifest(format!(
            "normalized manifest is {} bytes; maximum is {MAX_MANIFEST_BYTES}",
            normalized_manifest.len()
        )));
    }

    let timestamp = DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0)
        .map_err(|error| PluginError::process(format!("cannot set ZIP timestamp: {error}")))?;
    let manifest_options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(timestamp)
        .unix_permissions(0o644);
    let module_options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(timestamp)
        .unix_permissions(0o644);

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(MANIFEST_FILE, manifest_options)
        .map_err(|error| PluginError::process(format!("cannot create plugin ZIP: {error}")))?;
    writer
        .write_all(&normalized_manifest)
        .map_err(|error| PluginError::process(format!("cannot write plugin ZIP: {error}")))?;
    writer
        .start_file(MODULE_FILE, module_options)
        .map_err(|error| PluginError::process(format!("cannot create plugin ZIP: {error}")))?;
    writer
        .write_all(&prepared.bytes)
        .map_err(|error| PluginError::process(format!("cannot write plugin ZIP: {error}")))?;
    let bytes = writer
        .finish()
        .map_err(|error| PluginError::process(format!("cannot finish plugin ZIP: {error}")))?
        .into_inner();
    let verified = verify_bundle_bytes(&bytes)?;
    let module_sha256 = VerifiedBundle::digest_bytes(&prepared.bytes);
    Ok(PackagedBundle {
        sha256: verified.sha256,
        module_sha256,
        bytes,
        manifest: verified.manifest,
        module: verified.module,
        removed_exports: prepared.removed_exports,
    })
}

fn rewrite_export_section(
    payload: &[u8],
    payload_offset: usize,
    removed_exports: &mut Vec<String>,
) -> Result<Vec<u8>, PluginError> {
    let reader = ExportSectionReader::new(BinaryReader::new(payload, payload_offset))
        .map_err(|error| PluginError::abi(format!("invalid export section: {error}")))?;
    let mut retained = Vec::new();
    let mut names = HashSet::new();
    for export in reader {
        let export =
            export.map_err(|error| PluginError::abi(format!("invalid export entry: {error}")))?;
        if !names.insert(export.name.to_owned()) {
            return Err(PluginError::abi(format!(
                "duplicate export {:?}",
                export.name
            )));
        }
        if SDK_REDUNDANT_EXPORTS.contains(&export.name) {
            if export.kind != ExternalKind::Global {
                return Err(PluginError::abi(format!(
                    "whitelisted SDK export {:?} must be a global export",
                    export.name
                )));
            }
            removed_exports.push(export.name.to_owned());
            continue;
        }
        retained.push((export.name.to_owned(), export.kind, export.index));
    }

    let mut rewritten = Vec::new();
    write_u32_leb(&mut rewritten, retained.len() as u32);
    for (name, kind, index) in retained {
        if name.len() > u32::MAX as usize {
            return Err(PluginError::abi(
                "export name exceeds the WebAssembly limit",
            ));
        }
        write_u32_leb(&mut rewritten, name.len() as u32);
        rewritten.extend_from_slice(name.as_bytes());
        rewritten.push(external_kind_byte(kind)?);
        write_u32_leb(&mut rewritten, index);
    }
    Ok(rewritten)
}

fn external_kind_byte(kind: ExternalKind) -> Result<u8, PluginError> {
    match kind {
        ExternalKind::Func => Ok(0),
        ExternalKind::Table => Ok(1),
        ExternalKind::Memory => Ok(2),
        ExternalKind::Global => Ok(3),
        ExternalKind::Tag => Ok(4),
    }
}

fn read_u32_leb(bytes: &[u8], start: usize) -> Result<(u32, usize), PluginError> {
    let mut value = 0u32;
    for index in 0..5 {
        let byte = *bytes
            .get(start + index)
            .ok_or_else(|| PluginError::abi("truncated WebAssembly section size"))?;
        if index == 4 && byte & 0xf0 != 0 {
            return Err(PluginError::abi("WebAssembly section size exceeds u32"));
        }
        value |= u32::from(byte & 0x7f) << (index * 7);
        if byte & 0x80 == 0 {
            return Ok((value, start + index + 1));
        }
    }
    Err(PluginError::abi(
        "WebAssembly section size uses more than five LEB128 bytes",
    ))
}

fn write_u32_leb(output: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        output.push(byte);
        if value == 0 {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Manifest, MAX_PACKAGE_BYTES};

    fn manifest() -> Vec<u8> {
        br#"{
          "manifest_version": "1.0",
          "id": "com.example.packager",
          "name": "Packager",
          "version": "1.2.3",
          "abi_version": "1.0",
          "output_version": "1.0",
          "module": "parser.wasm",
          "match_any": [["input.txt"]]
        }"#
        .to_vec()
    }

    #[test]
    fn packager_strips_only_sdk_global_exports_and_is_deterministic() {
        let wasm = wat::parse_str(
            r#"(module
                (memory (export "memory") 1 4096)
                (global $heap i32 (i32.const 1024))
                (global (export "__heap_base") i32 (i32.const 1024))
                (global (export "__data_end") i32 (i32.const 2048))
                (func (export "parse") (result i32) i32.const 1)
            )"#,
        )
        .expect("valid WAT");
        let first = package_bundle(&manifest(), &wasm).expect("package");
        let second = package_bundle(&manifest(), &wasm).expect("package");
        assert_eq!(first.bytes, second.bytes);
        assert_eq!(first.removed_exports, ["__heap_base", "__data_end"]);
        assert!(first.bytes.len() <= MAX_PACKAGE_BYTES);
        assert_eq!(first.manifest.id, "com.example.packager");
        assert_eq!(first.module.memory_max_pages, 4096);
    }

    #[test]
    fn packager_rejects_non_whitelisted_and_non_global_exports() {
        let extra = wat::parse_str(
            r#"(module
                (memory (export "memory") 1 1)
                (func (export "parse") (result i32) i32.const 0)
                (func (export "debug") (result i32) i32.const 0)
            )"#,
        )
        .expect("valid WAT");
        let error = package_bundle(&manifest(), &extra).expect_err("extra export");
        assert!(error.message.contains("exactly memory and parse"));

        let wrong_kind = wat::parse_str(
            r#"(module
                (memory (export "memory") 1 1)
                (func (export "parse") (result i32) i32.const 0)
                (func (export "__heap_base") (result i32) i32.const 0)
            )"#,
        )
        .expect("valid WAT");
        let error = package_bundle(&manifest(), &wrong_kind).expect_err("wrong kind");
        assert!(error.message.contains("must be a global export"));
    }

    #[test]
    fn manifest_validation_normalizes_match_names() {
        let parsed = Manifest::parse(&manifest()).expect("manifest");
        assert_eq!(parsed.version.to_string(), "1.2.3");
    }
}
