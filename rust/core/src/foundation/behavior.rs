/*!
How each recorded release's NSPredicate differs from the newest: one switch per entry of spec/foundation/nspredicate/apple-version-differences.yml, named by the entry's id, with the entry's about as its doc comment.

A switch is on for the recorded releases the entry's builds name. The evaluator consults it (eval.rs). Where the entry pins its rule down only for the predicates recorded, the switch is unconfirmed: a predicate it decides on an affected release gets the warning release-rule-unconfirmed, naming the id.
*/

use crate::foundation::folding::Unicode;

/// Switch is one difference of a release from the newest.
pub(crate) struct Switch {
    pub id: &'static str,
    /// the releases it is on: ranges of recorded macOS versions, both ends included
    on: &'static [([u32; 3], [u32; 3])],
    /// whether the rule is a guess beyond the recorded predicates
    pub unconfirmed: bool,
}

impl Switch {
    /// on says whether the switch is on for a release, by its version as Release::version gives it.
    pub fn on(&self, version: [u32; 3]) -> bool {
        // every comparison asks for several, and none is on after 27.0.1, so its predicates needn't look at the ranges
        version <= V27_0 && self.on.iter().any(|(lo, hi)| *lo <= version && version <= *hi)
    }
}

// released_before_27 is the ranges of a switch. It doesn't compile with one that goes on to 27: that one is written without this function, and has to end with 27.0.1.
const fn released_before_27(ranges: &'static [([u32; 3], [u32; 3])]) -> &'static [([u32; 3], [u32; 3])] {
    let mut i = 0;
    while i < ranges.len() {
        assert!(ranges[i].1[0] < 27, "a range of released_before_27 goes on to 27");
        i += 1;
    }
    ranges
}

const V10_4: [u32; 3] = [10, 4, 11];
const V10_5: [u32; 3] = [10, 5, 8];
const V10_6: [u32; 3] = [10, 6, 8];
const V10_7: [u32; 3] = [10, 7, 5];
const V10_8: [u32; 3] = [10, 8, 5];
const V10_9: [u32; 3] = [10, 9, 5];
const V10_10: [u32; 3] = [10, 10, 5];
const V10_11: [u32; 3] = [10, 11, 6];
const V10_12: [u32; 3] = [10, 12, 6];
const V10_13: [u32; 3] = [10, 13, 6];
const V10_14: [u32; 3] = [10, 14, 6];
const V10_15: [u32; 3] = [10, 15, 8];
const V12: [u32; 3] = [12, 7, 6];
const V13: [u32; 3] = [13, 7, 4];
const V14: [u32; 3] = [14, 8, 7];
const V27_0: [u32; 3] = [27, 0, 1];

// Comparison options and string functions arrive in Mac OS X 10.6 (Foundation 751).

/// 'comparison options ([c], [d], [cd], [n], [x], [ c ]) on ==, !=, <, <=, > and >= parse only from 10.6: 10.4.11 and 10.5.8 can't parse a predicate that has one there, while options on BEGINSWITH, CONTAINS, ENDSWITH, LIKE, MATCHES and IN already parse'
pub(crate) const COMPARISON_OPTIONS: Switch = Switch {
    id: "comparison-options-c-d-cd-n-x-c-parse",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'uppercase:, lowercase:, the bitwise functions (bitwiseAnd:with:, bitwiseOr:with:, bitwiseXor:with:, leftshift:by:, rightshift:by:, onesComplement:) and noindex: parse only from 10.6'
pub(crate) const STRING_AND_BITWISE_FUNCTIONS: Switch = Switch {
    id: "uppercase-lowercase-the-bitwise",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'TERNARY(predicate, a, b) parses only from 10.6: up to 10.5.8, TERNARY is a key like any other, in any case'
pub(crate) const TERNARY: Switch = Switch {
    id: "ternary-parses-only-from-10-6",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'distinct: parses only from 10.7 (and raises when evaluated in memory on every release that parses it)'
pub(crate) const DISTINCT: Switch = Switch {
    id: "distinct-parses-only-from-10-7-and",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: false,
};

/// 'length: parses only from 10.11'
pub(crate) const LENGTH: Switch = Switch {
    id: "length-parses-only-from-a-release",
    on: released_before_27(&[(V10_4, V10_10)]),
    unconfirmed: false,
};

/// 'FUNCTION parses only from 10.5'
pub(crate) const FUNCTION: Switch = Switch {
    id: "function-parses-only-from-10-5",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'the string escapes \u and \U (and so a lone surrogate) work as now only from 10.6: before, one ends the string, so ''a\u0041b'' is ''a'', while \x and octal escapes already work on 10.4.11 and 10.5.8'
pub(crate) const STRING_ESCAPES: Switch = Switch {
    id: "string-escapes-x-u-u-and-octal-and-a",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'BEGINSWITH, ENDSWITH, CONTAINS and IN find a part of a character on 10.4 and 10.5 ('é' BEGINSWITH 'e' is true), and with [d] ignore case too. What ENDSWITH finds begins, at the latest, where the last part as long in UTF-16 units would, marks that follow each other aren't divided, and a zero width non-joiner and a variation selector are left out'
///
/// folding::finds goes by the version of Unicode.
#[allow(dead_code)]
pub(crate) const PARTS_OF_CHARACTERS: Switch = Switch {
    id: "10-4-and-10-5-find-parts-of-characters",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

// Mac OS X 10.4 (Foundation 567), whose only evaluation path is -predicateWithSubstitutionVariables: then -evaluateWithObject: (it has no -evaluateWithObject:substitutionVariables:).

/// '10.4 SUBQUERY substitution limit: 10.4 substitutes the variables before it evaluates, so a variable that isn't passed in raises "Can't get value for ... in bindings" even in a clause it wouldn't reach, and a SUBQUERY whose collection reads a variable that is passed in raises when it is evaluated (one over a constant collection works, or over one that reads the variable of a SUBQUERY around it)'
pub(crate) const SUBSTITUTES_FIRST: Switch = Switch {
    id: "10-4-subquery-substitution-limit-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'up to 10.6.8, predicateWithSubstitutionVariables: leaves every variable in a SUBQUERY as it is, in its collection and in its predicate'
///
/// So evaluating what it gives raises on 10.4, which can't be given variables then, and takes the variables again on 10.5 and 10.6.
pub(crate) const SUBQUERY_KEEPS_VARIABLES: Switch = Switch {
    id: "subquery-keeps-variables",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: false,
};

/// '10.4 raises for a key read from nil, be it the object, a key's value or a nil that is written, where newer releases read nil. The nil of a variable is NSNull, from which it reads nil too'
pub(crate) const KEY_PATH_ON_NIL: Switch = Switch {
    id: "10-4-raises-for-a-key-path-on-a-nil",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 raises for ANY, ALL, NONE or SOME on a nil (NSNull) operand, where newer releases answer'
pub(crate) const QUALIFIER_ON_NIL: Switch = Switch {
    id: "10-4-raises-for-any-all-none-or-some-on",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 can't match an empty pattern, or a number, with LIKE or MATCHES'
pub(crate) const EMPTY_PATTERN: Switch = Switch {
    id: "10-4-cant-match-an-empty-pattern-or-a",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 raises for BETWEEN with anything but an array on the right, whatever is on the left'
pub(crate) const BETWEEN_NULL: Switch = Switch {
    id: "10-4-raises-for-between-null",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 reads x BETWEEN y as x >= y[FIRST] AND x <= y[LAST]: the bounds have to be in order, there can be one or more than two, and nothing is within NULL'
pub(crate) const BETWEEN_LOOSE: Switch = Switch {
    id: "10-4-answers-between-with-a-null-bound",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 orders non-ASCII strings by their UTF-16 code units'
pub(crate) const ORDERS_NON_ASCII: Switch = Switch {
    id: "10-4-orders-non-ascii-strings",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 orders non-ASCII strings by their UTF-16 code units'
///
/// The same rule as ORDERS_NON_ASCII.
#[allow(dead_code)]
pub(crate) const ORDERS_NON_ASCII_2: Switch = Switch {
    id: "10-4-orders-non-ascii-strings-2",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 min: and max: look only at every other item, from the first on, so max:({1, 5, 2}) is 2'
pub(crate) const EVERY_OTHER_ITEM: Switch = Switch {
    id: "10-4-max-doesnt-give-the-largest-item",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 casts the nil of a variable to the string <null>, NSNull's description'
pub(crate) const CAST_NIL_TO_STRING: Switch = Switch {
    id: "10-4-casts-nil-to-a-string-that-isnt-nil",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

// Mac OS X 10.5.8 (Foundation 677, x86_64).

/// '10.5.8 segfaults on arithmetic over substituted variables (and over a dashed key path, which parses as subtraction): the recorder crashed with SIGSEGV where newer releases raise'
///
/// Only a number, or a nil, that is asked first for its number type gets that far: anything else raises. The right side is asked first for -, and the left one otherwise.
pub(crate) const ARITHMETIC_CRASHES: Switch = Switch {
    id: "10-5-8-segfaults-on-arithmetic-over",
    on: released_before_27(&[(V10_5, V10_5)]),
    unconfirmed: false,
};

/// 'a function with no argument (count:(), sum:(), min:(), sqrt:() and others) crashes the x86_64 recorder on 10.5.8, 10.6.8, 10.8.5 and 10.10.5 to 10.12.6, where 10.7.5, 10.9.5 and newer raise'
pub(crate) const COUNT_SUM_CRASH: Switch = Switch {
    id: "count-and-sum-with-no-argument-crash-the",
    on: released_before_27(&[(V10_5, V10_6), (V10_8, V10_8), (V10_10, V10_12)]),
    unconfirmed: false,
};

// Mac OS X 10.4 to 10.9.

/// 'a hexadecimal literal past 64 bits is the greatest unsigned 64-bit integer up to 10.12.6, where newer releases read 0'
///
/// This library has no unsigned integers, and reads it as 2 ** 64.
pub(crate) const HEX_PAST_64_BITS: Switch = Switch {
    id: "a-hexadecimal-literal-past-64-bits",
    on: released_before_27(&[(V10_4, V10_12)]),
    unconfirmed: false,
};

/// '-9223372036854775808 is -9223372036854775807 up to 10.12.6, as the number without its minus sign is the greatest that fits'
pub(crate) const LEAST_INTEGER: Switch = Switch {
    id: "the-least-integer-up-to-10-12",
    on: released_before_27(&[(V10_4, V10_12)]),
    unconfirmed: false,
};

/// 'from 10.5.8 to 10.10.5 nil is 0 as the base of a power and as the argument of sqrt:, log:, ln:, exp:, floor:, ceiling: and trunc:, which raise for it on 10.4.11 and from 10.11.6'
pub(crate) const NIL_POWER: Switch = Switch {
    id: "nil-2-is-false-on-10-5-8-to-10-9-5-and",
    on: released_before_27(&[(V10_5, V10_10)]),
    unconfirmed: false,
};

/// 'arithmetic with a date (a date and a number of seconds, or two dates) raises up to 12.7.6, and works from 13.7.4'
pub(crate) const DATE_ARITHMETIC: Switch = Switch {
    id: "arithmetic-with-a-date-raises-up-to-10-9",
    on: released_before_27(&[(V10_4, V12)]),
    unconfirmed: false,
};

/// 'a date's description has the form 2001-01-01 00:00:00 +0000 only from 10.7'
///
/// Unconfirmed: the older one is in the Mac's time zone, as 2000-12-31 16:00:00 -0800, which this library can't know. It writes 2001-01-01 00:00:00 GMT, which no Mac does, so that a comparison with a text is false as it is on most of them.
pub(crate) const DATE_DESCRIPTION: Switch = Switch {
    id: "a-dates-description-has-the-form-2001-01",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: true,
};

// macOS 13.7.4 (22H420).

/// 'up to 13.7.4, CAST refuses a value that is of the class already: a number or boolean to NSNumber, and a date to NSDate. A constant one is refused while the predicate is parsed, any other when it is evaluated'
pub(crate) const NUMBER_CAST: Switch = Switch {
    id: "cast-to-nsnumber-13-7-4-doesnt-cast-a",
    on: released_before_27(&[(V10_4, V13)]),
    unconfirmed: false,
};

/// 'up to 13.7.4, CAST refuses a value that is of the class already: a number or boolean to NSNumber, and a date to NSDate. A constant one is refused while the predicate is parsed, any other when it is evaluated'
///
/// The same rule as NUMBER_CAST, which is the switch consulted.
#[allow(dead_code)]
pub(crate) const NUMBER_CAST_2: Switch = Switch {
    id: "cast-to-nsnumber-13-7-4-doesnt-cast-a-2",
    on: released_before_27(&[(V13, V13)]),
    unconfirmed: false,
};

/// 'up to 13.7.4, CAST refuses a value that is of the class already: a number or boolean to NSNumber, and a date to NSDate. A constant one is refused while the predicate is parsed, any other when it is evaluated'
///
/// The same rule as NUMBER_CAST, which is the switch consulted.
#[allow(dead_code)]
pub(crate) const NUMBER_CAST_3: Switch = Switch {
    id: "cast-to-nsnumber-13-7-4-doesnt-cast-a-3",
    on: released_before_27(&[(V13, V13)]),
    unconfirmed: false,
};

// macOS 12.7.6 (21H1320).

/// 'from 10.10.5 to 12.7.6, <, <=, >, >= and BETWEEN order text against a whole number or a date, where older and newer releases raise: any text is above a date and a whole number, but below a negative one. A real number or a boolean raises there too'
pub(crate) const STRING_NUMBER_ORDER: Switch = Switch {
    id: "string-vs-number-ordering-12-7-6-returns",
    on: released_before_27(&[(V10_10, V12)]),
    unconfirmed: false,
};

/// 'from 10.10.5 to 12.7.6, <, <=, >, >= and BETWEEN order text against a whole number or a date, where older and newer releases raise: any text is above a date and a whole number, but below a negative one. A real number or a boolean raises there too'
///
/// The same rule as STRING_NUMBER_ORDER, consulted with it.
#[allow(dead_code)]
pub(crate) const STRING_NUMBER_ORDER_2: Switch = Switch {
    id: "string-vs-number-ordering-12-7-6-returns-2",
    on: released_before_27(&[(V10_10, V12)]),
    unconfirmed: false,
};

// Operators with values of each type, and regular expressions.

/// 'from 10.6.8 to 10.14.6, ==, !=, <, <=, > and >= with [c], [d] or [n] raise for text on the left and a value that isn't text or nil on the right, where newer releases compare them as without the option'
pub(crate) const OPTIONS_NEED_TEXT: Switch = Switch {
    id: "comparison-options-need-text",
    on: released_before_27(&[(V10_6, V10_14)]),
    unconfirmed: false,
};

/// 'LIKE[n] and MATCHES[n] raise on 10.6.8'
pub(crate) const NORMALIZED_MATCH_RAISES: Switch = Switch {
    id: "like-and-matches-with-n-raise-on-10-6-8",
    on: released_before_27(&[(V10_6, V10_6)]),
    unconfirmed: false,
};

/// '10.4 and 10.5 ignore the option [n]'
pub(crate) const NORMALIZED_IGNORED: Switch = Switch {
    id: "10-4-and-10-5-ignore-the-option-n",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'up to 10.10.5, text is read as a number (its doubleValue) as the base of a power and as the argument of sqrt:, log:, ln:, exp:, floor:, ceiling: and trunc:, which raise for it from 10.11.6'
pub(crate) const TEXT_AS_NUMBER: Switch = Switch {
    id: "functions-and-powers-read-text-up-to-10-10",
    on: released_before_27(&[(V10_4, V10_10)]),
    unconfirmed: false,
};

/// 'up to 10.13.6, a pattern of LIKE or MATCHES that isn't valid in its compatibility composition raises ('（' LIKE '（', and [é-ſ], which becomes [é-s]), where newer releases take it in its canonical composition'
pub(crate) const CANONICAL_PATTERNS: Switch = Switch {
    id: "patterns-invalid-once-composed-raise-up-to-10-13",
    on: released_before_27(&[(V10_4, V10_13)]),
    unconfirmed: false,
};

/// 'up to 10.11.6, a full-width operator in a pattern of MATCHES[c], MATCHES[d] and the same of LIKE is the operator it is composed to (．is any character), where newer releases take it as itself'
pub(crate) const FULL_WIDTH_OPERATORS: Switch = Switch {
    id: "full-width-operators-with-c-or-d-up-to-10-11",
    on: released_before_27(&[(V10_4, V10_11)]),
    unconfirmed: false,
};

/// 'on 10.4 and 10.5, MATCHES and LIKE compose a syllable of Hangul from any letters that become its parts, so ㄱ and ᅡ are 가, and 가 and ᆨ are 각; newer releases only do for letters that are its parts as they are written'
pub(crate) const HANGUL_COMPOSED: Switch = Switch {
    id: "hangul-composed-from-other-letters-on-10-4-and-10-5",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'on 10.4, . in a pattern of MATCHES and * and ? in one of LIKE don't match a line break'
pub(crate) const DOT_AND_LINE_BREAKS: Switch = Switch {
    id: "10-4-dot-doesnt-match-a-line-break",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 reads x CONTAINS y as y IN x, so ANY, ALL, NONE and SOME go through the items of y'
pub(crate) const QUALIFIED_CONTAINS: Switch = Switch {
    id: "10-4-any-contains-qualifies-the-right-side",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'ANY, ALL, NONE and SOME with BETWEEN, and BETWEEN {}, don't parse on 10.4'
pub(crate) const BETWEEN_PARSES: Switch = Switch {
    id: "10-4-any-between-and-between-nothing-dont-parse",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// '10.4 has no boolValue, integerValue or longLongValue of text, and no integerValue or unsignedIntegerValue of a number'
pub(crate) const NUMBER_PROPERTIES: Switch = Switch {
    id: "10-4-has-no-integervalue-or-boolvalue",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'on 10.4 a nil that is written in the predicate or that a key path or an index gives isn't the NSNull that a variable's nil is: + - * and / crash on it, ** reads it as 0, and it casts to a nil string'
pub(crate) const WRITTEN_NIL: Switch = Switch {
    id: "10-4-a-nil-that-isnt-a-variables-isnt-nsnull",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'up to 10.6.8, boolValue is a number, 0 or 1, which can be added to, where newer releases have a boolean, which can't'
pub(crate) const BOOL_VALUE: Switch = Switch {
    id: "boolvalue-is-a-number-up-to-10-6",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: false,
};

/// 'distanceToLocation:fromLocation: parses from 10.9.5 on'
pub(crate) const DISTANCE: Switch = Switch {
    id: "distancetolocation-parses-from-10-9",
    on: released_before_27(&[(V10_4, V10_8)]),
    unconfirmed: false,
};

/// 'canonical: parses from 10.15.8 on'
pub(crate) const CANONICAL: Switch = Switch {
    id: "canonical-parses-from-10-15",
    on: released_before_27(&[(V10_4, V10_14)]),
    unconfirmed: false,
};

/// 'up to 27.0.1, which the others are compared with, the answer of canonical: has as many UTF-16 units as its argument: it is cut off, or has what was at the end of the buffer after it; 27.3 gives the whole answer and nothing after it'
pub(crate) const CANONICAL_KEEPS_LENGTH: Switch = Switch {
    id: "canonical-keeps-the-length-up-to-27-0",
    on: &[(V10_15, V27_0)],
    unconfirmed: false,
};

/// 'up to 12.7.6, on Intel, randomn: of 0, nil or a fraction below 1 ends the process with a division by zero, where 14.8.7 and newer give any number; on 10.4 a multiple of 2^32 does too, as it only looks at 32 bits'
pub(crate) const RANDOMN_OF_ZERO: Switch = Switch {
    id: "randomn-of-0-ends-the-process-up-to-12",
    on: released_before_27(&[(V10_4, V12)]),
    unconfirmed: false,
};

/// 'from 10.5.8 to 10.9.5, the description of a date before the year 1 has the year before Christ and no sign, 0003 for -0002'
pub(crate) const YEARS_BEFORE_1: Switch = Switch {
    id: "years-before-1-without-a-sign-from-10-5-to-10-9",
    on: released_before_27(&[(V10_5, V10_9)]),
    unconfirmed: false,
};

/// 'on 10.4, the description of a list or a dictionary is on one line, (1, 2) and {k = v; }, and its lines have a space at the end if it is too long for one; that of a set has its address in memory'
pub(crate) const DESCRIPTION_ON_ONE_LINE: Switch = Switch {
    id: "10-4-describes-a-collection-on-one-line",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'on 10.4, a list whose description has 100 characters is over several lines, and one with 50 isn't'
///
/// Unconfirmed: where between the two it begins, and what a list in another one does, wasn't asked. This library takes 80 characters.
pub(crate) const LONG_DESCRIPTION: Switch = Switch {
    id: "10-4-describes-a-long-collection-over-lines",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: true,
};

/// 'up to 10.6.8, a number, a null and a date have no quotes in the description of a list or a dictionary, whatever is in them, and neither has a set'
pub(crate) const QUOTED_DESCRIPTIONS: Switch = Switch {
    id: "collections-quote-more-from-10-7",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: false,
};

/// 'on 10.5, the description of a set in a list or a dictionary is indented as that of a list is'
pub(crate) const INDENTED_SETS: Switch = Switch {
    id: "sets-in-a-collection-are-indented-on-10-5",
    on: released_before_27(&[(V10_5, V10_5)]),
    unconfirmed: false,
};

/// 'arithmetic with a charValue raises only from 10.7; 10.4 has an int for every number there, and 10.5 and 10.6 for the ones from -1 to 12, which they have ready'
pub(crate) const SMALL_NUMBERS_ARE_INTS: Switch = Switch {
    id: "charvalue-is-an-int-up-to-10-6",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: false,
};

/// 'on 10.4, unsignedIntValue and the other unsigned values are the signed ones of the same size, longValue and unsignedLongValue have 32 bits, and a real outside of 32 bits is -2147483648 for intValue, shortValue and charValue; newer releases wrap around'
pub(crate) const UNSIGNED_IS_SIGNED: Switch = Switch {
    id: "unsigned-values-are-negative-on-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'from 10.5.8 to 10.14.6, boolValue of a whole number looks at its low 32 bits, so 4294967296 is false'
pub(crate) const BOOL_OF_32_BITS: Switch = Switch {
    id: "bool-value-of-32-bits-from-10-5-to-10-14",
    on: released_before_27(&[(V10_5, V10_14)]),
    unconfirmed: false,
};

/// 'on 10.5 and 10.6, @unionOfArrays and @distinctUnionOfArrays take the values of a dictionary among the values, where newer releases take its keys; for the items of a set, @distinctUnionOfArrays takes its keys there and raises on newer releases'
pub(crate) const UNION_OF_ARRAYS_TAKES_VALUES: Switch = Switch {
    id: "union-of-arrays-takes-values-on-10-5-and-10-6",
    on: released_before_27(&[(V10_5, V10_6)]),
    unconfirmed: false,
};

/// 'on 10.7, @unionOfArrays and @distinctUnionOfArrays raise for a dictionary among the values, where newer releases take its keys'
pub(crate) const UNION_OF_ARRAYS_HAS_NO_DICTIONARIES: Switch = Switch {
    id: "union-of-arrays-has-no-dictionaries-on-10-7",
    on: released_before_27(&[(V10_7, V10_7)]),
    unconfirmed: false,
};

/// 'up to 10.5.8, @unionOfSets raises for a dictionary among the values, where newer releases take its values'
pub(crate) const UNION_OF_SETS_NEEDS_ITEMS: Switch = Switch {
    id: "union-of-sets-has-no-dictionaries-up-to-10-5",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'on 10.4, @distinctUnionOfSets takes the values of a dictionary among the values, for which newer releases raise'
pub(crate) const DISTINCT_UNION_OF_SETS_TAKES_VALUES: Switch = Switch {
    id: "distinct-union-of-sets-takes-values-on-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'up to 10.11.6, the extension of a path can have a space in it, and stringByDeletingPathExtension takes away a dot at the end'
pub(crate) const EXTENSIONS_WITH_SPACES: Switch = Switch {
    id: "extensions-with-spaces-up-to-10-11",
    on: released_before_27(&[(V10_4, V10_11)]),
    unconfirmed: false,
};

/// 'on 10.9, stringByRemovingPercentEncoding of an empty string is nil, and newer releases give an empty string'
pub(crate) const NO_PERCENTS_IN_NOTHING: Switch = Switch {
    id: "no-percents-in-nothing-on-10-9",
    on: released_before_27(&[(V10_9, V10_9)]),
    unconfirmed: false,
};

/// 'UTI-EQUALS parses from 10.10.5 on'
pub(crate) const UTI_OPERATORS: Switch = Switch {
    id: "uti-equals-parses-from-10-10",
    on: released_before_27(&[(V10_4, V10_9)]),
    unconfirmed: false,
};

/// 'from 10.11.6 to 12.7.6, text is above a real number that is whole, a negative one too, in <, <=, >, >= and BETWEEN, where other releases raise'
pub(crate) const STRING_REAL_ORDER: Switch = Switch {
    id: "string-vs-whole-real-ordering-returns",
    on: released_before_27(&[(V10_11, V12)]),
    unconfirmed: false,
};

/// 'the description of data is <616263 64> up to 10.14.6, and {length = 4, bytes = 0x61626364} on newer releases'
pub(crate) const DATA_DESCRIPTION: Switch = Switch {
    id: "description-of-data-up-to-10-14",
    on: released_before_27(&[(V10_4, V10_14)]),
    unconfirmed: false,
};

/// 'on 10.6, == and the ordering operators ignore case with [d] alone between ASCII strings, < and the others with [c] order by the canonical decomposition, and CONTAINS and IN ignore [n]'
pub(crate) const OPTIONS_OF_10_6: Switch = Switch {
    id: "10-6-options-d-c-and-n",
    on: released_before_27(&[(V10_6, V10_6)]),
    unconfirmed: false,
};

/// 'up to 10.5.8, == between two collections has a boolean in one unequal to a number in the other'
pub(crate) const BOOLEANS_APART: Switch = Switch {
    id: "collections-with-a-boolean-and-a-number-up-to-10-5",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'up to 10.6.8, an NSDecimalNumber that isn''t a number, such as @sum of words, is less than every number it is compared with, where it is more than the negative ones from 10.7'
pub(crate) const NAN_FIRST: Switch = Switch {
    id: "a-decimal-nan-is-before-all-numbers-up-to-10-6",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: false,
};

/// 'on 10.5, == between two collections compares the numbers in them exactly: -0.0 is not 0, and a whole number only equals the real of just its value'
pub(crate) const NUMBERS_EXACT: Switch = Switch {
    id: "collections-compare-numbers-exactly-on-10-5",
    on: released_before_27(&[(V10_5, V10_5)]),
    unconfirmed: false,
};

/// 'on 10.4, IN and CONTAINS don't find a number equal to a boolean in a collection, nor the other way round'
pub(crate) const MEMBERS_APART: Switch = Switch {
    id: "10-4-in-and-contains-tell-a-boolean-from-a-number",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'up to 10.6.8, a set has true and 1 as two items'
pub(crate) const SETS_TELL_A_BOOLEAN_FROM_AN_INTEGER: Switch = Switch {
    id: "sets-tell-a-boolean-from-an-integer-up-to-10-6",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: false,
};

/// 'up to 10.7.5, a set has true and 1.0 as two items'
pub(crate) const SETS_TELL_A_BOOLEAN_FROM_A_REAL: Switch = Switch {
    id: "sets-tell-a-boolean-from-a-real-up-to-10-7",
    on: released_before_27(&[(V10_4, V10_7)]),
    unconfirmed: false,
};

/// 'from 10.5.8 to 10.7.5, a set has 0.0 and -0.0 as two items'
pub(crate) const SETS_TELL_MINUS_ZERO_FROM_ZERO: Switch = Switch {
    id: "sets-tell-minus-zero-from-zero-from-10-5-to-10-7",
    on: released_before_27(&[(V10_5, V10_7)]),
    unconfirmed: false,
};

/// 'on 10.5 and 10.6, a set has a whole number and a real as one item only where they have exactly the same value'
pub(crate) const SETS_COMPARE_NUMBERS_EXACTLY: Switch = Switch {
    id: "sets-compare-numbers-exactly-on-10-5-and-10-6",
    on: released_before_27(&[(V10_5, V10_6)]),
    unconfirmed: false,
};

/// 'on 10.4, @unionOfArrays and @distinctUnionOfArrays raise for a set or a dictionary among the values that isn't empty, which newer releases take'
pub(crate) const UNION_OF_ARRAYS_NEEDS_ARRAYS: Switch = Switch {
    id: "union-of-arrays-needs-arrays-on-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'up to 10.6.8, @unionOfSets raises for a list among the values, which newer releases take'
pub(crate) const UNION_OF_SETS_NEEDS_SETS: Switch = Switch {
    id: "union-of-sets-needs-sets-up-to-10-6",
    on: released_before_27(&[(V10_4, V10_6)]),
    unconfirmed: false,
};

/// 'on 10.5 and 10.6, @distinctUnionOfSets takes a list among the values, or the keys of a dictionary, for which the others raise'
pub(crate) const DISTINCT_UNION_OF_SETS_TAKES_LISTS: Switch = Switch {
    id: "distinct-union-of-sets-takes-lists-on-10-5-and-10-6",
    on: released_before_27(&[(V10_5, V10_6)]),
    unconfirmed: false,
};

/// 'a character that came with a later Unicode than the release's has no case, isn't a mark and has no properties in a pattern: Unicode 6 on 10.7, 7 on 10.10, 8 on 10.12, 9 on 10.13, 11 on 10.14, 12 on 10.15, 13 on 11 and 14 on 12'
///
/// unicode and icu below say which version a release has.
#[allow(dead_code)]
pub(crate) const NEWER_CHARACTERS: Switch = Switch {
    id: "characters-newer-than-the-release",
    on: released_before_27(&[(V10_4, V12)]),
    unconfirmed: false,
};

/// 'up to 14.8.7, BEGINSWITH, ENDSWITH, CONTAINS and IN take an Indic syllable for letters with marks: a vowel sign or the last consonant is found in it, and the first consonant isn't where a virama is after it, where 27.0.1 has it the other way round for Devanagari, Bengali and Gujarati, and finds க் in க்க; what is found doesn't end after a joiner between two letters, except from 10.13.6 to 14.8.7, nor from 10.10.5 between two emoji'
///
/// folding::finds goes by the version of Unicode. macOS 13 to 26 weren't asked. iOS 17.5 does as macOS 12 and iOS 26.5 as macOS 27, so 13 and 14 are taken to do as 12, and 15 and 26 as 27.0.1.
#[allow(dead_code)]
pub(crate) const INDIC_SYLLABLES: Switch = Switch {
    id: "searches-within-indic-syllables-up-to-14",
    on: released_before_27(&[(V10_6, V14)]),
    unconfirmed: false,
};

/// 'on 10.4 and 10.5, BEGINSWITH, ENDSWITH, CONTAINS and IN compare all text as ICU''s collation does: the digits of every script are the same, but for one looked for without [d], and with [c] or [d] so are the forms of a letter (ª and a, ⑴ and (1)) and the two kinds of kana. From 10.6 to 14.8.7 they do this for none, and newer releases for text that begins with a digit'
///
/// folding::finds goes by the version of Unicode.
#[allow(dead_code)]
pub(crate) const SEARCHES_WITH_THE_COLLATION: Switch = Switch {
    id: "10-4-and-10-5-compare-all-text-by-the-collation",
    on: released_before_27(&[(V10_4, V10_5)]),
    unconfirmed: false,
};

/// 'from 10.6.8 to 14.8.7, BEGINSWITH, ENDSWITH, CONTAINS and IN compare text that begins with a digit like any other, so [d] finds 1 in １, and 1 isn''t in ١ or ½, where newer releases go by ICU''s collation: the digits of every script are the same, [c] ignores the form of a character and all marks, and [d] changes nothing'
///
/// folding::finds goes by the version of Unicode, with 13 to 26 taken to do as the releases next to them, as for INDIC_SYLLABLES.
#[allow(dead_code)]
pub(crate) const DIGITS_AS_LETTERS: Switch = Switch {
    id: "searches-for-digits-up-to-14",
    on: released_before_27(&[(V10_6, V14)]),
    unconfirmed: false,
};

/// 'Apple''s own characters have other properties in the patterns of MATCHES: up to 14.8.7 those from U+F7F0 to U+F7F2, and up to 10.6.8 those to U+F801, are for private use only; on 10.4 the others are symbols, but for the marks from U+F870 to U+F87F; and from 10.5 to 10.12.6 some of the marks have a combining class'
///
/// The regular expressions go by the version of ICU.
#[allow(dead_code)]
pub(crate) const FEWER_CHARACTERS_OF_APPLES: Switch = Switch {
    id: "apples-own-characters-in-patterns",
    on: released_before_27(&[(V10_4, V14)]),
    unconfirmed: false,
};

/// 'up to 10.8.5, a syllable of Hangul is in one word with a letter of another script before or after it for \b under (?w), where newer releases end a word between them'
///
/// The regular expressions go by the version of ICU.
#[allow(dead_code)]
pub(crate) const HANGUL_IN_WORDS: Switch = Switch {
    id: "words-of-hangul-up-to-10-8",
    on: released_before_27(&[(V10_4, V10_8)]),
    unconfirmed: false,
};

/// 'on 10.4, apply is a key like any other, which newer releases only read with a # before it'
pub(crate) const APPLY_IS_READ_AS_A_KEY: Switch = Switch {
    id: "apply-is-read-as-a-key-on-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'on 10.4, UNION, INTERSECT and MINUS are keys like any other, in any case, and no operators'
pub(crate) const SET_OPERATORS_ARE_KEYS: Switch = Switch {
    id: "union-intersect-and-minus-are-keys-on-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'up to 10.8.5, tokenmatches is a key like any other, which newer releases only read with a # before it'
pub(crate) const TOKENMATCHES_IS_READ_AS_A_KEY: Switch = Switch {
    id: "tokenmatches-is-read-as-a-key-up-to-10-8",
    on: released_before_27(&[(V10_4, V10_8)]),
    unconfirmed: false,
};

// The text of a predicate, which predicateFormat gives.

/// 'on 10.5, predicateFormat has each argument of a function on a line of its own, as the description of an array does'
pub(crate) const ARGUMENTS_OVER_LINES: Switch = Switch {
    id: "text-arguments-over-lines-on-10-5",
    on: released_before_27(&[(V10_5, V10_5)]),
    unconfirmed: false,
};

/// 'on 10.4, predicateFormat has each argument of a function on a line of its own where they are too long together, with a comma and a space before the end of the line'
pub(crate) const LONG_ARGUMENTS_OVER_LINES: Switch = Switch {
    id: "text-long-arguments-over-lines-on-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'on 10.4, predicateFormat has no # before the keys function, union, minus, intersection and apply'
pub(crate) const FEWER_RESERVED_WORDS: Switch = Switch {
    id: "text-keys-without-a-sign-on-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'up to 10.8.5, predicateFormat has no # before the key tokenmatches'
pub(crate) const TOKENMATCHES_IS_A_KEY: Switch = Switch {
    id: "text-tokenmatches-without-a-sign-up-to-10-8",
    on: released_before_27(&[(V10_4, V10_8)]),
    unconfirmed: false,
};

/// 'up to 10.9.5, predicateFormat has no # before the keys UTI-EQUALS and UTI-CONFORMS-TO'
pub(crate) const UTI_OPERATORS_ARE_KEYS: Switch = Switch {
    id: "text-uti-operators-without-a-sign-up-to-10-9",
    on: released_before_27(&[(V10_4, V10_9)]),
    unconfirmed: false,
};

/// 'from 10.6.8 to 10.8.5, predicateFormat has empty brackets for the option 16 of an operator that compares, where newer releases have [w]'
pub(crate) const OPTION_W_UNNAMED: Switch = Switch {
    id: "text-option-w-without-a-letter-up-to-10-8",
    on: released_before_27(&[(V10_6, V10_8)]),
    unconfirmed: false,
};

/// 'up to 10.7.5, predicateFormat has the first 254 characters of the seconds of a date, where newer releases have all of them'
pub(crate) const SHORT_DATES: Switch = Switch {
    id: "text-date-of-254-characters-up-to-10-7",
    on: released_before_27(&[(V10_4, V10_7)]),
    unconfirmed: false,
};

/// 'on 10.4, the description of data has a space before the > where the last word is a whole one, <61626364 >'
pub(crate) const SPACE_AFTER_DATA: Switch = Switch {
    id: "description-of-data-with-a-space-at-the-end-on-10-4",
    on: released_before_27(&[(V10_4, V10_4)]),
    unconfirmed: false,
};

/// 'from 10.8.5 to 10.13.6, the description of a date before 1582-10-15 is in the Gregorian calendar too, where the others have the Julian one'
pub(crate) const GREGORIAN_ONLY: Switch = Switch {
    id: "dates-before-1582-from-10-8-to-10-13",
    on: released_before_27(&[(V10_8, V10_13)]),
    unconfirmed: false,
};

/// 'on 10.6, predicateFormat has the option l after n, [cdnl], where newer releases have [cdln]'
pub(crate) const OPTION_L_LAST: Switch = Switch {
    id: "text-option-l-after-n-on-10-6",
    on: released_before_27(&[(V10_6, V10_6)]),
    unconfirmed: false,
};

// unicode is the version of Unicode that a release's Foundation has.
pub(crate) fn unicode(version: [u32; 3]) -> Unicode {
    match version {
        [10, 4, _] => Unicode(4, 1),
        [10, 5, _] => Unicode(5, 0),
        [10, 6, _] => Unicode(5, 1),
        [10, 7..=9, _] => Unicode(6, 1),
        [10, 10 | 11, _] => Unicode(7, 0),
        [10, 12, _] => Unicode(8, 0),
        [10, 13, _] => Unicode(9, 0),
        [10, 14, _] => Unicode(11, 0),
        [10, ..] => Unicode(12, 1),
        [11, ..] => Unicode(13, 0),
        [12..=14, ..] => Unicode(14, 0),
        _ => Unicode::NEWEST,
    }
}

// icu is the version of ICU a release has: its Foundation asks it to match the patterns of LIKE and MATCHES. It isn't recorded, and is told by what the patterns do and by the sources that Apple published.
pub(crate) fn icu(version: [u32; 3]) -> u32 {
    match version {
        [10, 4, _] => 32,
        [10, 5, _] => 36,
        [10, 6, _] => 40,
        [10, 7, _] => 46,
        [10, 8, _] => 49,
        [10, 9, _] => 51,
        [10, 10, _] => 53,
        [10, 11, _] => 55,
        [10, 12, _] => 57,
        [10, 13, _] => 59,
        [10, 14, _] => 62,
        [10, ..] => 64,
        [11, ..] => 66,
        [12, ..] => 70,
        [13, ..] => 72,
        [14, ..] => 74,
        [15, ..] | [26, 0..=3, _] => 76,
        _ => crate::uregex::ICU_VERSION,
    }
}

// Wording only: both answers raise, or both don't parse, and the message differs. This library's messages are its own, so these aren't consulted.

/// 'an expression after a key path's dot raises naming componentsSeparatedByString: on 13.7.4, 14.8.7, 15.4 and 26.0 and length on 27.0.1 (the recordings between them don't have these questions)'
#[allow(dead_code)]
pub(crate) const DOT_EXPRESSION_WORDING: Switch = Switch {
    id: "an-expression-after-a-key-paths-dot",
    on: released_before_27(&[(V13, [26, 0, 0])]),
    unconfirmed: false,
};

/// 'an exception is worded differently'
#[allow(dead_code)]
pub(crate) const EXCEPTION_WORDING: Switch = Switch {
    id: "an-exception-is-worded-differently",
    on: released_before_27(&[(V10_4, V12)]),
    unconfirmed: false,
};

/// 'a parse error is worded differently'
#[allow(dead_code)]
pub(crate) const PARSE_ERROR_WORDING: Switch = Switch {
    id: "a-parse-error-is-worded-differently",
    on: released_before_27(&[(V10_4, V10_9)]),
    unconfirmed: false,
};
