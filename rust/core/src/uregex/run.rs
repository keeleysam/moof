/*
The matcher: a port of ICU's RegexMatcher::MatchAt and find (rematch.cpp). It backtracks, with its states on a stack of its own, so that neither a long text nor a nested pattern uses the thread's stack.

ICU has two matchers, MatchChunkAt for a text that is in one piece and MatchAt for any other. A full match is as MatchChunkAt does it. A search begins as MatchAt does, and can go on as MatchChunkAt does. See Matcher::pieces for what is different and why it changes.

Different from ICU: a match that takes long begins to remember the states it has been in, and leaves one it knows. A state that was tried before can't lead to a match, or the match would be over. See Memory.

Copyright (C) 2002-2016 International Business Machines Corporation and others, Copyright (C) 2016 and later: Unicode, Inc. and others. License: LICENSE-UNICODE.
*/

use super::error::ErrorKind;
use super::parse::{class_for, Program, OLD_SYNTAX};
use super::program::{start_of_match, Class, Code, Op, Start};
use super::property::{close_over_case_for, fold_for, fold_one};
use super::segment;
use super::{Limits, Region, Set};
use alloc::vec;
use alloc::vec::Vec;
use core::ops::{Deref, DerefMut};

// The sets that instructions of their own use, made when the pattern has such an instruction.
pub(crate) struct Classes {
    word: Class,
    space: Class,
    digit: Class,
    horizontal: Class,
    // characters that \b looks through: those that extend the one before, and format characters
    combining: Class,
}

impl Classes {
    // Whether a character is in the class of an instruction that has one of its own.
    fn has(&self, code: Code, c: u32) -> bool {
        match code {
            Code::Space => self.space.contains(c),
            Code::Word => self.word.contains(c),
            Code::Digit => self.digit.contains(c),
            Code::HorizontalSpace => self.horizontal.contains(c),
            _ => is_line_terminator(c),
        }
    }

    // How a match can begin.
    pub(crate) fn start(&self, program: &Program, unix: bool) -> Start {
        let first = |at: usize| next_char(&program.literals, at, program.literals.len()).0;
        let count = |items: &[Op]| {
            let mut all = Set::new();
            for op in items {
                let mut set = Set::new();
                match op.code {
                    Code::SetRef => set.union(program.sets[op.value as usize].set()),
                    Code::Space => set.union(self.space.set()),
                    Code::Word => set.union(self.word.set()),
                    Code::Digit => set.union(self.digit.set()),
                    Code::HorizontalSpace => set.union(self.horizontal.set()),
                    Code::LineBreak | Code::VerticalSpace => (0..0x3000).filter(|&c| is_line_terminator(c)).for_each(|c| set.add(c)),
                    _ => set.add(op.value as u32),
                }
                match op.code {
                    Code::OneCharI | Code::StringI => close_over_case_for(program.icu, &mut set),
                    Code::Space | Code::Word | Code::Digit | Code::HorizontalSpace | Code::VerticalSpace if op.value != 0 => set.complement(),
                    _ => {}
                }
                all.union(&set);
            }
            all.ranges().iter().map(|(first, last)| last - first + 1).sum()
        };
        start_of_match(&program.code, program.min_length, unix, first, count)
    }

    pub(crate) fn new(program: &Program) -> Classes {
        let has = |codes: &[Code]| program.code.iter().any(|op| codes.contains(&op.code));
        let class = |wanted: bool, names: &[&str]| {
            let mut set = Set::new();
            if wanted {
                names.iter().for_each(|name| set.union(&class_for(program.icu, program.apple, name)));
            }
            set
        };
        let boundary = has(&[Code::WordBoundary]);
        let mut horizontal = class(has(&[Code::HorizontalSpace]), &["Zs"]);
        horizontal.add(0x09);
        Classes {
            word: Class::new(class(boundary || has(&[Code::Word]), &["word"])),
            space: Class::new(class(has(&[Code::Space]), &["White_Space"])),
            digit: Class::new(class(has(&[Code::Digit]), &["Nd"])),
            horizontal: Class::new(horizontal),
            // what \b passes over, which ICU 3.6 and older have only marks for
            combining: Class::new(class(boundary, if program.icu <= OLD_SYNTAX { &["Mn", "Me"] } else { &["Grapheme_Extend", "Cf"] })),
        }
    }
}

fn is_line_terminator(c: u32) -> bool {
    matches!(c, 0x0a..=0x0d | 0x85 | 0x2028 | 0x2029)
}

// The character that c is folded to, if it is a single one.
fn folded_one(icu: u32, c: u32) -> Option<u32> {
    char::from_u32(c).map_or(Some(c), |c| fold_one(icu, c).map(u32::from))
}

fn is_lead(unit: u16) -> bool {
    unit & 0xfc00 == 0xd800
}

fn is_trail(unit: u16) -> bool {
    unit & 0xfc00 == 0xdc00
}

// The character at a place before limit, and the place after it.
fn next_char(text: &[u16], at: usize, limit: usize) -> (u32, usize) {
    let unit = text[at];
    if is_lead(unit) && at + 1 < limit && is_trail(text[at + 1]) {
        return (0x10000 + ((u32::from(unit) - 0xd800) << 10) + (u32::from(text[at + 1]) - 0xdc00), at + 2);
    }
    (u32::from(unit), at + 1)
}

// Where the character starts that a place is in: the place itself, unless that is between the halves of a pair.
#[inline(always)]
fn start_of_char(text: &[u16], at: usize) -> usize {
    at - usize::from(at > 0 && at < text.len() && is_trail(text[at]) && is_lead(text[at - 1]))
}

// The character before a place after start, and where it starts.
fn previous_char(text: &[u16], at: usize, start: usize) -> (u32, usize) {
    if at > start + 1 && is_trail(text[at - 1]) && is_lead(text[at - 2]) {
        return (next_char(text, at - 2, at).0, at - 2);
    }
    (u32::from(text[at - 1]), at - 1)
}

// What isn't a character.
const NONE: u32 = u32::MAX;

// Case folded characters of a part of the text.
struct Folding<'a> {
    text: &'a [u16],
    at: usize,
    limit: usize,
    // where the text ends for the second half of a pair: after the limit, or at it
    end: usize,
    icu: u32,
    folded: [u32; 3],
    given: usize,
    count: usize,
}

impl<'a> Folding<'a> {
    // With whole, a character that the start or the limit divides is read whole.
    fn new(text: &'a [u16], at: usize, limit: usize, icu: u32, whole: bool) -> Folding<'a> {
        Folding {
            text,
            at: if whole { start_of_char(text, at) } else { at },
            limit,
            end: if whole { text.len() } else { limit },
            icu,
            folded: [0; 3],
            given: 0,
            count: 0,
        }
    }

    // Whether the last character that was taken from the text has only been given in part.
    fn in_expansion(&self) -> bool {
        self.given < self.count
    }
}

impl Iterator for Folding<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if !self.in_expansion() {
            if self.at >= self.limit {
                return None;
            }
            let (c, after) = next_char(self.text, self.at, self.end);
            self.at = after;
            self.given = 0;
            self.count = 0;
            match char::from_u32(c) {
                Some(c) => {
                    for c in fold_for(self.icu, c) {
                        self.folded[self.count] = u32::from(c);
                        self.count += 1;
                    }
                }
                None => {
                    self.folded[0] = c;
                    self.count = 1;
                }
            }
        }
        self.given += 1;
        Some(self.folded[self.given - 1])
    }
}

