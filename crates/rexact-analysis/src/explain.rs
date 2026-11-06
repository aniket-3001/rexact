//! Explanation (FR-C08), derivative trace (FR-C09) and automaton export
//! (FR-C11).

use crate::decide::{prepare, Options};
use crate::display::Witness;
use crate::setexpr::Source;
use rexact_core::charset::CharSet;
use rexact_core::dfa::MinDfa;
use rexact_core::term::NO_CTX;
use rexact_core::{Alphabet, Language};
use rexact_syntax::ast::{Assertion, ClassItem, Node, NodeKind, Shorthand};
use rexact_syntax::error::RexactError;
use rexact_syntax::Pattern;

// ------------------------------------------------------------------ explain

/// One row of the token table.
#[derive(Debug, Clone)]
pub struct Token {
    /// Source text of the construct.
    pub text: String,
    /// Plain-language meaning.
    pub meaning: String,
    /// Nesting depth (0 = top level).
    pub depth: usize,
}

/// Structured explanation of a pattern.
#[derive(Debug, Clone)]
pub struct Explanation {
    /// One-paragraph description.
    pub summary: String,
    /// Constructs in source order.
    pub tokens: Vec<Token>,
    /// Number of states of the minimal automaton.
    pub min_states: usize,
    /// Number of symbol classes of the minimal automaton.
    pub classes: usize,
    /// Alphabet mode used.
    pub alphabet: Alphabet,
}

fn shorthand_text(s: Shorthand) -> &'static str {
    match s {
        Shorthand::Digit => "a digit (\\d)",
        Shorthand::NotDigit => "a non-digit (\\D)",
        Shorthand::Word => "a word character (\\w)",
        Shorthand::NotWord => "a non-word character (\\W)",
        Shorthand::Space => "whitespace (\\s)",
        Shorthand::NotSpace => "non-whitespace (\\S)",
    }
}

fn show_cp(c: u32) -> String {
    match char::from_u32(c) {
        Some(ch) if ch.is_ascii_graphic() => format!("'{ch}'"),
        Some(' ') => "space".to_string(),
        Some('\n') => "newline".to_string(),
        Some('\t') => "tab".to_string(),
        Some('\r') => "carriage return".to_string(),
        _ => format!("U+{c:04X}"),
    }
}

fn class_text(items: &[ClassItem], negated: bool) -> String {
    let parts: Vec<String> = items
        .iter()
        .map(|i| match i {
            ClassItem::Range(a, b) if a == b => show_cp(*a),
            ClassItem::Range(a, b) => format!("{} to {}", show_cp(*a), show_cp(*b)),
            ClassItem::Shorthand(s) => shorthand_text(*s).to_string(),
            ClassItem::Property(p) => format!(
                "{}Unicode property {}",
                if p.negated { "not " } else { "" },
                p.name
            ),
        })
        .collect();
    format!(
        "any character {} {}",
        if negated { "except" } else { "in:" },
        parts.join(", ")
    )
}

fn assertion_text(a: Assertion) -> &'static str {
    match a {
        Assertion::LineStart => "the start of the input (or of a line in multiline mode)",
        Assertion::LineEnd => "the end of the input (or of a line in multiline mode)",
        Assertion::TextStart => "the very start of the input",
        Assertion::TextEnd => "the very end of the input",
        Assertion::WordBoundary => "a word boundary",
        Assertion::NotWordBoundary => "a position that is not a word boundary",
        Assertion::WordStart => "the start of a word",
        Assertion::WordEnd => "the end of a word",
        Assertion::TextEndOptionalNewline => "the end of the input, allowing one final newline",
    }
}

fn plural(n: u64) -> &'static str {
    if n == 1 {
        "time"
    } else {
        "times"
    }
}

