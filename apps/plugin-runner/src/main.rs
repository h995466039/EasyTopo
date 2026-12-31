use std::path::Path;

const USAGE: &str = "\
plugin-runner - isolated EasyTopo parsing-plugin executor

USAGE:
    plugin-runner --help
    plugin-runner --job-dir <DIR>

OPTIONS:
    --help             Show this help text and exit
    --job-dir <DIR>    Execute one verified private job directory
";

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let mut arguments = std::env::args_os().skip(1);
    let Some(first) = arguments.next() else {
        eprintln!("{USAGE}");
        return 2;
    };
    if first == "--help" || first == "-h" {
        if arguments.next().is_some() {
            eprintln!("{USAGE}");
            return 2;
        }
        print!("{USAGE}");
        return 0;
    }
    if first != "--job-dir" {
        eprintln!("{USAGE}");
        return 2;
    }
    let Some(job_dir) = arguments.next() else {
        eprintln!("missing value for --job-dir");
        return 2;
    };
    if arguments.next().is_some() {
        eprintln!("unexpected argument after --job-dir");
        return 2;
    }
    match topo_plugin::execute_job_directory(Path::new(&job_dir)) {
        Ok(result) if result.is_success() => 0,
        Ok(result) => {
            if let Some(error) = result.error() {
                eprintln!("{error}");
            }
            1
        }
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}
