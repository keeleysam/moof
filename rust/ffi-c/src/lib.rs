/*!
The library as plain C functions, for languages that call C (include/moof.h). They take and give JSON text (spec/foundation/wire.md).

A text goes in as a pointer and a length, and only has to stay as it is during the call. The answer is a buffer of its own, which the caller gives back to `moof_free` with the length it was told. No panic leaves these functions: where one would, the answer is null.
*/

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::{ptr, slice};

// read is a text of the caller's, which may be null where it is empty. One that isn't UTF-8 becomes a text that the library refuses as a request it can't read.
unsafe fn read<'a>(text: *const u8, length: usize) -> &'a str {
    if length == 0 {
        return "";
    }
    // SAFETY: the caller's, that text is readable for length bytes and doesn't change during the call.
    std::str::from_utf8(unsafe { slice::from_raw_parts(text, length) }).unwrap_or("\u{fffd}")
}

/*
STACK is what a call has for itself. The deepest predicate takes up to 640 KB in an optimized build (tools/stack-probe.sh) and about 3 MB otherwise, while a thread can have 512 KB in all, as every one does that Swift runs concurrent code on on Apple's platforms.
*/
const STACK: usize = if cfg!(debug_assertions) { 4 << 20 } else { 704 << 10 };

// give hands a call's answer to the caller, with its length, or null where the call panics. A call that finds less stack left than STACK runs on one of its own.
fn give(length: &mut usize, call: impl FnOnce() -> String) -> *mut u8 {
    match catch_unwind(AssertUnwindSafe(|| stacker::maybe_grow(STACK, 2 * STACK, call).into_bytes().into_boxed_slice())) {
        Ok(answer) => {
            *length = answer.len();
            Box::into_raw(answer).cast()
        }
        Err(_) => ptr::null_mut(),
    }
}

/// # Safety
/// `request` must be readable for `request_length` bytes, unless that is 0, and `length` must be writable.
#[no_mangle]
pub unsafe extern "C" fn moof_parse_json(request: *const u8, request_length: usize, length: &mut usize) -> *mut u8 {
    // SAFETY: the caller's.
    give(length, || moof::foundation::parse_predicate_json(unsafe { read(request, request_length) }))
}

/// # Safety
/// As for `moof_parse_json`.
#[no_mangle]
pub unsafe extern "C" fn moof_evaluate_json(request: *const u8, request_length: usize, length: &mut usize) -> *mut u8 {
    // SAFETY: the caller's.
    give(length, || moof::foundation::evaluate_predicate_json(unsafe { read(request, request_length) }))
}

/// # Safety
/// As for `moof_parse_json`, for `op` too.
#[no_mangle]
pub unsafe extern "C" fn moof_call_json(op: *const u8, op_length: usize, request: *const u8, request_length: usize, length: &mut usize) -> *mut u8 {
    // SAFETY: the caller's.
    give(length, || unsafe { moof::call_json(read(op, op_length), read(request, request_length)) })
}

/// # Safety
/// `length` must be writable.
#[no_mangle]
pub unsafe extern "C" fn moof_releases_json(length: &mut usize) -> *mut u8 {
    give(length, moof::foundation::releases_json)
}

/// Frees an answer.
///
/// # Safety
/// `answer` and `length` must be what one of the functions above gave, not freed yet, or `answer` null.
#[no_mangle]
pub unsafe extern "C" fn moof_free(answer: *mut u8, length: usize) {
    if !answer.is_null() {
        // SAFETY: give made it of a boxed slice of this length, and it is the caller's to give back once.
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(answer, length)) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(dead_code)]
    mod common {
        include!("../../core/tests/common/deepest.rs");
    }

    // answer is what a call gives, which it frees.
    fn answer(call: impl FnOnce(&mut usize) -> *mut u8) -> Option<String> {
        let mut length = usize::MAX;
        let answer = call(&mut length);
        if answer.is_null() {
            return None;
        }
        // SAFETY: the call gave both.
        unsafe {
            let text = String::from_utf8(slice::from_raw_parts(answer, length).to_vec()).unwrap();
            moof_free(answer, length);
            Some(text)
        }
    }

    fn evaluate(request: &[u8]) -> String {
        // SAFETY: the request is a slice.
        answer(|length| unsafe { moof_evaluate_json(request.as_ptr(), request.len(), length) }).unwrap()
    }

    #[test]
    fn a_panic_is_null_and_goes_no_further() {
        assert_eq!(answer(|length| give(length, || panic!("a bug"))), None);
        // SAFETY: null is allowed.
        unsafe { moof_free(ptr::null_mut(), 0) };
    }

    #[test]
    fn answers_are_the_librarys() {
        let request = r#"{"format":"a == 'é'","object":{"dictionary":{"a":"é"}}}"#;
        assert_eq!(evaluate(request.as_bytes()), moof::foundation::evaluate_predicate_json(request));
        // SAFETY: the texts are slices.
        let parsed = answer(|length| unsafe { moof_parse_json(request.as_ptr(), request.len(), length) });
        assert_eq!(parsed.unwrap(), r#"{"ok":true,"warnings":[]}"#);
        let compiled = answer(|length| unsafe { moof_call_json("compile".as_ptr(), 7, request.as_ptr(), request.len(), length) });
        assert_eq!(compiled.unwrap(), moof::call_json("compile", request));
        // SAFETY: length is writable.
        assert_eq!(answer(|length| unsafe { moof_releases_json(length) }).unwrap(), moof::foundation::releases_json());
        assert_eq!(answer(|length| give(length, String::new)).unwrap(), "");
    }

    #[test]
    fn a_text_that_is_empty_or_not_utf_8_is_refused() {
        for request in [&b""[..], b"\xff", b"{\"format\":\"\xc3\"}"] {
            assert!(evaluate(request).contains("request-invalid"), "{request:?}");
        }
        // SAFETY: null is allowed for an empty text.
        let nothing = answer(|length| unsafe { moof_call_json(ptr::null(), 0, ptr::null(), 0, length) });
        assert!(nothing.unwrap().contains("request-invalid"));
    }

    // 128 KB is less than any system gives a thread by itself, and far less than these need.
    #[test]
    fn the_deepest_predicates_fit_a_small_thread() {
        let run = || {
            for format in common::deepest() {
                let request = serde_json::json!({"format": format, "object": {"dictionary": {"a": 1}}}).to_string();
                let answer = evaluate(request.as_bytes());
                assert!(!answer.contains("nesting-too-deep") && !answer.contains("request-invalid"), "{answer}");
            }
        };
        std::thread::Builder::new().stack_size(128 << 10).spawn(run).unwrap().join().unwrap();
    }

    #[test]
    fn threads_get_their_own_answers() {
        std::thread::scope(|s| {
            for n in 0..8 {
                s.spawn(move || {
                    for i in 0..200 {
                        let request = format!(r#"{{"format":"x{n}y{i} =="}}"#);
                        assert_eq!(evaluate(request.as_bytes()), moof::foundation::evaluate_predicate_json(&request));
                    }
                });
            }
        });
    }
}