fn describe(n: &Node) -> String {
    match &n.kind {
        NodeKind::Empty => "the empty string".into(),
        NodeKind::Literal(c) => format!("the character {}", show_cp(*c)),
        NodeKind::Any => "any single character".into(),
        NodeKind::Class(c) => {
            if c.items.len() == 1 && !c.negated {
                if let ClassItem::Shorthand(s) = &c.items[0] {
                    return shorthand_text(*s).to_string();
                }
            }
            class_text(&c.items, c.negated)
        }
        NodeKind::ClassSet(_) => "a character class built with set operations".into(),
        NodeKind::Concat(v) => v.iter().map(describe).collect::<Vec<_>>().join(", then "),
        NodeKind::Alt(v) => format!(
            "either {}",
            v.iter().map(describe).collect::<Vec<_>>().join(", or ")
        ),
        NodeKind::Repeat {
            node,
            min,
            max,
            greedy,
        } => {
            let how = match (min, max) {
                (0, None) => "zero or more times".to_string(),
                (1, None) => "one or more times".to_string(),
                (0, Some(1)) => "optionally".to_string(),
                (a, None) => format!("at least {a} {}", plural(*a)),
                (a, Some(b)) if a == b => format!("exactly {a} {}", plural(*a)),
                (a, Some(b)) => format!("between {a} and {b} times"),
            };
            format!(
                "({}) {how}{}",
                describe(node),
                if *greedy { "" } else { " (as few as possible)" }
            )
        }
        NodeKind::Group {
            capture: Some(i),
            name,
            node,
        } => {
            format!(
                "capture group {i}{}: {}",
                name.as_ref()
                    .map(|n| format!(" \"{n}\""))
                    .unwrap_or_default(),
                describe(node)
            )
        }
        NodeKind::Group { node, .. } => describe(node),
        NodeKind::FlagGroup { node, .. } => format!("{} (under changed flags)", describe(node)),
        NodeKind::Assert(a) => format!("a position at {}", assertion_text(*a)),
        NodeKind::Look {
            ahead,
            negate,
            node,
        } => format!(
            "a check that {} {}{}",
            if *ahead {
                "what follows"
            } else {
                "what precedes"
            },
            if *negate {
                "does not match "
            } else {
                "matches "
            },
            describe(node)
        ),
    }
}

fn walk(n: &Node, src: &[char], depth: usize, out: &mut Vec<Token>) {
    let text: String = src
        .get(n.span.start..n.span.end.min(src.len()))
        .unwrap_or(&[])
        .iter()
        .collect();
    let structural = matches!(
        n.kind,
        NodeKind::Concat(_) | NodeKind::Alt(_) | NodeKind::Empty
    );
    if !structural && !text.is_empty() {
        out.push(Token {
            text,
            meaning: describe(n),
            depth,
        });
    }
    let next = if structural { depth } else { depth + 1 };
    match &n.kind {
        NodeKind::Concat(v) | NodeKind::Alt(v) => v.iter().for_each(|x| walk(x, src, next, out)),
        NodeKind::Repeat { node, .. }
        | NodeKind::Group { node, .. }
        | NodeKind::FlagGroup { node, .. }
        | NodeKind::Look { node, .. } => walk(node, src, next, out),
        _ => {}
    }
}

/// Explain a pattern in plain language, with a token table and automaton statistics.
pub fn explain(p: &Pattern, opt: &Options) -> Result<Explanation, RexactError> {
    let mut lang = Language::compile(p, opt.alphabet, opt.mode, &opt.limits)?;
    let m = lang.minimal()?;
    let src: Vec<char> = p.source.chars().collect();
    let mut tokens = Vec::new();
    walk(&p.ast, &src, 0, &mut tokens);
    let mode = match opt.mode {
        rexact_core::Mode::Full => "the whole input must match",
        rexact_core::Mode::Search => "the pattern may match anywhere in the input",
    };
    Ok(Explanation {
        summary: format!("Matches {} ({mode}).", describe(&p.ast)),
        tokens,
        min_states: m.num_states(),
        classes: m.num_classes(),
        alphabet: lang.alphabet(),
    })
}

// -------------------------------------------------------------------- trace

/// One step of a derivative trace.
#[derive(Debug, Clone)]
pub struct Step {
    /// Symbol consumed.
    pub symbol: u32,
    /// Remaining language after this symbol, in the interchange format (shortened).
    pub residual: String,
    /// True when no continuation can ever match.
    pub dead: bool,
    /// True when the input so far would be accepted if it ended here.
    pub accepting: bool,
}

/// Result of tracing one input.
#[derive(Debug, Clone)]
pub struct Trace {
    /// Steps taken (stops at the first dead state).
    pub steps: Vec<Step>,
    /// Whether the whole input is accepted.
    pub accepted: bool,
    /// Index (0-based) of the symbol at which matching became impossible.
    pub failed_at: Option<usize>,
    /// Alphabet mode.
    pub alphabet: Alphabet,
    /// The input as symbols.
    pub input: Witness,
}

