use crate::PluginError;
use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const ZIP64_EOCD_SIGNATURE: u32 = 0x0606_4b50;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const MAX_COMMENT_BYTES: usize = 65_535;

#[derive(Clone, Debug)]
pub(crate) struct ZipEntryInfo {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Reads and validates the central directory without letting the zip crate hide duplicates.
pub(crate) fn scan_zip<R: Read + Seek>(
    reader: &mut R,
    max_archive_bytes: u64,
    max_entries: usize,
) -> Result<Vec<ZipEntryInfo>, PluginError> {
    let archive_len = reader
        .seek(SeekFrom::End(0))
        .map_err(|error| PluginError::manifest(format!("cannot inspect ZIP: {error}")))?;
    if archive_len > max_archive_bytes {
        return Err(PluginError::manifest(format!(
            "ZIP archive is {archive_len} bytes; maximum is {max_archive_bytes}"
        )));
    }
    if archive_len < 22 {
        return Err(PluginError::manifest("ZIP archive is truncated"));
    }

    let tail_len = archive_len.min((22 + MAX_COMMENT_BYTES) as u64) as usize;
    let tail_start = archive_len - tail_len as u64;
    let mut tail = vec![0u8; tail_len];
    reader
        .seek(SeekFrom::Start(tail_start))
        .and_then(|_| reader.read_exact(&mut tail))
        .map_err(|error| PluginError::manifest(format!("cannot read ZIP directory: {error}")))?;

    let eocd_rel = find_eocd(&tail)
        .ok_or_else(|| PluginError::manifest("ZIP end-of-central-directory record not found"))?;
    let eocd_offset = tail_start + eocd_rel as u64;
    let eocd = &tail[eocd_rel..eocd_rel + 22];
    let disk_number = u16_at(eocd, 4);
    let central_disk = u16_at(eocd, 6);
    if disk_number != 0 || central_disk != 0 {
        return Err(PluginError::manifest(
            "multi-disk ZIP archives are forbidden",
        ));
    }

    let mut entry_count = u64::from(u16_at(eocd, 10));
    let mut central_size = u64::from(u32_at(eocd, 12));
    let mut central_offset = u64::from(u32_at(eocd, 16));
    let entries_on_disk = u64::from(u16_at(eocd, 8));
    if entries_on_disk != u64::from(u16_at(eocd, 10)) {
        return Err(PluginError::manifest(
            "inconsistent ZIP central-directory entry counts",
        ));
    }

    let needs_zip64 =
        entry_count == 0xffff || central_size == 0xffff_ffff || central_offset == 0xffff_ffff;
    if needs_zip64 {
        let locator_offset = eocd_offset
            .checked_sub(20)
            .ok_or_else(|| PluginError::manifest("ZIP64 locator is missing"))?;
        let mut locator = [0u8; 20];
        read_exact_at(reader, locator_offset, &mut locator)?;
        if u32_at(&locator, 0) != ZIP64_LOCATOR_SIGNATURE {
            return Err(PluginError::manifest("ZIP64 locator is missing"));
        }
        if u32_at(&locator, 4) != 0 || u32_at(&locator, 16) != 1 {
            return Err(PluginError::manifest(
                "multi-disk ZIP64 archives are forbidden",
            ));
        }
        let zip64_offset = u64_at(&locator, 8);
        let mut zip64 = [0u8; 56];
        read_exact_at(reader, zip64_offset, &mut zip64)?;
        if u32_at(&zip64, 0) != ZIP64_EOCD_SIGNATURE || u64_at(&zip64, 4) < 44 {
            return Err(PluginError::manifest("invalid ZIP64 end record"));
        }
        if u32_at(&zip64, 16) != 0 || u32_at(&zip64, 20) != 0 {
            return Err(PluginError::manifest(
                "multi-disk ZIP64 archives are forbidden",
            ));
        }
        let zip64_disk_entries = u64_at(&zip64, 24);
        entry_count = u64_at(&zip64, 32);
        if zip64_disk_entries != entry_count {
            return Err(PluginError::manifest(
                "inconsistent ZIP64 central-directory entry counts",
            ));
        }
        central_size = u64_at(&zip64, 40);
        central_offset = u64_at(&zip64, 48);
    }

    let entry_count_usize = usize::try_from(entry_count)
        .map_err(|_| PluginError::manifest("ZIP entry count exceeds platform limits"))?;
    if entry_count_usize > max_entries {
        return Err(PluginError::manifest(format!(
            "ZIP contains {entry_count_usize} entries; maximum is {max_entries}"
        )));
    }
    let central_end = central_offset
        .checked_add(central_size)
        .ok_or_else(|| PluginError::manifest("ZIP central directory overflows"))?;
    if central_end > archive_len || central_end > eocd_offset {
        return Err(PluginError::manifest(
            "ZIP central directory is outside the archive",
        ));
    }

    reader
        .seek(SeekFrom::Start(central_offset))
        .map_err(|error| PluginError::manifest(format!("cannot seek ZIP directory: {error}")))?;
    let mut remaining = central_size;
    let mut entries = Vec::with_capacity(entry_count_usize);
    let mut names = HashSet::with_capacity(entry_count_usize);

    for _ in 0..entry_count_usize {
        if remaining < 46 {
            return Err(PluginError::manifest("ZIP central directory is truncated"));
        }
        let mut fixed = [0u8; 46];
        reader
            .read_exact(&mut fixed)
            .map_err(|error| PluginError::manifest(format!("cannot read ZIP entry: {error}")))?;
        remaining -= 46;
        if u32_at(&fixed, 0) != CENTRAL_SIGNATURE {
            return Err(PluginError::manifest(
                "invalid ZIP central-directory entry signature",
            ));
        }

        let version_made_by = u16_at(&fixed, 4);
        let flags = u16_at(&fixed, 8);
        let compression_method = u16_at(&fixed, 10);
        let mut compressed_size = u64::from(u32_at(&fixed, 20));
        let mut size = u64::from(u32_at(&fixed, 24));
        let name_len = usize::from(u16_at(&fixed, 28));
        let extra_len = usize::from(u16_at(&fixed, 30));
        let comment_len = usize::from(u16_at(&fixed, 32));
        let mut disk_start = u64::from(u16_at(&fixed, 34));
        let external_attributes = u32_at(&fixed, 38);
        let mut local_header_offset = u64::from(u32_at(&fixed, 42));
        let variable_len = name_len
            .checked_add(extra_len)
            .and_then(|value| value.checked_add(comment_len))
            .ok_or_else(|| PluginError::manifest("ZIP entry lengths overflow"))?;
        if remaining < variable_len as u64 {
            return Err(PluginError::manifest(
                "ZIP central-directory entry is truncated",
            ));
        }
        let mut variable = vec![0u8; variable_len];
        reader.read_exact(&mut variable).map_err(|error| {
            PluginError::manifest(format!("cannot read ZIP entry metadata: {error}"))
        })?;
        remaining -= variable_len as u64;
        let name_bytes = &variable[..name_len];
        let extra = &variable[name_len..name_len + extra_len];

        if flags & 0x0001 != 0 || flags & 0x0040 != 0 || flags & 0x2000 != 0 {
            return Err(PluginError::manifest(format!(
                "encrypted ZIP entry {:?} is forbidden",
                String::from_utf8_lossy(name_bytes)
            )));
        }
        if !matches!(compression_method, 0 | 8) {
            return Err(PluginError::manifest(format!(
                "ZIP entry uses unsupported compression method {compression_method}; only stored and deflate are allowed"
            )));
        }
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| PluginError::manifest("ZIP entry name is not valid UTF-8"))?
            .to_owned();
        if name.is_empty() {
            return Err(PluginError::manifest("ZIP entry name must not be empty"));
        }
        if !names.insert(name.clone()) {
            return Err(PluginError::manifest(format!(
                "duplicate ZIP entry {name:?}"
            )));
        }

        let needs_entry_zip64 = compressed_size == u64::from(u32::MAX)
            || size == u64::from(u32::MAX)
            || local_header_offset == u64::from(u32::MAX)
            || disk_start == u64::from(u16::MAX);
        if needs_entry_zip64 {
            parse_zip64_extra(
                extra,
                &mut size,
                &mut compressed_size,
                &mut local_header_offset,
                &mut disk_start,
            )?;
        }
        if disk_start != 0 {
            return Err(PluginError::manifest(
                "multi-disk ZIP entries are forbidden",
            ));
        }

        let system = (version_made_by >> 8) as u8;
        let unix_mode = if system == 3 && external_attributes != 0 {
            Some(external_attributes >> 16)
        } else {
            None
        };
        let mut is_dir = name.ends_with('/');
        if let Some(mode) = unix_mode {
            let file_type = mode & 0o170000;
            match file_type {
                0o120000 => {
                    return Err(PluginError::manifest(format!(
                        "symbolic-link ZIP entry {name:?} is forbidden"
                    )));
                }
                0o100000 => {}
                0o040000 => is_dir = true,
                0 => {}
                _ => {
                    return Err(PluginError::manifest(format!(
                        "special ZIP entry {name:?} is forbidden"
                    )));
                }
            }
        }
        if system == 0 && external_attributes & 0x10 != 0 {
            is_dir = true;
        }

        entries.push(ZipEntryInfo { name, is_dir, size });
    }

