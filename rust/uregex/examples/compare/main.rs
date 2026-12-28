/*
Compares uregex with ICU on random patterns: compare HELPER COUNT [SEED]. HELPER is tools/uregex-compare/icu.c, built against ICU 78. tools/uregex-compare/run.sh does both, with several of these at once.
*/

mod grammar;

use grammar::{pattern_and_text, set_around_name, with_range, words, Random};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use uregex::{ErrorKind, Flags, Limits, Regex, Region};

struct Question {
    // f for a full match, s for all matches of a search, a for one at the start
    kind: char,
    flags: u32,
    range: (usize, usize),
    transparent: bool,
    anchoring: bool,
    pattern: String,
    text: Vec<u16>,
}

fn question(r: &mut Random) -> Question {
    if r.below(6) == 0 {
        let (pattern, text, range) = with_range(r);
        return Question {
            kind: ['s', 's', 'a'][r.below(3)],
            flags: [0, 0, 2, 8, 32][r.below(5)],
            range,
            transparent: r.below(3) == 0,
            anchoring: r.below(3) > 0,
            pattern,
            text,
        };
    }
    let (mut pattern, mut text) = pattern_and_text(r);
    // ICU has a dictionary for Thai
    let mut unicode_words = r.below(8) == 0 && !pattern.contains('ก') && !text.contains('ก');
    match r.below(16) {
        0 => pattern += &set_around_name(r),
        1 => {
            (pattern, text) = words(r);
            unicode_words = true;
        }
        _ => {}
    }
    let mut text: Vec<u16> = text.encode_utf16().collect();
    if r.below(40) == 0 && !text.is_empty() {
        let at = r.below(text.len());
        text.insert(at, [0xd83d, 0xde00][r.below(2)]);
    }
    // a longer one in ASCII comes to ICU in pieces
    if r.below(8) == 0 {
        text = text.repeat(1 + r.below(12));
    }
    let flags: u32 = [1, 2, 4, 8, 16, 32].into_iter().filter(|&flag| r.below(if flag == 16 { 60 } else { 6 }) == 0).sum();
    let flags = flags | if unicode_words { 256 } else { 0 };
    let kind = ['f', 'f', 's', 's', 's', 'a'][r.below(6)];
    let mut range = (0, text.len());
    if kind != 'f' && r.below(2) == 0 {
        let start = r.below(text.len() + 1);
        range = (start, start + r.below(text.len() - start + 1));
    }
    Question {
        kind,
        flags,
        range,
        transparent: kind != 'f' && r.below(3) == 0,
        anchoring: kind == 'f' || r.below(3) > 0,
        pattern,
        text,
    }
}

fn answer(q: &Question, limits: Limits) -> String {
    let flags = [Flags::UNIX_LINES, Flags::CASE_INSENSITIVE, Flags::COMMENTS, Flags::MULTILINE, Flags::LITERAL, Flags::DOTALL];
    let flags = flags
        .into_iter()
        .enumerate()
        .filter(|(bit, _)| q.flags >> bit & 1 == 1)
        .fold(if q.flags & 256 == 0 { Flags::NONE } else { Flags::UWORD }, |flags, (_, flag)| flags | flag);
    let regex = match Regex::new(&q.pattern, flags) {
        Ok(regex) => regex,
        Err(e) => return e.kind.icu_name().into(),
    };
    if q.kind == 'f' {
        return match regex.is_full_match_utf16(&q.text, limits) {
            Ok(found) => if found { "yes" } else { "no" }.into(),
            Err(e) => e.kind.icu_name().into(),
        };
    }
    let region = Region::new(q.range.0..q.range.1).transparent(q.transparent).anchoring(q.anchoring);
    let matches = if q.kind == 's' {
        regex.matches_utf16(&q.text, region, limits)
    } else {
        regex.matches_at_start_utf16(&q.text, region, limits)
    };
    let matches: Vec<String> = matches
        .unwrap()
        .map(|found| match found {
            Ok(found) => {
                let groups: Vec<String> = (0..found.group_count())
                    .map(|group| found.group(group).map_or("-1--1".into(), |range| format!("{}-{}", range.start, range.end)))
                    .collect();
                groups.join(" ")
            }
            Err(e) => e.kind.icu_name().into(),
        })
        .collect();
    if matches.is_empty() {
        return "no".into();
    }
    matches.join(" | ")
}