/// Trace the derivatives of `src` along `input` (FR-C09).
pub fn trace(src: &dyn Source, input: &str, opt: &Options) -> Result<Trace, RexactError> {
    let mut prep = prepare(&[src], opt)?;
    let alphabet = prep.alphabet;
    let symbols = alphabet.encode(input);
    let mut t = prep.roots[0];
    let mut ctx = if prep.store.ctx_dep(t) {
        prep.store.ctx_start()
    } else {
        NO_CTX
    };
    let mut steps = Vec::new();
    let mut failed_at = None;
    for (i, &c) in symbols.iter().enumerate() {
        let d = prep.store.deriv_in(t, c, ctx);
        ctx = if prep.store.ctx_dep(d) {
            prep.store.advance_ctx(ctx, c)
        } else {
            NO_CTX
        };
        t = d;
        let dead = t == prep.store.empty();
        let mut residual = prep.store.to_spec(t);
        if residual.chars().count() > 90 {
            residual = residual.chars().take(87).collect::<String>() + "...";
        }
        steps.push(Step {
            symbol: c,
            residual,
            dead,
            accepting: prep.store.accepting(t, ctx),
        });
        if dead {
            failed_at = Some(i);
            break;
        }
    }
    let accepted = failed_at.is_none() && prep.store.accepting(t, ctx);
    Ok(Trace {
        steps,
        accepted,
        failed_at,
        alphabet,
        input: Witness::new(symbols, alphabet),
    })
}

// ------------------------------------------------------------------- export

/// Output formats of FR-C11.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    /// Graphviz.
    Dot,
    /// Mermaid state diagram.
    Mermaid,
    /// JSON.
    Json,
    /// Self-contained SVG.
    Svg,
}

