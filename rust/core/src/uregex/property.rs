//! Unicode properties: their names, the characters that have them, and case.

use alloc::string::String;
use alloc::vec::Vec;

use super::apple;
use super::set::Set;
use super::tables::*;

/// Where the values of a property are.
pub(crate) enum Property {
    Binary(u8),
    Enumerated(u8),
    GeneralCategory,
    NumericValue,
    Age,
    ScriptExtensions,
    IdentifierType,
}

/// One value for every code point, as runs of equal values. Each run is a varint: its length less one, above `bits` bits of value.
pub(crate) struct Partition {
    pub bits: u8,
    pub runs: &'static [u8],
}

fn varint(bytes: &[u8], at: &mut usize) -> u32 {
    let mut n = 0;
    let mut shift = 0;
    loop {
        let byte = bytes[*at];
        *at += 1;
        n |= u32::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return n;
        }
        shift += 7;
    }
}

impl Partition {
    /// The code points whose value passes the test.
    fn set_of(&self, wanted: impl Fn(usize) -> bool) -> Set {
        let mut set = Set::new();
        let (mut at, mut first) = (0, 0);
        while at < self.runs.len() {
            let n = varint(self.runs, &mut at);
            let next = first + (n >> self.bits) + 1;
            if wanted((n & ((1 << self.bits) - 1)) as usize) {
                set.add_range(first, next - 1);
            }
            first = next;
        }
        set
    }

    /// The value of one code point, found from the nearest run before it that the index has.
    fn value(&self, index: &[(u32, u16)], c: u32) -> usize {
        let i = index.partition_point(|&(first, _)| first <= c);
        let (mut first, at) = index[i.saturating_sub(1)];
        let mut at = usize::from(at);
        loop {
            let n = varint(self.runs, &mut at);
            first += (n >> self.bits) + 1;
            if c < first || at >= self.runs.len() {
                return (n & ((1 << self.bits) - 1)) as usize;
            }
        }
    }
}

fn general_category(mask: u32) -> Set {
    GENERAL_CATEGORY.set_of(|category| mask >> category & 1 != 0)
}

/// Whose properties the characters from U+F7F0 to U+F8FF have: Unicode's, for which they are for private use, or those that Apple's ICU has for them.
#[derive(Clone, Copy)]
struct Properties {
    icu: u32,
    apple: bool,
}

/*
Apple's characters as older versions of its ICU have them, in what differs from the table, which is that of the newest.

- The first of them came later, and before that they are like the others that are for private use.
- In ICU 3.2, which is that of Mac OS X 10.4, all of them are symbols like U+F850, but for the first marks. The script is that of all symbols even for those that came later.
- From ICU 3.6 to 57 some of the marks have a combining class.
*/
const LIKE_SYMBOLS: u32 = 35;
const SYMBOL: u32 = 0xf850;
const FIRST_MARKS: core::ops::RangeInclusive<u32> = 0xf870..=0xf87f;
const COMBINING_CLASSES: [(u32, u32, usize); 2] = [(0xf88a, 0xf895, 107), (0xf89f, 0xf89f, 18)];

/// The first of Apple's characters that a version has.
fn first_apple(icu: u32) -> u32 {
    match icu {
        ..=45 => 0xf802,
        46..=75 => 0xf7f3,
        _ => apple::FIRST,
    }
}

/// The value of one of Apple's characters.
fn apples<T: Copy>(values: &[(u16, T)], c: u32) -> T {
    values[values.partition_point(|&(first, _)| u32::from(first) <= c) - 1].1
}

