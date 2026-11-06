#![no_main]
// The independent checker must reject or accept arbitrary documents without panicking or aborting.
use libfuzzer_sys::fuzz_target;
fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = rexact_check::check_certificate(s);
    }
});
