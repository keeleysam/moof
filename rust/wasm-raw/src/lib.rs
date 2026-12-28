/*!
A raw WebAssembly module with no imports, for languages that have a way of their own to run one (Go has it translated by wasm2go).

A request is written into the module's memory with `alloc`, then `parse`, `evaluate`, `call` or `releases` returns `ptr << 32 | len` of a UTF-8 JSON response, which the caller frees with `dealloc`. `call` takes the op as well, written the same way, before the request. All buffers are boxed slices of exactly `len` bytes, so `dealloc(ptr, len)` rebuilds the box and drops it.

wasm32-unknown-unknown has no system clock, so callers always pass `now`.
*/

#[cfg(any(test, target_arch = "wasm32"))]
mod memcmp;

use std::slice;

/// Allocates `len` zeroed bytes in the module's memory and returns the address. A zero length returns a dangling but non-null address that `dealloc` accepts.
#[no_mangle]
pub extern "C" fn alloc(len: u32) -> u32 {
    let buf = vec![0u8; len as usize].into_boxed_slice();
    Box::leak(buf).as_mut_ptr() as u32
}

/**
Frees a buffer from `alloc` or from a response, given the same length.

# Safety
`ptr` and `len` must be a pair returned by this module and not yet freed.
*/
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: u32, len: u32) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr as *mut u8, len as usize)));
}

fn request<'a>(ptr: u32, len: u32) -> &'a str {
    // SAFETY: the caller wrote `len` bytes at `ptr` through `alloc`. Invalid UTF-8 is replaced below rather than trusted.
    let bytes = unsafe { slice::from_raw_parts(ptr as *const u8, len as usize) };
    match std::str::from_utf8(bytes) {
        Ok(s) => s,
        // The JSON API reports an unreadable request as `request-invalid`, so a non-UTF-8 request becomes text it will reject.
        Err(_) => "\u{fffd}",
    }
}

fn respond(text: String) -> u64 {
    let bytes = Box::leak(text.into_bytes().into_boxed_slice());
    let len = bytes.len() as u64;
    let ptr = bytes.as_mut_ptr() as u64;
    (ptr << 32) | len
}

#[no_mangle]
pub extern "C" fn parse(ptr: u32, len: u32) -> u64 {
    respond(moof::foundation::parse_predicate_json(request(ptr, len)))
}

#[no_mangle]
pub extern "C" fn evaluate(ptr: u32, len: u32) -> u64 {
    respond(moof::foundation::evaluate_predicate_json(request(ptr, len)))
}

/// The raw layer of compiled predicates: the op, then its request (spec/foundation/wire.md, "Calls on compiled predicates").
#[no_mangle]
pub extern "C" fn call(op_ptr: u32, op_len: u32, ptr: u32, len: u32) -> u64 {
    respond(moof::call_json(request(op_ptr, op_len), request(ptr, len)))
}

#[no_mangle]
pub extern "C" fn releases() -> u64 {
    respond(moof::foundation::releases_json())
}
