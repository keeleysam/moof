//! Patterns and texts that are meant to break something, or that few people think of.

use std::time::{Duration, Instant};
use uregex::{ErrorKind, Flags, Limits, Regex, Region};

fn matches(pattern: &str, text: &str) -> bool {
    Regex::new(pattern, Flags::NONE).unwrap().is_full_match(text, Limits::default()).unwrap()
}

fn refused(pattern: &str) -> ErrorKind {
    Regex::new(pattern, Flags::NONE).unwrap_err().kind
}

// Runs on a thread with little stack, and fails if it takes long.
fn small_and_quick(work: impl FnOnce() + Send + 'static) {
    let start = Instant::now();
    std::thread::Builder::new().stack_size(256 * 1024).spawn(work).unwrap().join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 5 }), "took {:?}", start.elapsed());
}

#[test]
fn exploding_patterns_are_quick() {
    small_and_quick(|| {
        let a = "a".repeat(20_000);
        for pattern in [
            "(a|aa)+b",
            "(a+)+b",
            "(a|a)*b",
            "(x+x+)+y|a*b",
            "a*a*a*a*b",
            "(?:a?){30}b",
            "(?=(a+)+b)a*",
            "(?>(a+)+b)",
            "(?:(?=(a+)+b)a)?a*c",
            "(?:a|aa)++b",
        ] {
            assert!(!matches(pattern, &a), "{pattern}");
        }
        assert!(matches("(a|aa)+", &a));
        assert!(!matches(r"(\w+\s?)*!", &"word ".repeat(2_000)));
    });
}

#[test]
fn nesting() {
    small_and_quick(|| {
        for (open, close) in [("(", ")"), ("(?:", ")"), ("(?=", ")"), ("(?<!", ")"), ("[", "]"), ("(?>", ")*")] {
            assert_eq!(refused(&format!("{}a{}", open.repeat(100_000), close.repeat(100_000))), ErrorKind::InternalError, "{open}");
            assert!(Regex::new(&format!("{}a{}", open.repeat(90), close.repeat(90)), Flags::NONE).is_ok(), "{open}");
        }
    });
}

#[test]
fn large_patterns() {
    small_and_quick(|| {
        assert!(matches(&"a*".repeat(20_000), ""));
        assert!(matches(&"a?".repeat(5_000), &"a".repeat(5_000)));
        assert!(matches(&r"[\w-]".repeat(10_000), &"a".repeat(10_000)));
        assert!(matches(&"(a)".repeat(3_000), &"a".repeat(3_000)));
        assert!(matches(&"(?:a|b)".repeat(20_000), &"b".repeat(20_000)));
        assert!(matches(&format!("{}z", "a|".repeat(50_000)), "z"));
        assert!(!matches("(?<!(?:(?:ab){1,9}){1,9}c)d", "abababcd"));
    });
}

#[test]
fn large_counts() {
    small_and_quick(|| {
        assert_eq!(refused("a{2147483648}"), ErrorKind::NumberTooBig);
        assert_eq!(refused("a{16777216}"), ErrorKind::NumberTooBig);
        assert!(!matches("((((a{1000}){1000}){1000}))", "aaa"));
        let limits = Limits::default().steps(100_000);
        let regex = Regex::new("(?:(?:){10000000}){10000000}", Flags::NONE).unwrap();
        assert_eq!(regex.is_full_match("", limits).unwrap_err().kind, ErrorKind::TimeOut);
    });
}

#[test]
fn long_texts_stop_where_icu_does() {
    small_and_quick(|| {
        let regex = Regex::new("(?:a|b)*", Flags::NONE).unwrap();
        let full = |text: &str| regex.is_full_match(text, Limits::default()).map_err(|e| e.kind);
        assert_eq!(full(&"b".repeat(990_000)), Ok(true));
        assert_eq!(full(&"b".repeat(1_010_000)), Err(ErrorKind::StackOverflow));
        assert!(matches("[ab]*", &"b".repeat(3_000_000)));
        assert!(matches(".*b", &"b".repeat(3_000_000)));
    });
}

// A loop over nothing that tries much in each pass fills the stack slowly, and still before a match is given up on. A slow pattern has little on the stack.
#[test]
fn a_loop_over_nothing_fills_the_stack() {
    small_and_quick(|| {
        let full = |pattern: &str, text: &str| Regex::new(pattern, Flags::NONE).unwrap().is_full_match(text, Limits::default()).map_err(|e| e.kind);
        for count in [0, 1, 4, 12, 30] {
            assert_eq!(full(&format!("(|a)+?(?:){{0,{count}}}b"), ""), Err(ErrorKind::StackOverflow), "{count}");
        }
        assert_eq!(full("(|a)+?(?:){0,1000}b", ""), Ok(false));
        assert_eq!(full("(a+)+b", &"a".repeat(1000)), Ok(false));
        assert_eq!(full("(a|aa)+b", &"a".repeat(20_000)), Ok(false));
    });
}

// What a loop took is given back once for all the times it got to the same place, not once for each.
#[test]
fn several_loops_over_a_long_text() {
    let log = format!("ERROR timeout {}", "ERROR x".repeat(30_000));
    let repeated = format!("c{}", "a".repeat(100_000));
    let lines = "ab\r\n".repeat(20_000);
    for (pattern, text, found) in [
        (".*ERROR.*timeout.*", &log, true),
        (".*ERROR.*ERROR.*nothing.*", &log, false),
        (".*.*c.*", &repeated, true),
        ("[a-c]*[a-z]*c[a-c]*", &repeated, true),
        (".*b.*b.*c.*", &lines, false),
        ("(.*)b(.*)b(.*)c.*", &lines, false),
    ] {
        let limits = Limits::default().steps(8_000_000);
        assert_eq!(Regex::new(pattern, Flags::DOTALL).unwrap().is_full_match(text, limits), Ok(found), "{pattern}");
    }
}

