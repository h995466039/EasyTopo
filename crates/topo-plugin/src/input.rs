use crate::zip_support::scan_zip;
use crate::PluginError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tempfile::{Builder as TempBuilder, TempDir};
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;

pub const MAX_INPUT_ENTRIES: usize = 10_000;
pub const MAX_INPUT_PATH_BYTES: usize = 1_024;
pub const MAX_INPUT_FILE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_INPUT_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub const MAX_INPUT_ZIP_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_SNAPSHOT_METADATA_BYTES: u64 = 16 * 1024 * 1024;
const SNAPSHOT_VERSION: &str = "1.0";

/// Configurable limits for input normalization. Defaults match the v1.0 contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputLimits {
    pub max_entries: usize,
    pub max_path_bytes: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
    pub max_zip_bytes: u64,
}

impl Default for InputLimits {
    fn default() -> Self {
        Self {
            max_entries: MAX_INPUT_ENTRIES,
            max_path_bytes: MAX_INPUT_PATH_BYTES,
            max_file_bytes: MAX_INPUT_FILE_BYTES,
            max_total_bytes: MAX_INPUT_TOTAL_BYTES,
            max_zip_bytes: MAX_INPUT_ZIP_BYTES,
        }
    }
}

/// One normalized input entry visible to a plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputEntry {
    pub path: String,
    pub size: u64,
}

/// A private, normalized input snapshot ordered by canonical UTF-8 path bytes.
#[derive(Debug)]
pub struct InputSnapshot {
    entries: Vec<InputEntry>,
    data_dir: PathBuf,
    _owned_dir: Option<TempDir>,
}

impl InputSnapshot {
    /// Normalizes a single file, directory, or `.zip` path.
    pub fn from_path(path: impl AsRef<Path>, limits: &InputLimits) -> Result<Self, PluginError> {
        let path = path.as_ref();
        let metadata = fs::symlink_metadata(path).map_err(|error| {
            PluginError::input(format!("cannot inspect input {}: {error}", path.display()))
        })?;
        if metadata.file_type().is_symlink() {
            return Err(PluginError::input(format!(
                "input {} is a symbolic link",
                path.display()
            )));
        }
        if metadata.is_dir() {
            Self::from_directory(path, limits)
        } else if metadata.is_file()
            && path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
        {
            Self::from_zip(path, limits)
        } else {
            Self::from_file(path, limits)
        }
    }

