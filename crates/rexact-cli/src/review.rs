//! `scan` and `review`: find regular expressions in source, analyse them, and
//! classify how they changed between two revisions (FR-E01..E06, FR-E08).
//!
//! Source files are read as text only; nothing is executed (NFR-S04).

use crate::app::{Done, Failure, SCHEMA};
use crate::cli::Common;
use rexact_analysis::decide::{compare, Decision, Relation};
use rexact_analysis::redos::{analyze, Attack, Class, RedosReport};
use rexact_analysis::{Options, Witness};
use rexact_core::{Alphabet, Mode};
use rexact_extract::{extract, Found, Item, Lang};
use rexact_syntax::error::{ErrorCode, RexactError};
use rexact_syntax::{Dialect, Flags, Pattern};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

// ------------------------------------------------------------------ errors

fn cfg_err(code: ErrorCode, detail: String, line: Option<usize>) -> Failure {
    let mut e = RexactError::new(code);
    e.detail = Some(detail);
    e.position = line.map(|l| (l, 1));
    e.into()
}

// ------------------------------------------------------------------ policy

/// One `[[ignore]]` entry.
#[derive(Debug, Clone, Default)]
pub struct Ignore {
    path: Option<String>,
    pattern_id: Option<String>,
    reason: String,
}

/// Parsed `rexact.toml` (docs/06 section 6).
#[derive(Debug, Clone)]
pub struct Policy {
    dialect: Option<String>,
    mode: Option<String>,
    states: Option<u64>,
    time_ms: Option<u64>,
    memory_mb: Option<u64>,
    allow: Option<Vec<String>>,
    max_class: String,
    max_input_length: Option<usize>,
    max_steps: Option<u64>,
    ignores: Vec<Ignore>,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            dialect: None,
            mode: None,
            states: None,
            time_ms: None,
            memory_mb: None,
            allow: None,
            max_class: "POLYNOMIAL".into(),
            max_input_length: None,
            max_steps: None,
            ignores: vec![],
        }
    }
}

const CHANGE_CLASSES: &[&str] = &[
    "EQUIVALENT",
    "WIDENED",
    "NARROWED",
    "DIFFERENT",
    "NEW_RISK",
    "FIXED_RISK",
    "ADDED",
    "REMOVED",
];

fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    for (i, ch) in line.char_indices() {
        match ch {
            '"' => in_str = !in_str,
            '#' if !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

enum Val {
    Str(String),
    Int(u64),
    List(Vec<String>),
}

fn parse_value(raw: &str, line: usize) -> Result<Val, Failure> {
    let raw = raw.trim();
    let bad = |why: &str| cfg_err(ErrorCode::C001, format!("line {line}: {why}"), Some(line));
    if let Some(inner) = raw.strip_prefix('"') {
        let body = inner
            .strip_suffix('"')
            .ok_or_else(|| bad("unterminated string"))?;
        return Ok(Val::Str(body.replace("\\\"", "\"").replace("\\\\", "\\")));
    }
    if let Some(inner) = raw.strip_prefix('[') {
        let body = inner
            .strip_suffix(']')
            .ok_or_else(|| bad("unterminated array"))?;
        let mut items = Vec::new();
        for part in body.split(',') {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            let s = p
                .strip_prefix('"')
                .and_then(|x| x.strip_suffix('"'))
                .ok_or_else(|| bad("array items must be strings"))?;
            items.push(s.to_string());
        }
        return Ok(Val::List(items));
    }
    raw.replace('_', "")
        .parse::<u64>()
        .map(Val::Int)
        .map_err(|_| bad("expected a string, an integer or an array of strings"))
}

impl Policy {
    /// Parse the text of a policy file.
    pub fn parse(text: &str) -> Result<Policy, Failure> {
        let mut p = Policy::default();
        let mut section = String::new();
        let mut cur_ignore: Option<(usize, Ignore)> = None;
        let finish = |p: &mut Policy, ig: Option<(usize, Ignore)>| -> Result<(), Failure> {
            if let Some((line, ig)) = ig {
                if ig.reason.trim().is_empty() {
                    return Err(cfg_err(
                        ErrorCode::C002,
                        format!("[[ignore]] entry at line {line} has no reason"),
                        Some(line),
                    ));
                }
                if ig.path.is_none() && ig.pattern_id.is_none() {
                    return Err(cfg_err(
                        ErrorCode::C003,
                        format!("[[ignore]] entry at line {line} needs `path` or `pattern_id`"),
                        Some(line),
                    ));
                }
                p.ignores.push(ig);
            }
            Ok(())
        };
        for (i, raw) in text.lines().enumerate() {
            let line = i + 1;
            let t = strip_comment(raw).trim();
            if t.is_empty() {
                continue;
            }
            if let Some(name) = t.strip_prefix("[[").and_then(|x| x.strip_suffix("]]")) {
                finish(&mut p, cur_ignore.take())?;
                if name.trim() != "ignore" {
                    return Err(cfg_err(
                        ErrorCode::C003,
                        format!(
                            "line {line}: unknown table [[{}]]; valid: [[ignore]]",
                            name.trim()
                        ),
                        Some(line),
                    ));
                }
                section = "ignore".into();
                cur_ignore = Some((line, Ignore::default()));
                continue;
            }
            if let Some(name) = t.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
                finish(&mut p, cur_ignore.take())?;
                let name = name.trim();
                if !matches!(name, "defaults" | "limits" | "review") {
                    return Err(cfg_err(
                        ErrorCode::C003,
                        format!("line {line}: unknown table [{name}]; valid: defaults, limits, review, [[ignore]]"),
                        Some(line),
                    ));
                }
                section = name.to_string();
                continue;
            }
            let Some((k, v)) = t.split_once('=') else {
                return Err(cfg_err(
                    ErrorCode::C001,
                    format!("line {line}: expected `key = value`"),
                    Some(line),
                ));
            };
            let key = k.trim();
            let val = parse_value(v, line)?;
            let unknown = || {
                cfg_err(
                    ErrorCode::C003,
                    format!("line {line}: unknown option `{key}` in [{section}]"),
                    Some(line),
                )
            };
            let wrong = || {
                cfg_err(
                    ErrorCode::C003,
                    format!("line {line}: wrong kind of value for `{key}`"),
                    Some(line),
                )
            };
            match (section.as_str(), key, val) {
                ("defaults", "dialect", Val::Str(s)) => p.dialect = Some(s),
                ("defaults", "mode", Val::Str(s)) => {
                    if !matches!(s.as_str(), "full" | "search") {
                        return Err(cfg_err(
                            ErrorCode::C003,
                            format!("line {line}: mode must be \"full\" or \"search\""),
                            Some(line),
                        ));
                    }
                    p.mode = Some(s)
                }
                ("review", "max_input_length", Val::Int(n)) => {
                    p.max_input_length = Some(n as usize)
                }
                ("review", "max_steps", Val::Int(n)) => p.max_steps = Some(n),
                ("limits", "states", Val::Int(n)) => p.states = Some(n),
                ("limits", "time_ms", Val::Int(n)) => p.time_ms = Some(n),
                ("limits", "memory_mb", Val::Int(n)) => p.memory_mb = Some(n),
                ("review", "allow", Val::List(l)) => {
                    if let Some(bad) = l.iter().find(|x| !CHANGE_CLASSES.contains(&x.as_str())) {
                        return Err(cfg_err(
                            ErrorCode::C003,
                            format!(
                                "line {line}: unknown change class \"{bad}\"; valid: {}",
                                CHANGE_CLASSES.join(", ")
                            ),
                            Some(line),
                        ));
                    }
                    p.allow = Some(l)
                }
                ("review", "max_class", Val::Str(s)) => {
                    if !matches!(s.as_str(), "LINEAR" | "POLYNOMIAL" | "EXPONENTIAL") {
                        return Err(cfg_err(
                            ErrorCode::C003,
                            format!(
                                "line {line}: max_class must be LINEAR, POLYNOMIAL or EXPONENTIAL"
                            ),
                            Some(line),
                        ));
                    }
                    p.max_class = s
                }
                ("ignore", "path", Val::Str(s)) => {
                    if let Some((_, ig)) = cur_ignore.as_mut() {
                        ig.path = Some(s)
                    }
                }
                ("ignore", "pattern_id", Val::Str(s)) => {
                    if let Some((_, ig)) = cur_ignore.as_mut() {
                        ig.pattern_id = Some(s)
                    }
                }
                ("ignore", "reason", Val::Str(s)) => {
                    if let Some((_, ig)) = cur_ignore.as_mut() {
                        ig.reason = s
                    }
                }
                (
                    "defaults" | "limits" | "review" | "ignore",
                    "dialect" | "mode" | "states" | "time_ms" | "memory_mb" | "allow" | "max_class"
                    | "path" | "pattern_id" | "reason",
                    _,
                ) => {
                    return Err(if known_key(&section, key) {
                        wrong()
                    } else {
                        unknown()
                    })
                }
                _ => return Err(unknown()),
            }
        }
        finish(&mut p, cur_ignore.take())?;
        Ok(p)
    }

    /// Load a policy from a file.
    pub fn load(path: &str) -> Result<Policy, Failure> {
        let text = std::fs::read_to_string(path).map_err(|_| {
            let mut e = RexactError::new(ErrorCode::I001);
            e.detail = Some(path.to_string());
            Failure::from(e)
        })?;
        Policy::parse(&text)
    }

    fn max_rank(&self) -> u32 {
        match self.max_class.as_str() {
            "LINEAR" => 0,
            "EXPONENTIAL" => u32::MAX,
            _ => 999, // every polynomial degree
        }
    }

    fn violates_risk(&self, c: &Class) -> bool {
        !matches!(c, Class::Unknown(_)) && c.rank() > self.max_rank()
    }

    /// Class check, relaxed by `max_input_length`: when inputs are bounded and the predicted
    /// worst case stays within `max_steps` (default 1,000,000) at that length, it is accepted.
    fn violates(&self, a: &Analysed, opt: &Options) -> bool {
        if !self.violates_risk(&a.class) {
            return false;
        }
        let (Some(len), Some(r), Some(p)) = (self.max_input_length, &a.report, &a.pattern) else {
            return true;
        };
        let Some(attack) = &r.attack else { return true };
        let o = Options {
            mode: a.mode,
            ..opt.clone()
        };
        crate::more::budget_threshold(p, attack, len, self.max_steps.unwrap_or(1_000_000), &o)
            .is_some()
    }
}

fn known_key(section: &str, key: &str) -> bool {
    matches!(
        (section, key),
        ("defaults", "dialect" | "mode")
            | ("limits", "states" | "time_ms" | "memory_mb")
            | (
                "review",
                "allow" | "max_class" | "max_input_length" | "max_steps"
            )
            | ("ignore", "path" | "pattern_id" | "reason")
    )
}

fn load_policy(explicit: Option<&str>) -> Result<Policy, Failure> {
    match explicit {
        Some(p) => Policy::load(p),
        None if Path::new("rexact.toml").is_file() => Policy::load("rexact.toml"),
        None => Ok(Policy::default()),
    }
}

// -------------------------------------------------------------------- glob

/// `*` matches within a path segment, `**` across segments, `?` one character.
pub fn glob_match(pat: &str, text: &str) -> bool {
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => {
                if p.get(1) == Some(&'*') {
                    let rest = &p[2..];
                    let rest = rest.strip_prefix(&['/']).unwrap_or(rest);
                    (0..=t.len()).any(|i| go(rest, &t[i..]))
                } else {
                    let rest = &p[1..];
                    (0..=t.len()).any(|i| go(rest, &t[i..]) && !t[..i].contains(&'/'))
                }
            }
            Some('?') => !t.is_empty() && t[0] != '/' && go(&p[1..], &t[1..]),
            Some(c) => t.first() == Some(c) && go(&p[1..], &t[1..]),
        }
    }
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    go(&p, &t)
}

fn ignored_by_policy(policy: &Policy, rel: &str, line: usize) -> Option<String> {
    let id = format!("{rel}:{line}");
    policy
        .ignores
        .iter()
        .find(|ig| {
            ig.pattern_id.as_deref() == Some(id.as_str())
                || ig.path.as_deref().is_some_and(|g| {
                    glob_match(g, rel)
                        || rel.starts_with(&format!("{}/", g.trim_end_matches("/**")))
                })
        })
        .map(|ig| ig.reason.clone())
}

