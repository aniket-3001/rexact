#![no_main]
use libfuzzer_sys::fuzz_target;
use rexact_extract::{extract, Lang};
fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        for l in [Lang::Js, Lang::Python, Lang::Go, Lang::Rust, Lang::Java] {
            let _ = extract(s, l);
        }
    }
});
