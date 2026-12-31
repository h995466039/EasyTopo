use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;
use topo_plugin::{package_bundle, MAX_MANIFEST_BYTES, MAX_WASM_BYTES};

const USAGE: &str = "\
etplugin-pack - build an offline EasyTopo parsing plugin bundle

USAGE:
    etplugin-pack --manifest <manifest.json> --wasm <parser.wasm> --output <plugin.etplugin>
    etplugin-pack --help

OPTIONS:
    --manifest <FILE>    Strict v1.0 manifest JSON
    --wasm <FILE>        Compiled Core Wasm parser module
    --output <FILE>      Destination .etplugin ZIP
    --help, -h           Show this help text and exit
";

struct Arguments {
    manifest: PathBuf,
    wasm: PathBuf,
    output: PathBuf,
}

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let arguments = match parse_arguments() {
        Ok(Some(arguments)) => arguments,
        Ok(None) => {
            print!("{USAGE}");
            return 0;
        }
        Err(message) => {
            eprintln!("{message}\n\n{USAGE}");
            return 2;
        }
    };
    if let Err(error) = package(&arguments) {
        eprintln!("{error}");
        return 1;
    }
    0
}

fn parse_arguments() -> Result<Option<Arguments>, String> {
    let mut arguments = std::env::args_os().skip(1);
    let Some(first) = arguments.next() else {
        return Err("missing arguments".to_owned());
    };
    if first == "--help" || first == "-h" {
        if arguments.next().is_some() {
            return Err("--help does not accept additional arguments".to_owned());
        }
        return Ok(None);
    }

    let mut manifest = None;
    let mut wasm = None;
    let mut output = None;
    let mut pending = Some(first);
    loop {
        let option = match pending.take() {
            Some(option) => option,
            None => match arguments.next() {
                Some(option) => option,
                None => break,
            },
        };
        let slot = match option.to_str() {
            Some("--manifest") => &mut manifest,
            Some("--wasm") => &mut wasm,
            Some("--output") => &mut output,
            _ => return Err(format!("unknown argument {:?}", option)),
        };
        if slot.is_some() {
            return Err(format!("duplicate argument {:?}", option));
        }
        let value = arguments
            .next()
            .ok_or_else(|| format!("missing value for {:?}", option))?;
        *slot = Some(PathBuf::from(value));
    }

    Ok(Some(Arguments {
        manifest: manifest.ok_or_else(|| "missing --manifest".to_owned())?,
        wasm: wasm.ok_or_else(|| "missing --wasm".to_owned())?,
        output: output.ok_or_else(|| "missing --output".to_owned())?,
    }))
}

fn package(arguments: &Arguments) -> Result<(), topo_plugin::PluginError> {
    let manifest_bytes = read_bounded(&arguments.manifest, MAX_MANIFEST_BYTES, "manifest")?;
    let wasm_bytes = read_bounded(&arguments.wasm, MAX_WASM_BYTES, "module")?;
    let packaged = package_bundle(&manifest_bytes, &wasm_bytes)?;
    let parent = arguments
        .output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|error| {
        topo_plugin::PluginError::process(format!(
            "cannot create output directory {}: {error}",
            parent.display()
        ))
    })?;
    let mut temporary = NamedTempFile::new_in(parent).map_err(|error| {
        topo_plugin::PluginError::process(format!(
            "cannot create temporary output in {}: {error}",
            parent.display()
        ))
    })?;
    temporary
        .write_all(&packaged.bytes)
        .and_then(|()| temporary.as_file_mut().sync_all())
        .map_err(|error| {
            topo_plugin::PluginError::process(format!("cannot write plugin package: {error}"))
        })?;
    temporary.persist(&arguments.output).map_err(|error| {
        topo_plugin::PluginError::process(format!(
            "cannot publish plugin package {}: {}",
            arguments.output.display(),
            error.error
        ))
    })?;

    println!(
        "packaged {} ({} bytes, sha256 {})",
        arguments.output.display(),
        packaged.bytes.len(),
        packaged.sha256
    );
    println!(
        "plugin {} {}; module sha256 {}; removed SDK exports: {}",
        packaged.manifest.id,
        packaged.manifest.version,
        packaged.module_sha256,
        if packaged.removed_exports.is_empty() {
            "none".to_owned()
        } else {
            packaged.removed_exports.join(", ")
        }
    );
    Ok(())
}

fn read_bounded(
    path: &Path,
    limit: usize,
    label: &str,
) -> Result<Vec<u8>, topo_plugin::PluginError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        topo_plugin::PluginError::manifest(format!(
            "cannot inspect {label} {}: {error}",
            path.display()
        ))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(topo_plugin::PluginError::manifest(format!(
            "{label} {} must be a regular file",
            path.display()
        )));
    }
    if metadata.len() > limit as u64 {
        return Err(topo_plugin::PluginError::manifest(format!(
            "{label} is {} bytes; maximum is {limit}",
            metadata.len()
        )));
    }
    let mut file = File::open(path).map_err(|error| {
        topo_plugin::PluginError::manifest(format!(
            "cannot open {label} {}: {error}",
            path.display()
        ))
    })?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    std::io::Read::read_to_end(&mut file, &mut bytes).map_err(|error| {
        topo_plugin::PluginError::manifest(format!(
            "cannot read {label} {}: {error}",
            path.display()
        ))
    })?;
    Ok(bytes)
}