// ------------------------------------------------------------------- trees

enum Tree {
    Dir(PathBuf),
    File(PathBuf),
    Git(String),
}

fn io_fail(detail: &str) -> Failure {
    let mut e = RexactError::new(ErrorCode::I001);
    e.detail = Some(detail.to_string());
    e.into()
}

fn git(args: &[&str]) -> Result<String, ()> {
    let out = Command::new("git").args(args).output().map_err(|_| ())?;
    if !out.status.success() {
        return Err(());
    }
    String::from_utf8(out.stdout).map_err(|_| ())
}

impl Tree {
    fn open(spec: &str, allow_git: bool) -> Result<Tree, Failure> {
        let p = Path::new(spec);
        if p.is_dir() {
            return Ok(Tree::Dir(p.to_path_buf()));
        }
        if p.is_file() {
            return Ok(Tree::File(p.to_path_buf()));
        }
        if allow_git {
            if git(&["rev-parse", "--is-inside-work-tree"]).is_err() {
                let mut e = RexactError::new(ErrorCode::I003);
                e.detail = Some(format!(
                    "'{spec}' is not a path and the current directory is not a git repository"
                ));
                return Err(e.into());
            }
            if git(&[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{spec}^{{commit}}"),
            ])
            .is_err()
            {
                let mut e = RexactError::new(ErrorCode::I003);
                e.detail = Some(format!("unknown revision '{spec}'"));
                return Err(e.into());
            }
            return Ok(Tree::Git(spec.to_string()));
        }
        Err(io_fail(spec))
    }

    /// Source files as `/`-separated relative paths, sorted.
    fn files(&self) -> Result<Vec<String>, Failure> {
        let mut out = Vec::new();
        match self {
            Tree::File(_) => out.push(String::new()),
            Tree::Git(rev) => {
                let list = git(&["ls-tree", "-r", "--name-only", rev]).map_err(|_| {
                    let mut e = RexactError::new(ErrorCode::I003);
                    e.detail = Some(format!("cannot list files at revision '{rev}'"));
                    Failure::from(e)
                })?;
                out.extend(
                    list.lines()
                        .filter(|l| Lang::from_path(Path::new(l)).is_some())
                        .map(str::to_string),
                );
            }
            Tree::Dir(root) => {
                let mut ignores = vec![];
                for name in [".gitignore", ".rexactignore"] {
                    if let Ok(t) = std::fs::read_to_string(root.join(name)) {
                        ignores.extend(
                            t.lines()
                                .map(str::trim)
                                .filter(|l| {
                                    !l.is_empty() && !l.starts_with('#') && !l.starts_with('!')
                                })
                                .map(|l| {
                                    l.trim_start_matches('/').trim_end_matches('/').to_string()
                                }),
                        );
                    }
                }
                walk(root, root, &ignores, &mut out);
            }
        }
        out.sort();
        Ok(out)
    }

    fn read(&self, rel: &str) -> Option<String> {
        match self {
            Tree::File(p) => std::fs::read_to_string(p).ok(),
            Tree::Dir(root) => std::fs::read_to_string(root.join(rel)).ok(),
            Tree::Git(rev) => git(&["show", &format!("{rev}:{rel}")]).ok(),
        }
    }

    fn lang_of(&self, rel: &str) -> Option<Lang> {
        match self {
            Tree::File(p) => Lang::from_path(p),
            _ => Lang::from_path(Path::new(rel)),
        }
    }
}

fn walk(root: &Path, dir: &Path, ignores: &[String], out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        let rel = path
            .strip_prefix(root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if matches!(
            name.as_str(),
            ".git" | "node_modules" | "target" | ".hg" | ".svn"
        ) {
            continue;
        }
        let skip = ignores.iter().any(|g| {
            if g.contains('/') {
                glob_match(g, &rel) || glob_match(&format!("{g}/**"), &rel)
            } else {
                glob_match(g, &name)
            }
        });
        if skip {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk(root, &path, ignores, out);
        } else if ft.is_file() && Lang::from_path(&path).is_some() {
            out.push(rel);
        }
    }
}

// ---------------------------------------------------------------- analysis

struct Analysed {
    class: Class,
    report: Option<RedosReport>,
    pattern: Option<Pattern>,
    error: Option<String>,
    mode: Mode,
}

fn dialect_flags(
    f: &Found,
    lang: Lang,
    policy: &Policy,
    c: &Common,
) -> Result<(Dialect, Flags), String> {
    let name = f
        .dialect
        .clone()
        .unwrap_or_else(|| lang.dialect().to_string());
    let _ = (policy, c);
    let d = Dialect::from_name(&name).map_err(|e| e.to_string())?;
    let (fl, _) = Flags::from_letters(d, &f.flags).map_err(|e| e.to_string())?;
    Ok((d, fl))
}

fn analyse(f: &Found, lang: Lang, policy: &Policy, c: &Common, opt: &Options) -> Analysed {
    let mode = match f
        .mode
        .as_deref()
        .or(c.mode.as_deref())
        .or(policy.mode.as_deref())
    {
        Some("full") => Mode::Full,
        _ => Mode::Search,
    };
    let fail = |e: String| Analysed {
        class: Class::Unknown(e.clone()),
        report: None,
        pattern: None,
        error: Some(e),
        mode,
    };
    let (d, fl) = match dialect_flags(f, lang, policy, c) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    let pat = match Pattern::parse(&f.pattern, d, fl) {
        Ok(p) => p,
        Err(e) => return fail(e.to_string()),
    };
    if matches!(d.name(), "go" | "rust") {
        return Analysed {
            class: Class::Linear,
            report: None,
            pattern: Some(pat),
            error: None,
            mode,
        };
    }
    let o = Options {
        mode,
        ..opt.clone()
    };
    match analyze(&pat, &o) {
        Ok(r) => Analysed {
            class: r.class.clone(),
            report: Some(r),
            pattern: Some(pat),
            error: None,
            mode,
        },
        Err(e) => Analysed {
            class: Class::Unknown(e.to_string()),
            report: None,
            pattern: Some(pat),
            error: None,
            mode,
        },
    }
}

