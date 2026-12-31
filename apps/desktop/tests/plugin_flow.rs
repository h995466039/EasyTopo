use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use desktop::pipeline::load_pipeline_bytes;
use topo_plugin::{
    execute_in_process, InputLimits, InputSnapshot, PluginRegistry, PluginRunner, PluginVersion,
    RunLimits, RunnerConfig,
};

static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let sequence = TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "easytop-desktop-plugin-flow-{label}-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn runner_executable() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "plugin-runner.exe"
    } else {
        "plugin-runner"
    };
    let path = workspace_root().join("target/debug").join(name);
    if path.is_file() {
        return Some(path);
    }
    if std::env::var("EASYTOPO_REQUIRE_PLUGIN_RUNNER").as_deref() == Ok("1") {
        panic!(
            "EASYTOPO_REQUIRE_PLUGIN_RUNNER=1, but plugin-runner is missing at {}",
            path.display()
        );
    }
    None
}

#[test]
fn sample_plugin_parses_both_inputs_and_enters_strict_pipeline() {
    let temp = TempDir::new("sample");
    let registry_root = temp.path().join("registry");
    let mut registry = PluginRegistry::open(&registry_root).unwrap();
    let sample_plugin = workspace_root().join("samples/plugins/campus-dual-table.etplugin");
    let outcome = registry.install_bundle(&sample_plugin).unwrap();
    assert_eq!(outcome.plugin.id(), "com.example.campus");
    assert_eq!(outcome.plugin.version(), PluginVersion::new(1, 2, 0));

    let loaded = registry
        .load("com.example.campus", PluginVersion::new(1, 2, 0))
        .unwrap();
    let runner = runner_executable().map(|executable| {
        PluginRunner::new(RunnerConfig {
            executable: Some(executable),
            ..RunnerConfig::default()
        })
    });

    for relative in [
        "samples/plugin-inputs/campus-dual-table/dual-table",
        "samples/plugin-inputs/campus-dual-table/merged/campus.dump",
    ] {
        let input_path = workspace_root().join(relative);
        let input = InputSnapshot::from_path(&input_path, &InputLimits::default()).unwrap();
        let candidates = registry.match_candidates(&input);
        assert_eq!(candidates.len(), 1, "missing candidate for {relative}");
        assert_eq!(candidates[0].id, "com.example.campus");

        let staged = match runner.as_ref() {
            Some(runner) => runner
                .run_loaded(&loaded, &input, &|| false)
                .expect("sample plugin should run through plugin-runner"),
            None => execute_in_process(
                &loaded.wasm,
                &input,
                &RunLimits::default(),
                Arc::new(|| false),
                Box::new(|_| {}),
            )
            .expect("sample plugin should run in-process when plugin-runner is not built"),
        };
        let scene = load_pipeline_bytes(Path::new("plugin-output.topo.json"), &staged.bytes)
            .expect("plugin output must pass strict validation, layout and scene build");
        let snapshot = scene.scene.snapshot();
        assert_eq!(snapshot.nodes.len(), 2, "input {relative}");
        assert_eq!(snapshot.ports.len(), 2, "input {relative}");
        assert_eq!(snapshot.links.len(), 1, "input {relative}");
    }
}
