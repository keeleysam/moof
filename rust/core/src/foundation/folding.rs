/*!
What [c] and [d] do to a string, in two forms: text, for LIKE and MATCHES, is Foundation's stringByFoldingWithOptions:, with NSWidthInsensitiveSearch among the options, and compared is how the other operators see a string that they compare with these options.
*/

use crate::uregex::{age, grapheme_break, indic_conjunct_break, is_extended_pictographic, GraphemeBreak, IndicConjunctBreak};
use unicode_normalization::char::{canonical_combining_class, decompose_canonical, decompose_compatible};

// Where Foundation's Latin, Greek and Cyrillic end.
pub const EUROPEAN: char = '\u{510}';

/// Unicode is the version of Unicode that a release's Foundation has, such as (7, 0). A character that came later has no case, and isn't a mark.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub struct Unicode(pub u8, pub u8);

impl Unicode {
    pub const NEWEST: Unicode = Unicode(u8::MAX, 0);

    fn has(self, c: char) -> bool {
        self == Unicode::NEWEST || c.is_ascii() || age(c) <= (self.0, self.1)
    }

    pub fn is_mark(self, c: char) -> bool {
        match grapheme_break(c) {
            GraphemeBreak::Extend => match c {
                'ﾞ' | 'ﾟ' => self >= Unicode(6, 0),
                '\u{1f3fb}'..='\u{1f3ff}' => self >= Unicode(11, 0),
                // vowel signs and viramas with a width of their own, which a later Unicode took for marks, or for a while didn't
                '\u{cc0}' | '\u{cc7}' | '\u{cc8}' | '\u{cca}' | '\u{ccb}' | '\u{1715}' | '\u{1b3b}' | '\u{1b3d}' | '\u{1b43}' | '\u{1b44}' | '\u{1baa}' | '\u{1bf2}' | '\u{1bf3}' | '\u{a953}'
                | '\u{a9c0}' => self > Unicode(14, 0),
                '\u{1734}' => self != Unicode(14, 0) && self.has(c),
                '\u{1b35}' => self >= Unicode(12, 0),
                _ => self.has(c),
            },
            GraphemeBreak::Zwj => self < Unicode(9, 0),
            _ => false,
        }
    }
}

// lower gives the characters of c without case. Case folding is the full one: ß becomes ss.
pub fn lower(c: char, unicode: Unicode, mut push: impl FnMut(char)) {
    if c.is_ascii() {
        return push(c.to_ascii_lowercase());
    }
    lower_other(c, unicode, &mut push);
}

// lower_other is lower for a character outside of ASCII. It is one function for all callers, as it brings its tables' code with it.
#[inline(never)]
fn lower_other(c: char, unicode: Unicode, push: &mut dyn FnMut(char)) {
    match c {
        _ if !unicode.has(c) => push(c),
        // Mac OS X 10.4 has the cases of Unicode 4.0
        _ if unicode == Unicode(4, 1) && std::iter::once(c).chain(crate::uregex::fold(c)).any(|c| age(c) > (4, 0)) => push(c),
        // Foundation's Cherokee goes to lower case, not to upper case as Unicode's does, and it doesn't know the old forms of Cyrillic letters
        '\u{13a0}'..='\u{13f5}' if unicode >= Unicode(8, 0) => c.to_lowercase().for_each(push),
        '\u{13a0}'..='\u{13f5}' => push(c),
        '\u{13f8}'..='\u{13fd}' | '\u{1c80}'..='\u{1c88}' | '\u{ab70}'..='\u{abbf}' => push(c),
        _ => crate::uregex::fold(c).for_each(push),
    }
}

// letter is c without its diacritics if it is Latin, Greek or Cyrillic. Others stay, が too, which Unicode takes for か with a mark.
fn letter(c: char) -> char {
    let mut first = None;
    decompose_canonical(c, |part| first = first.or(Some(part)));
    first.filter(|&first| first < EUROPEAN).unwrap_or(c)
}

// usual is the usual form of a full-width or half-width character.
pub fn usual(c: char) -> char {
    if !('\u{ff00}'..='\u{ffef}').contains(&c) {
        return c;
    }
    let mut parts = [None; 2];
    let mut count = 0;
    decompose_compatible(c, |part| {
        if let Some(place) = parts.get_mut(count) {
            *place = Some(part);
        }
        count += 1;
    });
    // ￣ would be a space with a mark, and stays
    parts[0].filter(|_| count == 1).unwrap_or(c)
}

