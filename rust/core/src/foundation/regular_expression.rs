/*!
NSRegularExpression and NSTextCheckingResult.

The matching is ICU's, from the module uregex, and a search goes on from match to match as Foundation's does. Everything here works on UTF-16, as NSString does, so a match can begin or end between the halves of a surrogate pair where the range of a search does.
*/

use std::borrow::Cow;
use std::ops::BitOr;
use std::sync::Arc;

use crate::uregex::{self, ErrorKind, Flags, Limits, Paused, Regex, Region};

use crate::foundation::eval::regex;
use crate::foundation::range::{known_bits, AskedRange, FoundationError, NSRange};

/// NSRegularExpressionOptions is how a pattern is read, and can be joined with `|`. The values are Apple's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NSRegularExpressionOptions(pub u64);

impl NSRegularExpressionOptions {
    /// `(?i)`
    pub const CASE_INSENSITIVE: Self = Self(1);
    /// `(?x)`: white space and comments after # aren't part of the pattern.
    pub const ALLOW_COMMENTS_AND_WHITESPACE: Self = Self(2);
    /// All of the pattern is text to look for.
    pub const IGNORE_METACHARACTERS: Self = Self(4);
    /// `(?s)`: `.` matches line breaks.
    pub const DOT_MATCHES_LINE_SEPARATORS: Self = Self(8);
    /// `(?m)`: `^` and `$` match at each line.
    pub const ANCHORS_MATCH_LINES: Self = Self(16);
    /// `(?d)`: only `\n` ends a line.
    pub const USE_UNIX_LINE_SEPARATORS: Self = Self(32);
    /// `(?w)`: `\b` finds the word boundaries of Unicode's UAX #29.
    pub const USE_UNICODE_WORD_BOUNDARIES: Self = Self(64);

    const KNOWN: u64 = 0x7f;

    // by the number of the bit
    const FLAGS: [Flags; 7] = [Flags::CASE_INSENSITIVE, Flags::COMMENTS, Flags::NONE, Flags::DOTALL, Flags::MULTILINE, Flags::UNIX_LINES, Flags::UWORD];

    fn flags(self) -> Flags {
        let set = Self::FLAGS.into_iter().enumerate().filter(|(bit, _)| self.0 >> bit & 1 == 1);
        set.fold(Flags::NONE, |flags, (_, flag)| flags | flag)
    }
}

impl BitOr for NSRegularExpressionOptions {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// NSMatchingOptions is how a string is searched, and can be joined with `|`. The values are Apple's. The two that report progress to a block aren't here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NSMatchingOptions(pub u64);

impl NSMatchingOptions {
    /// Only a match at the start of the range, and those that each begin where the one before ended.
    pub const ANCHORED: Self = Self(4);
    /// Look-aheads and `\b` see what is outside of the range. Lookbehinds always see what is before it.
    pub const WITH_TRANSPARENT_BOUNDS: Self = Self(8);
    /// `^` and `$` don't match at the ends of the range, but only at those of the string.
    pub const WITHOUT_ANCHORING_BOUNDS: Self = Self(16);

    const KNOWN: u64 = 4 | 8 | 16;

    fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

impl BitOr for NSMatchingOptions {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/*
How many steps the search of a string may take, and more for each unit of it: a string with a million short matches takes some millions, which is no reason to give up. A Mac has no limit.
*/
const STEPS: u64 = 20_000_000;
const STEPS_FOR_A_UNIT: u64 = 1_000;

/*
How much an answer can have, and more for each unit of the string: ranges of matches, or units that a template puts in. A pattern with a thousand groups and a template with a thousand $1 could otherwise turn a short request into gigabytes.
*/
const ANSWER: usize = 1 << 24;
const ANSWER_FOR_A_UNIT: usize = 8;

/**
NSRegularExpression is a pattern that can be searched for in strings, as Apple's class does it on macOS 27.3.

Positions and lengths are UTF-16 units. Without a range it is all of the string that is searched. Copying one is cheap, and it can be shared between threads.
*/
#[derive(Clone, Debug)]
pub struct NSRegularExpression {
    regex: Arc<Regex>,
    options: NSRegularExpressionOptions,
    // the pattern, where the one of regex is another
    plain: Option<Arc<str>>,
}

// isEqual: compares the pattern and the options.
impl PartialEq for NSRegularExpression {
    fn eq(&self, other: &Self) -> bool {
        self.options == other.options && self.pattern() == other.pattern()
    }
}

impl Eq for NSRegularExpression {}

impl NSRegularExpression {
    /// regular_expression_with_pattern is regularExpressionWithPattern:options:error:. An empty pattern is an error, as it is on a Mac.
    pub fn regular_expression_with_pattern(pattern: &str, options: NSRegularExpressionOptions) -> Result<NSRegularExpression, FoundationError> {
        NSRegularExpression::with_units(&pattern.encode_utf16().collect::<Vec<u16>>(), options)
    }

