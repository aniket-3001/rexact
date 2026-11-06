//! Lint (FR-A14): dialect pitfalls that do not change the language but are
//! very likely mistakes or traps. Rules are listed in [`RULES`]; each finding
//! carries the rule id, the source span and a suggested fix.

use rexact_syntax::ast::{ClassItem, Node, NodeKind};
use rexact_syntax::Pattern;

/// A lint rule: id and one-line description.
pub const RULES: &[(&str, &str)] = &[
    (
        "LNT-001",
        "an unescaped dot between literal characters often meant a literal dot",
    ),
    (
        "LNT-002",
        "a range such as [A-z] spans characters outside the letters",
    ),
    (
        "LNT-003",
        "a pipe inside a character class is a literal pipe, not alternation",
    ),
    (
        "LNT-004",
        "a character class with one member can be written without brackets",
    ),
    (
        "LNT-005",
        "a non-capturing group around a single item is redundant",
    ),
    (
        "LNT-006",
        "a repeated group whose body can repeat (e.g. (a*)*) is redundant and risks slow matching",
    ),
    (
        "LNT-007",
        "an empty alternative makes the whole group optional",
    ),
    ("LNT-008", "a character appears twice in a class"),
    ("LNT-009", "an empty capturing group captures nothing"),
];

/// One finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Rule id.
    pub rule: &'static str,
    /// Start offset (scalar values) in the pattern.
    pub start: usize,
    /// End offset.
    pub end: usize,
    /// What is wrong and what to do.
    pub message: String,
}

fn push(out: &mut Vec<Finding>, rule: &'static str, n: &Node, message: &str) {
    out.push(Finding {
        rule,
        start: n.span.start,
        end: n.span.end,
        message: message.to_string(),
    });
}

fn can_repeat(n: &Node) -> bool {
    match &n.kind {
        NodeKind::Repeat { max, .. } => max.map_or(true, |m| m > 1),
        NodeKind::Group { node, .. } | NodeKind::FlagGroup { node, .. } => can_repeat(node),
        NodeKind::Concat(v) => v.len() == 1 && can_repeat(&v[0]),
        _ => false,
    }
}

