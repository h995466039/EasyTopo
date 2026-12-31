mod common;

use std::collections::HashSet;

use serde_json::json;
use topo_plugin::{
    package_bundle, verify_bundle_bytes, ErrorCode, Manifest, PluginVersion, MAX_MANIFEST_BYTES,
};

use common::{
    patch_central_flags, patch_central_method, patch_central_name, patch_central_unix_mode,
    stored_zip, stored_zip_with_directory,
};
use std::io::{Cursor, Read as _};
use zip::ZipArchive;

fn manifest_json(id: &str, version: &str, match_any: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "manifest_version": "1.0",
        "id": id,
        "name": "Test Parser",
        "version": version,
        "abi_version": "1.0",
        "output_version": "1.0",
        "module": "parser.wasm",
        "match_any": match_any
    }))
    .expect("manifest JSON")
}

fn valid_wasm(return_code: i32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
            (memory (export "memory") 1 4096)
            (func (export "parse") (result i32) i32.const {return_code})
        )"#
    ))
    .expect("valid WAT")
}

#[test]
fn manifest_is_strict_and_normalizes_unicode_match_names() {
    let manifest = Manifest::parse(
        &serde_json::to_vec(&json!({
            "manifest_version": "1.0",
            "id": "com.example.campus",
            "name": "Cafe\u{301}",
            "version": "1.10.0",
            "abi_version": "1.0",
            "output_version": "1.0",
            "module": "parser.wasm",
            "match_any": [["e\u{301}.csv"]]
        }))
        .expect("manifest JSON"),
    )
    .expect("valid manifest");
    assert!(PluginVersion::parse("1.10.0").unwrap() > PluginVersion::parse("1.9.9").unwrap());
    assert_eq!(manifest.name, "Café");
    assert_eq!(manifest.match_any, vec![vec!["é.csv".to_owned()]]);
    let normalized = manifest.normalized();
    assert_eq!(normalized.name, "Café");
    assert_eq!(normalized.match_any, vec![vec!["é.csv".to_owned()]]);
    assert!(normalized.matches_names(&HashSet::from(["é.csv"])));

    let collision = Manifest::parse(
        &serde_json::to_vec(&json!({
            "manifest_version": "1.0",
            "id": "com.example.campus",
            "name": "Test",
            "version": "1.0.0",
            "abi_version": "1.0",
            "output_version": "1.0",
            "module": "parser.wasm",
            "match_any": [["é.csv", "e\u{301}.csv"]]
        }))
        .expect("manifest JSON"),
    );
    assert_eq!(collision.unwrap_err().code, ErrorCode::Manifest);
}

#[test]
fn manifest_accepts_trailing_lf_and_packager_writes_normalized_json() {
    let mut manifest = manifest_json("com.example.campus", "1.2.3", json!([["a.txt"]]));
    manifest.push(b'\n');
    let parsed = Manifest::parse(&manifest).expect("trailing JSON whitespace is valid");

    let packaged = package_bundle(&manifest, &valid_wasm(1)).expect("package manifest");
    let mut archive = ZipArchive::new(Cursor::new(packaged.bytes.as_slice())).expect("ZIP archive");
    let mut stored = String::new();
    archive
        .by_name("manifest.json")
        .expect("packaged manifest")
        .read_to_string(&mut stored)
        .expect("read packaged manifest");
    assert!(!stored.ends_with('\n'));
    assert_eq!(
        Manifest::parse(stored.as_bytes()).expect("normalized manifest"),
        parsed
    );
}