// A step doesn't stand for more than a little work, whatever the instruction.
#[test]
fn steps_bound_the_time() {
    let start = Instant::now();
    let accents = format!("a{}", "\u{301}".repeat(20_000));
    for (pattern, text) in [
        (r"(?i)(a{3000}).*?.*?\1b", "a".repeat(9_000)),
        (r"(a{30000}).*?.*?\1b", "a".repeat(90_000)),
        (r"(?:.*?.*?\X)\1?q()", accents.clone()),
        (r"(?:.*?.*?\b)\1?q()", accents),
        (&format!("(?i).*?.*?{}b(c?)\\1", "a".repeat(3_000)), "a".repeat(9_000)),
        (&format!(".*?.*?{}b(c?)\\1", "a".repeat(30_000)), "a".repeat(90_000)),
    ] {
        let limits = Limits::default().steps(5_000_000);
        let regex = Regex::new(pattern, Flags::NONE).unwrap();
        assert_eq!(regex.is_full_match(&text, limits).unwrap_err().kind, ErrorKind::TimeOut);
    }
    assert!(start.elapsed() < Duration::from_secs(6), "took {:?}", start.elapsed());
}

// Instructions that save no state are work too, and so is the state that each place in the text begins with. This counts steps and not time, so it is the same on every machine.
#[test]
fn every_instruction_counts() {
    for (pattern, length, few) in [
        (format!(r"(){}{}\1b", "(?:a|a)".repeat(7), r"\w".repeat(1_000)), 1_020, 50_000),
        (r"\w".repeat(2_000) + "!", 3_000, 50_000),
        // the place itself and the first state each copy all groups
        (r"\w!".to_string() + &"()".repeat(5_000), 200, 70_000),
    ] {
        let regex = Regex::new(&pattern, Flags::NONE).unwrap();
        let text: Vec<u16> = "a".repeat(length).encode_utf16().collect();
        let found = |steps| {
            let mut matches = regex.matches_utf16(&text, Region::new(0..length), Limits::default().steps(steps)).unwrap();
            matches.advance().map_err(|e| e.kind)
        };
        let start = &pattern[..9];
        assert_eq!(found(few), Err(ErrorKind::TimeOut), "{start}");
        assert_eq!(found(500_000), Ok(false), "{start}");
    }
}

#[test]
fn backreferences_can_be_stopped() {
    let limits = Limits::default().steps(1_000_000);
    let regex = Regex::new(r"(a*)*(a*)*\1b", Flags::NONE).unwrap();
    assert_eq!(regex.is_full_match(&"a".repeat(1_000), limits).unwrap_err().kind, ErrorKind::TimeOut);
}

#[test]
fn case() {
    let full = |pattern: &str, text: &str| Regex::new(pattern, Flags::CASE_INSENSITIVE).unwrap().is_full_match(text, Limits::default()).unwrap();
    assert!(full("ß", "SS") && full("SS", "ß") && full("STRASSE", "straße"));
    assert!(full("ŉ", "ʼN") && full("ﬃ", "FFI") && full("i̇", "İ"));
    assert!(full("k", "\u{212a}") && full("[k]", "\u{212a}") && !full("[^k]", "\u{212a}"));
    // half of what a character folds to isn't a match
    assert!(!full("s", "ß") && !full("ff", "ﬃ") && full("s+", "ſ"));
    assert!(full(r"(ß)\1", "ßSS") && full(r"(ss)\1", "ssß"));
}

#[test]
fn characters_outside_the_first_plane() {
    assert!(matches(".", "😀") && matches("[😀-😂]", "😁") && matches("😀+", "😀😀") && !matches("..", "😀"));
    assert!(matches(r"\uD83D\uDE00", "😀") && matches(r"\U0001F600", "😀") && matches(r"\x{1F600}", "😀"));
    assert!(!matches(r"\uD83D.*", "😀"));
    assert!(matches("a(?<=😀a)b|😀a(?<=😀a)b", "😀ab"));
    let text: Vec<u16> = vec![0xde00, 0xd83d];
    assert!(Regex::new(r"\uDE00\uD83D", Flags::NONE).unwrap().is_full_match_utf16(&text, Limits::default()).unwrap());
}

#[test]
fn places_are_in_the_text_given() {
    let regex = Regex::new("(?<face>😁)(x)?(b)", Flags::NONE).unwrap();
    let text = "é😀😁b";
    let found = regex.find_at(text, 0, Limits::default()).unwrap().unwrap();
    assert_eq!(&text[found.range()], "😁b");
    assert_eq!(&text[found.group(regex.group_number("face").unwrap()).unwrap()], "😁");
    assert_eq!((found.group(2), found.group(3).map(|r| &text[r]), found.group_count()), (None, Some("b"), 4));
    assert_eq!(regex.find_at(text, 11, Limits::default()).unwrap(), None);
    assert_eq!(regex.find_at(text, 1, Limits::default()).unwrap(), None);
}

// In an atomic group or a look-around, a state that has been seen may have ended the group with success, and only what came after it failed.
#[test]
fn remembering_in_groups_that_drop_their_states() {
    let limits = Limits::default().remember_after(Some(0));
    for (pattern, flags, text, places) in [
        (r"(?:a|b)a*+a", Flags::NONE, "baa", None),
        (r"a?(?<!c{2}b|-)2b", Flags::NONE, "c-2b", None),
        (r"\p{Ll}??(?<!\P{L}?)", Flags::NONE, "a!bba", None),
        (r"(?<n>\V*+|b{2,11})*(a)+ab?", Flags::CASE_INSENSITIVE, "bkbaabK", Some((3, 6))),
        (r"[-a]?b*+(?:b|(?=b*b)c)", Flags::NONE, "-bbb", None),
        (r"(?:x|xy)?(?>y*)y", Flags::NONE, "xyyy", None),
    ] {
        let regex = Regex::new(pattern, flags).unwrap();
        for limits in [Limits::default(), limits] {
            let found = regex.find_at(text, 0, limits).unwrap();
            assert_eq!(found.map(|found| found.group(0).unwrap()).map(|range| (range.start, range.end)), places, "{pattern} on {text}");
        }
    }
}

