use super::error::{Error, ErrorKind};
use super::parse::{compile, Program};
use super::run::{Classes, Matcher, State};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::ops::{BitOr, Range};

/// Options for a pattern, with the values of ICU's `URegexpFlag` but for the last. Most can also be set in the pattern, `(?i)` for example.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Flags(u32);

impl Flags {
    /// No option.
    pub const NONE: Flags = Flags(0);
    /// `(?d)`: only `\n` ends a line.
    pub const UNIX_LINES: Flags = Flags(1);
    /// `(?i)`
    pub const CASE_INSENSITIVE: Flags = Flags(2);
    /// `(?x)`: white space and `#` comments in the pattern are left out.
    pub const COMMENTS: Flags = Flags(4);
    /// `(?m)`: `^` and `$` match at each line.
    pub const MULTILINE: Flags = Flags(8);
    /// The whole pattern is text to look for.
    pub const LITERAL: Flags = Flags(16);
    /// `(?s)`: `.` matches line breaks.
    pub const DOTALL: Flags = Flags(32);
    /// `(?w)`: `\b` finds the word boundaries of UAX #29.
    pub const UWORD: Flags = Flags(256);
    /// A backslash before an ASCII letter without a meaning is an error.
    pub const ERROR_ON_UNKNOWN_ESCAPES: Flags = Flags(512);
    /// The characters from U+F7F0 to U+F8FF, which are for private use, have the properties that Apple's own ICU gives them: U+F8FF is a symbol, for example, and U+F8C1 a letter. With [`UWORD`](Flags::UWORD), a colon also ends a word, as in Apple's rules for them. This isn't an option of ICU.
    pub const APPLE_CHARACTERS: Flags = Flags(1 << 16);

    /// Whether all of the other's options are set.
    pub const fn contains(self, other: Flags) -> bool {
        self.0 & other.0 == other.0
    }

    pub(crate) fn without(self, other: Flags) -> Flags {
        Flags(self.0 & !other.0)
    }
}

impl BitOr for Flags {
    type Output = Flags;

    fn bitor(self, other: Flags) -> Flags {
        Flags(self.0 | other.0)
    }
}

/// When to give up on a match: `Limits::default().steps(1_000_000)`, for example.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub(crate) stack: usize,
    pub(crate) steps: u64,
    pub(crate) remember_after: Option<u64>,
}

impl Limits {
    /// The size of the backtracking stack, counted as ICU counts it. More is an error, `U_REGEX_STACK_OVERFLOW`. The default is ICU's, 8,000,000 bytes. The stack itself can take twice that while it grows, and what a long match remembers takes up to about 100 MB besides.
    #[must_use]
    pub const fn stack(self, bytes: usize) -> Limits {
        Limits { stack: bytes, ..self }
    }

    /// How many steps a match may take. One is a state saved, a pass of a loop, 16 instructions of the pattern or a stretch of text compared, some nanoseconds of work. A pattern with a lot of groups or loops takes more of them for each state. More is an error, `U_REGEX_TIME_OUT`. There is no limit by default, as in ICU.
    #[must_use]
    pub const fn steps(self, steps: u64) -> Limits {
        Limits { steps, ..self }
    }

    // when to begin remembering states, for tests
    #[doc(hidden)]
    #[must_use]
    pub const fn remember_after(self, steps: Option<u64>) -> Limits {
        Limits { remember_after: steps, ..self }
    }
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            stack: 8_000_000,
            steps: u64::MAX,
            remember_after: None,
        }
    }
}

/// A compiled pattern.
pub struct Regex {
    pattern: String,
    program: Program,
    classes: Classes,
}

impl fmt::Debug for Regex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Regex").field(&self.pattern).finish()
    }
}

/**
The part of a text to search, as ICU's region: `Region::new(3..9)`.

The range can divide a surrogate pair. In the search for the first match such a character is still read whole, so a match can go past the end of the range, and after that each half is a character of its own. This is what `NSRegularExpression` does: Foundation gives ICU the text only when ICU asks for it, and ICU has another matcher for a text that it has all of. ASCII comes in parts, so it can stay with the first one, which shows in what `\R` and `\b` match at the end of the range.
*/
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub(crate) range: Range<usize>,
    pub(crate) transparent: bool,
    pub(crate) anchoring: bool,
}

