/*
What a pattern is compiled to: ICU's instructions (regeximp.h), and the passes over them that work out how long a match can be.

Copyright (C) 2002-2016 International Business Machines Corporation and others, Copyright (C) 2016 and later: Unicode, Inc. and others. License: LICENSE-UNICODE.
*/

use super::Set;
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code {
    // a bare number that belongs to the instruction before it
    Operand,
    // the same, for a number that is a place in the program
    PlaceOperand,
    Backtrack,
    End,
    OneChar,
    // a place in the literal text, followed by StringLen
    String,
    StringLen,
    StateSave,
    Nop,
    StartCapture,
    EndCapture,
    // the value is 1 for the negated form, for this one and the others with a pair of letters
    Space,
    Word,
    SetRef,
    DotAny,
    DotAnyAll,
    DotAnyUnix,
    Jmp,
    Fail,
    JmpSav,
    // JmpSav that ends the loop after a pass that took no text
    JmpSavX,
    WordBoundary,
    UnicodeWordBoundary,
    PreviousMatchEnd,
    GraphemeCluster,
    InputEnd,
    Digit,
    HorizontalSpace,
    LineBreak,
    VerticalSpace,
    Caret,
    CaretM,
    CaretMUnix,
    Dollar,
    DollarD,
    DollarM,
    DollarMd,
    // three operands follow: the place of the loop's end, the least and the greatest count, -1 for none
    CtrInit,
    CtrInitNg,
    CtrLoop,
    CtrLoopNg,
    StoSp,
    LdSp,
    BackRef,
    StoInpLoc,
    LaStart,
    LaEnd,
    OneCharI,
    StringI,
    BackRefI,
    LbStart,
    // two operands follow: the least and the greatest length of what is looked for
    LbCont,
    LbEnd,
    // a third operand is the place to go on at when nothing was found
    LbnCont,
    LbnEnd,
    LoopSet,
    // bit 0: . takes line breaks, bit 1: only \n is a line break
    LoopDot,
    LoopC,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Op {
    pub(crate) code: Code,
    pub(crate) value: i32,
}

// A set with its first 256 characters as bits, which most text needs only.
#[derive(Clone, Debug)]
pub(crate) struct Class {
    low: [u32; 8],
    set: Set,
}

impl Class {
    pub(crate) fn new(set: Set) -> Class {
        let mut low = [0; 8];
        for c in (0..256).filter(|&c| set.contains(c)) {
            low[c as usize / 32] |= 1 << (c % 32);
        }
        Class { low, set }
    }

    pub(crate) fn set(&self) -> &Set {
        &self.set
    }

    pub(crate) fn contains(&self, c: u32) -> bool {
        match self.low.get(c as usize / 32) {
            Some(bits) => bits >> (c % 32) & 1 == 1,
            None => self.set.contains(c),
        }
    }
}

const NO_LIMIT: i32 = i32::MAX;

fn plus(a: i32, b: i32) -> i32 {
    a.saturating_add(b)
}

// Lengths that code further on may start at. Places outside the part looked at read as 0 and take nothing, as ICU's vectors do.
struct Forwarded {
    start: usize,
    lengths: Vec<i32>,
}

impl Forwarded {
    fn get(&self, at: usize) -> i32 {
        at.checked_sub(self.start).and_then(|i| self.lengths.get(i)).copied().unwrap_or(0)
    }

    fn set(&mut self, at: usize, length: i32) {
        if let Some(l) = at.checked_sub(self.start).and_then(|i| self.lengths.get_mut(i)) {
            *l = length;
        }
    }
}

// The end of the look-around that starts at a place. It takes no text, so all that counts are the jumps out of it.
fn skip_look_around(code: &[Op], mut at: usize, current: i32, forwarded: &mut Forwarded) -> usize {
    let mut depth = if code[at].code == Code::LaStart { 2 } else { 1 };
    while depth > 0 {
        at += 1;
        let inner = code[at];
        match inner.code {
            Code::LaStart => depth += 2,
            Code::LbStart => depth += 1,
            Code::LaEnd | Code::LbnEnd => depth -= 1,
            Code::StateSave if inner.value as usize > at && current < forwarded.get(inner.value as usize) => forwarded.set(inner.value as usize, current),
            _ => {}
        }
    }
    at
}

// The least number of UTF-16 units that code[start..=end] takes, never more than the true one. i32::MAX when it can't match.
pub(crate) fn min_match_length(code: &[Op], start: usize, end: usize) -> i32 {
    let mut current = 0;
    let mut forwarded = Forwarded {
        start,
        lengths: vec![NO_LIMIT; (end + 2).saturating_sub(start)],
    };
    let mut at = start;
    while at <= end {
        let op = code[at];
        let target = op.value as usize;
        current = current.min(forwarded.get(at));
        match op.code {
            Code::OneChar
            | Code::Space
            | Code::Word
            | Code::SetRef
            | Code::Digit
            | Code::HorizontalSpace
            | Code::LineBreak
            | Code::VerticalSpace
            | Code::OneCharI
            | Code::GraphemeCluster
            | Code::DotAny
            | Code::DotAnyAll
            | Code::DotAnyUnix => current = plus(current, 1),
            Code::Jmp => {
                if target < at {
                    current = forwarded.get(at + 1);
                } else if forwarded.get(target) > current {
                    forwarded.set(target, current);
                }
            }
            Code::Backtrack => current = forwarded.get(at + 1),
            Code::StateSave => {
                if target > at && current < forwarded.get(target) {
                    forwarded.set(target, current);
                }
            }
            Code::String => {
                at += 1;
                current = plus(current, code[at].value);
            }
            // folding can make a string longer than the text it matches, so all that is sure is one
            Code::StringI => {
                at += 1;
                current = plus(current, 1);
            }
            Code::CtrInit | Code::CtrInitNg => {
                if code[at + 2].value == 0 {
                    at = code[at + 1].value as usize;
                } else {
                    at += 3;
                }
            }
            Code::LaStart | Code::LbStart => at = skip_look_around(code, at, current, &mut forwarded),
            _ => {}
        }
        at += 1;
    }
    current.min(forwarded.get(end + 1))
}

// The greatest number of UTF-16 units that code[start..=end] takes, or i32::MAX for no limit.
pub(crate) fn max_match_length(code: &[Op], start: usize, end: usize) -> i32 {
    let mut current = 0;
    let mut forwarded = Forwarded {
        start,
        lengths: vec![0; (end + 1).saturating_sub(start)],
    };
    let mut at = start;
    while at <= end {
        let op = code[at];
        let target = op.value as usize;
        current = current.max(forwarded.get(at));
        match op.code {
            Code::BackRef | Code::BackRefI | Code::GraphemeCluster | Code::LoopSet | Code::LoopDot | Code::LoopC => current = NO_LIMIT,
            Code::Space
            | Code::Word
            | Code::SetRef
            | Code::Digit
            | Code::HorizontalSpace
            | Code::LineBreak
            | Code::VerticalSpace
            | Code::OneCharI
            | Code::DotAny
            | Code::DotAnyAll
            | Code::DotAnyUnix => current = plus(current, 2),
            Code::OneChar => current = plus(current, if op.value > 0x10000 { 2 } else { 1 }),
            Code::Jmp | Code::JmpSav | Code::JmpSavX => {
                if target < at {
                    current = NO_LIMIT;
                } else {
                    if forwarded.get(target) < current {
                        forwarded.set(target, current);
                    }
                    current = 0;
                }
            }
            Code::Backtrack => current = forwarded.get(at + 1),
            Code::StateSave => {
                if target <= at {
                    current = NO_LIMIT;
                } else if current > forwarded.get(target) {
                    forwarded.set(target, current);
                }
            }
            Code::String | Code::StringI => {
                at += 1;
                current = plus(current, code[at].value);
            }
            Code::CtrInit | Code::CtrInitNg => {
                let end_of_loop = code[at + 1].value as usize;
                let most = code[at + 3].value;
                if end_of_loop != at + 4 {
                    if most == -1 {
                        current = NO_LIMIT;
                    } else {
                        let body = max_match_length(code, at + 4, end_of_loop - 1);
                        let length = i64::from(current) + i64::from(body) * i64::from(most);
                        current = i32::try_from(length).unwrap_or(NO_LIMIT);
                    }
                }
                at = end_of_loop;
            }
            Code::LbStart => {
                at += 1;
                while at <= end && !(matches!(code[at].code, Code::LaEnd | Code::LbnEnd) && code[at].value == op.value) {
                    at += 1;
                }
            }
            _ => {}
        }
        if current == NO_LIMIT {
            break;
        }
        at += 1;
    }
    current
}

/// Where a search tries to find a match: ICU's fStartType.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Start {
    Anywhere,
    // at the start of the text alone
    Input,
    // at the start of a line, where with unix only \n ends one
    Line { unix: bool },
    /*
    At the characters that these instructions take. For a string it is the first one of it, as a OneChar, or for one without case as a StringI.

    ICU tries the place after one that it has tried too, whatever is there, if they are more than one character. That only finds something where it is wrong about the characters, which a backreference can make it, so it is false for a pattern without one.
    */
    Of { items: Vec<Op>, next_too: bool },
}