// As in ICU, half of a pair is an ordinary character for \X, which can have a combining mark.
#[test]
fn half_a_pair_in_a_grapheme() {
    let regex = Regex::new(r"\X", Flags::NONE).unwrap();
    for (text, end) in [([0xd83d, 0x0301], 2), ([0xde00, 0x200d], 2), ([0xd83d, 0xd83d], 1), ([0x0061, 0xd83d], 1), ([0x0001, 0x0301], 1)] {
        assert_eq!(regex.find_at_utf16(&text, 0, Limits::default()).unwrap().unwrap().group(0), Some(0..end), "{text:x?}");
    }
}

// The answers are those of NSRegularExpression on macOS 27.3, and without the flag those of ICU.
#[test]
fn characters_of_apples() {
    let logo = "\u{f8ff}";
    for (pattern, text, apple, unicode) in [
        (r"\p{So}", logo, true, false),
        (r"\p{Co}", logo, false, true),
        (r"[^\p{Co}]", logo, true, false),
        (r"\p{Script=Common}", logo, true, false),
        (r"\p{scx=Zyyy}", logo, true, false),
        (r"\w", logo, false, false),
        (r"\w\w\w\w", "\u{f8c1}\u{f870}\u{f8a2}\u{f8b8}", true, false),
        (r"\p{nv=13}", "\u{f8a2}", true, false),
        (r"\p{Alphabetic=No}", "\u{f8c1}", false, true),
        (r"\X", "a\u{f870}", true, false),
        (r"\p{javaLetter}\B.", "\u{f8c1}\u{f8c1}", true, false),
        // the ones around them are as they were
        (r"\p{Co}\p{L}", "\u{f7ef}\u{f900}", true, true),
    ] {
        let matches = |flags| Regex::new(pattern, flags).unwrap().is_full_match(text, Limits::default()).unwrap();
        assert_eq!((matches(Flags::APPLE_CHARACTERS), matches(Flags::NONE)), (apple, unicode), "{pattern}");
    }
}

// What NSPredicate's MATCHES answered on Mac OS X 10.4 to macOS 27.
#[test]
fn characters_of_apples_by_version() {
    let matches = |icu: u32, pattern: &str, text: &str| {
        let regex = Regex::for_icu(icu, pattern, Flags::APPLE_CHARACTERS);
        regex.is_ok_and(|regex| regex.is_full_match(text, Limits::default()).unwrap())
    };
    // a pattern, a character, and the versions from the first to the last that say yes
    for (pattern, text, first, last) in [
        (r"\p{Co}", "\u{f7f0}", 32, 74),
        (r"\p{So}", "\u{f7f2}", 76, 78),
        (r"\p{bc=L}", "\u{f7f2}", 32, 74),
        (r"\p{Co}", "\u{f7f3}", 32, 40),
        (r"\p{So}", "\u{f801}", 46, 78),
        (r"\p{sc=Zzzz}", "\u{f801}", 36, 40),
        (r"\p{So}", "\u{f802}", 32, 78),
        (r"\p{So}", "\u{f8ff}", 32, 78),
        (r"\p{Grapheme_Base}", "\u{f8ff}", 36, 78),
        // 10.4 has nothing but marks and symbols
        (r"\p{So}", "\u{f8c1}", 32, 32),
        (r"\p{Lo}", "\u{f8c1}", 36, 78),
        (r"\p{Alphabetic}", "\u{f8c1}", 36, 78),
        (r"\p{ea=A}", "\u{f8c1}", 32, 32),
        (r"\p{Mn}", "\u{f870}", 32, 78),
        (r"\p{Mn}", "\u{f884}", 36, 78),
        (r"\X", "a\u{f870}", 32, 78),
        (r"\X", "a\u{f884}", 36, 78),
        (r"\p{nv=13}", "\u{f8a2}", 36, 78),
        // the combining classes that some had for a while
        (r"\p{ccc=107}", "\u{f88a}", 36, 57),
        (r"\p{ccc=18}", "\u{f89f}", 36, 57),
        (r"\p{ccc=0}", "\u{f89e}", 32, 78),
        // and what is a mark in a word, which wasn't told by Word_Break before ICU 4.0
        (r"(?w)a\B.", "a\u{f870}", 32, 36),
        (r"(?w)a\B.", "a\u{f884}", 36, 36),
        (r"(?w)a\b.", "a\u{f870}", 40, 78),
        (r"[[:print:]]", "\u{f7f0}", 36, 78),
        (r"[[:graph:]]", "\u{f7f0}", 32, 78),
        // the one before them is as it was
        (r"\p{Co}", "\u{f7ef}", 32, 78),
    ] {
        for icu in [32, 36, 40, 46, 57, 59, 70, 74, 76, 78] {
            assert_eq!(matches(icu, pattern, text), (first..=last).contains(&icu), "{pattern} in ICU {icu}");
        }
    }
    assert!(matches(57, r"\p{ccc=0}", "\u{f889}") && !matches(57, r"\p{ccc=NR}", "\u{f88a}"));
}