/// A proven, strictly better rewrite of a risky pattern, as one line of text (FR-D09).
fn suggest_fix(a: &Analysed, opt: &Options) -> Option<String> {
    let p = a.pattern.as_ref()?;
    if a.report.is_none() || matches!(a.class, Class::Linear | Class::Unknown(_)) {
        return None;
    }
    let o = Options {
        mode: a.mode,
        ..opt.clone()
    };
    let r = rexact_analysis::repair::repair(p, &o).ok()?;
    let best = r.repairs.first()?;
    Some(format!(
        "suggested fix: /{}/ \u{2014} proven equivalent, class {}{}",
        best.text,
        best.class.label(),
        if best.changes_captures {
            " (capture groups change)"
        } else {
            ""
        }
    ))
}

fn attack_text(a: &Attack, alphabet: Alphabet) -> String {
    let w = |v: &[u32]| Witness::new(v.to_vec(), alphabet).escaped();
    format!(
        "prefix {} + pump {} \u{d7} n + suffix {}",
        w(&a.prefix),
        w(&a.pump),
        w(&a.suffix)
    )
}

// ------------------------------------------------------------------- rows

/// One reportable finding (feeds text, JSON, SARIF and Markdown).
struct Row {
    rule: &'static str,
    level: &'static str,
    class: String,
    path: String,
    line: usize,
    col: usize,
    message: String,
    detail: Vec<String>,
    props: Value,
    violation: bool,
}

const RULES: &[(&str, &str, &str)] = &[
    (
        "RXR-001",
        "EXPONENTIAL",
        "Regular expression with exponential backtracking",
    ),
    (
        "RXR-002",
        "POLYNOMIAL",
        "Regular expression with polynomial backtracking",
    ),
    (
        "RXR-003",
        "UNRESOLVED",
        "Pattern could not be resolved statically",
    ),
    ("RXR-004", "WIDENED", "Pattern now matches more inputs"),
    ("RXR-005", "NARROWED", "Pattern now matches fewer inputs"),
    (
        "RXR-006",
        "DIFFERENT",
        "Pattern now matches a different set of inputs",
    ),
    (
        "RXR-007",
        "NEW_RISK",
        "Backtracking risk introduced or increased",
    ),
    (
        "RXR-008",
        "FIXED_RISK",
        "Backtracking risk removed or reduced",
    ),
    ("RXR-009", "ADDED", "Pattern added"),
    ("RXR-010", "REMOVED", "Pattern removed"),
    (
        "RXR-011",
        "EQUIVALENT",
        "Pattern rewritten to an equivalent one",
    ),
    ("RXR-012", "PATTERN_ERROR", "Pattern could not be analysed"),
    (
        "RXR-013",
        "UNKNOWN_CHANGE",
        "Relationship between old and new pattern is unknown",
    ),
];

fn rule_for(class: &str) -> &'static str {
    RULES
        .iter()
        .find(|r| r.1 == class)
        .map_or("RXR-012", |r| r.0)
}

fn class_family(c: &Class) -> &'static str {
    match c {
        Class::Exponential => "EXPONENTIAL",
        Class::Polynomial(_) => "POLYNOMIAL",
        Class::Linear => "LINEAR",
        Class::Unknown(_) => "UNKNOWN",
    }
}

fn describe(f: &Found, a: &Analysed) -> String {
    format!(
        "/{}/{}",
        f.pattern,
        if f.flags.is_empty() {
            String::new()
        } else {
            f.flags.clone()
        }
    )
    .replace('\n', "\\n")
        + &format!(
            " ({}, {})",
            f.dialect.as_deref().unwrap_or("auto"),
            mode_str(a.mode)
        )
}

fn mode_str(m: Mode) -> &'static str {
    match m {
        Mode::Full => "full",
        Mode::Search => "search",
    }
}

// ---------------------------------------------------------------- outputs

fn render(rows: &[Row], unresolved_note: &str) -> String {
    let mut s = String::new();
    for r in rows {
        s.push_str(&format!(
            "  {}:{}:{}  {}  {}\n",
            if r.path.is_empty() { "<file>" } else { &r.path },
            r.line,
            r.col,
            r.class,
            r.message
        ));
        for d in &r.detail {
            s.push_str(&format!("      {d}\n"));
        }
    }
    s.push_str(unresolved_note);
    s
}

fn sarif(rows: &[Row], tool_version: &str) -> Value {
    let rules: Vec<Value> = RULES
        .iter()
        .map(|(id, name, desc)| json!({"id": id, "name": name, "shortDescription": {"text": desc}}))
        .collect();
    let results: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "ruleId": r.rule,
                "level": r.level,
                "message": {"text": format!("{}: {}", r.class, r.message)},
                "locations": [{"physicalLocation": {
                    "artifactLocation": {"uri": r.path},
                    "region": {"startLine": r.line, "startColumn": r.col}
                }}],
                "properties": r.props
            })
        })
        .collect();
    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {"driver": {"name": "rexact", "version": tool_version,
                "informationUri": "https://github.com/aniket-3001/rexact", "rules": rules}},
            "results": results
        }]
    })
}

fn markdown(title: &str, rows: &[Row]) -> String {
    let mut s = format!("### {title}\n\n");
    if rows.is_empty() {
        s.push_str("No findings.\n");
        return s;
    }
    s.push_str("| Location | Class | Pattern | Example / attack |\n|---|---|---|---|\n");
    for r in rows {
        let ex = r.detail.first().cloned().unwrap_or_default();
        s.push_str(&format!(
            "| `{}:{}` | {} | {} | {} |\n",
            r.path,
            r.line,
            r.class,
            r.message.replace('|', "\\|"),
            ex.replace('|', "\\|")
        ));
    }
    s
}