impl Region {
    /// A range of the text, with anchoring bounds and without transparent ones, as in ICU.
    pub const fn new(range: Range<usize>) -> Region {
        Region {
            range,
            transparent: false,
            anchoring: true,
        }
    }

    /// Whether look-aheads and `\b` see the text outside of the range. Lookbehinds always see what is before it.
    #[must_use]
    pub const fn transparent(self, transparent: bool) -> Region {
        Region { transparent, ..self }
    }

    /// Whether `^` and `$` match at the ends of the range.
    #[must_use]
    pub const fn anchoring(self, anchoring: bool) -> Region {
        Region { anchoring, ..self }
    }
}

/**
The matches in a text, one after the other: ICU's `find`, called until it finds nothing. Made by [`Regex::matches_utf16`].

After an error there are no more matches. The limits are for all of the matches together.
*/
pub struct Matches<'a> {
    matcher: Matcher<'a>,
    groups: &'a [usize],
    start: usize,
    only_here: bool,
    last: Option<(usize, usize)>,
    // the matches so far that end before they start
    reversed: Vec<(usize, usize)>,
    ended: bool,
}

impl fmt::Debug for Matches<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Matches").field("last", &self.last).finish_non_exhaustive()
    }
}

/// [`Matches`] without its pattern and its text, for a search that goes on later. Made by [`Matches::pause`].
pub struct Paused {
    state: State,
    start: usize,
    only_here: bool,
    last: Option<(usize, usize)>,
    reversed: Vec<(usize, usize)>,
    ended: bool,
}

impl fmt::Debug for Paused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Paused").field("last", &self.last).finish_non_exhaustive()
    }
}

impl Matches<'_> {
    /// Keeps where the search is, for something that owns the text itself. [`Regex::resume`] goes on.
    pub fn pause(self) -> Paused {
        Paused {
            state: self.matcher.pause(),
            start: self.start,
            only_here: self.only_here,
            last: self.last,
            reversed: self.reversed,
            ended: self.ended,
        }
    }

    /// Finds the next match, whose groups [`group`](Matches::group) gives then. The iterator does the same and puts them in a [`Match`].
    pub fn advance(&mut self) -> Result<bool, Error> {
        if self.ended {
            return Ok(false);
        }
        let found = self.next_match();
        self.last = found.unwrap_or(None);
        self.ended = self.last.is_none();
        found.map(|found| found.is_some()).map_err(failed)
    }

    fn next_match(&mut self) -> Result<Option<(usize, usize)>, ErrorKind> {
        let Some((from, to)) = self.last else {
            return self.matcher.find(self.start, None, self.only_here);
        };
        self.matcher.go_on();
        let mut start = self.matcher.next_start(to);
        if self.only_here && start != to {
            return Ok(None);
        }
        if from == to {
            // one without text ends a search for matches that follow each other
            if self.only_here || !self.matcher.has_more(start) {
                return Ok(None);
            }
            start = self.matcher.after(start);
        }
        let found = self.matcher.find(start, Some(to), self.only_here)?;
        // from such a match the search goes back, and if it comes to the same one again it never ends
        if let Some(found) = found.filter(|(from, to)| to < from) {
            if self.reversed.contains(&found) {
                return Err(ErrorKind::TimeOut);
            }
            self.reversed.push(found);
        }
        Ok(found)
    }

    /**
    Where a group of the last match is, or the whole match for 0. None if it took no part, or if there is no match or no such group.

    It is also None if the end is before the start. That can only be where the region begins between the halves of a pair, since a match for the end of the region or for a look-around goes back to the first half.
    */
    pub fn group(&self, number: usize) -> Option<Range<usize>> {
        let (from, to) = self.last?;
        if number == 0 {
            return range((from, to));
        }
        self.matcher.group(*self.groups.get(number - 1)?).and_then(range)
    }
}

impl Iterator for Matches<'_> {
    type Item = Result<Match, Error>;

    fn next(&mut self) -> Option<Result<Match, Error>> {
        match self.advance() {
            Ok(true) => Some(Ok(Match {
                groups: (0..=self.groups.len()).map(|number| self.group(number)).collect(),
            })),
            Ok(false) => None,
            Err(e) => Some(Err(e)),
        }
    }
}

fn range((from, to): (usize, usize)) -> Option<Range<usize>> {
    (from <= to).then_some(from..to)
}

/// Where a match and its groups are. Group 0 is the whole match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    groups: Vec<Option<Range<usize>>>,
}

