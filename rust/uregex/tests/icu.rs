//! ICU's own regular expression tests, `icu4c/source/test/testdata/regextst.txt` of ICU 78.1.

use std::fmt::Write;
use uregex::{Flags, Limits, Regex, Region};

// ICU's unescape, for the text to match.
fn unescape(s: &str) -> Vec<u16> {
    let cs: Vec<char> = s.chars().collect();
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        i += 1;
        if c != '\\' || i == cs.len() {
            out.extend(c.encode_utf16(&mut [0; 2]).iter());
            continue;
        }
        let c = cs[i];
        i += 1;
        let number = |i: &mut usize, radix: u32, most: usize| {
            let start = *i;
            while *i < cs.len() && *i - start < most && cs[*i].is_digit(radix) {
                *i += 1;
            }
            u32::from_str_radix(&cs[start..*i].iter().collect::<String>(), radix).unwrap()
        };
        let code = match c {
            'u' => number(&mut i, 16, 4),
            'U' => number(&mut i, 16, 8),
            'x' if cs[i] == '{' => {
                i += 1;
                let n = number(&mut i, 16, 8);
                i += 1;
                n
            }
            'x' => number(&mut i, 16, 2),
            '0'..='7' => {
                i -= 1;
                number(&mut i, 8, 3)
            }
            'a' => 7,
            'b' => 8,
            'e' => 0x1b,
            'f' => 0x0c,
            'n' => 0x0a,
            'r' => 0x0d,
            't' => 0x09,
            'v' => 0x0b,
            c => c as u32,
        };
        match char::from_u32(code) {
            Some(c) => out.extend(c.encode_utf16(&mut [0; 2]).iter()),
            None => out.push(code as u16),
        }
    }
    out
}

struct Case {
    line: usize,
    pattern: String,
    flags: String,
    text: Vec<u16>,
    // where each group is expected, from the tags in the text
    groups: Vec<Option<(usize, usize)>>,
    region: Option<(usize, usize)>,
}

fn quoted(s: &str) -> Option<(&str, &str)> {
    let quote = s.chars().next().filter(|c| "\"'/".contains(*c))?;
    s[1..].split_once(quote)
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for (index, line) in include_str!("data/regextst.txt").trim_start_matches('\u{feff}').lines().enumerate() {
        let line_start = line.trim_start();
        if line_start.is_empty() || line_start.starts_with('#') {
            continue;
        }
        let (pattern, rest) = quoted(line_start).unwrap_or_else(|| panic!("line {}: {line}", index + 1));
        let rest = rest.trim_start();
        let (flags, rest) = rest.split_at(rest.find(['"', '\'', '/']).unwrap());
        let (tagged, _) = quoted(rest).unwrap();
        let tagged = unescape(tagged);
        let mut case = Case {
            line: index + 1,
            pattern: pattern.into(),
            flags: flags.trim().into(),
            text: Vec::new(),
            groups: Vec::new(),
            region: None,
        };
        let mut i = 0;
        while i < tagged.len() {
            let tag: String = char::decode_utf16(tagged[i..].iter().copied().take(6)).map(|c| c.unwrap_or('?')).collect();
            let close = tag.starts_with("</");
            let name = tag.trim_start_matches(['<', '/']);
            let name = name.split_once('>').map(|(name, _)| name);
            match name.filter(|_| tag.starts_with('<')) {
                Some("r") => case.region = Some((case.region.map_or(case.text.len(), |(start, _)| start), case.text.len())),
                Some(name) if !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()) => {
                    let group: usize = name.parse().unwrap();
                    if case.groups.len() <= group {
                        case.groups.resize(group + 1, None);
                    }
                    if close {
                        case.groups[group].as_mut().unwrap().1 = case.text.len();
                    } else {
                        case.groups[group] = Some((case.text.len(), 0));
                    }
                }
                _ => {
                    case.text.push(tagged[i]);
                    i += 1;
                    continue;
                }
            }
            i += name.unwrap().len() + if close { 3 } else { 2 };
        }
        cases.push(case);
    }
    cases
}

// Cases that can't pass, by a part of the pattern.
const LEFT_OUT: &[(&str, &str)] = &[
    ("\\N{", "there is no table of character names"),
    ("\\p{javaSpaceChar}+", "the text has an escape that isn't one, \\u00ao"),
];

