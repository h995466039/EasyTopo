use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;

use serde::Serialize;
use topo_core::{Diagnostic, DiagnosticCode, Diagnostics, Limits};

pub const USAGE: &str = "用法: easytopo package check <path> [--json] [--strict]";

#[derive(Debug)]
struct Options {
    path: PathBuf,
    json: bool,
    strict: bool,
}

#[derive(Serialize)]
struct Summary<'a> {
    total_count: usize,
    omitted_count: usize,
    error_count: usize,
    warning_count: usize,
    info_count: usize,
    counts_by_code: &'a BTreeMap<String, usize>,
    error_summary: Option<&'a str>,
}

#[derive(Serialize)]
struct Document<'a> {
    ok: bool,
    summary: Summary<'a>,
    diagnostics: &'a [Diagnostic],
}

fn parse_args(args: Vec<OsString>) -> Result<Options, String> {
    if args.len() < 2 || args[0].to_str() != Some("package") || args[1].to_str() != Some("check") {
        return Err("expected subcommand `package check`".to_owned());
    }
    let mut path: Option<PathBuf> = None;
    let mut json = false;
    let mut strict = false;
    for argument in &args[2..] {
        match argument.to_str() {
            Some("--json") => json = true,
            Some("--strict") => strict = true,
            Some(text) if text.starts_with('-') => {
                return Err(format!("unknown argument {:?}", text));
            }
            _ => {
                if path.is_some() {
                    return Err("expected exactly one path argument".to_owned());
                }
                path = Some(PathBuf::from(argument));
            }
        }
    }
    let Some(path) = path else {
        return Err("missing required path argument".to_owned());
    };
    Ok(Options { path, json, strict })
}

fn is_io_failure(diagnostics: &Diagnostics) -> bool {
    diagnostics.total_count == 1
        && diagnostics.error_count == 1
        && diagnostics
            .records
            .first()
            .is_some_and(|record| record.code == DiagnosticCode::Io)
}

fn render_json_document(diagnostics: &Diagnostics, ok: bool) -> Option<String> {
    let summary = Summary {
        total_count: diagnostics.total_count,
        omitted_count: diagnostics.omitted_count,
        error_count: diagnostics.error_count,
        warning_count: diagnostics.warning_count,
        info_count: diagnostics.info_count,
        counts_by_code: &diagnostics.counts_by_code,
        error_summary: diagnostics.error_summary.as_deref(),
    };
    let document = Document {
        ok,
        summary,
        diagnostics: &diagnostics.records,
    };
    let mut text = serde_json::to_string(&document).ok()?;
    text.push('\n');
    Some(text)
}

fn render_json_lines(diagnostics: &Diagnostics) -> Option<String> {
    let mut output = String::new();
    for record in &diagnostics.records {
        output.push_str(&serde_json::to_string(record).ok()?);
        output.push('\n');
    }
    Some(output)
}

fn write_stdout(text: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(text.as_bytes())?;
    stdout.flush()
}

fn execute(options: &Options) -> i32 {
    let limits = Limits::default();
    let cancel = || false;
    let (diagnostics, read_failed) = match topo_core::validate_file(&options.path, &limits, &cancel)
    {
        Ok(package) => (package.diagnostics, false),
        Err(diagnostics) => {
            let read_failed = is_io_failure(&diagnostics);
            (diagnostics, read_failed)
        }
    };
    let ok = diagnostics.error_count == 0 && (!options.strict || diagnostics.warning_count == 0);
    let exit_code = if read_failed {
        2
    } else if ok {
        0
    } else {
        1
    };
    if options.json {
        let Some(document) = render_json_document(&diagnostics, ok) else {
            return 2;
        };
        if write_stdout(&document).is_err() {
            return 2;
        }
    } else {
        let Some(lines) = render_json_lines(&diagnostics) else {
            return 2;
        };
        if !lines.is_empty() && write_stdout(&lines).is_err() {
            return 2;
        }
        let _ = writeln!(
            io::stderr(),
            "errors={} warnings={}",
            diagnostics.error_count,
            diagnostics.warning_count
        );
    }
    exit_code
}

pub fn run<I>(args: I) -> i32
where
    I: IntoIterator<Item = OsString>,
{
    let args: Vec<OsString> = args.into_iter().collect();
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            let _ = writeln!(io::stderr(), "error: {message}");
            let _ = writeln!(io::stderr(), "{USAGE}");
            return 2;
        }
    };
    execute(&options)
}
