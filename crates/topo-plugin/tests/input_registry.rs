mod common;

use std::fs;
use std::path::Path;

use serde_json::json;
use tempfile::tempdir;
use topo_plugin::{
    package_bundle, ErrorCode, InputLimits, InputSnapshot, Manifest, PluginRegistry, PluginVersion,
};

use common::{
    patch_central_flags, patch_central_method, patch_central_name, patch_central_unix_mode,
    stored_zip,
};

fn manifest(id: &str, version: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "manifest_version": "1.0",
        "id": id,
        "name": "Campus Parser",
        "version": version,
        "abi_version": "1.0",
        "output_version": "1.0",
        "module": "parser.wasm",
        "match_any": [["inventory.csv", "circuits.csv"], ["campus.dump"]]
    }))
    .expect("manifest")
}

fn wasm(return_code: i32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module
            (memory (export "memory") 1 4096)
            (func (export "parse") (result i32) i32.const {return_code})
        )"#
    ))
    .expect("WAT")
}

fn snapshot_from_zip(bytes: &[u8]) -> Result<InputSnapshot, topo_plugin::PluginError> {
    let directory = tempdir().expect("tempdir");
    let path = directory.path().join("input.zip");
    fs::write(&path, bytes).expect("write zip");
    InputSnapshot::from_zip(&path, &InputLimits::default())
}

#[test]
fn directory_snapshot_sorts_paths_and_preserves_raw_bytes() {
    let directory = tempdir().expect("tempdir");
    fs::create_dir_all(directory.path().join("nested")).expect("nested dir");
    fs::write(directory.path().join("z.bin"), [0, 255, 10]).expect("z");
    fs::write(directory.path().join("nested/a.txt"), b"alpha").expect("a");
    fs::write(directory.path().join("b.txt"), b"beta").expect("b");
    let snapshot =
        InputSnapshot::from_path(directory.path(), &InputLimits::default()).expect("snapshot");
    let paths: Vec<_> = snapshot
        .entries()
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(paths, ["b.txt", "nested/a.txt", "z.bin"]);
    assert_eq!(snapshot.read_entry(2).expect("z bytes"), [0, 255, 10]);
    assert_eq!(snapshot.basenames().len(), 3);
}

#[test]
fn zip_snapshot_normalizes_nfc_and_sorts_entries() {
    let zip = stored_zip(&[
        ("z.txt", b"z"),
        ("e\u{301}.txt", b"accent"),
        ("dir/a.txt", b"a"),
    ]);
    let snapshot = snapshot_from_zip(&zip).expect("zip snapshot");
    let paths: Vec<_> = snapshot
        .entries()
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(paths, ["dir/a.txt", "z.txt", "é.txt"]);
    assert_eq!(snapshot.read_entry(2).expect("raw bytes"), b"accent");
}

#[test]
fn zip_snapshot_rejects_unsafe_paths_collisions_and_archive_features() {
    let path_cases = [
        ("../escape.txt", "dot"),
        ("/absolute.txt", "absolute"),
        ("dir\\file.txt", "separator"),
        ("C:/drive.txt", "absolute"),
        ("dir//empty.txt", "empty"),
        ("dir/./dot.txt", "dot"),
    ];
    for (path, fragment) in path_cases {
        let zip = stored_zip(&[(path, b"x")]);
        let error = snapshot_from_zip(&zip).expect_err(path);
        assert_eq!(error.code, ErrorCode::Input, "{path}: {}", error.message);
        assert!(
            error.message.contains(fragment),
            "{path}: unexpected error {}",
            error.message
        );
    }

    let collision = stored_zip(&[("é.txt", b"a"), ("e\u{301}.txt", b"b")]);
    assert!(snapshot_from_zip(&collision)
        .expect_err("NFC collision")
        .message
        .contains("collide"));

    let mut duplicate = stored_zip(&[("same1.txt", b"a"), ("same2.txt", b"b")]);
    patch_central_name(&mut duplicate, "same2.txt", "same1.txt");
    assert!(snapshot_from_zip(&duplicate)
        .expect_err("duplicate")
        .message
        .contains("duplicate"));

    let base = stored_zip(&[("file.txt", b"x")]);
    let mut encrypted = base.clone();
    patch_central_flags(&mut encrypted, "file.txt", 0x0001);
    assert!(snapshot_from_zip(&encrypted)
        .expect_err("encrypted")
        .message
        .contains("encrypted"));

    let mut method = base.clone();
    patch_central_method(&mut method, "file.txt", 99);
    assert!(snapshot_from_zip(&method)
        .expect_err("method")
        .message
        .contains("compression method"));

    let mut symlink = base;
    patch_central_unix_mode(&mut symlink, "file.txt", 0o120777);
    assert!(snapshot_from_zip(&symlink)
        .expect_err("symlink")
        .message
        .contains("symbolic-link"));
}