fn hex(units: impl Iterator<Item = u16>) -> String {
    units.fold("x".into(), |hex, unit| hex + &format!("{unit:04x}"))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let count: usize = args[2].parse().unwrap();
    let mut r = Random(args.get(3).map_or(1, |seed| seed.parse::<u64>().unwrap()).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut helper = Command::new(&args[1]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut ask = helper.stdin.take().unwrap();
    let mut answers = BufReader::new(helper.stdout.take().unwrap()).lines();
    let (mut found, mut refused, mut stopped, mut endless, mut different) = (0, 0, 0, 0, 0);
    let mut left = count;
    while left > 0 {
        let batch: Vec<Question> = (0..left.min(100)).map(|_| question(&mut r)).collect();
        left -= batch.len();
        let lines: String = batch
            .iter()
            .map(|q| {
                let (start, end) = q.range;
                let (transparent, anchoring) = (u8::from(q.transparent), u8::from(q.anchoring));
                let (pattern, text) = (hex(q.pattern.encode_utf16()), hex(q.text.iter().copied()));
                format!("{} {} {start} {end} {transparent} {anchoring} {pattern} {text}\n", q.kind, q.flags)
            })
            .collect();
        ask.write_all(lines.as_bytes()).unwrap();
        for q in &batch {
            let mut icu = answers.next().expect("the helper ended").unwrap();
            if icu.ends_with("U_REGEX_TIME_OUT") {
                stopped += 1;
                continue;
            }
            refused += usize::from(icu.starts_with("U_"));
            if std::env::var_os("SHOW_REFUSED").is_some() && icu.starts_with("U_") {
                println!("{icu} {:?}", q.pattern);
            }
            let full = q.kind == 'f';
            if full && icu.contains('-') {
                icu = "yes".into();
            }
            found += usize::from(!icu.starts_with("U_") && icu != "no");
            /*
            ICU never ends a loop like (?:)++ but for its limit on the stack. Without remembering states, uregex does the same. When it remembers them, it finds the answer.
            */
            let overflow = ErrorKind::StackOverflow.icu_name();
            let mut endless_here = icu.ends_with(overflow);
            for (name, remember_after) in [("", None), (" (remembering)", Some(0)), (" (not remembering)", Some(u64::MAX))] {
                let ours = answer(q, Limits::default().steps(20_000_000).remember_after(remember_after));
                let gave_up = ours.ends_with(overflow) || ours.ends_with(ErrorKind::TimeOut.icu_name());
                // no table of names: every \N{...} is refused, with an error of its own
                if ours == icu || ours == ErrorKind::Unsupported.icu_name() {
                    continue;
                }
                // what it found before
                let before = icu.strip_suffix(overflow).map(|before| before.trim_end_matches(" | "));
                // a search in ICU also tries places where it could know that no match begins, and the endless loop may be there
                if (remember_after != Some(u64::MAX) || !full) && before.is_some_and(|before| full || ours.starts_with(before) || before.is_empty()) {
                    continue;
                }
                // with backreferences it can't remember them
                if gave_up && (remember_after == Some(u64::MAX) || q.pattern.contains('\\')) && (!full || icu == overflow) {
                    endless_here = true;
                    continue;
                }
                different += 1;
                if different <= 25 {
                    println!(
                        "{} flags {} in {:?}{}{} {:?} on {:?}: ICU {icu}, uregex {ours}{name}",
                        q.kind,
                        q.flags,
                        q.range,
                        if q.transparent { " transparent" } else { "" },
                        if q.anchoring { "" } else { " not anchoring" },
                        q.pattern,
                        String::from_utf16_lossy(&q.text)
                    );
                }
                break;
            }
            endless += usize::from(endless_here);
        }
    }
    println!("{count} questions: {found} matches, {refused} refused patterns, {stopped} too slow for ICU, {endless} endless loops, {different} different");
    std::process::exit(i32::from(different > 0));
}
