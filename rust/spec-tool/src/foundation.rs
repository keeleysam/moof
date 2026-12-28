/*!
`spec-tool foundation` writes questions about NSRegularExpression and compare:options: for tools/compare-apple: a line of JSON with an op of spec/foundation/wire.md and its request.

`--regex N` and `--strings N` make that many from a seed. `--recorded regex` and `--recorded strings` are those of spec/foundation/regular-expressions.ndjson and spec/foundation/string-comparisons.ndjson: some that show one thing each, and then made ones.
*/

use std::fmt::Write;

use crate::questions::grammar::{pattern_and_text, set_around_name, with_range, words, Random};

// quoted is a string in JSON, where half of a surrogate pair is an escape.
fn quoted(units: &[u16]) -> String {
    let mut out = String::from("\"");
    for c in char::decode_utf16(units.iter().copied()) {
        match c {
            Ok(c) => {
                let text = serde_json::to_string(&c).expect("a character is JSON");
                out.push_str(&text[1..text.len() - 1]);
            }
            Err(half) => write!(out, "\\u{:04x}", half.unpaired_surrogate()).unwrap(),
        }
    }
    out + "\""
}

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

// Question is a request as it is put together.
struct Question {
    op: &'static str,
    members: String,
}

impl Question {
    fn new(op: &'static str) -> Question {
        Question { op, members: String::new() }
    }

    fn with(mut self, name: &str, value: impl std::fmt::Display) -> Question {
        let comma = if self.members.is_empty() { "" } else { "," };
        write!(self.members, "{comma}\"{name}\":{value}").unwrap();
        self
    }

    fn units(self, name: &str, value: &[u16]) -> Question {
        self.with(name, quoted(value))
    }

    // options are left out where they are 0
    fn bits(self, name: &str, value: u32) -> Question {
        if value == 0 {
            return self;
        }
        self.with(name, value)
    }

    fn range(self, range: Option<(usize, usize)>) -> Question {
        match range {
            Some((location, length)) => self.with("range", format_args!("[{location},{length}]")),
            None => self,
        }
    }

    fn line(self) -> String {
        format!("{{\"op\":\"{}\",\"request\":{{{}}}}}\n", self.op, self.members)
    }
}

fn some_bits(r: &mut Random, bits: &[(u32, usize)]) -> u32 {
    bits.iter().filter(|&&(_, one_in)| r.below(one_in) == 0).map(|&(bit, _)| bit).sum()
}

// half puts half of a surrogate pair in a string, now and then.
fn half(r: &mut Random, units: &mut Vec<u16>, one_in: usize) {
    if r.below(one_in) == 0 {
        let at = r.below(units.len() + 1);
        units.insert(at, [0xd83d, 0xde00][r.below(2)]);
    }
}

fn range(r: &mut Random, length: usize) -> Option<(usize, usize)> {
    let start = r.below(length + 1);
    match r.below(60) {
        0..=29 => None,
        30 => Some((start, length - start + 1 + r.below(3))),
        _ => Some((start, r.below(length - start + 1))),
    }
}

const TEMPLATE: &[&str] = &[
    "$0", "$1", "$1", "$2", "$3", "$9", "$10", "$01", "$00", "$110", "$", "$", "\\", "\\", "\\\\", "\\$", "$$", "$$1", "${n}", "$n", "$<n>", "$٣", "a", "0", "é", "😀", "e\u{301}", "\u{301}", " ",
    "\n", "\"",
];

fn template(r: &mut Random) -> Vec<u16> {
    let mut out: Vec<u16> = (0..r.below(5)).flat_map(|_| units(r.pick(TEMPLATE))).collect();
    half(r, &mut out, 30);
    out
}

