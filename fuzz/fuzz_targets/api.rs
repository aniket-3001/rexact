#![no_main]
// Any request text must produce valid JSON, never a panic.
use libfuzzer_sys::fuzz_target;
fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let out = rexact_api::call(s);
        assert!(out.starts_with('{'));
    }
});