    /*
    with_units is the same for a pattern that can have half of a surrogate pair. Those aren't kept.

    Foundation doesn't use ICU's own option for a pattern without metacharacters. It escapes the pattern, which shows: with comments and white space allowed as well, "a b" matches ab.
    */
    pub(crate) fn with_units(pattern: &[u16], options: NSRegularExpressionOptions) -> Result<NSRegularExpression, FoundationError> {
        known_bits("options", options.0, NSRegularExpressionOptions::KNOWN)?;
        let invalid = |kind: ErrorKind| FoundationError::new("regex-invalid", vec![("error", kind.icu_name().to_string())]);
        if pattern.is_empty() {
            return Err(invalid(ErrorKind::IllegalArgument));
        }
        let plain = options.0 & NSRegularExpressionOptions::IGNORE_METACHARACTERS.0 != 0;
        let read = if plain { Cow::Owned(escaped(pattern, OPERATORS)) } else { Cow::Borrowed(pattern) };
        let compiled = match String::from_utf16(&read) {
            Ok(read) => regex(uregex::ICU_VERSION, &read, options.flags()),
            Err(_) => Regex::from_utf16(&read, options.flags() | Flags::APPLE_CHARACTERS).map(Arc::new),
        };
        Ok(NSRegularExpression {
            regex: compiled.map_err(|e| invalid(e.kind))?,
            options,
            plain: plain.then(|| String::from_utf16_lossy(pattern).into()),
        })
    }

    pub fn pattern(&self) -> &str {
        self.plain.as_deref().unwrap_or(self.regex.pattern())
    }

    pub fn options(&self) -> NSRegularExpressionOptions {
        self.options
    }

    pub fn number_of_capture_groups(&self) -> usize {
        self.regex.group_count()
    }

    /// group_names gives the names of the groups that have one, with their numbers. NSRegularExpression doesn't have this.
    pub fn group_names(&self) -> impl Iterator<Item = (&str, usize)> {
        self.regex.group_names()
    }

    /// matches_in_string is matchesInString:options:range:, all of the matches in order.
    pub fn matches_in_string(&self, string: &str, options: NSMatchingOptions, range: Option<NSRange>) -> Result<Vec<NSTextCheckingResult>, FoundationError> {
        self.results(string, options, range, usize::MAX)
    }

    /**
    first_match_in_string is firstMatchInString:options:range:.

    Each call converts the whole string to UTF-16. To go from one match to the next, use [`enumerate_matches_in_string`](NSRegularExpression::enumerate_matches_in_string), which does that once, and not this with a range that moves.
    */
    pub fn first_match_in_string(&self, string: &str, options: NSMatchingOptions, range: Option<NSRange>) -> Result<Option<NSTextCheckingResult>, FoundationError> {
        Ok(self.results(string, options, range, 1)?.pop())
    }

