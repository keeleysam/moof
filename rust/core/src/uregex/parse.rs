/*
From a pattern to a program: a port of ICU's RegexCompile (regexcmp.cpp). The parser is the state table in states.rs, with an action for each row that has one. What ICU does and this doesn't: look for the characters that a match can start with, which only makes searching faster.

Copyright (C) 2002-2016 International Business Machines Corporation and others, Copyright (C) 2016 and later: Unicode, Inc. and others. License: LICENSE-UNICODE.
*/

use super::error::{Error, ErrorKind};
use super::old_set;
use super::program::{max_match_length, min_match_length, Class, Code, Op, Start};
use super::property::{close_over_case_for, fold_for, fold_one, is_binary, is_newer, property, property_for, unicode_set_property_for};
use super::states::{rows, Action, Class as CharClass, Row, State};
use super::{Flags, Set};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub(crate) struct Program {
    // the version of ICU to be like
    pub(crate) icu: u32,
    /// whether the characters from U+F7F0 to U+F8FF have Apple's properties
    pub(crate) apple: bool,
    pub(crate) code: Vec<Op>,
    // UTF-16, the text of the String and StringI instructions
    pub(crate) literals: Vec<u16>,
    pub(crate) sets: Vec<Class>,
    // where in a frame each group keeps its start, end, and start so far
    pub(crate) groups: Vec<usize>,
    pub(crate) names: BTreeMap<String, usize>,
    // places in a frame, without the two for the position in the program and in the text
    pub(crate) frame_size: usize,
    pub(crate) data_size: usize,
    // the least length of a match, i32::MAX when there can't be one
    pub(crate) min_length: i32,
    pub(crate) start: Start,
}

const STATE_STACK_SIZE: usize = 100;
const LARGEST: i32 = 0x00ff_ffff;

// The last known version that read patterns in the oldest way. ICU 40 is the next one known.
pub(crate) const OLD_SYNTAX: u32 = 36;

// The first version that negates all of what it makes of a name with a } in it, and not only the property.
const NEGATES_SETS: u32 = 64;

type Parsed<T> = Result<T, ErrorKind>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParenKind {
    Plain,
    Capturing,
    Atomic,
    LookAhead,
    NegativeLookAhead,
    LookBehind,
    NegativeLookBehind,
}

struct Paren {
    flags: Flags,
    kind: ParenKind,
    // instructions whose value becomes the end of the block
    places: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SetOp {
    Start,
    End,
    Negation,
    CaseClose,
    Difference2,
    Intersection2,
    Union,
    Difference1,
    Intersection1,
}

impl SetOp {
    fn precedence(self) -> u8 {
        match self {
            SetOp::Start => 0,
            SetOp::End => 1,
            SetOp::Negation | SetOp::CaseClose => 2,
            SetOp::Difference2 | SetOp::Intersection2 => 3,
            SetOp::Union | SetOp::Difference1 | SetOp::Intersection1 => 4,
        }
    }
}

// The character scanner. None is the end of the pattern.
#[derive(Clone)]
struct Scanner<'a> {
    pattern: &'a [u32],
    next: usize,
    // the current character, and whether an escape or \Q took its meaning away
    char: Option<u32>,
    quoted: bool,
    quote_mode: bool,
    in_backslash_quote: bool,
    comments_to_end_of_line: bool,
}

fn is_line_end(c: u32) -> bool {
    matches!(c, 0x0a | 0x0d | 0x85 | 0x2028)
}

pub(crate) fn is_pattern_white_space(c: u32) -> bool {
    matches!(c, 0x09..=0x0d | 0x20 | 0x85 | 0x200e | 0x200f | 0x2028 | 0x2029)
}

fn is_char(c: Option<u32>, wanted: char) -> bool {
    c == Some(wanted as u32)
}

// ICU's u_unescapeAt, for a backslash just before pattern[at]. Gives the character and the place after it.
pub(crate) fn unescape(pattern: &[u32], at: usize) -> Option<(u32, usize)> {
    let c = char::from_u32(*pattern.get(at)?)?;
    let mut at = at + 1;
    let (least, mut most, braces) = match c {
        'u' => (4, 4, false),
        'U' => (8, 8, false),
        'x' if is_char(pattern.get(at).copied(), '{') => (1, 8, true),
        'x' => (1, 2, false),
        'a' => return Some((0x07, at)),
        'e' => return Some((0x1b, at)),
        'f' => return Some((0x0c, at)),
        'n' => return Some((0x0a, at)),
        'r' => return Some((0x0d, at)),
        't' => return Some((0x09, at)),
        'c' => {
            return Some(match pattern.get(at) {
                Some(control) => (control & 0x1f, at + 1),
                None => ('c' as u32, at),
            })
        }
        _ => return Some((c as u32, at)),
    };
    if braces {
        at += 1;
    }
    let mut result: u32 = 0;
    let mut digits = 0;
    while most > 0 {
        let Some(digit) = pattern.get(at).and_then(|&c| char::from_u32(c)).and_then(|c| c.to_digit(16)) else {
            break;
        };
        result = result << 4 | digit;
        digits += 1;
        most -= 1;
        at += 1;
    }
    if digits < least || result > 0x10ffff {
        return None;
    }
    if braces {
        // ICU looks at the character it stopped at, which with eight digits is the last digit
        if digits == 8 || !is_char(pattern.get(at).copied(), '}') {
            return None;
        }
        at += 1;
    }
    // a lead surrogate joins an escaped trail surrogate after it
    if (0xd800..0xdc00).contains(&result) && is_char(pattern.get(at).copied(), '\\') {
        let limit = pattern.len().min(at + 12);
        if let Some((trail @ 0xdc00..=0xdfff, after)) = unescape(&pattern[..limit], at + 1) {
            return Some((0x10000 + ((result - 0xd800) << 10) + (trail - 0xdc00), after));
        }
    }
    Some((result, at))
}

