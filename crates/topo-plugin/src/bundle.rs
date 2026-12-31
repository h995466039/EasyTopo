use crate::zip_support::scan_zip;
use crate::{
    validate_wasm_module, Manifest, ModuleSummary, PluginError, MANIFEST_FILE, MAX_MANIFEST_BYTES,
    MAX_WASM_BYTES, MODULE_FILE,
};
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};
use std::path::Path;
use zip::ZipArchive;

pub const MAX_PACKAGE_BYTES: usize = 32 * 1024 * 1024;

/// A fully verified `.etplugin` package ready for installation or execution.
#[derive(Clone, Debug)]
pub struct VerifiedBundle {
    pub manifest: Manifest,
    pub wasm: Vec<u8>,
    pub sha256: String,
    pub module: ModuleSummary,
    pub package_bytes: usize,
}

impl VerifiedBundle {
    /// Computes the lowercase SHA-256 digest of arbitrary package bytes.
    #[must_use]
    pub fn digest_bytes(bytes: &[u8]) -> String {
        let digest = Sha256::digest(bytes);
        let mut output = String::with_capacity(digest.len() * 2);
        for byte in digest {
            use std::fmt::Write as _;
            let _ = write!(output, "{byte:02x}");
        }
        output
    }
}

/// Verifies a `.etplugin` file from disk without installing it.
pub fn verify_bundle_file(path: &Path) -> Result<VerifiedBundle, PluginError> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        PluginError::manifest(format!(
            "cannot read plugin package {}: {error}",
            path.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(PluginError::manifest(format!(
            "plugin package {} is not a regular file",
            path.display()
        )));
    }
    if metadata.len() > MAX_PACKAGE_BYTES as u64 {
        return Err(PluginError::manifest(format!(
            "plugin package is {} bytes; maximum is {MAX_PACKAGE_BYTES}",
            metadata.len()
        )));
    }
    let bytes = std::fs::read(path).map_err(|error| {
        PluginError::manifest(format!(
            "cannot read plugin package {}: {error}",
            path.display()
        ))
    })?;
    verify_bundle_bytes(&bytes)
}

/// Verifies in-memory `.etplugin` bytes.
pub fn verify_bundle_bytes(bytes: &[u8]) -> Result<VerifiedBundle, PluginError> {
    if bytes.len() > MAX_PACKAGE_BYTES {
        return Err(PluginError::manifest(format!(
            "plugin package is {} bytes; maximum is {MAX_PACKAGE_BYTES}",
            bytes.len()
        )));
    }

    let mut cursor = Cursor::new(bytes);
    let entries = scan_zip(&mut cursor, MAX_PACKAGE_BYTES as u64, 2)?;
    if entries.len() != 2 {
        return Err(PluginError::manifest(format!(
            "plugin package must contain exactly manifest.json and parser.wasm; found {} entries",
            entries.len()
        )));
    }
    let mut manifest_entry = None;
    let mut module_entry = None;
    for entry in entries {
        if entry.is_dir {
            return Err(PluginError::manifest(format!(
                "directory entry {:?} is not allowed in a plugin package",
                entry.name
            )));
        }
        match entry.name.as_str() {
            MANIFEST_FILE => manifest_entry = Some(entry),
            MODULE_FILE => module_entry = Some(entry),
            other => {
                return Err(PluginError::manifest(format!(
                    "unexpected root entry {other:?} in plugin package"
                )));
            }
        }
    }
    let manifest_entry = manifest_entry
        .ok_or_else(|| PluginError::manifest("plugin package is missing manifest.json"))?;
    let module_entry = module_entry
        .ok_or_else(|| PluginError::manifest("plugin package is missing parser.wasm"))?;
    if manifest_entry.size > MAX_MANIFEST_BYTES as u64 {
        return Err(PluginError::manifest(format!(
            "manifest.json is {} bytes; maximum is {MAX_MANIFEST_BYTES}",
            manifest_entry.size
        )));
    }
    if module_entry.size > MAX_WASM_BYTES as u64 {
        return Err(PluginError::manifest(format!(
            "parser.wasm is {} bytes; maximum is {MAX_WASM_BYTES}",
            module_entry.size
        )));
    }

    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| PluginError::manifest(format!("invalid plugin ZIP: {error}")))?;
    let manifest_bytes = read_exact_entry(
        &mut archive,
        MANIFEST_FILE,
        MAX_MANIFEST_BYTES,
        manifest_entry.size,
        "manifest.json",
    )?;
    let wasm = read_exact_entry(
        &mut archive,
        MODULE_FILE,
        MAX_WASM_BYTES,
        module_entry.size,
        "parser.wasm",
    )?;

    let manifest = Manifest::parse(&manifest_bytes)?.normalized();
    let module = validate_wasm_module(&wasm)?;
    Ok(VerifiedBundle {
        manifest,
        wasm,
        sha256: VerifiedBundle::digest_bytes(bytes),
        module,
        package_bytes: bytes.len(),
    })
}

fn read_exact_entry(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: usize,
    declared_size: u64,
    label: &str,
) -> Result<Vec<u8>, PluginError> {
    let file = archive
        .by_name(name)
        .map_err(|error| PluginError::manifest(format!("cannot open {label}: {error}")))?;
    if file.size() != declared_size {
        return Err(PluginError::manifest(format!(
            "{label} size metadata is inconsistent"
        )));
    }
    let mut bytes = Vec::with_capacity(declared_size.min(limit as u64) as usize);
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| PluginError::manifest(format!("cannot read {label}: {error}")))?;
    if bytes.len() > limit {
        return Err(PluginError::manifest(format!(
            "{label} decompressed past the {limit}-byte limit"
        )));
    }
    if bytes.len() as u64 != declared_size {
        return Err(PluginError::manifest(format!(
            "{label} decompressed size does not match its directory entry"
        )));
    }
    Ok(bytes)
}
