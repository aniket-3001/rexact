//! Locate and decode regular expressions in source text (FR-E02, FR-E08,
//! FR-E09, NFR-S04, RULE-11).
//!
//! Contract: source files are scanned as *text*; nothing is evaluated,
//! imported or run. A small lexer per language skips comments and string
//! contents correctly, recognises the regex entry points of the language, and
//! resolves an argument that is a literal or a concatenation of literals.
//! Anything else is reported as [`Item::Unresolved`] with its location, never
//! skipped silently.
//!
//! Positions are 1-based line and column, counting Unicode scalar values, of
//! the first character of the pattern text (inside the quotes for strings).
//!
//! This crate depends on no other project crate.

use std::path::Path;

/// Source language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// JavaScript or TypeScript.
    Js,
    /// Python.
    Python,
    /// Go.
    Go,
    /// Rust.
    Rust,
    /// Java.
    Java,
    /// Kotlin (uses `java.util.regex`).
    Kotlin,
}

impl Lang {
    /// Detect from a file name (FR-E09); `None` for unknown types.
    pub fn from_path(p: &Path) -> Option<Lang> {
        match p.extension()?.to_str()? {
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => Some(Lang::Js),
            "py" | "pyi" => Some(Lang::Python),
            "go" => Some(Lang::Go),
            "rs" => Some(Lang::Rust),
            "java" => Some(Lang::Java),
            "kt" | "kts" => Some(Lang::Kotlin),
            _ => None,
        }
    }

    /// Parse a language name.
    pub fn from_name(s: &str) -> Option<Lang> {
        Some(match s {
            "js" | "javascript" | "ts" | "typescript" => Lang::Js,
            "py" | "python" => Lang::Python,
            "go" => Lang::Go,
            "rs" | "rust" => Lang::Rust,
            "java" => Lang::Java,
            "kt" | "kotlin" => Lang::Kotlin,
            _ => return None,
        })
    }

    /// The regex dialect name Rexact should use for patterns found here.
    pub fn dialect(self) -> &'static str {
        match self {
            Lang::Js => "ecma",
            Lang::Python => "python",
            Lang::Go => "go",
            Lang::Rust => "rust",
            Lang::Java | Lang::Kotlin => "java",
        }
    }
}

/// A regular expression found in source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Pattern text, escapes already decoded.
    pub pattern: String,
    /// Flag letters in Rexact's vocabulary (`i`, `m`, `s`, `u`, `x`, `a`).
    pub flags: String,
    /// Line of the pattern (1-based).
    pub line: usize,
    /// Column of the pattern (1-based).
    pub col: usize,
    /// `literal` for `/re/` syntax, `call` for constructor and library calls.
    pub kind: &'static str,
    /// The function or syntax that introduced it, e.g. `re.compile`.
    pub via: String,
    /// From an annotation comment: pairing identifier.
    pub id: Option<String>,
    /// From an annotation comment: dialect override.
    pub dialect: Option<String>,
    /// From an annotation comment: mode override.
    pub mode: Option<String>,
    /// `// rexact: ignore reason="..."` seen directly before this pattern.
    pub ignore_reason: Option<String>,
    /// An ignore annotation without a reason (a configuration error to report).
    pub ignore_without_reason: bool,
}

/// A pattern location whose text could not be determined statically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unresolved {
    /// Line (1-based) of the call.
    pub line: usize,
    /// Column (1-based) of the argument.
    pub col: usize,
    /// The function that was called.
    pub via: String,
    /// Why it is unresolved.
    pub reason: String,
}

/// One extraction result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A resolved pattern.
    Found(Found),
    /// A pattern that could not be resolved.
    Unresolved(Unresolved),
}

impl Item {
    /// Line of the item.
    pub fn line(&self) -> usize {
        match self {
            Item::Found(f) => f.line,
            Item::Unresolved(u) => u.line,
        }
    }
}

struct Cur<'a> {
    c: &'a [char],
    i: usize,
    line: usize,
    col: usize,
}

impl<'a> Cur<'a> {
    fn new(c: &'a [char]) -> Self {
        Cur {
            c,
            i: 0,
            line: 1,
            col: 1,
        }
    }
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn at(&self, n: usize) -> Option<char> {
        self.c.get(self.i + n).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let ch = self.c.get(self.i).copied()?;
        self.i += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }
    fn starts(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(k, ch)| self.at(k) == Some(ch))
    }
    fn skip(&mut self, n: usize) {
        for _ in 0..n {
            self.bump();
        }
    }
    fn ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }
}