    /**
    enumerate_matches_in_string is enumerateMatchesInString:options:range:usingBlock: as an iterator. It looks for a match when you ask for it, so you can stop early.

    ```
    use moof::foundation::{NSMatchingOptions, NSRegularExpression, NSRegularExpressionOptions};

    let word = NSRegularExpression::regular_expression_with_pattern(r"\w+", NSRegularExpressionOptions::default())?;
    for found in word.enumerate_matches_in_string("one two three", NSMatchingOptions::default(), None)? {
        let range = found?.range();
        if range.length > 3 {
            assert_eq!(range.location, 8);
        }
    }
    # Ok::<(), moof::foundation::FoundationError>(())
    ```
    */
    pub fn enumerate_matches_in_string(&self, string: &str, options: NSMatchingOptions, range: Option<NSRange>) -> Result<Matches, FoundationError> {
        let string: Vec<u16> = string.encode_utf16().collect();
        let paused = self.start(&string, options, range.map(AskedRange::from))?.pause();
        Ok(Matches {
            regular_expression: self.clone(),
            left: Answer::new(&string),
            string,
            paused: Some(paused),
        })
    }

    /// range_of_first_match_in_string is rangeOfFirstMatchInString:options:range:, which is [`NSRange::NOT_FOUND`] if there is none.
    pub fn range_of_first_match_in_string(&self, string: &str, options: NSMatchingOptions, range: Option<NSRange>) -> Result<NSRange, FoundationError> {
        Ok(self.first_match_in_string(string, options, range)?.map_or(NSRange::NOT_FOUND, |found| found.range()))
    }

    /// number_of_matches_in_string is numberOfMatchesInString:options:range:.
    pub fn number_of_matches_in_string(&self, string: &str, options: NSMatchingOptions, range: Option<NSRange>) -> Result<usize, FoundationError> {
        let string: Vec<u16> = string.encode_utf16().collect();
        self.search(&string, options, range.map(AskedRange::from), usize::MAX, |_| Ok(()))
    }

    /**
    string_by_replacing_matches_in_string is stringByReplacingMatchesInString:options:range:withTemplate:.

    In the template `$1` is what group 1 matched and `$0` the whole match, and a backslash takes away the meaning of the character after it. Names of groups don't mean anything there. What is outside of the range stays in the string.

    A range that begins or ends within a surrogate pair can leave half of it in the answer, which a Rust string can't have, and that is an error.
    */
    pub fn string_by_replacing_matches_in_string(&self, string: &str, options: NSMatchingOptions, range: Option<NSRange>, template: &str) -> Result<String, FoundationError> {
        let [string, template] = [string, template].map(|s| s.encode_utf16().collect::<Vec<u16>>());
        whole(self.replaced(&string, options, range.map(AskedRange::from), &template)?.0)
    }

    /**
    replacement_string_for_result is replacementStringForResult:inString:offset:template:, what the template gives for one match. offset is added to the locations of the match, for a string that has changed since.

    A group that isn't in the string is an error, but only if the template has it.
    */
    pub fn replacement_string_for_result(&self, result: &NSTextCheckingResult, string: &str, offset: isize, template: &str) -> Result<String, FoundationError> {
        let [string, template] = [string, template].map(|s| s.encode_utf16().collect::<Vec<u16>>());
        let ranges: Vec<AskedRange> = result.ranges.iter().map(|range| (*range).into()).collect();
        whole(replacement(&ranges, &string, offset as i64, &template)?)
    }

    /// escaped_pattern_for_string is escapedPatternForString:, a pattern that matches the string itself.
    pub fn escaped_pattern_for_string(string: &str) -> String {
        escaped_text(string, OPERATORS)
    }

    /// escaped_template_for_string is escapedTemplateForString:, a template that puts in the string itself.
    pub fn escaped_template_for_string(string: &str) -> String {
        escaped_text(string, TEMPLATE_OPERATORS)
    }

    fn results(&self, string: &str, options: NSMatchingOptions, range: Option<NSRange>, most: usize) -> Result<Vec<NSTextCheckingResult>, FoundationError> {
        let string: Vec<u16> = string.encode_utf16().collect();
        let range = range.map(AskedRange::from);
        let mut results = Vec::new();
        self.found(&string, options, range, most, |ranges| {
            results.push(NSTextCheckingResult {
                ranges: ranges.to_vec(),
                regular_expression: self.clone(),
            })
        })?;
        Ok(results)
    }

