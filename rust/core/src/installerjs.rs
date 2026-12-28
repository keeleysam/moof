//! Installer JS, which the scripts in a package are written in.

use std::cmp::Ordering;
use std::iter::Peekable;
use unicode_normalization::UnicodeNormalization;

/**
compare_versions is `system.compareVersions`: which of two versions is the older one.

`1.0` and `1` are the same version, as every `.0` at the end is left out. The rest is compared one character at a time, except that digits which follow each other are one number. So `10.9` is before `10.10`, and `1.0b1` is after `1.0`, since it is longer.
*/
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (characters(a), characters(b));
    loop {
        let order = match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => number(x, &mut a).cmp(&number(y, &mut b)),
            (x, y) => x.cmp(&y),
        };
        if order.is_ne() {
            return order;
        }
    }
}

// A letter with an accent counts as the letter and then the accent.
fn characters(version: &str) -> Peekable<impl Iterator<Item = char> + '_> {
    let mut version = version;
    while let Some(rest) = version.strip_suffix(".0") {
        version = rest;
    }
    version.nfd().peekable()
}

// The number that starts with first. One that doesn't fit in 64 bits loses its upper bits, as on a Mac.
fn number(first: char, rest: &mut Peekable<impl Iterator<Item = char>>) -> u64 {
    let digit = |c: char| u64::from(c) - u64::from('0');
    let mut n = digit(first);
    while let Some(c) = rest.next_if(char::is_ascii_digit) {
        n = n.wrapping_mul(10).wrapping_add(digit(c));
    }
    n
}
