//! Seeded random-input robustness test (NFR-R): no panic, always valid JSON,
//! every dialect, every function, with hostile pieces mixed in.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a>(&mut self, v: &[&'a str]) -> &'a str {
        v[(self.next() % v.len() as u64) as usize]
    }
}

const PIECES: &[&str] = &[
    "a",
    "b",
    "c",
    ".",
    "*",
    "+",
    "?",
    "|",
    "(",
    ")",
    "(?:",
    "(?=",
    "(?!",
    "(?<=",
    "(?<!",
    "[",
    "]",
    "[^",
    "-",
    "^",
    "$",
    "\\b",
    "\\B",
    "\\d",
    "\\w",
    "\\s",
    "\\1",
    "\\p{L}",
    "\\u{1F600}",
    "{2}",
    "{1,3}",
    "{0,}",
    "{1000}",
    "\\",
    "é",
    "😀",
    "(?i)",
    "(?s)",
    "\n",
    "\0",
    "[a-z]",
    "[[:alpha:]]",
    "(?<n>x)",
    "\\k<n>",
    "(?>x)",
    "x*+",
    "\\X",
    "\\R",
];

fn big<F: FnOnce() + Send + 'static>(f: F) {
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn random_patterns_never_panic_and_always_return_json() {
    big(random_body);
}

fn random_body() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let dialects = ["ecma", "python", "go", "rust", "pcre2"];
    let fns = ["equiv", "compare", "redos", "lint"];
    let mut ok = 0;
    for i in 0..1500 {
        let mk = |rng: &mut Rng| -> String {
            let n = 1 + rng.next() % 9;
            (0..n).map(|_| rng.pick(PIECES)).collect()
        };
        let (a, b) = (mk(&mut rng), mk(&mut rng));
        let req = serde_json::json!({
            "fn": fns[i % fns.len()],
            "dialect": dialects[(rng.next() % 5) as usize],
            "mode": if rng.next() % 2 == 0 { "full" } else { "search" },
            "a": a, "b": b,
        });
        let out = rexact_api::call(&req.to_string());
        let v: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {req} -> {out}"));
        assert!(
            v.get("error").is_some() || v.get("verdict").is_some(),
            "{req} -> {out}"
        );
        if v.get("error").is_none() {
            ok += 1;
        }
    }
    assert!(
        ok > 100,
        "too few patterns were valid ({ok}); the generator is not exercising analyses"
    );
}

#[test]
fn hostile_sizes_are_bounded() {
    big(hostile_body);
}

fn hostile_body() {
    let deep = format!("{}a{}", "(".repeat(100_000), ")".repeat(100_000));
    let r = rexact_api::call(&serde_json::json!({"fn": "equiv", "a": deep, "b": "a"}).to_string());
    assert!(r.contains("RX-L006"), "{r}");
    let r = rexact_api::call(
        &serde_json::json!({"fn": "equiv", "a": "(a{1000}){1000}", "b": "a"}).to_string(),
    );
    assert!(
        r.contains("RX-L004") || r.contains("UNKNOWN") || r.contains("NOT_EQUIVALENT"),
        "{r}"
    );
    let r =
        rexact_api::call(&serde_json::json!({"fn": "redos", "a": "(".repeat(50_000)}).to_string());
    assert!(r.contains("error"), "{r}");
}