/// A binary property as Unicode has it: a union and difference of general categories and other binary properties, and then the places where it differs from that.
fn binary(property: usize) -> Set {
    let data = BINARY[property];
    let terms = usize::from(data[0]);
    let mut set = Set::new();
    for &term in &data[1..=terms] {
        let id = usize::from(term & 0x7f);
        let other = if id < 32 { general_category(1 << id) } else { binary(id - 32) };
        if term & 0x80 == 0 {
            set.union(&other);
        } else {
            set.subtract(&other);
        }
    }
    // The rest is a list of the code points at which membership changes, each written as the distance from the one before. Changing membership there is the symmetric difference with the ranges between them.
    let mut difference = Set::new();
    let (mut at, mut boundary, mut start) = (1 + terms, 0, None);
    while at < data.len() {
        boundary += varint(data, &mut at);
        match start.take() {
            None => start = Some(boundary),
            Some(first) => difference.add_range(first, boundary - 1),
        }
    }
    if let Some(first) = start {
        difference.add_range(first, 0x10ffff);
    }
    let mut both = set.clone();
    both.intersect(&difference);
    set.union(&difference);
    set.subtract(&both);
    set
}

/// A name as it is compared: without case, spaces, hyphens and underscores.
fn normalize(name: &str) -> String {
    name.chars().filter(|&c| !matches!(c, '-' | '_' | ' ' | '\t'..='\r')).map(|c| c.to_ascii_lowercase()).collect()
}

/// The number of the record that has the name, in a list of records separated by semicolons, each of names separated by commas.
fn find(records: &str, name: &str) -> Option<usize> {
    let name = normalize(name);
    if name.is_empty() {
        return None;
    }
    records.split(';').position(|record| record.split(',').any(|other| other == name))
}

/// Whether two names are the same apart from case, spaces, hyphens and underscores.
fn same(name: &str, normalized: &str) -> bool {
    normalize(name) == normalized
}

/// A number as C's strtod reads it, when it reads the whole of the text.
fn number(text: &str) -> Option<f64> {
    let text = text.trim_start_matches(|c| matches!(c, ' ' | '\t'..='\r'));
    let (sign, unsigned) = match text.as_bytes().first() {
        Some(b'-') => (-1.0, &text[1..]),
        Some(b'+') => (1.0, &text[1..]),
        _ => (1.0, text),
    };
    let Some(hex) = unsigned.strip_prefix("0x").or_else(|| unsigned.strip_prefix("0X")) else {
        return text.parse().ok();
    };
    let (mut value, mut unit, mut digits) = (0.0, None, 0);
    for c in hex.chars() {
        match (c.to_digit(16), unit) {
            (Some(digit), None) => value = value * 16.0 + f64::from(digit),
            (Some(digit), Some(place)) => {
                value += f64::from(digit) * place;
                unit = Some(place / 16.0);
            }
            (None, None) if c == '.' => {
                unit = Some(1.0 / 16.0);
                continue;
            }
            _ => return None,
        }
        digits += 1;
    }
    (digits > 0).then_some(sign * value)
}

/// The numbers of a version such as "3.0.1", read as ICU's u_versionFromString reads them.
fn version(text: &str) -> [u8; 4] {
    let mut version = [0; 4];
    let mut rest = text;
    for part in &mut version {
        let trimmed = rest.trim_start_matches(|c| matches!(c, ' ' | '\t'..='\r'));
        let negative = trimmed.starts_with('-');
        let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
        let end = unsigned.find(|c: char| !c.is_ascii_digit()).unwrap_or(unsigned.len());
        if end == 0 {
            break;
        }
        // Too large a number becomes the largest, and the low eight bits of that are kept.
        let value = unsigned[..end].parse::<u32>().unwrap_or(u32::MAX);
        *part = if negative && value != u32::MAX { value.wrapping_neg() as u8 } else { value as u8 };
        match unsigned[end..].strip_prefix('.') {
            Some(after) => rest = after,
            None => break,
        }
    }
    version
}

/// Spaces at the start and end removed and runs of them made one, as ICU does to an age. None when the result is too long for ICU.
fn collapse_spaces(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    let joined = words.join(" ");
    (joined.len() < 128).then_some(joined)
}

impl Properties {
    // The set, with those of Apple's characters whose value passes the test instead of what it has of them.
    fn with<T: Copy>(self, set: Set, values: &[(u16, T)], wanted: impl Fn(T) -> bool) -> Set {
        self.with_from(first_apple(self.icu), set, values, wanted)
    }