#[derive(Default, Clone)]
struct Annot {
    id: Option<String>,
    dialect: Option<String>,
    mode: Option<String>,
    ignore: Option<String>,
    ignore_bad: bool,
}

fn parse_annotation(text: &str) -> Option<Annot> {
    let rest = text.trim().strip_prefix("rexact:")?.trim();
    let mut a = Annot::default();
    if let Some(r) = rest.strip_prefix("ignore") {
        match r.trim().strip_prefix("reason=") {
            Some(v) => {
                let v = v.trim().trim_matches('"').trim().to_string();
                if v.is_empty() {
                    a.ignore_bad = true;
                } else {
                    a.ignore = Some(v);
                }
            }
            None => a.ignore_bad = true,
        }
        return Some(a);
    }
    // key=value pairs; values may be quoted.
    let mut chars = rest.chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let key: String =
            std::iter::from_fn(|| chars.next_if(|c| c.is_alphanumeric() || *c == '_')).collect();
        if key.is_empty() || chars.next_if_eq(&'=').is_none() {
            break;
        }
        let val: String = if chars.next_if_eq(&'"').is_some() {
            let v: String = std::iter::from_fn(|| chars.next_if(|c| *c != '"')).collect();
            chars.next();
            v
        } else {
            std::iter::from_fn(|| chars.next_if(|c| !c.is_whitespace())).collect()
        };
        match key.as_str() {
            "id" => a.id = Some(val),
            "dialect" => a.dialect = Some(val),
            "mode" => a.mode = Some(val),
            _ => {}
        }
    }
    Some(a)
}

