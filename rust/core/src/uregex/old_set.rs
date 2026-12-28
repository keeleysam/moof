/*
Sets as UnicodeSet reads them (UnicodeSet::applyPattern in uniset.cpp), which knows - and & only after a set or a character, and no \w, \s or \d. ICU 36 and older read every set of a regular expression with it, and newer ones a name with a } in it.

Copyright (C) 1999-2016 International Business Machines Corporation and others. License: LICENSE-UNICODE.
*/

use super::error::ErrorKind;
use super::parse::{is_pattern_white_space, unescape};
use super::property::{add_folding_to, close_over_case_for};
use super::Set;
use alloc::string::String;

// Far fewer than would fill the stack here. ICU has no limit, and crashes.
const DEEPEST: usize = 100;

pub(crate) struct Reader<'a> {
    pub(crate) icu: u32,
    pub(crate) pattern: &'a [u32],
    pub(crate) next: usize,
    pub(crate) ignore_space: bool,
    pub(crate) ignore_case: bool,
}

// The first version in which a set can have an empty string, {}.
const EMPTY_STRINGS: u32 = 70;

#[derive(Clone, Copy)]
enum Last {
    None,
    Char(u32),
    Set,
}

type Read<T> = Result<T, ErrorKind>;

const MALFORMED: ErrorKind = ErrorKind::MalformedSet;

fn is(c: u32, wanted: char) -> bool {
    c == wanted as u32
}