fn finish(
    cmd: &str,
    headline: &str,
    rows: Vec<Row>,
    extra: Value,
    unresolved_note: String,
    c: &Common,
    opt: &Options,
) -> Done {
    let violations = rows.iter().filter(|r| r.violation).count();
    let exit = u8::from(violations > 0);
    let mut text = format!("{headline}\n");
    text.push_str(&render(&rows, &unresolved_note));
    let tool_version = env!("CARGO_PKG_VERSION");
    let sarif_doc = sarif(&rows, tool_version);
    let md = markdown(cmd, &rows);
    let items: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"rule": r.rule, "class": r.class, "path": r.path, "line": r.line, "column": r.col,
                "message": r.message, "detail": r.detail, "violation": r.violation, "properties": r.props})
        })
        .collect();
    let mut js = json!({
        "schema": SCHEMA, "command": cmd,
        "verdict": if violations > 0 { "refuted" } else { "proven" },
        "result": headline.split_whitespace().next().unwrap_or(""),
        "mode": c.mode.clone().unwrap_or_else(|| "search".into()),
        "unicode_version": crate::app::UNICODE_VERSION,
        "limits": {"states": opt.limits.states}, "engine_models": [], "seed": c.seed, "warnings": [],
        "evidence": {"findings": items, "violations": violations},
    });
    if let (Some(o), Some(e)) = (js.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            o.insert(k.clone(), v.clone());
        }
    }
    if let Some(o) = js.as_object_mut() {
        o.insert("sarif_doc".into(), sarif_doc);
        o.insert("markdown_doc".into(), Value::String(md));
    }
    Done {
        exit,
        text,
        json: js,
    }
}

// ------------------------------------------------------------------- scan

/// Everything extracted from one tree.
struct Extracted {
    found: Vec<(String, Lang, Found)>,
    unresolved: Vec<(String, usize, usize, String, String)>,
    skipped: Vec<String>,
    ignored: Vec<(String, usize, String)>,
}

fn extract_tree(
    tree: &Tree,
    policy: &Policy,
    only_lang: Option<Lang>,
) -> Result<Extracted, Failure> {
    let mut ex = Extracted {
        found: vec![],
        unresolved: vec![],
        skipped: vec![],
        ignored: vec![],
    };
    for rel in tree.files()? {
        let Some(lang) = tree.lang_of(&rel) else {
            continue;
        };
        if only_lang.is_some_and(|l| l != lang) {
            continue;
        }
        let Some(src) = tree.read(&rel) else {
            ex.skipped
                .push(format!("{rel}: unreadable or not valid UTF-8"));
            continue;
        };
        for item in extract(&src, lang) {
            match item {
                Item::Found(mut f) => {
                    if f.ignore_without_reason {
                        return Err(cfg_err(
                            ErrorCode::C002,
                            format!(
                                "{rel}:{}: `rexact: ignore` annotation has no reason",
                                f.line
                            ),
                            Some(f.line),
                        ));
                    }
                    let why = f
                        .ignore_reason
                        .clone()
                        .or_else(|| ignored_by_policy(policy, &rel, f.line));
                    if let Some(reason) = why {
                        ex.ignored.push((rel.clone(), f.line, reason));
                        f.ignore_reason = Some(String::new());
                        continue;
                    }
                    ex.found.push((rel.clone(), lang, f));
                }
                Item::Unresolved(u) => {
                    if let Some(reason) = ignored_by_policy(policy, &rel, u.line) {
                        ex.ignored.push((rel.clone(), u.line, reason));
                        continue;
                    }
                    ex.unresolved
                        .push((rel.clone(), u.line, u.col, u.via, u.reason));
                }
            }
        }
    }
    Ok(ex)
}

fn unresolved_text(ex: &Extracted) -> String {
    let mut s = String::new();
    for (p, l, c, via, why) in &ex.unresolved {
        s.push_str(&format!("  {p}:{l}:{c}  UNRESOLVED  {via}: {why}\n"));
    }
    for (p, l, why) in &ex.ignored {
        s.push_str(&format!("  {p}:{l}  ignored  reason: {why}\n"));
    }
    for k in &ex.skipped {
        s.push_str(&format!("  skipped {k}\n"));
    }
    s
}

fn unresolved_rows(ex: &Extracted) -> Vec<Row> {
    ex.unresolved
        .iter()
        .map(|(p, l, c, via, why)| Row {
            rule: "RXR-003",
            level: "note",
            class: "UNRESOLVED".into(),
            path: p.clone(),
            line: *l,
            col: *c,
            message: format!("{via}: {why}"),
            detail: vec![],
            props: json!({"via": via, "reason": why}),
            violation: false,
        })
        .collect()
}

fn risk_row(path: &str, f: &Found, a: &Analysed, policy: &Policy, opt: &Options) -> Option<Row> {
    if let Some(e) = &a.error {
        return Some(Row {
            rule: "RXR-012",
            level: "warning",
            class: "PATTERN_ERROR".into(),
            path: path.to_string(),
            line: f.line,
            col: f.col,
            message: format!("{} cannot be analysed: {e}", describe(f, a)),
            detail: vec![],
            props: json!({"pattern": f.pattern, "error": e}),
            violation: false,
        });
    }
    if a.class == Class::Linear {
        return None;
    }
    let fam = class_family(&a.class);
    let mut detail = Vec::new();
    let mut props = json!({"pattern": f.pattern, "class": a.class.label(), "mode": mode_str(a.mode), "predicted": true});
    if let Some(r) = &a.report {
        if let Some(at) = &r.attack {
            let t = attack_text(at, r.alphabet);
            props["attack"] = Value::String(t.clone());
            detail.push(format!("attack: {t} (predicted)"));
        }
        if let Some((s, e)) = r.span {
            props["span"] = json!([s + 1, e]);
            detail.push(format!("vulnerable part: columns {}\u{2013}{}", s + 1, e));
        }
        if let Some(fix) = suggest_fix(a, opt) {
            props["suggested_fix"] = Value::String(fix.clone());
            detail.push(fix);
        }
    } else if let Class::Unknown(why) = &a.class {
        detail.push(format!("not decided: {why}"));
    }
    Some(Row {
        rule: rule_for(fam),
        level: if matches!(a.class, Class::Exponential) {
            "error"
        } else {
            "warning"
        },
        class: a.class.label(),
        path: path.to_string(),
        line: f.line,
        col: f.col,
        message: describe(f, a),
        detail,
        props,
        violation: policy.violates(a, opt),
    })
}