/**
text gives the string without case, without diacritics, or both, and with the usual forms of full-width and half-width characters.

A character stays, a mark too, and what [d] decides about is the marks after it. They go if the character is Latin, Greek or Cyrillic. If it isn't, they stay, but for one below U+0510 that comes directly after a character that nothing else has changed. Marks that stay are put in the order of their combining classes.
*/
pub fn text(s: &str, case: bool, diacritics: bool, unicode: Unicode) -> String {
    let is_mark = |c| unicode.is_mark(c);
    let mut out = String::with_capacity(s.len());
    let mut marks: Vec<char> = Vec::new();
    let mut cs = s.chars().peekable();
    while let Some(c) = cs.next() {
        let base = usual(c);
        let base = if diacritics { letter(base) } else { base };
        // the last character that c becomes, which the marks belong to
        let mut last = base;
        let from = out.len();
        // from 10.6 to 10.9 only a character up to U+FFFF has a case here too
        if case && (base <= '\u{ffff}' || unicode >= Unicode(7, 0) || unicode < DIVISIBLE) {
            lower(base, unicode, |part| {
                last = part;
                // the dot of İ, but not a mark that begins the string
                if !(diacritics && base < EUROPEAN && part != base && is_mark(part)) {
                    out.push(part);
                }
            });
        } else {
            out.push(base);
        }
        if !diacritics || !cs.peek().is_some_and(|&c| is_mark(c)) {
            continue;
        }
        let mut changed = base != c || !out[from..].chars().eq([c]);
        while let Some(mark) = cs.next_if(|&c| is_mark(c)) {
            if last >= EUROPEAN && (changed || mark >= EUROPEAN) {
                decompose_canonical(mark, |part| marks.push(part));
            }
            changed = true;
        }
        if is_mark(last) && !marks.is_empty() {
            marks.insert(0, last);
            out.pop();
        }
        // those of class 0 at the start stay there
        let sorted = marks.iter().take_while(|&&mark| canonical_combining_class(mark) == 0).count();
        marks[sorted..].sort_by_key(|&mark| canonical_combining_class(mark));
        out.extend(marks.drain(..));
    }
    out
}

/**
compared gives a string that is the same for all the strings that [c], [d] or both make equal.

With either, full-width and half-width characters are the same as the usual ones. [d] ignores the marks after any character, though not after a half-width letter that isn't Latin. [c] ignores case only up to U+FFFF.
*/
pub fn compared(s: &str, case: bool, diacritics: bool, unicode: Unicode) -> String {
    let is_mark = |c| unicode.is_mark(c);
    let mut out = String::with_capacity(s.len());
    // whether a mark stays, as one that begins the string does
    let mut keep = true;
    for c in s.chars() {
        if diacritics && is_mark(c) {
            if keep {
                out.push(c);
                keep = false;
            }
            continue;
        }
        let mut base = usual(c);
        keep = base != c && base >= EUROPEAN;
        if diacritics {
            base = letter(base);
        }
        small(base, case, diacritics, unicode, |part| out.push(part));
    }
    out
}

// small gives a character as compared does, without its width or diacritics already.
fn small(base: char, case: bool, diacritics: bool, unicode: Unicode, mut push: impl FnMut(char)) {
    if case && (base <= '\u{ffff}' || unicode < DIVISIBLE) {
        lower(base, unicode, |part| {
            // the dot of İ
            if !(diacritics && part != base && unicode.is_mark(part)) {
                push(part);
            }
        });
    } else {
        push(base);
    }
}

// Part is one character of the canonical decomposition of a string, after [c] and [d].
struct Part {
    c: char,
    // the character of the string that it is from, and which one that is
    of: char,
    from: usize,
    // whether [d] ignores it, as it does a mark
    ignored: bool,
    // whether it does at the end too, which is in a string that begins with Latin, Greek or Cyrillic
    ends: bool,
}

// left_out is whether a search reads a string as if the character weren't in it, as Mac OS X 10.4 and 10.5 do with joiners and a variation selector.
fn left_out(c: char, unicode: Unicode) -> bool {
    unicode < DIVISIBLE && matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0f}')
}

// compatible is the first character of the compatibility decomposition of one, and how many there are.
fn compatible(c: char) -> (char, usize) {
    let (mut first, mut count) = (c, 0);
    decompose_compatible(c, |part| {
        first = if count == 0 { part } else { first };
        count += 1;
    });
    (first, count)
}