#[test]
fn manifest_rejects_invalid_ids_versions_fields_and_duplicates() {
    let cases = [
        manifest_json("com.example.campus\n", "1.0.0", json!([["a"]])),
        manifest_json("com.example.campus", "01.0.0", json!([["a"]])),
        manifest_json("com.example.campus", "1.0", json!([["a"]])),
        manifest_json("com.example.campus", "65536.0.0", json!([["a"]])),
        manifest_json("com.example.campus", "1.0.0", json!([])),
        manifest_json("com.example.campus", "1.0.0", json!([["a/b"]])),
        manifest_json("com.example.campus", "1.0.0", json!([["a", "a"]])),
        br#"{
          "manifest_version":"1.0","id":"com.example.campus","name":"Test",
          "version":"1.0.0","abi_version":"1.0","output_version":"1.0",
          "module":"parser.wasm","match_any":[["a"]],"extra":true
        }"#
        .to_vec(),
        br#"{
          "manifest_version":"1.0","id":"com.example.campus","name":"Test",
          "name":"Duplicate","version":"1.0.0","abi_version":"1.0",
          "output_version":"1.0","module":"parser.wasm","match_any":[["a"]]
        }"#
        .to_vec(),
    ];
    for bytes in cases {
        let error = Manifest::parse(&bytes).expect_err("manifest must be rejected");
        assert_eq!(error.code, ErrorCode::Manifest, "{}", error.message);
    }
    assert!(Manifest::parse(&vec![b' '; MAX_MANIFEST_BYTES + 1])
        .expect_err("oversized manifest")
        .message
        .contains("maximum"));
}

#[test]
fn bundle_accepts_exact_root_files_and_rejects_extra_or_duplicate_entries() {
    let manifest = manifest_json("com.example.campus", "1.2.3", json!([["a.txt"]]));
    let wasm = valid_wasm(1);
    let packaged = package_bundle(&manifest, &wasm).expect("package");
    let verified = verify_bundle_bytes(&packaged.bytes).expect("verify package");
    assert_eq!(verified.manifest.version, PluginVersion::new(1, 2, 3));
    assert_eq!(verified.module.memory_max_pages, 4096);

    let extra = stored_zip(&[
        ("manifest.json", &manifest),
        ("parser.wasm", &wasm),
        ("notes.txt", b"extra"),
    ]);
    assert_eq!(
        verify_bundle_bytes(&extra).expect_err("extra file").code,
        ErrorCode::Manifest
    );
    let duplicate = {
        let mut bytes = stored_zip(&[("manifest.json", &manifest), ("manifest.jsoN", &manifest)]);
        patch_central_name(&mut bytes, "manifest.jsoN", "manifest.json");
        bytes
    };
    assert!(verify_bundle_bytes(&duplicate)
        .expect_err("duplicate entry")
        .message
        .contains("duplicate"));
    let directory = stored_zip_with_directory(
        &[("manifest.json", &manifest), ("parser.wasm", &wasm)],
        "nested/",
    );
    assert_eq!(
        verify_bundle_bytes(&directory).expect_err("directory").code,
        ErrorCode::Manifest
    );
}

#[test]
fn bundle_rejects_encrypted_unsupported_symlink_and_non_root_names() {
    let manifest = manifest_json("com.example.campus", "1.2.3", json!([["a.txt"]]));
    let wasm = valid_wasm(1);
    let base = stored_zip(&[("manifest.json", &manifest), ("parser.wasm", &wasm)]);

    let mut encrypted = base.clone();
    patch_central_flags(&mut encrypted, "parser.wasm", 0x0001);
    assert!(verify_bundle_bytes(&encrypted)
        .expect_err("encrypted")
        .message
        .contains("encrypted"));

    let mut method = base.clone();
    patch_central_method(&mut method, "parser.wasm", 99);
    assert!(verify_bundle_bytes(&method)
        .expect_err("unsupported method")
        .message
        .contains("compression method"));

    let mut symlink = base;
    patch_central_unix_mode(&mut symlink, "parser.wasm", 0o120777);
    assert!(verify_bundle_bytes(&symlink)
        .expect_err("symlink")
        .message
        .contains("symbolic-link"));

    let traversal = stored_zip(&[("../manifest.json", &manifest), ("parser.wasm", &wasm)]);
    assert_eq!(
        verify_bundle_bytes(&traversal)
            .expect_err("non-root path")
            .code,
        ErrorCode::Manifest
    );
}