fn regex_question(r: &mut Random) -> Question {
    if r.below(6) == 0 {
        let (pattern, text, (start, end)) = with_range(r);
        let op = ["regex_matches", "regex_matches", "regex_count", "regex_replace"][r.below(4)];
        let question = Question::new(op)
            .units("pattern", &units(&pattern))
            .bits("options", some_bits(r, &[(1, 6), (8, 4), (16, 6), (32, 8)]))
            .units("string", &text)
            .bits("matchingOptions", some_bits(r, &[(4, 6), (8, 4), (16, 4)]))
            .range(Some((start, end - start)));
        return if op == "regex_replace" { question.units("template", &template(r)) } else { question };
    }
    let (mut pattern, mut text) = pattern_and_text(r);
    // of these there are few, and they don't change what the questions after them are
    let mut rare = Random(r.0);
    let mut unicode_words = false;
    match rare.below(16) {
        0 => pattern += &set_around_name(&mut rare),
        1 => {
            (pattern, text) = words(&mut rare);
            unicode_words = true;
        }
        _ => {}
    }
    let mut text = units(&text);
    if r.below(30) == 0 {
        pattern = "()".repeat(r.below(12)) + &pattern;
    }
    let mut pattern = units(&pattern);
    half(r, &mut pattern, 60);
    half(r, &mut text, 15);
    // a longer one in ASCII comes to ICU in pieces
    if r.below(8) == 0 {
        text = text.repeat(1 + r.below(12));
    }
    // ICU looks up words of some scripts in dictionaries, for \b with this option, and this library doesn't
    let in_dictionary = |unit: &u16| matches!(unit, 0x0e00..=0x0eff | 0x1000..=0x109f | 0x1780..=0x17ff | 0x2e80..=0x312f | 0x3190..=0xabff);
    let mut options = some_bits(r, &[(1, 6), (2, 6), (4, 20), (8, 6), (16, 6), (32, 8), (64, 8)]);
    if unicode_words {
        options |= 64;
    }
    if pattern.iter().chain(&text).any(in_dictionary) {
        options &= !64;
    }
    let question = |op| Question::new(op).units("pattern", &pattern).bits("options", options);
    let kind = r.below(20);
    match kind {
        0 => return question("regex_info"),
        1 | 2 => {
            return Question::new("regex_escape")
                .units("string", if kind == 1 { &pattern } else { &text })
                .with("template", r.below(3) == 0)
        }
        3 | 4 => {
            let groups = 1 + r.below(12);
            let pairs: Vec<String> = (0..groups)
                .map(|_| {
                    let start = r.below(text.len() + 1);
                    let length = r.below(text.len() - start + 1);
                    if r.below(5) == 0 {
                        "-1,0".to_string()
                    } else {
                        format!("{start},{length}")
                    }
                })
                .collect();
            let offset = if r.below(3) == 0 { r.below(5) as i32 } else { 0 };
            return question("regex_replacement")
                .units("string", &text)
                .with("match", format_args!("[{}]", pairs.join(",")))
                .with("offset", offset)
                .units("template", &template(r));
        }
        _ => {}
    }
    let op = match kind {
        5 => "regex_count",
        6..=9 => "regex_replace",
        _ => "regex_matches",
    };
    let matching = some_bits(r, &[(4, 6), (8, 4), (16, 4)]);
    let question = question(op).units("string", &text).bits("matchingOptions", matching).range(range(r, text.len()));
    match op {
        "regex_replace" => question.units("template", &template(r)),
        "regex_matches" if r.below(4) == 0 => question.with("limit", 1),
        _ => question,
    }
}

