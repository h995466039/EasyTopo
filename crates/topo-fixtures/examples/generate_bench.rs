use std::env;
use std::fs;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Instant;
use topo_fixtures::{build_manifest, generate, SetKind};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut seed = 42u64;
    let mut sets = vec![SetKind::D3, SetKind::D10];
    let mut output_dir = PathBuf::from("fixtures/bench");
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--seed" => {
                seed = arguments.next().ok_or("--seed requires a value")?.parse()?;
            }
            "--sets" => {
                let value = arguments.next().ok_or("--sets requires a value")?;
                sets = value
                    .split(',')
                    .map(SetKind::from_str)
                    .collect::<Result<Vec<_>, _>>()?;
            }
            "--out-dir" => {
                output_dir = PathBuf::from(arguments.next().ok_or("--out-dir requires a value")?);
            }
            "--help" | "-h" => {
                println!(
                    "usage: generate_bench [--seed 42] [--sets D3,D10] [--out-dir fixtures/bench]"
                );
                return Ok(());
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }

    fs::create_dir_all(&output_dir)?;
    let mut generated = Vec::new();
    for set in sets {
        let started = Instant::now();
        let fixture = generate(seed, set);
        let elapsed = started.elapsed();
        fixture.write_to(output_dir.join(set.file_name()))?;
        println!(
            "{}: {} bytes, sha256={}, generated in {:.3} ms",
            set.label(),
            fixture.byte_len,
            fixture.sha256,
            elapsed.as_secs_f64() * 1_000.0
        );
        generated.push(fixture);
    }
    let manifest = build_manifest(seed, &generated);
    fs::write(
        output_dir.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(())
}