    fn with_from<T: Copy>(self, first: u32, mut set: Set, values: &[(u16, T)], wanted: impl Fn(T) -> bool) -> Set {
        if self.apple && !values.is_empty() {
            set.subtract(&[(first, apple::LAST)].into_iter().collect());
            for (i, &(from, value)) in values.iter().enumerate() {
                let (from, to) = (first.max(from.into()), values.get(i + 1).map_or(apple::LAST, |next| u32::from(next.0) - 1));
                if from <= to && wanted(value) {
                    set.add_range(from, to);
                }
            }
            if self.icu <= LIKE_SYMBOLS {
                let others: Set = [(first, FIRST_MARKS.start() - 1), (FIRST_MARKS.end() + 1, apple::LAST)].into_iter().collect();
                if wanted(apples(values, SYMBOL)) {
                    set.union(&others);
                } else {
                    set.subtract(&others);
                }
            }
        }
        set
    }

    fn general_category(self, mask: u32) -> Set {
        self.with(general_category(mask), apple::GENERAL_CATEGORY, |category| mask >> category & 1 != 0)
    }

    fn binary(self, property: u8) -> Set {
        self.with(binary(property.into()), values_of(apple::BINARY, property), |value| value != 0)
    }

    fn enumerated(self, property: u8, wanted: usize) -> Set {
        let (partition, _) = ENUMERATED[usize::from(property)];
        let first = if property == SCRIPT && self.icu <= LIKE_SYMBOLS { apple::FIRST } else { first_apple(self.icu) };
        let mut set = self.with_from(first, partition.set_of(|value| value == wanted), values_of(apple::ENUMERATED, property), |value| {
            usize::from(value) == wanted
        });
        if self.apple && property == COMBINING_CLASS_PROPERTY && (LIKE_SYMBOLS + 1..=57).contains(&self.icu) {
            for (first, last, class) in COMBINING_CLASSES {
                set.subtract(&[(first, last)].into_iter().collect());
                if wanted == class {
                    set.add_range(first, last);
                }
            }
        }
        set
    }
}

// Apple's values of a property, or none where they are Unicode's.
fn values_of(all: &'static [(u8, &'static [(u16, u8)])], property: u8) -> &'static [(u16, u8)] {
    all.iter().find(|(other, _)| *other == property).map_or(&[], |(_, values)| values)
}

fn category_mask(name: &str) -> Option<u32> {
    find(CATEGORY_NAMES, name).map(|i| CATEGORY_MASKS[i])
}

const COMBINING_CLASS_PROPERTY: u8 = 2;
const SCRIPT: u8 = 9;
const GRAPHEME: u8 = 17;

fn script(name: &str) -> Option<usize> {
    find(ENUMERATED[usize::from(SCRIPT)].1, name)
}

fn script_extensions(of: Properties, script: usize) -> Set {
    // The numbers of the lists that have the script, from 1.
    let mut lists = Vec::new();
    let (mut at, mut number) = (0, 1);
    while at < SCRIPT_LISTS.len() {
        let next = at + 1 + usize::from(SCRIPT_LISTS[at]);
        if SCRIPT_LISTS[at + 1..next].iter().any(|&s| usize::from(s) == script) {
            lists.push(number);
        }
        at = next;
        number += 1;
    }
    // A code point without a list has its own script alone.
    let mut set = of.enumerated(SCRIPT, script);
    set.intersect(&SCRIPT_EXTENSIONS.set_of(|list| list == 0));
    set.union(&SCRIPT_EXTENSIONS.set_of(|list| lists.contains(&list)));
    set
}