impl Scanner<'_> {
    fn raw(&mut self) -> Option<u32> {
        let c = self.pattern.get(self.next).copied();
        if c.is_some() {
            self.next += 1;
        }
        c
    }

    fn peek(&self) -> Option<u32> {
        self.pattern.get(self.next).copied()
    }

    fn advance(&mut self, flags: Flags) -> Parsed<()> {
        let comments = self.comments_to_end_of_line;
        // only the character right after (? is read with comments off
        self.comments_to_end_of_line = true;
        loop {
            self.char = self.raw();
            self.quoted = false;
            if self.quote_mode {
                self.quoted = true;
                let ends = is_char(self.char, '\\') && is_char(self.peek(), 'E') && !flags.contains(Flags::LITERAL);
                if ends || self.char.is_none() {
                    self.quote_mode = false;
                    self.raw();
                    continue;
                }
                return Ok(());
            }
            if self.in_backslash_quote {
                // the state table wants to see what the backslash was before
                self.in_backslash_quote = false;
                return Ok(());
            }
            if flags.contains(Flags::COMMENTS) {
                while let Some(c) = self.char {
                    if c == '#' as u32 && comments {
                        while let Some(c) = self.raw_into_current() {
                            if is_line_end(c) {
                                break;
                            }
                        }
                    }
                    if !self.char.is_some_and(is_pattern_white_space) {
                        break;
                    }
                    self.char = self.raw();
                }
            }
            if !is_char(self.char, '\\') {
                return Ok(());
            }
            match self.peek().and_then(char::from_u32) {
                Some('a' | 'c' | 'e' | 'f' | 'n' | 'r' | 't' | 'u' | 'U' | 'x') => {
                    let (c, after) = unescape(self.pattern, self.next).ok_or(ErrorKind::BadEscapeSequence)?;
                    self.char = Some(c);
                    self.quoted = true;
                    self.next = after;
                    return Ok(());
                }
                // \0 and one to three octal digits, two if three would be over 0377, as in Java
                Some('0') => {
                    self.raw();
                    let mut value = 0;
                    for index in 0..3 {
                        match self.peek() {
                            Some(digit @ 0x30..=0x37) => {
                                if value << 3 | digit & 7 <= 255 {
                                    value = value << 3 | digit & 7;
                                    self.raw();
                                }
                            }
                            _ if index == 0 => return Err(ErrorKind::BadEscapeSequence),
                            _ => break,
                        }
                    }
                    self.char = Some(value);
                    self.quoted = true;
                    return Ok(());
                }
                Some('Q') => {
                    self.quote_mode = true;
                    self.raw();
                }
                _ => {
                    self.in_backslash_quote = true;
                    return Ok(());
                }
            }
        }
    }

    fn raw_into_current(&mut self) -> Option<u32> {
        self.char = self.raw();
        self.char
    }

    fn is_in(&self, class: CharClass) -> bool {
        let plain = if self.quoted { None } else { self.char };
        match class {
            CharClass::Any => true,
            CharClass::Quoted => self.quoted,
            CharClass::Eof => self.char.is_none(),
            CharClass::Char(c) => plain == Some(c as u32),
            CharClass::Rule => plain.is_some_and(|c| !char::from_u32(c).is_some_and(|c| "*?+[(){}^$|\\.".contains(c))),
            CharClass::Digit => plain.is_some_and(|c| (0x30..=0x39).contains(&c)),
            CharClass::Letter => plain.is_some_and(|c| (0x41..=0x5a).contains(&c) || (0x61..=0x7a).contains(&c)),
        }
    }
}

struct Compiler<'a> {
    scan: Scanner<'a>,
    flags: Flags,
    new_flags: Flags,
    setting_flags: bool,
    program: Program,
    parens: Vec<Paren>,
    // the block that just closed: where it began and where it ended, for a quantifier after it
    open_paren: Option<usize>,
    close_paren: Option<usize>,
    literal: Vec<u16>,
    interval_low: i32,
    interval_upper: i32,
    name: Option<String>,
    set_ops: Vec<SetOp>,
    set_values: Vec<Set>,
    last_set_literal: Option<u32>,
    // sets already in the program, by a hash of their ranges, so that a repeated one is kept once
    seen_sets: BTreeMap<u64, Vec<usize>>,
    // the sets of \w, \s and \d, once they have been asked for
    named_sets: BTreeMap<&'static str, Set>,
}

#[inline(never)]
// The pattern is code points, among which half of a surrogate pair is one.
pub(crate) fn compile(pattern: &[u32], flags: Flags, icu: u32) -> Result<Program, Error> {
    let mut compiler = Compiler {
        scan: Scanner {
            pattern,
            next: 0,
            char: None,
            quoted: false,
            quote_mode: flags.contains(Flags::LITERAL),
            in_backslash_quote: false,
            comments_to_end_of_line: true,
        },
        flags,
        new_flags: flags,
        setting_flags: true,
        program: Program {
            icu,
            apple: flags.contains(Flags::APPLE_CHARACTERS),
            code: Vec::new(),
            literals: Vec::new(),
            sets: Vec::new(),
            groups: Vec::new(),
            names: BTreeMap::new(),
            frame_size: 0,
            data_size: 0,
            min_length: 0,
            start: Start::Anywhere,
        },
        parens: Vec::new(),
        open_paren: None,
        close_paren: None,
        literal: Vec::new(),
        interval_low: 0,
        interval_upper: -1,
        name: None,
        set_ops: Vec::new(),
        set_values: Vec::new(),
        last_set_literal: None,
        seen_sets: BTreeMap::new(),
        named_sets: BTreeMap::new(),
    };
    match compiler.parse().and_then(|()| compiler.finish()) {
        Ok(()) => Ok(compiler.program),
        Err(kind) => Err(Error { kind, position: compiler.scan.next }),
    }
}

fn horizontal_space() -> Set {
    let mut set = property("Zs").unwrap_or_default();
    set.add(0x09);
    set
}

/// A class such as `\w`, by the name of its property, with the few characters that Unicode took out of it or put in later.
pub(crate) fn class_for(icu: u32, apple: bool, name: &str) -> Set {
    let mut set = property_for(icu, apple, name, false).unwrap_or_default();
    match name {
        // the Mongolian vowel separator was a space before Unicode 6.3
        "White_Space" if icu < 52 => set.add(0x180e),
        // the joiners are part of a word since ICU 49
        "word" if icu < 49 => set.subtract(&[(0x200c, 0x200d)].into_iter().collect()),
        _ => {}
    }
    set
}

fn vertical_space() -> Set {
    [(0x0a, 0x0d), (0x85, 0x85), (0x2028, 0x2029)].into_iter().collect()
}

fn negated(mut set: Set) -> Set {
    set.complement();
    set
}

fn push_utf16(text: &mut Vec<u16>, c: u32) {
    match char::from_u32(c) {
        Some(c) => text.extend_from_slice(c.encode_utf16(&mut [0; 2])),
        // a surrogate by itself
        None => text.push(c as u16),
    }
}

// Where the last character of the text starts, and the character.
fn last_char(text: &[u16]) -> (usize, u32) {
    let last = text.len() - 1;
    if last > 0 {
        if let Some(Ok(c)) = char::decode_utf16([text[last - 1], text[last]]).next() {
            if c > '\u{ffff}' {
                return (last - 1, c as u32);
            }
        }
    }
    (last, u32::from(text[last]))
}

fn fold_utf16(text: &[u16], icu: u32) -> Vec<u16> {
    let mut folded = Vec::with_capacity(text.len());
    for c in char::decode_utf16(text.iter().copied()) {
        match c {
            Ok(c) => fold_for(icu, c).for_each(|c| push_utf16(&mut folded, c as u32)),
            Err(e) => folded.push(e.unpaired_surrogate()),
        }
    }
    folded
}

