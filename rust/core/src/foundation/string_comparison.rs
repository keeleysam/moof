/*!
NSString's compare:options:range:.

This follows CFStringCompareWithOptionsAndLocale, which goes through both strings by UTF-16 units and only looks at characters where the units differ. That shows in its answers, so it isn't written as a comparison of two folded strings: a letter outside of the first plane keeps its case when the first half of its pair is the same in both, for one.
*/

use std::cmp::Ordering;
use std::ops::BitOr;

use unicode_normalization::char::{canonical_combining_class, decompose_canonical};

use crate::foundation::folding::{lower, usual, Unicode, EUROPEAN};
use crate::foundation::range::{known_bits, AskedRange, FoundationError, NSRange};

/// NSStringCompareOptions is how two strings are compared, and can be joined with `|`. The values are Apple's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NSStringCompareOptions(pub u64);

impl NSStringCompareOptions {
    /// NSCaseInsensitiveSearch: A is a, and ß is ss.
    pub const CASE_INSENSITIVE: Self = Self(1);
    /// NSLiteralSearch: é isn't the same as e with an accent after it.
    pub const LITERAL: Self = Self(2);
    /// NSBackwardsSearch, which changes nothing in a comparison.
    pub const BACKWARDS: Self = Self(4);
    /// NSAnchoredSearch, which changes nothing in a comparison.
    pub const ANCHORED: Self = Self(8);
    /// NSNumericSearch: 9 is before 10. Numbers are ASCII digits, and are only right up to 2^64.
    pub const NUMERIC: Self = Self(64);
    /// NSDiacriticInsensitiveSearch: é is e.
    pub const DIACRITIC_INSENSITIVE: Self = Self(128);
    /// NSWidthInsensitiveSearch: the full-width Ａ is A.
    pub const WIDTH_INSENSITIVE: Self = Self(256);
    /// NSForcedOrderingSearch: strings that the other options make equal are put in an order, unless they are the same.
    pub const FORCED_ORDERING: Self = Self(512);
    /// NSRegularExpressionSearch, which changes nothing in a comparison.
    pub const REGULAR_EXPRESSION: Self = Self(1024);

    const KNOWN: u64 = 1 | 2 | 4 | 8 | 64 | 128 | 256 | 512 | 1024;

    fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

impl BitOr for NSStringCompareOptions {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// NSComparisonResult is the order of two things. Its cases drop the type from their names, as in Apple's Swift.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i8)]
pub enum NSComparisonResult {
    OrderedAscending = -1,
    OrderedSame = 0,
    OrderedDescending = 1,
}

impl From<NSComparisonResult> for Ordering {
    fn from(result: NSComparisonResult) -> Ordering {
        (result as i8).cmp(&0)
    }
}

/**
compare is NSString's compare:options:, or compare:options:range: with a range, which is the part of `a` that is compared with all of `b`.

Options that don't exist are an error, and so is a range outside of `a`.
*/
pub fn compare(a: &str, b: &str, options: NSStringCompareOptions, range: Option<NSRange>) -> Result<NSComparisonResult, FoundationError> {
    let [a, b] = [a, b].map(|s| s.encode_utf16().collect::<Vec<u16>>());
    compare_utf16(&a, &b, options, range.map(AskedRange::from))
}

pub(crate) fn compare_utf16(a: &[u16], b: &[u16], options: NSStringCompareOptions, range: Option<AskedRange>) -> Result<NSComparisonResult, FoundationError> {
    known_bits("options", options.0, NSStringCompareOptions::KNOWN)?;
    let range = AskedRange::within(range, a.len())?;
    Ok(match ordering(&a[range], b, options) {
        Ordering::Less => NSComparisonResult::OrderedAscending,
        Ordering::Equal => NSComparisonResult::OrderedSame,
        Ordering::Greater => NSComparisonResult::OrderedDescending,
    })
}

// How many characters a letter and its marks can have before the rest counts as something else.
const CLUSTER: usize = 64;

// A string that is gone through, with what is left of the characters that the last place became.
struct Side<'a> {
    text: &'a [u16],
    at: usize,
    // how many units the current character has, or with its marks when it was folded
    used: usize,
    folded: Vec<u32>,
    given: usize,
}

fn is_digit(c: u32) -> bool {
    (0x30..=0x39).contains(&c)
}

fn is_mark(c: u32) -> bool {
    char::from_u32(c).is_some_and(|c| Unicode::NEWEST.is_mark(c))
}

fn class(c: u32) -> u8 {
    char::from_u32(c).map_or(0, canonical_combining_class)
}

// Puts marks in the order of their classes, those of the same class as they are. There are never many, and a sort for them would take 10 KB of the WebAssembly module.
fn in_order(marks: &mut [u32]) {
    for end in 1..marks.len() {
        let place = (0..end).rev().take_while(|&at| class(marks[at]) > class(marks[end])).last().unwrap_or(end);
        marks[place..=end].rotate_right(1);
    }
}

// The canonical decomposition, and whether it is anything but the character itself.
fn decomposed(c: u32) -> (Vec<u32>, bool) {
    let mut parts = Vec::new();
    match char::from_u32(c) {
        Some(c) => decompose_canonical(c, |part| parts.push(part.into())),
        None => parts.push(c),
    }
    let changed = parts != [c];
    (parts, changed)
}

impl<'a> Side<'a> {
    fn new(text: &'a [u16]) -> Side<'a> {
        Side {
            text,
            at: 0,
            used: 1,
            folded: Vec::new(),
            given: 0,
        }
    }

    fn ended(&self) -> bool {
        self.at >= self.text.len()
    }

    // A unit, and 0 after the end.
    fn unit(&self, at: usize) -> u32 {
        #[cfg(test)]
        tests::READ.set(tests::READ.get() + 1);
        self.text.get(at).copied().unwrap_or(0).into()
    }

    // The character at a place, and how many units it has.
    fn character(&self, at: usize) -> (u32, usize) {
        let (first, second) = (self.unit(at), self.unit(at + 1));
        if first & 0xfc00 == 0xd800 && second & 0xfc00 == 0xdc00 {
            return (0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00), 2);
        }
        (first, 1)
    }

