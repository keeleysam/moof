/*
Random patterns with a text for each, from a small grammar over ICU's syntax, now and then with a character taken out, put in or doubled. A pattern and its text are made of the same few characters, so that many match or nearly match.
*/

pub struct Random(pub u64);

// Of the things that are mostly errors, one in this many.
const RARELY: usize = 60;

impl Random {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n
    }

    pub fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }

    fn mostly<'a>(&mut self, good: &[&'a str], bad: &[&'a str]) -> &'a str {
        let of = if self.below(RARELY) == 0 { bad } else { good };
        self.pick(of)
    }
}

const CHARACTERS: &[&str] = &[
    "a", "b", "c", "A", "B", "s", "S", "k", "1", "2", "_", "-", " ", "\n", "\r", "\r\n", "\t", "ß", "ſ", "K", "İ", "i", "ŉ", "ﬃ", "f", "é", "e\u{301}", "\u{301}", "\u{200d}", "😀", "👨", "🇨", "🇦",
    "ก", "٣", "Σ", "ς", "\u{85}", "\u{2028}", "&", "'", ".", "한", "ᄒ", "ᅡ", "क", "\u{94d}", "ष",
    // for private use in Unicode, and a symbol, a letter, a mark and two numbers for Apple
    "\u{f8ff}", "\u{f8c1}", "\u{f870}", "\u{f8a1}", "\u{f8a2}",
];
const CLASSES: &[&str] = &[
    r"\w",
    r"\W",
    r"\d",
    r"\D",
    r"\s",
    r"\S",
    r"\h",
    r"\H",
    r"\v",
    r"\V",
    r"\p{L}",
    r"\P{L}",
    r"\p{Lu}",
    r"\p{Ll}",
    r"\p{Latin}",
    r"\p{IsAlphabetic}",
    r"\p{InThai}",
    r"\p{M}",
    r"\p{Script=Greek}",
    r"\p{ASCII}",
    r"\p{So}",
    r"\p{Co}",
    r"\p{Script=Common}",
    r"\p{nv=13}",
];
const BAD_CLASSES: &[&str] = &[r"\p{Nope}", r"\p{IsNope}", r"\p{L", r"\N{X}"];
const ATOMS: &[&str] = &[
    ".",
    "^",
    "$",
    r"\b",
    r"\B",
    r"\A",
    r"\Z",
    r"\z",
    r"\G",
    r"\R",
    r"\X",
    r"\x41",
    r"\u0061",
    r"\U0001F600",
    r"\x{df}",
    r"\012",
    r"\0101",
    r"\n",
    r"\cA",
    r"\Qa.b\E",
    r"\y",
    r"\.",
];
const BAD_ATOMS: &[&str] = &[r"\1", r"\2", r"\k<n>", r"\N{X}", r"\x{110000}", r"\0", r"\u12", r"\Qa", "#", "(?i)*", "|+"];
const OPENS: &[&str] = &["(", "(", "(", "(?:", "(?:", "(?>", "(?=", "(?!", "(?<=", "(?<!", "(?i:", "(?i-s:", "(?x: ", "(?m-i:", "(?d:"];
const BAD_OPENS: &[&str] = &["(?<n>", "(?#", "(?P<n>", "(?<n", "(?q:"];
const QUANTIFIERS: &[&str] = &[
    "*", "+", "?", "*?", "+?", "??", "*+", "++", "?+", "{2}", "{0}", "{1}", "{0,1}", "{1,2}", "{2,}", "{0,}", "{0,2}?", "{1,}?", "{1,3}+", "{2,11}", "{0,12}?",
];
const BAD_QUANTIFIERS: &[&str] = &["{3,1}", "{,2}", "{2", "**", "{99999999999}"];