/*
How a match can begin: ICU's matchStartType. first gives the first character of a string in the literals, and count how many characters some instructions take, with 0x110000 for all of them.
*/
pub(crate) fn start_of_match(code: &[Op], min_length: i32, unix: bool, first: impl Fn(usize) -> u32, count: impl Fn(&[Op]) -> u32) -> Start {
    // after the three instructions that every program starts with
    const FIRST: usize = 3;
    let mut items: Vec<Op> = Vec::new();
    let mut strings = 0;
    // whether any character can begin a match, whether nothing that is here so far can have taken text, and whether it found ^ or a line's ^ then
    let mut any = false;
    let mut at_start = true;
    let mut input = false;
    let mut line = false;
    let mut current = 0;
    let mut forwarded = Forwarded {
        start: FIRST,
        lengths: vec![NO_LIMIT; code.len().saturating_sub(FIRST)],
    };
    let mut at = FIRST;
    while at < code.len() {
        let op = code[at];
        let target = op.value as usize;
        current = current.min(forwarded.get(at));
        let mut item = None;
        let mut takes = 0;
        let mut stays_at_start = false;
        match op.code {
            Code::Caret => {
                input |= at_start;
                stays_at_start = true;
            }
            Code::CaretM | Code::CaretMUnix => {
                line |= at_start;
                stays_at_start = true;
            }
            Code::OneChar | Code::OneCharI | Code::SetRef | Code::Space | Code::Word | Code::Digit | Code::HorizontalSpace | Code::LineBreak | Code::VerticalSpace => (item, takes) = (Some(op), 1),
            Code::LoopSet => item = Some(Op { code: Code::SetRef, ..op }),
            Code::GraphemeCluster | Code::DotAny | Code::DotAnyAll | Code::DotAnyUnix => {
                any |= current == 0;
                strings += 2 * i32::from(current == 0);
                takes = 1;
            }
            Code::LoopDot => {
                any |= current == 0;
                strings += 2 * i32::from(current == 0);
            }
            Code::String | Code::StringI => {
                let code_of_first = if op.code == Code::String { Code::OneChar } else { Code::StringI };
                item = Some(Op {
                    code: code_of_first,
                    value: first(target) as i32,
                });
                // a single string is what it looks for, before anything else
                strings -= i32::from(current == 0 && op.code == Code::String);
                at += 1;
                takes = code[at].value;
            }
            Code::Jmp => {
                if target < at {
                    current = forwarded.get(at + 1);
                } else if forwarded.get(target) > current {
                    forwarded.set(target, current);
                }
            }
            Code::Backtrack => current = forwarded.get(at + 1),
            Code::StateSave => {
                if target > at && current < forwarded.get(target) {
                    forwarded.set(target, current);
                }
            }
            Code::CtrInit | Code::CtrInitNg => {
                let end_of_loop = code[at + 1].value as usize;
                if code[at + 2].value == 0 && forwarded.get(end_of_loop) > current {
                    forwarded.set(end_of_loop, current);
                }
                at += 3;
            }
            Code::JmpSav | Code::JmpSavX | Code::CtrLoop | Code::CtrLoopNg | Code::LoopC => {}
            Code::LaStart | Code::LbStart => {
                at = skip_look_around(code, at, current, &mut forwarded);
                stays_at_start = true;
            }
            _ => stays_at_start = true,
        }
        if let Some(item) = item.filter(|_| current == 0) {
            strings += 2;
            items.push(item);
        }
        current = plus(current, takes);
        at_start &= stays_at_start;
        at += 1;
    }
    if input {
        Start::Input
    } else if line && !(strings == 1 && min_length > 0) {
        Start::Line { unix }
    } else if min_length == 0 || any {
        Start::Anywhere
    } else {
        let refers = code.iter().any(|op| matches!(op.code, Code::BackRef | Code::BackRefI));
        match if refers && strings != 1 { count(&items) } else { 1 } {
            0x11_0000 => Start::Anywhere,
            count => Start::Of { items, next_too: count != 1 },
        }
    }
}
