use std::{process::ExitCode};

use eira::cli::{args::Args, execute};


fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);

    match Args::parse(&mut args).and_then(execute) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err_msg) => {
            eprintln!("{err_msg}",);
            ExitCode::FAILURE
        }
    }
}