#[test]
fn older_versions_of_icu() {
    let matches = |icu: u32, pattern: &str, text: &str| {
        Regex::for_icu(icu, pattern, Flags::NONE)
            .map(|regex| regex.is_full_match(text, Limits::default()).unwrap())
            .map_err(|e| e.kind.icu_name())
    };
    // named groups, \h, \k, \R and \v came with ICU 55
    assert_eq!(matches(55, r"(?<x>a)\k<x>", "aa"), Ok(true));
    assert_eq!(matches(54, r"(?<x>a)", "a"), Err("U_REGEX_RULE_SYNTAX"));
    assert_eq!(matches(54, r"(?<=a)", ""), Ok(false));
    for letter in ["h", "H", "k", "R", "v", "V"] {
        assert_eq!(matches(54, &format!(r"\{letter}"), letter), Ok(true), "{letter}");
    }
    assert_eq!(matches(55, r"\h", " "), Ok(true));
    assert_eq!(matches(54, r"\h", " "), Ok(false));
    assert_eq!((matches(55, r"[\h]", "h"), matches(54, r"[\h]", "h")), (Ok(false), Ok(true)));
}

// what ICU 32 and 36 to 78 answered, in Foundation's MATCHES
#[test]
fn properties_by_version() {
    let compiles = |icu: u32, pattern: &str| Regex::for_icu(icu, pattern, Flags::NONE).map(|_| ()).map_err(|e| e.kind.icu_name());
    for (pattern, first) in [
        (r"\p{scx=Greek}", 46),
        (r"\p{Emoji}", 57),
        (r"[\p{Extended_Pictographic}]", 62),
        (r"\p{IsGreek}", 64),
        (r"\p{IsAlphabetic}", 64),
        (r"\p{Pattern_Syntax}", 36),
        (r"\p{Grapheme_Cluster_Break=T}", 36),
        (r"\p{sc=Zzzz}", 36),
        // values that came with a later Unicode, by any of their names
        (r"\p{GCB=SM}", 40),
        (r"\p{Grapheme Cluster Break = SpacingMark}", 40),
        (r"\p{WB=Newline}", 40),
        (r"\p{SB=SC}", 40),
        (r"\p{jt=L}", 40),
        (r"\p{lb=CP}", 44),
        (r"\p{ccc=ATA}", 46),
        (r"\p{sc=Zinh}", 46),
        (r"\p{Zinh}", 46),
        (r"\p{Cased}", 44),
        (r"\p{Changes_When_Casefolded}", 44),
        (r"\p{blk=PUA}", 49),
        (r"\p{WB=SQ}", 52),
        (r"\p{Sentence_Terminal}", 58),
    ] {
        assert_eq!(compiles(first, pattern), Ok(()), "{pattern}");
        assert!(compiles(first - 1, pattern).is_err(), "{pattern}");
    }
    for pattern in [
        r"\p{blk=Private_Use_Area}",
        r"\p{blk=Greek}",
        r"\p{ccc=214}",
        r"\p{STerm}",
        r"\p{ea=N}",
        r"\p{ea=F}",
        r"\p{jt=T}",
        r"\p{sc=Qaai}",
    ] {
        assert_eq!(compiles(36, pattern), Ok(()), "{pattern}");
    }
    assert_eq!(compiles(53, "(?<=a{0,2}?)b"), Ok(()));
    assert_eq!(compiles(51, "(?<=a{0,2}?)b"), Err("U_REGEX_LOOK_BEHIND_LIMIT"));
    assert_eq!(compiles(51, "(?<=a{0,2}+)b"), Err("U_REGEX_LOOK_BEHIND_LIMIT"));
    assert_eq!(compiles(51, "(?<=a{0,2})b"), Ok(()));
}

#[test]
fn characters_by_version() {
    let matches = |icu: u32, pattern: &str, text: &str| Regex::for_icu(icu, pattern, Flags::NONE).unwrap().is_full_match(text, Limits::default()).unwrap();
    for pattern in [r"\s", r"[\s]"] {
        assert_eq!((matches(51, pattern, "\u{180e}"), matches(53, pattern, "\u{180e}")), (true, false), "{pattern}");
    }
    for pattern in [r"\w", r"[\w]"] {
        assert_eq!((matches(46, pattern, "\u{200d}"), matches(49, pattern, "\u{200d}")), (false, true), "{pattern}");
    }
    // a flag, and a couple
    for text in ["\u{1f1e8}\u{1f1e6}", "\u{1f468}\u{200d}\u{1f469}"] {
        assert_eq!((matches(66, r"\X", text), matches(70, r"\X", text)), (false, true), "{text}");
    }
    assert!(matches(66, r"\X\X", "\u{1f1e8}\u{1f1e6}"));
    assert!(matches(66, r"\X", "e\u{301}"));
}

// a loop with an empty body went on for ever before ICU 53
#[test]
fn empty_loops_by_version() {
    let regex = |icu: u32| {
        Regex::for_icu(icu, "(?:){2,}", Flags::NONE)
            .unwrap()
            .is_full_match("", Limits::default())
            .map_err(|e| e.kind.icu_name())
    };
    assert_eq!(regex(53), Ok(true));
    assert_eq!(regex(51), Err("U_REGEX_STACK_OVERFLOW"));
}

