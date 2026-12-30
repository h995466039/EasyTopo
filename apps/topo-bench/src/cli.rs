use crate::records::MAX_TRACK_SECONDS;
use crate::util::workspace_root;
use crate::{CliError, PRESENTATION_PROXY, STANDARD_TRACKS};
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;
use std::str::FromStr;
use topo_fixtures::SetKind;

pub const MAX_ROUND_TIMEOUT_SECONDS: f64 = 3_600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BenchMode {
    Cold,
    Warm,
}

impl BenchMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Warm => "warm",
        }
    }
}

impl FromStr for BenchMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cold" => Ok(Self::Cold),
            "warm" => Ok(Self::Warm),
            other => Err(format!("unsupported mode {other:?}; expected cold or warm")),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenerateArgs {
    pub seed: u64,
    pub sets: Vec<SetKind>,
    pub out_dir: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReplayArgs {
    pub sets: Vec<SetKind>,
    pub runs: usize,
    pub modes: Vec<BenchMode>,
    pub fixtures_dir: PathBuf,
    pub desktop_bin: Option<PathBuf>,
    pub out_dir: PathBuf,
    pub tracks: Vec<String>,
    pub seconds: f64,
    pub round_timeout_seconds: Option<f64>,
    pub bench_capture_dir: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpTopic {
    General,
    Generate,
    Replay,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Help(HelpTopic),
    Generate(GenerateArgs),
    Replay(ReplayArgs),
}

pub fn help_text(topic: HelpTopic) -> String {
    match topic {
        HelpTopic::General => format!(
            concat!(
                "topo-bench {version}\n",
                "EasyTopo M0 benchmark fixture and replay orchestration.\n\n",
                "USAGE:\n",
                "  topo-bench generate [OPTIONS]\n",
                "  topo-bench replay [OPTIONS]\n",
                "  topo-bench --help\n\n",
                "COMMANDS:\n",
                "  generate    Generate deterministic D3/D10/D50 fixtures and manifest\n",
                "  replay      Replay cold/warm benchmark rounds through desktop\n\n",
                "Run `topo-bench generate --help` or `topo-bench replay --help` for details.\n\n",
                "Presentation proxy recorded by the contract:\n",
                "  {proxy}"
            ),
            version = env!("CARGO_PKG_VERSION"),
            proxy = PRESENTATION_PROXY
        ),
        HelpTopic::Generate => concat!(
            "USAGE:\n",
            "  topo-bench generate [--seed <u64>] [--sets D3,D10[,D50]] [--out <dir>]\n\n",
            "Defaults:\n",
            "  --seed 42\n",
            "  --sets D3,D10\n",
            "  --out <workspace>/fixtures/bench\n\n",
            "Existing fixture files are never overwritten with different content.\n"
        )
        .to_owned(),
        HelpTopic::Replay => format!(
            concat!(
                "USAGE:\n",
                "  topo-bench replay [OPTIONS]\n\n",
                "OPTIONS:\n",
                "  --sets D3,D10[,D50]             Default: D3,D10\n",
                "  --runs <n>                      Default: 20\n",
                "  --modes cold,warm               Default: cold,warm\n",
                "  --fixtures <dir>                Default: <workspace>/fixtures/bench\n",
                "  --desktop-bin <path>            Default: <workspace>/target/release/desktop\n",
                "  --out <dir>                     Default: <workspace>/target/topo-bench\n",
                "  --tracks <csv>                  Default: {}\n",
                "  --seconds <f64>                 Default: 15; range (0, {max_seconds}]\n",
                "  --round-timeout-seconds <f64>   Default: seconds * tracks + 45; range (0, {max_timeout}]\n",
                "  --bench-capture-dir <dir>       Forwarded to desktop\n\n",
                "Replay runs are never retried or dropped. The presentation metric is a\n",
                "submission-side proxy: {proxy}"
            ),
            STANDARD_TRACKS.join(","),
            max_seconds = MAX_TRACK_SECONDS,
            max_timeout = MAX_ROUND_TIMEOUT_SECONDS,
            proxy = PRESENTATION_PROXY
        ),
    }
}

pub fn parse(arguments: Vec<OsString>) -> Result<Command, CliError> {
    let arguments = arguments
        .into_iter()
        .map(|argument| {
            argument
                .into_string()
                .map_err(|_| CliError::Usage("arguments must be valid UTF-8".to_owned()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let Some(first) = arguments.first() else {
        return Err(CliError::Usage("missing command".to_owned()));
    };
    match first.as_str() {
        "--help" | "-h" => Ok(Command::Help(HelpTopic::General)),
        "generate" => parse_generate(&arguments[1..]),
        "replay" => parse_replay(&arguments[1..]),
        other => Err(CliError::Usage(format!(
            "unknown command {other:?}; expected generate or replay"
        ))),
    }
}

fn parse_generate(arguments: &[String]) -> Result<Command, CliError> {
    if arguments
        .iter()
        .any(|argument| matches!(argument.as_str(), "--help" | "-h"))
    {
        return Ok(Command::Help(HelpTopic::Generate));
    }
    let mut seed = 42_u64;
    let mut sets = vec![SetKind::D3, SetKind::D10];
    let mut out_dir = workspace_root().join("fixtures/bench");
    let mut index = 0;
    while index < arguments.len() {
        if let Some(value) = match_option(arguments, &mut index, "--seed")? {
            seed = value
                .parse()
                .map_err(|_| CliError::Usage(format!("invalid --seed value {value:?}")))?;
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--sets")? {
            sets = parse_set_list(&value)?;
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--out")? {
            out_dir = PathBuf::from(value);
            continue;
        }
        return Err(CliError::Usage(format!(
            "unknown generate argument {:?}",
            arguments[index]
        )));
    }
    Ok(Command::Generate(GenerateArgs {
        seed,
        sets,
        out_dir,
    }))
}

fn parse_replay(arguments: &[String]) -> Result<Command, CliError> {
    if arguments
        .iter()
        .any(|argument| matches!(argument.as_str(), "--help" | "-h"))
    {
        return Ok(Command::Help(HelpTopic::Replay));
    }
    let root = workspace_root();
    let mut sets = vec![SetKind::D3, SetKind::D10];
    let mut runs = 20_usize;
    let mut modes = vec![BenchMode::Cold, BenchMode::Warm];
    let mut fixtures_dir = root.join("fixtures/bench");
    let mut desktop_bin = None;
    let mut out_dir = root.join("target/topo-bench");
    let mut tracks = STANDARD_TRACKS
        .iter()
        .map(|track| (*track).to_owned())
        .collect::<Vec<_>>();
    let mut seconds = 15.0_f64;
    let mut round_timeout_seconds = None;
    let mut bench_capture_dir = None;

    let mut index = 0;
    while index < arguments.len() {
        if let Some(value) = match_option(arguments, &mut index, "--sets")? {
            sets = parse_set_list(&value)?;
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--runs")? {
            runs = value
                .parse()
                .map_err(|_| CliError::Usage(format!("invalid --runs value {value:?}")))?;
            if runs == 0 {
                return Err(CliError::Usage("--runs must be at least 1".to_owned()));
            }
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--modes")? {
            modes = parse_mode_list(&value)?;
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--fixtures")? {
            fixtures_dir = PathBuf::from(value);
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--desktop-bin")? {
            desktop_bin = Some(PathBuf::from(value));
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--out")? {
            out_dir = PathBuf::from(value);
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--tracks")? {
            tracks = parse_track_list(&value)?;
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--seconds")? {
            seconds = parse_bounded_positive_f64("--seconds", &value, MAX_TRACK_SECONDS)?;
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--round-timeout-seconds")? {
            round_timeout_seconds = Some(parse_bounded_positive_f64(
                "--round-timeout-seconds",
                &value,
                MAX_ROUND_TIMEOUT_SECONDS,
            )?);
            continue;
        }
        if let Some(value) = match_option(arguments, &mut index, "--bench-capture-dir")? {
            bench_capture_dir = Some(PathBuf::from(value));
            continue;
        }
        return Err(CliError::Usage(format!(
            "unknown replay argument {:?}",
            arguments[index]
        )));
    }

    Ok(Command::Replay(ReplayArgs {
        sets,
        runs,
        modes,
        fixtures_dir,
        desktop_bin,
        out_dir,
        tracks,
        seconds,
        round_timeout_seconds,
        bench_capture_dir,
    }))
}

fn match_option(
    arguments: &[String],
    index: &mut usize,
    wanted: &str,
) -> Result<Option<String>, CliError> {
    let argument = &arguments[*index];
    if argument == wanted {
        let value = arguments
            .get(*index + 1)
            .ok_or_else(|| CliError::Usage(format!("{wanted} requires a value")))?;
        *index += 2;
        return Ok(Some(value.clone()));
    }
    if let Some(value) = argument.strip_prefix(&format!("{wanted}=")) {
        if value.is_empty() {
            return Err(CliError::Usage(format!("{wanted} requires a value")));
        }
        *index += 1;
        return Ok(Some(value.to_owned()));
    }
    Ok(None)
}

fn parse_set_list(value: &str) -> Result<Vec<SetKind>, CliError> {
    let values = parse_nonempty_csv(value, "--sets")?;
    let mut seen = HashSet::new();
    let mut sets = Vec::with_capacity(values.len());
    for item in values {
        let set = SetKind::from_str(&item).map_err(CliError::Usage)?;
        if !seen.insert(set) {
            return Err(CliError::Usage(format!("duplicate set {item:?}")));
        }
        sets.push(set);
    }
    Ok(sets)
}

fn parse_mode_list(value: &str) -> Result<Vec<BenchMode>, CliError> {
    let values = parse_nonempty_csv(value, "--modes")?;
    let mut seen = HashSet::new();
    let mut modes = Vec::with_capacity(values.len());
    for item in values {
        let mode = BenchMode::from_str(&item).map_err(CliError::Usage)?;
        if !seen.insert(mode) {
            return Err(CliError::Usage(format!("duplicate mode {item:?}")));
        }
        modes.push(mode);
    }
    Ok(modes)
}

fn parse_track_list(value: &str) -> Result<Vec<String>, CliError> {
    let values = parse_nonempty_csv(value, "--tracks")?;
    let mut seen = HashSet::new();
    for item in &values {
        if !STANDARD_TRACKS.contains(&item.as_str()) {
            return Err(CliError::Usage(format!(
                "unsupported track {item:?}; expected one of {}",
                STANDARD_TRACKS.join(",")
            )));
        }
        if !seen.insert(item) {
            return Err(CliError::Usage(format!("duplicate track {item:?}")));
        }
    }
    Ok(values)
}

fn parse_nonempty_csv(value: &str, option: &str) -> Result<Vec<String>, CliError> {
    let items = value
        .split(',')
        .map(str::trim)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if items.is_empty() || items.iter().any(String::is_empty) {
        return Err(CliError::Usage(format!(
            "{option} must be a non-empty comma-separated list"
        )));
    }
    Ok(items)
}

fn parse_bounded_positive_f64(option: &str, value: &str, maximum: f64) -> Result<f64, CliError> {
    let parsed = value
        .parse::<f64>()
        .map_err(|_| CliError::Usage(format!("invalid {option} value {value:?}")))?;
    if !parsed.is_finite() || parsed <= 0.0 || parsed > maximum {
        return Err(CliError::Usage(format!(
            "{option} must be a finite number in (0, {maximum}]"
        )));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::{parse, BenchMode, Command, MAX_ROUND_TIMEOUT_SECONDS};
    use crate::records::MAX_TRACK_SECONDS;
    use std::ffi::OsString;
    use topo_fixtures::SetKind;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_replay_options_and_defaults() {
        let Command::Replay(args) = parse(args(&[
            "replay",
            "--sets",
            "D3",
            "--runs=2",
            "--modes",
            "warm",
            "--tracks",
            "pan,node_drag",
            "--seconds",
            "0.5",
        ]))
        .unwrap() else {
            panic!("expected replay command");
        };
        assert_eq!(args.sets, vec![SetKind::D3]);
        assert_eq!(args.runs, 2);
        assert_eq!(args.modes, vec![BenchMode::Warm]);
        assert_eq!(args.tracks, vec!["pan", "node_drag"]);
        assert_eq!(args.seconds, 0.5);
    }

    #[test]
    fn rejects_duplicate_tracks() {
        let error = parse(args(&["replay", "--tracks", "pan,pan"])).unwrap_err();
        assert!(error.to_string().contains("duplicate track"));
    }

    #[test]
    fn parses_replay_numeric_upper_boundaries() {
        let Command::Replay(args) = parse(args(&[
            "replay",
            "--seconds",
            "600",
            "--round-timeout-seconds",
            "3600",
        ]))
        .unwrap() else {
            panic!("expected replay command");
        };
        assert_eq!(args.seconds, MAX_TRACK_SECONDS);
        assert_eq!(args.round_timeout_seconds, Some(MAX_ROUND_TIMEOUT_SECONDS));
    }

    #[test]
    fn rejects_out_of_range_and_nonfinite_replay_times() {
        let invalid_cases = [
            vec!["replay", "--seconds", "0"],
            vec!["replay", "--seconds", "-1"],
            vec!["replay", "--seconds", "NaN"],
            vec!["replay", "--seconds", "inf"],
            vec!["replay", "--seconds", "1e300"],
            vec!["replay", "--seconds", "600.001"],
            vec![
                "replay",
                "--seconds",
                "1e300",
                "--round-timeout-seconds",
                "2",
            ],
            vec!["replay", "--round-timeout-seconds", "0"],
            vec!["replay", "--round-timeout-seconds", "3600.001"],
            vec!["replay", "--round-timeout-seconds", "1e300"],
        ];
        for values in invalid_cases {
            let result = parse(args(&values));
            assert!(
                result.is_err(),
                "arguments {values:?} should have been rejected"
            );
        }
    }
}