// What besides the places in the program and in the text decides how a state goes on.
#[derive(Clone, Copy)]
enum Live {
    // which time the atomic group or look-around that starts at an instruction was entered
    Entry(usize),
    // a loop's counter, which stops mattering above a least count without a greatest
    Counter { slot: usize, enough: i32 },
    // whether a loop has taken any text since its last pass began
    Progress(usize),
    // how far the text has been read, for \b at its end
    Index,
}

/*
The states a match has been in, at the instructions that save a state. Those with nothing in Live are a bit for each place in the text, the others go in a table.

A state that comes again has failed before, or it would not have come again. That isn't so in an atomic group or a look-around: the state may have led to the end of the group, which drops the group's other states, and what came after it failed. So there a state is only the same while the group hasn't been left. Its entry then also stands for everything outside the group, which can't change in the meantime.

Backreferences also depend on what the groups matched, so patterns with them have no Memory.

ICU doesn't put its index back when it takes up another state, and \b at the end of the text looks back from there. So where that matters, each state also has where the index was when it had failed.
*/
struct Memory {
    live: Vec<Vec<Live>>,
    // for each instruction, which row of bits it has
    rows: Vec<usize>,
    width: usize,
    bits: Vec<u32>,
    // open addressing: one more than where a key starts in keys
    table: Vec<u32>,
    keys: Vec<i32>,
    count: usize,
    key: Vec<i32>,
    // the instructions with which a loop gives back text
    loops: Vec<bool>,
    tracks: bool,
    // the states that haven't failed yet: the size of the stack with them, and where in keys their index goes
    open: Vec<(usize, usize)>,
}

// In numbers of four bytes, for the bits and for the keys each. A match that needs more goes on without remembering.
const MEMORY_LIMIT: usize = 1 << 23;

impl Memory {
    fn new(program: &Program, width: usize, tracks: bool) -> Option<Memory> {
        let code = &program.code;
        if code.iter().any(|op| matches!(op.code, Code::BackRef | Code::BackRefI)) {
            return None;
        }
        let mut live: Vec<Vec<Live>> = vec![Vec::new(); code.len()];
        let mut ends = vec![0; program.data_size];
        for (at, op) in code.iter().enumerate() {
            if matches!(op.code, Code::LdSp | Code::LaEnd | Code::LbnEnd) {
                ends[op.value as usize] = at;
            }
        }
        // for each instruction, where the innermost of these groups around it starts, one more than that, 0 for none
        let mut around = vec![0; code.len()];
        for (start, op) in code.iter().enumerate() {
            if matches!(op.code, Code::StoSp | Code::LaStart | Code::LbStart) {
                (start + 1..=ends[op.value as usize]).for_each(|at| around[at] = start + 1);
            }
        }
        for (live, &around) in live.iter_mut().zip(&around).filter(|(_, &around)| around > 0) {
            live.push(Live::Entry(around - 1));
        }
        for (end, op) in code.iter().enumerate() {
            let top = op.value as usize;
            let (first, counter, progress) = match op.code {
                Code::JmpSavX => (top, None, Some(Live::Progress(code[top - 1].value as usize))),
                Code::CtrLoop | Code::CtrLoopNg => {
                    let slot = code[top].value as usize;
                    let unlimited = code[top + 3].value == -1;
                    let enough = if unlimited { code[top + 2].value } else { i32::MAX };
                    (top + 4, Some(Live::Counter { slot, enough }), unlimited.then_some(Live::Progress(slot + 1)))
                }
                _ => continue,
            };
            for at in (first..=end).filter(|&at| around[at] <= first) {
                live[at].extend(counter.into_iter().chain(progress));
            }
        }
        if tracks {
            live.iter_mut().for_each(|live| live.push(Live::Index));
        }
        let mut row_count = 0;
        let rows = live
            .iter()
            .zip(code)
            .map(|(live, op)| {
                let row = row_count;
                row_count += usize::from(live.is_empty() && remembers(op.code));
                row
            })
            .collect();
        let bits = row_count.checked_mul(width)?.div_ceil(32);
        if bits > MEMORY_LIMIT {
            return None;
        }
        Some(Memory {
            live,
            rows,
            loops: code.iter().map(|op| op.code == Code::LoopC).collect(),
            width,
            bits: vec![0; bits],
            table: vec![0; 1024],
            keys: Vec::new(),
            count: 0,
            key: Vec::new(),
            tracks,
            open: Vec::new(),
        })
    }

    // Whether the state is known, with the index that it leaves. Remembers it.
    fn knows(&mut self, at: usize, position: usize, index: usize, stack: &[i32], top: usize, entries: &[i32]) -> Option<usize> {
        let live = &self.live[at];
        if live.is_empty() {
            let bit = self.rows[at] * self.width + position;
            let known = self.bits[bit / 32] >> (bit % 32) & 1 == 1;
            self.bits[bit / 32] |= 1 << (bit % 32);
            return known.then_some(index);
        }
        self.make_key(at, position, index, &stack[top + HEADER..], entries);
        if !self.tracks {
            return self.find_or_add().map(|_| index);
        }
        self.key.push(-1);
        let known = self.find_or_add().map(|start| self.keys[start + self.key.len() - 1]);
        if known.is_none() && self.keys.ends_with(&self.key) {
            self.open.push((stack.len(), self.keys.len() - 1));
        }
        known.map(|left| usize::try_from(left).unwrap_or(index))
    }

    // The states above this size of the stack have failed.
    fn failed(&mut self, size: usize, index: usize) {
        while let Some((_, place)) = self.open.pop_if(|(with, _)| *with > size) {
            self.keys[place] = index as i32;
        }
    }

    /*
    For a loop over single characters that took the text from first to end, and now gives it back one at a time: how far down that was done before from the same end, if it was. All those places failed then, so it only has to go on from there. Remembers first.
    */
    fn given_back(&mut self, at: usize, first: usize, end: usize, slots: &[i32], entries: &[i32]) -> Option<usize> {
        // whether a pass of an outer loop took text depends on the place
        if self.live[at].iter().any(|live| matches!(live, Live::Progress(_))) {
            return None;
        }
        // the loop reads what it gives back
        self.make_key(at, end, end, slots, entries);
        self.key.push(i32::MAX);
        let lowest = self.find_or_add().map(|start| start + self.key.len() - 1);
        let lowest = match lowest {
            Some(lowest) => lowest,
            // the one just added, if there was room for it
            None if self.keys.ends_with(&self.key) => self.keys.len() - 1,
            None => return None,
        };
        let before = self.keys[lowest];
        self.keys[lowest] = before.min(first as i32);
        (before != i32::MAX).then_some(before as usize)
    }

    fn make_key(&mut self, at: usize, position: usize, index: usize, slots: &[i32], entries: &[i32]) {
        self.key.clear();
        // the instruction decides the length of a key
        self.key.extend([at as i32, position as i32]);
        self.key.extend(self.live[at].iter().map(|live| match *live {
            Live::Entry(start) => entries[start],
            Live::Counter { slot, enough } => slots[slot].min(enough),
            Live::Progress(slot) => i32::from(slots[slot] == position as i32),
            Live::Index => index as i32,
        }));
    }

    fn find_or_add(&mut self) -> Option<usize> {
        // the last number of a loop's key is what is remembered for it, and so is the index
        let compared = self.key.len() - usize::from(self.tracks || self.loops[self.key[0] as usize]);
        let mut place = hash(&self.key[..compared]) as usize & (self.table.len() - 1);
        while self.table[place] != 0 {
            let start = self.table[place] as usize - 1;
            if self.keys[start..].starts_with(&self.key[..compared]) {
                return Some(start);
            }
            place = (place + 1) & (self.table.len() - 1);
        }
        if self.keys.len() + self.key.len() <= MEMORY_LIMIT {
            self.table[place] = self.keys.len() as u32 + 1;
            self.keys.extend_from_slice(&self.key);
            self.count += 1;
            if self.count * 2 > self.table.len() {
                self.grow();
            }
        }
        None
    }

