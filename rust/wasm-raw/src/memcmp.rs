/*!
Comparing memory eight bytes at a time, in the place of the byte-by-byte loop that the toolchain gives WebAssembly.

A runtime that can stop a call checks for that at each turn of a loop: in Go that would be for each byte compared. The toolchain's own memcmp is a weak symbol, so this one is taken wherever the compiler or the standard library calls it.
*/

/// # Safety
/// As for C's memcmp: `a` and `b` must each be readable for `n` bytes.
#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub unsafe extern "C" fn memcmp(a: *const core::ffi::c_void, b: *const core::ffi::c_void, n: usize) -> i32 {
    // SAFETY: the caller's.
    unsafe { compare(a.cast(), b.cast(), n) }
}

// compare is memcmp, under a name that doesn't replace a native platform's.
unsafe fn compare(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut at = 0;
    while n - at >= 8 {
        // SAFETY: at + 8 is at most n.
        let (x, y) = unsafe { (a.add(at).cast::<u64>().read_unaligned(), b.add(at).cast::<u64>().read_unaligned()) };
        if x != y {
            return order(x, y);
        }
        at += 8;
    }
    let (mut x, mut y) = (0, 0);
    if n & 4 != 0 {
        // SAFETY: what is left is n % 8 bytes, whose first four these are.
        unsafe {
            x = u64::from(a.add(at).cast::<u32>().read_unaligned());
            y = u64::from(b.add(at).cast::<u32>().read_unaligned());
        }
        at += 4;
    }
    if n & 2 != 0 {
        // SAFETY: n % 4 bytes are left.
        unsafe {
            x |= u64::from(a.add(at).cast::<u16>().read_unaligned()) << 32;
            y |= u64::from(b.add(at).cast::<u16>().read_unaligned()) << 32;
        }
        at += 2;
    }
    if n & 1 != 0 {
        // SAFETY: one byte is left.
        unsafe {
            x |= u64::from(*a.add(at)) << 48;
            y |= u64::from(*b.add(at)) << 48;
        }
    }
    order(x, y)
}

// order compares bytes that were read in little-endian order. Bytes missing in both are zeros in both.
fn order(x: u64, y: u64) -> i32 {
    x.swap_bytes().cmp(&y.swap_bytes()) as i32
}

#[cfg(test)]
mod tests {
    use super::compare;

    #[test]
    fn it_compares_as_slices_do() {
        let text: Vec<u8> = (0..80u8).map(|i| i.wrapping_mul(151)).collect();
        for n in 0..40 {
            for start in 0..9 {
                let a = &text[start..start + n];
                // every byte in turn is one less, one more, and as far off as it can be
                for (at, by) in (0..n).flat_map(|at| [1, 128, 255].map(|by| (at, by))) {
                    let mut b = a.to_vec();
                    b[at] = b[at].wrapping_add(by);
                    // what comes after the first difference says nothing
                    b[n - 1] ^= u8::from(at < n - 1);
                    // SAFETY: both have n bytes.
                    let order = unsafe { compare(a.as_ptr(), b.as_ptr(), n) };
                    assert_eq!(order.cmp(&0), a.cmp(&b), "{a:?} {b:?}");
                }
                // SAFETY: as above.
                assert_eq!(unsafe { compare(a.as_ptr(), a.to_vec().as_ptr(), n) }, 0);
            }
        }
    }
}