/**
collation_form is a character as ICU's collation has it. The digits of every script are the same. A form of other characters, such as １, ¹, ª or ½, differs from those only in a way that [c] ignores.
*/
fn collation_form(c: char, case: bool, mut push: impl FnMut(char)) {
    // the other numbers in circles are ① to ⑩
    let c = match c {
        '❶'..='➓' => char::from_u32('①' as u32 + (c as u32 - '❶' as u32) % 10).unwrap_or(c),
        '⓵'..='⓾' => char::from_u32('①' as u32 + (c as u32 - '⓵' as u32)).unwrap_or(c),
        _ => c,
    };
    let (first, count) = compatible(c);
    let form = count > 1 || first != c;
    // ´ would be a space with a mark, and isn't
    if case && form && (count == 1 || first != ' ') {
        decompose_compatible(c, |part| push(kana(digit(part))));
    } else {
        push(match digit(c) {
            _ if form => c,
            c if case => kana(c),
            c => c,
        });
    }
}

// kana is the large Katakana letter for a Hiragana one or a small one, which are the same to the collation without case.
fn kana(c: char) -> char {
    let katakana = match c {
        'ぁ'..='ゖ' | 'ゝ' | 'ゞ' => c as u32 + 0x60,
        _ => c as u32,
    };
    let large = match char::from_u32(katakana).unwrap_or(c) {
        'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ッ' | 'ャ' | 'ュ' | 'ョ' | 'ヮ' => katakana + 1,
        'ヵ' => 'カ' as u32,
        'ヶ' => 'ケ' as u32,
        _ => katakana,
    };
    char::from_u32(large).unwrap_or(c)
}

// digit is the ASCII digit for a decimal digit of any script, and another character as it is.
fn digit(c: char) -> char {
    let ranges = DIGITS.ranges();
    let after = ranges.partition_point(|&(first, _)| first <= c as u32);
    // each run of them goes from 0 to 9, or several times
    let value = ranges[..after].last().filter(|&&(_, last)| c as u32 <= last).map(|&(first, _)| (c as u32 - first) % 10);
    value.and_then(|value| char::from_digit(value, 10)).unwrap_or(c)
}

// sorted is putting marks in the order of their classes, and forms is whether characters are compared as ICU's collation does it.
fn parts(s: &str, case: bool, diacritics: bool, unicode: Unicode, sorted: bool, forms: bool) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::with_capacity(s.len());
    let european = s.chars().find(|&c| !left_out(c, unicode)).is_some_and(|c| c < EUROPEAN);
    let mut begun = false;
    for (from, of) in s.chars().enumerate().filter(|&(_, c)| !left_out(c, unicode)) {
        let mark = unicode.is_mark(of);
        let mut base = if (case || diacritics) && !mark { usual(of) } else { of };
        if diacritics && !mark {
            base = letter(base);
        }
        let ignored = diacritics && mark && begun;
        let ends = ignored && european;
        begun = true;
        let mut add = |base| {
            decompose_canonical(base, |part| {
                // the iota of ᾳ stays a mark
                let case = case && (part != '\u{345}' || part == of);
                small(part, case, diacritics, unicode, |c| out.push(Part { c, of, from, ignored, ends }));
            });
        };
        if forms {
            collation_form(base, case, add);
        } else {
            add(base);
        }
    }
    let mut at = 0;
    while sorted && at < out.len() {
        let end = out[at..].iter().position(|p| canonical_combining_class(p.c) == 0).map_or(out.len(), |n| at + n);
        out[at..end].sort_by_key(|p| canonical_combining_class(p.c));
        at = end + 1;
    }
    out
}

/**
collated is whether a search for this string goes by ICU's collation, as Foundation's does for a digit and for Devanagari, Bengali and Gujarati, and not by its own rules. The first character that isn't a space, punctuation or a symbol says which.
*/
fn collated(sub: &str) -> bool {
    let digit = |c: char| c.is_ascii_digit() || c <= '\u{ffff}' && c.is_numeric() && DIGITS.contains(c as u32);
    let neither = |c: char| {
        c <= '\u{ffff}'
            && c != '\u{feff}'
            && (!c.is_alphabetic() || CIRCLED_LETTERS.contains(&c))
            && !digit(c)
            && matches!(grapheme_break(c), GraphemeBreak::Other | GraphemeBreak::Control | GraphemeBreak::Cr | GraphemeBreak::Lf)
    };
    sub.chars()
        .find(|&c| !neither(c))
        .is_some_and(|c| matches!(c, '\u{900}'..='\u{950}' | '\u{955}'..='\u{963}' | '\u{966}'..='\u{9fe}' | '\u{a81}'..='\u{aff}' | '\u{a8e0}'..='\u{a8ff}' | '\u{feff}') || digit(c))
}