    // found gives the ranges of each match, up to the most that are wanted.
    pub(crate) fn found(&self, string: &[u16], options: NSMatchingOptions, range: Option<AskedRange>, most: usize, mut each: impl FnMut(&[NSRange])) -> Result<usize, FoundationError> {
        let mut left = Answer::new(string);
        let mut ranges = Vec::new();
        self.search(string, options, range, most, |found| {
            left.takes(self.number_of_capture_groups() + 1)?;
            ranges.clear();
            ranges.extend(self.ranges(found));
            each(&ranges);
            Ok(())
        })
    }

    fn ranges<'a>(&self, found: &'a uregex::Matches) -> impl Iterator<Item = NSRange> + 'a {
        (0..=self.number_of_capture_groups()).map(|group| found.group(group).map_or(NSRange::NOT_FOUND, |range| NSRange::new(range.start, range.len())))
    }

    // start begins a search.
    fn start<'a>(&'a self, string: &'a [u16], options: NSMatchingOptions, range: Option<AskedRange>) -> Result<uregex::Matches<'a>, FoundationError> {
        known_bits("matchingOptions", options.0, NSMatchingOptions::KNOWN)?;
        let region = Region::new(AskedRange::within(range, string.len())?)
            .transparent(options.has(NSMatchingOptions::WITH_TRANSPARENT_BOUNDS))
            .anchoring(!options.has(NSMatchingOptions::WITHOUT_ANCHORING_BOUNDS));
        let limits = Limits::default().steps(STEPS + STEPS_FOR_A_UNIT * string.len() as u64);
        let search = if options.has(NSMatchingOptions::ANCHORED) {
            Regex::matches_at_start_utf16
        } else {
            Regex::matches_utf16
        };
        search(&self.regex, string, region, limits).map_err(given_up)
    }

    // search goes through the matches, up to the most that are wanted, and says how many there were.
    pub(crate) fn search(
        &self,
        string: &[u16],
        options: NSMatchingOptions,
        range: Option<AskedRange>,
        most: usize,
        mut each: impl FnMut(&uregex::Matches) -> Result<(), FoundationError>,
    ) -> Result<usize, FoundationError> {
        let mut matches = self.start(string, options, range)?;
        let mut count = 0;
        while count < most && matches.advance().map_err(given_up)? {
            each(&matches)?;
            count += 1;
        }
        Ok(count)
    }

    pub(crate) fn replaced(&self, string: &[u16], options: NSMatchingOptions, range: Option<AskedRange>, template: &[u16]) -> Result<(Vec<u16>, usize), FoundationError> {
        let template = Template::read(template, self.number_of_capture_groups() + 1);
        let mut left = Answer::new(string);
        let mut out = Vec::with_capacity(string.len());
        let mut done = 0;
        let count = self.search(string, options, range, usize::MAX, |found| {
            // a match that ends before it starts is at NSNotFound, and a Mac raises an exception for that range
            let not_found = AskedRange { location: i64::MAX.into(), length: 0 };
            let all = found.group(0).ok_or_else(|| not_found.outside(string.len()))?;
            out.extend_from_slice(string.get(done..all.start).unwrap_or_default());
            done = all.end;
            for piece in &template.0 {
                let text = match piece {
                    Piece::Text(text) => text,
                    Piece::Group(group) => found.group(*group).map_or(&[][..], |range| &string[range]),
                };
                left.takes(1 + text.len())?;
                out.extend_from_slice(text);
            }
            Ok(())
        })?;
        out.extend_from_slice(&string[done..]);
        Ok((out, count))
    }
}

/// Matches is the matches of a search, one after the other, from [`NSRegularExpression::enumerate_matches_in_string`]. After an error there are no more.
#[derive(Debug)]
pub struct Matches {
    regular_expression: NSRegularExpression,
    string: Vec<u16>,
    left: Answer,
    // where the search is, until it has ended
    paused: Option<Paused>,
}

impl Iterator for Matches {
    type Item = Result<NSTextCheckingResult, FoundationError>;

