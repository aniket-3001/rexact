//! Command-line definition (docs/06 section 1).

use clap::{Args, Parser, Subcommand};

/// Prove, compare and stress-test regular expressions.
#[derive(Parser, Debug)]
#[command(name = "rexact", version, about, long_about = None, propagate_version = true)]
pub struct Cli {
    #[command(flatten)]
    pub common: Common,
    #[command(subcommand)]
    pub command: Command,
}

/// Options shared by all commands (they may appear before or after the command).
#[derive(Args, Debug, Clone)]
pub struct Common {
    /// Dialect for all patterns: ecma, python, go, rust, pcre2, java.
    #[arg(short = 'd', long, global = true, default_value = "ecma")]
    pub dialect: String,
    /// Dialect of the first pattern (overrides --dialect).
    #[arg(long, global = true)]
    pub dialect_a: Option<String>,
    /// Dialect of the second pattern (overrides --dialect).
    #[arg(long, global = true)]
    pub dialect_b: Option<String>,
    /// Flag letters for all patterns, e.g. `i`, `ms`, `u`, `a`.
    #[arg(short = 'f', long, global = true, default_value = "")]
    pub flags: String,
    /// Flag letters for the first pattern only.
    #[arg(long, global = true)]
    pub flags_a: Option<String>,
    /// Flag letters for the second pattern only.
    #[arg(long, global = true)]
    pub flags_b: Option<String>,
    /// Matching mode: full (whole input; the default) or search (any substring; the default for `dialects`).
    #[arg(long, global = true)]
    pub mode: Option<String>,
    /// Alphabet: unicode, utf16 or bytes (default depends on the dialect).
    #[arg(long, global = true)]
    pub alphabet: Option<String>,
    /// Treat arguments as /body/flags literals.
    #[arg(long, global = true)]
    pub literal: bool,
    /// Treat arguments as set expressions, e.g. '/a+/ & !/aa/' (see `rexact equiv --help`).
    #[arg(long, global = true)]
    pub expr: bool,
    /// Maximum states / derivative pairs explored.
    #[arg(long, global = true)]
    pub limit_states: Option<u64>,
    /// Time limit in milliseconds.
    #[arg(long, global = true)]
    pub limit_time: Option<u64>,
    /// Memory limit in MiB.
    #[arg(long, global = true)]
    pub limit_memory: Option<u64>,
    /// Maximum counted-repetition expansion.
    #[arg(long, global = true)]
    pub limit_repeat: Option<u64>,
    /// Maximum pattern length in characters.
    #[arg(long, global = true)]
    pub limit_length: Option<u64>,
    /// Maximum group nesting depth.
    #[arg(long, global = true)]
    pub limit_depth: Option<u32>,
    /// Maximum enumerated items.
    #[arg(long, global = true)]
    pub limit_enumerate: Option<u64>,
    /// Output format: text, json.
    #[arg(long, global = true, default_value = "text")]
    pub format: String,
    /// Seed for randomised features (reported in the output).
    #[arg(long, global = true, default_value_t = 0)]
    pub seed: u64,
    /// Print timing and automaton statistics.
    #[arg(long, global = true)]
    pub stats: bool,
    /// Print the phases performed to standard error.
    #[arg(long, global = true)]
    pub verbose: bool,
    /// Explain which limit stopped a computation and how to raise it.
    #[arg(long, global = true)]
    pub trace_limits: bool,
    /// Check evidence against the installed reference engines (equiv, compare, subset, disjoint).
    #[arg(long, global = true)]
    pub cross_check: bool,
    /// Colour: auto, always, never.
    #[arg(long, global = true, default_value = "auto")]
    pub color: String,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Are two patterns equivalent?
    #[command(
        after_help = "Examples:\n  rexact equiv '(a|b)*' '(a*b*)*'\n  rexact equiv '(ab|a)(c|bc)' 'a(bc|c)'\n  rexact equiv '\\d+' '[0-9]+' --dialect-a ecma --dialect-b python --flags-b a"
    )]
    Equiv {
        a: String,
        b: String,
        /// Write the certificate (JSON) to this file when the patterns are equivalent.
        #[arg(long)]
        cert: Option<String>,
    },
    /// Relationship between two patterns, with a witness for each region.
    #[command(after_help = "Example:\n  rexact compare 'a*' 'a+'")]
    Compare { a: String, b: String },
    /// Is every match of A also a match of B?
    #[command(after_help = "Example:\n  rexact subset 'a' 'a|b'")]
    Subset { a: String, b: String },
    /// Do A and B share no match?
    #[command(after_help = "Example:\n  rexact disjoint 'a' 'b'")]
    Disjoint { a: String, b: String },
    /// Does the pattern match nothing?
    #[command(after_help = "Examples:\n  rexact empty '[]'\n  rexact empty --expr '(a&!a)'")]
    Empty { a: String },
    /// Does the pattern match every string?
    #[command(after_help = "Example:\n  rexact universal '[\\s\\S]*'")]
    Universal { a: String },
    /// Generate matching and non-matching strings.
    #[command(
        after_help = "Examples:\n  rexact witness '[a-c]{2}x' --shortest\n  rexact witness '[a-c]{2}x' --k 5\n  rexact witness '[a-z]{8}' --random 3 --seed 7\n  rexact witness '[a-c]{2}x' --near-miss 5"
    )]
    Witness {
        a: String,
        /// Print the shortest matching string (the default).
        #[arg(long)]
        shortest: bool,
        /// Print the K shortest matching strings in shortlex order.
        #[arg(long)]
        k: Option<usize>,
        /// Print N random matching strings of one length (uses --seed).
        #[arg(long)]
        random: Option<usize>,
        /// Length for --random (default: the shortest matching length).
        #[arg(long)]
        length: Option<usize>,
        /// Print the shortest NON-matching string(s) instead of matching ones.
        #[arg(long)]
        non_matching: bool,
        /// Print N strings one edit away from a match that do not match.
        #[arg(long)]
        near_miss: Option<usize>,
    },
    /// Interpret one pattern text under every dialect and flag set; list divergences.
    #[command(after_help = "Examples:\n  rexact dialects '^\\w+$'\n  rexact dialects 'foo$'")]
    Dialects { a: String },
    /// Plain-language description, token table and automaton statistics.
    #[command(after_help = "Example:\n  rexact explain '^[A-Z][a-z]+(?: [A-Z][a-z]+)*$'")]
    Explain { a: String },
    /// Step through the derivatives of a pattern on one input.
    #[command(after_help = "Example:\n  rexact trace 'ab*c' 'abbd'")]
    Trace { a: String, input: String },
    /// Export the minimal automaton.
    #[command(after_help = "Example:\n  rexact automaton '(a|b)*abb' --export dot")]
    Automaton {
        a: String,
        /// dot, mermaid, svg or json.
        #[arg(long, default_value = "dot")]
        export: String,
        /// Maximum states drawn.
        #[arg(long, default_value_t = 60)]
        max_states: usize,
    },
    /// Examples and proven patterns for A minus B and B minus A.
    #[command(after_help = "Example:\n  rexact diff 'a*' 'a+'")]
    Diff {
        a: String,
        b: String,
        /// Number of example strings per side.
        #[arg(long, default_value_t = 5)]
        examples: usize,
    },
    /// Offer a shorter equivalent pattern, proven.
    #[command(after_help = "Example:\n  rexact simplify '(a|b)(a|b)*'")]
    Simplify { a: String },
    /// Report dialect pitfalls that do not change the language.
    #[command(after_help = "Example:\n  rexact lint '[A-z]+1.5'")]
    Lint { a: String },
    /// Classify catastrophic backtracking, synthesise an attack, propose a repair.
    #[command(
        after_help = "Examples:\n  rexact redos '(a+)+$' --verify\n  rexact redos '(x+x+)+y' --budget-length 4096 --budget-steps 1000000"
    )]
    Redos {
        a: String,
        /// Engine model: backtracking-ecma, backtracking-python, backtracking-pcre2, go, rust, re2.
        #[arg(long)]
        engine: Option<String>,
        /// Run the attack in the real engines (isolated, with a timeout) and report measured times.
        #[arg(long)]
        verify: bool,
        /// Maximum input length of interest (with --budget-steps).
        #[arg(long)]
        budget_length: Option<usize>,
        /// Step budget (with --budget-length).
        #[arg(long)]
        budget_steps: Option<u64>,
        /// Timeout per real-engine run, in milliseconds.
        #[arg(long, default_value_t = 2000)]
        verify_timeout: u64,
    },
    /// Compare the regular expressions in two revisions, directories or files.
    #[command(
        after_help = "Examples:\n  rexact review main HEAD\n  rexact review old/ new/ --policy rexact.toml --format sarif"
    )]
    Review {
        /// Base: a git revision, a directory or a file.
        base: String,
        /// Head: a git revision, a directory or a file.
        head: String,
        /// Policy file (default: ./rexact.toml when present).
        #[arg(long)]
        policy: Option<String>,
    },
    /// Report every regular expression in a source tree with its ReDoS class.
    #[command(after_help = "Example:\n  rexact scan src/ --format sarif")]
    Scan {
        /// Directory or source file.
        path: String,
        /// Policy file (default: ./rexact.toml when present).
        #[arg(long)]
        policy: Option<String>,
    },
    /// Verify a certificate with the independent checker.
    #[command(
        name = "check-cert",
        after_help = "Example:\n  rexact equiv '(a|b)*' '(a*b*)*' --cert c.json && rexact check-cert c.json"
    )]
    CheckCert { file: String },
    /// List dialects, error codes, the support matrix and commands.
    Info,
    /// Run the embedded known-answer suite.
    Selftest,
    /// Run many commands from a file (one per line), one JSON result per line.
    #[command(
        after_help = "Example:\n  rexact batch queries.txt   # lines like: equiv '(a|b)*' '(a*b*)*' -d rust"
    )]
    Batch {
        /// File with one command per line (`#` starts a comment).
        file: String,
    },
    /// Interactive mode with history and completion.
    Repl,
    /// Find an input on which two engine behaviours report different match spans.
    #[command(
        name = "match-diff",
        after_help = "Examples:
  rexact match-diff 'a|ab'                     # leftmost-first vs leftmost-longest
  rexact match-diff 'a|ab' 'ab|a'              # two patterns, both leftmost-first"
    )]
    MatchDiff {
        a: String,
        /// Second pattern (default: the first, compared under the other semantics).
        b: Option<String>,
        /// Semantics of the first behaviour: first or longest.
        #[arg(long, default_value = "first")]
        semantics_a: String,
        /// Semantics of the second behaviour (default: longest when B is omitted, else first).
        #[arg(long)]
        semantics_b: Option<String>,
        /// Longest input searched.
        #[arg(long, default_value_t = 7)]
        max_length: usize,
        /// Most inputs examined.
        #[arg(long, default_value_t = 200_000)]
        max_inputs: u64,
    },
    /// Print documentation generated from the program's own data (errors, matrix, commands).
    #[command(hide = true)]
    Gendoc {
        /// errors, matrix or commands.
        what: String,
    },
    /// Print a shell completion script (bash, zsh, fish, powershell, elvish) or the man page (man).
    Completions {
        /// Shell name, or `man`.
        shell: String,
    },
}