fn label(set: &CharSet) -> String {
    let parts: Vec<String> = set
        .ranges()
        .iter()
        .take(6)
        .map(|&(a, b)| {
            if a == b {
                show_cp(a)
            } else {
                format!("{}-{}", show_cp(a), show_cp(b))
            }
        })
        .collect();
    let more = if set.ranges().len() > 6 {
        format!(",+{} more", set.ranges().len() - 6)
    } else {
        String::new()
    };
    format!("{}{more}", parts.join(","))
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Edges grouped per (from, to) with merged labels, dead state omitted.
fn edges(m: &MinDfa, shown: usize) -> Vec<(usize, usize, String)> {
    let dead = (0..m.num_states())
        .find(|&s| !m.is_accepting(s) && (0..m.num_classes()).all(|c| m.next(s, c) == s));
    let mut out = Vec::new();
    for s in 0..shown {
        let mut by_target: Vec<(usize, Vec<String>)> = Vec::new();
        for (c, set) in m.classes().iter().enumerate() {
            let t = m.next(s, c);
            if Some(t) == dead || t >= shown {
                continue;
            }
            match by_target.iter_mut().find(|(x, _)| *x == t) {
                Some((_, l)) => l.push(label(set)),
                None => by_target.push((t, vec![label(set)])),
            }
        }
        for (t, l) in by_target {
            out.push((s, t, l.join("|")));
        }
    }
    out
}

/// Render the automaton, showing at most `cap` states. Returns the text and a
/// truncation note when states were left out.
pub fn export(m: &MinDfa, format: Export, cap: usize) -> (String, Option<String>) {
    let n = m.num_states();
    let shown = n.min(cap.max(1));
    let note = (shown < n).then(|| format!("picture truncated: showing {shown} of {n} states"));
    let es = edges(m, shown);
    let text = match format {
        Export::Dot => {
            let mut s = String::from("digraph rexact {\n  rankdir=LR;\n  node [shape=circle];\n  start [shape=point];\n  start -> s0;\n");
            for i in 0..shown {
                if m.is_accepting(i) {
                    s.push_str(&format!("  s{i} [shape=doublecircle];\n"));
                }
            }
            for (a, b, l) in &es {
                s.push_str(&format!("  s{a} -> s{b} [label=\"{}\"];\n", esc(l)));
            }
            if let Some(n) = &note {
                s.push_str(&format!("  // {n}\n"));
            }
            s.push_str("}\n");
            s
        }
        Export::Mermaid => {
            let mut s = String::from("stateDiagram-v2\n  direction LR\n  [*] --> s0\n");
            for (a, b, l) in &es {
                s.push_str(&format!("  s{a} --> s{b}: {}\n", l.replace(':', "#58;")));
            }
            for i in 0..shown {
                if m.is_accepting(i) {
                    s.push_str(&format!("  s{i} --> [*]\n"));
                }
            }
            if let Some(n) = &note {
                s.push_str(&format!("  %% {n}\n"));
            }
            s
        }
        Export::Json => {
            let states: Vec<String> = (0..shown)
                .map(|i| format!("{{\"id\":{i},\"accepting\":{}}}", m.is_accepting(i)))
                .collect();
            let trans: Vec<String> = es
                .iter()
                .map(|(a, b, l)| format!("{{\"from\":{a},\"to\":{b},\"label\":\"{}\"}}", esc(l)))
                .collect();
            format!(
                "{{\"states\":[{}],\"start\":0,\"transitions\":[{}],\"total_states\":{n},\"classes\":{},\"truncated\":{}}}\n",
                states.join(","),
                trans.join(","),
                m.num_classes(),
                note.is_some()
            )
        }
        Export::Svg => svg(m, shown, &es, note.as_deref()),
    };
    (text, note)
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn svg(m: &MinDfa, shown: usize, es: &[(usize, usize, String)], note: Option<&str>) -> String {
    let r = (shown as f64 * 22.0).max(90.0);
    let (w, h) = (2.0 * r + 160.0, 2.0 * r + 120.0);
    let pos = |i: usize| {
        let a = std::f64::consts::TAU * i as f64 / shown as f64 - std::f64::consts::FRAC_PI_2;
        (w / 2.0 + r * a.cos(), h / 2.0 + r * a.sin())
    };
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\" role=\"img\" aria-label=\"Automaton with {shown} states\">\n<defs><marker id=\"a\" markerWidth=\"8\" markerHeight=\"8\" refX=\"7\" refY=\"4\" orient=\"auto\"><path d=\"M0,0 L8,4 L0,8 z\" fill=\"#333\"/></marker></defs>\n"
    );
    for (a, b, l) in es {
        let (x1, y1) = pos(*a);
        let (x2, y2) = pos(*b);
        if a == b {
            s.push_str(&format!(
                "<path d=\"M{:.1},{:.1} c-18,-34 18,-34 0,0\" fill=\"none\" stroke=\"#333\" marker-end=\"url(#a)\"/><text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" text-anchor=\"middle\">{}</text>\n",
                x1,
                y1 - 14.0,
                x1,
                y1 - 40.0,
                xml(l)
            ));
        } else {
            let (mx, my) = (
                (x1 + x2) / 2.0 + (y2 - y1) * 0.12,
                (y1 + y2) / 2.0 - (x2 - x1) * 0.12,
            );
            s.push_str(&format!(
                "<path d=\"M{x1:.1},{y1:.1} Q{mx:.1},{my:.1} {x2:.1},{y2:.1}\" fill=\"none\" stroke=\"#333\" marker-end=\"url(#a)\"/><text x=\"{mx:.1}\" y=\"{my:.1}\" font-size=\"10\" text-anchor=\"middle\">{}</text>\n",
                xml(l)
            ));
        }
    }
    for i in 0..shown {
        let (x, y) = pos(i);
        s.push_str(&format!(
            "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"14\" fill=\"#fff\" stroke=\"#000\"/>"
        ));
        if m.is_accepting(i) {
            s.push_str(&format!(
                "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"10\" fill=\"none\" stroke=\"#000\"/>"
            ));
        }
        s.push_str(&format!(
            "<text x=\"{x:.1}\" y=\"{:.1}\" font-size=\"11\" text-anchor=\"middle\">{i}</text>\n",
            y + 4.0
        ));
    }
    if let Some(n) = note {
        s.push_str(&format!(
            "<text x=\"10\" y=\"{:.0}\" font-size=\"11\" fill=\"#a00\">{}</text>\n",
            h - 8.0,
            xml(n)
        ));
    }
    s.push_str("</svg>\n");
    s
}