/// Decode the body of a quoted string literal (cursor just after the opening
/// quote). Returns `None` for an unterminated string.
fn read_quoted(
    cur: &mut Cur<'_>,
    quote: char,
    lang: Lang,
    raw: bool,
    hashes: usize,
) -> Option<String> {
    let mut out = String::new();
    loop {
        let ch = cur.peek()?;
        if ch == quote {
            // A raw string with hashes ends at quote + hashes.
            if hashes > 0 {
                if (1..=hashes).all(|k| cur.at(k) == Some('#')) {
                    cur.skip(1 + hashes);
                    return Some(out);
                }
                out.push(ch);
                cur.bump();
                continue;
            }
            cur.bump();
            return Some(out);
        }
        if ch == '\n' && !raw && !matches!(lang, Lang::Js) {
            // Single-line strings cannot contain a raw newline (except Python triple, Go raw, Rust, handled by callers).
        }
        if ch == '\\' && !raw {
            cur.bump();
            let e = cur.bump()?;
            match (lang, e) {
                (_, 'n') => out.push('\n'),
                (_, 't') => out.push('\t'),
                (_, 'r') => out.push('\r'),
                (_, '0') if lang != Lang::Js => out.push('\0'),
                (_, '\\') => out.push('\\'),
                (Lang::Kotlin, '$') => out.push('$'),
                (_, '"') => out.push('"'),
                (_, '\'') => out.push('\''),
                (Lang::Js | Lang::Python | Lang::Rust | Lang::Go, 'x') => {
                    let h: String = (0..2).filter_map(|_| cur.bump()).collect();
                    out.push(
                        u32::from_str_radix(&h, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .unwrap_or('\u{fffd}'),
                    );
                }
                (_, 'u') if cur.peek() == Some('{') => {
                    cur.bump();
                    let h: String = std::iter::from_fn(|| {
                        cur.peek().filter(|c| *c != '}').and_then(|_| cur.bump())
                    })
                    .collect();
                    cur.bump();
                    out.push(
                        u32::from_str_radix(&h, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .unwrap_or('\u{fffd}'),
                    );
                }
                (_, 'u') => {
                    let h: String = (0..4).filter_map(|_| cur.bump()).collect();
                    out.push(
                        u32::from_str_radix(&h, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .unwrap_or('\u{fffd}'),
                    );
                }
                (_, '\n') => {}
                (_, other) => {
                    // Unknown escape: regex libraries want the backslash kept (e.g. "\d" in Python).
                    out.push('\\');
                    out.push(other);
                }
            }
            continue;
        }
        out.push(ch);
        cur.bump();
    }
}

/// A string literal starting at the cursor, if one does. Returns the decoded
/// text and the position of its first content character.
fn read_string(cur: &mut Cur<'_>, lang: Lang) -> Option<(String, usize, usize)> {
    let start_i = cur.i;
    let (line, col);
    macro_rules! pos {
        () => {{
            line = cur.line;
            col = cur.col;
        }};
    }
    let ch = cur.peek()?;
    let try_prefix = |cur: &Cur<'_>| -> (usize, bool, bool) {
        // Python string prefixes: r, b, u, f, rb, br ... (case-insensitive).
        let mut n = 0;
        let mut raw = false;
        let mut fstr = false;
        while let Some(p) = cur.at(n) {
            match p.to_ascii_lowercase() {
                'r' => raw = true,
                'f' => fstr = true,
                'b' | 'u' => {}
                _ => break,
            }
            n += 1;
            if n > 2 {
                break;
            }
        }
        (n, raw, fstr)
    };
    match lang {
        Lang::Python => {
            let (n, raw, fstr) = try_prefix(cur);
            let q = cur.at(n)?;
            if q != '"' && q != '\'' {
                return None;
            }
            if fstr {
                // f-strings are dynamic by construction.
                cur.i = start_i;
                return None;
            }
            cur.skip(n);
            let triple = cur.at(1) == Some(q) && cur.at(2) == Some(q);
            cur.skip(if triple { 3 } else { 1 });
            pos!();
            if triple {
                let mut out = String::new();
                while !(cur.peek()? == q && cur.at(1) == Some(q) && cur.at(2) == Some(q)) {
                    if cur.peek() == Some('\\') && !raw {
                        let mut tmp = String::new();
                        tmp.push('\\');
                        cur.bump();
                        if let Some(e) = cur.bump() {
                            match e {
                                'n' => out.push('\n'),
                                't' => out.push('\t'),
                                '\\' => out.push('\\'),
                                '\n' => {}
                                x => {
                                    out.push('\\');
                                    out.push(x);
                                }
                            }
                        }
                    } else {
                        out.push(cur.bump()?);
                    }
                }
                cur.skip(3);
                return Some((out, line, col));
            }
            let s = read_quoted(cur, q, lang, raw, 0)?;
            Some((s, line, col))
        }
        Lang::Rust => {
            if ch == 'r' && matches!(cur.at(1), Some('"') | Some('#')) {
                let mut hashes = 0;
                while cur.at(1 + hashes) == Some('#') {
                    hashes += 1;
                }
                if cur.at(1 + hashes) != Some('"') {
                    return None;
                }
                cur.skip(2 + hashes);
                pos!();
                let s = read_quoted(cur, '"', lang, true, hashes)?;
                return Some((s, line, col));
            }
            if ch == '"' {
                cur.bump();
                pos!();
                let s = read_quoted(cur, '"', lang, false, 0)?;
                return Some((s, line, col));
            }
            None
        }
        Lang::Go => {
            if ch == '`' {
                cur.bump();
                pos!();
                let s = read_quoted(cur, '`', lang, true, 0)?;
                return Some((s, line, col));
            }
            if ch == '"' {
                cur.bump();
                pos!();
                let s = read_quoted(cur, '"', lang, false, 0)?;
                return Some((s, line, col));
            }
            None
        }
        Lang::Kotlin => {
            let from = cur.i;
            let saved = (cur.i, cur.line, cur.col);
            let (text, l, c) = if cur.starts("\"\"\"") {
                cur.skip(3);
                pos!();
                let mut raw_text = String::new();
                while !cur.starts("\"\"\"") {
                    raw_text.push(cur.bump()?);
                }
                cur.skip(3);
                (raw_text, line, col)
            } else if ch == '"' {
                cur.bump();
                pos!();
                let s = read_quoted(cur, '"', lang, false, 0)?;
                (s, line, col)
            } else {
                return None;
            };
            // String templates (`$name`, `${...}`) make the pattern dynamic.
            let src = &cur.c[from..cur.i];
            let templated = src.windows(2).enumerate().any(|(k, w)| {
                w[0] == '$'
                    && (w[1].is_alphabetic() || w[1] == '_' || w[1] == '{')
                    && !(k > 0 && src[k - 1] == '\\')
            });
            if templated {
                (cur.i, cur.line, cur.col) = saved;
                return None;
            }
            Some((text, l, c))
        }
        Lang::Java => {
            if cur.starts("\"\"\"") {
                cur.skip(3);
                // Text block: content begins after the line terminator that follows the opening quotes.
                while cur.peek().is_some_and(|c| c == ' ' || c == '\t') {
                    cur.bump();
                }
                if cur.peek() == Some('\r') {
                    cur.bump();
                }
                if cur.peek() == Some('\n') {
                    cur.bump();
                }
                pos!();
                let mut raw_text = String::new();
                while !cur.starts("\"\"\"") {
                    raw_text.push(cur.bump()?);
                }
                cur.skip(3);
                // Strip common indentation, as Java does (approximation: minimal indent of non-blank lines).
                let lines: Vec<&str> = raw_text.split('\n').collect();
                let indent = lines
                    .iter()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| l.len() - l.trim_start().len())
                    .min()
                    .unwrap_or(0);
                let body: Vec<String> = lines
                    .iter()
                    .map(|l| {
                        l.get(indent.min(l.len())..)
                            .unwrap_or("")
                            .trim_end()
                            .to_string()
                    })
                    .collect();
                return Some((
                    body.join("\n").trim_end_matches('\n').to_string(),
                    line,
                    col,
                ));
            }
            if ch == '"' {
                cur.bump();
                pos!();
                let s = read_quoted(cur, '"', lang, false, 0)?;
                return Some((s, line, col));
            }
            None
        }
        Lang::Js => {
            if ch == '"' || ch == '\'' {
                cur.bump();
                pos!();
                let s = read_quoted(cur, ch, lang, false, 0)?;
                return Some((s, line, col));
            }
            if ch == '`' {
                // Template literal without interpolation only.
                let save = (cur.i, cur.line, cur.col);
                cur.bump();
                pos!();
                let mut out = String::new();
                loop {
                    let c = cur.peek()?;
                    if c == '`' {
                        cur.bump();
                        return Some((out, line, col));
                    }
                    if c == '$' && cur.at(1) == Some('{') {
                        (cur.i, cur.line, cur.col) = save;
                        return None;
                    }
                    if c == '\\' {
                        cur.bump();
                        if let Some(e) = cur.bump() {
                            if e == 'n' {
                                out.push('\n');
                            } else {
                                out.push('\\');
                                out.push(e);
                            }
                        }
                        continue;
                    }
                    out.push(c);
                    cur.bump();
                }
            }
            None
        }
    }
}

/// Resolve a call argument that must be a literal or a `+`-joined sequence of
/// literals (or, in Python, adjacent literals). On success the cursor is after
/// the expression; otherwise it is left at the argument start.
fn resolve_arg(
    cur: &mut Cur<'_>,
    lang: Lang,
) -> Result<(String, usize, usize), (String, usize, usize)> {
    cur.ws();
    let (start, sl, sc) = (cur.i, cur.line, cur.col);
    let mut parts: Vec<String> = Vec::new();
    let mut first_pos = (cur.line, cur.col);
    loop {
        cur.ws();
        match read_string(cur, lang) {
            Some((s, l, c)) => {
                if parts.is_empty() {
                    first_pos = (l, c);
                }
                parts.push(s);
            }
            None => break,
        }
        cur.ws();
        let adjacent_ok = lang == Lang::Python;
        if cur.peek() == Some('+') && !matches!(lang, Lang::Python)
            || (cur.peek() == Some('+') && lang == Lang::Python)
        {
            cur.bump();
            continue;
        }
        if adjacent_ok {
            let save = (cur.i, cur.line, cur.col);
            if read_string(cur, lang).is_some() {
                (cur.i, cur.line, cur.col) = save;
                continue;
            }
        }
        break;
    }
    cur.ws();
    let terminated = matches!(cur.peek(), Some(',') | Some(')') | Some(']') | None);
    if parts.is_empty() || !terminated {
        cur.i = start;
        cur.line = sl;
        cur.col = sc;
        let reason = if parts.is_empty() {
            "the argument is not a string literal"
        } else {
            "the argument mixes literals with other expressions"
        };
        return Err((reason.to_string(), sl, sc));
    }
    Ok((parts.concat(), first_pos.0, first_pos.1))
}

/// Step over a string literal without decoding it (used when it cannot be resolved).
fn skip_plain_string(cur: &mut Cur<'_>, quote: char) {
    let triple = cur.starts(&quote.to_string().repeat(3));
    cur.skip(if triple { 3 } else { 1 });
    while let Some(c) = cur.peek() {
        if c == '\\' && !triple {
            cur.skip(2);
            continue;
        }
        if triple && cur.starts(&quote.to_string().repeat(3)) {
            cur.skip(3);
            return;
        }
        cur.bump();
        if !triple && c == quote {
            return;
        }
    }
}

/// Skip a balanced `(...)`/`[...]`/`{...}` or the rest of a simple argument up to `,` or `)`.
fn skip_arg(cur: &mut Cur<'_>, lang: Lang) {
    let mut depth = 0i32;
    while let Some(c) = cur.peek() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                if depth == 0 {
                    return;
                }
                depth -= 1;
            }
            ',' if depth == 0 => return,
            '"' | '\'' | '`' => {
                if read_string(cur, lang).is_none() {
                    skip_plain_string(cur, c);
                }
                continue;
            }
            _ => {}
        }
        cur.bump();
    }
}

