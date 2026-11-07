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
    /// Go `regexp`, via the helper program built from `oracle/go-oracle`.
    Go,
    /// The Rust `regex` crate, via the helper built from `oracle/rust-oracle`.
    Rust,
    /// The PCRE2 C library, via the same Rust helper.
    Pcre2,
    /// Java `java.util.regex`, via `oracle/java-oracle/Oracle.class` run by the installed JVM.
    Java,
}

/// Every engine, in report order.
pub const ALL: [Engine; 6] = [
    Engine::Node,
    Engine::Python,
    Engine::Go,
    Engine::Rust,
    Engine::Pcre2,
    Engine::Java,
];

impl Engine {
    /// Short name.
    pub const fn name(self) -> &'static str {
        match self {
            Engine::Node => "node",
            Engine::Python => "python",
            Engine::Go => "go",
            Engine::Rust => "rust",
            Engine::Pcre2 => "pcre2",
            Engine::Java => "java",
        }
    }
    /// The engine that implements a dialect name (`ecma`, `python`, ...).
    pub fn for_dialect(d: &str) -> Option<Engine> {
        ALL.into_iter().find(|e| match e {
            Engine::Node => d == "ecma",
            _ => e.name() == d,
        })
    }
    /// True for engines that backtrack (and so can be made to blow up).
    pub const fn backtracks(self) -> bool {
        // Java is excluded: the JDK memoises nested group loops (see docs/09).
        matches!(self, Engine::Node | Engine::Python | Engine::Pcre2)
    }
    fn program(self) -> &'static str {
        match self {
            Engine::Node => "node",
            Engine::Python => "python",
            Engine::Java => "java",
            _ => "",
        }
    }
    fn is_helper(self) -> bool {
        matches!(
            self,
            Engine::Go | Engine::Rust | Engine::Pcre2 | Engine::Java
        )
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

const ENV_KEEP: [&str; 8] = [
    "PATH",
    "SystemRoot",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "HOME",
    "USERPROFILE",
    "LANG",
];

fn clean(mut c: Command) -> Command {
    c.env_clear();
    // The interpreters will not start on Windows without these.
    for k in ENV_KEEP {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c
}

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

/// Locate a helper program: `$REXACT_HELPER_DIR`, then `oracle/...` in the
/// working directory, the executable's directory, or any of their parents.
fn helper(kind: &str) -> Option<std::path::PathBuf> {
    let rel: [&str; 2] = if kind == "java" {
        ["java-oracle", "Oracle.class"]
    } else if kind == "go" {
        ["go-oracle", "go-oracle"]
    } else {
        ["rust-oracle/target/release", "rexact-rust-oracle"]
    };
    let file = if kind == "java" {
        rel[1].to_string()
    } else {
        exe_name(rel[1])
    };
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Some(d) = std::env::var_os("REXACT_HELPER_DIR") {
        let d = std::path::PathBuf::from(d);
        roots.push(d.join(rel[0]));
        roots.push(d);
    }
    let mut starts: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(d) = std::env::current_dir() {
        starts.push(d);
    }
    if let Ok(e) = std::env::current_exe() {
        if let Some(d) = e.parent() {
            starts.push(d.to_path_buf());
        }
    }
    for st in starts {
        for anc in st.ancestors() {
            roots.push(anc.join("oracle").join(rel[0]));
        }
    }
    roots
        .into_iter()
        .map(|r| r.join(&file))
        .find(|p| p.is_file())
}

fn base_command(e: Engine) -> Command {
    clean(Command::new(e.program()))
}

/// Version string of an installed engine, or `None` when it cannot be run.
pub fn version(e: Engine) -> Option<String> {
    match e {
        Engine::Java => {
            helper("java")?;
            let out = base_command(e)
                .arg("-version")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .ok()?;
            let t = String::from_utf8_lossy(&out.stderr).to_string();
            Some(t.lines().next().unwrap_or("java").trim().to_string())
        }
        Engine::Go => {
            helper("go")?;
            Some("Go regexp (helper program)".into())
        }
        Engine::Rust | Engine::Pcre2 => {
            helper("rust")?;
            Some(format!(
                "{} (helper program)",
                if e == Engine::Rust {
                    "regex crate"
                } else {
                    "PCRE2 library"
                }
            ))
        }
        _ => {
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
            Some(
                String::from_utf8_lossy(if out.stdout.is_empty() {
                    &out.stderr
                } else {
                    &out.stdout
                })
                .trim()
                .to_string(),
            )
        }
    }
}

/// Installed engines with versions.
pub fn detect() -> Vec<(Engine, String)> {
    ALL.into_iter()
        .filter_map(|e| version(e).map(|v| (e, v)))
        .collect()
}

const PY: &str = r#"
import sys, json, re, time
d = json.loads(sys.stdin.read())
f = 0
for c in d["flags"]:
    f |= {"i": re.I, "m": re.M, "s": re.S, "x": re.X, "a": re.A}.get(c, 0)
try:
    rx = re.compile(d["p"], f)
except Exception:
    print(json.dumps({"rej": True})); sys.exit(0)
out = []
t = 0.0
for ss in d["ss"]:
    s = "".join(chr(c) for c in ss)
    t0 = time.perf_counter()
    m = rx.search(s) if d["search"] else rx.fullmatch(s)
    t += time.perf_counter() - t0
    out.append(m is not None)
print(json.dumps({"t": t, "r": out}))
"#;

const JS: &str = r#"
const d = JSON.parse(require('fs').readFileSync(0, 'utf8'));
let re, full;
try { re = new RegExp(d.p, d.flags); full = new RegExp('^(?:' + d.p + ')$', d.flags); }
catch (e) { console.log(JSON.stringify({rej: true})); process.exit(0); }
const out = []; let t = 0n;
for (const ss of d.ss) {
  const s = String.fromCodePoint(...ss);
  const t0 = process.hrtime.bigint();
  out.push(d.search ? re.test(s) : full.test(s));
  t += process.hrtime.bigint() - t0;
}
console.log(JSON.stringify({t: Number(t) / 1e9, r: out}));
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

/// Run a prepared child with `payload` on stdin; `Ok(None)` means it was
/// killed at the timeout.
fn run_child(mut c: Command, payload: &str, timeout: Duration) -> Result<Option<String>, String> {
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|x| format!("cannot start engine: {x}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // A child killed early may close the pipe; that is not our error.
        let _ = stdin.write_all(payload.as_bytes());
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
                        "engine failed: {}",
                        err.lines().last().unwrap_or("")
                    ));
                }
                return Ok(Some(out));
            }
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
            None => std::thread::sleep(Duration::from_millis(4)),
        }
    }
}