static DIGITS: std::sync::LazyLock<crate::uregex::Set> = std::sync::LazyLock::new(|| crate::uregex::property("Nd").unwrap_or_default());

// weightless is whether a mark only changes the character before it in ICU's collation, as an accent, an anusvara or a joiner does, where a vowel sign or a virama counts by itself.
fn weightless(c: char) -> bool {
    let mark = matches!(grapheme_break(c), GraphemeBreak::Extend | GraphemeBreak::Zwj | GraphemeBreak::SpacingMark);
    let sign = matches!(c, '\u{900}'..='\u{903}' | '\u{981}'..='\u{983}' | '\u{a81}'..='\u{a83}' | '\u{afa}'..='\u{afc}' | '\u{e33}' | '\u{eb3}' | '\u{345}' | 'ﾞ' | 'ﾟ');
    // the marks of voiced kana count too
    mark && !matches!(c, '\u{3099}' | '\u{309a}') && (sign || !c.is_alphabetic() && canonical_combining_class(c) != 9)
}

// nasal is whether a nasal, a virama and a consonant are what an anusvara and the consonant are to ICU's collation, as न्द is ंद.
fn nasal(letters: [char; 3]) -> bool {
    let [nasal, virama, consonant] = letters.map(|c| c as u32);
    let script = nasal & !0x7f;
    let places = [nasal, virama, consonant].map(|c| c.wrapping_sub(script));
    matches!(
        (script, places),
        (0x900 | 0x980 | 0xa80, [0x19, 0x4d, 0x15..=0x18]) | (0x900 | 0xa80, [0x1e, 0x4d, 0x1a..=0x1d] | [0x23, 0x4d, 0x1f..=0x22] | [0x2e, 0x4d, 0x2a..=0x2d]) | (0x900 | 0xa80, [0x28, 0x4d, 0x15..=0x18 | 0x1a..=0x1d | 0x1f..=0x22 | 0x24..=0x27]) | (0x900, [0x28, 0x4d, 0x36 | 0x38])
    )
}

// Letters to Unicode and symbols to Foundation.
const CIRCLED_LETTERS: std::ops::RangeInclusive<char> = '\u{24b6}'..='\u{24e9}';

// other_width is whether two characters are one in two widths, such as １ and 1.
fn other_width(a: char, b: char) -> bool {
    a != b && usual(a) == usual(b)
}

// word is whether a joiner puts the character together with a letter: a letter or a vowel sign.
fn word(c: char) -> bool {
    c.is_alphabetic() && !c.is_numeric() && !CIRCLED_LETTERS.contains(&c)
}

// Before this version, on Mac OS X 10.4 and 10.5, a part of a character is found, e in é, and [d] ignores case too.
pub const DIVISIBLE: Unicode = Unicode(5, 1);

/// Where a part of a string has to be found.
#[derive(Clone, Copy, PartialEq)]
pub enum Place {
    Start,
    End,
    Anywhere,
}

/**
finds says whether sub is a part of s, as NSString's rangeOfString: finds it: canonically equivalent characters are the same, and a character of s is found whole or not at all, ﬁ with [c] too. An empty sub is nowhere.

What is found doesn't end before a mark, within a Hangul syllable, or after a joiner or a virama that has a letter on both sides, so é written as two characters doesn't have e; with [d] it does. It can begin with a mark, so the acute accent is found in é written so.

If sub begins with a digit or with Devanagari, Bengali or Gujarati, other rules hold, which are those of ICU's collation (see collated). What is found doesn't begin with a mark or with the last consonant of a syllable, and doesn't end before a mark that only changes the character it is on, but does before a vowel sign or a virama. [d] changes nothing. With [c], marks and forms of a character such as １, ¹ and ½ don't count either, and it ends anywhere. The digits of all scripts are the same.

Up to macOS 14 an Indic syllable is letters with marks, and there is no collation. Mac OS X 10.4 and 10.5 find a part of a character too, and compare the characters of all text as the collation does, without those rules for where a match is.
*/
pub fn finds(s: &str, sub: &str, place: Place, case: bool, diacritics: bool, unicode: Unicode) -> bool {
    // one mark is found among several in whatever order they are, and more in the order of their classes or as they are written
    let several = sub.chars().nth(1).is_some();
    let written = || !several || unicode > Unicode(14, 0) && !in_order(s);
    several && finds_in(s, sub, place, case, diacritics, unicode, true) || written() && finds_in(s, sub, place, case, diacritics, unicode, false)
}