// ------------------------------------------------------------- flag parsing

fn flags_from_text(lang: Lang, text: &str) -> String {
    let mut f = String::new();
    let mut add = |c: char| {
        if !f.contains(c) {
            f.push(c);
        }
    };
    match lang {
        Lang::Js => text.chars().for_each(|c| {
            if matches!(c, 'i' | 'm' | 's' | 'u') {
                add(c)
            }
        }),
        Lang::Python => {
            for tok in text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')) {
                match tok.rsplit('.').next().unwrap_or("") {
                    "I" | "IGNORECASE" => add('i'),
                    "M" | "MULTILINE" => add('m'),
                    "S" | "DOTALL" => add('s'),
                    "X" | "VERBOSE" => add('x'),
                    "A" | "ASCII" => add('a'),
                    _ => {}
                }
            }
        }
        Lang::Java | Lang::Kotlin => {
            for tok in text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')) {
                match tok.rsplit('.').next().unwrap_or("") {
                    "CASE_INSENSITIVE" | "IGNORE_CASE" => add('i'),
                    "MULTILINE" => add('m'),
                    "DOTALL" | "DOT_MATCHES_ALL" => add('s'),
                    "COMMENTS" => add('x'),
                    _ => {}
                }
            }
        }
        Lang::Go | Lang::Rust => {}
    }
    f
}

