//! `rexact review` and `rexact scan` on synthetic repositories (AC-28..AC-34).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

fn rexact_in(dir: &Path, args: &[&str]) -> Out {
    let o = Command::new(env!("CARGO_BIN_EXE_rexact"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("spawn");
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).to_string(),
        stderr: String::from_utf8_lossy(&o.stderr).to_string(),
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rexact_rev_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .expect("git");
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

fn commit(dir: &Path, file: &str, text: &str, msg: &str) {
    let p = dir.join(file);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, text).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", msg]);
}

fn have_git() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}

fn repo(name: &str) -> PathBuf {
    let d = scratch(name);
    git(&d, &["init", "-q", "-b", "main"]);
    d
}

#[test]
fn ac28_equivalent_rewrite_has_no_example() {
    if !have_git() {
        return;
    }
    let d = repo("eq");
    commit(&d, "a.js", "const r = /^[0-9]+$/;\n", "one");
    commit(&d, "a.js", "const r = /^\\d+$/;\n", "two");
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD", "--format", "json"]);
    let v: Value =
        serde_json::from_str(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}{}", o.stdout, o.stderr));
    let f = &v["evidence"]["findings"][0];
    assert_eq!(f["class"], "EQUIVALENT", "{v}");
    assert_eq!(f["detail"].as_array().unwrap().len(), 0);
    assert_eq!(o.code, 0);
}

#[test]
fn ac29_widening_has_example_and_policy_can_forbid_it() {
    if !have_git() {
        return;
    }
    let d = repo("widen");
    commit(
        &d,
        "m.py",
        "import re\nR = re.compile(r\"^[a-z]+$\")\n",
        "one",
    );
    commit(
        &d,
        "m.py",
        "import re\nR = re.compile(r\"^[a-zA-Z]+$\")\n",
        "two",
    );
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD"]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(
        o.stdout.contains("WIDENED") && o.stdout.contains("example now matched: \"A\""),
        "{}",
        o.stdout
    );
    fs::write(
        d.join("p.toml"),
        "[review]\nallow = [\"EQUIVALENT\", \"NARROWED\"]\n",
    )
    .unwrap();
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD", "--policy", "p.toml"]);
    assert_eq!(o.code, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("VIOLATION"), "{}", o.stdout);
}

#[test]
fn narrowed_and_different_changes() {
    if !have_git() {
        return;
    }
    let d = repo("narrow");
    commit(&d, "x.go", "package x\nvar a = regexp.MustCompile(`^[a-zA-Z]+$`)\nvar b = regexp.MustCompile(`^a+$`)\n", "one");
    commit(
        &d,
        "x.go",
        "package x\nvar a = regexp.MustCompile(`^[a-z]+$`)\nvar b = regexp.MustCompile(`^b+$`)\n",
        "two",
    );
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD"]);
    assert!(
        o.stdout.contains("NARROWED") && o.stdout.contains("example no longer matched: \"A\""),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("DIFFERENT"), "{}", o.stdout);
}