/// ICU's UnicodeSet::applyPropertyAlias: `property=value`, or with an empty value a general category, a script or a binary property.
fn apply_alias(of: Properties, property: &str, value: &str) -> Option<Set> {
    if !property.is_ascii() || !value.is_ascii() {
        return None;
    }
    // ICU looks the names up as C strings.
    let property = property.split('\0').next().unwrap_or_default();
    if value.is_empty() {
        return bare(of, property);
    }
    let value = value.split('\0').next().unwrap_or_default();
    Some(match PROPERTIES[find(PROPERTY_NAMES, property)?] {
        Property::Binary(p) => {
            let mut set = of.binary(p);
            if find(BOOLEAN_NAMES, value)? == 0 {
                set.complement();
            }
            set
        }
        Property::Enumerated(p) => {
            let (_, names) = ENUMERATED[usize::from(p)];
            let wanted = find(names, value).or_else(|| {
                // A combining class may be any number from 0 to 255, whether it is used or not.
                let n = number(value).filter(|n| (0.0..=255.0).contains(n) && f64::from(*n as u8) == *n)?;
                (names == COMBINING_CLASS_NAMES).then_some(n as usize)
            })?;
            of.enumerated(p, wanted)
        }
        Property::GeneralCategory => of.general_category(category_mask(value)?),
        Property::NumericValue => {
            let n = number(value)?;
            of.with(NUMERIC_VALUE.set_of(|i| NUMBERS[i] == n), apple::NUMERIC_VALUE, |value| value == n)
        }
        Property::Age => {
            let limit = version(&collapse_spaces(value)?);
            AGE.set_of(|i| {
                let (major, minor) = AGES[i];
                i > 0 && [major, minor, 0, 0] <= limit
            })
        }
        Property::ScriptExtensions => script_extensions(of, script(value)?),
        Property::IdentifierType => {
            let kind = find(IDENTIFIER_TYPE_NAMES, value)?;
            IDENTIFIER_TYPE.set_of(|i| IDENTIFIER_TYPE_MASKS[i] >> kind & 1 != 0)
        }
    })
}

/// A name with no value.
fn bare(of: Properties, name: &str) -> Option<Set> {
    if let Some(mask) = category_mask(name) {
        return Some(of.general_category(mask));
    }
    if let Some(script) = script(name) {
        return Some(of.enumerated(SCRIPT, script));
    }
    if let Some(i) = find(PROPERTY_NAMES, name) {
        if let Property::Binary(p) = PROPERTIES[i] {
            let mut set = of.binary(p);
            // C's functions, which ICU 3.2 has for these two, leave out more
            let left_out: &[&str] = match name {
                _ if of.icu > LIKE_SYMBOLS => &[],
                _ if same(name, "print") => &["C"],
                _ if same(name, "graph") => &["Cf"],
                _ => &[],
            };
            left_out.iter().filter_map(|name| category_mask(name)).for_each(|mask| set.subtract(&of.general_category(mask)));
            return Some(set);
        }
    }
    if same(name, "any") {
        Some([(0, 0x10ffff)].into_iter().collect())
    } else if same(name, "ascii") {
        Some([(0, 0x7f)].into_iter().collect())
    } else if same(name, "assigned") {
        let mut set = of.general_category(category_mask("Cn")?);
        set.complement();
        Some(set)
    } else {
        None
    }
}

/// What ICU's UnicodeSet makes of `\p{text}`, without the forms that regular expressions add.
fn unicode_set(of: Properties, text: &str) -> Option<Set> {
    if text.contains('}') {
        return None;
    }
    let (property, value) = text.split_once('=').unwrap_or((text, ""));
    apply_alias(of, property, value)
}

/// Whether two texts are equal when both are case folded.
fn equal_ignoring_case(a: &str, b: &str) -> bool {
    a.chars().flat_map(fold).eq(b.chars().flat_map(fold))
}

/// The \w of regular expressions.
fn word(of: Properties) -> Option<Set> {
    let mut set = unicode_set(of, "Alphabetic")?;
    for name in ["M", "Nd", "Pc"] {
        set.union(&unicode_set(of, name)?);
    }
    set.add_range(0x200c, 0x200d);
    Some(set)
}

