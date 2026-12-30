#![recursion_limit = "256"]

mod cli;
mod generate;
mod records;
mod replay;
mod report;
mod sampling;
mod stats;
mod util;

use std::ffi::OsString;
use std::fmt;

pub use records::{PRESENTATION_PROXY, STANDARD_TRACKS, STARTUP_PHASES};
pub use stats::{percentile_nearest_rank, summarize, SummaryStats};

/// Application exit code and whether the process should stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
    Success,
    ReplayHadFailures,
}

impl ExitCode {
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        match self {
            Self::Success => 0,
            Self::ReplayHadFailures => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    Usage(String),
    Runtime(String),
}

impl CliError {
    #[must_use]
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_) => 2,
            Self::Runtime(_) => 1,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) | Self::Runtime(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CliError {}

/// Runs the CLI with arguments excluding argv[0].
pub fn run(arguments: impl IntoIterator<Item = OsString>) -> Result<ExitCode, CliError> {
    let arguments = arguments.into_iter().collect::<Vec<_>>();
    match cli::parse(arguments)? {
        cli::Command::Help(topic) => {
            println!("{}", cli::help_text(topic));
            Ok(ExitCode::Success)
        }
        cli::Command::Generate(args) => {
            generate::run_generate(args)?;
            Ok(ExitCode::Success)
        }
        cli::Command::Replay(args) => replay::run_replay(args),
    }
}