#[test]
fn ac30_new_risk_with_attack_and_sarif_location() {
    if !have_git() {
        return;
    }
    let d = repo("risk");
    commit(&d, "src/v.js", "// nothing\nconst ok = /^a+$/;\n", "one");
    commit(
        &d,
        "src/v.js",
        "// nothing\nconst ok = /^a+$/;\n\nconst bad = /(a+)+$/;\n",
        "two",
    );
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD"]);
    assert_eq!(o.code, 1, "{}{}", o.stdout, o.stderr);
    assert!(
        o.stdout.contains("NEW_RISK") && o.stdout.contains("attack:"),
        "{}",
        o.stdout
    );
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD", "--format", "sarif"]);
    let v: Value = serde_json::from_str(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", o.stdout));
    assert_eq!(v["version"], "2.1.0");
    let r = &v["runs"][0]["results"][0];
    assert_eq!(r["ruleId"], "RXR-007");
    assert_eq!(
        r["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "src/v.js"
    );
    assert_eq!(
        r["locations"][0]["physicalLocation"]["region"]["startLine"],
        4
    );
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD", "--format", "markdown"]);
    assert!(
        o.stdout.contains("| NEW_RISK |") && o.stdout.contains("`src/v.js:4`"),
        "{}",
        o.stdout
    );
}

#[test]
fn ac31_fixing_a_vulnerable_pattern() {
    if !have_git() {
        return;
    }
    let d = repo("fix");
    commit(&d, "f.js", "const r = /(a+)+$/;\n", "one");
    commit(&d, "f.js", "const r = /a+$/;\n", "two");
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD"]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(
        o.stdout.contains("FIXED_RISK") && o.stdout.contains("EXPONENTIAL"),
        "{}",
        o.stdout
    );
}

#[test]
fn added_and_removed_patterns() {
    if !have_git() {
        return;
    }
    let d = repo("addrem");
    commit(
        &d,
        "a.rs",
        "fn f() { let _ = Regex::new(\"^x$\"); }\n",
        "one",
    );
    commit(
        &d,
        "a.rs",
        "fn f() { let _ = Regex::new(\"^y+$\"); let _ = Regex::new(\"^z$\"); }\n",
        "two",
    );
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD"]);
    assert!(o.stdout.contains("ADDED"), "{}", o.stdout);
    fs::remove_file(d.join("a.rs")).unwrap();
    git(&d, &["add", "-A"]);
    git(&d, &["commit", "-q", "-m", "rm"]);
    let o = rexact_in(&d, &["review", "HEAD~1", "HEAD"]);
    assert!(o.stdout.contains("REMOVED"), "{}", o.stdout);
}

#[test]
fn ac32_variable_patterns_are_listed_unresolved() {
    let d = scratch("unres");
    fs::write(
        d.join("a.js"),
        "const r = new RegExp(prefix + \"b\");\nconst s = /ok+/;\n",
    )
    .unwrap();
    let o = rexact_in(&d, &["scan", "."]);
    assert!(
        o.stdout.contains("a.js:1:") && o.stdout.contains("UNRESOLVED"),
        "{}",
        o.stdout
    );
    assert_eq!(o.code, 0);
    let o = rexact_in(&d, &["scan", ".", "--format", "sarif"]);
    let v: Value = serde_json::from_str(&o.stdout).unwrap();
    assert_eq!(v["runs"][0]["results"][0]["ruleId"], "RXR-003");
}

#[test]
fn ac33_ignore_without_reason_is_a_configuration_error() {
    let d = scratch("cfg");
    fs::write(d.join("a.js"), "const s = /ok+/;\n").unwrap();
    fs::write(d.join("rexact.toml"), "[[ignore]]\npath = \"vendor/**\"\n").unwrap();
    let o = rexact_in(&d, &["scan", "."]);
    assert_eq!(o.code, 3, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("RX-C002"), "{}", o.stderr);
    // The same rule for source annotations.
    fs::remove_file(d.join("rexact.toml")).unwrap();
    fs::write(d.join("b.js"), "// rexact: ignore\nconst t = /(a+)+$/;\n").unwrap();
    let o = rexact_in(&d, &["scan", "."]);
    assert_eq!(o.code, 3);
    assert!(o.stderr.contains("RX-C002"), "{}", o.stderr);
    fs::write(d.join("rexact.toml"), "[review]\nunknown = 1\n").unwrap();
    assert!(rexact_in(&d, &["scan", "."]).stderr.contains("RX-C003"));
}

#[test]
fn ignores_with_reasons_are_honoured_and_listed() {
    let d = scratch("ign");
    fs::create_dir_all(d.join("vendor")).unwrap();
    fs::write(d.join("vendor/v.js"), "const t = /(a+)+$/;\n").unwrap();
    fs::write(
        d.join("a.js"),
        "// rexact: ignore reason=\"input is capped\"\nconst t = /(a+)+$/;\n",
    )
    .unwrap();
    fs::write(
        d.join("rexact.toml"),
        "[[ignore]]\npath = \"vendor/**\"\nreason = \"third party\"\n",
    )
    .unwrap();
    let o = rexact_in(&d, &["scan", "."]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(
        o.stdout.contains("reason: third party") && o.stdout.contains("reason: input is capped"),
        "{}",
        o.stdout
    );
}

#[test]
fn ac34_scan_finds_every_language_with_positions() {
    let d = scratch("langs");
    fs::write(d.join("a.js"), "const a = /(a+)+$/;\n").unwrap();
    fs::write(d.join("b.ts"), "const b = new RegExp(\"(b+)+$\");\n").unwrap();
    fs::write(d.join("c.py"), "import re\nc = re.compile(r\"(c+)+$\")\n").unwrap();
    fs::write(
        d.join("d.go"),
        "package d\nvar d = regexp.MustCompile(`(d+)+$`)\n",
    )
    .unwrap();
    fs::write(
        d.join("e.rs"),
        "fn e() { let _ = Regex::new(r\"(e+)+$\"); }\n",
    )
    .unwrap();
    fs::write(
        d.join("F.java"),
        "class F { Pattern p = Pattern.compile(\"(f+)+$\"); }\n",
    )
    .unwrap();
    fs::write(d.join("note.txt"), "/(g+)+$/\n").unwrap();
    let o = rexact_in(&d, &["scan", ".", "--format", "json"]);
    let v: Value =
        serde_json::from_str(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}{}", o.stdout, o.stderr));
    assert_eq!(v["result_detail"]["patterns"], 6, "{v}");
    // Go and Rust engines are linear-time; the other four are exponential, each at the right place.
    let f = v["evidence"]["findings"].as_array().unwrap();
    let at = |p: &str| {
        f.iter()
            .find(|x| x["path"] == p)
            .map(|x| (x["line"].as_u64().unwrap(), x["column"].as_u64().unwrap()))
    };
    assert_eq!(at("a.js"), Some((1, 12)));
    assert_eq!(at("b.ts"), Some((1, 23)));
    assert_eq!(at("c.py"), Some((2, 18)));
    assert_eq!(at("F.java"), Some((1, 40)));
    assert_eq!(at("d.go"), None);
    assert_eq!(at("e.rs"), None);
    assert_eq!(f.len(), 4);
    assert_eq!(v["verdict"], "refuted"); // exponential exceeds the default policy
    assert_eq!(o.code, 1);
    // Exponential patterns exceed the default policy; the stricter and looser ones behave accordingly.
    fs::write(
        d.join("loose.toml"),
        "[review]\nmax_class = \"EXPONENTIAL\"\n",
    )
    .unwrap();
    assert_eq!(
        rexact_in(&d, &["scan", ".", "--policy", "loose.toml"]).code,
        0
    );
}

#[test]
fn review_between_directories_and_files() {
    let d = scratch("dirs");
    fs::create_dir_all(d.join("old")).unwrap();
    fs::create_dir_all(d.join("new")).unwrap();
    fs::write(d.join("old/a.py"), "import re\nr = re.compile(r\"^a+$\")\n").unwrap();
    fs::write(d.join("new/a.py"), "import re\nr = re.compile(r\"^a*$\")\n").unwrap();
    let o = rexact_in(&d, &["review", "old", "new"]);
    assert!(
        o.stdout.contains("WIDENED") && o.stdout.contains("example now matched: \"\""),
        "{}",
        o.stdout
    );
    let o = rexact_in(&d, &["review", "old/a.py", "new/a.py"]);
    assert!(o.stdout.contains("WIDENED"), "{}", o.stdout);
}

#[test]
fn annotations_pair_patterns_across_big_rewrites() {
    let d = scratch("pair");
    fs::create_dir_all(d.join("old")).unwrap();
    fs::create_dir_all(d.join("new")).unwrap();
    fs::write(
        d.join("old/a.js"),
        "// rexact: id=mail\nconst r = /^[a-z]+$/;\n",
    )
    .unwrap();
    fs::write(
        d.join("new/b.js"),
        "// rexact: id=mail\nconst q = /^(?:[a-z]|[0-9])+@x$/;\n",
    )
    .unwrap();
    let o = rexact_in(&d, &["review", "old", "new"]);
    assert!(
        o.stdout.contains("DIFFERENT") && !o.stdout.contains("ADDED"),
        "{}",
        o.stdout
    );
}

#[test]
fn ac_i003_unknown_revision_and_not_a_repository() {
    if !have_git() {
        return;
    }
    let d = repo("rev");
    commit(&d, "a.js", "const r = /a/;\n", "one");
    let o = rexact_in(&d, &["review", "nosuchrev", "HEAD"]);
    assert_eq!(o.code, 6, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("RX-I003"), "{}", o.stderr);
    let plain = scratch("norepo");
    let o = rexact_in(&plain, &["review", "main", "HEAD"]);
    assert_eq!(o.code, 6);
    assert!(o.stderr.contains("RX-I003"), "{}", o.stderr);
}

#[test]
fn scanning_an_unknown_file_type_is_rx_i005() {
    let d = scratch("i005");
    fs::write(d.join("a.txt"), "x").unwrap();
    let o = rexact_in(&d, &["scan", "a.txt"]);
    assert_eq!(o.code, 3);
    assert!(o.stderr.contains("RX-I005"), "{}", o.stderr);
}

#[test]
fn output_is_deterministic() {
    let d = scratch("det");
    fs::write(d.join("a.js"), "const a = /(a+)+$/;\nconst b = /(x*)*y/;\n").unwrap();
    let a = rexact_in(&d, &["scan", ".", "--format", "json"]).stdout;
    let b = rexact_in(&d, &["scan", ".", "--format", "json"]).stdout;
    assert_eq!(a, b);
}

#[test]
fn bounded_input_length_relaxes_polynomial_but_not_exponential() {
    let d = scratch("maxlen");
    fs::write(
        d.join("a.js"),
        "const p = /a*a*b/;\nconst e = /(x+x+)+y/;\n",
    )
    .unwrap();
    fs::write(d.join("strict.toml"), "[review]\nmax_class = \"LINEAR\"\n").unwrap();
    let o = rexact_in(&d, &["scan", ".", "--policy", "strict.toml"]);
    assert_eq!(o.code, 1, "{}", o.stdout);
    fs::write(
        d.join("bounded.toml"),
        "[review]\nmax_class = \"LINEAR\"\nmax_input_length = 20\n",
    )
    .unwrap();
    let o = rexact_in(
        &d,
        &["scan", ".", "--policy", "bounded.toml", "--format", "json"],
    );
    let v: Value = serde_json::from_str(&o.stdout).unwrap();
    let f = v["evidence"]["findings"].as_array().unwrap();
    let viol = |pat: &str| {
        f.iter()
            .find(|x| x["properties"]["pattern"] == pat)
            .map(|x| x["violation"].as_bool().unwrap())
    };
    assert_eq!(
        viol("a*a*b"),
        Some(false),
        "quadratic at 20 chars is within a million steps"
    );
    assert_eq!(
        viol("(x+x+)+y"),
        Some(true),
        "exponential still exceeds the budget at 20 chars"
    );
}