/// The names that regular expressions take for Java's sake and that begin with "java".
fn java(of: Properties, name: &str) -> Option<Set> {
    let categories = |names: &[&str]| {
        let mask = names.iter().filter_map(|name| category_mask(name)).fold(0, |all, mask| all | mask);
        of.general_category(mask)
    };
    let ignorable = |mut set: Set| {
        set.union(&categories(&["Cf"]));
        for (first, last) in [(0, 8), (0x0e, 0x1b), (0x7f, 0x9f)] {
            set.add_range(first, last);
        }
        set
    };
    let range = |ranges: &[(u32, u32)]| ranges.iter().copied().collect();
    Some(match name {
        "javaDefined" => {
            let mut set = categories(&["Cn"]);
            set.complement();
            set
        }
        "javaDigit" => categories(&["Nd"]),
        "javaIdentifierIgnorable" => ignorable(Set::new()),
        "javaISOControl" => range(&[(0, 0x1f), (0x7f, 0x9f)]),
        "javaJavaIdentifierPart" => ignorable(categories(&["L", "Sc", "Pc", "Nd", "Nl", "Mc", "Mn"])),
        "javaJavaIdentifierStart" => categories(&["L", "Nl", "Sc", "Pc"]),
        "javaLetter" => categories(&["L"]),
        "javaLetterOrDigit" => categories(&["L", "Nd"]),
        "javaLowerCase" => categories(&["Ll"]),
        "javaMirrored" => unicode_set(of, "Bidi_Mirrored")?,
        "javaSpaceChar" => categories(&["Z"]),
        "javaSupplementaryCodePoint" => range(&[(0x10000, 0x10ffff)]),
        "javaTitleCase" => categories(&["Lt"]),
        "javaUnicodeIdentifierStart" => categories(&["L", "Nl"]),
        "javaUnicodeIdentifierPart" => ignorable(categories(&["L", "Pc", "Nd", "Nl", "Mc", "Mn"])),
        "javaUpperCase" => categories(&["Lu"]),
        "javaValidCodePoint" => range(&[(0, 0x10ffff)]),
        "javaWhitespace" => {
            let mut set = categories(&["Z"]);
            set.subtract(&range(&[(0xa0, 0xa0), (0x2007, 0x2007), (0x202f, 0x202f)]));
            set.add_range(9, 0x0d);
            set.add_range(0x1c, 0x1f);
            set
        }
        _ => return None,
    })
}

/// ICU's RegexCompile::createSetForProperty, without the negation.
fn regex_property(of: Properties, name: &str, ignore_case: bool) -> Option<Set> {
    let close = |mut set: Set| {
        if ignore_case {
            set.close_over_case();
        }
        set
    };
    if let Some(set) = unicode_set(of, name) {
        return Some(close(set));
    }
    // These two and the blocks below are not closed over case.
    if equal_ignoring_case(name, "word") {
        return word(of);
    }
    if name == "all" {
        return Some([(0, 0x10ffff)].into_iter().collect());
    }
    if let Some(block) = name.strip_prefix("In").filter(|rest| !rest.is_empty()) {
        return apply_alias(of, "Block", block);
    }
    if let Some(rest) = name.strip_prefix("Is").filter(|rest| !rest.is_empty()) {
        if rest.contains('=') {
            return None;
        }
        let assigned = equal_ignoring_case(rest, "assigned");
        let rest = if assigned {
            "unassigned"
        } else if equal_ignoring_case(rest, "TitleCase") {
            "Titlecase_Letter"
        } else {
            rest
        };
        let mut set = close(unicode_set(of, rest)?);
        if assigned {
            set.complement();
        }
        return Some(set);
    }
    java(of, name).map(close)
}

const UNICODE: Properties = Properties {
    icu: super::ICU_VERSION,
    apple: false,
};

/**
The characters of `\p{name}` in a regular expression, where `name` is the text between the braces. `[:name:]` takes the same names. `None` when ICU refuses the name.

The name is a general category, a script or a binary property, or `property=value`, or one of the forms that are there for Java's sake. Names are matched as ICU matches them: without regard to case, spaces, hyphens and underscores, except in the Java forms.

For `\P{name}` or `[:^name:]`, take the complement. In a pattern that ignores case, use [`property_ignoring_case`].
*/
pub fn property(name: &str) -> Option<Set> {
    regex_property(UNICODE, name, false)
}