const LETTERS: &[&str] = &[
    "a",
    "a",
    "A",
    "b",
    "B",
    "e",
    "E",
    "i",
    "I",
    "s",
    "ss",
    "f",
    "K",
    "z",
    "0",
    "0",
    "1",
    "1",
    "2",
    "9",
    "10",
    "00",
    "18446744073709551616",
    "18446744073709551615",
    "99999999999999999999",
    " ",
    "-",
    ".",
    "_",
    "\n",
    "\0",
    "\t",
    "é",
    "É",
    "e\u{301}",
    "E\u{301}",
    "è",
    "ê",
    "ế",
    "e\u{302}\u{301}",
    "\u{301}",
    "\u{301}",
    "\u{302}",
    "\u{323}",
    "\u{327}",
    "\u{345}",
    "\u{308}",
    "ß",
    "ẞ",
    "ſ",
    "ŉ",
    "ﬁ",
    "ﬃ",
    "ı",
    "İ",
    "K",
    "Å",
    "Å",
    "å",
    "a\u{30a}",
    "ø",
    "Ø",
    "ñ",
    "ǆ",
    "ǅ",
    "Α",
    "α",
    "ά",
    "ΐ",
    "Σ",
    "σ",
    "ς",
    "ᾳ",
    "ᾼ",
    "ᾴ",
    "И",
    "й",
    "и\u{306}",
    "ӂ",
    "Ԑ",
    "ԑ",
    "Ꭰ",
    "ꭰ",
    "ᏸ",
    "Ა",
    "ა",
    "Ⲁ",
    "ⲁ",
    "Ｈ",
    "ｈ",
    "Ａ",
    "ａ",
    "０",
    "９",
    "＋",
    "￣",
    "ｶ",
    "カ",
    "ガ",
    "カ\u{3099}",
    "ﾞ",
    "ｶﾞ",
    "が",
    "か\u{3099}",
    "가",
    "ᄀ",
    "ᅡ",
    "ᆨ",
    "각",
    "ﾡ",
    "क",
    "क\u{93c}",
    "क़",
    "\u{94d}",
    "\u{94d}",
    "ั",
    "ก",
    "ก\u{e31}",
    "٣",
    "٠",
    "१",
    "😀",
    "😁",
    "👍🏽",
    "\u{1f3fd}",
    "\u{200d}",
    "\u{200c}",
    "\u{fe0f}",
    "\u{ad}",
    "𐐀",
    "𐐨",
    "𝐀",
    "𞤀",
    "𞤢",
    "𑂚",
    "𑂙\u{110ba}",
    "\u{110ba}",
    "\u{1d165}",
    "\u{e0100}",
    "\u{ffff}",
    "\u{ff9e}",
    "\u{ffa0}",
    "\u{fb1d}",
    "\u{5b4}",
    "\u{64b}",
    "\u{651}",
    "你",
    "\u{f900}",
    "豈",
    "\u{a0}",
    "\u{200b}",
    "\u{feff}",
    "¼",
    "²",
    "Ⅷ",
    "ⅷ",
    "Ⓐ",
    "ⓐ",
];

fn strings_question(r: &mut Random) -> Question {
    let own: Vec<&str> = (0..1 + r.below(5)).map(|_| r.pick(LETTERS)).collect();
    let make = |r: &mut Random| -> Vec<&str> { (0..r.below(7)).map(|_| if r.below(4) > 0 { r.pick(&own) } else { r.pick(LETTERS) }).collect() };
    let parts = make(r);
    // mostly nearly the same string
    let mut other = if r.below(4) == 0 { make(r) } else { parts.clone() };
    for _ in 0..r.below(3) {
        let at = r.below(other.len() + 1);
        match r.below(3) {
            0 if at < other.len() => drop(other.remove(at)),
            1 if at < other.len() => other[at] = r.pick(LETTERS),
            _ => other.insert(at, r.pick(LETTERS)),
        }
    }
    let [mut a, mut b] = [parts, other].map(|parts| units(&parts.concat()));
    half(r, &mut a, 30);
    half(r, &mut b, 30);
    if r.below(200) == 0 {
        let marks = units(&"\u{301}".repeat(60 + r.below(8)));
        a.extend(&marks);
        b.extend(&marks[r.below(3)..]);
    }
    let options = some_bits(r, &[(1, 3), (2, 4), (4, 20), (8, 20), (64, 3), (128, 3), (256, 3), (512, 4), (1024, 40)]);
    let range = (r.below(4) == 0).then(|| {
        let start = r.below(a.len() + 1);
        (start, r.below(a.len() - start + 1))
    });
    Question::new("string_compare").units("a", &a).units("b", &b).bits("options", options).range(range)
}

