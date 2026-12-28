//! The tables against what ICU 78 says, as written into data/properties.tsv by tools/uregex-tables.

use uregex::{fold, property, property_ignoring_case, Set};

const DATA: &str = include_str!("data/properties.tsv");

/// FNV-1a, 64 bits, of numbers written as four bytes each, lowest first.
#[derive(Clone, Copy)]
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf29ce484222325)
    }

    fn add(&mut self, n: u32) {
        for byte in n.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
}

/// The number of code points in a set and the checksum of its ranges, as the data file writes them.
fn sum(set: &Set) -> (String, String) {
    let mut hash = Fnv::new();
    let mut count = 0;
    for &(first, last) in set.ranges() {
        count += last - first + 1;
        hash.add(first);
        hash.add(last);
    }
    (count.to_string(), format!("{:016x}", hash.0))
}

fn lines(kind: &str) -> impl Iterator<Item = Vec<&'static str>> + '_ {
    DATA.lines().map(|line| line.split('\t').collect::<Vec<_>>()).filter(move |fields| fields[0] == kind)
}

/// Collects what differs, so that one run shows all of it.
fn compare(wrong: &mut Vec<String>, name: &str, set: Option<Set>, count: &str, hash: &str) {
    match set {
        None => wrong.push(format!("{name}: unknown")),
        Some(set) => {
            let got = sum(&set);
            if (got.0.as_str(), got.1.as_str()) != (count, hash) {
                wrong.push(format!("{name}: {} characters, not {count}", got.0));
            }
        }
    }
}