/// The characters of `\p{name}` in a pattern that ignores case, before any negation. ICU closes some of the forms over case and not others (`word`, `all` and `InBlock`), so this is not always `property` followed by `close_over_case`.
pub fn property_ignoring_case(name: &str) -> Option<Set> {
    regex_property(UNICODE, name, true)
}

/// The full default case folding of a character, one to three characters, as ICU's u_strFoldCase with U_FOLD_CASE_DEFAULT.
pub fn fold(c: char) -> impl Iterator<Item = char> {
    let code = u32::from(c);
    let mut folded = [Some(c), None, None];
    if let Some(full) = u16::try_from(code).ok().and_then(|code| FULL_FOLDS.binary_search_by_key(&code, |full| full[0]).ok()) {
        for (to, &from) in folded.iter_mut().zip(&FULL_FOLDS[full][1..]) {
            *to = char::from_u32(from.into()).filter(|&c| c != '\0');
        }
    } else {
        // Runs can overlap, as when every other character of a stretch is mapped one way and those between another way.
        let after = FOLDS.partition_point(|&(word, _)| word & 0x1f_ffff <= code);
        for &(word, delta) in FOLDS[..after].iter().rev() {
            let (first, count, stride) = case_run(word);
            if code - first < count * stride && (code - first) % stride == 0 {
                folded[0] = char::from_u32(code.wrapping_add_signed(delta));
                break;
            }
            // No run is longer than this.
            if code - first >= 2 * 1023 {
                break;
            }
        }
    }
    folded.into_iter().flatten()
}

/// Adds the characters whose full case folding is that of the text, if it is more than one character: ß and ẞ for ss.
pub(crate) fn add_folding_to(text: &str, set: &mut Set) {
    let same = |c: &char| text.chars().flat_map(fold).eq(fold(*c));
    FULL_FOLDS.iter().filter_map(|full| char::from_u32(full[0].into())).filter(same).for_each(|c| set.add(c.into()));
}

/// The first code point of a run of the case tables, the number of code points in it, and the step between them.
pub(crate) fn case_run(word: u32) -> (u32, u32, u32) {
    (word & 0x1f_ffff, word >> 21 & 0x3ff, 1 + (word >> 31))
}

/// The version of Unicode that a character came with, such as `(5, 1)`; `(0, 0)` for one that isn't assigned.
pub fn age(c: char) -> (u8, u8) {
    AGES[AGE.value(&[(0, 0)], c.into())]
}

/// The version of Unicode that a version of ICU has. The newest one's is all of the tables.
fn unicode(icu: u32) -> (u8, u8) {
    match icu {
        ..=34 => (4, 1),
        35..=36 => (5, 0),
        37..=43 => (5, 1),
        44..=45 => (5, 2),
        46..=48 => (6, 0),
        49 => (6, 1),
        50..=51 => (6, 2),
        52..=53 => (6, 3),
        54..=55 => (7, 0),
        56..=57 => (8, 0),
        58..=59 => (9, 0),
        60..=61 => (10, 0),
        62..=63 => (11, 0),
        64 => (12, 0),
        65 => (12, 1),
        66..=69 => (13, 0),
        70..=71 => (14, 0),
        72..=73 => (15, 0),
        74..=75 => (15, 1),
        76..=77 => (16, 0),
        _ => (u8::MAX, 0),
    }
}

/// The characters that a version of ICU doesn't have yet.
fn newer(icu: u32) -> Set {
    let unicode = unicode(icu);
    AGE.set_of(|i| AGES[i] > unicode)
}