#[test]
fn icu_36_and_older() {
    let matches = |icu: u32, pattern: &str, text: &str| {
        Regex::for_icu(icu, pattern, Flags::NONE)
            .map_err(|e| e.kind.icu_name())
            .and_then(|regex| regex.is_full_match(text, Limits::default()).map_err(|e| e.kind.icu_name()))
    };
    const RULE: Result<bool, &str> = Err("U_REGEX_RULE_SYNTAX");
    const SET: Result<bool, &str> = Err("U_MALFORMED_SET");
    // no flags d and u, and nothing repeats ^
    for pattern in ["(?d)a", "(?u)a", "^{0}a", "^*", "a$?"] {
        assert_eq!(matches(36, pattern, "a"), RULE, "{pattern}");
        assert!(matches(40, pattern, "a") != RULE, "{pattern}");
    }
    assert_eq!(matches(36, "(?-sd)a", "a"), Err("U_REGEX_INVALID_FLAG"));
    // the first way to match has to reach the end
    for (pattern, text) in [("(?:a|ab)", "ab"), ("a{1,2}?", "aa")] {
        assert_eq!((matches(36, pattern, text), matches(40, pattern, text)), (Ok(false), Ok(true)), "{pattern}");
    }
    // sets are UnicodeSet's
    for pattern in [
        "[[a-z]&&[^aeiou]]",
        "[[a-z]--[aeiou]]",
        "[a-z&&b-c]",
        "[a",
        "[[]",
        "[a&b]",
        "[c-a]",
        "[a-a]",
        "[a^]",
        "[&a]",
        "[a{}]",
        "[a-[b]]",
        "[[a]-b]",
    ] {
        assert_eq!(matches(36, pattern, "x"), SET, "{pattern}");
    }
    for pattern in ["[]]", "[]", "[{ab}]"] {
        assert_eq!(matches(36, pattern, "a"), Err("U_REGEX_SET_CONTAINS_STRING"), "{pattern}");
    }
    for (pattern, text, answer) in [
        ("[^]", "a", true),
        ("[$]", "$", false),
        ("[$a]", "$", true),
        (r"[\$]", "$", true),
        (r"[\w-z]", "a", false),
        (r"[\w-z]", "x", true),
        (r"[\d]", "d", true),
        (r"[\d]", "1", false),
        (r"[\101]", "A", true),
        ("[-a]", "-", true),
        ("[a-]", "-", true),
        ("[[a-z]-[aeiou]]", "e", false),
        ("[[a-z]-[aeiou]]", "x", true),
        ("[[a-z]&[aeiou]]", "e", true),
        ("[[a-z]&[aeiou]]", "x", false),
        ("[[:alpha:]]", "é", true),
        ("[^[:alpha:]]", "é", false),
        (r"[\p{Lu}\P{L}]", "A", true),
        (r"[\p{Lu}\P{L}]", "a", false),
        (r"[\u0041\]]", "]", true),
        ("[a-c]+[^d-f]", "abcg", true),
        ("(?i)[a-c]", "B", true),
        ("(?x)[a b]", " ", false),
    ] {
        assert_eq!(matches(36, pattern, text), Ok(answer), "{pattern} {text}");
    }
    for (pattern, first) in [(r"\p{all}", 40), (r"\p{javaLowerCase}", 40), (r"\p{Alphabetic=Yes}", 40), (r"\p{InThai}", 40), (r"\p{Assigned}", 36)] {
        assert_eq!(
            (Regex::for_icu(first, pattern, Flags::NONE).is_ok(), Regex::for_icu(32, pattern, Flags::NONE).is_ok()),
            (true, false),
            "{pattern}"
        );
    }
    // as deep as anyone likes, without running out of stack
    assert!(matches(36, &"[".repeat(100_000), "a").is_err());
}

// A character that Unicode added later than the version of ICU isn't assigned there: it has no properties and no other case.
#[test]
fn newer_characters_by_version() {
    let matches = |icu: u32, pattern: &str, text: &str| Regex::for_icu(icu, pattern, Flags::NONE).unwrap().is_full_match(text, Limits::default()).unwrap();
    // Cherokee's small letters came with Unicode 8, in ICU 56
    for (pattern, text) in [
        (r"(?i)\u13a0", "\u{ab70}"),
        (r"(?i)\uab70", "\u{13a0}"),
        (r"(?i)[\u13a0]", "\u{ab70}"),
        (r"(?i)a\uab70", "a\u{13a0}"),
        (r"\p{L}", "\u{ab70}"),
        (r"\p{Assigned}", "\u{ab70}"),
        (r"\w", "\u{ab70}"),
        (r"[^\P{L}]", "\u{ab70}"),
        (r"\P{Cn}", "\u{ab70}"),
    ] {
        assert_eq!((matches(55, pattern, text), matches(56, pattern, text)), (false, true), "{pattern}");
    }
    assert!(matches(55, r"\P{L}", "\u{ab70}") && matches(55, r"\p{InCherokeeSupplement}", "\u{ab70}"));
    // one that folds to several, which ICU came to in two steps
    for (pattern, text, first) in [
        ("(?i)ss", "\u{df}", 46),
        ("(?i)\u{df}", "ss", 49),
        ("(?i)a\u{df}", "ass", 46),
        ("(?i)i\u{307}", "\u{130}", 46),
        (r"\p{word}", "a", 46),
        (r"\p{Regional_Indicator}", "\u{1f1e8}", 58),
    ] {
        assert!(matches(first, pattern, text), "{pattern}");
        assert!(
            !Regex::for_icu(first - 1, pattern, Flags::NONE).is_ok_and(|r| r.is_full_match(text, Limits::default()).unwrap()),
            "{pattern}"
        );
    }
    for icu in [40, 46, 49, 78] {
        for (pattern, text) in [
            ("(?i)\u{df}", "\u{1e9e}"),
            ("(?i)\u{1e9e}", "\u{df}"),
            ("(?i)\u{1f80}", "\u{1f88}"),
            ("(?i)\u{df}+", "\u{df}\u{1e9e}"),
            ("(?i)a\u{df}", "A\u{1e9e}"),
        ] {
            assert!(matches(icu, pattern, text), "{pattern} in {icu}");
        }
    }
    // a joiner was a mark before Unicode 9
    assert_eq!((matches(57, r"\X", "e\u{200d}"), matches(59, r"\X", "e\u{200d}")), (true, false));
}

fn found(pattern: &str, flags: Flags, text: &str, range: std::ops::Range<usize>) -> Vec<(usize, usize)> {
    let text: Vec<u16> = text.encode_utf16().collect();
    let regex = Regex::new(pattern, flags).unwrap();
    let matches = regex.matches_utf16(&text, Region::new(range), Limits::default()).unwrap();
    matches.map(|found| found.unwrap().range()).map(|range| (range.start, range.end)).collect()
}

