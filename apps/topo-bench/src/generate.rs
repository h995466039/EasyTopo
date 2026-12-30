use crate::cli::GenerateArgs;
use crate::util::{absolutize, sha256_file};
use crate::CliError;
use std::fs;
use std::time::Instant;
use topo_fixtures::{build_manifest, generate, BenchmarkManifest};

pub fn run_generate(args: GenerateArgs) -> Result<(), CliError> {
    let output_dir = absolutize(&args.out_dir).map_err(|error| {
        CliError::Runtime(format!("failed to resolve output directory: {error}"))
    })?;
    fs::create_dir_all(&output_dir).map_err(|error| {
        CliError::Runtime(format!(
            "failed to create output directory {}: {error}",
            output_dir.display()
        ))
    })?;

    let mut generated = Vec::with_capacity(args.sets.len());
    let mut generation_times = Vec::with_capacity(args.sets.len());
    for &set in &args.sets {
        let started = Instant::now();
        let fixture = generate(args.seed, set);
        generation_times.push(started.elapsed());
        generated.push(fixture);
    }
    let manifest = build_manifest(args.seed, &generated);
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|error| CliError::Runtime(format!("failed to serialize manifest: {error}")))?;
    let manifest_path = output_dir.join("manifest.json");

    let mut conflicts = Vec::new();
    let mut fixture_writes = Vec::with_capacity(generated.len());
    for fixture in &generated {
        let path = output_dir.join(fixture.stats.set.file_name());
        let status = match fs::read(&path) {
            Ok(existing) if existing == fixture.json => WriteStatus::Unchanged,
            Ok(_) => {
                conflicts.push(format!("{} exists with different content", path.display()));
                WriteStatus::Conflict
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => WriteStatus::Written,
            Err(error) => {
                return Err(CliError::Runtime(format!(
                    "failed to inspect {}: {error}",
                    path.display()
                )));
            }
        };
        fixture_writes.push((path, status));
    }

    let manifest_status = match fs::read(&manifest_path) {
        Ok(existing) => match serde_json::from_slice::<BenchmarkManifest>(&existing) {
            Ok(existing_manifest) if existing_manifest == manifest => WriteStatus::Unchanged,
            Ok(_) => {
                conflicts.push(format!(
                    "{} exists with a different manifest",
                    manifest_path.display()
                ));
                WriteStatus::Conflict
            }
            Err(error) => {
                conflicts.push(format!(
                    "{} exists but is not a valid manifest: {error}",
                    manifest_path.display()
                ));
                WriteStatus::Conflict
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => WriteStatus::Written,
        Err(error) => {
            return Err(CliError::Runtime(format!(
                "failed to inspect {}: {error}",
                manifest_path.display()
            )));
        }
    };

    if !conflicts.is_empty() {
        return Err(CliError::Usage(format!(
            "refusing to overwrite existing fixtures: {}",
            conflicts.join("; ")
        )));
    }

    for ((fixture, (path, status)), elapsed) in
        generated.iter().zip(&fixture_writes).zip(&generation_times)
    {
        if *status == WriteStatus::Written {
            fixture.write_to(path).map_err(|error| {
                CliError::Runtime(format!("failed to write {}: {error}", path.display()))
            })?;
        }
        println!(
            "{}: nodes={} links={} groups={} bytes={} sha256={} status={} generated_in_ms={:.3}",
            fixture.stats.set.label(),
            fixture.stats.nodes,
            fixture.stats.links,
            fixture.stats.groups,
            fixture.byte_len,
            fixture.sha256,
            status.label(),
            elapsed.as_secs_f64() * 1_000.0
        );
    }
    if manifest_status == WriteStatus::Written {
        fs::write(&manifest_path, &manifest_bytes).map_err(|error| {
            CliError::Runtime(format!(
                "failed to write {}: {error}",
                manifest_path.display()
            ))
        })?;
    }
    let manifest_disk_sha256 = sha256_file(&manifest_path).map_err(|error| {
        CliError::Runtime(format!(
            "failed to hash {}: {error}",
            manifest_path.display()
        ))
    })?;
    let manifest_disk_bytes = fs::metadata(&manifest_path)
        .map_err(|error| {
            CliError::Runtime(format!(
                "failed to inspect {}: {error}",
                manifest_path.display()
            ))
        })?
        .len();
    println!(
        "manifest: path={} sets={} bytes={} sha256={} status={}",
        manifest_path.display(),
        manifest.sets.len(),
        manifest_disk_bytes,
        manifest_disk_sha256,
        manifest_status.label()
    );
    println!("seed={} output={}", args.seed, output_dir.display());
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteStatus {
    Written,
    Unchanged,
    Conflict,
}

impl WriteStatus {
    const fn label(self) -> &'static str {
        match self {
            Self::Written => "written",
            Self::Unchanged => "unchanged",
            Self::Conflict => "conflict",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WriteStatus;
    use crate::cli::GenerateArgs;
    use crate::generate::run_generate;
    use std::fs;
    use std::path::PathBuf;
    use topo_fixtures::SetKind;

    fn temp_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "topo-bench-generate-{name}-{}-{}",
            std::process::id(),
            crate::util::unix_now_ms()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn refuses_to_overwrite_different_existing_fixture() {
        let dir = temp_dir("conflict");
        let path = dir.join("D3.topo.json");
        fs::write(&path, b"different").unwrap();
        let error = run_generate(GenerateArgs {
            seed: 42,
            sets: vec![SetKind::D3],
            out_dir: dir.clone(),
        })
        .unwrap_err();
        assert!(error.to_string().contains("refusing to overwrite"));
        assert_eq!(fs::read(&path).unwrap(), b"different");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn identical_existing_files_are_unchanged() {
        let dir = temp_dir("same");
        run_generate(GenerateArgs {
            seed: 42,
            sets: vec![SetKind::D3],
            out_dir: dir.clone(),
        })
        .unwrap();
        let before = fs::metadata(dir.join("D3.topo.json"))
            .unwrap()
            .modified()
            .unwrap();
        run_generate(GenerateArgs {
            seed: 42,
            sets: vec![SetKind::D3],
            out_dir: dir.clone(),
        })
        .unwrap();
        let after = fs::metadata(dir.join("D3.topo.json"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after);
        assert_eq!(WriteStatus::Unchanged.label(), "unchanged");
        let _ = fs::remove_dir_all(dir);
    }
}