    fn grow(&mut self) {
        let old = core::mem::take(&mut self.table);
        self.table = vec![0; old.len() * 2];
        for entry in old.into_iter().filter(|&entry| entry != 0) {
            let start = entry as usize - 1;
            let length = 2 + self.live[self.keys[start] as usize].len();
            let mut place = hash(&self.keys[start..start + length]) as usize & (self.table.len() - 1);
            while self.table[place] != 0 {
                place = (place + 1) & (self.table.len() - 1);
            }
            self.table[place] = entry;
        }
    }
}

fn hash(key: &[i32]) -> u64 {
    let hash = key.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &part| (hash ^ u64::from(part as u32)).wrapping_mul(0x0100_0000_01b3));
    hash ^ hash >> 32
}

fn remembers(code: Code) -> bool {
    matches!(
        code,
        Code::StateSave | Code::JmpSav | Code::JmpSavX | Code::CtrInit | Code::CtrInitNg | Code::CtrLoop | Code::CtrLoopNg | Code::LoopSet | Code::LoopDot
    )
}

// ICU counts its stack in numbers of eight bytes and allows two for each eight bytes of the limit.
const BYTES_FOR_A_NUMBER: usize = 4;

// How much text one step is, where an instruction reads more than a character: compared as it is, or folded or looked up.
const UNITS_IN_A_STEP: u64 = 16;
const FOLDED_UNITS_IN_A_STEP: u64 = 2;

// An instruction is some work also where it saves no state: 16 of them are a step. They are counted so many at a time.
const COUNTED: u32 = 256;
const STEPS_FOR_COUNTED: u64 = 16;

// The most steps in which a loop has to fill the stack, if a match can take any number of them.
const PATIENCE: u64 = 20_000_000;

// How many numbers of a state that is saved or made are one step. To copy 256 takes about as long as a step without them, but then a pattern with a lot of groups would go on for longer until it is given up on.
const NUMBERS_IN_A_STEP: u64 = 64;

// The first two numbers of a frame: the place in the program and the place in the text.
const HEADER: usize = 2;

// What a lookbehind has for the place it looks from before it has one.
const NOT_STARTED: usize = usize::MAX;

/*
The part of the text that ICU has while the text is in pieces.

Foundation gives ICU all of a text at once when it asks for the first character, but not one that a Mac keeps in 8 bits, which is ASCII. Of that it gives the units from where ICU asks on, or the ones before it when ICU goes back: 32 of them, and more each time that ICU goes on from the end of what it has. This follows CoreFoundation's __CFStringAccess.
*/
struct Window {
    start: usize,
    end: usize,
    // whether it is only a part of the text at a time
    partial: bool,
    // which of SIZES the last part had, once there was one
    size: Option<usize>,
    // how often it got another part
    #[cfg(test)]
    loads: usize,
}

const SIZES: [usize; 6] = [32, 32, 64, 128, 256, 512];

// How far from the part before a place can be for the next one to be larger.
const NEAR: usize = 16;

impl Window {
    #[inline(always)]
    fn has(&self, at: usize) -> bool {
        at.wrapping_sub(self.start) < self.end - self.start
    }

    // Goes on with the next parts, up to the one with the place last.
    fn reads_to(&mut self, last: usize, length: usize) {
        while last >= self.end && last < length {
            self.end += self.skips(last - self.end);
            self.load(self.end, length, true);
        }
    }

    // Goes back, down to the part with the place first.
    fn reads_back_to(&mut self, first: usize, length: usize) {
        while first < self.start {
            self.start -= self.skips(self.start - 1 - first);
            self.load(self.start, length, false);
        }
    }

    // How much of the text to a place this far away is in parts of the largest size that don't have it. A match can read to the end of the text from each place where it begins, so it doesn't go through all of them.
    fn skips(&self, distance: usize) -> usize {
        let last = SIZES.len() - 1;
        if self.size == Some(last) {
            distance / SIZES[last] * SIZES[last]
        } else {
            0
        }
    }

    // Gets the part that starts at a place, or the one that ends there. It isn't in the part before.
    #[cold]
    fn load(&mut self, at: usize, length: usize, forward: bool) {
        #[cfg(test)]
        {
            self.loads += 1;
        }
        if !self.partial {
            (self.start, self.end) = (0, length);
            return;
        }
        // there is no more
        if if forward { at == length && self.end == length } else { at == 0 && self.start == 0 } {
            return;
        }
        let edge = if forward { self.end } else { self.start };
        let size = self.size.filter(|_| at.abs_diff(edge) <= NEAR).map_or(0, |size| (size + 1).min(SIZES.len() - 1));
        self.size = Some(size);
        (self.start, self.end) = if forward { (at, length.min(at + SIZES[size])) } else { (at.saturating_sub(SIZES[size]), at) };
    }
}

pub(crate) struct Matcher<'a> {
    program: &'a Program,
    classes: &'a Classes,
    text: &'a [u16],
    state: State,
}

impl Deref for Matcher<'_> {
    type Target = State;

    #[inline(always)]
    fn deref(&self) -> &State {
        &self.state
    }
}

impl DerefMut for Matcher<'_> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut State {
        &mut self.state
    }
}

// What a Matcher has of its own, without the pattern and the text.
pub(crate) struct State {
    // the part of the text that is searched, the part that ^ and $ take for all of it, and the part that look-aheads and \b see
    region: (usize, usize),
    anchors: (usize, usize),
    seen: (usize, usize),
    // where \G matches when no match has been found: the start of the region, or in a look-around of what it sees
    first: usize,
    /*
    Whether this is as ICU does it for a text that isn't in one piece.

    Then a character that the end of a region divides, half of a surrogate pair, is read whole, and so is one that a place in the text divides. Otherwise the half is a character. \b at the end of what it sees looks back from the character that was read last, and not from the end. So .*\b with . for any character finds all of "ab ", since the loop doesn't read what it takes. And \R takes \r\n also where only the \r is within a region or before the place that a lookbehind looks from.

    Foundation gives ICU a text of which it has nothing until it asks. So the search for the first match is done this way. The next one is done the other way if ICU has all of the text by then, see Window.
    */
    pieces: bool,
    window: Window,
    // whether the pattern has a \b, for which index has to be right after every instruction
    tracks: bool,
    // whether every read counts, for index or for the window
    exact: bool,
    // the place in the text that ICU's UText is at
    index: usize,
    limits: Limits,
    steps: u64,
    // steps for instructions, which don't count for when to begin remembering, and how many instructions are left until they are counted
    work: u64,
    until_count: u32,
    remember_after: u64,
    // whether remembering waits for as long as the stack may become full
    waits: bool,
    data: Vec<usize>,
    memory: Option<Memory>,
    // for the instruction that starts an atomic group or a look-around, which entry into any of them its last one was
    entries: Vec<i32>,
    entry_count: i32,
    // for each loop over single characters, the text it took last and the limit it had then
    runs: Vec<(usize, usize, usize)>,
    graphemes: Option<Vec<bool>>,
    words: Option<Vec<bool>>,
    stack: Vec<i32>,
}

impl State {
    // Leaves the last state, which has failed. Whether it was the only one.
    #[inline(always)]
    fn fail(&mut self, top: usize) -> bool {
        self.stack.truncate(top);
        if self.tracks {
            if let Some(memory) = &mut self.memory {
                memory.failed(top, self.index);
            }
        }
        top == 0
    }
}

