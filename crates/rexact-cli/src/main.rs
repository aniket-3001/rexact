//! `rexact` command-line entry point.
//!
//! Exit codes (docs/06): 0 proven/safe, 1 negative verdict, 2 unknown,
//! 3 usage or pattern syntax, 4 unsupported construct, 5 evidence failure,
//! 6 environment, 70 internal error.

mod app;
mod cli;
mod more;
mod review;
mod selftest;

use clap::Parser;

fn main() {
    // Parse before spawning so --help/--version/usage errors behave normally.
    let parsed = cli::Cli::parse();
    // The analysis recurses over term depth; give it a large stack (Windows
    // main threads have only 1 MiB). A panic is a defect: report exit 70.
    let handle = std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || app::run(parsed));
    let code = match handle {
        Ok(h) => match h.join() {
            Ok(code) => code,
            Err(_) => {
                eprintln!(
                    "error: RX-X001: internal error (a defect). Please report it with the command you ran and a minimal pattern."
                );
                70
            }
        },
        Err(e) => {
            eprintln!("error: RX-X001: could not start the worker thread: {e}");
            70
        }
    };
    std::process::exit(i32::from(code));
}