fn flags(letters: &str) -> Flags {
    letters.chars().fold(Flags::NONE, |flags, letter| {
        flags
            | match letter {
                'i' => Flags::CASE_INSENSITIVE,
                'x' => Flags::COMMENTS,
                's' => Flags::DOTALL,
                'm' => Flags::MULTILINE,
                'e' => Flags::ERROR_ON_UNKNOWN_ESCAPES,
                'D' => Flags::UNIX_LINES,
                'Q' => Flags::LITERAL,
                _ => Flags::NONE,
            }
    })
}

fn difference(case: &Case, limits: Limits) -> Option<String> {
    let regex = match (Regex::new(&case.pattern, flags(&case.flags)), case.flags.contains('E')) {
        (Err(_), true) => return None,
        (Ok(_), true) => return Some("the pattern was taken".into()),
        (Err(e), false) => return Some(e.to_string()),
        (Ok(regex), false) => regex,
    };
    let expected = case.groups.first().copied().flatten();
    if case.flags.contains('M') {
        let found = regex.is_full_match_utf16(&case.text, limits);
        return (found != Ok(expected.is_some())).then(|| format!("full match: {found:?}"));
    }
    if let Some((from, to)) = case.region {
        let region = Region::new(from..to).anchoring(!case.flags.contains('a')).transparent(case.flags.contains('b'));
        let matches = regex.matches_utf16(&case.text, region, limits).unwrap();
        let times = case.flags.chars().find_map(|c| c.to_digit(10)).unwrap_or(1);
        let found = matches.map(Result::unwrap).nth(times as usize - 1);
        let expected: Vec<_> = case.groups.iter().map(|group| group.map(|(from, to)| from..to)).collect();
        let groups: Vec<_> = found.iter().flat_map(|found| (0..found.group_count()).map(|group| found.group(group))).collect();
        return (found.is_some() == expected.is_empty() || !groups.starts_with(&expected)).then(|| format!("in a region: {groups:?} for {expected:?}"));
    }
    let times = case.flags.chars().find_map(|c| c.to_digit(10)).unwrap_or(1);
    let mut start = 0;
    let mut found = None;
    for time in 0..times {
        found = match regex.find_at_utf16(&case.text, start, limits) {
            Ok(found) => found,
            Err(e) => return Some(e.to_string()),
        };
        if let (Some(found), true) = (&found, time + 1 < times) {
            start = found.range().end + usize::from(found.range().is_empty());
        }
    }
    let found = found.filter(|found| !case.flags.contains('L') || found.range().start == 0);
    match (&found, expected) {
        (None, None) => None,
        (None, Some(_)) => Some("no match".into()),
        (Some(found), None) => Some(format!("a match at {:?}", found.range())),
        (Some(found), Some(_)) => {
            let count = if case.flags.contains('G') { 0 } else { case.groups.len().max(found.group_count()) };
            (0..count).find_map(|group| {
                let expected = case.groups.get(group).copied().flatten().map(|(from, to)| from..to);
                (found.group(group) != expected).then(|| format!("group {group}: {:?} for {expected:?}", found.group(group)))
            })
        }
    }
}

#[test]
fn icu_tests() {
    let cases = cases();
    let mut report = String::new();
    let mut run = 0;
    let mut regions = 0;
    let mut differs = [false; LEFT_OUT.len()];
    for case in &cases {
        // a full match has no region here
        if case.region.is_some() && case.flags.contains('M') {
            continue;
        }
        regions += usize::from(case.region.is_some());
        run += 1;
        for remember_after in [None, Some(0)] {
            if let Some(difference) = difference(case, Limits::default().remember_after(remember_after)) {
                if let Some(at) = LEFT_OUT.iter().position(|(part, _)| case.pattern.contains(part)) {
                    differs[at] = true;
                    continue;
                }
                writeln!(
                    report,
                    "line {}{}: {:?} {}: {difference}",
                    case.line,
                    if remember_after.is_some() { ", remembering" } else { "" },
                    case.pattern,
                    case.flags
                )
                .unwrap();
            }
        }
    }
    assert_eq!(differs, [true; LEFT_OUT.len()], "a case that is left out passes");
    assert!(run > 1_500 && regions > 10, "{run} of {} cases ran, {regions} with a region", cases.len());
    assert!(report.is_empty(), "{} of {run} differ:\n{report}", report.lines().count());
}
