use std::ffi::OsString;
use std::path::PathBuf;

use crate::replay::TrackKind;

pub const DEFAULT_BENCH_SECONDS: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchMode {
    Cold,
    Warm,
}

impl BenchMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Warm => "warm",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BenchCli {
    pub mode: BenchMode,
    pub runs: usize,
    pub round_index: usize,
    pub set: String,
    pub output: PathBuf,
    pub tracks: Vec<TrackKind>,
    pub seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CliOptions {
    pub file: Option<PathBuf>,
    pub capture_dir: Option<PathBuf>,
    pub bench: Option<BenchCli>,
    pub smoke_exit_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliError {
    Help,
    Usage(String),
}

impl std::fmt::Display for CliError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Help => formatter.write_str(help_text()),
            Self::Usage(message) => write!(formatter, "{message}\n\n{}", help_text()),
        }
    }
}

impl std::error::Error for CliError {}

pub fn parse<I>(arguments: I) -> Result<CliOptions, CliError>
where
    I: IntoIterator<Item = OsString>,
{
    let arguments = arguments
        .into_iter()
        .map(|argument| {
            argument
                .into_string()
                .map_err(|_| CliError::Usage("命令行参数必须是有效 UTF-8".to_owned()))
        })
        .collect::<Result<Vec<_>, _>>()?;

    if arguments
        .iter()
        .any(|argument| matches!(argument.as_str(), "--help" | "-h"))
    {
        return Err(CliError::Help);
    }

    let mut file = None;
    let mut capture_dir = None;
    let mut bench_mode = None;
    let mut bench_runs = None;
    let mut bench_round_index = 0usize;
    let mut bench_set = None;
    let mut bench_output = None;
    let mut bench_tracks = None;
    let mut bench_seconds = DEFAULT_BENCH_SECONDS;
    let mut smoke_exit_ms = None;

    let mut index = 0;
    while index < arguments.len() {
        let option = arguments[index].as_str();
        let mut take_value = |name: &str| -> Result<String, CliError> {
            index += 1;
            arguments
                .get(index)
                .cloned()
                .ok_or_else(|| CliError::Usage(format!("{name} 缺少参数值")))
        };
        match option {
            "--file" => file = Some(PathBuf::from(take_value("--file")?)),
            "--bench-capture-dir" => {
                capture_dir = Some(PathBuf::from(take_value("--bench-capture-dir")?));
            }
            "--bench-mode" => {
                let value = take_value("--bench-mode")?;
                bench_mode = Some(match value.as_str() {
                    "cold" => BenchMode::Cold,
                    "warm" => BenchMode::Warm,
                    other => {
                        return Err(CliError::Usage(format!(
                            "未知 --bench-mode {other:?}，可选 cold 或 warm"
                        )));
                    }
                });
            }
            "--bench-runs" => {
                let value = take_value("--bench-runs")?;
                let runs = value
                    .parse::<usize>()
                    .map_err(|_| CliError::Usage(format!("无效 --bench-runs {value:?}")))?;
                if runs == 0 {
                    return Err(CliError::Usage("--bench-runs 必须至少为 1".to_owned()));
                }
                bench_runs = Some(runs);
            }
            "--bench-round-index" => {
                let value = take_value("--bench-round-index")?;
                bench_round_index = value
                    .parse::<usize>()
                    .map_err(|_| CliError::Usage(format!("无效 --bench-round-index {value:?}")))?;
            }
            "--bench-set" => bench_set = Some(take_value("--bench-set")?),
            "--bench-output" => {
                bench_output = Some(PathBuf::from(take_value("--bench-output")?));
            }
            "--bench-tracks" => {
                let value = take_value("--bench-tracks")?;
                bench_tracks = Some(parse_tracks(&value)?);
            }
            "--bench-seconds" => {
                let value = take_value("--bench-seconds")?;
                bench_seconds = value
                    .parse::<f64>()
                    .map_err(|_| CliError::Usage(format!("无效 --bench-seconds {value:?}")))?;
                if !bench_seconds.is_finite() || bench_seconds <= 0.0 {
                    return Err(CliError::Usage("--bench-seconds 必须是有限正数".to_owned()));
                }
            }
            "--smoke-exit-ms" => {
                let value = take_value("--smoke-exit-ms")?;
                smoke_exit_ms = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| CliError::Usage(format!("无效 --smoke-exit-ms {value:?}")))?,
                );
            }
            other => {
                return Err(CliError::Usage(format!("未知参数 {other:?}")));
            }
        }
        index += 1;
    }

    let bench = if let Some(mode) = bench_mode {
        let runs = bench_runs.unwrap_or(1);
        if mode == BenchMode::Cold && runs != 1 {
            return Err(CliError::Usage("cold 模式只接受 --bench-runs 1".to_owned()));
        }
        let _file = file
            .clone()
            .ok_or_else(|| CliError::Usage("基准模式必须提供 --file <path>".to_owned()))?;
        let set = bench_set
            .ok_or_else(|| CliError::Usage("基准模式必须提供 --bench-set <SET>".to_owned()))?;
        let output = bench_output
            .ok_or_else(|| CliError::Usage("基准模式必须提供 --bench-output <JSONL>".to_owned()))?;
        let tracks = bench_tracks.unwrap_or_else(TrackKind::all);
        Some(BenchCli {
            mode,
            runs,
            round_index: bench_round_index,
            set,
            output,
            tracks,
            seconds: bench_seconds,
        })
    } else {
        if bench_runs.is_some()
            || bench_set.is_some()
            || bench_output.is_some()
            || bench_tracks.is_some()
        {
            return Err(CliError::Usage(
                "基准参数必须与 --bench-mode 一起使用".to_owned(),
            ));
        }
        None
    };

    Ok(CliOptions {
        file,
        capture_dir,
        bench,
        smoke_exit_ms,
    })
}