/*
The properties and values that came with a later version, by the first of their names. A value is written with its property.

Most came with a version of Unicode. The values are only those that something shows to be missing, and a script or a block that is newer has no characters in an older version anyway.
*/
const NEWER: [(&str, u32); 45] = [
    ("alnum", 36),
    ("patsyn", 36),
    ("patws", 36),
    ("gcb", 36),
    ("wb", 36),
    ("sb", 36),
    ("sc=zzzz", 36),
    ("gcb=sm", 40),
    ("gcb=pp", 40),
    ("wb=extend", 40),
    ("wb=nl", 40),
    ("wb=mb", 40),
    ("sb=sc", 40),
    ("sb=ex", 40),
    ("jt=l", 40),
    ("cased", 44),
    ("ci", 44),
    ("cwl", 44),
    ("cwu", 44),
    ("cwt", 44),
    ("cwcf", 44),
    ("cwcm", 44),
    ("cwkcf", 44),
    ("lb=cp", 44),
    ("scx", 46),
    ("ccc=ata", 46),
    ("bpt", 52),
    ("wb=sq", 52),
    ("wb=dq", 52),
    ("wb=hl", 52),
    ("emoji", 57),
    ("epres", 57),
    ("emod", 57),
    ("ebase", 57),
    ("ri", 58),
    ("ecomp", 60),
    ("pcm", 60),
    ("extpict", 62),
    ("inpc", 63),
    ("insc", 63),
    ("vo", 63),
    ("idsu", 74),
    ("idstatus", 75),
    ("idtype", 75),
    ("mcm", 76),
];

// The same for names whose others an older version has: STerm, Inherited and Qaai.
const NEWER_NAMES: [(&str, u32); 3] = [("word", 46), ("sc=zinh", 46), ("sentenceterminal", 58)];

/// Whether a name is that of a binary property.
pub(crate) fn is_binary(name: &str) -> bool {
    find(PROPERTY_NAMES, name).is_some_and(|i| matches!(PROPERTIES[i], Property::Binary(_)))
}

/// Whether a version of ICU doesn't have a name yet: that of a property, a script, or a property with a value.
pub(crate) fn is_newer(icu: u32, name: &str) -> bool {
    if icu >= super::ICU_VERSION {
        return false;
    }
    let (property, value) = name.split_once('=').unwrap_or((name, ""));
    let (mut property, mut value) = (normalize(property), normalize(value));
    let usual = |names: &'static str, name: &str| find(names, name).and_then(|i| names.split(';').nth(i)).map(|names| names.split(',').next().unwrap_or(names));
    if value.is_empty() && script(&property).is_some() {
        (property, value) = (String::from("sc"), property);
    }
    let newer = |names: &[(&str, u32)], property: &str, value: &str| {
        let is = |key: &str| key.split_once('=').map_or(key == property, |(p, v)| p == property && v == value);
        names.iter().any(|&(key, first)| icu < first && is(key))
    };
    let first = usual(PROPERTY_NAMES, &property);
    if newer(&NEWER_NAMES, first.filter(|_| !value.is_empty()).unwrap_or(&property), &value) {
        return true;
    }
    let values = find(PROPERTY_NAMES, &property).and_then(|i| match PROPERTIES[i] {
        Property::Enumerated(p) => Some(ENUMERATED[usize::from(p)].1),
        _ => None,
    });
    let first_value = values.and_then(|names| usual(names, &value));
    // the short names of blocks came with Unicode 6.1, but for these two
    let short = first == Some("blk") && first_value == Some(&value) && !matches!(value.as_str(), "ascii" | "greek");
    let several = || {
        values
            .zip(find(BLOCK_NAMES, &value))
            .and_then(|(names, i)| names.split(';').nth(i))
            .is_some_and(|names| names.contains(','))
    };
    icu < 49 && short && several() || newer(&NEWER, first.unwrap_or(&property), first_value.unwrap_or(&value))
}

/// A property as a version of ICU has it, in which the characters that it doesn't have yet are as those that aren't assigned. A block is the same whether its characters are assigned or not.
pub(crate) fn property_for(icu: u32, apple: bool, name: &str, ignore_case: bool) -> Option<Set> {
    Some(as_of(icu, name, regex_property(Properties { icu, apple }, name, ignore_case)?))
}

/// The same for a property in a set that UnicodeSet reads, which has none of the names that regular expressions add.
pub(crate) fn unicode_set_property_for(icu: u32, apple: bool, name: &str) -> Option<Set> {
    Some(as_of(icu, name, unicode_set(Properties { icu, apple }, name)?))
}

