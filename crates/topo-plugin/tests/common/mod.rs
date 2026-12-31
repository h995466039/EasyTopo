#![allow(dead_code)]

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

pub fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let timestamp = DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0).expect("fixed timestamp");
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(timestamp)
        .unix_permissions(0o644);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        writer.start_file(*name, options).expect("start file");
        writer.write_all(data).expect("write entry");
    }
    writer.finish().expect("finish ZIP").into_inner()
}

pub fn stored_zip_with_directory(entries: &[(&str, &[u8])], directory: &str) -> Vec<u8> {
    let timestamp = DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0).expect("fixed timestamp");
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(timestamp)
        .unix_permissions(0o644);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .add_directory(directory, options)
        .expect("start directory");
    for (name, data) in entries {
        writer.start_file(*name, options).expect("start file");
        writer.write_all(data).expect("write entry");
    }
    writer.finish().expect("finish ZIP").into_inner()
}

pub fn patch_central_flags(bytes: &mut [u8], name: &str, flags: u16) {
    let offset = central_entry_offset(bytes, name);
    bytes[offset + 8..offset + 10].copy_from_slice(&flags.to_le_bytes());
}

pub fn patch_central_method(bytes: &mut [u8], name: &str, method: u16) {
    let offset = central_entry_offset(bytes, name);
    bytes[offset + 10..offset + 12].copy_from_slice(&method.to_le_bytes());
}

pub fn patch_central_name(bytes: &mut [u8], old_name: &str, new_name: &str) {
    assert_eq!(
        old_name.len(),
        new_name.len(),
        "central names must have equal length"
    );
    let offset = central_entry_offset(bytes, old_name);
    bytes[offset + 46..offset + 46 + old_name.len()].copy_from_slice(new_name.as_bytes());
}

pub fn patch_central_unix_mode(bytes: &mut [u8], name: &str, mode: u32) {
    let offset = central_entry_offset(bytes, name);
    let version = u16::from_le_bytes([bytes[offset + 4], bytes[offset + 5]]);
    bytes[offset + 4..offset + 6].copy_from_slice(&((3u16 << 8) | (version & 0xff)).to_le_bytes());
    bytes[offset + 38..offset + 42].copy_from_slice(&(mode << 16).to_le_bytes());
}

fn central_entry_offset(bytes: &[u8], name: &str) -> usize {
    let signature = [0x50, 0x4b, 0x01, 0x02];
    for offset in 0..bytes.len().saturating_sub(45) {
        if bytes[offset..offset + 4] != signature {
            continue;
        }
        let name_len = usize::from(u16::from_le_bytes([bytes[offset + 28], bytes[offset + 29]]));
        let start = offset + 46;
        let end = start + name_len;
        if end <= bytes.len() && &bytes[start..end] == name.as_bytes() {
            return offset;
        }
    }
    panic!("central-directory entry {name:?} not found");
}