// What NSRegularExpression answers on macOS 27.3. Only the first match reads a character whole that the range divides.
#[test]
fn a_region_that_divides_a_pair() {
    assert_eq!(found(".", Flags::NONE, "😀😀", 0..3), [(0, 2), (2, 3)]);
    assert_eq!(found(".", Flags::NONE, "😀😀😀", 2..5), [(2, 4), (4, 5)]);
    assert_eq!(found(".", Flags::NONE, "😀😀😀", 1..5), [(1, 2), (2, 4), (4, 5)]);
    // nothing has been read when the second one is looked for
    assert_eq!(found(r"\G|.", Flags::NONE, "😀😀", 0..3), [(0, 0), (2, 4)]);
    assert_eq!(found(r"\R", Flags::NONE, "\r\n", 0..1), [(0, 2)]);
    // \b at the end looks back from what was read last
    assert_eq!(found(r"a.*\b", Flags::DOTALL, "ab ", 0..3), [(0, 3)]);
    assert_eq!(found(r"(?<!c)\b", Flags::NONE, "ab", 0..2), [(0, 0), (2, 2)]);
    assert_eq!(found(r"(?<!c)\b", Flags::NONE, &("-".repeat(31) + "a"), 0..32), [(31, 31), (32, 32)]);
    assert_eq!(found(r"(?<!c)\b", Flags::NONE, &("-".repeat(32) + "a"), 0..33), [(32, 32)]);
    // after the first match a character isn't read whole before the start of the range
    assert_eq!(found(r"\b", Flags::NONE, "𐐀a ", 1..3), [(1, 1), (2, 2), (3, 3)]);
    assert_eq!(found(r"\b", Flags::NONE, "𐐀a ", 1..2), [(1, 1)]);
    // ICU has only the part of an ASCII text that starts where it began to read
    assert_eq!(found(r"(?=b)|\R", Flags::NONE, "xb\r\n\r", 1..3), [(1, 1), (2, 4)]);
    assert_eq!(found(r"(?=b)|\R", Flags::NONE, "b\r\n\r", 0..2), [(0, 0), (1, 2)]);
    assert_eq!(found(r"(?<=\R)", Flags::NONE, "\r\n\r\n", 2..4), [(2, 2), (4, 4)]);
}

type Groups = Vec<Option<(usize, usize)>>;

// What a Mac answers too, where it answers at all.
#[test]
fn a_match_that_ends_before_it_starts() {
    let groups = |pattern: &str, text: &str, range: std::ops::Range<usize>| -> Vec<Result<Groups, ErrorKind>> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let regex = Regex::new(pattern, Flags::NONE).unwrap();
        let matches = regex.matches_utf16(&text, Region::new(range), Limits::default()).unwrap();
        let pairs = |found: uregex::Match| (0..found.group_count()).map(|n| found.group(n).map(|range| (range.start, range.end))).collect();
        matches.map(|found| found.map(pairs).map_err(|e| e.kind)).collect()
    };
    assert_eq!(groups("(.*)😀", "a😀", 2..3), [Ok(vec![Some((2, 3)), None])]);
    assert_eq!(groups(".*(?=😀)", "a😀", 2..3), [Ok(vec![None]), Ok(vec![Some((1, 1))])]);
    // the group is as good as empty for a backreference
    assert_eq!(groups(r"(.*)(?=😀)\1", "a😀", 2..3)[0], Ok(vec![None, None]));
    assert_eq!(groups(r"(?i)(.*)(?=😀)\1", "a😀", 2..3)[0], Ok(vec![None, None]));
    // ICU comes back to the same match forever
    for pattern in ["(.*)(?<!.)", r"([^a]*)(?<!.)\1"] {
        let found = groups(pattern, " 𐐀", 2..3);
        assert!(found.len() < 5 && found.last() == Some(&Err(ErrorKind::TimeOut)), "{pattern}: {found:?}");
    }
}

// What \b sees at the end depends on where ICU was in the text before, also if that was for a state that failed. With DOTALL a loop goes to the end without reading.
#[test]
fn remembering_leaves_the_index_where_it_was() {
    let long = "a".repeat(1_501);
    for (pattern, flags, text, region, expected) in [
        (r".+\B\b", Flags::DOTALL, " 𐐀 𐐀", 2..6, 3..6),
        (r"\D{0,2}[^a]?.*\b", Flags::DOTALL, " ba \n", 2..5, 2..5),
        (r"((?:a|.)*?)(a?)(?<=\R)|(\X*+)\b\b", Flags::NONE, "😀𐐀𐐀\u{301}\r\n ", 1..10, 9..9),
        (r".*.*\b\B", Flags::DOTALL, &long, 0..1_501, 0..1_501),
    ] {
        let text: Vec<u16> = text.encode_utf16().collect();
        let regex = Regex::new(pattern, flags).unwrap();
        for late in [None, Some(0), Some(u64::MAX)] {
            let region = Region::new(region.clone()).transparent(true);
            let found = regex.matches_utf16(&text, region, Limits::default().remember_after(late)).unwrap().next();
            assert_eq!(found.unwrap().unwrap().range(), expected, "{pattern} {late:?}");
        }
    }
}

#[test]
fn a_search_that_is_paused() {
    let text: Vec<u16> = "ab ac é😀 ad".encode_utf16().collect();
    let regex = Regex::new(r"\b(\w)(\w?)|\G ", Flags::NONE).unwrap();
    let all: Vec<_> = regex.matches_utf16(&text, Region::new(1..text.len()), Limits::default()).unwrap().map(Result::unwrap).collect();
    let mut paused = regex.matches_utf16(&text, Region::new(1..text.len()), Limits::default()).unwrap().pause();
    let mut found = Vec::new();
    loop {
        let mut matches = regex.resume(&text, paused);
        let Some(next) = matches.next() else { break };
        found.push(next.unwrap());
        paused = matches.pause();
    }
    assert!(all.len() > 4);
    assert_eq!(found, all);
}