    // The unit it is at, or the next one of the characters it was folded to.
    fn next(&mut self, small: bool) -> u32 {
        if self.folded.is_empty() {
            self.used = 1;
            let unit = self.unit(self.at);
            return if small && (0x41..=0x5a).contains(&unit) { unit + 0x20 } else { unit };
        }
        self.given += 1;
        self.folded[self.given - 1]
    }

    fn go_on(&mut self) {
        if self.given == self.folded.len() {
            self.folded.clear();
            self.given = 0;
            self.at += self.used;
        }
    }

    // The number that begins here, without what is over 64 bits of it, and how many digits it has.
    fn number(&mut self) -> (u64, usize) {
        let digits = self.text[self.at..].iter().take_while(|&&unit| is_digit(unit.into()));
        let (value, count) = digits.fold((0u64, 0), |(value, count), &unit| (value.wrapping_mul(10).wrapping_add(u64::from(unit) - 0x30), count + 1));
        self.at += count;
        (value, count)
    }

    /*
    Folds the character that this is at with the marks after it, by the options, and gives the first character of that. Where nothing changes it stays as it is.
    */
    fn fold(&mut self, given: u32, options: &Folding) -> u32 {
        let mut c = given;
        let mut at = self.at + if c > 0xffff { 2 } else { 1 };
        let mut out: Vec<u32> = Vec::new();
        if c == 0 {
            return c;
        }
        if c < 0x80 {
            if options.case && (0x41..=0x5a).contains(&c) {
                c += 0x20;
                out.push(c);
            }
        } else {
            if options.width && (0xff00..=0xffef).contains(&c) {
                c = char::from_u32(c).map_or(c, |c| usual(c).into());
                out.push(c);
            }
            if options.diacritics || options.equivalent {
                let (parts, changed) = decomposed(c);
                if changed {
                    if options.diacritics && parts[0] < EUROPEAN.into() {
                        c = parts[0];
                        out = vec![c];
                    } else if options.equivalent {
                        c = parts[0];
                        out = parts;
                    } else {
                        out.clear();
                    }
                }
            }
            if options.case {
                let base = c;
                let mut small = Vec::new();
                match char::from_u32(c) {
                    Some(c) => lower(c, Unicode::NEWEST, |part| small.push(u32::from(part))),
                    None => small.push(c),
                }
                if small != [base] {
                    let bare = options.diacritics && base < EUROPEAN.into();
                    small.retain(|&part| !(bare && is_mark(part)));
                    c = small.last().copied().unwrap_or(c);
                    out.splice(..out.len().min(1), small);
                }
            }
        }
        if options.diacritics || options.equivalent {
            let keeps = !(options.diacritics && c < EUROPEAN.into());
            // a mark below U+0510 goes if it comes directly after a character that nothing has changed
            let mut any = !out.is_empty();
            while out.len() < CLUSTER {
                let (mark, units) = self.character(at);
                if !is_mark(mark) {
                    break;
                }
                if out.is_empty() {
                    out.push(c);
                }
                if keeps && (any || !options.diacritics || mark >= EUROPEAN.into()) {
                    let (parts, _) = decomposed(mark);
                    if out.len() + parts.len() > CLUSTER {
                        break;
                    }
                    out.extend(parts);
                }
                any = true;
                at += units;
            }
            let base = out.iter().rposition(|&c| !is_mark(c)).unwrap_or(0);
            let marks = out.get_mut(base..).unwrap_or_default();
            let first = marks.iter().take_while(|&&c| class(c) == 0).count();
            in_order(&mut marks[first..]);
        }
        if out.is_empty() {
            return c;
        }
        self.used = at - self.at;
        self.folded = out;
        self.given = 1;
        self.folded[0]
    }

