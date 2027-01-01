mod check;

fn main() {
    let code = check::run(std::env::args_os().skip(1));
    std::process::exit(code);
}