impl Compiler<'_> {
    fn parse(&mut self) -> Parsed<()> {
        let mut state = State::Start;
        let mut stack: Vec<State> = Vec::new();
        self.scan.advance(self.flags)?;
        loop {
            let Some(row) = rows(state).iter().find(|row| self.scan.is_in(row.class) && self.has(state, row)) else {
                return Err(ErrorKind::InternalError);
            };
            if !self.act(row.action)? {
                return Ok(());
            }
            if let Some(state) = row.push {
                if stack.len() + 1 >= STATE_STACK_SIZE {
                    return Err(ErrorKind::InternalError);
                }
                stack.push(state);
            }
            if row.advance {
                self.scan.advance(self.flags)?;
            }
            state = match row.next {
                State::Pop => stack.pop().ok_or(ErrorKind::MismatchedParen)?,
                next => next,
            };
        }
    }

    // Whether the version of ICU has a row of the table. Without its own row, a character is one of the others: a letter after a backslash is that letter.
    fn has(&self, state: State, row: &Row) -> bool {
        const FROM_55: [char; 6] = ['h', 'H', 'k', 'R', 'v', 'V'];
        let icu = self.program.icu;
        match (state, row.class) {
            (State::Backslash | State::SetEscape, CharClass::Char(c)) => icu >= 55 || !FROM_55.contains(&c),
            (State::OpenParenLookbehind, CharClass::Letter) => icu >= 55,
            (State::OpenParenExtended | State::ParenFlag, CharClass::Char('d' | 'u')) => icu > OLD_SYNTAX,
            // these have a row for each kind of version
            (State::Term, CharClass::Char('[')) => matches!(row.action, Action::OldSet) == (icu <= OLD_SYNTAX),
            (State::Term, CharClass::Char('^' | '$')) => matches!(row.next, State::Term) == (icu <= OLD_SYNTAX),
            _ => true,
        }
    }

    // Takes out the Nops, and turns the numbers of groups into places in a frame.
    fn finish(&mut self) -> Parsed<()> {
        let mut moved = 0;
        let places: Vec<i32> = self
            .program
            .code
            .iter()
            .enumerate()
            .map(|(at, op)| {
                let place = at as i32 - moved;
                moved += i32::from(op.code == Code::Nop);
                place
            })
            .collect();
        self.program.code.retain(|op| op.code != Code::Nop);
        for op in &mut self.program.code {
            match op.code {
                Code::StateSave | Code::Jmp | Code::CtrLoop | Code::CtrLoopNg | Code::PlaceOperand | Code::JmpSav | Code::JmpSavX => {
                    op.value = *places.get(op.value as usize).ok_or(ErrorKind::InternalError)?;
                }
                Code::BackRef | Code::BackRefI => {
                    op.value = *self.program.groups.get(op.value as usize - 1).ok_or(ErrorKind::InvalidBackReference)? as i32;
                }
                _ => {}
            }
        }
        // after the three instructions that every program starts with
        self.program.min_length = self.min_length(3);
        Ok(())
    }

    fn size(&self) -> usize {
        self.program.code.len()
    }

    fn append(&mut self, code: Code, value: i32) -> Parsed<()> {
        self.program.code.push(Op { code, value });
        if self.size() > 0x00ff_fff0 {
            return Err(ErrorKind::PatternTooBig);
        }
        Ok(())
    }

    fn append_all<const N: usize>(&mut self, ops: [(Code, i32); N]) -> Parsed<()> {
        ops.into_iter().try_for_each(|(code, value)| self.append(code, value))
    }

    fn replace(&mut self, at: usize, code: Code, value: i32) {
        self.program.code[at] = Op { code, value };
    }

    // Makes room for an instruction and moves the places after it. Only instructions from there on, and the blocks still open, can point past it.
    fn insert(&mut self, at: usize) {
        self.program.code.insert(at, Op { code: Code::Nop, value: 0 });
        for op in &mut self.program.code[at..] {
            if matches!(
                op.code,
                Code::Jmp | Code::StateSave | Code::CtrLoop | Code::CtrLoopNg | Code::JmpSav | Code::JmpSavX | Code::PlaceOperand
            ) && op.value > at as i32
            {
                op.value += 1;
            }
        }
        let moved = |place: &mut usize| *place += usize::from(*place > at);
        self.parens.iter_mut().flat_map(|paren| &mut paren.places).for_each(moved);
        self.close_paren.iter_mut().for_each(moved);
        self.open_paren.iter_mut().for_each(moved);
    }

    // Places outside the backtracking stack, that a failed attempt doesn't put back.
    fn allocate_data(&mut self, size: usize) -> Parsed<i32> {
        let place = self.program.data_size;
        self.program.data_size += size;
        if self.program.data_size >= 0x00ff_fff0 {
            return Err(ErrorKind::InternalError);
        }
        Ok(place as i32)
    }

    // Places in each frame of the backtracking stack.
    fn allocate_frame(&mut self, size: usize) -> Parsed<i32> {
        let place = self.program.frame_size;
        self.program.frame_size += size;
        if self.program.frame_size >= 0x00ff_fff0 {
            return Err(ErrorKind::PatternTooBig);
        }
        Ok(place as i32)
    }

    // Writes the instructions for the literal text so far. With split, its last character gets its own, for a quantifier.
    fn fix_literals(&mut self, split: bool) -> Parsed<()> {
        if self.literal.is_empty() {
            return Ok(());
        }
        if split {
            let last = self.literal.split_off(last_char(&self.literal).0);
            self.fix_literals(false)?;
            self.literal = last;
        }
        let ignoring_case = self.flags.contains(Flags::CASE_INSENSITIVE);
        let mut text = core::mem::take(&mut self.literal);
        let icu = self.program.icu;
        if let (true, 46..=48, Ok(c)) = (ignoring_case, icu, char::try_from(last_char(&text).1)) {
            // one character by itself is not made several
            if last_char(&text).0 == 0 && fold_for(icu, c).nth(1).is_some() {
                return fold_one(icu, c).map_or(Ok(()), |c| self.append(Code::OneCharI, c as i32));
            }
        }
        if ignoring_case {
            text = fold_utf16(&text, self.program.icu);
        }
        let (at, last) = last_char(&text);
        if at == 0 {
            // ICU asks for the property Case_Sensitive here; the slower instruction gives the same answers for characters without case
            let has_case = last >= 0x80 || char::from_u32(last).is_some_and(|c| c.is_ascii_alphabetic());
            let code = if ignoring_case && has_case { Code::OneCharI } else { Code::OneChar };
            return self.append(code, last as i32);
        }
        let start = self.program.literals.len();
        if text.len() > LARGEST as usize || start > LARGEST as usize {
            return Err(ErrorKind::PatternTooBig);
        }
        self.append(if ignoring_case { Code::StringI } else { Code::String }, start as i32)?;
        self.append(Code::StringLen, text.len() as i32)?;
        self.program.literals.extend_from_slice(&text);
        Ok(())
    }

    // Where the block or single thing begins that a quantifier applies to. With reserve there is a Nop at that place, to be replaced.
    fn block_top(&mut self, reserve: bool) -> Parsed<usize> {
        self.fix_literals(true)?;
        if let (Some(open), Some(close)) = (self.open_paren, self.close_paren) {
            if close == self.size() {
                return Ok(open);
            }
        }
        let mut top = self.size() - 1;
        if self.program.code[top].code == Code::StringLen {
            // one character that folds to several
            top -= 1;
        }
        if reserve {
            self.program.code.insert(top, Op { code: Code::Nop, value: 0 });
        }
        Ok(top)
    }

    fn open(&mut self, kind: ParenKind, places: [usize; 2]) {
        self.parens.push(Paren {
            flags: self.flags,
            kind,
            places: places.to_vec(),
        });
    }

    fn min_length(&self, start: usize) -> i32 {
        min_match_length(&self.program.code, start, self.size() - 1)
    }

    fn close_paren(&mut self) -> Parsed<()> {
        if self.parens.is_empty() {
            return Err(ErrorKind::MismatchedParen);
        }
        self.fix_literals(false)?;
        let paren = self.parens.pop().ok_or(ErrorKind::MismatchedParen)?;
        let end = self.size() as i32;
        for &place in &paren.places {
            self.program.code[place].value = end;
        }
        let open = paren.places[0];
        self.open_paren = Some(open);
        self.flags = paren.flags;
        let value_at = |compiler: &Self, back: usize| compiler.program.code[open - back].value;
        match paren.kind {
            ParenKind::Plain => {}
            ParenKind::Capturing => {
                let group = self.program.code[open + 1].value;
                self.append(Code::EndCapture, group)?;
            }
            ParenKind::Atomic => {
                let data = self.program.code[open + 1].value;
                self.append(Code::LdSp, data)?;
            }
            ParenKind::LookAhead => {
                let data = value_at(self, 5);
                self.append(Code::LaEnd, data)?;
            }
            ParenKind::NegativeLookAhead => {
                let data = value_at(self, 1);
                self.append_all([(Code::LaEnd, data), (Code::Backtrack, 0), (Code::LaEnd, data)])?;
                let last = self.size() as i32 - 1;
                self.replace(open, Code::StateSave, last);
            }
            ParenKind::LookBehind => {
                let data = value_at(self, 4);
                self.append_all([(Code::LbEnd, data), (Code::LaEnd, data)])?;
                let (least, most) = self.look_behind_lengths(open)?;
                self.replace(open - 2, Code::Operand, least);
                self.replace(open - 1, Code::Operand, most);
            }
            ParenKind::NegativeLookBehind => {
                let data = value_at(self, 5);
                self.append(Code::LbnEnd, data)?;
                let (least, most) = self.look_behind_lengths(open)?;
                self.replace(open - 3, Code::Operand, least);
                self.replace(open - 2, Code::Operand, most);
                let end = self.size() as i32;
                self.replace(open - 1, Code::PlaceOperand, end);
            }
        }
        self.close_paren = Some(self.size());
        Ok(())
    }

    fn look_behind_lengths(&self, open: usize) -> Parsed<(i32, i32)> {
        let most = max_match_length(&self.program.code, open, self.size() - 1);
        // before 53 a counted loop had no greatest length, unless it was short enough to be written out
        let counted = self.program.icu < 53 && self.program.code[open..].iter().any(|op| matches!(op.code, Code::CtrInit | Code::CtrInitNg));
        if most > LARGEST || counted {
            return Err(ErrorKind::LookBehindLimit);
        }
        // a block that can't match at all has no least length
        let least = Some(self.min_length(open)).filter(|&l| l != i32::MAX).unwrap_or(0);
        Ok((least, most))
    }

    fn set_with_code(&mut self, set: Set) -> Parsed<()> {
        let ranges = set.ranges();
        match *ranges {
            [] => return self.append(Code::Backtrack, 0),
            [(first, last)] if first == last => {
                push_utf16(&mut self.literal, first);
                return Ok(());
            }
            _ => {}
        }
        let hash = ranges.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &(first, last)| {
            (hash ^ (u64::from(first) << 32 | u64::from(last))).wrapping_mul(0x0100_0000_01b3)
        });
        let alike = self.seen_sets.entry(hash).or_default();
        let sets = &self.program.sets;
        let number = match alike.iter().find(|&&number| *sets[number].set() == set) {
            Some(&number) => number,
            None => {
                let number = self.program.sets.len();
                self.program.sets.push(Class::new(set));
                alike.push(number);
                number
            }
        };
        self.append(Code::SetRef, number as i32)
    }

    fn interval(&mut self, init: Code, repeat: Code) -> Parsed<()> {
        let top = self.block_top(true)?;
        for _ in 0..3 {
            self.insert(top);
        }
        // the counter, and without a greatest count also the place of the last pass, to end a loop that takes no text
        let counter = self.allocate_frame(if self.interval_upper < 0 { 2 } else { 1 })?;
        let end = self.size() as i32;
        self.replace(top, init, counter);
        self.replace(top + 1, Code::PlaceOperand, end);
        self.replace(top + 2, Code::Operand, self.interval_low);
        self.replace(top + 3, Code::Operand, self.interval_upper);
        self.append(repeat, top as i32)?;
        if self.interval_low > LARGEST || self.interval_upper > LARGEST {
            return Err(ErrorKind::NumberTooBig);
        }
        if self.interval_low > self.interval_upper && self.interval_upper != -1 {
            return Err(ErrorKind::MaxLessThanMin);
        }
        Ok(())
    }

    // A small count of a single thing, written out instead of a loop.
    fn inline_interval(&mut self) -> Parsed<bool> {
        let (low, upper) = (self.interval_low, self.interval_upper);
        if upper > 10 || upper < low {
            return Ok(false);
        }
        let top = self.block_top(false)?;
        if upper == 0 {
            self.program.code.truncate(top);
            self.open_paren = self.open_paren.filter(|&open| open < top);
            self.close_paren = self.close_paren.filter(|&close| close < top);
            return Ok(true);
        }
        if top != self.size() - 1 && upper != 1 {
            return Ok(false);
        }
        let op = self.program.code[top];
        let end = self.size() as i32 - 1 + upper + (upper - low);
        if low == 0 {
            self.insert(top);
            self.replace(top, Code::StateSave, end);
        }
        for i in 1..upper {
            if i >= low {
                self.append(Code::StateSave, end)?;
            }
            self.append(op.code, op.value)?;
        }
        Ok(true)
    }

    // The fast loop for a set or a dot under * or +, if that is what the block is.
    fn simple_loop(&self, top: usize) -> Option<(Code, i32)> {
        if top != self.size() - 1 {
            return None;
        }
        let op = self.program.code[top];
        let unix = if self.flags.contains(Flags::UNIX_LINES) { 2 } else { 0 };
        match op.code {
            Code::SetRef => Some((Code::LoopSet, op.value)),
            Code::DotAny | Code::DotAnyUnix => Some((Code::LoopDot, unix)),
            Code::DotAnyAll => Some((Code::LoopDot, unix | 1)),
            _ => None,
        }
    }

    fn back_reference(&mut self, group: usize) -> Parsed<()> {
        self.fix_literals(false)?;
        let code = if self.flags.contains(Flags::CASE_INSENSITIVE) { Code::BackRefI } else { Code::BackRef };
        self.append(code, group as i32)
    }

    fn single(&mut self, code: Code, value: i32) -> Parsed<()> {
        self.fix_literals(false)?;
        self.append(code, value)
    }

    fn check_escaped_letter(&self) -> Parsed<()> {
        let letter = self.scan.char.and_then(char::from_u32).is_some_and(|c| c.is_ascii_alphabetic());
        if letter && self.flags.contains(Flags::ERROR_ON_UNKNOWN_ESCAPES) {
            return Err(ErrorKind::BadEscapeSequence);
        }
        Ok(())
    }

    fn has_property(&self, name: &str) -> bool {
        let icu = self.program.icu;
        // Java's names for scripts, categories and properties, and for blocks
        if icu < 64 && name.starts_with("Is") || icu <= OLD_SYNTAX && name.starts_with("In") && !name.contains('=') {
            return false;
        }
        if icu <= OLD_SYNTAX {
            // Yes and No for a binary property, where ea=N is a value like others
            let value = name.split_once('=').filter(|(property, _)| is_binary(property)).map_or("", |(_, value)| value);
            let truth = ["yes", "no", "y", "n", "true", "false", "t", "f"].iter().any(|v| value.eq_ignore_ascii_case(v));
            if truth || name == "all" || name.starts_with("java") || name.eq_ignore_ascii_case("assigned") && icu < 36 {
                return false;
            }
        }
        !is_newer(icu, name)
    }

    fn property_set(&self, name: &str, negated: bool) -> Parsed<Set> {
        if !self.has_property(name) {
            return Err(ErrorKind::IllegalArgument);
        }
        if self.program.icu > OLD_SYNTAX && name.contains('}') {
            return self.set_around_name(name, negated);
        }
        match property_for(self.program.icu, self.program.apple, name, self.flags.contains(Flags::CASE_INSENSITIVE)) {
            Some(mut set) => {
                if negated {
                    set.complement();
                }
                Ok(set)
            }
            None if name.strip_prefix("Is").is_some_and(|rest| !rest.is_empty() && !rest.contains('=')) => Err(ErrorKind::IllegalArgument),
            None => Err(ErrorKind::PropertySyntax),
        }
    }

    /*
    The set of a name with a } in it, as in [[:alpha}:]].

    ICU puts the name of any class into a set for UnicodeSet, [\p{alpha}}] here. A } ends the property early, and what comes after it is more of the set: this one is the letters and }, and [[:alpha}0-9:]] has the digits too. The names that only regular expressions have aren't known there. ICU tries again without an Is, and then leaves out spaces. Before version 64 it negated only the property and not the set, and wrote a block as one too.
    */
    fn set_around_name(&self, name: &str, negated: bool) -> Parsed<Set> {
        let (icu, apple) = (self.program.icu, self.program.apple);
        let ignore_case = self.flags.contains(Flags::CASE_INSENSITIVE);
        let property = |name: &str, negated: bool| {
            let known = self.has_property(name).then(|| unicode_set_property_for(icu, apple, name)).flatten();
            let mut set = known.ok_or(ErrorKind::IllegalArgument)?;
            if negated {
                set.complement();
            }
            Ok(set)
        };
        let old = icu < NEGATES_SETS;
        let read = |block: &str, name: &str, ignore_space: bool, ignore_case: bool| {
            let p = if old && negated { 'P' } else { 'p' };
            let pattern: Vec<u32> = format!("[\\{p}{{{block}{name}}}]").chars().map(u32::from).collect();
            let reader = old_set::Reader {
                icu,
                pattern: &pattern,
                next: 0,
                ignore_space,
                ignore_case,
            };
            reader.whole(&property)
        };
        let mut set = match read("", name, false, ignore_case) {
            Err(ErrorKind::Unsupported) => return Err(ErrorKind::Unsupported),
            Err(_) if old && name.starts_with("In") => read("Block=", &name[2..], false, ignore_case).map_err(|_| ErrorKind::PropertySyntax)?,
            Err(_) => {
                let rest = name.strip_prefix("Is").filter(|rest| !rest.contains('=')).ok_or(ErrorKind::PropertySyntax)?;
                let mut set = read("", rest, true, false)?;
                if ignore_case {
                    close_over_case_for(icu, &mut set);
                }
                set
            }
            Ok(set) => set,
        };
        if negated && !old {
            set.complement();
        }
        Ok(set)
    }

    // {name} after \p, \P or \N
    fn braced_name(&mut self) -> Parsed<String> {
        self.scan.advance(self.flags)?;
        if !is_char(self.scan.char, '{') {
            return Err(ErrorKind::PropertySyntax);
        }
        let mut name = String::new();
        loop {
            self.scan.advance(self.flags)?;
            match self.scan.char {
                None => return Err(ErrorKind::PropertySyntax),
                Some(0x7d) => return Ok(name),
                Some(c) => name.push(char::from_u32(c).unwrap_or('\u{fffd}')),
            }
        }
    }

    fn scan_property(&mut self) -> Parsed<Set> {
        let negated = is_char(self.scan.char, 'P');
        let name = self.braced_name()?;
        let set = self.property_set(&name, negated)?;
        self.scan.advance(self.flags)?;
        Ok(set)
    }

    fn scan_named_char<T>(&mut self) -> Parsed<T> {
        self.braced_name()?;
        Err(ErrorKind::Unsupported)
    }

    // [:name:] or [:^name:], or None and the scanner back where it was
    fn scan_posix_property(&mut self) -> Parsed<Option<Set>> {
        let saved = self.scan.clone();
        let mut negated = false;
        self.scan.advance(self.flags)?;
        if is_char(self.scan.char, '^') {
            negated = true;
            self.scan.advance(self.flags)?;
        }
        let mut name = String::new();
        loop {
            name.push(self.scan.char.and_then(char::from_u32).unwrap_or('\u{ffff}'));
            self.scan.advance(self.flags)?;
            if self.scan.quoted || self.scan.char.is_none() {
                break;
            }
            if is_char(self.scan.char, ':') {
                self.scan.advance(self.flags)?;
                if is_char(self.scan.char, ']') {
                    return self.property_set(&name, negated).map(Some);
                }
                break;
            }
        }
        self.scan = saved;
        Ok(None)
    }

    fn top_set(&mut self) -> Parsed<&mut Set> {
        self.set_values.last_mut().ok_or(ErrorKind::InternalError)
    }

    fn add_to_set(&mut self, set: &Set) -> Parsed<()> {
        self.top_set()?.union(set);
        Ok(())
    }

    fn add_named(&mut self, name: &'static str, negated: bool) -> Parsed<()> {
        let (icu, apple) = (self.program.icu, self.program.apple);
        let mut set = self.named_sets.entry(name).or_insert_with(|| class_for(icu, apple, name)).clone();
        if negated {
            set.complement();
        }
        self.add_to_set(&set)
    }

    // Does the operations that bind at least as tightly as the next one.
    fn evaluate_set(&mut self, next: SetOp) -> Parsed<()> {
        while let Some(&pending) = self.set_ops.last() {
            if pending.precedence() < next.precedence() {
                break;
            }
            self.set_ops.pop();
            match pending {
                SetOp::Negation => self.top_set()?.complement(),
                SetOp::CaseClose => {
                    let icu = self.program.icu;
                    close_over_case_for(icu, self.top_set()?);
                }
                _ => {
                    let right = self.set_values.pop().ok_or(ErrorKind::InternalError)?;
                    let left = self.top_set()?;
                    match pending {
                        SetOp::Difference1 | SetOp::Difference2 => left.subtract(&right),
                        SetOp::Intersection1 | SetOp::Intersection2 => left.intersect(&right),
                        _ => left.union(&right),
                    }
                }
            }
        }
        Ok(())
    }

    fn push_set_op(&mut self, op: SetOp) -> Parsed<()> {
        self.evaluate_set(op)?;
        self.set_ops.push(op);
        self.set_values.push(Set::new());
        Ok(())
    }

    fn start_set(&mut self) {
        self.set_ops.push(SetOp::Start);
        if self.flags.contains(Flags::CASE_INSENSITIVE) {
            self.set_ops.push(SetOp::CaseClose);
        }
    }

    fn interval_digit(&self, so_far: i32) -> Parsed<i32> {
        let digit = self.scan.char.map_or(0, |c| c as i32 - 0x30);
        so_far.checked_mul(10).and_then(|n| n.checked_add(digit)).ok_or(ErrorKind::NumberTooBig)
    }

    // Starts a group of any kind.
    #[inline(never)]
    fn open_group(&mut self, action: Action) -> Parsed<()> {
        match action {
            Action::OpenCaptureParen => {
                self.fix_literals(false)?;
                let place = self.allocate_frame(3)?;
                let first = self.size();
                self.append_all([(Code::Nop, 0), (Code::StartCapture, place), (Code::Nop, 0)])?;
                self.open(ParenKind::Capturing, [first, first + 2]);
                self.program.groups.push(place as usize);
                if let Some(name) = self.name.take() {
                    if self.program.names.insert(name, self.program.groups.len()).is_some() {
                        return Err(ErrorKind::InvalidCaptureGroupName);
                    }
                }
            }
            Action::OpenNonCaptureParen => {
                self.fix_literals(false)?;
                let first = self.size();
                self.append_all([(Code::Nop, 0), (Code::Nop, 0)])?;
                self.open(ParenKind::Plain, [first, first + 1]);
            }
            Action::OpenAtomicParen => {
                self.fix_literals(false)?;
                let data = self.allocate_data(1)?;
                let first = self.size();
                self.append_all([(Code::Nop, 0), (Code::StoSp, data), (Code::Nop, 0)])?;
                self.open(ParenKind::Atomic, [first, first + 2]);
            }
            Action::OpenLookAhead => {
                self.fix_literals(false)?;
                let data = self.allocate_data(4)?;
                let first = self.size();
                let at = first as i32;
                self.append_all([
                    (Code::LaStart, data),
                    (Code::StateSave, at + 3),
                    (Code::Jmp, at + 5),
                    (Code::LaEnd, data),
                    (Code::Backtrack, 0),
                    (Code::Nop, 0),
                    (Code::Nop, 0),
                ])?;
                self.open(ParenKind::LookAhead, [first + 5, first + 6]);
            }
            Action::OpenLookAheadNeg => {
                self.fix_literals(false)?;
                let data = self.allocate_data(4)?;
                let first = self.size();
                self.append_all([(Code::LaStart, data), (Code::StateSave, 0), (Code::Nop, 0)])?;
                self.open(ParenKind::NegativeLookAhead, [first + 1, first + 2]);
            }
            Action::OpenLookBehind => {
                self.fix_literals(false)?;
                let data = self.allocate_data(5)?;
                let first = self.size();
                self.append_all([(Code::LbStart, data), (Code::LbCont, data), (Code::Operand, 0), (Code::Operand, 0), (Code::Nop, 0), (Code::Nop, 0)])?;
                self.open(ParenKind::LookBehind, [first + 4, first + 5]);
            }
            Action::OpenLookBehindNeg => {
                self.fix_literals(false)?;
                let data = self.allocate_data(5)?;
                let first = self.size();
                self.append_all([
                    (Code::LbStart, data),
                    (Code::LbnCont, data),
                    (Code::Operand, 0),
                    (Code::Operand, 0),
                    (Code::Operand, 0),
                    (Code::Nop, 0),
                    (Code::Nop, 0),
                ])?;
                self.open(ParenKind::NegativeLookBehind, [first + 5, first + 6]);
            }
            _ => return Err(ErrorKind::InternalError),
        }
        Ok(())
    }

    // Repeats what comes before a quantifier other than an interval.
    #[inline(never)]
    fn repeat(&mut self, action: Action) -> Parsed<()> {
        match action {
            Action::Plus => {
                let top = self.block_top(false)?;
                if let Some((code, value)) = self.simple_loop(top) {
                    self.append(code, value)?;
                    let place = self.allocate_frame(1)?;
                    self.append(Code::LoopC, place)?;
                } else if self.min_length(top) == 0 {
                    self.insert(top);
                    let place = self.allocate_frame(1)?;
                    self.replace(top, Code::StoInpLoc, place);
                    self.append(Code::JmpSavX, top as i32 + 1)?;
                } else {
                    self.append(Code::JmpSav, top as i32)?;
                }
            }
            Action::NGPlus => {
                let top = self.block_top(false)?;
                self.append(Code::StateSave, top as i32)?;
            }
            Action::Opt => {
                let top = self.block_top(true)?;
                let end = self.size() as i32;
                self.replace(top, Code::StateSave, end);
            }
            Action::NGOpt => {
                let top = self.block_top(true)?;
                let end = self.size() as i32;
                self.replace(top, Code::Jmp, end + 1);
                self.append_all([(Code::Jmp, end + 2), (Code::StateSave, top as i32 + 1)])?;
            }
            Action::Star => {
                let top = self.block_top(false)?;
                if let Some((code, value)) = self.simple_loop(top) {
                    self.replace(top, code, value);
                    let place = self.allocate_frame(1)?;
                    self.append(Code::LoopC, place)?;
                } else {
                    let top = self.block_top(true)?;
                    let mut repeat = (Code::JmpSav, top as i32 + 1);
                    if self.min_length(top) == 0 {
                        self.insert(top);
                        let place = self.allocate_frame(1)?;
                        self.replace(top + 1, Code::StoInpLoc, place);
                        repeat = (Code::JmpSavX, top as i32 + 2);
                    }
                    let after = self.size() as i32 + 1;
                    self.replace(top, Code::StateSave, after);
                    self.append(repeat.0, repeat.1)?;
                }
            }
            Action::NGStar => {
                let top = self.block_top(true)?;
                let end = self.size() as i32;
                self.replace(top, Code::Jmp, end);
                self.append(Code::StateSave, top as i32 + 1)?;
            }
            Action::PossessivePlus => {
                let top = self.block_top(true)?;
                let data = self.allocate_data(1)?;
                self.replace(top, Code::StoSp, data);
                let after = self.size() as i32 + 2;
                self.append_all([(Code::StateSave, after), (Code::Jmp, top as i32 + 1), (Code::LdSp, data)])?;
            }
            Action::PossessiveStar | Action::PossessiveOpt => {
                let top = self.block_top(true)?;
                self.insert(top);
                let data = self.allocate_data(1)?;
                self.replace(top, Code::StoSp, data);
                let star = matches!(action, Action::PossessiveStar);
                // ICU has one more here than needed for the ?+, so that a skipped block also skips the LdSp, which would do nothing
                let after = self.size() as i32 + 1;
                self.replace(top + 1, Code::StateSave, after);
                if star {
                    self.append(Code::Jmp, top as i32 + 1)?;
                }
                self.append(Code::LdSp, data)?;
            }
            _ => return Err(ErrorKind::InternalError),
        }
        Ok(())
    }

    // Runs an action. False ends the parse.
    fn act(&mut self, action: Action) -> Parsed<bool> {
        let multiline = self.flags.contains(Flags::MULTILINE);
        let unix_lines = self.flags.contains(Flags::UNIX_LINES);
        match action {
            Action::Nop => {}
            Action::Exit => return Ok(false),
            // the saved state leads to Fail once everything else has been tried
            Action::PatStart => {
                self.append_all([(Code::StateSave, 2), (Code::Jmp, 3), (Code::Fail, 0)])?;
                self.act(Action::OpenNonCaptureParen)?;
            }
            Action::PatFinish => {
                self.close_paren()?;
                if !self.parens.is_empty() {
                    return Err(ErrorKind::MismatchedParen);
                }
                self.append(Code::End, 0)?;
                return Ok(false);
            }
            Action::OrOperator => {
                self.fix_literals(false)?;
                let next = self.size();
                let paren = self.parens.last_mut().ok_or(ErrorKind::InternalError)?;
                let place = paren.places.pop().ok_or(ErrorKind::InternalError)?;
                paren.places.extend([next, next + 1]);
                self.replace(place, Code::StateSave, next as i32 + 1);
                self.append_all([(Code::Jmp, 0), (Code::Nop, 0)])?;
            }

            Action::BeginNamedCapture | Action::BeginNamedBackRef => self.name = Some(String::new()),
            Action::ContinueNamedCapture | Action::ContinueNamedBackRef => {
                if let (Some(name), Some(c)) = (&mut self.name, self.scan.char.and_then(char::from_u32)) {
                    name.push(c);
                }
            }
            Action::BadNamedCapture => return Err(ErrorKind::InvalidCaptureGroupName),
            Action::CompleteNamedBackRef => {
                let name = self.name.take().unwrap_or_default();
                let group = *self.program.names.get(&name).ok_or(ErrorKind::InvalidCaptureGroupName)?;
                self.back_reference(group)?;
            }
            Action::BackRef => {
                // as many digits as make the number of a group that was opened before
                let groups = self.program.groups.len();
                let mut group = 0;
                let mut digit = self.scan.char;
                loop {
                    group = group * 10 + digit.map_or(0, |c| c as usize - 0x30);
                    if group >= groups {
                        break;
                    }
                    digit = self.scan.peek().filter(|c| (0x30..=0x39).contains(c));
                    if digit.is_none() {
                        break;
                    }
                    self.scan.raw();
                }
                self.back_reference(group)?;
            }

            Action::OpenCaptureParen
            | Action::OpenNonCaptureParen
            | Action::OpenAtomicParen
            | Action::OpenLookAhead
            | Action::OpenLookAheadNeg
            | Action::OpenLookBehind
            | Action::OpenLookBehindNeg => self.open_group(action)?,
            Action::CloseParen => {
                self.close_paren()?;
                if self.parens.is_empty() {
                    return Err(ErrorKind::MismatchedParen);
                }
            }
            Action::ConditionalExpr | Action::PerlInline => return Err(ErrorKind::Unimplemented),
            Action::BadOpenParenType | Action::RuleError | Action::SetOpError => return Err(ErrorKind::RuleSyntax),
            Action::MismatchedParenErr => return Err(ErrorKind::MismatchedParen),
            Action::IntervalError => return Err(ErrorKind::BadInterval),
            Action::EscapeError => return Err(ErrorKind::BadEscapeSequence),
            Action::BadModeFlag => return Err(ErrorKind::InvalidFlag),
            Action::SetNoCloseError => return Err(ErrorKind::MissingCloseBracket),

            Action::Plus | Action::NGPlus | Action::Opt | Action::NGOpt | Action::Star | Action::NGStar | Action::PossessivePlus | Action::PossessiveStar | Action::PossessiveOpt => {
                self.repeat(action)?
            }
            Action::IntervalInit => {
                self.interval_low = 0;
                self.interval_upper = -1;
            }
            Action::IntervalLowerDigit => self.interval_low = self.interval_digit(self.interval_low)?,
            Action::IntervalUpperDigit => self.interval_upper = self.interval_digit(self.interval_upper.max(0))?,
            Action::IntervalSame => self.interval_upper = self.interval_low,
            Action::Interval => {
                if !self.inline_interval()? {
                    self.interval(Code::CtrInit, Code::CtrLoop)?;
                }
            }
            Action::PossessiveInterval => {
                let top = self.block_top(false)?;
                self.interval(Code::CtrInit, Code::CtrLoop)?;
                self.insert(top);
                let data = self.allocate_data(1)?;
                self.replace(top, Code::StoSp, data);
                let last = self.size() - 1;
                self.replace(last, Code::CtrLoop, top as i32 + 1);
                self.append(Code::LdSp, data)?;
            }
            Action::NGInterval => self.interval(Code::CtrInitNg, Code::CtrLoopNg)?,

            Action::LiteralChar | Action::EscapedLiteralChar => {
                if matches!(action, Action::EscapedLiteralChar) {
                    self.check_escaped_letter()?;
                }
                if let Some(c) = self.scan.char {
                    push_utf16(&mut self.literal, c);
                }
            }
            Action::EnterQuoteMode => self.scan.quote_mode = true,
            Action::DotAny => {
                let code = if self.flags.contains(Flags::DOTALL) {
                    Code::DotAnyAll
                } else if unix_lines {
                    Code::DotAnyUnix
                } else {
                    Code::DotAny
                };
                self.single(code, 0)?;
            }
            Action::Caret => {
                let code = match (multiline, unix_lines) {
                    (false, _) => Code::Caret,
                    (true, false) => Code::CaretM,
                    (true, true) => Code::CaretMUnix,
                };
                self.single(code, 0)?;
            }
            Action::Dollar => {
                let code = match (multiline, unix_lines) {
                    (false, false) => Code::Dollar,
                    (true, false) => Code::DollarM,
                    (false, true) => Code::DollarD,
                    (true, true) => Code::DollarMd,
                };
                self.single(code, 0)?;
            }
            Action::StartOfInput => self.single(Code::Caret, 0)?,
            Action::EndOfInputOrLine => self.single(Code::Dollar, 0)?,
            Action::EndOfInput => self.single(Code::InputEnd, 0)?,
            Action::WordBoundary | Action::NotWordBoundary => {
                let code = if self.flags.contains(Flags::UWORD) { Code::UnicodeWordBoundary } else { Code::WordBoundary };
                self.single(code, i32::from(matches!(action, Action::NotWordBoundary)))?;
            }
            Action::DigitClass => self.single(Code::Digit, 0)?,
            Action::NotDigitClass => self.single(Code::Digit, 1)?,
            Action::EndOfPreviousMatch => self.single(Code::PreviousMatchEnd, 0)?,
            Action::HorizontalSpace => self.single(Code::HorizontalSpace, 0)?,
            Action::NotHorizontalSpace => self.single(Code::HorizontalSpace, 1)?,
            Action::LineBreakSequence => self.single(Code::LineBreak, 0)?,
            Action::SpaceClass => self.single(Code::Space, 0)?,
            Action::NotSpaceClass => self.single(Code::Space, 1)?,
            Action::VerticalSpace => self.single(Code::VerticalSpace, 0)?,
            Action::NotVerticalSpace => self.single(Code::VerticalSpace, 1)?,
            Action::WordClass => self.single(Code::Word, 0)?,
            Action::NotWordClass => self.single(Code::Word, 1)?,
            Action::GraphemeCluster => self.single(Code::GraphemeCluster, 0)?,
            Action::Property => {
                self.fix_literals(false)?;
                let set = self.scan_property()?;
                self.set_with_code(set)?;
            }
            Action::NamedChar | Action::SetNamedChar | Action::SetNamedRange => return self.scan_named_char(),

            Action::BeginMatchMode => {
                self.new_flags = self.flags;
                self.setting_flags = true;
            }
            Action::MatchMode => {
                let flag = match self.scan.char.and_then(char::from_u32) {
                    Some('i') => Flags::CASE_INSENSITIVE,
                    Some('d') => Flags::UNIX_LINES,
                    Some('m') => Flags::MULTILINE,
                    Some('s') => Flags::DOTALL,
                    Some('w') => Flags::UWORD,
                    Some('x') => Flags::COMMENTS,
                    Some('-') => {
                        self.setting_flags = false;
                        Flags::NONE
                    }
                    // u: case is Unicode's in any event
                    _ => Flags::NONE,
                };
                self.new_flags = if self.setting_flags { self.new_flags | flag } else { self.new_flags.without(flag) };
            }
            Action::SetMatchMode => {
                self.fix_literals(false)?;
                self.flags = self.new_flags;
            }
            Action::MatchModeParen => {
                self.act(Action::OpenNonCaptureParen)?;
                self.flags = self.new_flags;
            }
            Action::SuppressComments => self.scan.comments_to_end_of_line = false,

            Action::OldSet => {
                self.fix_literals(false)?;
                let mut reader = old_set::Reader {
                    icu: self.program.icu,
                    pattern: self.scan.pattern,
                    next: self.scan.next - 1,
                    ignore_space: self.flags.contains(Flags::COMMENTS),
                    ignore_case: self.flags.contains(Flags::CASE_INSENSITIVE),
                };
                let set = reader.set(&|name, negated| self.property_set(name, negated), 0)?;
                self.scan.next = reader.next;
                if set.is_empty() {
                    return Err(ErrorKind::EmptySet);
                }
                self.set_with_code(set)?;
            }
            Action::SetBegin => {
                self.fix_literals(false)?;
                self.set_values.push(Set::new());
                self.start_set();
            }
            Action::SetBeginUnion => {
                self.push_set_op(SetOp::Union)?;
                self.start_set();
            }
            Action::SetBeginDifference1 => {
                self.push_set_op(SetOp::Difference1)?;
                self.start_set();
            }
            Action::SetBeginIntersection1 => {
                self.push_set_op(SetOp::Intersection1)?;
                self.start_set();
            }
            Action::SetDifference2 => self.push_set_op(SetOp::Difference2)?,
            Action::SetIntersection2 => self.push_set_op(SetOp::Intersection2)?,
            Action::SetEnd => {
                self.evaluate_set(SetOp::End)?;
                self.set_ops.pop();
            }
            Action::SetFinish => {
                let set = self.set_values.pop().ok_or(ErrorKind::InternalError)?;
                self.set_with_code(set)?;
            }
            // the closing of case comes before the negation, so it has to stay on top
            Action::SetNegate => {
                let closes = self.set_ops.pop_if(|op| *op == SetOp::CaseClose);
                self.set_ops.push(SetOp::Negation);
                self.set_ops.extend(closes);
            }
            Action::SetLiteral | Action::SetLiteralEscaped => {
                if matches!(action, Action::SetLiteralEscaped) {
                    self.check_escaped_letter()?;
                }
                self.evaluate_set(SetOp::Union)?;
                let c = self.scan.char;
                if let Some(c) = c {
                    self.top_set()?.add(c);
                }
                self.last_set_literal = c;
            }
            Action::SetRange => match (self.last_set_literal, self.scan.char) {
                (Some(first), Some(last)) if first <= last => self.top_set()?.add_range(first, last),
                _ => return Err(ErrorKind::InvalidRange),
            },
            Action::SetAddAmp => self.top_set()?.add('&' as u32),
            Action::SetAddDash => self.top_set()?.add('-' as u32),
            Action::SetPosixProp => {
                if let Some(set) = self.scan_posix_property()? {
                    self.add_to_set(&set)?;
                }
            }
            Action::SetProp => {
                let set = self.scan_property()?;
                self.add_to_set(&set)?;
            }
            Action::SetSpace => self.add_named("White_Space", false)?,
            Action::SetNotSpace => self.add_named("White_Space", true)?,
            Action::SetWord => self.add_named("word", false)?,
            Action::SetNotWord => self.add_named("word", true)?,
            Action::SetDigit => self.add_named("Nd", false)?,
            Action::SetNotDigit => self.add_named("Nd", true)?,
            Action::SetHorizontal => self.add_to_set(&horizontal_space())?,
            Action::SetNotHorizontal => self.add_to_set(&negated(horizontal_space()))?,
            Action::SetVertical => self.add_to_set(&vertical_space())?,
            Action::SetNotVertical => self.add_to_set(&negated(vertical_space()))?,
        }
        Ok(true)
    }
}