/// `rexact scan PATH`.
pub fn run_scan(
    path: &str,
    policy_path: Option<&str>,
    c: &Common,
    opt: &Options,
) -> Result<Done, Failure> {
    let policy = load_policy(policy_path)?;
    let tree = Tree::open(path, false)?;
    if let Tree::File(p) = &tree {
        if Lang::from_path(p).is_none() {
            let mut e = RexactError::new(ErrorCode::I005);
            e.detail = Some(format!(
                "{} has no known source extension; supported: js ts py go rs java",
                p.display()
            ));
            return Err(e.into());
        }
    }
    let opt = apply_policy_limits(opt, &policy, c);
    let ex = extract_tree(&tree, &policy, None)?;
    let mut rows = Vec::new();
    let mut clean = 0usize;
    for (rel, lang, f) in &ex.found {
        let a = analyse(f, *lang, &policy, c, &opt);
        match risk_row(rel, f, &a, &policy, &opt) {
            Some(r) => rows.push(r),
            None => clean += 1,
        }
    }
    rows.sort_by(|a, b| {
        let sev = |r: &Row| match r.class.as_str() {
            "EXPONENTIAL" => 0,
            c if c.starts_with("POLY") => 1,
            "UNKNOWN" => 2,
            _ => 3,
        };
        (sev(a), &a.path, a.line).cmp(&(sev(b), &b.path, b.line))
    });
    let findings = rows.len();
    let mut all = rows;
    all.extend(unresolved_rows(&ex));
    let extra = json!({"result_detail": {
        "patterns": ex.found.len(), "clean": clean, "unresolved": ex.unresolved.len(), "ignored": ex.ignored.len()
    }});
    let violations = all.iter().filter(|r| r.violation).count();
    let headline = if violations > 0 {
        format!(
            "FINDINGS: {violations} over the policy ({findings} findings, {} patterns)",
            ex.found.len()
        )
    } else {
        format!(
            "CLEAN: {} patterns, {findings} findings within the policy, {} unresolved",
            ex.found.len(),
            ex.unresolved.len()
        )
    };
    let note = unresolved_text(&ex);
    let mut done = finish(
        "scan",
        &headline,
        all,
        extra,
        note_without_rows(&note, &ex),
        c,
        &opt,
    );
    done.json["result"] = Value::String(if violations > 0 { "FINDINGS" } else { "CLEAN" }.into());
    Ok(done)
}

/// The unresolved listing is already rendered as rows, so only ignored and skipped lines remain.
fn note_without_rows(_full: &str, ex: &Extracted) -> String {
    let mut s = String::new();
    for (p, l, why) in &ex.ignored {
        s.push_str(&format!("  {p}:{l}  ignored  reason: {why}\n"));
    }
    for k in &ex.skipped {
        s.push_str(&format!("  skipped {k}\n"));
    }
    s
}

fn apply_policy_limits(opt: &Options, p: &Policy, c: &Common) -> Options {
    let mut o = opt.clone();
    if c.limit_states.is_none() {
        if let Some(v) = p.states {
            o.limits.states = v;
        }
    }
    if c.limit_time.is_none() {
        if let Some(v) = p.time_ms {
            o.limits.time = std::time::Duration::from_millis(v);
        }
    }
    if c.limit_memory.is_none() {
        if let Some(v) = p.memory_mb {
            o.limits.memory_bytes = v.saturating_mul(1024 * 1024);
        }
    }
    o
}

// ----------------------------------------------------------------- review

fn bigrams(s: &str) -> std::collections::HashSet<(char, char)> {
    let v: Vec<char> = s.chars().collect();
    v.windows(2).map(|w| (w[0], w[1])).collect()
}

fn similarity(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let (x, y) = (bigrams(a), bigrams(b));
    if x.is_empty() && y.is_empty() {
        return 0.0;
    }
    x.intersection(&y).count() as f64 / x.union(&y).count() as f64
}

type Entry = (String, Lang, Found);

/// Pairs of (base index, head index) and the leftovers.
fn pair_up(base: &[Entry], head: &[Entry]) -> (Vec<(usize, usize)>, Vec<usize>, Vec<usize>) {
    let mut used_b = vec![false; base.len()];
    let mut used_h = vec![false; head.len()];
    let mut pairs = Vec::new();
    // 1. explicit ids (anywhere in the tree).
    for (i, b) in base.iter().enumerate() {
        let Some(id) = &b.2.id else { continue };
        if let Some(j) = head
            .iter()
            .enumerate()
            .position(|(j, h)| !used_h[j] && h.2.id.as_ref() == Some(id))
        {
            used_b[i] = true;
            used_h[j] = true;
            pairs.push((i, j));
        }
    }
    // 2. identical text in the same file.
    for (i, b) in base.iter().enumerate() {
        if used_b[i] {
            continue;
        }
        let mut best: Option<(usize, usize)> = None; // (line distance, j)
        for (j, h) in head.iter().enumerate() {
            if !used_h[j] && h.0 == b.0 && h.2.pattern == b.2.pattern && h.2.flags == b.2.flags {
                let d = h.2.line.abs_diff(b.2.line);
                if best.map_or(true, |(bd, _)| d < bd) {
                    best = Some((d, j));
                }
            }
        }
        if let Some((_, j)) = best {
            used_b[i] = true;
            used_h[j] = true;
            pairs.push((i, j));
        }
    }
    // 3. most similar in the same file (greedy by score).
    let mut cands: Vec<(f64, usize, usize)> = Vec::new();
    for (i, b) in base.iter().enumerate() {
        if used_b[i] {
            continue;
        }
        for (j, h) in head.iter().enumerate() {
            if used_h[j] || h.0 != b.0 {
                continue;
            }
            let near = 1.0 / (1.0 + h.2.line.abs_diff(b.2.line) as f64);
            let s = similarity(&b.2.pattern, &h.2.pattern);
            // Same call kind at (almost) the same place counts even when the text changed a lot.
            let score = s + 0.25 * near;
            if s >= 0.3 || near >= 0.5 {
                cands.push((score, i, j));
            }
        }
    }
    cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    for (_, i, j) in cands {
        if !used_b[i] && !used_h[j] {
            used_b[i] = true;
            used_h[j] = true;
            pairs.push((i, j));
        }
    }
    let rest_b = (0..base.len()).filter(|i| !used_b[*i]).collect();
    let rest_h = (0..head.len()).filter(|j| !used_h[*j]).collect();
    pairs.sort();
    (pairs, rest_b, rest_h)
}