    /// Normalizes one regular file as a single entry named by its basename.
    pub fn from_file(path: impl AsRef<Path>, limits: &InputLimits) -> Result<Self, PluginError> {
        let path = path.as_ref();
        let metadata = fs::symlink_metadata(path).map_err(|error| {
            PluginError::input(format!("cannot inspect input {}: {error}", path.display()))
        })?;
        if metadata.file_type().is_symlink() {
            return Err(PluginError::input(format!(
                "input {} is a symbolic link",
                path.display()
            )));
        }
        if !metadata.is_file() {
            return Err(PluginError::input(format!(
                "input {} is not a regular file",
                path.display()
            )));
        }
        reject_hard_link(&metadata, path)?;
        if limits.max_entries == 0 {
            return Err(PluginError::limit(format!(
                "input file count is 1; maximum is {}",
                limits.max_entries
            )));
        }
        check_limit(metadata.len(), limits.max_file_bytes, "input file size")?;
        check_limit(metadata.len(), limits.max_total_bytes, "input total size")?;
        let basename = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| PluginError::input("input filename must be valid UTF-8"))?;
        let normalized = normalize_relative_path(basename, limits.max_path_bytes)?;
        let temp = private_temp_dir()?;
        let data_path = temp.path().join("00000000.bin");
        let copied = copy_bounded(path, &data_path, limits.max_file_bytes)?;
        if copied != metadata.len() {
            return Err(PluginError::input(
                "input file changed size while being normalized",
            ));
        }
        Ok(Self {
            entries: vec![InputEntry {
                path: normalized,
                size: copied,
            }],
            data_dir: temp.path().to_path_buf(),
            _owned_dir: Some(temp),
        })
    }

    /// Normalizes a directory tree without following symbolic links.
    pub fn from_directory(
        root: impl AsRef<Path>,
        limits: &InputLimits,
    ) -> Result<Self, PluginError> {
        let root = root.as_ref();
        let root_metadata = fs::symlink_metadata(root).map_err(|error| {
            PluginError::input(format!(
                "cannot inspect input directory {}: {error}",
                root.display()
            ))
        })?;
        if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
            return Err(PluginError::input(format!(
                "input {} must be a real directory",
                root.display()
            )));
        }
        crate::platform::reject_reparse_point(root)?;

        let mut discovered = Vec::new();
        let mut total_bytes = 0u64;
        let mut pending = vec![(root.to_path_buf(), String::new())];
        while let Some((directory, prefix)) = pending.pop() {
            let mut children = fs::read_dir(&directory)
                .map_err(|error| {
                    PluginError::input(format!(
                        "cannot read input directory {}: {error}",
                        directory.display()
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| {
                    PluginError::input(format!(
                        "cannot read input directory {}: {error}",
                        directory.display()
                    ))
                })?;
            children.sort_by_key(|entry| entry.file_name());
            for child in children {
                let name = child.file_name();
                let Some(name) = name.to_str() else {
                    return Err(PluginError::input(
                        "directory entry name must be valid UTF-8",
                    ));
                };
                let component = normalize_component(name, limits.max_path_bytes)?;
                let child_path = child.path();
                let metadata = fs::symlink_metadata(&child_path).map_err(|error| {
                    PluginError::input(format!(
                        "cannot inspect input entry {}: {error}",
                        child_path.display()
                    ))
                })?;
                let file_type = metadata.file_type();
                if file_type.is_symlink() {
                    return Err(PluginError::input(format!(
                        "symbolic link {} is forbidden in input directories",
                        child_path.display()
                    )));
                }
                let relative = if prefix.is_empty() {
                    component.clone()
                } else {
                    format!("{prefix}/{component}")
                };
                if relative.len() > limits.max_path_bytes {
                    return Err(PluginError::limit(format!(
                        "input path {relative:?} exceeds {} bytes",
                        limits.max_path_bytes
                    )));
                }
                if file_type.is_dir() {
                    crate::platform::reject_reparse_point(&child_path)?;
                    pending.push((child_path, relative));
                    continue;
                }
                if !file_type.is_file() {
                    return Err(PluginError::input(format!(
                        "special input entry {} is forbidden",
                        child_path.display()
                    )));
                }
                reject_hard_link(&metadata, &child_path)?;
                if discovered.len() >= limits.max_entries {
                    return Err(PluginError::limit(format!(
                        "input contains more than {} files",
                        limits.max_entries
                    )));
                }
                check_limit(metadata.len(), limits.max_file_bytes, "input file size")?;
                total_bytes = total_bytes
                    .checked_add(metadata.len())
                    .ok_or_else(|| PluginError::limit("input total size overflowed"))?;
                check_limit(total_bytes, limits.max_total_bytes, "input total size")?;
                discovered.push((relative, child_path, metadata.len()));
            }
        }

        discovered.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
        ensure_unique_paths(discovered.iter().map(|(path, _, _)| path.as_str()))?;
        let temp = private_temp_dir()?;
        let mut entries = Vec::with_capacity(discovered.len());
        let mut actual_total = 0u64;
        for (index, (path, source, expected_size)) in discovered.into_iter().enumerate() {
            let destination = temp.path().join(format!("{index:08}.bin"));
            let copied = copy_bounded(&source, &destination, limits.max_file_bytes)?;
            if copied != expected_size {
                return Err(PluginError::input(format!(
                    "input entry {path:?} changed size while being normalized"
                )));
            }
            actual_total = actual_total
                .checked_add(copied)
                .ok_or_else(|| PluginError::limit("input total size overflowed"))?;
            check_limit(actual_total, limits.max_total_bytes, "input total size")?;
            entries.push(InputEntry { path, size: copied });
        }
        Ok(Self {
            entries,
            data_dir: temp.path().to_path_buf(),
            _owned_dir: Some(temp),
        })
    }

    /// Normalizes a ZIP archive using stored/deflate entries only.
    pub fn from_zip(path: impl AsRef<Path>, limits: &InputLimits) -> Result<Self, PluginError> {
        let path = path.as_ref();
        let metadata = fs::symlink_metadata(path).map_err(|error| {
            PluginError::input(format!(
                "cannot inspect input ZIP {}: {error}",
                path.display()
            ))
        })?;
        if metadata.file_type().is_symlink() {
            return Err(PluginError::input(format!(
                "input ZIP {} is a symbolic link",
                path.display()
            )));
        }
        if !metadata.is_file() {
            return Err(PluginError::input(format!(
                "input ZIP {} must be a regular file",
                path.display()
            )));
        }
        reject_hard_link(&metadata, path)?;
        check_limit(metadata.len(), limits.max_zip_bytes, "input ZIP size")?;
        let mut file = File::open(path).map_err(|error| {
            PluginError::input(format!("cannot open input ZIP {}: {error}", path.display()))
        })?;
        let directory = scan_zip(&mut file, limits.max_zip_bytes, limits.max_entries)
            .map_err(map_zip_scan_error)?;

        let mut discovered = Vec::new();
        let mut seen = HashSet::new();
        let mut total_bytes = 0u64;
        for (archive_index, entry) in directory.into_iter().enumerate() {
            let raw_path = if entry.is_dir {
                entry
                    .name
                    .strip_suffix('/')
                    .ok_or_else(|| PluginError::input("ZIP directory name is malformed"))?
            } else {
                entry.name.as_str()
            };
            let normalized = normalize_relative_path(raw_path, limits.max_path_bytes)?;
            if !seen.insert(normalized.clone()) {
                return Err(PluginError::input(format!(
                    "ZIP entries collide after NFC normalization at {normalized:?}"
                )));
            }
            if entry.is_dir {
                continue;
            }
            if discovered.len() >= limits.max_entries {
                return Err(PluginError::limit(format!(
                    "input ZIP contains more than {} files",
                    limits.max_entries
                )));
            }
            check_limit(entry.size, limits.max_file_bytes, "input ZIP entry size")?;
            total_bytes = total_bytes
                .checked_add(entry.size)
                .ok_or_else(|| PluginError::limit("input ZIP total size overflowed"))?;
            check_limit(total_bytes, limits.max_total_bytes, "input ZIP total size")?;
            discovered.push((normalized, archive_index, entry.size));
        }
        discovered.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
        ensure_unique_paths(discovered.iter().map(|(path, _, _)| path.as_str()))?;

        let temp = private_temp_dir()?;
        let mut archive = ZipArchive::new(file)
            .map_err(|error| PluginError::input(format!("invalid input ZIP: {error}")))?;
        let mut entries = Vec::with_capacity(discovered.len());
        let mut actual_total = 0u64;
        for (output_index, (normalized, archive_index, declared_size)) in
            discovered.into_iter().enumerate()
        {
            let mut entry = archive.by_index(archive_index).map_err(|error| {
                PluginError::input(format!("cannot open ZIP entry {normalized:?}: {error}"))
            })?;
            if entry.size() != declared_size {
                return Err(PluginError::input(format!(
                    "ZIP entry {normalized:?} has inconsistent size metadata"
                )));
            }
            let destination = temp.path().join(format!("{output_index:08}.bin"));
            let mut output = File::create(&destination).map_err(|error| {
                PluginError::process(format!(
                    "cannot create private input snapshot file: {error}"
                ))
            })?;
            let copied = std::io::copy(
                &mut entry.by_ref().take(limits.max_file_bytes + 1),
                &mut output,
            )
            .map_err(|error| {
                PluginError::input(format!(
                    "cannot decompress ZIP entry {normalized:?}: {error}"
                ))
            })?;
            output.sync_all().map_err(|error| {
                PluginError::process(format!("cannot sync input snapshot: {error}"))
            })?;
            if copied > limits.max_file_bytes {
                return Err(PluginError::limit(format!(
                    "ZIP entry {normalized:?} decompressed past {} bytes",
                    limits.max_file_bytes
                )));
            }
            if copied != declared_size {
                return Err(PluginError::input(format!(
                    "ZIP entry {normalized:?} decompressed to {copied} bytes; expected {declared_size}"
                )));
            }
            actual_total = actual_total
                .checked_add(copied)
                .ok_or_else(|| PluginError::limit("input ZIP total size overflowed"))?;
            check_limit(actual_total, limits.max_total_bytes, "input ZIP total size")?;
            entries.push(InputEntry {
                path: normalized,
                size: copied,
            });
        }

        Ok(Self {
            entries,
            data_dir: temp.path().to_path_buf(),
            _owned_dir: Some(temp),
        })
    }

    #[must_use]
    pub fn entries(&self) -> &[InputEntry] {
        &self.entries
    }

    #[must_use]
    pub fn basenames(&self) -> HashSet<&str> {
        self.entries
            .iter()
            .map(|entry| {
                entry
                    .path
                    .rsplit_once('/')
                    .map_or(entry.path.as_str(), |(_, name)| name)
            })
            .collect()
    }

    /// Reads one normalized entry's raw bytes.
    pub fn read_entry(&self, index: usize) -> Result<Vec<u8>, PluginError> {
        let entry = self.entries.get(index).ok_or_else(|| {
            PluginError::input(format!("input entry index {index} is out of range"))
        })?;
        let path = self.entry_path(index);
        let file = File::open(&path).map_err(|error| {
            PluginError::process(format!("cannot open input entry {index}: {error}"))
        })?;
        let mut bytes = Vec::with_capacity(entry.size.min(usize::MAX as u64) as usize);
        file.take(entry.size + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| {
                PluginError::process(format!("cannot read input entry {index}: {error}"))
            })?;
        if bytes.len() as u64 != entry.size {
            return Err(PluginError::process(format!(
                "input entry {index} changed size after normalization"
            )));
        }
        Ok(bytes)
    }

    pub(crate) fn open_entries(&self) -> Result<Vec<(InputEntry, File)>, PluginError> {
        let mut files = Vec::with_capacity(self.entries.len());
        for (index, entry) in self.entries.iter().enumerate() {
            let file = File::open(self.entry_path(index)).map_err(|error| {
                PluginError::process(format!("cannot open input entry {index}: {error}"))
            })?;
            files.push((entry.clone(), file));
        }
        Ok(files)
    }

    /// Writes the normalized snapshot into a private job directory.
    pub fn materialize_to(&self, job_dir: &Path) -> Result<(), PluginError> {
        let input_dir = job_dir.join("input");
        let data_dir = input_dir.join("data");
        fs::create_dir_all(&data_dir).map_err(|error| {
            PluginError::process(format!(
                "cannot create private input directory {}: {error}",
                data_dir.display()
            ))
        })?;
        set_private_dir_permissions(&input_dir)?;
        set_private_dir_permissions(&data_dir)?;
        let mut materialized_entries = Vec::with_capacity(self.entries.len());
        for (index, entry) in self.entries.iter().enumerate() {
            let filename = format!("{index:08}.bin");
            let destination = data_dir.join(&filename);
            let copied = copy_bounded(&self.entry_path(index), &destination, entry.size.max(1))?;
            if copied != entry.size {
                return Err(PluginError::process(format!(
                    "input entry {index} changed size while materializing"
                )));
            }
            materialized_entries.push(MaterializedEntry {
                path: entry.path.clone(),
                size: entry.size,
                file: filename,
            });
        }
        let snapshot = MaterializedSnapshot {
            version: SNAPSHOT_VERSION.to_owned(),
            entries: materialized_entries,
        };
        let bytes = serde_json::to_vec(&snapshot).map_err(|error| {
            PluginError::process(format!("cannot encode input snapshot: {error}"))
        })?;
        atomic_write(&input_dir.join("snapshot.json"), &bytes)?;
        Ok(())
    }

    pub(crate) fn from_materialized(
        job_dir: &Path,
        limits: &InputLimits,
    ) -> Result<Self, PluginError> {
        let input_dir = job_dir.join("input");
        let input_metadata = fs::symlink_metadata(&input_dir).map_err(|error| {
            PluginError::input(format!("cannot inspect input snapshot root: {error}"))
        })?;
        if input_metadata.file_type().is_symlink() || !input_metadata.is_dir() {
            return Err(PluginError::input(
                "input snapshot root must be a real directory",
            ));
        }
        crate::platform::reject_reparse_point(&input_dir)?;

        let snapshot_path = input_dir.join("snapshot.json");
        let metadata = fs::symlink_metadata(&snapshot_path).map_err(|error| {
            PluginError::input(format!("cannot inspect input snapshot: {error}"))
        })?;
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.len() > MAX_SNAPSHOT_METADATA_BYTES
        {
            return Err(PluginError::input("invalid input snapshot metadata file"));
        }
        reject_hard_link(&metadata, &snapshot_path)?;
        let bytes = fs::read(&snapshot_path)
            .map_err(|error| PluginError::input(format!("cannot read input snapshot: {error}")))?;
        let snapshot: MaterializedSnapshot = serde_json::from_slice(&bytes)
            .map_err(|error| PluginError::input(format!("invalid input snapshot JSON: {error}")))?;
        if snapshot.version != SNAPSHOT_VERSION {
            return Err(PluginError::input(format!(
                "unsupported input snapshot version {:?}",
                snapshot.version
            )));
        }
        if snapshot.entries.len() > limits.max_entries {
            return Err(PluginError::limit(format!(
                "input snapshot has more than {} entries",
                limits.max_entries
            )));
        }
        let data_dir = input_dir.join("data");
        let data_metadata = fs::symlink_metadata(&data_dir)
            .map_err(|error| PluginError::input(format!("cannot inspect input data: {error}")))?;
        if data_metadata.file_type().is_symlink() || !data_metadata.is_dir() {
            return Err(PluginError::input(
                "input snapshot data must be a real directory",
            ));
        }
        crate::platform::reject_reparse_point(&data_dir)?;

        let mut entries = Vec::with_capacity(snapshot.entries.len());
        let mut expected_files = HashSet::new();
        let mut previous_path: Option<String> = None;
        let mut total = 0u64;
        for (index, entry) in snapshot.entries.into_iter().enumerate() {
            let canonical = normalize_relative_path(&entry.path, limits.max_path_bytes)?;
            if canonical != entry.path {
                return Err(PluginError::input(format!(
                    "input snapshot path {:?} is not NFC-canonical",
                    entry.path
                )));
            }
            if let Some(previous) = &previous_path {
                if previous.as_bytes() >= entry.path.as_bytes() {
                    return Err(PluginError::input(
                        "input snapshot entries are not strictly sorted by path",
                    ));
                }
            }
            previous_path = Some(entry.path.clone());
            let expected_file = format!("{index:08}.bin");
            if entry.file != expected_file {
                return Err(PluginError::input(format!(
                    "input snapshot entry {index} has invalid data filename {:?}",
                    entry.file
                )));
            }
            if !expected_files.insert(entry.file.clone()) {
                return Err(PluginError::input(
                    "input snapshot contains duplicate data filenames",
                ));
            }
            check_limit(entry.size, limits.max_file_bytes, "input file size")?;
            total = total
                .checked_add(entry.size)
                .ok_or_else(|| PluginError::limit("input total size overflowed"))?;
            check_limit(total, limits.max_total_bytes, "input total size")?;
            let file_path = data_dir.join(&entry.file);
            let metadata = fs::symlink_metadata(&file_path).map_err(|error| {
                PluginError::input(format!(
                    "cannot inspect input data {}: {error}",
                    file_path.display()
                ))
            })?;
            if metadata.file_type().is_symlink()
                || !metadata.is_file()
                || metadata.len() != entry.size
            {
                return Err(PluginError::input(format!(
                    "input snapshot data file {:?} does not match metadata",
                    entry.file
                )));
            }
            reject_hard_link(&metadata, &file_path)?;
            entries.push(InputEntry {
                path: entry.path,
                size: entry.size,
            });
        }
        for child in fs::read_dir(&data_dir).map_err(|error| {
            PluginError::input(format!("cannot list input snapshot data: {error}"))
        })? {
            let child = child.map_err(|error| {
                PluginError::input(format!("cannot list input snapshot data: {error}"))
            })?;
            let name = child.file_name().to_string_lossy().into_owned();
            if !expected_files.contains(&name) {
                return Err(PluginError::input(format!(
                    "unexpected file {name:?} in input snapshot data"
                )));
            }
        }
        Ok(Self {
            entries,
            data_dir,
            _owned_dir: None,
        })
    }

    fn entry_path(&self, index: usize) -> PathBuf {
        self.data_dir.join(format!("{index:08}.bin"))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaterializedSnapshot {
    version: String,
    entries: Vec<MaterializedEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaterializedEntry {
    path: String,
    size: u64,
    file: String,
}

fn private_temp_dir() -> Result<TempDir, PluginError> {
    let temp = TempBuilder::new()
        .prefix("easytopo-plugin-input-")
        .tempdir()
        .map_err(|error| {
            PluginError::process(format!("cannot create private input snapshot: {error}"))
        })?;
    set_private_dir_permissions(temp.path())?;
    Ok(temp)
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

fn copy_bounded(source: &Path, destination: &Path, limit: u64) -> Result<u64, PluginError> {
    let input = File::open(source).map_err(|error| {
        PluginError::input(format!("cannot open {}: {error}", source.display()))
    })?;
    let mut output = File::create(destination)
        .map_err(|error| PluginError::process(format!("cannot create snapshot file: {error}")))?;
    let copied = std::io::copy(&mut input.take(limit + 1), &mut output).map_err(|error| {
        PluginError::input(format!("cannot copy {}: {error}", source.display()))
    })?;
    output
        .sync_all()
        .map_err(|error| PluginError::process(format!("cannot sync snapshot file: {error}")))?;
    if copied > limit {
        return Err(PluginError::limit(format!(
            "input file exceeds {limit} bytes"
        )));
    }
    Ok(copied)
}

fn check_limit(actual: u64, limit: u64, label: &str) -> Result<(), PluginError> {
    if actual > limit {
        return Err(PluginError::limit(format!(
            "{label} is {actual}; maximum is {limit}"
        )));
    }
    Ok(())
}

fn normalize_component(component: &str, max_path_bytes: usize) -> Result<String, PluginError> {
    let normalized: String = component.nfc().collect();
    if normalized.is_empty()
        || normalized == "."
        || normalized == ".."
        || normalized.contains(['/', '\\', '\0'])
    {
        return Err(PluginError::input(format!(
            "invalid input path component {component:?}"
        )));
    }
    if normalized.len() > max_path_bytes {
        return Err(PluginError::limit(format!(
            "input path component {normalized:?} exceeds {max_path_bytes} bytes"
        )));
    }
    Ok(normalized)
}

fn normalize_relative_path(raw: &str, max_path_bytes: usize) -> Result<String, PluginError> {
    if raw.is_empty() {
        return Err(PluginError::input("input path must not be empty"));
    }
    if raw.starts_with('/')
        || raw.contains('\\')
        || raw.contains('\0')
        || has_windows_drive_prefix(raw)
    {
        return Err(PluginError::input(format!(
            "input path {raw:?} is absolute or contains a forbidden separator"
        )));
    }
    for segment in raw.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(PluginError::input(format!(
                "input path {raw:?} contains an empty or dot segment"
            )));
        }
    }
    let normalized: String = raw.nfc().collect();
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized.contains('\\')
        || normalized.contains('\0')
        || has_windows_drive_prefix(&normalized)
    {
        return Err(PluginError::input(format!(
            "normalized input path {normalized:?} is invalid"
        )));
    }
    for segment in normalized.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(PluginError::input(format!(
                "normalized input path {normalized:?} contains an invalid segment"
            )));
        }
    }
    if normalized.len() > max_path_bytes {
        return Err(PluginError::limit(format!(
            "input path {normalized:?} exceeds {max_path_bytes} bytes"
        )));
    }
    Ok(normalized)
}

fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn reject_hard_link(metadata: &fs::Metadata, path: &Path) -> Result<(), PluginError> {
    crate::platform::reject_hard_link(metadata, path)
}

fn ensure_unique_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<(), PluginError> {
    let mut seen = HashSet::new();
    for path in paths {
        if !seen.insert(path) {
            return Err(PluginError::input(format!(
                "input entries collide after NFC normalization at {path:?}"
            )));
        }
    }
    Ok(())
}

fn map_zip_scan_error(error: PluginError) -> PluginError {
    if error.message.contains("maximum is") || error.message.contains("maximum") {
        PluginError::limit(error.message)
    } else {
        PluginError::input(error.message)
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorCode;

    #[cfg(any(unix, windows))]
    #[test]
    fn materialized_snapshot_rejects_hard_linked_entries() {
        let source = tempfile::tempdir().expect("source");
        fs::write(source.path().join("input.txt"), b"data").expect("input file");
        let snapshot = InputSnapshot::from_path(source.path(), &InputLimits::default())
            .expect("source snapshot");
        let job = tempfile::tempdir().expect("job");
        snapshot.materialize_to(job.path()).expect("materialize");

        let data_file = job.path().join("input/data/00000000.bin");
        let linked_file = job.path().join("linked.bin");
        fs::hard_link(&data_file, &linked_file).expect("hard link");

        let error = InputSnapshot::from_materialized(job.path(), &InputLimits::default())
            .expect_err("hard-linked materialized entry");
        assert_eq!(error.code, ErrorCode::Input);
        assert!(error.message.contains("hard-linked"));
    }
}