impl<'a> Matcher<'a> {
    pub(crate) fn new(program: &'a Program, classes: &'a Classes, text: &'a [u16], region: &Region, limits: Limits, full: bool) -> Result<Matcher<'a>, ErrorKind> {
        if text.len() >= i32::MAX as usize {
            return Err(ErrorKind::TextTooLong);
        }
        let all = (0, text.len());
        let part = (region.range.start, region.range.end);
        if part.0 > part.1 || part.1 > all.1 {
            return Err(ErrorKind::IllegalArgument);
        }
        /*
        A loop that never ends fills the stack in ICU, which is an error. For a full match, remembering begins only when such a loop has done the same here. Most of them save their state at least once in every eight steps, and waits_to_remember finds the others.

        ICU's search skips places where a match can't begin, and so doesn't meet some of these loops. This one tries them all, so it begins early, and the loop ends.
        */
        let late = 8 * (limits.stack / BYTES_FOR_A_NUMBER / (HEADER + program.frame_size)) as u64;
        let remember_after = limits.remember_after.unwrap_or(if full { late + 10 * text.len() as u64 } else { early(text) });
        let has = |code: Code| program.code.iter().any(|op| op.code == code);
        let tracks = !full && has(Code::WordBoundary);
        // for other patterns it makes no difference to ASCII whether it is in one piece
        let matters = tracks || !full && (has(Code::LineBreak) || matches!(program.start, Start::Of { next_too: true, .. }));
        let partial = matters && text.iter().all(|&unit| unit < 0x80);
        let state = State {
            region: part,
            anchors: if region.anchoring { part } else { all },
            seen: if region.transparent { all } else { part },
            first: part.0,
            pieces: !full && !text.is_empty(),
            window: Window {
                start: 0,
                end: 0,
                partial,
                size: None,
                #[cfg(test)]
                loads: 0,
            },
            tracks,
            exact: tracks || partial,
            index: 0,
            limits,
            steps: 0,
            work: 0,
            until_count: COUNTED,
            remember_after,
            waits: full && limits.remember_after.is_none(),
            data: Vec::new(),
            memory: None,
            entries: Vec::new(),
            entry_count: 0,
            runs: vec![(0, 0, 0); program.code.len()],
            graphemes: None,
            words: None,
            stack: Vec::new(),
        };
        Ok(Matcher { program, classes, text, state })
    }

    // The state, to go on later with the same pattern and text.
    pub(crate) fn pause(self) -> State {
        self.state
    }

    pub(crate) fn resume(program: &'a Program, classes: &'a Classes, text: &'a [u16], state: State) -> Matcher<'a> {
        Matcher { program, classes, text, state }
    }

    // While in pieces: ICU goes to a place in the text, and gets the part of it that starts there if it has another one.
    #[inline(always)]
    fn go_to(&mut self, at: usize) {
        if !self.window.has(at) {
            let length = self.text.len();
            self.window.load(at, length, true);
        }
    }

    // It reads on from there, up to and with the character at last.
    fn reads_to(&mut self, last: usize) {
        let length = self.text.len();
        self.window.reads_to(last, length);
    }

    // It reads back, down to the one at first.
    fn reads_back_to(&mut self, first: usize) {
        let length = self.text.len();
        self.window.reads_back_to(first, length);
    }

    #[cfg(test)]
    pub(crate) fn loads(&self) -> usize {
        self.window.loads
    }

    // The character at a place before a limit, and the place after it.
    #[inline(always)]
    fn read(&mut self, at: usize, limit: usize) -> (u32, usize) {
        if !self.pieces {
            return next_char(self.text, at, limit);
        }
        self.read_piece(at)
    }

    // in WebAssembly this would make run too large if it was in there for each instruction that reads a character
    #[cfg_attr(target_family = "wasm", inline(never))]
    #[cfg_attr(not(target_family = "wasm"), inline(always))]
    fn read_piece(&mut self, at: usize) -> (u32, usize) {
        let (c, after) = next_char(self.text, start_of_char(self.text, at), self.text.len());
        self.go_to(at);
        self.index = after;
        (c, after)
    }

    // The character before a place, and where it starts. At the start of the text it is NONE.
    #[inline(always)]
    fn read_back(&mut self, mut at: usize) -> (u32, usize) {
        if self.pieces {
            at = start_of_char(self.text, at);
            self.index = at;
            self.go_to(at);
        }
        if at == 0 {
            return (NONE, 0);
        }
        let (c, before) = previous_char(self.text, at, 0);
        if self.pieces {
            self.index = before;
            self.reads_back_to(before);
        }
        (c, before)
    }

    fn is_word_boundary(&mut self, at: usize) -> Result<bool, ErrorKind> {
        let class = self.classes;
        let (start, end) = self.seen;
        let mut here = false;
        // where it looks back from
        let mut from = if self.pieces { self.index } else { at };
        if at < end {
            // in pieces a character is read whole that the start of this part divides, here and before the place
            let whole = self.pieces || at > start;
            let begin = if whole { start_of_char(self.text, at) } else { at };
            let (c, _) = next_char(self.text, begin, if self.pieces { self.text.len() } else { end });
            if self.pieces {
                from = begin;
                self.index = begin;
                self.go_to(begin);
            }
            if class.combining.contains(c) {
                return Ok(false);
            }
            here = class.word.contains(c);
        }
        let mut back = from;
        while back > start {
            let (c, before) = previous_char(self.text, back, if self.pieces { 0 } else { start });
            back = before;
            if !class.combining.contains(c) {
                here = here != class.word.contains(c);
                break;
            }
        }
        if self.pieces {
            self.index = back;
            self.reads_back_to(back);
        }
        self.step((from - back) as u64 / FOLDED_UNITS_IN_A_STEP)?;
        Ok(here)
    }

    fn is_unicode_word_boundary(&mut self, at: usize) -> bool {
        let (text, icu, apple) = (self.text, self.program.icu, self.program.apple);
        at >= self.seen.1 || self.words.get_or_insert_with(|| segment::words(text, icu, apple))[at]
    }

    fn grapheme_end(&mut self, at: usize) -> usize {
        let (text, icu, apple) = (self.text, self.program.icu, self.program.apple);
        let ends = self.graphemes.get_or_insert_with(|| segment::graphemes(text, icu, apple));
        (at + 1..text.len()).find(|&end| ends[end]).unwrap_or(text.len())
    }

    fn step(&mut self, count: u64) -> Result<(), ErrorKind> {
        let before = self.steps;
        self.steps += count;
        if self.steps.saturating_add(self.work) > self.limits.steps {
            return Err(ErrorKind::TimeOut);
        }
        if before <= self.remember_after && self.steps > self.remember_after && !self.waits_to_remember() {
            self.memory = Memory::new(self.program, self.text.len() + 1, self.state.tracks);
            // 0 for the groups that were entered before
            self.entries = vec![0; self.program.code.len()];
        }
        Ok(())
    }

    /*
    Whether the stack grows so fast that it is full before a match is given up on. That is a loop that never ends, and remembering would end it where ICU reports an error. A slow pattern has little on the stack for the steps that it took. It is looked at again after an eighth more of the steps.
    */
    #[cold]
    #[inline(never)]
    fn waits_to_remember(&mut self) -> bool {
        let (most, limit) = (self.limits.stack / BYTES_FOR_A_NUMBER, self.limits.steps.min(PATIENCE));
        let waits = self.waits && self.stack.len() as u128 * limit as u128 > most as u128 * self.steps as u128;
        if waits {
            self.remember_after = self.steps + self.steps / 8;
        }
        waits
    }

    #[cold]
    #[inline(never)]
    fn counted(&mut self) -> Result<(), ErrorKind> {
        self.work += STEPS_FOR_COUNTED;
        self.step(0)
    }

    // Saves the current state, to go on at a place in the program if the rest fails.
    fn save(&mut self, at: usize) -> Result<(), ErrorKind> {
        let top = self.stack.len() - self.frame_size();
        if self.stack.len() + self.frame_size() > (self.limits.stack / BYTES_FOR_A_NUMBER).max(self.frame_size()) {
            return Err(ErrorKind::StackOverflow);
        }
        self.stack.extend_from_within(top..);
        self.stack[top] = at as i32;
        // a pattern with many loops or groups has a large state to copy
        self.step(1 + self.frame_size() as u64 / NUMBERS_IN_A_STEP)
    }

    fn enter(&mut self, at: usize) {
        if self.memory.is_some() {
            self.entry_count = self.entry_count.wrapping_add(1);
            self.entries[at] = self.entry_count;
            if self.entry_count < 0 {
                self.memory = None;
            }
        }
    }

    fn frame_size(&self) -> usize {
        HEADER + self.program.frame_size
    }

    // Cuts the stack to a size it had before, and keeps the current state.
    fn cut(&mut self, size: usize) {
        if self.stack.len() > size {
            let frame = self.frame_size();
            let top = self.stack.len() - frame;
            self.stack.copy_within(top.., size - frame);
            self.stack.truncate(size);
        }
    }

    // Whether an instruction that takes no text matches at a place: the start or the end of the text or of a line, or a boundary.
    #[inline(never)]
    fn is_at(&mut self, op: Op, position: usize, previous_end: usize) -> Result<bool, ErrorKind> {
        let text = self.text;
        let negated = op.value != 0;
        let (start, end) = self.anchors;
        // whether a \n at the position belongs to a \r before it
        let after_return = |matcher: &mut Matcher| position > start && matcher.read_back(position).0 == 0x0d;
        Ok(match op.code {
            Code::InputEnd => position >= end,
            Code::Dollar | Code::DollarD | Code::DollarM | Code::DollarMd if position >= end => true,
            Code::Dollar => {
                let (c, after) = self.read(position, end);
                if after >= end {
                    is_line_terminator(c) && !(c == 0x0a && after_return(self))
                } else {
                    let (next, after) = self.read(after, end);
                    c == 0x0d && next == 0x0a && after >= end
                }
            }
            Code::DollarD => self.read(position, end) == (0x0a, end),
            Code::DollarM | Code::DollarMd => {
                let (c, _) = self.read(position, end);
                self.index = start_of_char(text, position);
                if op.code == Code::DollarMd {
                    c == 0x0a
                } else {
                    is_line_terminator(c) && !(c == 0x0a && after_return(self))
                }
            }
            Code::Caret => position == start,
            Code::CaretM => position == start || is_line_terminator(self.read_back(position).0) && position < end,
            Code::CaretMUnix => position <= start || self.read_back(position).0 == 0x0a,
            Code::WordBoundary => self.is_word_boundary(position)? != negated,
            Code::UnicodeWordBoundary => self.is_unicode_word_boundary(position) != negated,
            Code::PreviousMatchEnd => position == previous_end,
            _ => unreachable!(),
        })
    }

    // The end of some whole characters, where the text has them. The last one only has to begin before the limit.
    fn same(&mut self, wanted: &[u16], position: usize, limit: usize) -> Option<usize> {
        let text = self.text;
        if !self.pieces {
            let end = position + wanted.len();
            let split = wanted.last().is_some_and(|&unit| is_lead(unit)) && end < limit && is_trail(text[end]);
            return (end <= limit && text[position..end] == *wanted && !split).then_some(end);
        }
        self.go_to(position);
        let start = start_of_char(text, position);
        let end = start + wanted.len();
        let last = wanted.len().checked_sub(1).map_or(0, |last| start_of_char(wanted, last));
        let whole = |unit: u16| !(is_lead(unit) && end < text.len() && is_trail(text[end]));
        let found = end <= text.len() && (wanted.is_empty() || start + last < limit) && text[start..end] == *wanted && wanted.last().is_none_or(|&unit| whole(unit));
        if !self.exact || found {
            self.index = end;
            if found && end > start {
                self.reads_to(end - 1);
            }
            return found.then_some(end);
        }
        // how far they were read before the first that is different
        self.index = start;
        let mut at = 0;
        while at < wanted.len() && self.index < limit {
            let (c, after) = next_char(wanted, at, wanted.len());
            at = after;
            if self.read(self.index, limit).0 != c {
                break;
            }
        }
        None
    }

    // The end of a literal compared without case, or of what a group took, where the text has it.
    #[inline(never)]
    fn literal(&mut self, at: usize, top: usize, position: usize, limit: usize) -> Result<Option<usize>, ErrorKind> {
        let program = self.program;
        let text = self.text;
        let op = program.code[at];
        let value = op.value as usize;
        let (literal, from, to) = if op.code == Code::StringI {
            (&program.literals[..], value, value + program.code[at + 1].value as usize)
        } else {
            let group = top + HEADER + value;
            let (from, to) = (self.stack[group], self.stack[group + 1]);
            if from < 0 {
                return Ok(None);
            }
            (text, from as usize, to as usize)
        };
        if op.code == Code::BackRef {
            // whole characters, though the group can begin or end within one
            let (from, to) = if self.pieces {
                (start_of_char(literal, from), to + usize::from(start_of_char(literal, to) < to))
            } else {
                (from, to)
            };
            // a group that ends before it begins is as good as an empty one
            let captured = literal.get(from..to).unwrap_or_default();
            self.step(captured.len() as u64 / UNITS_IN_A_STEP)?;
            return Ok(self.same(captured, position, limit));
        }
        let mut found = Folding::new(text, position, limit, program.icu, self.pieces);
        let start = found.at;
        let same = if op.code == Code::StringI {
            // it is folded already
            let mut from = from;
            loop {
                if from >= to {
                    break true;
                }
                let (c, after) = next_char(literal, from, to);
                from = after;
                if found.next() != Some(c) {
                    break false;
                }
            }
        } else {
            Folding::new(literal, from, to, program.icu, self.pieces).all(|c| found.next() == Some(c))
        };
        self.step((found.at - start) as u64 / FOLDED_UNITS_IN_A_STEP)?;
        self.index = found.at;
        if self.pieces {
            self.go_to(position);
            self.reads_to(found.at.saturating_sub(1).max(start));
        }
        Ok((same && !found.in_expansion()).then_some(found.at))
    }

    // The start of a loop that counts, or the end of a pass of it: whether it matches, and the next instruction.
    #[inline(never)]
    fn count(&mut self, at: usize, top: usize, position: usize) -> Result<(bool, usize), ErrorKind> {
        let program = self.program;
        let size = self.frame_size();
        let op = program.code[at];
        let value = op.value as usize;
        let mut next = at + 1;
        let mut goes_on = true;
        match op.code {
            Code::CtrInit | Code::CtrInitNg => {
                let end = program.code[at + 1].value as usize;
                let (least, most) = (program.code[at + 2].value, program.code[at + 3].value);
                next = at + 4;
                self.stack[top + HEADER + value] = 0;
                if op.code == Code::CtrInitNg {
                    if most == -1 {
                        self.stack[top + HEADER + value + 1] = position as i32;
                    }
                    if least == 0 {
                        if most != 0 {
                            self.save(next)?;
                        }
                        next = end + 1;
                    }
                } else {
                    if least == 0 {
                        self.save(end + 1)?;
                    }
                    if most == -1 {
                        let top = self.stack.len() - size;
                        self.stack[top + HEADER + value + 1] = position as i32;
                    }
                    goes_on = most != 0;
                }
            }
            Code::CtrLoop | Code::CtrLoopNg => {
                let slot = top + HEADER + program.code[value].value as usize;
                let (least, most) = (program.code[value + 2].value, program.code[value + 3].value);
                let count = self.stack[slot].saturating_add(1);
                self.stack[slot] = count;
                let body = value + 4;
                if most != -1 && count >= most {
                    // done
                } else if count < least {
                    self.step(1)?;
                    next = body;
                } else if most == -1 && self.stack[slot + 1] == position as i32 && self.program.icu >= 53 {
                    // a pass that took no text ends the loop, except in older versions, which go on until the stack is full
                } else {
                    if most == -1 {
                        self.stack[slot + 1] = position as i32;
                    }
                    if op.code == Code::CtrLoop {
                        self.save(at + 1)?;
                        next = body;
                    } else {
                        self.save(body)?;
                    }
                }
            }
            _ => unreachable!(),
        }
        Ok((goes_on, next))
    }

    // The start or the end of a lookahead or a lookbehind: whether it matches, the next instruction, and the place and the limit there.
    #[inline(never)]
    fn look_around(&mut self, at: usize, mut position: usize, mut limit: usize, data: &mut [usize]) -> Result<(bool, usize, usize, usize), ErrorKind> {
        let program = self.program;
        let text = self.text;
        let op = program.code[at];
        let value = op.value as usize;
        let mut next = at + 1;
        let mut goes_on = true;
        match op.code {
            Code::LaStart | Code::LbStart => {
                data[value] = self.stack.len();
                data[value + 1] = position;
                data[value + 2] = self.first;
                data[value + 3] = limit;
                self.enter(at);
                if op.code == Code::LaStart {
                    (self.first, limit) = self.seen;
                } else {
                    (self.first, limit) = (self.region.0, position);
                    data[value + 4] = NOT_STARTED;
                }
            }
            Code::LaEnd => {
                self.cut(data[value]);
                position = data[value + 1];
                (self.first, limit) = (data[value + 2], data[value + 3]);
            }
            Code::LbCont | Code::LbnCont => {
                let (least, most) = (program.code[at + 1].value as usize, program.code[at + 2].value as usize);
                // the next place to look from, further back each time
                let from = match data[value + 4] {
                    NOT_STARTED => position.checked_sub(least).map(|from| {
                        let from = start_of_char(text, from);
                        if from > 0 {
                            self.index = from;
                            if self.pieces {
                                self.go_to(from);
                            }
                        }
                        from
                    }),
                    0 => None,
                    from => Some(self.read_back(from).1),
                };
                match from.filter(|from| from.saturating_add(most) >= position) {
                    Some(from) => {
                        data[value + 4] = from;
                        self.save(at)?;
                        position = from;
                        next = if op.code == Code::LbCont { at + 3 } else { at + 4 };
                    }
                    None => {
                        (self.first, limit) = (data[value + 2], data[value + 3]);
                        if op.code == Code::LbCont {
                            goes_on = false;
                        } else {
                            next = program.code[at + 3].value as usize;
                        }
                    }
                }
            }
            Code::LbEnd => {
                goes_on = position == limit;
                if goes_on {
                    (self.first, limit) = (data[value + 2], data[value + 3]);
                }
            }
            Code::LbnEnd => {
                if position == limit {
                    (self.first, limit) = (data[value + 2], data[value + 3]);
                    self.stack.truncate(data[value]);
                }
                goes_on = false;
            }
            _ => unreachable!(),
        }
        Ok((goes_on, next, position, limit))
    }

    // The end of all that a loop over a set or over . takes from a place.
    #[inline(never)]
    fn run_end(&mut self, at: usize, position: usize, limit: usize) -> Result<usize, ErrorKind> {
        let program = self.program;
        let text = self.text;
        let op = program.code[at];
        let value = op.value as usize;
        let mut end = position;
        let mut taken_before = 0;
        if op.code == Code::LoopDot && value & 1 == 1 {
            end = limit;
        } else {
            let whole = self.pieces;
            // only the first character can be one that its place divides
            let (mut start, stop) = if whole { (start_of_char(text, end), text.len()) } else { (end, limit) };
            let (from, to, limit_then) = self.runs[at];
            while end < limit {
                // the rest of the run is known, unless this is between the halves of a pair
                if (from..to).contains(&end) && limit == limit_then && start_of_char(text, end) == end {
                    taken_before = to - end;
                    end = to;
                    break;
                }
                let (c, after) = next_char(text, start, stop);
                let taken = match op.code {
                    Code::LoopSet => program.sets[value].contains(c),
                    _ => c != 0x0a && (value & 2 != 0 || !is_line_terminator(c)),
                };
                if !taken {
                    // from between the halves of a pair ICU goes back to the first
                    if !whole {
                        end = start_of_char(text, end);
                    }
                    break;
                }
                end = after;
                start = after;
            }
            self.runs[at] = (position, end, limit);
            // the character that ended the loop has been read too
            if whole {
                let start = start_of_char(text, end);
                self.index = if end < limit { next_char(text, start, stop).1 } else { start };
                self.go_to(position);
                self.reads_to(if end < limit { end } else { end.saturating_sub(1).max(position) });
            }
            self.step(end.saturating_sub(position + taken_before) as u64 / UNITS_IN_A_STEP)?;
        }
        Ok(end)
    }

    // Whether this state has failed before. Leaves the index where it was then. This and the next one would also make run too large in WebAssembly.
    #[cfg_attr(target_family = "wasm", inline(never))]
    #[cfg_attr(not(target_family = "wasm"), inline(always))]
    fn knows(&mut self, at: usize, top: usize, position: usize) -> bool {
        let state = &mut self.state;
        let memory = state.memory.as_mut();
        let known = memory.and_then(|memory| memory.knows(at, position, state.index, &state.stack, top, &state.entries));
        state.index = known.unwrap_or(state.index);
        known.is_some()
    }

    // For a loop that took the text from position to end: None if it has to give that back one character at a time, or whether all of it has failed before. If only some has, the states are what is left to try.
    #[cfg_attr(target_family = "wasm", inline(never))]
    #[cfg_attr(not(target_family = "wasm"), inline(always))]
    fn given_back(&mut self, at: usize, top: usize, position: usize, end: usize) -> Result<Option<bool>, ErrorKind> {
        let text = self.text;
        // between \r and \n a loop gives back one place more than one that began before them, and from between the halves of a pair another
        if position > 0 && text[position - 1..].starts_with(&[0x0d, 0x0a]) || end < position || start_of_char(text, end) < end {
            return Ok(None);
        }
        let state = &mut self.state;
        let memory = state.memory.as_mut();
        let Some(before) = memory.and_then(|memory| memory.given_back(at + 1, position, end, &state.stack[top + HEADER..], &state.entries)) else {
            return Ok(None);
        };
        // the end is another state if the index is, and the place where the loop began is the last to leave its index
        if self.tracks {
            self.stack[top + 1] = before.max(next_char(text, position, end).1) as i32;
            self.save(at + 1)?;
            let top = top + self.frame_size();
            self.stack[top] = at as i32 + 2;
            self.stack[top + 1] = end as i32;
            return Ok(Some(false));
        }
        if position < before {
            // from there on
            self.stack[top] = at as i32 + 1;
            self.stack[top + 1] = before as i32;
        }
        Ok(Some(position >= before))
    }

    // Where . or \R ends that has matched a \r, which is after a \n that follows.
    #[inline(never)]
    fn after_return(&mut self, position: usize, limit: usize, line_break: bool) -> usize {
        let text = self.text;
        if self.pieces && line_break {
            self.go_to(position);
        }
        if position < text.len() && (position < limit || self.pieces && line_break) {
            let (c, after) = next_char(text, position, if self.pieces { text.len() } else { limit });
            // in a text in one piece ICU looks at 16 bits of the character after the \r for \R, so U+1000A is a \n to it
            if c == 0x0a || line_break && !self.pieces && c & 0xffff == 0x0a {
                self.index = after;
                return after;
            }
        }
        position
    }

    // Reads the character before a place that a loop gave back to. Gives the place before it if it is the \r of a \r\n that the loop took as one.
    #[inline(never)]
    fn before_line_feed(&mut self, position: usize, as_one: bool) -> usize {
        let (c, before) = self.read_back(position);
        if as_one && c == 0x0d {
            before
        } else {
            position
        }
    }

    // Tries a match from a place in the text. previous_end is where \G matches after another match, and None where there was none.
    pub(crate) fn match_at(&mut self, start: usize, previous_end: Option<usize>, to_end: bool) -> Result<Option<usize>, ErrorKind> {
        let mut data = core::mem::take(&mut self.data);
        data.clear();
        data.resize(self.program.data_size, 0);
        let end = self.run(start, previous_end, to_end, &mut data);
        self.data = data;
        end
    }

    // The same, with room for what atomic groups and look-arounds keep. Gives the place after it, and leaves its groups in the frame on the stack. The instructions that take more than a few lines are functions of their own, since a JIT that runs this from WebAssembly can leave a very large function to its interpreter.
    #[inline(never)]
    fn run(&mut self, start: usize, previous_end: Option<usize>, to_end: bool, data: &mut [usize]) -> Result<Option<usize>, ErrorKind> {
        let program = self.program;
        let text = self.text;
        let size = self.frame_size();
        self.stack.clear();
        self.stack.resize(size, -1);
        self.stack[0] = 0;
        self.stack[1] = start as i32;
        // the end of the region, or in a lookbehind the place it looks back from
        let (first, mut limit) = self.region;
        self.first = first;
        self.step(1 + size as u64 / NUMBERS_IN_A_STEP)?;

        // counted here, and kept from one place in the text to the next
        let mut until_count = self.until_count;
        macro_rules! end {
            ($found:expr) => {{
                self.until_count = until_count;
                return Ok($found);
            }};
        }
        loop {
            until_count -= 1;
            if until_count == 0 {
                until_count = COUNTED;
                self.counted()?;
            }
            let top = self.stack.len() - size;
            let at = self.stack[top] as usize;
            let mut position = self.stack[top + 1] as usize;
            let op = program.code[at];
            let value = op.value as usize;
            let mut next = at + 1;
            if self.memory.is_some() && remembers(op.code) && self.knows(at, top, position) {
                if self.fail(top) {
                    end!(None);
                }
                continue;
            }
            // whether the instruction matched; if not, the last saved state is taken up again
            let mut goes_on = true;
            // a character that satisfies a test, or none
            macro_rules! take {
                ($c:ident => $test:expr) => {{
                    goes_on = false;
                    if position < limit {
                        let ($c, after) = self.read(position, limit);
                        if $test {
                            goes_on = true;
                            position = after;
                        }
                    }
                }};
            }
            let negated = value != 0;
            match op.code {
                Code::Nop | Code::Operand | Code::PlaceOperand | Code::StringLen => {}
                Code::Backtrack => goes_on = false,
                Code::Fail => return Ok(None),
                Code::End => {
                    if !to_end || position == limit {
                        end!(Some(position));
                    }
                    // an older version doesn't look for another match, which would reach the end
                    if self.program.icu <= OLD_SYNTAX {
                        end!(None);
                    }
                    goes_on = false;
                }
                Code::OneChar => take!(c => c == op.value as u32),
                Code::OneCharI => take!(c => folded_one(program.icu, c) == Some(op.value as u32)),
                Code::Space | Code::Word | Code::Digit | Code::HorizontalSpace | Code::VerticalSpace => take!(c => self.classes.has(op.code, c) != negated),
                Code::SetRef => take!(c => program.sets[value].contains(c)),
                Code::DotAny => take!(c => !is_line_terminator(c)),
                Code::DotAnyUnix => take!(c => c != 0x0a),
                // \r\n is one line break for these two
                Code::DotAnyAll | Code::LineBreak => {
                    take!(c => op.code == Code::DotAnyAll || is_line_terminator(c));
                    if goes_on && text[position - 1] == 0x0d {
                        position = self.after_return(position, limit, op.code == Code::LineBreak);
                    }
                }
                Code::String => {
                    next += 1;
                    let literal = &program.literals[value..value + program.code[at + 1].value as usize];
                    self.step(literal.len() as u64 / UNITS_IN_A_STEP)?;
                    match self.same(literal, position, limit) {
                        Some(end) => position = end,
                        None => goes_on = false,
                    }
                }
                Code::StringI | Code::BackRef | Code::BackRefI => {
                    next += usize::from(op.code == Code::StringI);
                    match self.literal(at, top, position, limit)? {
                        Some(end) => position = end,
                        None => goes_on = false,
                    }
                }

                Code::StartCapture => self.stack[top + HEADER + value + 2] = position as i32,
                Code::EndCapture => {
                    self.stack[top + HEADER + value] = self.stack[top + HEADER + value + 2];
                    self.stack[top + HEADER + value + 1] = position as i32;
                }

                Code::InputEnd
                | Code::Dollar
                | Code::DollarD
                | Code::DollarM
                | Code::DollarMd
                | Code::Caret
                | Code::CaretM
                | Code::CaretMUnix
                | Code::WordBoundary
                | Code::UnicodeWordBoundary
                | Code::PreviousMatchEnd => goes_on = self.is_at(op, position, previous_end.unwrap_or(self.first))?,
                Code::GraphemeCluster => {
                    goes_on = position < limit;
                    if goes_on {
                        let end = self.grapheme_end(position).min(limit);
                        self.step((end - position) as u64 / UNITS_IN_A_STEP)?;
                        position = end;
                    }
                }

                Code::Jmp => next = value,
                Code::StateSave => self.save(value)?,
                Code::JmpSav => {
                    self.save(at + 1)?;
                    next = value;
                }
                Code::JmpSavX => {
                    let slot = HEADER + program.code[value - 1].value as usize;
                    if self.stack[top + slot] < position as i32 {
                        self.save(at + 1)?;
                        self.stack[top + size + slot] = position as i32;
                        next = value;
                    }
                }
                Code::StoInpLoc => self.stack[top + HEADER + value] = position as i32,

                Code::CtrInit | Code::CtrInitNg | Code::CtrLoop | Code::CtrLoopNg => (goes_on, next) = self.count(at, top, position)?,

                Code::StoSp => {
                    data[value] = self.stack.len();
                    self.enter(at);
                }
                Code::LdSp => self.cut(data[value]),
                Code::LaStart | Code::LbStart | Code::LaEnd | Code::LbCont | Code::LbnCont | Code::LbEnd | Code::LbnEnd => {
                    (goes_on, next, position, limit) = self.look_around(at, position, limit, data)?;
                }

                Code::LoopSet | Code::LoopDot => {
                    let end = self.run_end(at, position, limit)?;
                    next = at + 2;
                    if end != position {
                        self.stack[top + HEADER + program.code[at + 1].value as usize] = position as i32;
                        if let Some(failed) = self.given_back(at, top, position, end)? {
                            if failed && self.fail(top) {
                                end!(None);
                            }
                            continue;
                        }
                        position = end;
                        self.stack[top + 1] = position as i32;
                        self.save(at + 1)?;
                    }
                }
                // gives back one character at a time of what the loop took
                Code::LoopC => {
                    let first = self.stack[top + HEADER + value] as usize;
                    if position != first {
                        // where a region divides a character, the loop can get past the place where it began, and ICU never leaves it
                        if position == 0 {
                            return Err(ErrorKind::TimeOut);
                        }
                        let (c, before) = if self.pieces { self.read_back(position) } else { previous_char(text, position, 0) };
                        position = before;
                        // ICU also reads the one before that, which only matters after a \n and for where that leaves its index
                        if c == 0x0a || self.exact {
                            position = self.before_line_feed(position, c == 0x0a && position > first && program.code[at - 1].code == Code::LoopDot);
                        }
                        self.stack[top + 1] = position as i32;
                        self.save(at)?;
                    }
                }
            }
            if goes_on {
                let top = self.stack.len() - size;
                self.stack[top] = next as i32;
                self.stack[top + 1] = position as i32;
            } else {
                let top = self.stack.len() - size;
                if self.fail(top) {
                    end!(None);
                }
            }
        }
    }

    // Where a group begins and ends, after a match. None if it took no part.
    pub(crate) fn group(&self, place: usize) -> Option<(usize, usize)> {
        let slots = &self.stack[self.stack.len() - self.program.frame_size..];
        Some((usize::try_from(slots[place]).ok()?, usize::try_from(slots[place + 1]).ok()?))
    }

    /*
    Whether a match can begin with a character. An instruction in Start::Of stands for the characters that it takes, and StringI for those that begin with its value when they are folded.
    */
    fn begins(&self, items: &[Op], c: u32) -> bool {
        let program = self.program;
        items.iter().any(|op| match op.code {
            Code::OneChar => c == op.value as u32,
            Code::OneCharI => folded_one(program.icu, c) == Some(op.value as u32),
            Code::StringI => char::from_u32(c).map_or(Some(c), |c| fold_for(program.icu, c).next().map(u32::from)) == Some(op.value as u32),
            Code::SetRef => program.sets[op.value as usize].contains(c),
            _ => self.classes.has(op.code, c) != (op.value != 0),
        })
    }

    /*
    The first match from a place on: ICU's find. With only_here it is the one that begins at the place, if there is one.

    ICU doesn't try the places where a match can't begin, by its own reckoning, which takes a group in a lookahead for one that took no part. So it doesn't find (?=(a))\\1b in "ab", and nor does this.
    */
    pub(crate) fn find(&mut self, start: usize, mut previous_end: Option<usize>, only_here: bool) -> Result<Option<(usize, usize)>, ErrorKind> {
        let program = self.program;
        let end = self.region.1;
        // a match takes at least so much text that it can't begin after this place
        let Some(last) = end.checked_sub(program.min_length as usize).filter(|&last| start <= last) else {
            return Ok(None);
        };
        let mut at = start;
        // whether the character before is one that begins a match
        let mut before = false;
        // the character before, where it has been read already
        let mut previous = None;
        loop {
            if at > self.text.len() {
                return Ok(None);
            }
            let first_line = matches!(program.start, Start::Line { .. }) && at == self.anchors.0;
            let of = matches!(program.start, Start::Of { .. });
            // in pieces ICU goes back to a character that begins a match, takes it for the next one, and then reads that
            let mut again = false;
            let begins = match &program.start {
                Start::Anywhere => true,
                Start::Input if at > self.region.0 => return Ok(None),
                Start::Input => true,
                Start::Of { .. } if at >= self.text.len() => return Ok(None),
                Start::Of { next_too: true, .. } if before && self.pieces => {
                    again = true;
                    true
                }
                Start::Of { items, .. } => {
                    let (c, _) = self.read(at, end);
                    before = self.begins(items, c);
                    before
                }
                Start::Line { .. } if first_line => true,
                Start::Line { unix } => {
                    let c = previous.unwrap_or_else(|| {
                        let c = self.read_back(at).0;
                        if self.pieces {
                            self.go_to(at);
                        }
                        c
                    });
                    // it doesn't look between \r and \n, though ^ would match there
                    if !unix && c == 0x0d && at < end && self.read(at, end).0 == 0x0a {
                        at += 1;
                    }
                    if self.pieces {
                        self.index = start_of_char(self.text, at);
                    }
                    if *unix {
                        c == 0x0a
                    } else {
                        is_line_terminator(c)
                    }
                }
            };
            if only_here && at != start {
                return Ok(None);
            }
            if begins {
                if let Some(end) = self.match_at(at, previous_end, false)? {
                    return Ok(Some((at, end)));
                }
                // only the first try knows of the match before
                previous_end = None;
            } else {
                self.step(1)?;
            }
            if again && !only_here {
                before = false;
                continue;
            }
            // after the first line ICU goes on without looking whether there is more
            if only_here || at >= last && !of && !first_line || at >= self.text.len() {
                return Ok(None);
            }
            let (c, after) = self.read(at, end);
            at = after;
            previous = Some(c);
            if of && at > last {
                return Ok(None);
            }
        }
    }

    // Where a search begins that goes on after a match: at its end, or for ICU at the start of the region if that is 0.
    pub(crate) fn next_start(&self, end: usize) -> usize {
        if end == 0 {
            self.region.0
        } else {
            end
        }
    }

    pub(crate) fn has_more(&self, at: usize) -> bool {
        at < self.region.1
    }

    // The place after the character at a place, for a search that goes on after a match without text.
    pub(crate) fn after(&mut self, at: usize) -> usize {
        self.read(at, self.text.len()).1
    }

    // Before a search for the next match: what is remembered of the last one was on the way to a match.
    pub(crate) fn go_on(&mut self) {
        if self.pieces && (self.window.start, self.window.end) == (0, self.text.len()) {
            self.pieces = false;
            self.tracks = false;
            self.exact = false;
            self.runs.fill((0, 0, 0));
        }
        self.memory = None;
        self.remember_after = self.steps.saturating_add(self.limits.remember_after.unwrap_or(early(self.text)));
    }
}

// After how many steps a search begins to remember states.
fn early(text: &[u16]) -> u64 {
    10_000 + 10 * text.len() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_skipped_changes_nothing() {
        for length in [1, 33, 700, 5_000] {
            for size in [None, Some(0), Some(3), Some(5)] {
                for (start, end) in [(0, 0), (0, 32), (20, 600), (3_000, 3_512)].map(|(start, end)| (start.min(length), end.min(length))) {
                    for place in (0..length).step_by(7).chain([length - 1]) {
                        let window = || Window {
                            start,
                            end,
                            partial: true,
                            size,
                            loads: 0,
                        };
                        let (mut ours, mut each) = (window(), window());
                        ours.reads_to(place, length);
                        while place >= each.end {
                            each.load(each.end, length, true);
                        }
                        assert_eq!((ours.start, ours.end, ours.size), (each.start, each.end, each.size), "{start}..{end} to {place}");
                        let (mut ours, mut each) = (window(), window());
                        ours.reads_back_to(place, length);
                        while place < each.start {
                            each.load(each.start, length, false);
                        }
                        assert_eq!((ours.start, ours.end, ours.size), (each.start, each.end, each.size), "{start}..{end} back to {place}");
                    }
                }
            }
        }
    }
}