impl Reader<'_> {
    fn skip_space(&mut self) {
        while self.ignore_space && self.pattern.get(self.next).copied().is_some_and(is_pattern_white_space) {
            self.next += 1;
        }
    }

    // The next character, and whether it was escaped.
    fn char(&mut self) -> Read<(u32, bool)> {
        self.skip_space();
        let c = *self.pattern.get(self.next).ok_or(MALFORMED)?;
        self.next += 1;
        if !is(c, '\\') {
            return Ok((c, false));
        }
        let (c, after) = self.unescape().ok_or(ErrorKind::BadEscapeSequence)?;
        self.next = after;
        Ok((c, true))
    }

    // Unlike elsewhere in a pattern, \b and \v are control characters here, and up to three octal digits are one.
    fn unescape(&self) -> Option<(u32, usize)> {
        let c = *self.pattern.get(self.next)?;
        match char::from_u32(c) {
            Some('b') => Some((0x08, self.next + 1)),
            Some('v') => Some((0x0b, self.next + 1)),
            Some('0'..='7') => {
                let digits = self.pattern[self.next..].iter().take(3).take_while(|c| (0x30..=0x37).contains(*c));
                let (value, count) = digits.fold((0, 0), |(value, count), digit| (value << 3 | digit & 7, count + 1));
                Some((value, self.next + count))
            }
            _ => unescape(self.pattern, self.next),
        }
    }

    fn at_property(&mut self) -> bool {
        self.skip_space();
        let char = |at: usize| self.pattern.get(at).copied().and_then(char::from_u32);
        matches!((char(self.next), char(self.next + 1)), (Some('['), Some(':')) | (Some('\\'), Some('p' | 'P' | 'N')))
    }

    // [:name:], [:^name:], \p{name} or \P{name}
    fn property(&mut self, property: &dyn Fn(&str, bool) -> Read<Set>) -> Read<Set> {
        let posix = is(self.pattern[self.next], '[');
        let mut negated = is(self.pattern[self.next + 1], 'P');
        if is(self.pattern[self.next + 1], 'N') {
            return Err(ErrorKind::Unsupported);
        }
        self.next += 2;
        while self.pattern.get(self.next).copied().is_some_and(is_pattern_white_space) {
            self.next += 1;
        }
        let first = self.pattern.get(self.next).copied().ok_or(MALFORMED)?;
        if posix {
            negated = is(first, '^');
            self.next += usize::from(negated);
        } else if is(first, '{') {
            self.next += 1;
        } else {
            return Err(MALFORMED);
        }
        let rest = &self.pattern[self.next..];
        let length = if posix {
            rest.windows(2).position(|pair| is(pair[0], ':') && is(pair[1], ']'))
        } else {
            rest.iter().position(|&c| is(c, '}'))
        };
        let length = length.ok_or(MALFORMED)?;
        let name: String = rest[..length].iter().map(|&c| char::from_u32(c).unwrap_or('\u{fffd}')).collect();
        self.next += length + if posix { 2 } else { 1 };
        property(&name, negated)
    }

    // All of the pattern as one set.
    pub(crate) fn whole(mut self, property: &dyn Fn(&str, bool) -> Read<Set>) -> Read<Set> {
        let set = self.set(property, 0)?;
        self.skip_space();
        if self.next < self.pattern.len() {
            return Err(ErrorKind::IllegalArgument);
        }
        Ok(set)
    }

    // From the [ to after the ], without the strings that a set can have.
    pub(crate) fn set(&mut self, property: &dyn Fn(&str, bool) -> Read<Set>, depth: usize) -> Read<Set> {
        if self.at_property() {
            return self.property(property);
        }
        if depth == DEEPEST {
            return Err(MALFORMED);
        }
        let mut set = Set::new();
        let mut last = Last::None;
        let mut operator = None;
        // the characters that are equal to a string without case, as ß to {ss}
        let mut folded = Set::new();
        // the [
        self.char()?;
        let mut before = self.next;
        let mut c = self.char()?;
        let inverted = c == ('^' as u32, false);
        if inverted {
            before = self.next;
            c = self.char()?;
        }
        // a - at the start is itself
        let mut leading_dash = is(c.0, '-').then_some(c.0);
        if leading_dash.is_none() {
            self.next = before;
        }
        loop {
            let mut literal = leading_dash.is_some();
            if !literal {
                self.skip_space();
                let nested = self.at_property() || self.pattern.get(self.next).is_some_and(|&c| is(c, '['));
                if nested {
                    if let Last::Char(c) = last {
                        // no set after a character and an operator
                        if operator.is_some() {
                            return Err(MALFORMED);
                        }
                        set.add(c);
                    }
                    let other = self.set(property, depth + 1)?;
                    match operator.take() {
                        Some('-') => set.subtract(&other),
                        Some(_) => set.intersect(&other),
                        None => set.union(&other),
                    }
                    last = Last::Set;
                    continue;
                }
            }
            let c = match leading_dash.take() {
                Some(c) => c,
                None => {
                    let (c, escaped) = self.char()?;
                    literal = escaped;
                    c
                }
            };
            match char::from_u32(c).filter(|_| !literal) {
                Some(']') => {
                    if let Last::Char(c) = last {
                        set.add(c);
                    }
                    match operator {
                        // a - at the end is itself too
                        Some('-') => set.add('-' as u32),
                        Some(_) => return Err(MALFORMED),
                        None => {}
                    }
                    break;
                }
                Some('-') if operator.is_none() => {
                    if !matches!(last, Last::None) {
                        operator = Some('-');
                        continue;
                    }
                    set.add('-' as u32);
                    if self.char()? == (']' as u32, false) {
                        break;
                    }
                    return Err(MALFORMED);
                }
                Some('&') if operator.is_none() && matches!(last, Last::Set) => {
                    operator = Some('&');
                    continue;
                }
                Some('-' | '&' | '^') => return Err(MALFORMED),
                Some('{') => {
                    if operator.is_some() {
                        return Err(MALFORMED);
                    }
                    if let Last::Char(c) = last {
                        set.add(c);
                    }
                    last = Last::None;
                    let mut first = None;
                    let mut length = 0;
                    let mut string = String::new();
                    loop {
                        let (c, escaped) = self.char()?;
                        if is(c, '}') && !escaped {
                            break;
                        }
                        first = first.or(Some(c));
                        length += 1;
                        string.push(char::from_u32(c).unwrap_or('\u{fffd}'));
                    }
                    match first {
                        Some(c) if length == 1 => set.add(c),
                        Some(_) => add_folding_to(&string, &mut folded),
                        None if self.icu < EMPTY_STRINGS => return Err(MALFORMED),
                        None => {}
                    }
                    continue;
                }
                // $] is the end of the text for a transliterator, as this character
                Some('$') => {
                    let before = self.next;
                    if self.char()? == (']' as u32, false) {
                        if operator.is_some() {
                            return Err(MALFORMED);
                        }
                        if let Last::Char(c) = last {
                            set.add(c);
                        }
                        set.add(0xffff);
                        break;
                    }
                    self.next = before;
                }
                _ => {}
            }
            match (last, operator) {
                (Last::Char(first), Some('-')) => {
                    if first >= c {
                        return Err(MALFORMED);
                    }
                    set.add_range(first, c);
                    last = Last::None;
                    operator = None;
                    continue;
                }
                (Last::Set, Some(_)) => return Err(MALFORMED),
                (Last::Char(before), _) => set.add(before),
                _ => {}
            }
            last = Last::Char(c);
        }
        if self.ignore_case {
            set.union(&folded);
            close_over_case_for(self.icu, &mut set);
        }
        if inverted {
            set.complement();
        }
        Ok(set)
    }
}