fn permitted(policy: &Policy, class: &str) -> bool {
    match &policy.allow {
        Some(list) => {
            !matches!(class, "EQUIVALENT" | "WIDENED" | "NARROWED" | "DIFFERENT")
                || list.iter().any(|x| x == class)
        }
        None => true,
    }
}

/// `rexact review BASE HEAD`.
pub fn run_review(
    base: &str,
    head: &str,
    policy_path: Option<&str>,
    c: &Common,
    opt: &Options,
) -> Result<Done, Failure> {
    let policy = load_policy(policy_path)?;
    let tb = Tree::open(base, true)?;
    let th = Tree::open(head, true)?;
    let opt = apply_policy_limits(opt, &policy, c);
    let eb = extract_tree(&tb, &policy, None)?;
    let eh = extract_tree(&th, &policy, None)?;
    let (pairs, only_b, only_h) = pair_up(&eb.found, &eh.found);
    let mut rows: Vec<Row> = Vec::new();
    let mut unchanged = 0usize;

    let mk_row = |class: &str,
                  level: &'static str,
                  path: &str,
                  f: &Found,
                  msg: String,
                  detail: Vec<String>,
                  props: Value,
                  violation: bool| Row {
        rule: rule_for(class),
        level,
        class: class.to_string(),
        path: path.to_string(),
        line: f.line,
        col: f.col,
        message: msg,
        detail,
        props,
        violation,
    };

    for (i, j) in pairs {
        let (pb, lb, fb) = &eb.found[i];
        let (ph, lh, fh) = &eh.found[j];
        let ab = analyse(fb, *lb, &policy, c, &opt);
        let ah = analyse(fh, *lh, &policy, c, &opt);
        let rb = ab.class.rank();
        let rh = ah.class.rank();
        let same_text = fb.pattern == fh.pattern
            && fb.flags == fh.flags
            && fb.dialect == fh.dialect
            && lb == lh;
        // Semantic relation.
        let mut detail = Vec::new();
        let mut semantic = "EQUIVALENT";
        let mut note = String::new();
        if !same_text {
            match (&ab.pattern, &ah.pattern) {
                (Some(x), Some(y)) => {
                    let o = Options {
                        mode: ah.mode,
                        ..opt.clone()
                    };
                    match compare(x, y, &o) {
                        Ok(cmp) => {
                            let wit = |d: &Decision| match d {
                                Decision::Fails(w) => Some(w.escaped()),
                                _ => None,
                            };
                            match cmp.relation {
                                Relation::Equal => semantic = "EQUIVALENT",
                                Relation::ASubsetOfB => {
                                    semantic = "WIDENED";
                                    if let Some(w) = wit(&cmp.b_only) {
                                        detail.push(format!("example now matched: {w}"));
                                    }
                                }
                                Relation::BSubsetOfA => {
                                    semantic = "NARROWED";
                                    if let Some(w) = wit(&cmp.a_only) {
                                        detail.push(format!("example no longer matched: {w}"));
                                    }
                                }
                                Relation::Overlapping | Relation::Disjoint => {
                                    semantic = "DIFFERENT";
                                    if let Some(w) = wit(&cmp.b_only) {
                                        detail.push(format!("example now matched: {w}"));
                                    }
                                    if let Some(w) = wit(&cmp.a_only) {
                                        detail.push(format!("example no longer matched: {w}"));
                                    }
                                }
                                Relation::Unknown => {
                                    semantic = "UNKNOWN_CHANGE";
                                    note =
                                        "a limit was reached before the relationship was decided"
                                            .into();
                                }
                            }
                        }
                        Err(e) => {
                            semantic = "UNKNOWN_CHANGE";
                            note = e.to_string();
                        }
                    }
                }
                _ => {
                    semantic = "UNKNOWN_CHANGE";
                    note = ab
                        .error
                        .clone()
                        .or_else(|| ah.error.clone())
                        .unwrap_or_else(|| "a pattern could not be parsed".into());
                }
            }
        }
        // Risk relation.
        let known = |a: &Analysed| a.error.is_none() && !matches!(a.class, Class::Unknown(_));
        let risk_up = known(&ah) && ah.class != Class::Linear && (!known(&ab) || rh > rb);
        let risk_down = known(&ab) && ab.class != Class::Linear && known(&ah) && rh < rb;
        let class = if risk_up {
            "NEW_RISK"
        } else if risk_down {
            "FIXED_RISK"
        } else {
            semantic
        };
        if class == "EQUIVALENT" && same_text {
            unchanged += 1;
            continue;
        }
        if risk_up || risk_down {
            if let Some(r) = &ah.report {
                if let Some(at) = &r.attack {
                    detail.insert(
                        0,
                        format!("attack: {} (predicted)", attack_text(at, r.alphabet)),
                    );
                }
            }
            detail.push(format!(
                "risk: {} \u{2192} {}",
                ab.class.label(),
                ah.class.label()
            ));
            if risk_up {
                if let Some(fix) = suggest_fix(&ah, &opt) {
                    detail.push(fix);
                }
            }
            if semantic != "EQUIVALENT" {
                detail.push(format!("meaning: {semantic}"));
            }
        }
        if !note.is_empty() {
            detail.push(note);
        }
        let violation = if class == "NEW_RISK" {
            policy.violates(&ah, &opt)
        } else {
            !permitted(&policy, class)
        };
        let moved = if pb != ph {
            format!(" (was {pb}:{})", fb.line)
        } else {
            format!(" (was line {})", fb.line)
        };
        let level = match class {
            "NEW_RISK" => "error",
            "FIXED_RISK" | "EQUIVALENT" => "note",
            _ => "warning",
        };
        let msg = format!(
            "/{}/ \u{2192} /{}/{}",
            fb.pattern.replace('\n', "\\n"),
            fh.pattern.replace('\n', "\\n"),
            moved
        );
        rows.push(mk_row(
            class,
            level,
            ph,
            fh,
            msg,
            detail,
            json!({"before": fb.pattern, "after": fh.pattern, "meaning": semantic,
                   "risk_before": ab.class.label(), "risk_after": ah.class.label()}),
            violation,
        ));
    }

    for j in only_h {
        let (ph, lh, fh) = &eh.found[j];
        let ah = analyse(fh, *lh, &policy, c, &opt);
        let risky = ah.error.is_none()
            && ah.class != Class::Linear
            && !matches!(ah.class, Class::Unknown(_));
        let mut detail = Vec::new();
        let mut props = json!({"after": fh.pattern, "risk_after": ah.class.label()});
        if risky {
            if let Some(r) = &ah.report {
                if let Some(at) = &r.attack {
                    let t = attack_text(at, r.alphabet);
                    props["attack"] = Value::String(t.clone());
                    detail.push(format!("attack: {t} (predicted)"));
                }
            }
        }
        if risky {
            if let Some(fix) = suggest_fix(&ah, &opt) {
                props["suggested_fix"] = Value::String(fix.clone());
                detail.push(fix);
            }
        }
        let class = if risky { "NEW_RISK" } else { "ADDED" };
        let violation = risky && policy.violates(&ah, &opt);
        rows.push(mk_row(
            class,
            if risky { "error" } else { "note" },
            ph,
            fh,
            format!(
                "{} {}",
                describe(fh, &ah),
                if risky {
                    format!("is {}", ah.class.label())
                } else {
                    String::new()
                }
            )
            .trim()
            .to_string(),
            detail,
            props,
            violation,
        ));
    }
    for i in only_b {
        let (pb, lb, fb) = &eb.found[i];
        let ab = analyse(fb, *lb, &policy, c, &opt);
        let was_risky = ab.error.is_none()
            && ab.class != Class::Linear
            && !matches!(ab.class, Class::Unknown(_));
        let class = if was_risky { "FIXED_RISK" } else { "REMOVED" };
        rows.push(mk_row(
            class,
            "note",
            pb,
            fb,
            format!("{} removed", describe(fb, &ab)),
            vec![],
            json!({"before": fb.pattern, "risk_before": ab.class.label()}),
            false,
        ));
    }
    // Unresolved patterns in the new revision are listed, never skipped.
    rows.extend(unresolved_rows(&eh));
    rows.sort_by(|a, b| (&a.path, a.line, &a.class).cmp(&(&b.path, b.line, &b.class)));
    let changed = rows.iter().filter(|r| r.class != "UNRESOLVED").count();
    let new_risk = rows.iter().filter(|r| r.class == "NEW_RISK").count();
    let violations = rows.iter().filter(|r| r.violation).count();
    let headline = if violations > 0 {
        format!("VIOLATION: {violations} change(s) break the policy ({changed} changed patterns, {new_risk} new risks)")
    } else {
        format!("OK: {changed} changed patterns, {new_risk} new risks, {unchanged} unchanged, {} unresolved", eh.unresolved.len())
    };
    let extra = json!({"summary": {"changed": changed, "new_risk": new_risk, "unchanged": unchanged,
        "unresolved": eh.unresolved.len(), "violations": violations}});
    let mut done = finish(
        "review",
        &headline,
        rows,
        extra,
        note_without_rows("", &eh),
        c,
        &opt,
    );
    done.json["result"] = Value::String(if violations > 0 { "VIOLATION" } else { "OK" }.into());
    Ok(done)
}

