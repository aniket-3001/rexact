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
    if let cli::Command::Completions { shell } = &parsed.command {
        std::process::exit(completions(shell));
    }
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

/// Write a completion script or the man page to standard output.
fn completions(shell: &str) -> i32 {
    use clap::CommandFactory;
    use clap_complete::Shell;
    let mut cmd = cli::Cli::command();
    if shell == "man" {
        let mut buf = Vec::new();
        if clap_mangen::Man::new(cmd).render(&mut buf).is_err() {
            return 70;
        }
        let _ = std::io::Write::write_all(&mut std::io::stdout(), &buf);
        return 0;
    }
    match shell.parse::<Shell>() {
        Ok(sh) => {
            clap_complete::generate(sh, &mut cmd, "rexact", &mut std::io::stdout());
            0
        }
        Err(_) => {
            eprintln!("error: RX-C003: unknown shell '{shell}'; valid: bash, zsh, fish, powershell, elvish, man");
            3
        }
    }
}