    if remaining != 0 {
        return Err(PluginError::manifest(
            "ZIP central directory contains trailing unsupported records",
        ));
    }
    Ok(entries)
}

fn find_eocd(tail: &[u8]) -> Option<usize> {
    if tail.len() < 22 {
        return None;
    }
    for offset in (0..=tail.len() - 22).rev() {
        if u32_at(tail, offset) == EOCD_SIGNATURE {
            let comment_len = usize::from(u16_at(tail, offset + 20));
            if offset + 22 + comment_len == tail.len() {
                return Some(offset);
            }
        }
    }
    None
}

fn parse_zip64_extra(
    mut extra: &[u8],
    size: &mut u64,
    compressed_size: &mut u64,
    local_header_offset: &mut u64,
    disk_start: &mut u64,
) -> Result<(), PluginError> {
    while extra.len() >= 4 {
        let id = u16_at(extra, 0);
        let len = usize::from(u16_at(extra, 2));
        if extra.len() < 4 + len {
            return Err(PluginError::manifest("malformed ZIP extra field"));
        }
        let data = &extra[4..4 + len];
        if id == 0x0001 {
            let mut cursor = 0usize;
            if *size == u64::from(u32::MAX) {
                *size = take_u64(data, &mut cursor)?;
            }
            if *compressed_size == u64::from(u32::MAX) {
                *compressed_size = take_u64(data, &mut cursor)?;
            }
            if *local_header_offset == u64::from(u32::MAX) {
                *local_header_offset = take_u64(data, &mut cursor)?;
            }
            if *disk_start == u64::from(u16::MAX) {
                *disk_start = u64::from(take_u32(data, &mut cursor)?);
            }
            return Ok(());
        }
        extra = &extra[4 + len..];
    }
    Err(PluginError::manifest(
        "ZIP64 entry is missing its ZIP64 extra field",
    ))
}

fn take_u64(data: &[u8], cursor: &mut usize) -> Result<u64, PluginError> {
    if data.len().saturating_sub(*cursor) < 8 {
        return Err(PluginError::manifest("truncated ZIP64 extra field"));
    }
    let value = u64_at(data, *cursor);
    *cursor += 8;
    Ok(value)
}

fn take_u32(data: &[u8], cursor: &mut usize) -> Result<u32, PluginError> {
    if data.len().saturating_sub(*cursor) < 4 {
        return Err(PluginError::manifest("truncated ZIP64 extra field"));
    }
    let value = u32_at(data, *cursor);
    *cursor += 4;
    Ok(value)
}

fn read_exact_at<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    buffer: &mut [u8],
) -> Result<(), PluginError> {
    reader
        .seek(SeekFrom::Start(offset))
        .and_then(|_| reader.read_exact(buffer))
        .map_err(|error| PluginError::manifest(format!("cannot read ZIP structure: {error}")))
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}