/// Re-export for tests of the tree walker.
#[allow(dead_code)]
pub fn collect_for_tests(dir: &str) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    if let Ok(tree) = Tree::open(dir, false) {
        if let Ok(ex) = extract_tree(&tree, &Policy::default(), None) {
            for (p, _, _) in ex.found {
                *m.entry(p).or_insert(0) += 1;
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_basics() {
        assert!(glob_match("vendor/**", "vendor/a/b.js"));
        assert!(glob_match("*.js", "a.js"));
        assert!(!glob_match("*.js", "d/a.js"));
        assert!(glob_match("src/**/x.rs", "src/a/b/x.rs"));
        assert!(glob_match("src/**/x.rs", "src/x.rs"));
        assert!(!glob_match("src/?.rs", "src/ab.rs"));
    }

    #[test]
    fn policy_parsing_and_errors() {
        let p = Policy::parse("[defaults]\ndialect = \"rust\"\nmode = \"full\"\n[review]\nallow = [\"EQUIVALENT\", \"NARROWED\"]\nmax_class = \"POLYNOMIAL\" # note\n[[ignore]]\npath = \"vendor/**\"\nreason = \"third party\"\n").unwrap_or_default();
        assert_eq!(p.dialect.as_deref(), Some("rust"));
        assert_eq!(p.allow.as_ref().map(Vec::len), Some(2));
        assert_eq!(p.ignores.len(), 1);
        let code = |t: &str| Policy::parse(t).err().map(|f| f.err.kind.code());
        assert_eq!(code("[[ignore]]\npath = \"x\"\n"), Some("RX-C002"));
        assert_eq!(
            code("[[ignore]]\npath = \"x\"\nreason = \"  \"\n"),
            Some("RX-C002")
        );
        assert_eq!(code("[review]\nbogus = 1\n"), Some("RX-C003"));
        assert_eq!(code("[nope]\n"), Some("RX-C003"));
        assert_eq!(code("[review]\nallow = [\"WIDER\"]\n"), Some("RX-C003"));
        assert_eq!(code("this is not toml\n"), Some("RX-C001"));
        assert_eq!(
            code("[review]\nmax_class = \"POLYNOMIAL\"\n[[ignore]]\nreason = \"r\"\n"),
            Some("RX-C003")
        );
    }

    #[test]
    fn similarity_orders_sensibly() {
        assert!(similarity("^[a-z]+$", "^[a-zA-Z]+$") > similarity("^[a-z]+$", "foo|bar"));
        assert_eq!(similarity("abc", "abc"), 1.0);
    }
}