fn report(wrong: Vec<String>) {
    assert!(wrong.is_empty(), "{} differ, first: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

#[test]
fn every_value_of_every_property() {
    let mut wrong = Vec::new();
    let mut n = 0;
    for f in lines("set") {
        let [_, long_property, short_property, long_value, short_value, count, hash, closed_count, closed_hash] = f[..] else {
            panic!("{f:?}")
        };
        let name = |property: &str, value: &str| if value.is_empty() { property.to_string() } else { format!("{property}={value}") };
        let long = name(long_property, long_value);
        let short = name(short_property, short_value);
        compare(&mut wrong, &long, property(&long), count, hash);
        compare(&mut wrong, &short, property(&short), count, hash);
        compare(&mut wrong, &format!("{long} ignoring case"), property_ignoring_case(&long), closed_count, closed_hash);
        n += 1;
    }
    assert!(n > 1500, "{n}");
    report(wrong);
}

#[test]
fn the_forms_only_regular_expressions_have() {
    let mut wrong = Vec::new();
    for f in lines("form") {
        let [_, form, count, hash, closed_count, closed_hash] = f[..] else { panic!("{f:?}") };
        compare(&mut wrong, form, property(form), count, hash);
        compare(&mut wrong, &format!("{form} ignoring case"), property_ignoring_case(form), closed_count, closed_hash);
    }
    report(wrong);
}

#[test]
fn names_are_matched_loosely() {
    for (name, same_as) in [
        ("latin", "Latin"),
        ("L A-T_I\tN", "Latin"),
        ("\r\n\x0b\x0cLatin", "Latin"),
        ("  SC = l a t n ", "sc=Latn"),
        ("scriptextensions=GREK", "scx=Greek"),
        ("Block=basic latin", "blk=ASCII"),
        ("general category=uppercase-letter", "Lu"),
        ("alphabetic=t", "Alphabetic"),
        ("alphabetic=TRUE", "Alpha=y"),
        ("Alpha=false", "Alphabetic=No"),
        ("a_n_y", "ANY"),
        ("Assigned=", "assigned"),
        ("ccc=+230", "ccc=Above"),
        ("ccc=  230", "ccc=A"),
        ("ccc=0xE6", "ccc=230"),
        ("nv=5e-1", "nv=0.5"),
        ("age= 3 . 0", "age=3.0"),
        // Only what is before the first NUL counts, as in ICU's C strings.
        ("Latin\0junk", "Latin"),
    ] {
        let expected = property(same_as);
        assert!(expected.is_some(), "{same_as}");
        // ICU collapses the spaces of an age but doesn't remove them all, so "3 . 0" is version 3.
        assert_eq!(property(name), expected, "{name:?}");
    }
}

#[test]
fn unknown_names() {
    for name in [
        "",
        "=",
        "=L",
        "Foo",
        "L=x",
        "gc",
        "gc=",
        "blk",
        "ccc",
        "gc=Latin",
        "sc=Lu",
        "blk=Foo",
        "Latin=Yes",
        "Lu=Yes",
        "Alphabetic=maybe",
        "ccc=256",
        "ccc=-1",
        "ccc=1.5",
        "ccc=230x",
        "nv=1/2",
        "nv=x",
        "Name=SPACE",
        "na=SPACE",
        "Bidi_Mirroring_Glyph=x",
        "scx=Foo",
        "L}",
        "é",
        "Lätin",
        "L@",
        "Word ",
        "All",
        "ALL",
        "In",
        "InFoo",
        "inGreek",
        "InInGreek",
        "In=Greek",
        "Is",
        "IsFoo",
        "isLatin",
        "Issc=Latn",
        "IsInGreek",
        "java",
        "javaFoo",
        "javaletter",
        "JavaLetter",
        "javaLetter ",
        "^L",
        ":L:",
        "L&N",
        "\\p{L}",
        "Blk=InGreek",
    ] {
        // "java" alone is the script Javanese.
        if name == "java" {
            assert_eq!(property(name), property("Javanese"));
            continue;
        }
        assert_eq!(property(name), None, "{name:?}");
        assert_eq!(property_ignoring_case(name), None, "{name:?}");
    }
}

#[test]
fn case_closure_of_a_few_characters() {
    let close = |text: &str| {
        let mut set: Set = text.chars().map(|c| (c.into(), c.into())).collect();
        set.close_over_case();
        set.ranges().iter().flat_map(|&(first, last)| first..=last).filter_map(char::from_u32).collect::<String>()
    };
    assert_eq!(close("a"), "Aa");
    assert_eq!(close("k"), "Kk\u{212a}");
    assert_eq!(close("s"), "Ss\u{17f}");
    // The other form of sharp s, but not the two characters "ss".
    assert_eq!(close("ß"), "ß\u{1e9e}");
    assert_eq!(close("1 %"), " %1");
    assert_eq!(close(""), "");
}

#[test]
fn case_closure_of_every_character() {
    let mut hash = Fnv::new();
    for c in 0..=0x10ffff {
        let mut set = Set::new();
        set.add(c);
        set.close_over_case();
        for &(first, last) in set.ranges() {
            hash.add(first);
            hash.add(last);
        }
    }
    let expected = lines("closure").next().unwrap()[1];
    assert_eq!(format!("{:016x}", hash.0), expected);
}

#[test]
fn folding_every_character() {
    let mut hash = Fnv::new();
    for c in '\0'..=char::MAX {
        let folded: Vec<char> = fold(c).collect();
        hash.add(folded.len() as u32);
        folded.iter().for_each(|&c| hash.add(c.into()));
    }
    assert_eq!(fold('A').collect::<String>(), "a");
    assert_eq!(fold('ß').collect::<String>(), "ss");
    assert_eq!(fold('ﬃ').collect::<String>(), "ffi");
    assert_eq!(fold('İ').collect::<String>(), "i\u{307}");
    let expected = lines("fold").next().unwrap()[1];
    assert_eq!(format!("{:016x}", hash.0), expected);
}

/// The lookups by character give what the sets of the same properties hold.
fn lookup_agrees<T: std::fmt::Debug + PartialEq + Copy>(property_name: &str, lookup: impl Fn(char) -> T) {
    let mut found: Vec<(T, Set)> = Vec::new();
    let mut run = (lookup('\0'), 0, 0);
    let mut finish = |(value, first, last): (T, u32, u32)| match found.iter_mut().find(|(v, _)| *v == value) {
        Some((_, set)) => set.add_range(first, last),
        None => found.push((value, [(first, last)].into_iter().collect())),
    };
    for c in '\0'..=char::MAX {
        let value = lookup(c);
        if value != run.0 || u32::from(c) > run.2 + 1 {
            finish(run);
            run = (value, c.into(), c.into());
        }
        run.2 = c.into();
    }
    finish(run);
    let surrogates: Set = [(0xd800, 0xdfff)].into_iter().collect();
    for (value, set) in found {
        let mut name = format!("{property_name}={value:?}");
        if name == "InCB=Other" {
            name = "InCB=None".into();
        }
        let mut expected = property(&name).unwrap_or_else(|| panic!("{name}"));
        expected.subtract(&surrogates);
        assert_eq!(set, expected, "{name}");
    }
}

#[test]
fn lookups_by_character() {
    lookup_agrees("GCB", uregex::grapheme_break);
    lookup_agrees("WB", uregex::word_break);
    lookup_agrees("InCB", uregex::indic_conjunct_break);
    lookup_agrees("Extended_Pictographic", |c| if uregex::is_extended_pictographic(c) { Yes::Y } else { Yes::N });
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Yes {
    Y,
    N,
}