impl Match {
    /// Where the whole match is.
    pub fn range(&self) -> Range<usize> {
        self.group(0).unwrap_or(0..0)
    }

    /// None for a group that took no part in the match, or that the pattern doesn't have.
    pub fn group(&self, number: usize) -> Option<Range<usize>> {
        self.groups.get(number).cloned().flatten()
    }

    /// The number of groups, group 0 included.
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }
}

fn failed(kind: ErrorKind) -> Error {
    Error { kind, position: 0 }
}

impl Regex {
    /// Compiles a pattern.
    pub fn new(pattern: &str, flags: Flags) -> Result<Regex, Error> {
        Self::for_icu(super::ICU_VERSION, pattern, flags)
    }

    /**
    Compiles a pattern as a version of ICU reads it, by its major number: 54 for ICU 54, which has no named groups, and 40 for ICU 4.0.

    These things follow the version. Otherwise a character has the properties of the newest Unicode here.

    - A character that the version's Unicode didn't have yet is in no class but the negated ones, and has no case.

    - Before 68 `\X` keeps neither the two halves of a flag nor joined emoji together.
    - Before 64 `\p{Is...}` is an error, and so are the names of properties and values that ICU didn't have yet: `Extended_Pictographic` before 62, the other emoji properties before 57 and `Script_Extensions` before 46, for example.
    - With `APPLE_CHARACTERS`, those that came later are for private use only: U+F7F0 to U+F7F2 before 76, and those up to U+F801 before 46.
    - Before 55 `(?<name>` is an error, and `\h`, `\H`, `\k`, `\R`, `\v` and `\V` are the letters.
    - Before 58 a zero width joiner is a mark like others for `\X`.
    - Before 53 a loop such as `(?:){2,}`, over nothing, fills the stack, and a counted loop is an error in a look-behind, but for a short one over a single character.
    - Under `(?w)`, `\b` goes by the rules for words that the version had. Those changed for Hangul in 50, for Hebrew in 52, for a joiner before an emoji in 58, for several spaces in 62 and for kana with marks in 74.
    - Before 52 `\s` has U+180E, and before 49 `\w` doesn't have U+200C and U+200D.
    - Before 46, when case is ignored, a character that folds to several, such as `ß`, isn't equal to those but to its small letter.
    - In 36 and older `(?d)`, `(?u)` and a quantifier after `^` or `$` are errors, a set is read as ICU's `UnicodeSet` reads it, without `\w`, `\s` and `\d`, and a full match has to be the first match that is found: `a|ab` doesn't match all of `ab`.
    */
    pub fn for_icu(version: u32, pattern: &str, flags: Flags) -> Result<Regex, Error> {
        Self::compiled(pattern.into(), &pattern.chars().map(u32::from).collect::<Vec<u32>>(), flags, version)
    }

    /// Compiles a pattern in UTF-16, which can have surrogates without a partner. They are U+FFFD in what [`pattern`](Regex::pattern) gives.
    pub fn from_utf16(pattern: &[u16], flags: Flags) -> Result<Regex, Error> {
        let points: Vec<u32> = char::decode_utf16(pattern.iter().copied())
            .map(|c| c.map_or_else(|half| half.unpaired_surrogate().into(), u32::from))
            .collect();
        Self::compiled(String::from_utf16_lossy(pattern), &points, flags, super::ICU_VERSION)
    }

    fn compiled(pattern: String, points: &[u32], flags: Flags, version: u32) -> Result<Regex, Error> {
        let mut program = compile(points, flags, version)?;
        let classes = Classes::new(&program);
        program.start = classes.start(&program, flags.contains(Flags::UNIX_LINES));
        Ok(Regex { pattern, program, classes })
    }

    /// The pattern as it was given.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// The number of groups, without the whole match.
    pub fn group_count(&self) -> usize {
        self.program.groups.len()
    }

    /// The names of the groups that have one, with their numbers.
    pub fn group_names(&self) -> impl Iterator<Item = (&str, usize)> {
        self.program.names.iter().map(|(name, &number)| (&**name, number))
    }

    /// The number of a named group.
    pub fn group_number(&self, name: &str) -> Option<usize> {
        self.program.names.get(name).copied()
    }

    /// Whether the pattern matches all of the text.
    pub fn is_full_match(&self, text: &str, limits: Limits) -> Result<bool, Error> {
        self.is_full_match_utf16(&text.encode_utf16().collect::<Vec<u16>>(), limits)
    }