fn set(r: &mut Random, own: &[&str], depth: usize, out: &mut String) {
    out.push_str(r.pick(&["[", "[", "[", "[^"]));
    for _ in 0..1 + r.below(4) {
        match r.below(14) {
            0..=5 => out.push_str(r.pick(own)),
            6 | 7 => {
                out.push_str(r.pick(&["a", "b", "A", "1", "é", "ß", " "]));
                out.push('-');
                out.push_str(r.mostly(&["é", "z", "ſ", "😀"], &["Z", "9", r"\w"]));
            }
            8 | 9 => out.push_str(r.mostly(CLASSES, BAD_CLASSES)),
            10 => out.push_str(r.pick(&["&&b", "--b", "&&[ab]", "--[b]", "&", "[:alpha:]", "[:^L:]", ":", "^", r"\]", r"\n"])),
            _ if depth > 0 => {
                out.push_str(r.pick(&["", "", "&&", "--", "&"]));
                set(r, own, depth - 1, out);
            }
            _ => out.push('b'),
        }
    }
    out.push(']');
}

/*
own is the few characters this question is made of. groups counts the capture groups that are closed, which a backreference can name.
*/
fn pattern(r: &mut Random, own: &[&str], groups: &mut usize, named: &mut bool, depth: usize, out: &mut String) {
    for _ in 0..r.below(4) + usize::from(depth > 1) {
        match r.below(16) {
            0..=4 => out.push_str(r.pick(own)),
            5 | 6 => out.push_str(r.mostly(CLASSES, BAD_CLASSES)),
            7 if *groups > 0 && r.below(3) == 0 => {
                let group = 1 + r.below(*groups);
                out.push_str(&if *named && r.below(2) == 0 { r"\k<n>".into() } else { format!(r"\{group}") });
            }
            7 | 8 => out.push_str(r.mostly(ATOMS, BAD_ATOMS)),
            9 | 10 => set(r, own, 2, out),
            11 => {
                // nothing that could be repeated
                out.push_str(r.pick(&["(?i)", "(?-i)", "(?s)", "(?x)", "(?m)", "(?d)", "(?-m)", "|"]));
                continue;
            }
            _ if depth > 0 => {
                let name = !*named && r.below(8) == 0;
                let open = if name { "(?<n>" } else { r.mostly(OPENS, BAD_OPENS) };
                out.push_str(open);
                pattern(r, own, groups, named, depth - 1, out);
                if r.below(3) == 0 {
                    out.push('|');
                    pattern(r, own, groups, named, depth - 1, out);
                }
                out.push(')');
                *groups += usize::from(name || open == "(");
                *named |= name;
            }
            _ => out.push('a'),
        }
        if r.below(3) == 0 {
            out.push_str(r.mostly(QUANTIFIERS, BAD_QUANTIFIERS));
        }
    }
}

pub fn pattern_and_text(r: &mut Random) -> (String, String) {
    let mut own = vec!["a", "b"];
    own.extend((0..1 + r.below(4)).map(|_| r.pick(CHARACTERS)).collect::<Vec<_>>());
    let mut text_of_pattern = String::new();
    // ICU's C functions refuse an empty pattern, its classes don't
    while text_of_pattern.is_empty() {
        pattern(r, &own, &mut 0, &mut false, 3, &mut text_of_pattern);
    }
    if r.below(20) == 0 && text_of_pattern.chars().count() > 1 {
        let mut cs: Vec<char> = text_of_pattern.chars().collect();
        let at = r.below(cs.len());
        match r.below(3) {
            0 => drop(cs.remove(at)),
            1 => cs.insert(at, cs[at]),
            _ => cs.insert(at, r.pick(&["(", ")", "[", "]", "{", "}", "\\", "|", "*", "&", "-", "?"]).chars().next().unwrap()),
        }
        text_of_pattern = cs.into_iter().collect();
    }
    let mut text = String::new();
    for _ in 0..r.below(9) {
        text.push_str(if r.below(4) > 0 { r.pick(&own) } else { r.pick(CHARACTERS) });
    }
    (text_of_pattern, text)
}

