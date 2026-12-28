use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(owrep::run(std::env::args_os()))
}