    /// Whether the pattern matches all of the text, which is UTF-16 and can have surrogates without a partner.
    pub fn is_full_match_utf16(&self, text: &[u16], limits: Limits) -> Result<bool, Error> {
        let end = Matcher::new(&self.program, &self.classes, text, &Region::new(0..text.len()), limits, true).and_then(|mut matcher| matcher.match_at(0, None, true));
        Ok(end.map_err(failed)?.is_some())
    }

    /// The first match that begins at a place in the text or after it. `\G` matches at that place. The place has to be the start of a character or the end of the text, or there is no match.
    pub fn find_at(&self, text: &str, start: usize, limits: Limits) -> Result<Option<Match>, Error> {
        if !text.is_char_boundary(start) {
            return Ok(None);
        }
        let units: Vec<u16> = text.encode_utf16().collect();
        let Some(mut found) = self.find_at_utf16(&units, text[..start].encode_utf16().count(), limits)? else {
            return Ok(None);
        };
        // from places in the UTF-16 text to places in the text, in one pass
        let mut places: Vec<&mut usize> = found.groups.iter_mut().flatten().flat_map(|range| [&mut range.start, &mut range.end]).collect();
        places.sort();
        let mut places = places.into_iter().peekable();
        let mut unit = 0;
        for (byte, c) in text.char_indices() {
            while let Some(place) = places.next_if(|place| **place <= unit) {
                *place = byte;
            }
            unit += c.len_utf16();
        }
        places.for_each(|place| *place = text.len());
        Ok(Some(found))
    }

    /// As [`find_at`](Regex::find_at), for UTF-16 text and with places in it.
    pub fn find_at_utf16(&self, text: &[u16], start: usize, limits: Limits) -> Result<Option<Match>, Error> {
        if start > text.len() {
            return Ok(None);
        }
        let region = Region::new(start..text.len()).transparent(true).anchoring(false);
        self.matches_utf16(text, region, limits)?.next().transpose()
    }

    /// All matches in a region of UTF-16 text, in order and without overlap. After one without text the search goes on at the next character. A region that isn't in the text is an error.
    pub fn matches_utf16<'a>(&'a self, text: &'a [u16], region: Region, limits: Limits) -> Result<Matches<'a>, Error> {
        Ok(Matches {
            start: region.range.start,
            matcher: Matcher::new(&self.program, &self.classes, text, &region, limits, false).map_err(failed)?,
            groups: &self.program.groups,
            only_here: false,
            last: None,
            reversed: Vec::new(),
            ended: false,
        })
    }

    /// Goes on with a search that was paused. The pattern and the text have to be the same ones, or the matches make no sense and it can panic.
    pub fn resume<'a>(&'a self, text: &'a [u16], paused: Paused) -> Matches<'a> {
        let Paused {
            state,
            start,
            only_here,
            last,
            reversed,
            ended,
        } = paused;
        Matches {
            matcher: Matcher::resume(&self.program, &self.classes, text, state),
            groups: &self.program.groups,
            start,
            only_here,
            last,
            reversed,
            ended,
        }
    }

    /// As [`matches_utf16`](Regex::matches_utf16), but only a match at the start of the region, and those that each begin where the one before ends.
    pub fn matches_at_start_utf16<'a>(&'a self, text: &'a [u16], region: Region, limits: Limits) -> Result<Matches<'a>, Error> {
        Ok(Matches {
            only_here: true,
            ..self.matches_utf16(text, region, limits)?
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each place where a match can begin reads to the end of the text again, but not part by part, which would take no steps.
    #[test]
    fn reading_to_the_end_again_is_little_work() {
        const LENGTH: usize = 60_000;
        for (pattern, text) in [(r".*\R!", "ab "), (r".*\b!", "aaa"), (r".*\B(?=!)", "a, ")] {
            let regex = Regex::new(pattern, Flags::NONE).unwrap();
            let text: Vec<u16> = text.repeat(LENGTH / 3).encode_utf16().collect();
            let mut matches = regex.matches_utf16(&text, Region::new(0..LENGTH), Limits::default()).unwrap();
            assert!(!matches.advance().unwrap());
            let loads = matches.matcher.loads();
            assert!((LENGTH..LENGTH * 12).contains(&loads), "{pattern}: {loads}");
        }
    }
}