fn made(n: usize, seed: u64, question: fn(&mut Random) -> Question) -> String {
    let mut r = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    (0..n).map(|_| question(&mut r).line()).collect()
}

pub fn regex(n: usize, seed: u64) -> String {
    made(n, seed, regex_question)
}

pub fn strings(n: usize, seed: u64) -> String {
    made(n, seed, strings_question)
}

// How long a made question can be to be recorded.
const RECORDED: usize = 240;

fn recorded(shown: impl Iterator<Item = Question>, made: String) -> String {
    let made: Vec<&str> = made.lines().filter(|line| line.len() <= RECORDED).take(300).collect();
    shown.map(Question::line).collect::<String>() + &made.join("\n") + "\n"
}

const LOWEST: u16 = 0xde00;
const HIGH: u16 = 0xd83d;

pub fn recorded_regex() -> String {
    let regex = |op, pattern: &str, options, text: &str| Question::new(op).units("pattern", &units(pattern)).bits("options", options).units("string", &units(text));
    let mut all = Vec::new();
    // what a pattern is, by its options
    for (pattern, options) in [
        ("(a)(?:b)(?<year>c)", 0),
        ("(?<n>a)(?<nn>b)", 0),
        ("a", 0),
        ("", 0),
        ("", 4),
        ("(", 0),
        ("(", 4),
        ("a # b)", 2),
        ("a # b)", 0),
        ("[", 0),
        ("*", 0),
        (r"\p{Nope}", 0),
        ("(?<n>a)(?<n>b)", 0),
        ("(?<=a*)b", 0),
        (r"\2(a)", 0),
        ("a{2,1}", 0),
        (r"\", 0),
    ] {
        all.push(Question::new("regex_info").units("pattern", &units(pattern)).bits("options", options));
    }
    for (pattern, options, text) in [
        ("a", 0, "banana"),
        ("A", 1, "banana"),
        ("a n", 2, "banana"),
        ("a.n", 4, "a.nxn"),
        ("a b", 6, "ab a b"),
        (".", 4, "a.b"),
        ("a.b", 0, "a\nb"),
        ("a.b", 8, "a\nb"),
        ("^b$", 0, "a\nb\r\nc"),
        ("^b$", 16, "a\nb\r\nc"),
        (".+", 0, "a\rb\nc"),
        (".+", 32, "a\rb\nc"),
        (r"\b", 0, "can't 3.5"),
        (r"\b", 64, "can't 3.5"),
        ("(a)|(b)", 0, "ab"),
        ("(?<n>a)?b", 0, "bab"),
        ("x*", 0, "axb"),
        ("x*", 0, ""),
        ("a|", 0, "aab"),
        ("(?=(a))", 0, "aba"),
        (r"\Ga", 0, "aaba"),
        (r"(?<=a)b", 0, "abb"),
        ("strasse", 1, "STRAßE"),
        ("ß", 1, "SS"),
        ("é", 0, "e\u{301}"),
        (r"\X", 0, "e\u{301}👨\u{200d}👩x"),
        (r"\R", 0, "\r\n\n\r\u{2028}"),
        ("😀+", 0, "a😀😀b"),
        (".", 0, "a😀b"),
        (r"(?=(a))\1b", 0, "ab"),
        (r"(\w)\1", 0, "aabccd"),
        (r"\d+", 0, "12 ٣٤"),
        ("(?i)k", 0, "K"),
        (r"a.*\b", 8, "ab "),
        // characters which are for private use in Unicode, and have properties of Apple's
        (r"\w+", 0, "\u{f8c1}\u{f870}\u{f8a2} \u{f8ff}\u{f8a1}"),
        (r"\p{So}|\p{Nd}", 0, "\u{f8c1}\u{f8ff}\u{f8a1}\u{f7f0}\u{f7ef}"),
        (r"\p{Co}", 0, "\u{f8ff}\u{f7ef}\u{f900}\u{e000}"),
        (r"[[:Common:]&&[^\p{S}]]", 0, "\u{f8ff}\u{f8b4}\u{f7ef}"),
        (r"\p{nv=13}|\p{lb=OP}|\p{ea=F}|\p{bc=R}", 0, "\u{f8a2}\u{f8be}\u{f8b7}\u{f883}\u{f8ff}"),
        (r"\X", 0, "a\u{f870}\u{f8c1}\u{f8ff}"),
        (r"\b", 0, "\u{f8ff}\u{f8c1}\u{f870} \u{f870}a"),
        (r"\b", 64, "\u{f8ff}\u{f8c1}\u{f870} a\u{f8c1}"),
        ("\u{f8c1}", 1, "\u{f8c1}"),
        // a name with a } in it is more of a set after that
        ("[[:alpha}:]]", 0, "a}:1"),
        ("[[:^alpha}0-9:]]", 0, "a}:1"),
        ("[[:IsLu}-[A]{ß}:]]", 1, "aBß}"),
        ("[[:a}:]]", 0, "a}:1"),
        // Hangul next to other text
        (r"\b", 64, "한a a한글 한1 한_ ᄒa 한\u{301}한 一한 한ก"),
        (r"\b", 64, "a:b a：b a.b"),
    ] {
        all.push(regex("regex_matches", pattern, options, text));
        all.push(regex("regex_count", pattern, options, text));
    }
    // a part of the string, and how its ends count
    for (pattern, text, location, length) in [
        ("^a$", "bab", 1, 1),
        (r"\Aa\z", "bab", 1, 1),
        (r"\ba\b", "bab", 1, 1),
        ("a(?=b)", "bab", 1, 1),
        ("a(?!b)", "bab", 1, 1),
        ("(?<=b)a", "bab", 1, 1),
        ("(?<!b)a", "bab", 1, 1),
        ("a", "aab a", 1, 3),
        ("a", "baa", 0, 3),
        ("x*", "aab", 1, 2),
        ("", "a", 0, 1),
        ("a", "a", 1, 0),
        ("$", "a", 1, 0),
        ("a", "a", 1, 1),
        ("a", "a", 2, 0),
        (".", "😀😀", 0, 3),
        (".", "😀😀😀", 1, 4),
        (".", "😀x", 1, 2),
        (".", "e\u{301}", 0, 1),
        (r"\X", "e\u{301}x", 0, 1),
        (r"\R", "\r\n", 0, 1),
        (r"\G|.", "😀😀", 0, 3),
        // a match or a group that ends before it starts
        ("(.*)😀", "a😀", 2, 1),
        (".*(?=😀)", "a😀", 2, 1),
        (r"(.*?)\b(?=😀)|a", "a😀", 2, 1),
        // \b at the start of the range, which divides the character before it
        (r"\b", "𐐀a ", 1, 2),
        (r"\b", "𐐀a ", 1, 1),
        (r"(?<=\b.)", "𐐀", 1, 1),
        // ICU only has all of an ASCII string if it began to read at the start, or got to the end from there
        (r"(?=b)|\R", "xb\r\n\r", 1, 2),
        (r"(?=b)|\R", "b\r\n\r", 0, 2),
        (r"(?<=\R)", "\r\n\r\n", 2, 2),
        (r"(?<=\R)", "\r\n\r\n", 0, 3),
        (r"(?<=x)|\R", "xb\r\n\r", 1, 2),
    ] {
        for matching in [0, 4, 8, 16, 24] {
            all.push(regex("regex_matches", pattern, 0, text).bits("matchingOptions", matching).range(Some((location, length))));
        }
    }
    all.push(regex("regex_matches", "a", 0, "banana").with("limit", 1));
    all.push(regex("regex_matches", "a", 0, "banana").with("limit", 1).range(Some((2, 4))));
    let with_halves: [(&[u16], &[u16]); 4] = [
        (&[HIGH], &[0x61, HIGH, 0x62]),
        (&[b'.'.into()], &[HIGH, LOWEST, LOWEST]),
        (&[b'['.into(), HIGH, b']'.into()], &[HIGH, HIGH, LOWEST]),
        (&[HIGH, b'.'.into()], &[HIGH, 0x61]),
    ];
    for (pattern, text) in with_halves {
        for options in [0, 4] {
            all.push(Question::new("regex_matches").units("pattern", pattern).bits("options", options).units("string", text));
        }
    }
    // templates
    let eleven = "(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)(k)";
    for (pattern, text, template) in [
        ("a", "banana", ""),
        ("a", "banana", "<$0>"),
        ("(a)(n)?", "banana", "[$1$2$3]"),
        ("(a)", "a", "$10"),
        ("(a)", "a", "$01"),
        ("a", "a", "$10"),
        (eleven, "abcdefghijk", "$1 $10 $11 $110 $12 $99 $01"),
        ("(a)", "a", "$"),
        ("(a)", "a", "$$1"),
        ("(a)", "a", r"\$1"),
        ("(a)", "a", r"\\$1"),
        ("(a)", "a", r"\n\"),
        ("(a)", "a", "$x${1}"),
        ("(?<n>a)", "a", "${n}$n$<n>"),
        ("(a)", "a", "$١"),
        ("(a)", "a", r"\😀$1"),
        ("(a)", "a", "😀$1"),
        (r"(\$1)", "$1", "$1$1"),
        ("x*", "ab", "-"),
        ("(?=(b))", "ab", "$1"),
    ] {
        all.push(regex("regex_replace", pattern, 0, text).units("template", &units(template)));
    }
    let hundred = "()".repeat(98) + "(a)(b)";
    all.push(regex("regex_replace", &hundred, 0, "ab").units("template", &units("$100 $99 $099 $1000 $101 $98")));
    for template in ["$0", "<$1|$0>", "x"] {
        for pattern in ["(.*)😀", ".*(?=😀)"] {
            all.push(regex("regex_replace", pattern, 0, "a😀").range(Some((2, 1))).units("template", &units(template)));
        }
    }
    all.push(regex("regex_replace", "a", 0, "aaa").range(Some((1, 1))).units("template", &units("b")));
    all.push(regex("regex_replace", "a", 0, "aabaa").bits("matchingOptions", 4).units("template", &units("$0$0")));
    all.push(regex("regex_replace", "x*", 0, "😀").range(Some((1, 1))).units("template", &units("b")));
    for (matched, offset, template) in [
        ("[1,2,1,1,2,1]", 0, "$2$1$0"),
        ("[1,2,1,1,2,1]", 1, "$2$1$0"),
        ("[2,2,2,1,3,1]", -1, "$2$1$0"),
        ("[1,2,-1,0]", 0, "<$1>"),
        ("[1,2]", 0, "<$1>"),
        ("[1,2,9,1]", 0, "$0"),
        ("[1,2,9,1]", 0, "$1"),
        ("[1,2,9,0]", 0, "<$1>"),
    ] {
        let question = Question::new("regex_replacement").units("pattern", &units("(a)")).units("string", &units("abcde"));
        all.push(question.with("match", matched).with("offset", offset).units("template", &units(template)));
    }
    // every ASCII character, and pairs and halves before one that has a meaning
    let ascii: String = (0..0x80).map(char::from).collect();
    let halves: Vec<u16> = [&units("a.😀.é.")[..], &[HIGH], &units("..a.")[..], &[LOWEST, HIGH], &units("$$")[..]].concat();
    for text in [units(&ascii), halves, Vec::new()] {
        for template in [false, true] {
            all.push(Question::new("regex_escape").units("string", &text).with("template", template));
        }
    }
    recorded(all.into_iter(), made(900, 27, regex_question))
}

pub fn recorded_strings() -> String {
    let mut all = Vec::new();
    for (a, b, options) in [
        ("", "", &[0][..]),
        ("", "a", &[0, 512]),
        ("a", "a", &[0, 2]),
        ("a", "b", &[0, 1, 2, 4, 8]),
        ("ab", "a", &[0]),
        ("a", "A", &[0, 1, 2, 3, 513, 1024]),
        ("Z", "a", &[0, 1]),
        ("é", "e\u{301}", &[0, 2, 512, 514]),
        ("é", "e", &[0, 128, 130, 640]),
        ("e\u{301}\u{323}", "e\u{323}\u{301}", &[0, 2]),
        ("e\u{301}\u{302}", "e\u{302}\u{301}", &[0]),
        ("É", "e", &[1, 128, 129]),
        ("\u{301}", "", &[0, 128]),
        ("a", "a\u{301}", &[0, 128]),
        ("ß", "ss", &[0, 1]),
        ("ﬁ", "fi", &[0, 1, 128]),
        ("İ", "i", &[1, 129]),
        ("ς", "σ", &[0, 1]),
        ("Ａ", "A", &[0, 256]),
        ("Ａ", "a", &[1, 256, 257]),
        ("ｶﾞ", "ガ", &[0, 256, 384]),
        ("が", "か", &[0, 128]),
        ("가", "\u{1100}\u{1161}", &[0, 2]),
        ("क\u{93c}", "क", &[0, 128]),
        ("𐐀", "𐐨", &[0, 1]),
        ("𐐀", "a𐐨", &[1]),
        ("😀", "\u{ffff}", &[0, 1]),
        ("file9", "file10", &[0, 64]),
        ("file09", "file9", &[0, 64, 576]),
        ("file9", "file09", &[576]),
        ("1.10", "1.9", &[0, 64]),
        ("-5", "-10", &[64]),
        ("1a", "01", &[64]),
        ("18446744073709551615", "18446744073709551614", &[64]),
        ("18446744073709551616", "1", &[64]),
        ("18446744073709551617", "1", &[64, 576]),
        ("0000000000000000000000000000001", "1", &[64, 576]),
        ("٣", "١٠", &[64]),
        ("１０", "９", &[64, 320]),
        ("a\0b", "a\0c", &[0]),
        ("eé", "e\u{301}", &[0]),
        ("\u{200d}", "", &[0, 1, 128]),
        ("\u{feff}a", "a", &[0]),
        ("aB", "Ab", &[513]),
    ] {
        for &option in options {
            for (a, b) in [(a, b), (b, a)] {
                all.push(Question::new("string_compare").units("a", &units(a)).units("b", &units(b)).bits("options", option));
            }
        }
    }
    for (a, b, range) in [
        ("abc", "b", (1, 1)),
        ("abc", "bc", (1, 1)),
        ("abc", "b", (1, 2)),
        ("abc", "", (3, 0)),
        ("e\u{301}", "e", (0, 1)),
        ("é1", "1", (1, 1)),
        ("a10", "9", (1, 2)),
        ("a10", "9", (1, 1)),
        ("😀", "😀", (0, 1)),
    ] {
        for options in [0, 64, 128] {
            all.push(Question::new("string_compare").units("a", &units(a)).units("b", &units(b)).bits("options", options).range(Some(range)));
        }
    }
    // marks are put in order up to a number of them
    for count in [58, 60, 61, 62, 63, 64, 70, 198, 250] {
        let marks = "\u{301}".repeat(count);
        let [a, b] = [format!("e{marks}\u{323}"), format!("e\u{323}{marks}")];
        all.push(Question::new("string_compare").units("a", &units(&a)).units("b", &units(&b)));
    }
    all.push(Question::new("string_compare").units("a", &[HIGH]).units("b", &[LOWEST]));
    all.push(Question::new("string_compare").units("a", &[HIGH, LOWEST]).units("b", &[HIGH]));
    recorded(all.into_iter(), strings(400, 27))
}