#[test]
fn input_limits_are_enforced_before_plugins_run() {
    let directory = tempdir().expect("tempdir");
    fs::write(directory.path().join("a"), b"1234").expect("a");
    fs::write(directory.path().join("b"), b"5678").expect("b");
    let limits = InputLimits {
        max_entries: 1,
        max_total_bytes: 5,
        ..InputLimits::default()
    };
    let error = InputSnapshot::from_path(directory.path(), &limits).expect_err("limits");
    assert_eq!(error.code, ErrorCode::Limit);
}

#[test]
fn single_file_snapshot_enforces_entry_and_total_limits() {
    let directory = tempdir().expect("tempdir");
    let file = directory.path().join("file.txt");
    fs::write(&file, b"1234").expect("file");

    let entry_limited = InputLimits {
        max_entries: 0,
        ..InputLimits::default()
    };
    let error = InputSnapshot::from_file(&file, &entry_limited).expect_err("entry limit");
    assert_eq!(error.code, ErrorCode::Limit);

    let total_limited = InputLimits {
        max_total_bytes: 3,
        ..InputLimits::default()
    };
    let error = InputSnapshot::from_file(&file, &total_limited).expect_err("total limit");
    assert_eq!(error.code, ErrorCode::Limit);
}

#[cfg(unix)]
#[test]
fn directory_snapshot_rejects_symlinks() {
    use std::os::unix::fs::symlink;

    let directory = tempdir().expect("tempdir");
    fs::write(directory.path().join("real.txt"), b"data").expect("real");
    symlink("real.txt", directory.path().join("link.txt")).expect("symlink");
    let error = InputSnapshot::from_path(directory.path(), &InputLimits::default())
        .expect_err("symlink input");
    assert_eq!(error.code, ErrorCode::Input);
    assert!(error.message.contains("symbolic link"));
}

#[cfg(any(unix, windows))]
#[test]
fn file_and_directory_snapshots_reject_hard_links() {
    let directory = tempdir().expect("tempdir");
    let real = directory.path().join("real.txt");
    let linked = directory.path().join("linked.txt");
    fs::write(&real, b"data").expect("real");
    fs::hard_link(&real, &linked).expect("hard link");

    let file_error =
        InputSnapshot::from_path(&real, &InputLimits::default()).expect_err("hard-linked file");
    assert_eq!(file_error.code, ErrorCode::Input);
    assert!(file_error.message.contains("hard-linked"));

    let directory_error = InputSnapshot::from_path(directory.path(), &InputLimits::default())
        .expect_err("hard-linked directory entry");
    assert_eq!(directory_error.code, ErrorCode::Input);
    assert!(directory_error.message.contains("hard-linked"));
}

#[cfg(any(unix, windows))]
#[test]
fn zip_snapshot_rejects_hard_links() {
    let directory = tempdir().expect("tempdir");
    let real = directory.path().join("real.zip");
    let linked = directory.path().join("linked.zip");
    fs::write(&real, stored_zip(&[("file.txt", b"data")])).expect("real zip");
    fs::hard_link(&real, &linked).expect("hard link");

    let error =
        InputSnapshot::from_zip(&linked, &InputLimits::default()).expect_err("hard-linked ZIP");
    assert_eq!(error.code, ErrorCode::Input);
    assert!(error.message.contains("hard-linked"));
}

#[cfg(unix)]
#[test]
fn zip_snapshot_rejects_symbolic_links() {
    use std::os::unix::fs::symlink;

    let directory = tempdir().expect("tempdir");
    let real = directory.path().join("real.zip");
    let linked = directory.path().join("linked.zip");
    fs::write(&real, stored_zip(&[("file.txt", b"data")])).expect("real zip");
    symlink("real.zip", &linked).expect("symlink");

    let error =
        InputSnapshot::from_zip(&linked, &InputLimits::default()).expect_err("symbolic-link ZIP");
    assert_eq!(error.code, ErrorCode::Input);
    assert!(error.message.contains("symbolic link"));
}