fn walk(n: &Node, src: &[char], out: &mut Vec<Finding>) {
    match &n.kind {
        NodeKind::Concat(v) => {
            for w in v.windows(3) {
                if matches!(w[1].kind, NodeKind::Any)
                    && matches!(w[0].kind, NodeKind::Literal(_) | NodeKind::Class(_))
                    && matches!(w[2].kind, NodeKind::Literal(_) | NodeKind::Class(_))
                {
                    push(
                        out,
                        "LNT-001",
                        &w[1],
                        "unescaped '.' matches any character; write \\. if a literal dot was meant",
                    );
                }
            }
            v.iter().for_each(|x| walk(x, src, out));
        }
        NodeKind::Alt(v) => {
            if v.iter().any(|x| matches!(x.kind, NodeKind::Empty)) {
                push(out, "LNT-007", n, "an empty alternative matches the empty string; use '?' on the group if intended");
            }
            v.iter().for_each(|x| walk(x, src, out));
        }
        NodeKind::Class(c) => {
            let ranges: Vec<(u32, u32)> = c
                .items
                .iter()
                .filter_map(|i| {
                    if let ClassItem::Range(a, b) = i {
                        Some((*a, *b))
                    } else {
                        None
                    }
                })
                .collect();
            for &(a, b) in &ranges {
                if a == 'A' as u32 && b == 'z' as u32 {
                    push(
                        out,
                        "LNT-002",
                        n,
                        "[A-z] also matches [ \\ ] ^ _ `; write [A-Za-z]",
                    );
                } else if a < b
                    && ((a >= 'A' as u32 && a <= 'Z' as u32 && b > 'Z' as u32 && b < 'a' as u32)
                        || (a >= '0' as u32
                            && a <= '9' as u32
                            && b > '9' as u32
                            && b <= 'Z' as u32))
                {
                    push(
                        out,
                        "LNT-002",
                        n,
                        "this range crosses character groups; check its end points",
                    );
                }
            }
            let text: String = src
                .get(n.span.start..n.span.end.min(src.len()))
                .unwrap_or(&[])
                .iter()
                .collect();
            if text.contains('|') && !text.contains("\\|") {
                push(
                    out,
                    "LNT-003",
                    n,
                    "'|' inside [...] is a literal pipe; alternation needs a group",
                );
            }
            if c.items.len() == 1
                && !c.negated
                && matches!(c.items[0], ClassItem::Range(a, b) if a == b)
            {
                push(
                    out,
                    "LNT-004",
                    n,
                    "a class with a single character can be written without brackets",
                );
            }
            let mut seen: Vec<u32> = Vec::new();
            for &(a, b) in &ranges {
                if a == b {
                    if seen.contains(&a) {
                        push(
                            out,
                            "LNT-008",
                            n,
                            "a character is listed twice in this class",
                        );
                        break;
                    }
                    seen.push(a);
                }
            }
        }
        NodeKind::Group { capture, node, .. } => {
            if capture.is_none()
                && !matches!(node.kind, NodeKind::Alt(_) | NodeKind::Concat(_))
                && !matches!(node.kind, NodeKind::Empty)
            {
                // A (?:x) directly followed by a quantifier is not redundant for Concat/Alt, but is for a single atom.
                if matches!(
                    node.kind,
                    NodeKind::Literal(_) | NodeKind::Class(_) | NodeKind::Any
                ) {
                    push(
                        out,
                        "LNT-005",
                        n,
                        "the group around a single item can be removed",
                    );
                }
            }
            if capture.is_some() && matches!(node.kind, NodeKind::Empty) {
                push(
                    out,
                    "LNT-009",
                    n,
                    "an empty group matches the empty string and captures nothing useful",
                );
            }
            walk(node, src, out);
        }
        NodeKind::Repeat { node, max, .. } => {
            if max.map_or(true, |m| m > 1) && can_repeat(node) {
                push(out, "LNT-006", n, "the inner repetition already covers the outer one; nested quantifiers can cause very slow matching");
            }
            walk(node, src, out);
        }
        NodeKind::FlagGroup { node, .. } | NodeKind::Look { node, .. } => walk(node, src, out),
        _ => {}
    }
}

/// Lint a parsed pattern.
pub fn lint(p: &Pattern) -> Vec<Finding> {
    let src: Vec<char> = p.source.chars().collect();
    let mut out = Vec::new();
    walk(&p.ast, &src, &mut out);
    out.sort_by_key(|f| (f.start, f.rule));
    out.dedup();
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use rexact_syntax::{Dialect, Flags};

    fn rules(p: &str) -> Vec<&'static str> {
        lint(&Pattern::parse(p, Dialect::Ecma, Flags::none()).unwrap())
            .iter()
            .map(|f| f.rule)
            .collect()
    }

    #[test]
    fn each_rule_fires_on_its_trap_and_stays_quiet_on_clean_patterns() {
        assert_eq!(rules("1.5"), vec!["LNT-001"]);
        assert_eq!(rules("[A-z]"), vec!["LNT-002"]);
        assert_eq!(rules("[a|b]"), vec!["LNT-003"]);
        assert_eq!(rules("[a]"), vec!["LNT-004"]);
        assert_eq!(rules("(?:a)b"), vec!["LNT-005"]);
        assert_eq!(rules("(a*)*"), vec!["LNT-006"]);
        assert_eq!(rules("(a|)"), vec!["LNT-007"]);
        assert_eq!(rules("[aba]"), vec!["LNT-008"]);
        assert_eq!(rules("()"), vec!["LNT-009"]);
        for clean in ["a\\.b", "[A-Za-z]+", "(?:ab)+", "(a|b)*", "^[a-z]+$"] {
            assert!(rules(clean).is_empty(), "{clean}: {:?}", rules(clean));
        }
    }
}
