//! `batch` (FR-C13) and `repl` (FR-F06): many commands in one process.

use crate::app::{run_capture, Captured};
use crate::cli::{Cli, Command};
use clap::Parser;
use rustyline::completion::{Completer, Pair};
use rustyline::error::ReadlineError;
use rustyline::highlight::Highlighter;
use rustyline::hint::Hinter;
use rustyline::history::DefaultHistory;
use rustyline::validate::Validator;
use rustyline::{Context, Editor, Helper};
use serde_json::{json, Value};

/// Split a line like a POSIX shell would for quotes and backslashes (no expansion).
pub fn split_line(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut have = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                have = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(x) => cur.push(x),
                        None => return Err("unterminated single quote".into()),
                    }
                }
            }
            '"' => {
                have = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') if matches!(chars.peek(), Some('"') | Some('\\')) => {
                            cur.push(chars.next().unwrap_or('\\'))
                        }
                        Some(x) => cur.push(x),
                        None => return Err("unterminated double quote".into()),
                    }
                }
            }
            c if c.is_whitespace() => {
                if have {
                    out.push(std::mem::take(&mut cur));
                    have = false;
                }
            }
            c => {
                have = true;
                cur.push(c);
            }
        }
    }
    if have {
        out.push(cur);
    }
    Ok(out)
}

fn parse(line: &str) -> Result<Cli, String> {
    let mut args = split_line(line)?;
    if args.first().map(String::as_str) == Some("rexact") {
        args.remove(0);
    }
    args.insert(0, "rexact".into());
    Cli::try_parse_from(args).map_err(|e| e.to_string())
}

fn is_nested(c: &Command) -> bool {
    matches!(
        c,
        Command::Batch { .. } | Command::Repl | Command::Completions { .. }
    )
}

/// `rexact batch FILE`: one command per line, one JSON result per line.
pub fn run_batch(file: &str) -> u8 {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(_) => {
            eprintln!("error: RX-I001: File not found or unreadable: {file}");
            return 6;
        }
    };
    let mut worst = 0u8;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (code, v) = match parse(line) {
            Err(e) => (
                3,
                json!({"schema": crate::app::SCHEMA, "verdict": "error",
                    "error": {"code": "RX-C003", "message": "Usage error", "detail": e.lines().next().unwrap_or(""), "exit": 3}}),
            ),
            Ok(cli) if is_nested(&cli.command) => (
                3,
                json!({"schema": crate::app::SCHEMA, "verdict": "error",
                    "error": {"code": "RX-C003", "message": "batch, repl and completions cannot be nested", "exit": 3}}),
            ),
            Ok(cli) => match run_capture(&cli) {
                Captured::Ok { exit, json, .. } => (exit, json),
                Captured::Err { exit, json, .. } => (exit, json),
            },
        };
        let mut v = v;
        if let Some(o) = v.as_object_mut() {
            o.insert("line".into(), json!(i + 1));
            o.insert("exit".into(), json!(code));
        }
        println!("{}", serde_json::to_string(&v).unwrap_or_default());
        worst = worst.max(code);
    }
    worst
}

const COMMANDS: &[&str] = &[
    "equiv",
    "compare",
    "subset",
    "disjoint",
    "empty",
    "universal",
    "witness",
    "check-cert",
    "dialects",
    "explain",
    "trace",
    "automaton",
    "diff",
    "simplify",
    "lint",
    "redos",
    "review",
    "scan",
    "info",
    "selftest",
    "history",
    "help",
    "quit",
    "exit",
];

struct Comp;
impl Completer for Comp {
    type Candidate = Pair;
    fn complete(
        &self,
        line: &str,
        pos: usize,
        _: &Context<'_>,
    ) -> rustyline::Result<(usize, Vec<Pair>)> {
        let head = &line[..pos];
        if head.contains(char::is_whitespace) {
            let start = head.rfind(char::is_whitespace).map_or(0, |i| i + 1);
            let word = &head[start..];
            if word.starts_with('-') {
                let flags = [
                    "--dialect",
                    "--flags",
                    "--mode",
                    "--alphabet",
                    "--format",
                    "--literal",
                    "--cross-check",
                    "--verify",
                    "--seed",
                    "--stats",
                ];
                let v = flags
                    .iter()
                    .filter(|f| f.starts_with(word))
                    .map(|f| Pair {
                        display: (*f).into(),
                        replacement: (*f).into(),
                    })
                    .collect();
                return Ok((start, v));
            }
            return Ok((start, vec![]));
        }
        let v = COMMANDS
            .iter()
            .filter(|c| c.starts_with(head))
            .map(|c| Pair {
                display: (*c).into(),
                replacement: (*c).into(),
            })
            .collect();
        Ok((0, v))
    }
}
impl Hinter for Comp {
    type Hint = String;
}
impl Highlighter for Comp {}
impl Validator for Comp {}
impl Helper for Comp {}

/// `rexact repl`: the same commands, with history and completion.
pub fn run_repl() -> u8 {
    let mut ed: Editor<Comp, DefaultHistory> = match Editor::new() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("error: RX-X001: cannot start the line editor: {e}");
            return 70;
        }
    };
    ed.set_helper(Some(Comp));
    let hist_path = std::env::var_os("REXACT_HISTORY").map(std::path::PathBuf::from);
    if let Some(p) = &hist_path {
        let _ = ed.load_history(p);
    }
    println!("rexact interactive mode. Type a command (for example: equiv '(a|b)*' '(a*b*)*'), `help`, or `quit`.");
    let mut history: Vec<String> = Vec::new();
    loop {
        let line = match ed.readline("rexact> ") {
            Ok(l) => l,
            Err(ReadlineError::Interrupted) => continue,
            Err(ReadlineError::Eof) => break,
            Err(e) => {
                eprintln!("error: {e}");
                break;
            }
        };
        let mut line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        // `!n` recalls entry n of `history`.
        if let Some(n) = line.strip_prefix('!').and_then(|n| n.parse::<usize>().ok()) {
            match history.get(n.wrapping_sub(1)) {
                Some(h) => {
                    println!("{h}");
                    line = h.clone();
                }
                None => {
                    println!("no history entry {n}");
                    continue;
                }
            }
        }
        let _ = ed.add_history_entry(line.as_str());
        history.push(line.clone());
        match line.as_str() {
            "quit" | "exit" => break,
            "history" => {
                for (i, h) in history.iter().enumerate() {
                    println!("{:>4}  {h}", i + 1);
                }
                continue;
            }
            "help" => {
                println!("commands: {}\noptions go after the command, e.g. equiv 'a' 'b' -d rust --cross-check", COMMANDS[..COMMANDS.len() - 4].join(", "));
                continue;
            }
            _ => {}
        }
        match parse(&line) {
            Err(e) => println!("{e}"),
            Ok(cli) if is_nested(&cli.command) => println!("that command is not available here"),
            Ok(cli) => match run_capture(&cli) {
                Captured::Ok { text, .. } => print!("{text}"),
                Captured::Err { text, .. } => println!("{text}"),
            },
        }
    }
    if let Some(p) = &hist_path {
        let _ = ed.save_history(p);
    }
    0
}

/// For tests: the JSON of one line.
#[allow(dead_code)]
pub fn json_of(line: &str) -> Value {
    match parse(line) {
        Ok(cli) => match run_capture(&cli) {
            Captured::Ok { json, .. } | Captured::Err { json, .. } => json,
        },
        Err(e) => json!({"error": e}),
    }
}