#[test]
fn registry_installs_upgrades_rolls_back_disables_and_reloads() {
    let root = tempdir().expect("tempdir");
    let mut registry = PluginRegistry::open(root.path()).expect("registry");
    let id = "com.example.campus";
    let first_manifest = manifest(id, "1.2.3");
    let first_bundle = package_bundle(&first_manifest, &wasm(1)).expect("first bundle");

    let installed = registry
        .install_bytes(&first_bundle.bytes, "first.etplugin")
        .expect("install first");
    assert!(!installed.reused);
    assert!(installed.plugin.active && installed.plugin.enabled);
    let reused = registry
        .install_bytes(&first_bundle.bytes, "copy.etplugin")
        .expect("reuse first");
    assert!(reused.reused);
    assert_eq!(registry.plugins().len(), 1);

    let conflict = package_bundle(&first_manifest, &wasm(2)).expect("conflict bundle");
    assert_eq!(
        registry
            .install_bytes(&conflict.bytes, "conflict.etplugin")
            .expect_err("same version different bytes")
            .code,
        ErrorCode::Manifest
    );

    let second_bundle = package_bundle(&manifest(id, "1.3.0"), &wasm(2)).expect("second bundle");
    registry
        .install_bytes(&second_bundle.bytes, "second.etplugin")
        .expect("install second");
    assert_eq!(
        registry.active_plugin(id).expect("active").version(),
        PluginVersion::new(1, 3, 0)
    );
    assert_eq!(
        registry.rollback(id).expect("rollback"),
        PluginVersion::new(1, 2, 3)
    );
    assert_eq!(
        registry.active_plugin(id).expect("active").version(),
        PluginVersion::new(1, 2, 3)
    );
    registry
        .activate(id, PluginVersion::new(1, 3, 0))
        .expect("activate");

    let inputs = tempdir().expect("inputs");
    fs::write(inputs.path().join("inventory.csv"), b"a").expect("inventory");
    fs::write(inputs.path().join("circuits.csv"), b"b").expect("circuits");
    let snapshot =
        InputSnapshot::from_path(inputs.path(), &InputLimits::default()).expect("snapshot");
    let candidates = registry.match_candidates(&snapshot);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].version, PluginVersion::new(1, 3, 0));

    registry.disable(id).expect("disable");
    assert!(registry.match_candidates(&snapshot).is_empty());
    registry.enable(id).expect("enable");
    assert_eq!(registry.match_candidates(&snapshot).len(), 1);

    let loaded = registry
        .load(id, PluginVersion::new(1, 2, 3))
        .expect("load old");
    assert_eq!(
        loaded.manifest,
        Manifest::parse(&first_manifest).unwrap().normalized()
    );

    let installed_manifest = registry
        .root()
        .join("installed")
        .join(id)
        .join("1.2.3")
        .join("manifest.json");
    let mut changed_manifest = first_manifest.clone();
    let start = changed_manifest
        .windows(b"Campus Parser".len())
        .position(|window| window == b"Campus Parser")
        .expect("name present");
    changed_manifest[start..start + "Campus Parser".len()].copy_from_slice(b"Other  Parser");
    fs::write(&installed_manifest, changed_manifest).expect("tamper manifest");
    assert_eq!(
        registry
            .load(id, PluginVersion::new(1, 2, 3))
            .expect_err("tampered manifest")
            .code,
        ErrorCode::Manifest
    );
}

#[test]
fn registry_rejects_missing_versions_and_rollback_below_oldest() {
    let root = tempdir().expect("tempdir");
    let mut registry = PluginRegistry::open(root.path()).expect("registry");
    let id = "com.example.only";
    let bundle = package_bundle(&manifest(id, "1.0.0"), &wasm(1)).expect("bundle");
    registry
        .install_bytes(&bundle.bytes, "only.etplugin")
        .expect("install");
    assert_eq!(
        registry.rollback(id).expect_err("no older version").code,
        ErrorCode::Manifest
    );
    assert_eq!(
        registry
            .load(id, PluginVersion::new(9, 0, 0))
            .expect_err("missing version")
            .code,
        ErrorCode::Manifest
    );
    assert_eq!(
        registry
            .activate(id, PluginVersion::new(9, 0, 0))
            .expect_err("missing activation")
            .code,
        ErrorCode::Manifest
    );
    assert!(Path::new(&registry.root().join("registry.json")).is_file());
}