/*
A pattern with a text and the range of it to search, for what depends on where a range begins and ends: between the halves of a pair, between \r and \n, or anywhere in ASCII, which ICU may only have a part of.
*/
pub fn with_range(r: &mut Random) -> (String, Vec<u16>, (usize, usize)) {
    const TAKEN: &[&str] = &[".", r"\w", "[^a]", r"\D", r"\W", "(?:a|.)", r"\X", "a"];
    const COUNTS: &[&str] = &["*", "*", "+", "?", "*?", "{0,2}", "*+", ""];
    const RESTS: &[&str] = &[
        r"\1",
        r"\1",
        r"(?i:\1)",
        r"\b",
        r"\b",
        r"\B",
        r"\R",
        r"\R",
        r"|\R",
        "|",
        "$",
        "^",
        "(?=😀)",
        "(?=b)",
        "(?=.)",
        r"(?=\R)",
        "(?<!.)",
        "(?<=a)",
        r"(?<=\R)",
        r"(?<=\b.)",
        "😀",
        "𐐀",
        "a",
        ".",
    ];
    let ascii = r.below(3) == 0;
    let characters: &[&str] = if ascii {
        &["a", "b", " ", "\r\n", "\r\n", "\r", "\n"]
    } else {
        &["a", "b", " ", "\r\n", "😀", "😀", "𐐀", "\u{301}"]
    };
    let mut pattern = String::new();
    let mut groups = 0;
    for _ in 0..1 + r.below(3) {
        let group = r.below(2) == 0;
        let (open, close) = if group { ("(", ")") } else { ("", "") };
        pattern += &format!("{open}{}{}{close}", r.pick(TAKEN), r.pick(COUNTS));
        groups += usize::from(group);
        for _ in 0..r.below(3) {
            pattern += match r.pick(RESTS) {
                rest if rest.contains("1") && groups == 0 => "(?=(.))",
                rest => rest,
            };
        }
    }
    let mut text: Vec<u16> = (0..1 + r.below(6)).flat_map(|_| r.pick(characters).encode_utf16()).collect();
    if ascii && r.below(3) == 0 {
        text = text.repeat(1 + r.below(120));
    }
    let halves: Vec<usize> = (0..text.len()).filter(|&at| text[at] & 0xfc00 == 0xdc00).collect();
    let start = if halves.is_empty() || r.below(3) == 0 {
        r.below(text.len() + 1)
    } else {
        halves[r.below(halves.len())]
    };
    let end = if r.below(2) == 0 { text.len() } else { start + r.below(text.len() - start + 1) };
    (pattern, text, (start, end))
}

// A set with a } in the name of a class, after which the name is read as more of a set.
pub fn set_around_name(r: &mut Random) -> String {
    const NAMES: &[&str] = &["alpha", "L", "Lu", "Ll", "IsL", "IsLu", "sc=Greek", "Any", "InThai", "word"];
    const RESTS: &[&str] = &[
        "}",
        "a",
        "B",
        "s",
        "ß",
        "K",
        "1",
        " ",
        "-",
        "&",
        "^",
        "$",
        "a-c",
        "A-Z",
        "ſ-Å",
        "[a-k]",
        "[^a]",
        "-[a-k]",
        "&[A-Z]",
        "[a[B]-[s]]",
        "{",
        "{a}",
        "{ss}",
        "{st}",
        "{aB}",
        "{}",
        r"\p{Lu",
        r"\p{Ll}",
        r"\P{L}",
        "-\\p{Lu}",
        "]",
        "[",
    ];
    let mut name = format!("{}}}", r.pick(NAMES));
    for _ in 0..r.below(4) {
        name += r.pick(RESTS);
    }
    let (before, after) = (r.pick(&["[", "[^", "[ab", "[b&&"]), r.pick(&["]", "]", "&&[a-k]]", "--b]"]));
    format!("{before}[:{}{name}:]{after}", r.pick(&["", "", "^"]))
}

// A pattern and a text for \b with the flag w: characters of all the kinds that the rules for words have, but none of the scripts that ICU has a dictionary for.
pub fn words(r: &mut Random) -> (String, String) {
    const KINDS: &[&str] = &[
        "a", "b", "é", "1", "٣", "한", "글", "한", "ᄒ", "ㅎ", "\u{11ab}", "א", "\"", "'", ".", ",", ":", "：", "·", ";", "_", " ", " ", "\u{3000}", "\r", "\n", "\u{301}", "\u{ad}", "\u{200d}", "👨",
        "😀", "🇨", "🇦", "@", "-",
    ];
    let text = (0..1 + r.below(12)).map(|_| r.pick(KINDS)).collect();
    (r.pick(&[r"\b", r"\b", r"\B", r"\b.+?\b", r"\b\w+\b", r"(?s).\B."]).into(), text)
}