// The steps for all matches in a text grow with the text and not with its square.
#[test]
fn all_matches_in_a_long_text() {
    for pattern in [r"\w+", r"\d*", r"(?<=a)b", r"\bab\b", r"(a)|(b)", r"^.*$"] {
        let regex = Regex::new(pattern, Flags::MULTILINE).unwrap();
        for text in ["ab ".repeat(100_000), "é ab\n".repeat(60_000)] {
            let text: Vec<u16> = text.encode_utf16().collect();
            let limits = Limits::default().steps(20 * text.len() as u64);
            let matches = regex.matches_utf16(&text, Region::new(0..text.len()), limits).unwrap();
            let found: Vec<_> = matches.map(|found| found.expect(pattern)).collect();
            assert!(found.len() >= if pattern.starts_with('^') { 1 } else { 60_000 });
        }
    }
}

// ICU puts a name into a set of UnicodeSet, [\p{name}], where a } ends the property. ICU 78 and NSRegularExpression on macOS 27.3 answer this.
#[test]
fn a_brace_in_the_name_of_a_class() {
    let text = "a}:1-b&A[]{^$ ßİkK\u{212a}ก一";
    let found = |pattern: &str, flags| -> Result<String, ErrorKind> {
        let regex = Regex::new(pattern, flags).map_err(|e| e.kind)?;
        Ok(text.chars().filter(|c| regex.is_full_match(c.encode_utf8(&mut [0; 4]), Limits::default()).unwrap()).collect())
    };
    let letters = "abAßİkK\u{212a}ก一";
    let with = |more: &str| -> String { text.chars().filter(|&c| letters.contains(c) || more.contains(c)).collect() };
    let without = |less: &str| -> String { text.chars().filter(|&c| !less.contains(c)).collect() };
    for (name, expected) in [
        ("alpha}", with("}")),
        ("L}", with("}")),
        ("alpha}}", with("}")),
        ("Alphabetic=yes}", with("}")),
        ("IsAlphabetic}", with("}")),
        ("alpha}0-9", with("}1")),
        // from 0 to the } that ICU adds
        ("alpha}0-", without("&-$ ")),
        ("alpha}{", with("")),
        ("alpha}{ab}", with("}")),
        ("alpha}{1}", with("}1")),
        ("alpha}$", with("}$")),
        ("alpha}[1]", with("}1")),
        ("alpha}\\p{N", with("1")),
        ("alpha}\\P{L}", text.into()),
        ("alpha}-[a-z]", "}AßİK\u{212a}ก一".into()),
        ("alpha}&[a-c]", "a}b".into()),
        ("alpha} ", with("} ")),
        ("Lu}", "}AİK\u{212a}".chars().filter(|&c| text.contains(c)).collect()),
    ] {
        assert_eq!(found(&format!("[[:{name}:]]"), Flags::NONE), Ok(expected.clone()), "{name}");
        assert_eq!(found(&format!("[[:^{name}:]]"), Flags::NONE), Ok(without(&expected)), "^{name}");
    }
    for name in [
        "a}",
        "}",
        "word}",
        "all}",
        "InThai}",
        "javaDigit}",
        "alpha}-",
        "alpha}&",
        "alpha}&&[a]",
        "alpha}[",
        "alpha}]",
        "alpha}a-a",
        "alpha}^",
        "Lu}1 - 9",
        "IsL}=",
    ] {
        assert_eq!(found(&format!("[[:{name}:]]"), Flags::NONE), Err(ErrorKind::PropertySyntax), "{name}");
    }
    for name in ["IsTitleCase}", "IsWord}", "IsL}]a"] {
        assert_eq!(found(&format!("[[:{name}:]]"), Flags::NONE), Err(ErrorKind::IllegalArgument), "{name}");
    }
    assert_eq!(found("[[:alpha}-[a-z]:]]", Flags::CASE_INSENSITIVE), Ok("}ßİก一".into()));
    // a string is equal to a character without case
    assert_eq!(
        (found("[[:N}{sS}:]]", Flags::NONE), found("[[:N}{sS}:]]", Flags::CASE_INSENSITIVE)),
        (Ok("}1".into()), Ok("}1ß".into()))
    );
    // spaces are left out after Is
    assert_eq!(found("[[:IsN}{ab} :]]", Flags::NONE), Ok("}1".into()));
    // outside of a set the name ends at the }
    assert_eq!(found(r"(?:\p{L}\})?.", Flags::NONE), Ok(text.into()));
    assert_eq!(found("[[:alpha}:]&&[a-z}1]]", Flags::NONE), Ok("a}bk".into()));
}

#[test]
fn a_brace_in_the_name_of_a_class_by_version() {
    let matches = |icu: u32, pattern: &str, text: &str| {
        Regex::for_icu(icu, pattern, Flags::NONE)
            .map(|regex| regex.is_full_match(text, Limits::default()).unwrap())
            .map_err(|e| e.kind.icu_name())
    };
    assert_eq!(matches(36, "[[:alpha}:]]", "}"), Err("U_REGEX_PROPERTY_SYNTAX"));
    assert_eq!(matches(40, "[[:alpha}:]]", "}"), Ok(true));
    // before ICU 64 only the property was negated, and a block was a property
    assert_eq!((matches(62, "[[:^alpha}:]]", "}"), matches(64, "[[:^alpha}:]]", "}")), (Ok(true), Ok(false)));
    assert_eq!((matches(62, "[[:InThai}:]]", "ก"), matches(64, "[[:InThai}:]]", "ก")), (Ok(true), Err("U_REGEX_PROPERTY_SYNTAX")));
    assert!(matches(62, "[[:IsAlphabetic}:]]", "a").is_err());
    // a character that a version doesn't have yet is itself, but isn't a letter
    assert_eq!(
        (
            matches(62, "[[:L}:]]", "\u{1e900}"),
            matches(57, "[[:L}:]]", "\u{1e900}"),
            matches(57, "[[:L}\u{1e900}:]]", "\u{1e900}")
        ),
        (Ok(true), Ok(false), Ok(true))
    );
}