    fn skip_marks(&mut self) {
        while !self.ended() {
            let (c, units) = self.character(self.at);
            if !is_mark(c) {
                break;
            }
            self.at += units;
        }
    }
}

struct Folding {
    case: bool,
    diacritics: bool,
    width: bool,
    // whether canonically equivalent characters are equal
    equivalent: bool,
}

fn ordering(a: &[u16], b: &[u16], options: NSStringCompareOptions) -> Ordering {
    type O = NSStringCompareOptions;
    let folding = Folding {
        case: options.has(O::CASE_INSENSITIVE),
        diacritics: options.has(O::DIACRITIC_INSENSITIVE),
        width: options.has(O::WIDTH_INSENSITIVE),
        equivalent: !options.has(O::LITERAL),
    };
    let folds = folding.case || folding.diacritics || folding.width || folding.equivalent;
    let forced = options.has(O::FORCED_ORDERING);
    // what decides between strings that are otherwise equal
    let mut first = Ordering::Equal;
    let (mut a, mut b) = (Side::new(a), Side::new(b));
    while !a.ended() && !b.ended() {
        let whole = a.folded.is_empty() && b.folded.is_empty();
        // A is a from the start, but for finding out what comes first
        let small = folding.case && (!forced || first.is_ne());
        let (mut x, mut y) = (a.next(small), b.next(small));
        if options.has(O::NUMERIC) && whole && is_digit(x) && is_digit(y) {
            let ((x, digits), (y, others)) = (a.number(), b.number());
            if x != y {
                return x.cmp(&y);
            }
            if forced && first.is_eq() {
                first = digits.cmp(&others);
            }
            continue;
        }
        if x != y {
            if !folds {
                return x.cmp(&y);
            }
            if forced && first.is_eq() {
                first = x.cmp(&y);
            }
            if x < 0x80 && y < 0x80 && !folding.case {
                return x.cmp(&y);
            }
            for (side, c) in [(&mut a, &mut x), (&mut b, &mut y)] {
                if side.folded.is_empty() && *c >= 0xd800 {
                    (*c, side.used) = side.character(side.at);
                }
            }
            let mut skipped = [false; 2];
            if folding.diacritics && a.at > 0 {
                skipped = [(&a, x), (&b, y)].map(|(side, c)| side.folded.is_empty() && is_mark(c));
            }
            match skipped {
                [true, false] => b.used = 0,
                [false, true] => a.used = 0,
                _ => {}
            }
            if skipped == [false; 2] && x != y {
                if a.folded.is_empty() {
                    x = a.fold(x, &folding);
                }
                if a.folded.is_empty() && !b.folded.is_empty() {
                    return x.cmp(&y);
                }
                if b.folded.is_empty() && (a.folded.is_empty() || x != y) {
                    y = b.fold(y, &folding);
                    if b.folded.is_empty() || x != y {
                        return x.cmp(&y);
                    }
                }
                // where a became several characters just now and b had before, they aren't compared: eé is after é
            }
            if !a.folded.is_empty() && !b.folded.is_empty() {
                while a.given < a.folded.len() && b.given < b.folded.len() {
                    let (x, y) = (a.folded[a.given], b.folded[b.given]);
                    if x != y {
                        return x.cmp(&y);
                    }
                    a.given += 1;
                    b.given += 1;
                }
            }
        }
        a.go_on();
        b.go_on();
    }
    if folding.diacritics {
        a.skip_marks();
        b.skip_marks();
    }
    match (a.ended(), b.ended()) {
        (false, _) => Ordering::Greater,
        (_, false) => Ordering::Less,
        _ => first,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// how many units have been read
        pub(super) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    // Strings that are the same for long, or that fold at every place, are read a few times and not more often the longer they are.
    #[test]
    fn work_grows_with_the_length() {
        for (a, b, options) in [
            ("a", "a", 0),
            ("a", "A", 1),
            ("é", "e\u{301}", 0),
            ("e\u{301}\u{323}", "e\u{323}\u{301}", 0),
            ("\u{301}", "\u{301}", 128),
            ("\u{301}\u{302}", "\u{302}\u{301}", 0),
            ("\u{301}", "\u{302}", 128),
            ("a\u{301}", "a", 128),
            ("Ａ", "a", 385),
            ("0", "0", 64),
            ("ß", "ss", 1),
            ("가", "\u{1100}\u{1161}", 0),
        ] {
            let read = |times: usize| {
                READ.set(0);
                let [a, b] = [a, b].map(|s| s.repeat(times).encode_utf16().collect::<Vec<u16>>());
                ordering(&a, &b, NSStringCompareOptions(options));
                READ.get()
            };
            let (some, more) = (read(2_000), read(20_000));
            assert!(more <= 11 * some.max(1), "{a} {b} {options}: {some} and {more}");
        }
    }
}
