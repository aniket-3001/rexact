//! Kotlin extraction.

#![allow(clippy::unwrap_used, clippy::panic)]

use rexact_extract::{extract, Found, Item, Lang};
use std::path::Path;

#[test]
fn kotlin_forms() {
    let src = r##"val a = Regex("(a+)+$")
val b = Regex("""\d+\s""", RegexOption.IGNORE_CASE)
val c = Pattern.compile("x\\$y")
val d = Regex("a$name")
val e = Regex("a${n}")
// Regex("no")
"##;
    let items = extract(src, Lang::Kotlin);
    let found: Vec<&Found> = items
        .iter()
        .filter_map(|i| {
            if let Item::Found(f) = i {
                Some(f)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(found.len(), 3, "{items:?}");
    assert_eq!(found[0].pattern, "(a+)+$");
    assert_eq!(found[1].pattern, r"\d+\s");
    assert_eq!(found[1].flags, "i");
    assert_eq!(found[2].pattern, r"x\$y");
    assert_eq!(
        items
            .iter()
            .filter(|i| matches!(i, Item::Unresolved(_)))
            .count(),
        2
    );
    assert_eq!(Lang::from_path(Path::new("A.kt")), Some(Lang::Kotlin));
    assert_eq!(Lang::Kotlin.dialect(), "java");
}
