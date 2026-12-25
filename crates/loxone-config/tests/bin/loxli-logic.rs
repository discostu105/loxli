//! `loxli logic` as a program of its own, for this crate's tests only:
//! they run the command line as a user does, and cannot reach the loxli
//! binary. It is not part of the published crate.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    loxone_config::cli::main(&args)
}