    fn next(&mut self) -> Option<Self::Item> {
        let regex = &self.regular_expression;
        let mut matches = regex.regex.resume(&self.string, self.paused.take()?);
        let found = matches
            .advance()
            .map_err(given_up)
            .and_then(|found| if found { self.left.takes(regex.number_of_capture_groups() + 1).map(|()| true) } else { Ok(false) });
        match found {
            Ok(false) => None,
            Err(e) => Some(Err(e)),
            Ok(true) => {
                let result = NSTextCheckingResult {
                    ranges: regex.ranges(&matches).collect(),
                    regular_expression: regex.clone(),
                };
                self.paused = Some(matches.pause());
                Some(Ok(result))
            }
        }
    }
}

// Why a search ended without an answer.
#[cold]
fn given_up(e: uregex::Error) -> FoundationError {
    let code = match e.kind {
        ErrorKind::TimeOut => "regex-too-slow",
        ErrorKind::StackOverflow => "regex-stack-overflow",
        _ => "regex-answer-too-large",
    };
    FoundationError::new(code, Vec::new())
}

// How much room an answer has left.
#[derive(Debug)]
struct Answer(usize);

impl Answer {
    fn new(string: &[u16]) -> Answer {
        Answer(ANSWER.saturating_add(string.len().saturating_mul(ANSWER_FOR_A_UNIT)))
    }

    fn takes(&mut self, count: usize) -> Result<(), FoundationError> {
        self.0 = self.0.checked_sub(count).ok_or_else(|| FoundationError::new("regex-answer-too-large", Vec::new()))?;
        Ok(())
    }
}

fn whole(units: Vec<u16>) -> Result<String, FoundationError> {
    String::from_utf16(&units).map_err(|_| FoundationError::new("string-half-pair", Vec::new()))
}

enum Piece {
    Text(Vec<u16>),
    Group(usize),
}

// A template that has been read: text, and groups that are put in. One that doesn't exist puts in nothing, and is left out.
struct Template(Vec<Piece>);

impl Template {
    /*
    Reads a template for matches with so many ranges.

    A number has at most as many digits as that number has, so with nine groups or fewer $10 is group 1 and a 0. A $ without a digit after it is a $, and a backslash at the end is nothing.

    A backslash takes one unit after it, which can be half of a surrogate pair, and such a half takes the unit after it for its other half (see plain). So \\😀$1 is 😀$1, and nothing is put in.
    */
    fn read(template: &[u16], ranges: usize) -> Template {
        let most = (ranges.max(2) - 1).ilog10() as usize + 1;
        let mut pieces = Vec::new();
        let mut text = Vec::new();
        let mut at = 0;
        while let Some(&unit) = template.get(at) {
            if plain(unit) {
                text.extend(template[at..].iter().take(2));
                at += 2;
                continue;
            }
            at += 1;
            if unit == u16::from(b'\\') {
                text.extend(template.get(at));
                at += 1;
                continue;
            }
            let digits = template[at..].iter().take(most).take_while(|&&unit| (0x30..=0x39).contains(&unit));
            let (count, number) = digits.fold((0, 0), |(count, number), &unit| (count + 1, number * 10 + usize::from(unit) - 0x30));
            if unit != u16::from(b'$') || count == 0 {
                text.push(unit);
                continue;
            }
            at += count;
            if number < ranges {
                if !text.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut text)));
                }
                pieces.push(Piece::Group(number));
            }
        }
        if !text.is_empty() {
            pieces.push(Piece::Text(text));
        }
        Template(pieces)
    }
}

// replacement is what a template gives for one match.
pub(crate) fn replacement(ranges: &[AskedRange], string: &[u16], offset: i64, template: &[u16]) -> Result<Vec<u16>, FoundationError> {
    let mut left = Answer::new(string);
    let mut out = Vec::new();
    for piece in Template::read(template, ranges.len()).0 {
        let text = match &piece {
            Piece::Text(text) => &text[..],
            Piece::Group(group) => {
                let AskedRange { location, length } = ranges[*group];
                if length == 0 {
                    continue;
                }
                let moved = AskedRange {
                    location: location.saturating_add(offset.into()),
                    length,
                };
                &string[AskedRange::within(Some(moved), string.len())?]
            }
        };
        left.takes(1 + text.len())?;
        out.extend_from_slice(text);
    }
    Ok(out)
}