fn parse_tracks(value: &str) -> Result<Vec<TrackKind>, CliError> {
    let mut tracks = Vec::new();
    for item in value.split(',') {
        let track = TrackKind::parse(item.trim()).ok_or_else(|| {
            CliError::Usage(format!(
                "未知轨迹 {item:?}，可选 pan,zoom,node_drag,group_drag"
            ))
        })?;
        if tracks.contains(&track) {
            return Err(CliError::Usage(format!("重复轨迹 {item:?}")));
        }
        tracks.push(track);
    }
    if tracks.is_empty() {
        return Err(CliError::Usage("--bench-tracks 不能为空".to_owned()));
    }
    Ok(tracks)
}

pub fn help_text() -> &'static str {
    "EasyTopo M0 desktop\n\n\
USAGE:\n\
  desktop [--file <path>] [--bench-capture-dir <dir>] [--smoke-exit-ms <ms>]\n\
  desktop --file <path> --bench-mode cold|warm --bench-runs <n> \\\n\
    --bench-round-index <k> --bench-set <SET> --bench-output <jsonl> \\\n\
    [--bench-capture-dir <dir>] [--bench-tracks pan,zoom,node_drag,group_drag] \\\n\
    [--bench-seconds <seconds>]\n\n\
The benchmark presentation metric is a submission-side proxy:\n\
  iced_frame_observed_after_draw_and_present_call; not platform scanout"
}

#[cfg(test)]
mod tests {
    use super::{parse, BenchMode, CliError};
    use crate::replay::TrackKind;
    use std::ffi::OsString;
    use std::path::PathBuf;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_cold_benchmark_options() {
        let options = parse(args(&[
            "--file",
            "fixtures/bench/D3.topo.json",
            "--bench-mode",
            "cold",
            "--bench-runs",
            "1",
            "--bench-round-index",
            "0",
            "--bench-set",
            "D3",
            "--bench-output",
            "out.jsonl",
            "--bench-tracks",
            "pan,node_drag",
            "--bench-seconds",
            "0.25",
        ]))
        .unwrap();
        let bench = options.bench.unwrap();
        assert_eq!(bench.mode, BenchMode::Cold);
        assert_eq!(bench.runs, 1);
        assert_eq!(bench.tracks, vec![TrackKind::Pan, TrackKind::NodeDrag]);
        assert_eq!(bench.seconds, 0.25);
        assert_eq!(
            options.file,
            Some(PathBuf::from("fixtures/bench/D3.topo.json"))
        );
    }

    #[test]
    fn rejects_cold_with_multiple_runs() {
        let error = parse(args(&[
            "--file",
            "a.json",
            "--bench-mode",
            "cold",
            "--bench-runs",
            "2",
            "--bench-set",
            "D3",
            "--bench-output",
            "out.jsonl",
        ]))
        .unwrap_err();
        assert!(matches!(error, CliError::Usage(_)));
    }
}