// in_order is whether the marks of a string are in the order of their classes.
fn in_order(s: &str) -> bool {
    let mut last = 0;
    s.is_ascii()
        || s.chars().all(|c| {
            let class = canonical_combining_class(c);
            let after = class == 0 || class >= last;
            last = class;
            after
        })
}

// finds_in is finds for one order of the marks: that of their classes if sorted is true.
fn finds_in(s: &str, sub: &str, place: Place, case: bool, diacritics: bool, unicode: Unicode, sorted: bool) -> bool {
    use GraphemeBreak as G;
    let divisible = unicode < DIVISIBLE;
    let case = case || divisible && diacritics;
    // up to macOS 14 an Indic syllable is letters with marks
    let syllables = unicode > Unicode(14, 0);
    let collates = syllables && collated(sub);
    // Mac OS X 10.4 and 10.5 compare everything so, but without [d] not a digit of another script that is looked for
    let forms = collates || divisible && (diacritics || !sub.chars().any(|c| digit(c) != c && compatible(c) == (c, 1)));
    // the collation has only two ways to compare: with all differences, also for [d], or for [c] with none but those of the letters themselves
    let diacritics = diacritics && !collates;
    let (text, part) = (s, sub);
    let mut whole = parts(s, case, diacritics, unicode, sorted, forms);
    let mut sub = parts(sub, case, diacritics, unicode, sorted, forms);
    if collates && case {
        for parts in [&mut whole, &mut sub] {
            parts.retain(|p| !weightless(p.c));
        }
    }
    let Some(first) = sub.first().map(|p| p.c) else {
        return (collates && !text.is_empty() || divisible && !part.is_empty()) && place != Place::End;
    };
    // Mac OS X 10.4 and 10.5 find a mark anywhere with [d]
    if divisible && diacritics && place != Place::End && sub.iter().all(|p| unicode.is_mark(p.c)) {
        return true;
    }
    // and with [c] they find no mark at the end, but for the one in ǆ, which is d and ž to Unicode's compatibility decomposition alone
    let lost = |at: usize| {
        let mark = |w: &Part| {
            let mut count = 0;
            decompose_canonical(w.of, |_| count += 1);
            unicode.is_mark(w.c) && compatible(w.of).1 == count
        };
        divisible && case && !diacritics && at == whole.len() && whole.last().is_some_and(mark)
    };
    // where they don't divide marks that follow each other
    let marks = |at: usize| divisible && !diacritics && at > 0 && at < whole.len() && unicode.is_mark(whole[at - 1].c) && unicode.is_mark(whole[at].c);
    let border = |at: usize| !marks(at) && (divisible || at == 0 || at == whole.len() || whole[at - 1].from != whole[at].from);
    let class = |at: usize| canonical_combining_class(whole[at].c);
    // the consonant that a virama joins to the one before, with marks and joiners between
    let joined_consonant = |at: usize| {
        let before = || whole[..at].iter().rev().map(|w| indic_conjunct_break(w.c));
        indic_conjunct_break(first) == IndicConjunctBreak::Consonant
            && before()
                .take_while(|b| matches!(b, IndicConjunctBreak::Linker | IndicConjunctBreak::Extend))
                .any(|b| b == IndicConjunctBreak::Linker)
            && before().find(|b| !matches!(b, IndicConjunctBreak::Linker | IndicConjunctBreak::Extend)) == Some(IndicConjunctBreak::Consonant)
    };
    // whether such a match can begin within the string: not at a mark
    let inside = first != '\u{feff}' && !matches!(grapheme_break(first), G::Extend | G::SpacingMark);
    let begins = |at: usize| border(at) && (at == 0 || !collates || inside && !joined_consonant(at));
    // what follows a match that ICU's collation finds
    let ends_collated = |at: usize| {
        let nasal = |from: usize| whole.get(from..from + 3).is_some_and(|w| nasal([w[0].c, w[1].c, w[2].c]));
        if nasal(at - 1) || at > 1 && nasal(at - 2) || case && nasal(at) {
            return false;
        }
        let last = class(at - 1);
        // the marks are in the order of their classes
        let marks = whole[at..].iter().map(|w| (canonical_combining_class(w.c), w.c)).take_while(|&(class, _)| class != 0);
        let (next, c) = if last == 0 { marks.min_by_key(|&(class, _)| class) } else { None }.unwrap_or((class(at), whole[at].c));
        if last != 0 && next != 0 {
            return case && next > last;
        }
        case || next == 9 || !weightless(c)
    };
    // whether a joiner or a virama at the end of a match has a letter on both sides, or a joiner an emoji
    let joins = |at: usize| {
        let (last, next) = (whole[at - 1].c, whole[at].c);
        // க்ஷ is one, which no other Tamil letters are since macOS 15
        if last == '\u{bcd}' && next == 'ஷ' && at > 1 && whole[at - 2].c == 'க' {
            return true;
        }
        let virama = |at: usize| class(at) == 9 && whole[at].c <= '\u{ffff}' && unicode.is_mark(whole[at].c);
        let joiner = match last {
            '\u{34f}' => true,
            // from 10.13 to macOS 14 a joiner alone doesn't put two letters together
            '\u{200d}' => syllables || unicode < Unicode(9, 0) || at > 1 && virama(at - 2),
            _ => virama(at - 1) && !(syllables && last == '\u{bcd}'),
        };
        let before = || whole[..at].iter().rev().map(|w| w.c).find(|&c| !unicode.is_mark(c) && c != '\u{200d}');
        // a mark that begins the string counts as a letter
        let before = || before().or((at > 1).then_some('a'));
        joiner && before().is_some_and(|before| word(before) && word(next) || syllables && last == '\u{200d}' && is_extended_pictographic(before) && is_extended_pictographic(next))
    };
    // where the marks that [d] ignores end, from each place in them
    let mut after_marks: Vec<usize> = (0..=whole.len()).collect();
    for at in (0..whole.len()).rev().filter(|&at| whole[at].ignored) {
        after_marks[at] = after_marks[at + 1];
    }
    // whether [d] doesn't ignore the marks here after all, as they are after a letter of another width than the one looked for. A single European mark it does, but not after a half-width letter.
    let counts = |at: usize, wanted: char| {
        let (last, marks) = (&whole[at - 1], &whole[at..after_marks[at]]);
        let ignored = usual(last.of) == last.of && marks.len() == 1 && marks[0].of < EUROPEAN;
        last.c >= EUROPEAN && !marks.is_empty() && !ignored && other_width(last.of, wanted)
    };
    let ends = |at: usize| {
        let Some(next) = whole.get(at) else { return true };
        if !border(at) || divisible {
            return border(at);
        }
        if collates {
            return ends_collated(at);
        }
        let last = &whole[at - 1];
        if diacritics {
            return !counts(at, sub[sub.len() - 1].of);
        }
        let syllable = matches!(
            (grapheme_break(last.of), grapheme_break(next.of)),
            (G::L, G::L | G::V | G::Lv | G::Lvt) | (G::V, G::V | G::T) | (G::T, G::T)
        );
        if unicode.is_mark(next.of) || syllable {
            return false;
        }
        if !syllables {
            return !(last.c == '\u{200d}' && unicode >= Unicode(7, 0) && is_extended_pictographic(next.of) || joins(at));
        }
        let checked = matches!(last.c, '\u{34f}' | '\u{200d}') || class(at - 1) == 9 || matches!(grapheme_break(last.of), G::L | G::V | G::T);
        !(checked && next.c == '\u{200d}' || joins(at))
    };
    // a quick answer for most, in time that grows with the length alone
    if !whole.iter().any(|w| w.ignored) && !sub.iter().any(|p| p.ignored) {
        let all = |parts: &[Part]| parts.iter().map(|p| p.c).collect::<String>();
        if !all(&whole).contains(&all(&sub)) {
            return false;
        }
    }
    // where the marks begin that the string ends in
    let tail = whole.len() - whole.iter().rev().take_while(|w| w.ends && w.ignored).count();
    // the last search among them, as many places to start come to the same one
    let searched = std::cell::Cell::new((0, 0, '\0'));
    let found = |start: usize| {
        let mut at = start;
        // whether the last letter is Latin, Greek or Cyrillic in another width, after which [d] ignores marks at the end of any string
        let mut wide = false;
        let mut before = None;
        for p in &sub {
            // a mark that only one of the two has is left out
            let has = |at: usize| whole.get(at).is_some_and(|w| w.c == p.c);
            if at > start && !p.ignored && !has(at) {
                if before.is_some_and(|before| counts(at, before)) {
                    return false;
                }
                let end = after_marks[at];
                at = match searched.get() {
                    _ if !unicode.is_mark(p.c) => end,
                    (from, to, c) if c == p.c && (from..=to).contains(&at) => to,
                    _ => {
                        let to = (at..end).find(|&at| has(at)).unwrap_or(end);
                        searched.set((at, to, p.c));
                        to
                    }
                };
            }
            if has(at) {
                if !p.ignored && !whole[at].ignored {
                    before = Some(p.of);
                    wide = p.c < EUROPEAN && other_width(p.of, whole[at].of);
                }
                at += 1;
            } else if !p.ignored {
                return false;
            }
        }
        if place == Place::End && divisible {
            let marked = diacritics && whole.last().is_some_and(|w| unicode.is_mark(w.of));
            return !marked && !lost(at) && !marks(at) && whole[at..].iter().all(|w| w.from == whole[at - 1].from);
        }
        if place == Place::End {
            return (at == whole.len() || at >= tail || wide && after_marks[at] == whole.len()) && !lost(whole.len());
        }
        ends(at) && !lost(at)
    };
    match place {
        // which on Mac OS X 10.4 and 10.5 can be any part of the first character
        Place::Start if divisible => (0..whole.len()).take_while(|&start| whole[start].from == whole[0].from).any(found),
        Place::Start => begins(0) && found(0),
        Place::End if divisible => {
            // it begins no later than a part as long as sub would
            let units = |s: &str| s.encode_utf16().count();
            let before = units(text).saturating_sub(units(part));
            let last = text.chars().scan(0, |at, c| (*at < before).then(|| *at += c.len_utf16())).count();
            let last = last + text.chars().skip(last).take_while(|&c| left_out(c, unicode)).count();
            (0..whole.len()).any(|start| whole[start].from <= last && whole[start].c == first && begins(start) && found(start))
        }
        _ => (0..whole.len()).any(|start| whole[start].c == first && begins(start) && found(start)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Foundation's own answers on macOS 27.3, one of each kind. Every character of Unicode has been compared with it.
    #[test]
    fn folds_text_as_foundation_does() {
        for (s, case, diacritics, want) in [
            ("Straße ﬃ İ ς", true, false, "strasse ffi i\u{307} σ"),
            ("Ꭰꭰᏸ \u{1c80} Ａ 𐐀", true, false, "ꭰꭰᏸ \u{1c80} a 𐐨"),
            ("Ça e\u{301} ŉ ø", false, true, "Ca e ŉ ø"),
            ("ΐ İ Å", true, true, "ι i a"),
            // a mark of another script goes only after a European letter
            ("a\u{94d} क\u{94d} ก\u{e31} が", false, true, "a क\u{94d} ก\u{e31} が"),
            ("ᄒ\u{301} 😀\u{301}", false, true, "ᄒ 😀"),
            ("\u{301}\u{301}a", false, true, "\u{301}a"),
            ("\u{301}A", true, true, "\u{301}a"),
            // which the letter is after it has lost its case
            ("ﬁ\u{94d} ẞ\u{e31}", true, true, "fi ss"),
            // a mark below U+0510 stays after another mark or a letter that has changed
            ("क\u{93c}\u{301} क\u{301}\u{302}", false, true, "क\u{93c}\u{301} क\u{302}"),
            ("Ａ\u{94d} ｶ\u{301} Ⲝ\u{301}", true, true, "a カ\u{301} ⲝ\u{301}"),
            // and the marks are sorted, also where Unicode wouldn't
            ("\u{64b}\u{20dd}", false, true, "\u{20dd}\u{64b}"),
        ] {
            assert_eq!(text(s, case, diacritics, Unicode::NEWEST), want, "{s}");
        }
    }

    #[test]
    fn finds_digits_as_foundation_does() {
        // without options, with [c], with [d] and with both
        for (s, sub, want) in [
            ("１", "1", [false, true, false, true]),
            ("1", "１", [false, true, false, true]),
            ("１", "１", [true; 4]),
            ("a１b", "1Ｂ", [false, true, false, true]),
            ("Ａ1", "Ａ１", [false, true, true, true]),
            ("＋1", "+1", [false, true, false, true]),
            ("+a", "＋a", [false, true, true, true]),
            ("a", "Ａ", [false, true, false, true]),
            // a digit of any script
            ("١", "1", [true; 4]),
            ("1२", "１2", [false, true, false, true]),
            ("𝟏", "1", [false, true, false, true]),
            ("m²", "2", [false, true, false, true]),
            ("⑩½", "101", [false; 4]),
            ("⑩½", "101⁄2", [false, true, false, true]),
            // [d] doesn't take off an accent either
            ("1é", "1e", [false, true, false, true]),
            ("1é", "1e\u{301}", [true; 4]),
            // but does where the first letter isn't a digit
            ("é1", "e1", [false, false, true, true]),
            ("1ª", "1a", [false, true, false, true]),
            ("1´", "1 ", [false; 4]),
            // numbers in circles are the same whatever the circle
            ("1❷", "1②", [true; 4]),
            ("1➉", "1⓾", [true; 4]),
            // the two kinds of kana and their sizes, but not a voiced one
            ("1か", "1カ", [false, true, false, true]),
            ("1ｯ", "1つ", [false, true, false, true]),
            ("1が", "1か", [false; 4]),
            ("1が", "1ガ", [false, true, false, true]),
        ] {
            for (options, want) in [(false, false), (true, false), (false, true), (true, true)].into_iter().zip(want) {
                assert_eq!(finds(s, sub, Place::Anywhere, options.0, options.1, Unicode::NEWEST), want, "{sub} in {s}, {options:?}");
            }
        }
    }

    // [d] and marks after a letter that the two have in different widths
    #[test]
    fn finds_letters_of_another_width_with_marks() {
        for (s, sub, place, want) in [
            ("ｶﾞ", "カ", Place::Start, false),
            ("ｶﾞ", "ｶ", Place::Start, true),
            ("ｶ\u{301}", "カ", Place::Start, false),
            ("カ\u{301}", "ｶ", Place::Start, true),
            ("カﾞ", "ｶ", Place::Start, false),
            ("カﾞ", "カ", Place::Start, true),
            ("ｶﾞア", "カア", Place::Anywhere, false),
            ("ｅ\u{301}", "e", Place::Start, true),
            ("ｅ\u{301}", "e", Place::End, true),
            ("ｅ\u{301}", "ｅ", Place::End, false),
            ("e\u{301}", "ｅ", Place::End, true),
        ] {
            assert_eq!(finds(s, sub, place, false, true, Unicode::NEWEST), want, "{sub} in {s}");
        }
    }

    // Mac OS X 10.4 and 10.5 go by the collation for all text, and [d] ignores as much as [c] there. The releases up to macOS 14 don't for any.
    #[test]
    fn finds_digits_by_release() {
        for (s, sub, old, later) in [
            ("１", "1", [false, true, true, true], [false, true, true, true]),
            ("١", "1", [true; 4], [false; 4]),
            ("1", "١", [false, false, true, true], [false; 4]),
            ("½", "1", [false, true, true, true], [false; 4]),
            ("ª", "a", [false, true, true, true], [false; 4]),
            ("⑴", "(", [false, true, true, true], [false; 4]),
            ("あ", "ｱ", [false, true, true, true], [false; 4]),
            ("ǆ", "Ǆ", [false, true, true, true], [false, true, false, true]),
        ] {
            for (at, options) in [(false, false), (true, false), (false, true), (true, true)].into_iter().enumerate() {
                let answer = |unicode| finds(s, sub, Place::Anywhere, options.0, options.1, unicode);
                assert_eq!((answer(Unicode(4, 1)), answer(Unicode(5, 0))), (old[at], old[at]), "{sub} in {s}, {options:?}");
                assert_eq!((answer(Unicode(5, 1)), answer(Unicode(14, 0))), (later[at], later[at]), "{sub} in {s}, {options:?}");
            }
        }
    }

    #[test]
    fn compares_as_foundation_does() {
        for (s, case, diacritics, want) in [
            ("Ａ＊ｶ ￣", false, true, "A*カ ￣"),
            ("Ａß 𐐀", true, false, "ass 𐐀"),
            ("क\u{94d} ก\u{e31} が \u{94d}\u{94d}", false, true, "क ก が "),
            ("\u{94d}\u{301}aﾞ", false, true, "\u{94d}a"),
            ("ｶﾞ", false, true, "カﾞ"),
            ("É\u{301}", true, true, "e"),
        ] {
            assert_eq!(compared(s, case, diacritics, Unicode::NEWEST), want, "{s}");
        }
    }
}