// The places where \b matches with the flag w, as ICU 78 and NSRegularExpression on macOS 27.3 find them.
#[test]
fn words_of_hangul() {
    let boundaries = |icu: u32, flags: Flags, text: &str| -> Vec<usize> {
        let text: Vec<u16> = text.encode_utf16().collect();
        let regex = Regex::for_icu(icu, r"\b", Flags::UWORD | flags).unwrap();
        let found = regex.matches_utf16(&text, Region::new(0..text.len()), Limits::default()).unwrap();
        found.map(|found| found.unwrap().range().start).collect()
    };
    for (text, expected) in [
        ("한a", vec![0, 1, 2]),
        ("a한글b", vec![0, 1, 3, 4]),
        ("한1한", vec![0, 1, 2, 3]),
        ("_한_", vec![0, 1, 2, 3]),
        ("א한א", vec![0, 1, 2, 3]),
        ("a'한 한'a", vec![0, 1, 2, 3, 4, 5, 6, 7]),
        // only syllables that follow each other are one word, but a mark stays with the one before
        ("한\u{301}한", vec![0, 2, 3]),
        ("한\u{200d}글", vec![0, 2, 3]),
        // letters of syllables are letters like others
        ("ᄒaㅎbﾡ", vec![0, 5]),
        ("한\u{11ab}ᄒ글", vec![0, 1, 3, 4]),
        // next to the scripts that ICU has a dictionary for
        ("一한一", vec![0, 1, 2, 3]),
        ("カ한글カ", vec![0, 1, 3, 4]),
        ("ก한글ก", vec![0, 1, 3, 4]),
        ("あ한あ", vec![0, 1, 2, 3]),
    ] {
        assert_eq!(boundaries(78, Flags::NONE, text), expected, "{text}");
        assert_eq!(boundaries(78, Flags::APPLE_CHARACTERS, text), expected, "{text}");
    }
    // before it had a dictionary for Chinese and Japanese, which leaves Hangul out of the letters
    assert_eq!(boundaries(49, Flags::NONE, "a한\u{301}한1"), [0, 5]);
    assert_eq!(boundaries(51, Flags::NONE, "a한\u{301}한1"), [0, 1, 3, 4, 5]);
}

// Apple's rules for words have a colon that ends one, and for some years so did ICU's.
#[test]
fn words_with_a_colon() {
    let one = |icu: u32, flags: Flags, text: &str| {
        let regex = Regex::for_icu(icu, r"a\b.\bb", Flags::UWORD | flags).unwrap();
        !regex.is_full_match(text, Limits::default()).unwrap()
    };
    for (icu, unicode, apple) in [
        (55, (true, true), (true, true)),
        (57, (true, true), (false, true)),
        (70, (true, true), (false, true)),
        (72, (false, false), (false, false)),
        (77, (true, true), (false, false)),
        (78, (true, true), (false, false)),
    ] {
        assert_eq!((one(icu, Flags::NONE, "a:b"), one(icu, Flags::NONE, "a：b")), unicode, "{icu}");
        assert_eq!((one(icu, Flags::APPLE_CHARACTERS, "a:b"), one(icu, Flags::APPLE_CHARACTERS, "a：b")), apple, "{icu}");
        assert!(one(icu, Flags::APPLE_CHARACTERS, "a·b"));
    }
}

// How the rules for words changed. The answers are those of MATCHES on the releases that have the versions.
#[test]
fn words_by_version() {
    let ends = |icu: u32, text: &str, at: usize| {
        let pattern = format!(r"(?w).{{{at}}}\b.+");
        Regex::for_icu(icu, &pattern, Flags::NONE).unwrap().is_full_match(text, Limits::default()).unwrap()
    };
    // a text, a place in it, and the versions from the first to the last that have a word end there
    for (text, at, first, last) in [
        // . and ' were only in the middle of numbers and of words, in this order
        ("a.a", 1, 32, 36),
        ("a'a", 1, 0, 0),
        ("1'1", 1, 32, 36),
        ("1.1", 1, 0, 0),
        // Hebrew has its own rules since Unicode 6.3
        ("א'", 1, 32, 51),
        ("א\"א", 1, 32, 51),
        ("א\"א", 2, 32, 51),
        // several spaces, and a joiner before a pictograph
        ("  ", 1, 32, 59),
        ("\u{200d}😀", 1, 32, 57),
        // where ICU's dictionary for Japanese ended a word, before a mark too
        ("ア_", 1, 51, 72),
        ("_ア", 1, 51, 72),
        ("あ\u{301}", 1, 51, 72),
        ("一\u{200d}", 1, 51, 72),
        ("アア", 1, 0, 0),
        ("ア\u{301}a", 2, 32, 78),
    ] {
        for icu in [32, 36, 40, 49, 51, 53, 57, 59, 62, 70, 72, 74, 78] {
            assert_eq!(ends(icu, text, at), (first..=last).contains(&icu), "{text} at {at} in ICU {icu}");
        }
    }
    // \b by itself goes over format characters too since ICU 4.0
    for icu in [32, 36, 40, 78] {
        let regex = Regex::for_icu(icu, r"a\b.", Flags::NONE).unwrap();
        assert_eq!(regex.is_full_match("a\u{200d}", Limits::default()).unwrap(), icu < 40, "{icu}");
        assert_eq!(regex.is_full_match("a\u{ad}", Limits::default()).unwrap(), icu < 40, "{icu}");
        assert!(!regex.is_full_match("a\u{301}", Limits::default()).unwrap(), "{icu}");
    }
}
