use std::process;

fn main() {
    match topo_bench::run(std::env::args_os().skip(1)) {
        Ok(code) => process::exit(code.as_i32()),
        Err(error) => {
            eprintln!("error: {error}");
            if matches!(error, topo_bench::CliError::Usage(_)) {
                eprintln!();
                eprintln!("Run `topo-bench --help` for usage.");
            }
            process::exit(error.exit_code());
        }
    }
}
