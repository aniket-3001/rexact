//! Reference-engine runner for `--verify` and `--cross-check` (NFR-S03).
//!
//! Contract: engines run only as child processes, never in this process.
//! Arguments are passed as data on standard input (never interpolated into a
//! command line or a shell), the environment is cleared except for what the
//! interpreter needs to start, and every run has a hard timeout after which
//! the child is killed. A per-process memory ceiling is not enforced: portable
//! std offers none, so only the timeout bounds a run (documented limitation).
//!
//! This crate depends on no other project crate.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// An engine this crate knows how to drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// ECMAScript `RegExp` via Node.js.
    Node,
    /// Python `re`.
    Python,
}

impl Engine {
    /// Short name.
    pub const fn name(self) -> &'static str {
        match self {
            Engine::Node => "node",
            Engine::Python => "python",
        }
    }
    fn program(self) -> &'static str {
        match self {
            Engine::Node => "node",
            Engine::Python => "python",
        }
    }
}

/// Result of one timed match.
#[derive(Debug, Clone, PartialEq)]
pub enum Timing {
    /// Finished: engine-measured seconds and whether the pattern matched.
    Done {
        /// Seconds spent inside the engine's match call.
        seconds: f64,
        /// Whether it matched.
        matched: bool,
    },
    /// Killed after the timeout.
    TimedOut,
}

fn base_command(e: Engine) -> Command {
    let mut c = Command::new(e.program());
    c.env_clear();
    // The interpreters will not start on Windows without these.
    for k in [
        "PATH",
        "SystemRoot",
        "SYSTEMROOT",
        "TEMP",
        "TMP",
        "HOME",
        "USERPROFILE",
        "LANG",
    ] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c
}

/// Version string of an installed engine, or `None` when it cannot be run.
pub fn version(e: Engine) -> Option<String> {
    let mut c = base_command(e);
    c.arg("--version");
    let out = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(if out.stdout.is_empty() {
        &out.stderr
    } else {
        &out.stdout
    })
    .trim()
    .to_string();
    Some(text)
}

/// Installed engines with versions.
pub fn detect() -> Vec<(Engine, String)> {
    [Engine::Node, Engine::Python]
        .into_iter()
        .filter_map(|e| version(e).map(|v| (e, v)))
        .collect()
}

const PY: &str = r#"
import sys, json, re, time
d = json.loads(sys.stdin.read())
f = 0
for c in d["flags"]:
    f |= {"i": re.I, "m": re.M, "s": re.S, "x": re.X, "a": re.A}.get(c, 0)
rx = re.compile(d["p"], f)
s = "".join(chr(c) for c in d["s"])
t = time.perf_counter()
m = rx.search(s) if d["search"] else rx.fullmatch(s)
print(json.dumps({"t": time.perf_counter() - t, "m": m is not None}))
"#;

const JS: &str = r#"
const d = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const re = new RegExp(d.p, d.flags);
const s = String.fromCharCode(...d.s);
const t = process.hrtime.bigint();
const m = d.search ? re.test(s) : new RegExp('^(?:' + d.p + ')$', d.flags).test(s);
console.log(JSON.stringify({t: Number(process.hrtime.bigint() - t) / 1e9, m}));
"#;

fn json_escape(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Time one match of `pattern` against the symbols `input` (UTF-16 units for
/// Node, code points for Python), killing the child after `timeout`.
pub fn time_match(
    e: Engine,
    pattern: &str,
    flags: &str,
    input: &[u32],
    search: bool,
    timeout: Duration,
) -> Result<Timing, String> {
    let payload = format!(
        "{{\"p\":{},\"flags\":{},\"s\":[{}],\"search\":{}}}",
        json_escape(pattern),
        json_escape(flags),
        input
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(","),
        search
    );
    let mut c = base_command(e);
    match e {
        Engine::Python => c.args(["-I", "-c", PY]),
        Engine::Node => c.args(["-e", JS]),
    };
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|x| format!("cannot start {}: {x}", e.name()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(payload.as_bytes())
            .map_err(|x| x.to_string())?;
    }
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait().map_err(|x| x.to_string())? {
            Some(status) => {
                let (mut out, mut err) = (String::new(), String::new());
                if let Some(mut o) = child.stdout.take() {
                    let _ = o.read_to_string(&mut out);
                }
                if let Some(mut x) = child.stderr.take() {
                    let _ = x.read_to_string(&mut err);
                }
                if !status.success() {
                    return Err(format!(
                        "{} failed: {}",
                        e.name(),
                        err.lines().last().unwrap_or("")
                    ));
                }
                let t = out
                    .split("\"t\":")
                    .nth(1)
                    .and_then(|r| r.split([',', '}']).next())
                    .and_then(|x| x.trim().parse::<f64>().ok());
                let m = out.contains("\"m\": true") || out.contains("\"m\":true");
                return match t {
                    Some(seconds) => Ok(Timing::Done {
                        seconds,
                        matched: m,
                    }),
                    None => Err(format!("unexpected output from {}: {out}", e.name())),
                };
            }
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(Timing::TimedOut);
            }
            None => std::thread::sleep(Duration::from_millis(4)),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn s(t: &str) -> Vec<u32> {
        t.encode_utf16().map(u32::from).collect()
    }

    #[test]
    fn engines_run_and_report_matches() {
        for (e, v) in detect() {
            assert!(!v.is_empty());
            let t = time_match(e, "a+b", "", &s("aaab"), true, Duration::from_secs(20)).unwrap();
            assert!(
                matches!(t, Timing::Done { matched: true, .. }),
                "{e:?}: {t:?}"
            );
            let t = time_match(e, "a+b", "", &s("aaa"), true, Duration::from_secs(20)).unwrap();
            assert!(matches!(t, Timing::Done { matched: false, .. }));
        }
    }

    #[test]
    fn hostile_input_cannot_run_past_the_timeout() {
        // Catastrophic backtracking: must be killed, and promptly.
        let input: Vec<u32> = std::iter::repeat('a' as u32)
            .take(60)
            .chain(std::iter::once('!' as u32))
            .collect();
        for (e, _) in detect() {
            let start = Instant::now();
            let t = time_match(e, "(a+)+$", "", &input, true, Duration::from_millis(600)).unwrap();
            assert_eq!(t, Timing::TimedOut, "{e:?}");
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "kill took {:?}",
                start.elapsed()
            );
        }
    }

    #[test]
    fn pattern_text_is_data_never_a_command() {
        // Quotes, backslashes and shell metacharacters survive untouched.
        for (e, _) in detect() {
            let t = time_match(
                e,
                "\"; echo pwned; \\\\",
                "",
                &s("x"),
                true,
                Duration::from_secs(20),
            );
            assert!(
                t.is_ok() || t.unwrap_err().contains("failed"),
                "must be a clean engine error, not execution"
            );
        }
    }
}
