#![no_main]
// Every dialect's parser must return Ok or an error, never panic.
use libfuzzer_sys::fuzz_target;
use rexact_syntax::{Dialect, Flags, Pattern};
fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        for d in [Dialect::Ecma, Dialect::Python, Dialect::Go, Dialect::Rust, Dialect::Pcre2] {
            let _ = Pattern::parse(s, d, Flags::none());
        }
    }
});