// Whether Foundation takes this unit and the one after it for a surrogate pair, whatever the other is. So neither has a meaning in a template, or is escaped.
fn plain(unit: u16) -> bool {
    (0xd800..0xe000).contains(&unit)
}

/// OPERATORS is what escapedPatternForString: puts a backslash before, which a ] isn't, and TEMPLATE_OPERATORS the same for escapedTemplateForString:.
pub(crate) const OPERATORS: &[u8] = b"$()*+./?[\\^{|}";
pub(crate) const TEMPLATE_OPERATORS: &[u8] = b"$\\";

pub(crate) fn escaped(string: &[u16], operators: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(string.len());
    let mut rest = string;
    while let Some((&unit, after)) = rest.split_first() {
        let count = if plain(unit) { rest.len().min(2) } else { 1 };
        if operators.iter().any(|&operator| unit == u16::from(operator)) {
            out.push(b'\\'.into());
        }
        out.extend_from_slice(&rest[..count]);
        rest = &after[count - 1..];
    }
    out
}

fn escaped_text(string: &str, operators: &[u8]) -> String {
    let units: Vec<u16> = string.encode_utf16().collect();
    // a backslash is never put between the halves of a pair
    String::from_utf16_lossy(&escaped(&units, operators))
}

/**
NSTextCheckingResult is one match: the range of all of it and those of its groups. It is only of the kind that NSRegularExpression makes.
*/
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NSTextCheckingResult {
    // the first is the whole match, and there is always one
    ranges: Vec<NSRange>,
    regular_expression: NSRegularExpression,
}

impl NSTextCheckingResult {
    /// regular_expression_checking_result_with_ranges is regularExpressionCheckingResultWithRanges:count:regularExpression:. It is None without a range.
    pub fn regular_expression_checking_result_with_ranges(ranges: &[NSRange], regular_expression: &NSRegularExpression) -> Option<NSTextCheckingResult> {
        (!ranges.is_empty()).then(|| NSTextCheckingResult {
            ranges: ranges.to_vec(),
            regular_expression: regular_expression.clone(),
        })
    }

    /// range is that of the whole match.
    pub fn range(&self) -> NSRange {
        self.ranges[0]
    }

    pub fn number_of_ranges(&self) -> usize {
        self.ranges.len()
    }

    /// range_at_index is rangeAtIndex:, the range of a group, or of the whole match for 0. It is [`NSRange::NOT_FOUND`] for a group that took no part in the match, and None for one that doesn't exist, where a Mac raises an exception.
    pub fn range_at_index(&self, index: usize) -> Option<NSRange> {
        self.ranges.get(index).copied()
    }

    /// range_with_name is rangeWithName:, the range of a group with a name. It is [`NSRange::NOT_FOUND`] if there is no such group, or if it took no part in the match.
    pub fn range_with_name(&self, name: &str) -> NSRange {
        let mut names = self.regular_expression.group_names();
        let number = names.find(|(known, _)| *known == name).map(|(_, number)| number);
        number.and_then(|number| self.range_at_index(number)).unwrap_or(NSRange::NOT_FOUND)
    }

    pub fn regular_expression(&self) -> &NSRegularExpression {
        &self.regular_expression
    }

    /// result_by_adjusting_ranges_with_offset is resultByAdjustingRangesWithOffset:, with the offset added to every range but those that aren't there. It is None if one would begin before 0, where a Mac raises an exception.
    pub fn result_by_adjusting_ranges_with_offset(&self, offset: isize) -> Option<NSTextCheckingResult> {
        let moved = |range: &NSRange| match range {
            NSRange { location, .. } if *location == NSRange::NOT_FOUND.location => Some(*range),
            NSRange { location, length } => Some(NSRange::new(location.checked_add_signed(offset)?, *length)),
        };
        Some(NSTextCheckingResult {
            ranges: self.ranges.iter().map(moved).collect::<Option<_>>()?,
            regular_expression: self.regular_expression.clone(),
        })
    }
}