/// Inline leading flags `(?i)` are left to the pattern parser; nothing to do here.
const JS_CALLS: &[&str] = &["new RegExp(", "RegExp("];
const PY_CALLS: &[&str] = &[
    "compile",
    "match",
    "search",
    "fullmatch",
    "findall",
    "finditer",
    "sub",
    "subn",
    "split",
];
const GO_CALLS: &[&str] = &[
    "regexp.MustCompilePOSIX(",
    "regexp.MustCompile(",
    "regexp.CompilePOSIX(",
    "regexp.Compile(",
    "regexp.Match(",
    "regexp.MatchString(",
];
const RUST_CALLS: &[&str] = &[
    "RegexBuilder::new(",
    "RegexSetBuilder::new(",
    "Regex::new(",
    "bytes::Regex::new(",
];
const KOTLIN_CALLS: &[&str] = &["Pattern.compile(", "Regex(", "Pattern.matches("];
const JAVA_CALLS: &[&str] = &[
    "Pattern.compile(",
    "Pattern.matches(",
    ".replaceAll(",
    ".replaceFirst(",
    ".matches(",
    ".split(",
];

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Extract every regular expression in `src`.
pub fn extract(src: &str, lang: Lang) -> Vec<Item> {
    let chars: Vec<char> = src.chars().collect();
    let mut cur = Cur::new(&chars);
    let mut items = Vec::new();
    let mut pending: Option<Annot> = None;
    let mut prev_sig: Option<char> = None; // previous significant character, for regex-literal context
    let mut prev_word = String::new();

    while let Some(ch) = cur.peek() {
        // ---- comments (with annotation detection)
        let line_comment = match lang {
            Lang::Python => ch == '#',
            _ => ch == '/' && cur.at(1) == Some('/'),
        };
        if line_comment {
            cur.skip(if lang == Lang::Python { 1 } else { 2 });
            let mut text = String::new();
            while let Some(c) = cur.peek() {
                if c == '\n' {
                    break;
                }
                text.push(c);
                cur.bump();
            }
            if let Some(a) = parse_annotation(&text) {
                pending = Some(a);
            }
            continue;
        }
        if ch == '/' && cur.at(1) == Some('*') && lang != Lang::Python {
            cur.skip(2);
            while !cur.starts("*/") && cur.peek().is_some() {
                cur.bump();
            }
            cur.skip(2);
            continue;
        }

        // ---- ordinary string literals (skipped, they are not regexes unless a call takes them)
        let at_string = match lang {
            Lang::Python => {
                let mut k = 0;
                while cur
                    .at(k)
                    .is_some_and(|c| matches!(c.to_ascii_lowercase(), 'r' | 'b' | 'u' | 'f'))
                    && k < 2
                {
                    k += 1;
                }
                matches!(cur.at(k), Some('"') | Some('\''))
                    && (k == 0 || !prev_sig.is_some_and(ident_char))
            }
            Lang::Rust => {
                (ch == 'r'
                    && matches!(cur.at(1), Some('"') | Some('#'))
                    && !prev_sig.is_some_and(ident_char))
                    || ch == '"'
            }
            _ => matches!(ch, '"' | '\'' | '`'),
        };
        if at_string {
            // Rust char literals look like 'a' or '\n' and lifetimes like 'a; skip them cheaply.
            if lang == Lang::Rust && ch == '\'' {
                cur.bump();
                continue;
            }
            let save = (cur.i, cur.line, cur.col);
            if read_string(&mut cur, lang).is_none() {
                (cur.i, cur.line, cur.col) = save;
                cur.bump();
            }
            prev_sig = Some('"');
            prev_word.clear();
            continue;
        }

        // ---- JavaScript regex literal
        if lang == Lang::Js && ch == '/' {
            let regex_ok = match prev_sig {
                None => true,
                Some(c) => {
                    "(,=:[!&|?{};+-*%<>~^".contains(c)
                        || matches!(
                            prev_word.as_str(),
                            "return"
                                | "typeof"
                                | "case"
                                | "in"
                                | "of"
                                | "delete"
                                | "void"
                                | "throw"
                                | "else"
                        )
                }
            };
            if regex_ok {
                let (line, col) = (cur.line, cur.col + 1);
                let save = (cur.i, cur.line, cur.col);
                cur.bump();
                let mut body = String::new();
                let mut in_class = false;
                let mut ok = false;
                while let Some(c) = cur.peek() {
                    if c == '\n' {
                        break;
                    }
                    if c == '\\' {
                        body.push(c);
                        cur.bump();
                        if let Some(n) = cur.bump() {
                            body.push(n);
                        }
                        continue;
                    }
                    if c == '[' {
                        in_class = true;
                    } else if c == ']' {
                        in_class = false;
                    } else if c == '/' && !in_class {
                        cur.bump();
                        ok = true;
                        break;
                    }
                    body.push(c);
                    cur.bump();
                }
                if ok && !body.is_empty() {
                    let mut flags = String::new();
                    while cur.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                        flags.push(cur.bump().unwrap_or(' '));
                    }
                    let a = pending.take().unwrap_or_default();
                    items.push(Item::Found(Found {
                        pattern: body,
                        flags: flags_from_text(lang, &flags),
                        line,
                        col,
                        kind: "literal",
                        via: "/regex/".into(),
                        id: a.id,
                        dialect: a.dialect,
                        mode: a.mode,
                        ignore_reason: a.ignore,
                        ignore_without_reason: a.ignore_bad,
                    }));
                    prev_sig = Some(')');
                    prev_word.clear();
                    continue;
                }
                (cur.i, cur.line, cur.col) = save;
            }
        }

        // ---- call sites
        let before_ok = !prev_sig.is_some_and(ident_char) || prev_word.is_empty();
        let mut matched: Option<(String, usize)> = None; // (via, length of the call prefix)
        let rest_starts = |s: &str| cur.starts(s);
        match lang {
            Lang::Js => {
                for c in JS_CALLS {
                    if rest_starts(c) && before_ok {
                        matched = Some((c.trim_end_matches('(').to_string(), c.chars().count()));
                        break;
                    }
                }
            }
            Lang::Go => {
                for c in GO_CALLS {
                    if rest_starts(c) {
                        matched = Some((c.trim_end_matches('(').to_string(), c.chars().count()));
                        break;
                    }
                }
            }
            Lang::Rust => {
                for c in RUST_CALLS {
                    if rest_starts(c) {
                        matched = Some((c.trim_end_matches('(').to_string(), c.chars().count()));
                        break;
                    }
                }
            }
            Lang::Kotlin => {
                for c in KOTLIN_CALLS {
                    if rest_starts(c) && !prev_sig.is_some_and(ident_char) {
                        matched = Some((c.trim_end_matches('(').to_string(), c.chars().count()));
                        break;
                    }
                }
            }
            Lang::Java => {
                for c in JAVA_CALLS {
                    if rest_starts(c) {
                        matched = Some((c.trim_end_matches('(').to_string(), c.chars().count()));
                        break;
                    }
                }
            }
            Lang::Python => {
                for module in ["re.", "regex."] {
                    if rest_starts(module) && !prev_sig.is_some_and(ident_char) {
                        let after: String = chars[cur.i + module.len()..]
                            .iter()
                            .take_while(|c| ident_char(**c))
                            .collect();
                        let paren =
                            chars.get(cur.i + module.len() + after.chars().count()) == Some(&'(');
                        if PY_CALLS.contains(&after.as_str()) && paren {
                            matched = Some((
                                format!("{module}{after}"),
                                module.len() + after.chars().count() + 1,
                            ));
                        }
                    }
                }
            }
        }
        if let Some((via, len)) = matched {
            cur.skip(len);
            let a = pending.take().unwrap_or_default();
            match resolve_arg(&mut cur, lang) {
                Ok((pattern, line, col)) => {
                    // Optional second argument: flags.
                    let mut flag_text = String::new();
                    cur.ws();
                    if cur.peek() == Some(',') {
                        cur.bump();
                        cur.ws();
                        let start = cur.i;
                        skip_arg(&mut cur, lang);
                        flag_text = chars[start..cur.i].iter().collect();
                    }
                    items.push(Item::Found(Found {
                        pattern,
                        flags: flags_from_text(lang, &flag_text),
                        line,
                        col,
                        kind: "call",
                        via,
                        id: a.id,
                        dialect: a.dialect,
                        mode: a.mode,
                        ignore_reason: a.ignore,
                        ignore_without_reason: a.ignore_bad,
                    }));
                }
                Err((reason, line, col)) => {
                    // Java's .matches/.split/.replaceAll are also common on non-regex receivers, but a
                    // non-literal argument is still a pattern location worth listing.
                    items.push(Item::Unresolved(Unresolved {
                        line,
                        col,
                        via,
                        reason,
                    }));
                    skip_arg(&mut cur, lang);
                }
            }
            prev_sig = Some(')');
            prev_word.clear();
            continue;
        }

        // ---- bookkeeping for the regex-literal heuristic
        if ident_char(ch) {
            if !prev_sig.is_some_and(ident_char) {
                prev_word.clear();
            }
            prev_word.push(ch);
            prev_sig = Some(ch);
        } else if !ch.is_whitespace() {
            prev_sig = Some(ch);
            prev_word.clear();
        }
        cur.bump();
    }
    items
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn found(src: &str, lang: Lang) -> Vec<Found> {
        extract(src, lang)
            .into_iter()
            .filter_map(|i| {
                if let Item::Found(f) = i {
                    Some(f)
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn javascript_literals_and_constructors() {
        let f = found("const a = /ab+c/gi;\nconst b = new RegExp(\"x\\\\d+\", \"i\");\nconst c = x / 2 / y;\nfoo(/[/]x/);", Lang::Js);
        assert_eq!(f.len(), 3, "{f:?}");
        assert_eq!(
            (
                f[0].pattern.as_str(),
                f[0].flags.as_str(),
                f[0].line,
                f[0].col
            ),
            ("ab+c", "i", 1, 12)
        );
        assert_eq!((f[1].pattern.as_str(), f[1].kind), ("x\\d+", "call"));
        assert_eq!(f[1].flags, "i");
        assert_eq!(f[2].pattern, "[/]x"); // slash inside a class does not end the literal
    }

    #[test]
    fn javascript_concatenation_and_unresolved() {
        let items = extract(
            "const r = new RegExp(\"a\" + \"b+\");\nconst s = new RegExp(prefix + \"b\");",
            Lang::Js,
        );
        match (&items[0], &items[1]) {
            (Item::Found(f), Item::Unresolved(u)) => {
                assert_eq!(f.pattern, "ab+");
                assert_eq!((u.line, u.via.as_str()), (2, "new RegExp"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn comments_and_strings_are_not_scanned() {
        let src = "// new RegExp(\"a\")\n/* /x/ */\nconst s = \"/not a regex/\";\nconst t = `new RegExp(\"b\")`;\n";
        assert!(found(src, Lang::Js).is_empty());
        let py = "# re.compile(\"a\")\nx = \"re.compile('b')\"\n";
        assert!(found(py, Lang::Python).is_empty());
    }

    #[test]
    fn python_forms() {
        let src = "import re\nA = re.compile(r\"\\d+\", re.I | re.M)\nB = re.search('a\\\\.b', s)\nC = re.match(\"a\" \"b\", s)\nD = re.sub(pat, 'x', s)\nE = re.compile(rf\"{x}\")\n";
        let items = extract(src, Lang::Python);
        let f = found(src, Lang::Python);
        assert_eq!(f[0].pattern, "\\d+");
        assert_eq!(f[0].flags, "im");
        assert_eq!(f[1].pattern, "a\\.b"); // normal string: two backslashes decode to one
        assert_eq!(f[2].pattern, "ab");
        assert_eq!(
            items
                .iter()
                .filter(|i| matches!(i, Item::Unresolved(_)))
                .count(),
            2
        ); // variable and f-string
    }

    #[test]
    fn go_rust_java() {
        let go = found(
            "re := regexp.MustCompile(`^a+$`)\nr2, _ := regexp.Compile(\"x\\\\d\")",
            Lang::Go,
        );
        assert_eq!(
            (go[0].pattern.as_str(), go[0].line, go[0].col),
            ("^a+$", 1, 27)
        );
        assert_eq!(go[1].pattern, "x\\d");
        let rs = found("let a = Regex::new(r\"\\d+\").unwrap();\nlet b = Regex::new(r#\"a\"b\"#).unwrap();\nlet c = Regex::new(\"\\\\w\").unwrap();", Lang::Rust);
        assert_eq!(
            rs.iter().map(|f| f.pattern.as_str()).collect::<Vec<_>>(),
            vec!["\\d+", "a\"b", "\\w"]
        );
        let java = found("Pattern p = Pattern.compile(\"(a+)+$\", Pattern.CASE_INSENSITIVE);\nboolean m = s.matches(\"\\\\d+\");", Lang::Java);
        assert_eq!(java[0].pattern, "(a+)+$");
        assert_eq!(java[0].flags, "i");
        assert_eq!(java[1].pattern, "\\d+");
    }

    #[test]
    fn annotations_attach_to_the_next_pattern() {
        let src = "// rexact: id=mail dialect=rust mode=full\nlet r = Regex::new(\"a\");\n// rexact: ignore reason=\"bounded input\"\nlet s = Regex::new(\"b\");\n// rexact: ignore\nlet t = Regex::new(\"c\");\nlet u = Regex::new(\"d\");\n";
        let f = found(src, Lang::Rust);
        assert_eq!(
            (
                f[0].id.as_deref(),
                f[0].dialect.as_deref(),
                f[0].mode.as_deref()
            ),
            (Some("mail"), Some("rust"), Some("full"))
        );
        assert_eq!(f[1].ignore_reason.as_deref(), Some("bounded input"));
        assert!(f[2].ignore_without_reason);
        assert!(f[3].id.is_none() && f[3].ignore_reason.is_none());
    }

    #[test]
    fn language_detection() {
        assert_eq!(Lang::from_path(Path::new("a/b.tsx")), Some(Lang::Js));
        assert_eq!(Lang::from_path(Path::new("x.rs")), Some(Lang::Rust));
        assert_eq!(Lang::from_path(Path::new("README.md")), None);
        assert_eq!(Lang::from_name("python"), Some(Lang::Python));
    }

    #[test]
    fn hostile_text_does_not_hang_or_panic() {
        for src in [
            "\"unterminated",
            "/",
            "new RegExp(",
            "re.compile(\"",
            "`",
            "r#\"abc",
            "Pattern.compile(\"\"\"x",
            &"(".repeat(100_000),
            &"\"".repeat(10_001),
        ] {
            for lang in [Lang::Js, Lang::Python, Lang::Go, Lang::Rust, Lang::Java] {
                let _ = extract(src, lang);
            }
        }
    }
}