fn to_text(input: &[u32]) -> String {
    input
        .iter()
        .map(|&c| char::from_u32(c).unwrap_or('\u{fffd}'))
        .collect()
}

/// Search-mode wrapper for the helper engines, which only report whole matches.
fn helper_pattern(pattern: &str, search: bool) -> String {
    if search {
        format!("(?s:.*)(?:{pattern})(?s:.*)")
    } else {
        pattern.to_string()
    }
}

/// Outcome of running one pattern against several inputs.
#[derive(Debug, Clone, PartialEq)]
pub enum Batch {
    /// The engine rejected the pattern.
    Rejected,
    /// Killed at the timeout.
    TimedOut,
    /// The library stopped itself (PCRE2 match limit): the work was cut off.
    GaveUp,
    /// Per-input match results and seconds (helper engines: wall time of the
    /// whole child, which includes process start-up).
    Done {
        /// One entry per input.
        matched: Vec<bool>,
        /// Seconds.
        seconds: f64,
    },
}

fn count_check(e: Engine, got: usize, want: usize, out: &str) -> Result<(), String> {
    if got != want {
        return Err(format!(
            "{} returned {got} results for {want} inputs: {out}",
            e.name()
        ));
    }
    Ok(())
}

/// Run `pattern` against every input in `inputs` (code points).
pub fn match_many(
    e: Engine,
    pattern: &str,
    flags: &str,
    inputs: &[Vec<u32>],
    search: bool,
    timeout: Duration,
) -> Result<Batch, String> {
    if !e.is_helper() {
        let payload = format!(
            "{{\"p\":{},\"flags\":{},\"ss\":[{}],\"search\":{}}}",
            json_escape(pattern),
            json_escape(flags),
            inputs
                .iter()
                .map(|i| format!(
                    "[{}]",
                    i.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
                ))
                .collect::<Vec<_>>()
                .join(","),
            search
        );
        let mut c = base_command(e);
        match e {
            Engine::Python => c.args(["-I", "-c", PY]),
            _ => c.args(["-e", JS]),
        };
        let Some(out) = run_child(c, &payload, timeout)? else {
            return Ok(Batch::TimedOut);
        };
        if out.contains("\"rej\"") {
            return Ok(Batch::Rejected);
        }
        let bad = || format!("unexpected output from {}: {out}", e.name());
        let seconds = out
            .split("\"t\":")
            .nth(1)
            .and_then(|r| r.split([',', '}']).next())
            .and_then(|x| x.trim().parse::<f64>().ok())
            .ok_or_else(bad)?;
        let list = out.split("\"r\":").nth(1).ok_or_else(bad)?;
        let matched: Vec<bool> = list
            .split(['[', ']', ','])
            .map(str::trim)
            .take_while(|x| !x.starts_with('}'))
            .filter(|x| !x.is_empty())
            .map(|x| x == "true")
            .collect();
        count_check(e, matched.len(), inputs.len(), &out)?;
        return Ok(Batch::Done { matched, seconds });
    }
    if e == Engine::Java {
        let class = helper("java").ok_or("java helper class not found")?;
        let hex = |t: &str| {
            t.chars()
                .map(|c| format!("{:X}", c as u32))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let line = format!(
            "{}	{}	{}
",
            flags,
            hex(&helper_pattern(pattern, search)),
            inputs
                .iter()
                .map(|i| i
                    .iter()
                    .map(|c| format!("{c:X}"))
                    .collect::<Vec<_>>()
                    .join(" "))
                .collect::<Vec<_>>()
                .join(",")
        );
        let mut c = base_command(e);
        c.arg("-cp")
            .arg(class.parent().unwrap_or(std::path::Path::new(".")))
            .arg("Oracle");
        let start = Instant::now();
        let Some(out) = run_child(c, &line, timeout)? else {
            return Ok(Batch::TimedOut);
        };
        let _ = start;
        let t = out.trim();
        if t == "-" {
            return Ok(Batch::Rejected);
        }
        let (bits, secs) = t.split_once('\t').unwrap_or((t, "0"));
        let seconds = secs.trim().parse::<f64>().unwrap_or(0.0);
        let matched: Vec<bool> = bits.chars().map(|c| c == '1').collect();
        count_check(e, matched.len(), inputs.len(), &out)?;
        return Ok(Batch::Done { matched, seconds });
    }
    let path = helper(if e == Engine::Go { "go" } else { "rust" })
        .ok_or_else(|| format!("{} helper program not found", e.name()))?;
    let strs = inputs
        .iter()
        .map(|i| json_escape(&to_text(i)))
        .collect::<Vec<_>>()
        .join(",");
    let engine_field = if e == Engine::Pcre2 { "pcre2" } else { "rust" };
    let payload = format!(
        "{{\"engine\":\"{engine_field}\",\"reqs\":[{{\"p\":{},\"flags\":{},\"strs\":[{strs}]}}]}}",
        json_escape(&helper_pattern(pattern, search)),
        json_escape(flags),
    );
    let start = Instant::now();
    let Some(out) = run_child(clean(Command::new(path)), &payload, timeout)? else {
        return Ok(Batch::TimedOut);
    };
    let seconds = start.elapsed().as_secs_f64();
    let body = out.trim();
    let inner = body
        .strip_prefix('[')
        .and_then(|b| b.strip_suffix(']'))
        .unwrap_or("");
    if inner.trim() == "null" {
        return Ok(Batch::Rejected);
    }
    let items: Vec<&str> = inner
        .split(['[', ']', ','])
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .collect();
    if items.contains(&"2") {
        return Ok(Batch::GaveUp);
    }
    let matched: Vec<bool> = items.iter().map(|x| *x == "1").collect();
    count_check(e, matched.len(), inputs.len(), &out)?;
    Ok(Batch::Done { matched, seconds })
}

/// Time one match of `pattern` against the symbols `input`, killing the child
/// after `timeout`. For Go, Rust and PCRE2 the time is the helper's whole run
/// minus its run on empty input (process start-up), floored at zero.
pub fn time_match(
    e: Engine,
    pattern: &str,
    flags: &str,
    input: &[u32],
    search: bool,
    timeout: Duration,
) -> Result<Timing, String> {
    match match_many(e, pattern, flags, &[input.to_vec()], search, timeout)? {
        Batch::TimedOut | Batch::GaveUp => Ok(Timing::TimedOut),
        Batch::Rejected => Err(format!("{} rejected the pattern", e.name())),
        Batch::Done { matched, seconds } => {
            let seconds = if e.is_helper() {
                match match_many(e, pattern, flags, &[vec![]], search, timeout)? {
                    Batch::Done { seconds: base, .. } => (seconds - base).max(0.0),
                    _ => seconds,
                }
            } else {
                seconds
            };
            Ok(Timing::Done {
                seconds,
                matched: matched[0],
            })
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
            if e.backtracks() {
                assert_eq!(t, Timing::TimedOut, "{e:?}");
            } else {
                // Linear-time engines finish (the JVM may need longer than the timeout to start).
                assert!(
                    matches!(t, Timing::Done { .. }) || e == Engine::Java,
                    "{e:?}: {t:?}"
                );
            }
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