fn as_of(icu: u32, name: &str, mut set: Set) -> Set {
    let block = ["In", "in", "Block", "block", "blk"].iter().any(|start| name.starts_with(start));
    if icu < super::ICU_VERSION && !block {
        const UNASSIGNED: u32 = 0x378;
        if set.contains(UNASSIGNED) {
            set.union(&newer(icu));
        } else {
            set.subtract(&newer(icu));
        }
    }
    set
}

/// Set::close_over_case as a version of ICU does it, without the characters that it doesn't have yet.
pub(crate) fn close_over_case_for(icu: u32, set: &mut Set) {
    let before = (icu < super::ICU_VERSION).then(|| set.clone());
    set.close_over_case();
    if let Some(before) = before {
        set.subtract(&newer(icu));
        set.union(&before);
    }
}

/**
fold as a version of ICU does it in a pattern that ignores case.

A character that it doesn't have yet stays, and before ICU 46 so does one that folds to several, but for one that has a single small letter.
*/
pub(crate) fn fold_for(icu: u32, c: char) -> impl Iterator<Item = char> {
    let mut folded = [None; 3];
    for (to, c) in folded.iter_mut().zip(fold(c)) {
        *to = Some(c);
    }
    if icu < super::ICU_VERSION && folded != [Some(c), None, None] {
        if age(c) > unicode(icu) {
            folded = [Some(c), None, None];
        } else if icu < 46 && folded[1].is_some() {
            folded = [Some(small(c)), None, None];
        }
    }
    folded.into_iter().flatten()
}

/// What a character is compared as with one that is by itself in a pattern that ignores case: None for one that folds to several, which equals none, but before ICU 49 it is its small letter.
pub(crate) fn fold_one(icu: u32, c: char) -> Option<char> {
    let mut folded = fold_for(icu, c);
    let first = folded.next();
    match folded.next() {
        None => first,
        Some(_) => (icu < 49).then(|| small(c)),
    }
}

/// The small letter of a character, or the character if that is several.
fn small(c: char) -> char {
    let mut small = c.to_lowercase();
    small.next().filter(|_| small.next().is_none()).unwrap_or(c)
}

/// The Grapheme_Cluster_Break of a character, with that of a version of Apple's ICU for its own or without.
pub(crate) fn grapheme_break_for(icu: u32, apple: bool, c: char) -> GraphemeBreak {
    let c = u32::from(c);
    if apple && (first_apple(icu)..=apple::LAST).contains(&c) {
        let c = if icu <= LIKE_SYMBOLS && !FIRST_MARKS.contains(&c) { SYMBOL } else { c };
        return GraphemeBreak::VALUES[usize::from(apples(values_of(apple::ENUMERATED, GRAPHEME), c))];
    }
    GraphemeBreak::VALUES[GRAPHEME_BREAK.value(GRAPHEME_BREAK_INDEX, c)]
}

/// The Grapheme_Cluster_Break of a character.
pub fn grapheme_break(c: char) -> GraphemeBreak {
    grapheme_break_for(super::ICU_VERSION, false, c)
}

/// The Word_Break of a character.
pub fn word_break(c: char) -> WordBreak {
    WordBreak::VALUES[WORD_BREAK.value(WORD_BREAK_INDEX, c.into())]
}

/// The Indic_Conjunct_Break of a character.
pub fn indic_conjunct_break(c: char) -> IndicConjunctBreak {
    IndicConjunctBreak::VALUES[INDIC_CONJUNCT_BREAK.value(INDIC_CONJUNCT_BREAK_INDEX, c.into())]
}

/// Whether a character is Extended_Pictographic.
pub fn is_extended_pictographic(c: char) -> bool {
    // The property is stored with no terms, as the places where membership changes.
    let (data, c) = (BINARY[EXTENDED_PICTOGRAPHIC], u32::from(c));
    let (mut at, mut boundary, mut inside) = (1, 0, false);
    while at < data.len() {
        boundary += varint(data, &mut at);
        if boundary > c {
            break;
        }
        inside = !inside;
    }
    inside
}
