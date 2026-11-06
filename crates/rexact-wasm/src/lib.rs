//! WebAssembly build: a dependency-free C ABI over `rexact_api::call`.
//!
//! Protocol: `rx_alloc(n)` returns a buffer for the UTF-8 request;
//! `rx_call(ptr, n)` returns a pointer to `[u32 length LE][UTF-8 response]`;
//! `rx_free(ptr, n)` releases a buffer (for responses pass 4 + length).

/// Allocate `n` bytes for the host to write into.
#[no_mangle]
pub extern "C" fn rx_alloc(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Free a buffer of capacity `n` obtained from `rx_alloc` or `rx_call`.
///
/// # Safety
/// `p` must come from this module with the same `n`.
#[no_mangle]
pub unsafe extern "C" fn rx_free(p: *mut u8, n: usize) {
    drop(Vec::from_raw_parts(p, 0, n.max(1)));
}

/// Run one request.
///
/// # Safety
/// `p` must point to `n` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn rx_call(p: *const u8, n: usize) -> *mut u8 {
    let req = String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).to_string();
    let out = rexact_api::call(&req);
    let mut buf = Vec::with_capacity(4 + out.len());
    buf.extend_from_slice(&(out.len() as u32).to_le_bytes());
    buf.extend_from_slice(out.as_bytes());
    buf.shrink_to_fit();
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}
