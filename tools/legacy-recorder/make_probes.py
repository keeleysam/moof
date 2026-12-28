"""
make_probes.py > probe-questions.ndjson

Questions for the recorder that pin down where releases differ: every operator with every pair of kinds of value, arithmetic and casts the same way, each function with too few, usual and wrong arguments, each property of each kind, what a pattern of MATCHES can contain, one feature at a time, where a key with a dot in it is found, a byte order mark in a quoted string, the words that only some releases reserve, and casts of numbers that a class can't hold. An id says what is asked, or where it is in its list, so add at the end of a list.
"""
import base64
import json
import random

VALUES = {
    "text": "abc",
    "digits": "12",
    "whole": 3,
    "real": {"real": "2.5"},
    "truth": True,
    "when": {"date": "2001-01-02T00:00:00Z"},
    "bytes": {"data": "YWJj"},
    "list": [1, 2, 3],
    "texts": ["abc", "b"],
    "nothing": None,
}
# the same values as constants of the predicate
CONSTANTS = {"text": "'abc'", "digits": "'12'", "whole": "3", "real": "2.5", "truth": "YES", "when": "CAST(86400, 'NSDate')", "nothing": "nil", "list": "{1, 2, 3}"}

ORDER = ["==", "!=", "<", "<=", ">", ">="]
SEARCH = ["BEGINSWITH", "ENDSWITH", "CONTAINS", "LIKE", "MATCHES", "IN"]
FUNCTIONS = {
    "sum:": 1, "count:": 1, "min:": 1, "max:": 1, "average:": 1, "median:": 1, "mode:": 1, "stddev:": 1, "add:to:": 2, "from:subtract:": 2, "multiply:by:": 2, "divide:by:": 2, "modulus:by:": 2, "sqrt:": 1, "log:": 1, "ln:": 1, "raise:toPower:": 2, "exp:": 1, "floor:": 1, "ceiling:": 1, "abs:": 1, "trunc:": 1,
    "uppercase:": 1, "lowercase:": 1, "bitwiseAnd:with:": 2, "bitwiseOr:with:": 2, "bitwiseXor:with:": 2, "leftshift:by:": 2, "rightshift:by:": 2, "onesComplement:": 1, "noindex:": 1, "length:": 1,
}
PROPERTIES = [
    "length", "count", "description", "uppercaseString", "lowercaseString", "capitalizedString", "stringValue", "boolValue", "charValue", "unsignedCharValue", "shortValue", "unsignedShortValue", "intValue", "unsignedIntValue", "integerValue", "unsignedIntegerValue", "longValue", "unsignedLongValue", "longLongValue", "unsignedLongLongValue", "floatValue", "doubleValue",
    "timeIntervalSinceReferenceDate", "timeIntervalSince1970", "self",
]
# (name, text, pattern): each matches on the newest release unless its name says otherwise
PATTERNS = [
    ("group-named", "aa", "(?<x>a)\\k<x>"), ("group-named-alone", "a", "(?<x>a)"), ("backslash-k", "k", "\\k"), ("backslash-h", " ", "\\h"), ("backslash-h-letter", "h", "\\h"), ("backslash-H", "a", "\\H"), ("backslash-H-letter", "H", "\\H"), ("backslash-v", "\n", "\\v"), ("backslash-v-letter", "v", "\\v"), ("backslash-V", "a", "\\V"), ("backslash-R", "\r\n", "\\R"), ("backslash-R-letter", "R", "\\R"), ("backslash-X", "e\u0301", "\\X"), ("backslash-X-hangul", "\u1112\u1161", "\\X"), ("backslash-X-flag", "\U0001f1e8\U0001f1e6", "\\X"), ("backslash-X-family", "\U0001f468\u200d\U0001f469", "\\X"),
    ("set-h", "\t", "[\\h]"), ("set-v", "\n", "[\\v]"), ("set-R", "R", "[\\R]"),
    ("flag-i", "A", "(?i)a"), ("flag-i-off", "aA", "a(?i:a)"), ("flag-x", "ab", "(?x) a b # c"), ("flag-d", "a", "(?d)a"), ("flag-u", "a", "(?u)a"), ("flag-w", "a b", "(?w)a\\b.\\bb"), ("flag-m-s", "a\nb", "(?ms)a$.^b"), ("comment", "ab", "a(?#c)b"),
    ("look-ahead", "ab", "a(?=b)b"), ("look-ahead-not", "ab", "a(?!c)b"), ("look-behind", "ab", "a(?<=a)b"), ("look-behind-not", "ab", "a(?<!c)b"), ("look-behind-range", "aab", "aa(?<=a{1,2})b"), ("look-behind-lazy", "aab", "aa(?<=a{0,2}?)b"), ("look-behind-optional", "ab", "a(?<=a?)b"), ("look-behind-star", "ab", "a(?<=a*)b"), ("look-behind-either", "ab", "a(?<=a|bc)b"),
    ("atomic", "aab", "(?>a+)b"), ("possessive", "aab", "a++b"), ("lazy", "aab", "a+?b"), ("counted", "aaa", "a{3}"), ("counted-from", "aaa", "a{2,}"), ("counted-to", "aa", "a{,2}"), ("counted-none", "b", "a{0}b"), ("counted-text", "a{", "a{"), ("counted-huge", "a", "a{1,99999999999}"), ("counted-reversed", "aa", "a{3,2}"), ("counted-possessive", "aa", "a{1,2}+"), ("counted-lazy", "aa", "a{1,2}?"), ("counted-group", "aaaa", "(a{1,2}){2}"), ("anchor-twice", "a", "^{0}a"), ("anchor-star", "a", "^*a"), ("star-twice", "a", "a**"),
    ("back-reference", "aa", "(a)\\1"), ("back-reference-missing", "a", "(a)\\2"), ("back-reference-later", "a", "(\\1a)"), ("back-reference-case", "aA", "(?i)(a)\\1"),
    ("octal", "A", "\\0101"), ("octal-short", "\n", "\\012"), ("hex", "A", "\\x41"), ("hex-braces", "\U0001f600", "\\x{1F600}"), ("hex-short", "\u0004", "\\x4"), ("u4", "\u00e9", "\\u00e9"), ("u8", "\U0001f600", "\\U0001F600"), ("u-short", "a", "\\u12"), ("control", "\u0001", "\\cA"), ("bell", "\u0007", "\\a"), ("escape", "\u001b", "\\e"), ("form-feed", "\f", "\\f"), ("letter-y", "y", "\\y"), ("letter-q", "q", "\\q"), ("quote", "a.b", "\\Qa.b\\E"), ("quote-open", "a.b", "\\Qa.b"), ("slash-end", "a", "a\\"), ("name", "a", "\\N{LATIN SMALL LETTER A}"),
    ("start", "a", "\\Aa\\z"), ("end-before-line", "a\n", "a\\Z\\n"), ("last-match", "a", "\\Ga"), ("word", "a b", "a\\b \\bb"), ("word-not", "ab", "a\\Bb"),
    ("digit", "5", "\\d"), ("digit-arabic", "\u0665", "\\d"), ("word-char", "_", "\\w"), ("word-mark", "\u0301", "\\w"), ("word-joiner", "\u200d", "\\w"), ("space", "\u00a0", "\\s"), ("space-line", "\u0085", "\\s"), ("space-mongolian", "\u180e", "\\s"), ("not-space", "a", "\\S"),
    ("set", "b", "[a-c]"), ("set-not", "d", "[^a-c]"), ("set-in-set", "b", "[a[b]]"), ("set-and", "b", "[a-c&&[b]]"), ("set-and-bare", "b", "[a-c&&b]"), ("set-and-one", "b", "[[a-c]&[b]]"), ("set-minus", "a", "[a-c--[b]]"), ("set-minus-bare", "a", "[a-c--b]"), ("set-minus-one", "a", "[[a-c]-[b]]"), ("set-dash-end", "-", "[a-]"), ("set-dash-start", "-", "[-a]"), ("set-dash-escaped", "-", "[a\\-c]"), ("set-bracket-first", "]", "[]a]"), ("set-bracket-not", "a", "[^]b]"), ("set-empty", "a", "[]"), ("set-class", "5", "[\\d]"), ("set-class-range", "5", "[\\d-x]"), ("set-reversed", "b", "[c-a]"), ("set-posix", "a", "[[:alpha:]]"), ("set-posix-not", "1", "[[:^alpha:]]"), ("set-posix-bare", "a", "[:alpha:]"), ("set-caret", "^", "[a^]"), ("set-ampersand", "&", "[a&]"), ("set-open", "a", "[a"), ("set-dot", ".", "[.]"), ("set-dollar", "$", "[$]"), ("set-space", " ", "[ ]"), ("set-braces", "{", "[{}]"), ("set-string", "ab", "[{ab}]"), ("set-octal", "A", "[\\0101]"), ("set-quote", "a", "[\\Qa\\E]"), ("set-backspace", "b", "[\\b]"), ("set-case", "A", "(?i)[a]"), ("set-case-range", "\u017f", "(?i)[s]"),
    ("prop-general", "a", "\\p{L}"), ("prop-short", "a", "\\pL"), ("prop-long", "a", "\\p{Letter}"), ("prop-equals", "a", "\\p{gc=Ll}"), ("prop-script", "\u03b1", "\\p{Greek}"), ("prop-script-equals", "\u03b1", "\\p{Script=Greek}"), ("prop-script-short", "\u03b1", "\\p{sc=Grek}"), ("prop-extensions", "\u03b1", "\\p{scx=Greek}"), ("prop-block", "\u0e01", "\\p{InThai}"), ("prop-block-greek", "\u03b1", "\\p{InGreek}"), ("prop-block-equals", "\u0e01", "\\p{Block=Thai}"), ("prop-is-script", "\u03b1", "\\p{IsGreek}"), ("prop-is-general", "a", "\\p{IsL}"), ("prop-is-binary", "a", "\\p{IsAlphabetic}"), ("prop-binary", "a", "\\p{Alphabetic}"), ("prop-binary-equals", "a", "\\p{Alphabetic=Yes}"), ("prop-java", "a", "\\p{javaLowerCase}"), ("prop-posix", "a", "\\p{Alpha}"), ("prop-posix-ascii", "a", "\\p{ASCII}"), ("prop-posix-punct", "!", "\\p{Punct}"), ("prop-posix-all", "a", "\\p{all}"), ("prop-any", "a", "\\p{Any}"), ("prop-assigned", "a", "\\p{Assigned}"), ("prop-name", "a", "\\p{name=LATIN SMALL LETTER A}"), ("prop-emoji", "\U0001f600", "\\p{Emoji}"), ("prop-pictographic", "\U0001f600", "\\p{Extended_Pictographic}"), ("prop-not", "1", "\\P{L}"), ("prop-caret", "1", "\\p{^L}"), ("prop-spaces", "a", "\\p{ l }"), ("prop-underscores", "a", "\\p{Lowercase_Letter}"), ("prop-hyphens", "a", "\\p{lowercase-letter}"), ("prop-unknown", "a", "\\p{Nope}"), ("prop-age", "a", "\\p{Age=1.1}"), ("prop-combining", "\u0301", "\\p{ccc=230}"), ("prop-numeric", "5", "\\p{nv=5}"), ("prop-width", "\uff21", "\\p{ea=F}"), ("prop-line-break", "a", "\\p{lb=AL}"),
    ("case-sharp-s", "SS", "(?i)\u00df"), ("case-sharp-s-text", "\u00df", "(?i)ss"), ("case-sigma", "\u03c2", "(?i)\u03a3"), ("case-dotted", "i", "(?i)\u0130"), ("case-cherokee", "\u13a0", "(?i)\uab70"), ("case-georgian", "\u10d0", "(?i)\u1c90"), ("case-ligature", "FI", "(?i)\ufb01"),
    ("composed", "\u00e9", "e\u0301"), ("decomposed", "e\u0301", "\u00e9"), ("superscript", "2", "\u00b2"), ("ligature", "fi", "\ufb01"), ("full-width-letter", "A", "\uff21"), ("full-width-paren", "\uff08", "\uff08"), ("full-width-star", "\uff0a", "\uff0a"), ("full-width-stop", "a", "\uff0e"), ("full-width-text", "(", "\\\uff08"), ("half-width-kana", "\u30ab", "\uff76"), ("range-composed", "s", "[\u00e9-\u017f]"), ("range-kept", "\u00ea", "[\u00e9-\u00eb]"),
    ("slow", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "(a+)+b"), ("slow-linear", "a" * 5000, "(a|b)*c"), ("deep-group", "a", "(" * 60 + "a" + ")" * 60), ("long-text", "a" * 20000, "(ab|a)*"),
]
# signs an id can't have
WORDS = [("==", "eq"), ("!=", "ne"), ("<=", "le"), (">=", "ge"), ("<", "lt"), (">", "gt"), ("**", "power"), ("+", "plus"), (":-:", ":minus:"), ("*", "times"), ("/", "over"), ("[", "-"), ("]", ""), ("$", "")]
OPTIONS = ["", "[c]", "[d]", "[n]"]
# text and pattern of LIKE
LIKES = [("abc", "a*"), ("abc", "a?c"), ("a*c", "a\\*c"), ("a.c", "a.c"), ("abc", "a.c"), ("a[b", "a[b"), ("a\nb", "a*b"), ("a(b", "a(b"), ("a\\b", "a\\\\b"), ("", ""), ("", "*"), ("a", ""), ("\u00e9", "?"), ("e\u0301", "?"), ("e\u0301", "??"), ("\U0001f600", "?"), ("ABC", "abc"), ("\u00e9", "e"), ("a{b}", "a{b}"), ("a+b", "a+b"), ("a|b", "a|b"), ("^a$", "^a$"), ("a b", "a b"), ("a#b", "a#b"), ("a-b", "a-b"), ("\uff08", "\uff08"), ("\uff0a", "\uff0a"), ("abc", "a\\"), ("a\\", "a\\\\")]

# marks and characters that [c] and [d] may leave out: joining marks of several scripts, then characters without a look of their own
MARKS = [0x300, 0x301, 0x323, 0x327, 0x338, 0x345, 0x34f, 0x483, 0x489, 0x591, 0x5b0, 0x64b, 0x651, 0x670, 0x6d6, 0x900, 0x903, 0x93c, 0x94d, 0xe31, 0xe48, 0xf71, 0x1ab0, 0x1dc0, 0x20d0, 0x20dd, 0x20e3, 0x302a, 0x3099, 0xff9e, 0xfe20, 0x1d165, 0x1f3fb]
MARKS += [0xad, 0x180b, 0x180e, 0x200b, 0x200c, 0x200d, 0x200e, 0x2060, 0x3164, 0xfe00, 0xfe0f, 0xfeff, 0xe0001, 0xe0100]
CASES = [("A", "a"), ("\u00c9", "\u00e9"), ("\u00df", "ss"), ("\u1e9e", "ss"), ("\u1e9e", "\u00df"), ("\u0130", "i"), ("\u0130", "i\u0307"), ("\u0131", "i"), ("\u017f", "s"), ("\u212a", "k"), ("\u212b", "\u00e5"), ("\u03a3", "\u03c2"), ("\u03c3", "\u03c2"), ("\u2126", "\u03c9"), ("\u1fbe", "\u03b9"), ("\u0390", "\u1fd3"), ("\u1f88", "\u1f80"), ("\u01c4", "\u01c6"), ("\u01c5", "\u01c6"), ("\u2167", "\u2177"), ("\u24b6", "\u24d0"), ("\uff21", "\uff41"), ("\ufb01", "FI"), ("\u0149", "\u02bcn"), ("\u023a", "\u2c65"), ("\ua7ae", "\u026a"), ("\u13a0", "\uab70"), ("\u13f0", "\u13f8"), ("\u10d0", "\u1c90"), ("\u10a0", "\u2d00"), ("\u0531", "\u0561"), ("\u0587", "\u0565\u0582"), ("\u0410", "\u0430"), ("\u1c80", "\u0432"), ("\U00010400", "\U00010428"), ("\U000118a0", "\U000118c0"), ("\U0001e900", "\U0001e922")]
# two texts for every way to order them
ORDERED = [("a", "b"), ("B", "a"), ("a", "B"), ("\u00e4", "b"), ("b", "\u00e4"), ("\u00e9", "f"), ("\u00e9", "e"), ("e", "\u00e9"), ("e\u0301", "\u00e9"), ("\u00e9", "e\u0301"), ("\u00c9", "\u00e9"), ("\u0130", "a"), ("z", "\u00df"), ("\u00df", "ss"), ("\uff21", "B"), ("\uff21", "A"), ("\u4e00", "a"), ("\U0001f600", "\ufb01"), ("a\u200d", "a"), ("a-b", "ab"), ("a b", "ab"), ("_", "a"), ("1", "a"), ("10", "9")]
STARTS = [("\u00fbvw", "\u00fc"), ("\u00fbvw", "u"), ("uvw", "\u00fc"), ("e\u0301a", "e"), ("e\u0301a", "\u00e9"), ("\u00e9a", "e\u0301"), ("\u00c9a", "\u00e9"), ("abc", "AB"), ("abc", "BC"), ("a\u00e9", "e"), ("a\u00e9", "\u00e8"), ("ae\u0301", "\u0301"), ("ae\u0301", "\u00e9"), ("\uff21b", "A"), ("\ufb01x", "f"), ("\ufb01x", "fi"), ("a\u200db", "ab"), ("\U0001f468\u200d\U0001f469", "\U0001f468")]
# a text and what may be a part of it: whole characters, marks, expansions, syllables, joined emoji
WHOLES = [("a\u00e9", "\u0301"), ("ae\u0301", "\u0301"), ("ae\u0323\u0301", "\u0301"), ("ae\u0323\u0301", "\u0323"), ("ae\u0323\u0301", "e\u0323"), ("\u0301a", "\u0301"), ("ae\u0301b", "\u0301b"), ("a\u0301e\u0301", "\u0301e"), ("\ufb01x", "f"), ("\ufb01x", "fi"), ("\ufb01x", "i"), ("x\ufb01", "i"), ("x\ufb01", "f"), ("\ufb01x", "ix"), ("a\u00dfb", "s"), ("a\u00dfb", "sb"), ("a\u00dfb", "as"), ("a\u00dfb", "ss"), ("as\u00dfb", "ss"), ("as\u00dfb", "sss"), ("\u0149", "n"), ("\u0149", "\u02bc"), ("a\u0903", "a"), ("a\u0903b", "ab"), ("a\u0903b", "a"), ("a\u0903b", "b"), ("a\u0903b", "\u0903"), ("\u304b\u3099", "\u304b"), ("\u304b\u3099", "\u3099"), ("\u304c", "\u304b"), ("\u304c", "\u3099"), ("\u304b\u3099b", "b"), ("\u0915\u093e", "\u0915"), ("\u0915\u093e", "\u093e"), ("a\u20dd", "a"), ("\uac01", "\uac00"), ("\uac01", "\u11a8"), ("\u1100\u1161\u11a8", "\uac00"), ("\U0001f468\u200d\U0001f469", "\U0001f468"), ("\U0001f468\u200d\U0001f469", "\U0001f469"), ("\U0001f468\u200d\U0001f469", "\u200d"), ("\U0001f44d\U0001f3fd", "\U0001f44d"), ("\U0001f44d\U0001f3fd", "\U0001f3fd"), ("\U0001f1e8\U0001f1e6", "\U0001f1e8"), ("\U0001f1e8\U0001f1e6", "\U0001f1e6"), ("a\ufe0f", "a"), ("a\u200c", "a"), ("a\u200cb", "ab"), ("\u0130", "i"), ("\u0130", "i\u0307"), ("\u0130x", "\u0307"), ("\u0130x", "i"), ("\u00e9", "e"), ("\u00e9a", "ea"), ("a\u0301", "a"), ("\U0001f600\u0301", "\U0001f600"), ("\n\u0301", "\n"), (" \u0301", " "), ("1\u20e3", "1"), ("\u0e01\u0e33", "\u0e01"), ("\u0e01\u0e33", "\u0e33"), ("\uff9ea", "\uff9e"), ("\uff76\uff9e", "\uff76"), ("\uff76\uff9e", "\uff9e"), ("\u30ac", "\uff76\uff9e"), ("\uff76\uff9e", "\u30ac"), ("\u30ac", "\uff76"), ("\u304b\u3099b", "\u304bb"), ("\u304b\u3099b", "\u304c"), ("\u304cb", "\u304b\u3099b"), ("\u304b\u3099", "\u304b\u3099"), ("\u304b\u3099b", "\u304cb"), ("x\u304b\u3099b", "\u304bb"), ("\U0001f600\u0301b", "\U0001f600b"), ("e\u0301b", "eb"), ("e\u0301b", "e\u0300b"), ("eb", "e\u0301b"), ("\u00e9", "\u0301"), ("e", "e\u0301"), ("e", "\u0301"), ("e\u0301\u0323", "\u1eb9\u0301"), ("e\u0301\u0323", "\u00e9"), ("e\u0301\u0323", "\u0323"), ("e\u0301\u0323", "\u0301"), ("\u1eb9\u0301", "\u00e9"), ("\u1eb9\u0301", "\u1eb9"), ("\u1eb9\u0301", "\u0301"), ("\u1ebf", "\u00ea"), ("\u1ebf", "\u00e9"), ("\u00ea\u0301", "\u00ea"), ("\u00ea\u0301", "\u1ebf"), ("e\u0302\u0301", "\u1ebf"), ("e\u0302\u0301", "\u00ea"), ("\ud55c\uae00", "\ud55c"), ("\ud55c\uae00", "\ud558"), ("\ud55c\uae00", "\uae00"), ("\u1112\u1161\u11ab", "\ud558"), ("\u1112\u1161\u11ab", "\ud55c"), ("\u1112\u1161\u11ab", "\u11ab"), ("\u1112\u1161\u11ab", "\u1161\u11ab"), ("\u1112\u1161\u11ab", "\u1112"), ("\ud558\u11ab", "\ud55c"), ("\ud558\u11ab", "\ud558"), ("\ud558\u11ab", "\u11ab"), ("a\u200db", "\u200d"), ("a\u200db", "\u200db"), ("a\u200cb", "\u200c"), ("a\u200cb", "\u200cb"), ("a\u200c", "\u200c"), ("a\ufe0fb", "\ufe0f"), ("a\ufe0fb", "ab"), ("a\ufe0f", "\ufe0f"), ("\U0001f44d\U0001f3fdb", "\U0001f44db"), ("\U0001f44d\U0001f3fdb", "\U0001f3fdb"), ("\U0001f468\u200d\U0001f469\u200d\U0001f467", "\U0001f469"), ("\U0001f468\u200d\U0001f469\u200d\U0001f467", "\U0001f468\u200d\U0001f469"), ("\U0001f468\u200d\U0001f469\u200d\U0001f467", "\U0001f468\u200d"), ("\U0001f468\u200d\U0001f469\u200d\U0001f467", "\u200d\U0001f469"), ("\U0001f468\u200d\U0001f469\u200d\U0001f467", "\U0001f469\u200d\U0001f467"), ("\U0001f1e8\U0001f1e6\U0001f1fa\U0001f1f8", "\U0001f1e6\U0001f1fa"), ("\U0001f1e8\U0001f1e6\U0001f1fa\U0001f1f8", "\U0001f1fa\U0001f1f8"), ("\U0001f1e8\U0001f1e6\U0001f1fa\U0001f1f8", "\U0001f1e8\U0001f1e6"), ("STRASSE", "stra\u00dfe"), ("stra\u00dfe", "STRASSE"), ("stra\u00dfe", "\u00df"), ("stra\u00dfe", "stras"), ("stra\u00dfe", "sse"), ("stra\u00dfe", "SS"), ("x\ufb01x", "XFI"), ("x\ufb03x", "\ufb01"), ("x\ufb03x", "\ufb00i"), ("\u1e9e", "\u00df"), ("\u01f0", "j\u030c"), ("\u01f0", "j"), ("\u0390", "\u03b9"), ("\u1fb3", "\u03b1"), ("\u1fb3", "\u03b1\u03b9"), ("\u1fb3", "\u03b9"), ("\u0390", "\u03aa"), ("\u00df\u0301", "\u00df"), ("\u00df\u0301", "ss"), ("\u00df\u0301", "s\u015b"), ("\uff21\uff22\uff23", "b"), ("\uff21\uff22\uff23", "\uff22"), ("abc", "\uff22"), ("\u30ac\u30ae", "\u30ae"), ("\u30ac\u30ae", "\uff77\uff9e"), ("\u30ab\u3099\u30ad", "\u30ac"), ("\uff76\uff9e\uff77", "\uff76\uff9e"), ("\uff76\uff9e\uff77", "\uff77"), ("\uff76\uff9e\uff77", "\uff9e\uff77"), ("\u00c5", "\u00e5"), ("\u00c5", "\u212b"), ("\u212b", "\u00e5"), ("\u212b", "a"), ("\u2126", "\u03c9"), ("\u1e9b\u0323", "\u1e69"), ("\u0915\u093c", "\u0958"), ("\u0958", "\u0915"), ("\u0915\u093c", "\u0915"), ("\u0915\u094d\u0937", "\u0915"), ("\u0915\u094d\u0937", "\u0915\u094d"), ("\u0915\u094d\u0937", "\u0937"), ("a\u0e33", "\u0e33"), ("\u0e01\u0e34", "\u0e01"), ("\u0e01\u0e34", "\u0e34"), ("\u05d0\u05b8", "\u05d0"), ("\u0627\u064b", "\u0627"), ("\u0627\u0653", "\u0622"), ("\u0622", "\u0627"), ("e\u0301", "E"), ("\u00c9", "e"), ("\u00c9", "\u00e9"), ("\u00c9", "\u0301"), ("\u0301", "\u0301"), ("\u0301\u0301", "\u0301"), ("\u0300\u0301", "\u0301"), ("\u0300\u0301", "\u0300"), ("a\u0300\u0301", "a\u0300"), ("a\u0300\u0301", "\u00e0\u0301"), ("\u0345a", "\u0345"), ("a\u0345", "\u0345"), ("a\u0345", "\u03b9"), ("a\u20e3", "a"), ("*\u20e3", "*"), ("12\u20e3", "1"), ("12\u20e3", "2"), ("1\ufe0f\u20e3", "1"), ("i\u0307", "\u0130"), ("i\u0307", "i"), ("I\u0307", "\u0130"), ("a\u0903", "\u0903"), ("a\u0903", "a\u0903"), ("ba\u0903", "a"), ("ab\u0903", "\u0903"), ("\u0915\u093f", "\u093f"), ("a\u093eb", "\u093e"), ("\u0b95\u0bcd\u0bb7", "\u0b95\u0bcd"), ("\u0b95\u0bcd\u0bb7", "\u0bb7"), ("\u0b95\u0bcd\u0b95", "\u0b95\u0bcd"), ("\u0b85\u0b95\u0bcd\u0bb7", "\u0b85\u0b95\u0bcd"), ("\u0ba4\u0bcd\u0bb7", "\u0ba4\u0bcd"), ("a\u200db", "a\u200d"), ("1\u200db", "1\u200d"), ("a\u200d1", "a\u200d"), ("a\u200d b", "a\u200d"), ("!\u200db", "!\u200d"), ("a\u0301\u200db", "a\u0301\u200d"), ("\u05d0\u200d\u05d1", "\u05d0\u200d"), ("\u0915\u200d\u0916", "\u0915\u200d"), ("\u200db", "\u200d"), ("a\u034fb", "a\u034f"), ("\u0c95\u0ccd\u0cb7", "\u0c95\u0ccd"), ("\u0d9a\u0dca\u0dc2", "\u0d9a\u0dca"), ("\u1780\u17d2\u1780", "\u1780\u17d2"), ("\u1000\u1039\u1000", "\u1000\u1039"), ("\u0e01\u0e3a\u0e01", "\u0e01\u0e3a"), ("\u0c24\u0c4d\u0c24", "\u0c24\u0c4d"), ("a\u0bcdb", "a\u0bcd"), ("1\u0bcd\u0b95", "1\u0bcd"), ("\u0b95\u0bcd1", "\u0b95\u0bcd"), ("a\u094db", "a\u094d"), ("\u0bcd\u0b95", "\u0bcd"), ("\U0001f468\u200da", "\U0001f468\u200d"), ("\u0915\u094d\u200d\u0937", "\u0915\u094d\u200d"), ("\U00011013\U00011046\U00011013", "\U00011013\U00011046"), ("\u0f40\u0f84\u0f40", "\u0f40\u0f84"), ("\ua98f\ua9c0\ua98f", "\ua98f\ua9c0"), ("\u1b13\u1b44\u1b13", "\u1b13\u1b44"), ("\u1703\u1714\u1703", "\u1703\u1714"), ("\u0a15\u0a4d\u0a15", "\u0a15\u0a4d"), ("\u0b15\u0b4d\u0b15", "\u0b15\u0b4d"), ("\u0d15\u0d4d\u0d15", "\u0d15\u0d4d"), ("\uabc0\uabed\uabc0", "\uabc0\uabed")]
# signs with a width of their own which later versions of Unicode count as a part of the character before them, and which of them are viramas
SIGNS = [0x9be, 0x9d7, 0xb3e, 0xb57, 0xbbe, 0xbd7, 0xcc0, 0xcc2, 0xcc7, 0xcc8, 0xcca, 0xccb, 0xcd5, 0xcd6, 0xd3e, 0xd57, 0xdcf, 0xddf, 0x1715, 0x1734, 0x1b35, 0x1b3b, 0x1b3d, 0x1b43, 0x1b44, 0x1baa, 0x1bf2, 0x1bf3, 0x302e, 0x302f, 0xa953, 0xa9c0]
# what 10.4 has instead of nil, by how it came about
NILS = [
    "$nothing.a == nil", "$nothing.a.b == nil", "$nothing.a.b.c == nil", "$nothing.@count == nil", "$nothing.@max.self == nil", "$nothing.a.@max.self == nil", "$nothing.a.@count == nil", "$nothing.a.@max == nil", "$nothing.@max == nil",
    "$dict.a == nil", "$dict.a.b == nil", "$dict.a.b.c == nil", "$dict.a.@count == nil", "$dict.a.@max.self == nil", "$dict.a.@max.x == nil", "$dict.a.@max == nil", "$dict.inner.a == nil", "$dict.inner.a.b == nil", "$dict.inner.a.@max.self == nil",
    "SUBQUERY($dicts, $t, $t.a == nil).@count == 2", "SUBQUERY($dicts, $t, $t.a.b == nil).@count == 2", "SUBQUERY($dicts, $t, $t.x.y == nil).@count == 2", "SUBQUERY($dicts, $t, $t.a.@max.self == nil).@count == 2", "SUBQUERY({nil}, $t, $t.a.b == nil).@count == 1",
    "a == nil", "a.b == nil", "a.b.c == nil", "a.@count == nil", "a.@max.self == nil", "a.@max.x == nil", "a.@max == nil", "a.b.@max.self == nil", "a.@max.self.b == nil", "SELF.a == nil", "SELF.a.b == nil", "inner.a == nil", "inner.a.b == nil", "inner.a.@max.self == nil", "a.self == nil", "a.length == nil", "inner.k.@count == nil", "inner.list.@max.self == 3", "inner.list.@max == 3", "inner.items.@max.x == 2", "inner.items.a.@max.self == nil",
    "nil.a == nil", "nil.@count == nil", "{}[FIRST].a == nil", "{nil}[FIRST].a == nil", "{nil}[FIRST].@max.self == nil", "$dicts[0].a.b == nil", "$dicts[0].x.y == nil", "$dict['a'].b == nil", "$dict['inner'].a.b == nil", "a[0] == nil", "$nothing[0] == nil", "{}[FIRST][0] == nil",
    "1 + a == nil", "1 + $nothing == nil", "1 + $dict.a == nil", "1 + {nil}[FIRST] == nil", "1 + {}[FIRST] == nil", "-a == nil", "-$nothing == nil", "CAST(a, 'NSString') == nil", "CAST($dict.a, 'NSString') == nil", "CAST({nil}[FIRST], 'NSString') == nil", "abs:(a) == nil", "abs:(nil) == nil", "abs:($nothing) == nil", "sum:(a) == nil", "count:(a) == nil", "ANY a == 1", "ANY {nil} == 1", "ANY $dict.a == 1", "a BETWEEN {1, 2}", "1 BETWEEN a", "1 BETWEEN $dict.a", "2 ** a == 1", "a ** 2 == 0",
]
# a boolean and a number that are equal, in a collection
MEMBERS = ["$truth == 1", "1 == $truth", "$truth IN {1, 2}", "$truth IN $ones", "1 IN {YES, NO}", "1 IN $truths", "{1, 2} CONTAINS $truth", "$truths CONTAINS 1", "$truth IN[c] {1}", "ANY {1, 2} == YES", "ANY $truths == 1", "1 IN {1.0}", "1.0 IN {1}", "YES IN {YES}", "$truth IN $truths", "{1, 2} == {YES, 2}", "{1} == {1.0}", "$truth BETWEEN {1, 1}", "'1' IN {1}", "$ones == $truths", "$truth != 1", "0 IN {NO}", "SUBQUERY({1, 2}, $x, $x == YES).@count == 1"]
LITERALS = ["0x10000000000000000 == 18446744073709551616", "0x10000000000000000 == 1.8446744073709552e19", "0x10000000000000000 == 18446744073709551615", "0x10000000000000000 == -1", "0x10000000000000000 > 0", "0x1FFFFFFFFFFFFFFFF > 0", "0x1FFFFFFFFFFFFFFFF == 0xFFFFFFFFFFFFFFFF", "0x123456789ABCDEF01 == 0x23456789ABCDEF01", "0x123456789ABCDEF01 == 0x123456789ABCDEF0", "$bytes.description == '<616263>'", "$long.description == '<00010203 04050607 0809>'", "$empty.description == '<>'", "$long.description MATCHES '<[0-9a-f ]+>'", "$empty.description == '{length = 0, bytes = 0x}'", "$when.description ENDSWITH '+0000'", "$when.description == '2001-01-02 00:00:00 +0000'", "CAST($when, 'NSString') ENDSWITH '+0000'", "log:(1000) == 3", "log:(1000) > 2.9999999999 AND log:(1000) < 3.0000000001", "log:(100) == 2", "log:(0.01) == -2"]
# sets, for the engines that read them by other rules, each against every one of a few characters
SETS = ["[\\w]", "[\\W]", "[\\s]", "[\\D]", "[^\\d]", "[\\n]", "[\\t-\\r]", "[\\x41-\\x43]", "[\\u0041]", "[\\101]", "[\\0]", "[\\07]", "[\\v]", "[\\b]", "[\\cA]", "[\\-]", "[a\\-c]", "[a-\\c]", "[-]", "[--]", "[---]", "[a--]", "[-a-]", "[-a-c]", "[^-a]", "[^-]", "[a-c-]", "[a-c-e]", "[a-c-e-g]", "[a-]", "[a-a]", "[ab-]", "[&]", "[&&]", "[a&]", "[&a]", "[[a]&]", "[[a]&b]", "[[a]&[b]]", "[[a]&&[a]]", "[[a]-]", "[[a]-b]", "[[ab]-[b]]", "[[ab]-[b]-[a]]", "[[ab]-[b]c]", "[a-[b]]", "[a&[a]]", "[a[b]]", "[[b]a]", "[[a]b-c]", "[[[a]]]", "[^[a]]", "[[^a]]", "[[^a]&[^b]]", "[^^]", "[^a^]", "[^]", "[^]a]", "[]", "[]a]", "[a", "[[a]", "[$]", "[$a]", "[a$]", "[a-$]", "[$-a]", "[$-]", "[^$]", "[{a}]", "[{ab}]", "[{ab}c]", "[{}]", "[a-{b}]", "[{a]", "[a}]", "[\\{]", "[:a]", "[:a:]", "[a:b]", "[[:L:]]", "[[:^L:]]", "[[: L :]]", "[[:L:]-[a]]", "[[:Nope:]]", "[\\p{L}-[a]]", "[\\p{L}&[a]]", "[\\p{L}a]", "[\\P{L}]", "[^\\p{L}]", "[\\p L]", "[\\pL]", "[ a ]", "[a b]", "[#]", "[|]", "[(]", "[*]", "[\\*]", "[.]", "[\\Q-\\E]", "[\\Qa\\E]", "[\\e]", "[\\N{DIGIT ONE}]", "[\\R]", "[\\X]", "[\\a-\\e]"]
MEMBERS_OF_SETS = ["a", "b", "c", "w", "1", "-", "&", "^", "$", "{", " ", "\\", "]", "A", "\n", "\u0001"]
MORE_PATTERNS = [
    ("cluster-joiner", "e\u200d", "\\X"), ("cluster-joiner-apart", "e\u200d", "\\X\\X"), ("cluster-non-joiner", "e\u200c", "\\X"), ("cluster-spacing-mark", "\u0915\u0903", "\\X"), ("cluster-skin", "\U0001f44d\U0001f3fb", "\\X"), ("cluster-prepend", "\u0600a", "\\X"), ("cluster-control", "\u0001\u0301", "\\X"), ("cluster-lines", "\r\n", "\\X"), ("cluster-hangul", "\u1100\u1161\u11a8", "\\X"), ("cluster-selector", "\u2764\ufe0f", "\\X"), ("cluster-conjunct", "\u0915\u094d\u0937", "\\X"), ("cluster-flags", "\U0001f1e8\U0001f1e6\U0001f1e8\U0001f1e6", "\\X\\X"),
    ("end-star", "a", "a$*"), ("end-counted", "a", "a${1}"), ("end-line", "a\n", "a$"), ("end-line-taken", "a\n", "a$."), ("start-line", "a\nb", "a\n^b"), ("end-of-line", "a\nb", "a$\nb"), ("start-line-flag", "a\nb", "(?m)a\n^b"), ("dot-line", "\n", "."), ("dot-line-flag", "\n", "(?s)."), ("dot-return", "\r", "."), ("dot-separator", "\u2028", "."), ("line-in-text", "a\n", "a\n"),
    ("either-short-first", "ab", "a|ab"), ("either-long-first", "ab", "ab|a"), ("lazy-star", "aa", "a*?"), ("lazy-plus", "aa", "a+?"), ("optional-lazy", "a", "a??"), ("either-then", "abc", "(a|ab)(c|bcd)"),
    ("behind-counted", "aab", "aa(?<=a{0,2})b"), ("behind-counted-long", "aab", "aa(?<=a{0,12})b"), ("behind-counted-group", "aab", "aa(?<=(?:a){1,2})b"), ("behind-possessive", "aab", "aa(?<=a{1,2}+)b"), ("empty-loop", "", "(?:){2,}"), ("empty-loop-star", "", "(?:)*"), ("empty-group-loop", "b", "(a|){0,}b"), ("empty-group-counted", "b", "(a|){1,3}b"),
    ("prop-alnum", "a", "\\p{Alnum}"), ("prop-word", "a", "\\p{word}"), ("prop-blank", " ", "\\p{blank}"), ("prop-any-case", "a", "\\p{any}"), ("prop-in-spaces", "\u0e01", "\\p{In Thai}"), ("prop-script-unknown", "a", "\\p{Script=Nope}"), ("prop-emoji-presentation", "\U0001f600", "\\p{Emoji_Presentation}"), ("prop-regional", "\U0001f1e8", "\\p{Regional_Indicator}"), ("prop-graph", "a", "\\p{graph}"), ("prop-id-start", "a", "\\p{ID_Start}"), ("prop-no-value", "a", "\\p{gc=}"), ("prop-l-ampersand", "a", "\\p{L&}"), ("prop-lc", "a", "\\p{LC}"),
]


def questions():
    def ask(name, form, variables=VALUES, **more):
        for sign, word in WORDS:
            name = name.replace(sign, word)
        return {"id": "probe:" + name, "request": json.dumps({"format": form, "variables": variables, **more}, ensure_ascii=False)}

    kinds = list(VALUES)
    for op in ORDER:
        for option in OPTIONS:
            for l in kinds:
                for r in kinds:
                    # the options only matter where there is text
                    if option and "text" not in (l, r):
                        continue
                    yield ask("order:%s%s:%s:%s" % (op, option, l, r), "$%s %s%s $%s" % (l, op, option, r))
    for op in SEARCH:
        for option in ["", "[c]", "[n]"]:
            for k in kinds:
                yield ask("search:%s%s:%s:text" % (op, option, k), "$%s %s%s $text" % (k, op, option))
                yield ask("search:%s%s:text:%s" % (op, option, k), "$text %s%s $%s" % (op, option, k))
        for k in ["digits", "whole", "real", "truth", "nothing", "when", "list"]:
            yield ask("search:%s:%s:whole" % (op, k), "$%s %s $whole" % (k, op))
    for k in kinds:
        for i, bounds in enumerate(["{1, 5}", "{'a', 'b'}", "{nil, 5}", "{1}", "{}", "{1, 5, 9}", "{5, 1}", "$list", "$whole", "$nothing", "{CAST(0, 'NSDate'), CAST(100000, 'NSDate')}"]):
            yield ask("between:%s:%d" % (k, i), "$%s BETWEEN %s" % (k, bounds))
    for q in ["ANY", "SOME", "ALL", "NONE"]:
        for op in ORDER + SEARCH + ["BETWEEN"]:
            for k in ["texts", "list", "nothing", "text", "whole"]:
                for r in ["$text", "$whole", "$nothing", "$list", "$texts"]:
                    if op == "BETWEEN":
                        r = "{0, 2}"
                    yield ask("any:%s:%s:%s:%s" % (q, op, k, "bounds" if op == "BETWEEN" else r), "%s $%s %s %s" % (q, k, op, r))
                    if op == "BETWEEN":
                        break
        yield ask("any:%s:empty" % q, "%s {} == 1" % q)
        yield ask("any:%s:constant" % q, "%s {1, 2} == 1" % q)
        yield ask("any:%s:options" % q, "%s $texts ==[c] 'ABC'" % q)
    for op in ["+", "-", "*", "/", "**"]:
        for l in kinds:
            for r in kinds:
                yield ask("arithmetic:%s:%s:%s" % (op, l, r), "($%s %s $%s) != nil" % (l, op, r))
        for l in CONSTANTS:
            for r in CONSTANTS:
                yield ask("arithmetic:%s:constant:%s:%s" % (op, l, r), "(%s %s %s) != nil" % (CONSTANTS[l], op, CONSTANTS[r]))
    for i, form in enumerate(["$when + 1 == CAST(86401, 'NSDate')", "1 + $when == CAST(86401, 'NSDate')", "$when - 1 == CAST(86399, 'NSDate')", "$when - $when == 0", "$when + $when == CAST(172800, 'NSDate')", "1 - $when == CAST(-86399, 'NSDate')", "CAST(5, 'NSDate') - CAST(1, 'NSDate') == 4", "5 / 2 == 2", "5 / 2 == 2.5", "-5 / 2 == -2", "5.0 / 2 == 2.5", "1 / 0 == 1", "1.0 / 0 > 1", "2 ** 3 == 8", "2 ** -1 == 0.5", "2 ** 64 > 1", "7 - 10 == -3", "9223372036854775807 + 1 < 0", "-$whole == -3", "-$text == 1", "0.1 + 0.2 == 0.3"]):
        yield ask("value:%d" % i, form)
    for to in ["NSNumber", "NSString", "NSDate", "NSData", "NSArray", "Class", "Nope", "NSObject", "NSDecimalNumber", "NSUUID", "NSURL"]:
        for k in kinds:
            yield ask("cast:%s:%s" % (to, k), "CAST($%s, '%s') != nil" % (k, to))
        for k, c in CONSTANTS.items():
            yield ask("cast:%s:constant:%s" % (to, k), "CAST(%s, '%s') != nil" % (c, to))
    for i, form in enumerate(["CAST('12', 'NSNumber') == 12", "CAST('1.5', 'NSNumber') == 1.5", "CAST('x', 'NSNumber') == nil", "CAST('', 'NSNumber') == nil", "CAST(' 1', 'NSNumber') == 1", "CAST('1e3', 'NSNumber') == 1000", "CAST('0x10', 'NSNumber') == 16", "CAST('YES', 'NSNumber') == 1", "CAST($when, 'NSNumber') == 86400", "CAST($when, 'NSString') == '2001-01-02 00:00:00 +0000'", "CAST(3, 'NSString') == '3'", "CAST(2.5, 'NSString') == '2.5'", "CAST(YES, 'NSString') == '1'", "CAST(1e100, 'NSString') == '1e+100'", "CAST(0.1, 'NSString') == '0.1'", "CAST(nil, 'NSString') == nil", "CAST(nil, 'NSNumber') == nil", "CAST(nil, 'NSDate') == nil", "CAST('0', 'NSDate') == CAST(0, 'NSDate')", "CAST('2001-01-01 00:00:00 +0000', 'NSDate') == CAST(0, 'NSDate')"]):
        yield ask("cast-value:%d" % i, form)
    for f, n in FUNCTIONS.items():
        parts = f.split(":")[:-1]
        for name in [None] + [[k] * n for k in kinds]:
            args = [] if name is None else ["$" + k for k in name]
            yield ask("function:%s%s" % (f, "none" if name is None else name[0]), "%s(%s) != nil" % (f, ", ".join(args)))
        yield ask("function:%sconstants" % f, "%s(%s) != nil" % (f, ", ".join(["3"] * n)))
        yield ask("function:%ssplit" % f, "%s(3)%s != nil" % (parts[0] + ":", "".join(" %s:(3)" % p for p in parts[1:])))
    for p in PROPERTIES:
        for k in kinds:
            yield ask("property:%s:%s" % (p, k), "$%s.%s != nil" % (k, p))
            yield ask("property-nil:%s:%s" % (p, k), "$%s.%s == nil" % (k, p))
    for name, text, pattern in PATTERNS:
        for option in ["", "[c]", "[n]"]:
            yield ask("pattern%s:%s" % (option, name), "$text MATCHES%s $pattern" % option, {"text": text, "pattern": pattern})
    for i, (text, pattern) in enumerate(LIKES):
        for option in ["", "[c]", "[d]", "[cd]", "[n]"]:
            yield ask("like%s:%d" % (option, i), "$text LIKE%s $pattern" % option, {"text": text, "pattern": pattern})
    yield from questions_about_text(ask)
    here = {"nothing": None, "dict": {"dictionary": {"x": {"dictionary": {"y": 1}}, "inner": {"dictionary": {"x": 1}}}}, "dicts": [{"dictionary": {"x": {"dictionary": {"z": 1}}}}, {"dictionary": {}}]}
    object = {"dictionary": {"x": 1, "inner": {"dictionary": {"x": 1, "list": [1, 3], "items": [{"dictionary": {"x": 1}}, {"dictionary": {"x": 2}}]}}}}
    for i, form in enumerate(NILS):
        yield ask("nil:%d" % i, form, here, object=object)
    for i, form in enumerate(MEMBERS):
        yield ask("member:%d" % i, form, {"truth": True, "ones": [1, 2], "truths": [True, False]})
    for i, form in enumerate(LITERALS):
        yield ask("literal:%d" % i, form, {"when": {"date": "2001-01-02T00:00:00Z"}, "bytes": {"data": "YWJj"}, "long": {"data": "AAECAwQFBgcICQ=="}, "empty": {"data": ""}})


def questions_about_text(ask):
    def about(name, op, text, pattern):
        return ask(name, "$text %s $pattern" % op, {"text": text, "pattern": pattern})

    for mark in MARKS:
        for op in ["MATCHES[c]", "MATCHES[d]", "LIKE[cd]", "==[c]", "==[d]", "CONTAINS[d]", "BEGINSWITH[d]"]:
            yield about("mark:%s:%x" % (op, mark), op, "a" + chr(mark), "a")
        yield about("mark-first:%x" % mark, "MATCHES[d]", chr(mark) + "a", "a")
        yield about("mark-in-pattern:%x" % mark, "MATCHES[d]", "a", "a" + chr(mark))
    for i, (one, other) in enumerate(CASES):
        for op in ["==[c]", "MATCHES[c]", "CONTAINS[c]", "CONTAINS[d]", "BEGINSWITH[c]", "ENDSWITH[c]", "LIKE[cd]", "==[d]"]:
            yield about("case:%s:%d" % (op, i), op, one, other)
            yield about("case-back:%s:%d" % (op, i), op, other, one)
        yield about("case:flag:%d" % i, "MATCHES", one, "(?i)" + other)
        yield about("case-back:flag:%d" % i, "MATCHES", other, "(?i)" + one)
    for i, (one, other) in enumerate(ORDERED):
        for option in ["", "[c]", "[d]", "[n]", "[cd]"]:
            for op in ["<", ">"]:
                yield about("ordered:%s%s:%d" % (op, option, i), op + option, one, other)
    for i, (text, part) in enumerate(STARTS):
        for op in ["BEGINSWITH", "ENDSWITH", "CONTAINS"]:
            for option in ["", "[c]", "[d]", "[n]"]:
                yield about("part:%s%s:%d" % (op, option, i), op + option, text, part)
    for i, (text, part) in enumerate(WHOLES):
        for op in ["BEGINSWITH", "ENDSWITH", "CONTAINS"]:
            for option in ["", "[c]", "[d]", "[cd]", "[n]"]:
                yield about("whole:%s%s:%d" % (op, option, i), op + option, text, part)
    for sign in map(chr, SIGNS):
        for name, op, text, part in [("in", "CONTAINS", "\u0915" + sign, "\u0915"), ("in-marks", "CONTAINS[d]", "\u0915" + sign, "\u0915"), ("alone", "CONTAINS", "\u0915" + sign, sign), ("joins", "CONTAINS", "\u0915" + sign + "\u0915", "\u0915" + sign), ("end-marks", "ENDSWITH[d]", "\u0915" + sign + "\u0915", "\u0915" + sign)]:
            yield about("sign:%s:%x" % (name, ord(sign)), op, text, part)
    for i, pattern in enumerate(SETS):
        for c in MEMBERS_OF_SETS:
            yield about("set:%d:%x" % (i, ord(c)), "MATCHES", c, pattern)
    for name, text, pattern in MORE_PATTERNS:
        yield about("pattern:" + name, "MATCHES", text, pattern)


# questions_about_dotted_keys asks where a key that has a dot in it is found by a key path, and what the parentheses in (a.b)[0] change.
def questions_about_dotted_keys():
    def wire(v):
        if isinstance(v, dict):
            return {"dictionary": {name: wire(item) for name, item in v.items()}}
        return [wire(item) for item in v] if isinstance(v, list) else v

    def about(name, form, object, **more):
        return {"id": "probe:dotted:" + name, "request": json.dumps({"format": form, "object": wire(object), **more}, ensure_ascii=False)}

    whole, parts = {"b.c": "whole"}, {"b": {"c": "parts"}}
    for name, o in [("whole", whole), ("parts", parts), ("both", {**whole, **parts}), ("null-whole", {"b.c": None, "b": {"c": "parts"}}), ("null-parts", {"b": {"c": None}}), ("first-only", {"b": 1}), ("none", {"z": 1})]:
        yield about(name + ":whole", "b.c == 'whole'", o)
        yield about(name + ":parts", "b.c == 'parts'", o)
        yield about(name + ":nil", "b.c == nil", o)
        yield about(name + ":self", "SELF.b.c == 'whole'", o)
        yield about(name + ":variable", "$v.b.c == 'whole'", {"z": 1}, variables={"v": wire(o)})
        yield about(name + ":argument", "%K == 'whole'", o, arguments=[{"keypath": "b.c"}])
        yield about(name + ":subscript", "SELF['b.c'] == 'whole'", o)
        yield about(name + ":inner", "a.b.c == 'whole'", {"a": o})
        yield about(name + ":inner-parens", "(a).b.c == 'whole'", {"a": o})
        yield about(name + ":item", "l[0].b.c == 'whole'", {"l": [o]})
        yield about(name + ":items", "l.b.c == {'whole'}", {"l": [o]})
        yield about(name + ":any", "ANY l.b.c == 'whole'", {"l": [o]})
        yield about(name + ":subquery", "SUBQUERY(l, $x, $x.b.c == 'whole').@count == 1", {"l": [o]})
        yield about(name + ":quoted", "#b.#c == 'whole'", o)
    for name, o in [("first-two", {"a.b": {"c": "whole"}}), ("all", {"a.b.c": "whole"}), ("last-two", {"a": {"b.c": "whole"}}), ("all-and-last", {"a.b.c": "whole", "a": {"b.c": "parts"}}), ("first-and-last", {"a.b": {"c": "parts"}, "a": {"b.c": "whole"}}), ("deep", {"a": {"b": {"c": "whole"}}})]:
        yield about("three:" + name, "a.b.c == 'whole'", o)
        yield about("three-nil:" + name, "a.b.c == nil", o)
    for name, form, o in [
        ("count", "b.c.@count == 2", {"b.c": [1, 2]}), ("count-key", "b.@count == 7", {"b.@count": 7, "b": [1]}), ("length", "b.c.length == 5", whole), ("length-key", "b.length == 7", {"b.length": 7, "b": "x"}), ("sum", "l.@sum.b.c == 3", {"l": [{"b.c": 1}, {"b.c": 2}]}), ("max", "l.@max.b.c == 2", {"l": [{"b.c": 1}, {"b.c": 2}]}),
        ("union", "l.@distinctUnionOfObjects.b.c == {1}", {"l": [{"b.c": 1}, {"b.c": 1}]}), ("at-key", "@b.c == 7", {"@b.c": 7}), ("at-inner", "b.@c == 7", {"b.@c": 7}), ("index", "b.c[0] == 1", {"b.c": [1]}), ("index-parens", "(b.c)[0] == 1", {"b.c": [1]}), ("key-index", "b.c['d'] == 1", {"b.c": {"d": 1}}),
        ("reverse", "com.apple.x == 1", {"com.apple.x": 1}), ("reverse-two", "p.com.apple.x == 1", {"p": {"com.apple.x": 1}}), ("not-text", "b.c == 'whole'", {"b": "x", "b.c": "whole"}), ("self-key", "b.self == 'whole'", {"b.self": "whole", "b": "x"}), ("in", "'x' IN b.c", {"b.c": ["x"]}), ("order", "b.c > 1", {"b.c": 2, "b": {"c": 0}}),
        ("function", "FUNCTION(SELF, 'valueForKeyPath:', 'b.c') == 'whole'", whole), ("function-key", "FUNCTION(SELF, 'valueForKey:', 'b.c') == 'whole'", whole),
    ]:
        yield about(name, form, o)
    for name, form in [
        ("paren", "(a.b)[0] == 1"), ("bare", "a.b[0] == 1"), ("paren-last", "(a.b)[LAST] == 2"), ("bare-last", "a.b[LAST] == 2"), ("paren-size", "(a.b)[SIZE] == 2"), ("bare-size", "a.b[SIZE] == 2"), ("paren-first", "(self.b)[FIRST] == 5"), ("bare-first", "self.b[FIRST] == 5"), ("paren-key", "(a.k)['m'] == 1"), ("bare-key", "a.k['m'] == 1"),
        ("one", "(b)[0] == 5"), ("one-bare", "b[0] == 5"), ("then-key", "(a.k).m == 1"), ("then-bare", "a.k.m == 1"), ("two", "((a.b))[0] == 1"), ("variable", "($v.b)[0] == 1"), ("variable-bare", "$v.b[0] == 1"), ("text", "('s'.length)[0] == 1"), ("text-bare", "'s'.length[0] == 1"), ("list-then", "(l[0].b)[0] == 1"), ("list-bare", "l[0].b[0] == 1"),
        ("mid", "(a.b[0])[0] == 1"), ("sum", "(a.b)[0] + 1 == 2"), ("ANY", "ANY (l.b)[0] == 1"),
    ]:
        yield about("shape:" + name, form, {"a": {"b": [1, 2], "k": {"m": 1}}, "b": [5], "l": [{"b": [1]}]}, variables={"v": wire({"b": [1]})})


# questions_about_the_byte_order_mark asks what is left of a U+FEFF in a quoted string, by where in it that is, how it is written and what the string is for, and of a U+FFFE.
def questions_about_the_byte_order_mark():
    def about(name, form, object=None, **more):
        return {"id": "probe:byte-order-mark:" + name, "request": json.dumps({"format": form, **({"object": {"dictionary": object}} if object else {}), **more}, ensure_ascii=False)}

    def places(m):
        return {"start": m + "foo", "two": m + m + "foo", "middle": "f" + m + "oo", "end": "foo" + m, "alone": m, "two-alone": m + m}

    mark = "\ufeff"
    kept, left = places(mark), places("")
    for spelling, m in [("itself", mark), ("escape", "\\ufeff"), ("bytes", "\\xef\\xbb\\xbf")]:
        for place, s in places(m).items():
            for quotes, q in [("single", "'"), ("double", '"')]:
                yield about("%s:%s:%s:without" % (spelling, place, quotes), "a == " + q + s + q, {"a": left[place]})
                yield about("%s:%s:%s:with" % (spelling, place, quotes), "a == " + q + s + q, {"a": kept[place]})
        for quotes, q in [("single", "'"), ("double", '"')]:
            for name, form in [("one", m + "f*"), ("two", m + m + "f*"), ("alone", m)]:
                yield about("%s:like:%s:%s:without" % (spelling, name, quotes), "a LIKE " + q + form + q, {"a": "" if name == "alone" else "foo"})
                yield about("%s:like:%s:%s:with" % (spelling, name, quotes), "a LIKE " + q + form + q, {"a": mark if name == "alone" else mark + "foo"})
            for name, digits in [("one", m + "5"), ("two", m + m + "5"), ("end", "5" + m), ("alone", m)]:
                yield about("%s:cast:%s:%s" % (spelling, name, quotes), "CAST(" + q + digits + q + ", 'NSNumber') == 5")
            for name, k in [("one", m + "b"), ("two", m + m + "b"), ("end", "b" + m), ("alone", m)]:
                o = {"a": {"dictionary": {"b": 1, mark + "b": 2, mark * 2 + "b": 3, "b" + mark: 4, mark: 5, "": 6}}}
                yield about("%s:key:%s:%s" % (spelling, name, quotes), "a." + q + k + q + " == 1", o)
                yield about("%s:subscript:%s:%s" % (spelling, name, quotes), "a[" + q + k + q + "] == 1", o)
    for place, s in kept.items():
        yield about("argument:%s:without" % place, "a == %@", {"a": left[place]}, arguments=[{"value": s}])
        yield about("argument:%s:with" % place, "a == %@", {"a": s}, arguments=[{"value": s}])
    yield about("argument:like:without", "a LIKE %@", {"a": "foo"}, arguments=[{"value": mark + "f*"}])
    yield about("argument:like:with", "a LIKE %@", {"a": mark + "foo"}, arguments=[{"value": mark + "f*"}])
    yield about("argument:cast", "CAST(%@, 'NSNumber') == 5", arguments=[{"value": mark + "5"}])
    yield about("argument:key", "%K == 1", {"b": 1, mark + "b": 2}, arguments=[{"keypath": mark + "b"}])
    for spelling, m in [("itself", "\ufffe"), ("escape", "\\ufffe"), ("bytes", "\\xef\\xbf\\xbe")]:
        for quotes, q in [("single", "'"), ("double", '"')]:
            yield about("other:%s:%s:without" % (spelling, quotes), "a == " + q + m + "foo" + q, {"a": "foo"})
            yield about("other:%s:%s:with" % (spelling, quotes), "a == " + q + m + "foo" + q, {"a": "\ufffefoo"})


# questions_about_late_words asks where the two words that only some releases reserve can stand without a #.
def questions_about_late_words():
    for w in ["apply", "APPLY", "Apply", "tokenmatches", "TOKENMATCHES", "TokenMatches"]:
        o = {"dictionary": {w: 1, "k": 1, "a": {"dictionary": {w: 1}}, "l": {"dictionary": {"k": 1}}}}
        for name, form, more in [
            ("left", w + " == 1", {}), ("right", "1 == " + w, {}), ("after-dot", "a." + w + " == 1", {}), ("before-dot", w + ".k == nil", {}), ("subscript", "l[" + w + "] == 1", {"object": {"dictionary": {w: "k", "l": {"dictionary": {"k": 1}}}}}),
            ("variable", "$" + w + " == 1", {"variables": {w: 1}}), ("escaped", "#" + w + " == 1", {}), ("escaped-after-dot", "a.#" + w + " == 1", {}), ("item", "1 IN {" + w + ", 2}", {}), ("item-escaped", "1 IN {#" + w + ", 2}", {}),
            ("argument", "%K == 1", {"arguments": [{"keypath": w}]}), ("argument-after-dot", "%K == 1", {"arguments": [{"keypath": "a." + w}]}), ("argument-in-item", "1 IN {%K, 2}", {"arguments": [{"keypath": w}]}),
        ]:
            yield {"id": "probe:late-word:%s:%s" % (name, w), "request": json.dumps({"format": form, "object": o, **more})}


# questions_about_casts_of_numbers asks what is left of a number that the class of a cast can't hold, and what an NSDecimalNumber takes from text that is more than a number.
def questions_about_casts_of_numbers():
    def about(name, **request):
        return {"id": "probe:cast-of-number:" + name.replace("+", ""), "request": json.dumps(request)}

    texts = ["5x", "12.5x", "5a", "5e", "5e3x", "0x0", "0x1F", "0X1F", "-0x1F", "0x", "x5", "1F", "50.9e804", "1e300", "-1e300", "1e-300", "1e127", "1e128", "1e-128", "1e-129", "nan", "NaN", "inf", "infinity"]
    for t in texts:
        for name, form, more in [("literal", "'" + t + "'", {}), ("argument", "%@", {"arguments": [{"value": t}]}), ("key", "a", {"object": {"dictionary": {"a": t}}})]:
            cast = "CAST(" + form + ", 'NSDecimalNumber')"
            yield about("text:%s:value:%s" % (name, t), expression=cast, **more)
            yield about("text:%s:is-0:%s" % (name, t), format=cast + " == 0", **more)
        yield about("text:literal:is-31:" + t, format="CAST('" + t + "', 'NSDecimalNumber') == 31")
    for n in ["NaN", "+Inf", "-Inf", "1e300", "-1e300", "1e-300", "1e127", "1e128", "1e-128", "1e-129", "1e17", "1e18", "1e19", "-1e19", "1e20"]:
        for name, form, more in [("argument", "%@", {"arguments": [{"value": {"real": n}}]}), ("key", "a", {"object": {"dictionary": {"a": {"real": n}}}})]:
            for kind in ["NSDate", "NSDecimalNumber"]:
                cast = "CAST(" + form + ", '" + kind + "')"
                yield about("%s:%s:value:%s" % (kind, name, n), expression=cast, **more)
                yield about("%s:%s:back:%s" % (kind, name, n), expression="CAST(" + cast + ", 'NSNumber')", **more)
                yield about("%s:%s:is-0:%s" % (kind, name, n), format=cast + " == CAST(0, '" + kind + "')", **more)


def wire(v):
    """A value as a request has it. A set is written as {"set": [...]} and a date as {"date": ...} already."""
    if isinstance(v, float):
        return {"real": repr(v)}
    if isinstance(v, bytes):
        return {"data": base64.b64encode(v).decode()}
    if isinstance(v, list):
        return [wire(item) for item in v]
    if isinstance(v, dict):
        tagged = len(v) == 1 and next(iter(v)) in ("set", "date", "decimal", "float")
        return {k: wire(item) if k == "set" else item for k, item in v.items()} if tagged else {"dictionary": {k: wire(item) for k, item in v.items()}}
    return v


def about(name, object=None, **request):
    return {"id": "probe:" + name, "request": json.dumps({**request, **({} if object is None else {"object": wire(object)})}, ensure_ascii=False)}


def quoted(text):
    return "'" + text.replace("\\", "\\\\").replace("'", "\\'").replace("\n", "\\n") + "'"


# Unicode's properties that have names for their values, with the values that a character can have which isn't in a script of its own
GENERAL = "Lu Ll Lt Lm Lo Mn Me Mc Nd Nl No Zs Zl Zp Cc Cf Co Cn Pd Ps Pe Pc Po Sm Sc Sk So Pi Pf".split()
NAMED = {
    "bc": "L R EN ES ET AN CS B S WS ON LRE LRO AL RLE RLO PDF NSM BN",
    "ea": "N A H F Na W",
    "lb": "XX AI AL B2 BA BB BK CB CL CM CR EX GL HY ID IN IS LF NS NU OP PO PR QU SA SG SP SY ZW NL WJ CP",
    "nt": "None De Di Nu",
    "GCB": "Other Control CR Extend LF L LV LVT T V SM PP",
    "WB": "Other LE FO KA ML MN NU EX Extend NL MB SQ",
    "SB": "Other AT CL FO LO NU LE SE SP ST UP SC EX",
    "dt": "None can com enc fin font fra init iso med nar nb sml sqr sub sup vert wide",
    "ccc": "NR ATA DB A B BR 18 107",
    "sc": "Zyyy Zinh Zzzz Latn Grek",
    "jt": "U C D L R T",
    "hst": "NA L V T LV LVT",
    "nv": "0 13 14 15 1",
    "blk": "PUA",
}
BINARY = "Alphabetic White_Space Uppercase Lowercase Math Dash Hyphen Diacritic Extender Ideographic Hex_Digit ASCII_Hex_Digit ID_Start ID_Continue XID_Start XID_Continue Default_Ignorable_Code_Point Deprecated Grapheme_Extend Grapheme_Base Grapheme_Link Noncharacter_Code_Point Pattern_Syntax Pattern_White_Space Quotation_Mark Soft_Dotted Terminal_Punctuation Sentence_Terminal Variation_Selector Radical Bidi_Control Bidi_Mirrored Join_Control Case_Sensitive Cased Case_Ignorable Changes_When_Casefolded Emoji Extended_Pictographic".split()
POSIX = "alnum alpha blank cntrl digit graph lower print punct space upper xdigit word".split()
CLASSES = [r"\w", r"\d", r"\s", r"\h", r"\v", r"\R", r"\X", ".", r"\p{Assigned}", r"\p{Any}"]


# questions_about_apples_characters asks which of the characters from U+F7F0 to U+F8FF have a property. They are for private use, but Apple has given them meanings, such as its logo.
def questions_about_apples_characters():
    each = [chr(c) for c in range(0xF7F0, 0xF900)]
    alone = {"texts": each}

    def having(name, pattern, object=alone):
        return about("apples-characters:" + name, object, expression="SUBQUERY(texts, $c, $c MATCHES %s)" % quoted(pattern))

    for value in GENERAL:
        yield having("gc:" + value, r"\p{%s}" % value)
    for name, values in NAMED.items():
        for value in values.split():
            yield having("%s:%s" % (name, value), r"\p{%s=%s}" % (name, value))
    for name in BINARY:
        yield having("binary:" + name.replace("_", "-"), r"\p{%s}" % name)
    for name in POSIX:
        yield having("posix:" + name, "[[:%s:]]" % name)
    for i, pattern in enumerate(CLASSES):
        yield having("class:%d" % i, pattern)
    # what is next to it: a letter, a mark, a digit, a space, or the same again
    for name, before, after in [("after-letter", "a", ""), ("before-letter", "", "a"), ("before-mark", "", "\u0301"), ("after-digit", "1", ""), ("after-space", " ", "")]:
        texts = {"texts": [before + c + after for c in each]}
        for i, pattern in enumerate([r".\b.", r"(?w).\b.", r"\X"]):
            yield having("%s:%d" % (name, i), pattern, texts)
    for i, pattern in enumerate([r".\b.", r"(?w).\b.", r"\X"]):
        yield having("twice:%d" % i, pattern, {"texts": [c + c for c in each]})


ACCENTED = ["\u00c9t\u00e9", "E\u0301te\u0301", "\u0153uvre", "\u00c6ther", "\ufb01n", "\ufb06", "\uff21\uff22\uff23", "\uff11\uff12", "\u00df", "\u1e9e", "Stra\u00dfe", "\u0130stanbul", "ISTANBUL", "\u0131", "\u03a3\u03af\u03c3\u03c5\u03c6\u03bf\u03c2", "\u039f\u0394\u039f\u03a3", "\u0386", "\u0390", "\u1fbc", "\u1fb3", "\u00d1", "\u00f8", "\u0141", "\u0111", "\ud55c\uae00", "\u304c\u30ac", "\uff76\uff9e", "\u212b", "\u212a", "\u00b2", "\u2460", "\u2122", "a\u0301\u0323", "\u0419", "\u0451", "\ufb2a", "\u0642\u064f", "\u0939\u093f\u0928\u094d\u0926\u0940", "", " A b ", "a\u00adb", "a\u200db", "\U0001f600", "\u01c5", "\u0149", "\u2163", "\u338f", "\u017f", "\u0345", "\u13a0\uab70", "\u10d0\u1c90", "\U0001d400", "\u0e01\u0e33", "\u3000", "a\nB", "\u01f0", "\u1e96", "\u00c5\u0327", "\u0958",
    # what gets longer and what gets shorter in one text
    "\ufb01\u00e9x", "e\u0301\ufb01", "\ufb01e\u0301", "\U0001d400\U0001d401c", "\uff21\u0301\u00df", "E\u0301xE\u0301y", "\u00df\u00df\u00df", "\ufb03", "a\u0301b\u0301c\u0301", "\u334d", "\u0301", "a\u0301\u0323b", "\ufdfa", "\U0001d400\u00df", "\u00dfe\u0301e\u0301", "ab\u0301cde", "x\U0001d400\ufb01y"]
OTHERS = {"number": 5, "real": 2.5, "truth": True, "null": None, "list": ["\u00c9", "b"], "texts": {"set": ["\u00c9"]}, "date": {"date": "2001-01-02T00:00:00Z"}, "data": b"abc", "dictionary": {"k": "\u00c9"}}


# questions_about_canonical asks for the value of canonical:, which Apple has no documentation for.
def questions_about_canonical():
    for i, text in enumerate(ACCENTED):
        yield about("canonical:text:%d" % i, {"a": text}, expression="canonical:(a)")
    for kind, value in OTHERS.items():
        yield about("canonical:" + kind, {"a": value}, expression="canonical:(a)")
    forms = ["canonical:('\u00c9T\u00c9') == 'ete'", "canonical:(a) == canonical:(b)", "canonical('A') == 'a'", "Canonical:('A') == 'a'", "canonical:() == 'a'", "canonical:(nope) == nil", "canonical:(nil) == nil", "canonical == 1", "canonical:(a) IN {'ete'}", "canonical:(canonical:(a)) == 'ete'", "ANY canonical:(l) == 'e'"]
    for i, form in enumerate(forms):
        yield about("canonical:format:%d" % i, {"a": "\u00c9T\u00c9", "b": "ete", "l": ["\u00c9"], "canonical": 1}, format=form)


TYPES = [("public.jpeg", "public.jpeg"), ("public.jpeg", "PUBLIC.JPEG"), ("Public.Jpeg", "pUBLIC.jPEG"), ("public.jpeg", "public.image"), ("public.jpeg", "public.png"), ("public.jpeg", "jpeg"), ("public.jpeg", "public.jpeg "), ("a", "a"), ("a", "A"), ("a", "b"), ("", ""), ("", "a"), ("\u00e9", "\u00c9"), ("\u00e9", "e"), ("\u00e9", "e\u0301"), ("\u00c9", "e\u0301"), ("\u00df", "SS"), ("\u00df", "\u1e9e"), ("\u0131", "I"), ("\u0130", "i"), ("\u03c3", "\u03c2"), ("\u03a3", "\u03c2"), ("\uff21", "\uff41"), ("\uff21", "A"), ("\ufb01", "FI"), ("\u212a", "k"), ("dyn.ah62d4rv4ge80c6dp", "DYN.AH62D4RV4GE80C6DP"), ("a\u0000b", "a\u0000c")]


# questions_about_types asks what UTI-EQUALS compares.
def questions_about_types():
    for i, (one, other) in enumerate(TYPES):
        yield about("type:%d" % i, {"a": one, "b": other}, format="a UTI-EQUALS b")
        if one != other:
            yield about("type-back:%d" % i, {"a": other, "b": one}, format="a UTI-EQUALS b")
    for kind, value in OTHERS.items():
        yield about("type:left:" + kind, {"a": value, "b": "e"}, format="a UTI-EQUALS b")
        yield about("type:right:" + kind, {"a": "e", "b": value}, format="a UTI-EQUALS b")
        yield about("type:both:" + kind, {"a": value}, format="a UTI-EQUALS a")
    forms = ["nope UTI-EQUALS 'a'", "'a' UTI-EQUALS nope", "nope UTI-EQUALS nope", "nil UTI-EQUALS nil", "nil UTI-EQUALS ''", "'A' UTI-EQUALS 'a'", "'A' uti-equals 'a'", "'A' Uti-Equals 'a'", "'A' UTI-EQUALS[c] 'a'", "'A' UTI-EQUALS[cd] 'a'", "'A' UTI-EQUALS[n] 'a'", "NOT 'A' UTI-EQUALS 'a'", "ANY l UTI-EQUALS 'A'", "ALL l UTI-EQUALS 'A'", "NONE l UTI-EQUALS 'A'", "SOME l UTI-EQUALS 'c'", "ANY nope UTI-EQUALS 'a'", "ALL {} UTI-EQUALS 'a'", "'A' UTI-EQUALS 'a' AND 1 == 1", "('A') UTI-EQUALS ('a')", "'A' UTI -EQUALS 'a'", "'A' UTI-EQUALS'a'", "SUBQUERY(l, $i, $i UTI-EQUALS 'A').@count == 1", "$v UTI-EQUALS 'x'", "'A' == 'a' UTI-EQUALS 'a'"]
    for i, form in enumerate(forms):
        yield about("type:format:%d" % i, {"l": ["a", "b"]}, format=form, variables={"v": "X"})


# questions_about_random_numbers asks what is so of every random number, so that the answer is the same each time.
def questions_about_random_numbers():
    given = {"l": [5], "many": list(range(40)), "z": None, "d": {"date": "2001-01-02T00:00:00Z"}}
    arguments = ["5", "1", "0", "2", "-1", "-5", "2.5", "0.5", "1.5", "-2.5", "'5'", "'abc'", "nil", "nope", "z", "YES", "{5}", "l", "d", "4294967295", "4294967296", "4294967297", "9223372036854775807", "1e20", "1 + 1", "", "-3", "2.9"]
    for i, argument in enumerate(arguments):
        for j, check in enumerate(["%s >= 0", "%s <= 4294967295"]):
            yield about("random:%d:%d" % (i, j), given, format=check % ("randomn:(%s)" % argument))
    for argument, below in [("5", 5), ("2", 2), ("1", 1), ("-1", 1), ("-5", 5), ("2.5", 2), ("1.5", 1), ("-2.5", 2), ("YES", 1), ("1 + 1", 2), ("-3", 3), ("2.9", 2)]:
        yield about("random:in-range:" + argument.replace(" ", "").replace("+", "-and-"), given, format="SUBQUERY(many, $i, randomn:(%s) IN {%s}).@count == 40" % (argument, ", ".join(map(str, range(below)))))
    # each number below 5, 3 and 2 comes up in 200 tries
    for argument, below in [("5", 5), ("-3", 3), ("2.9", 2)]:
        for number in range(below):
            yield about("random:comes-up:%s:%d" % (argument, number), {"many": list(range(200))}, format="SUBQUERY(many, $i, randomn:(%s) == %d).@count > 0" % (argument, number))
    many = {"l": list(range(40))}
    forms = ["SUBQUERY(l, $i, randomn:(3) IN {0, 1, 2}).@count == 40", "SUBQUERY(l, $i, randomn:(3) == 1).@count IN {0, 40}", "SUBQUERY(l, $i, randomn:(1000000) == randomn:(1000000)).@count < 20", "SUBQUERY(l, $i, randomn:(1000000) == trunc:(randomn:(1000000))).@count < 20", "SUBQUERY(l, $i, randomn:(1000000) IN {0, 1, 2, 3}).@count < 20"]
    forms += ["randomn(5) < 5", "RANDOMN:(5) < 5", "randomn == nil", "random:(5) < 5", "random:() < 5", "random(5) < 5", "RANDOM() < 5", "random == nil"]
    forms += ["random() != nil", "random() >= 0", "random() <= 1", "random() < 1", "random() < 0", "random() == random()", "random() IN {0, 1}", "SUBQUERY(l, $i, random() >= 0 AND random() <= 1).@count == 40", "SUBQUERY(l, $i, random() IN {0, 1}).@count < 20", "SUBQUERY(l, $i, random() < 0.5).@count BETWEEN {1, 39}", "{random(), random()}.@count == 2", "random() + 1 BETWEEN {1, 2}", "SUBQUERY(l, $i, random() == random()).@count < 20", "random()>=0"]
    for i, form in enumerate(forms):
        yield about("random:format:%d" % i, many, format=form)


CALLS = ["add: to:(1, 2)", "add :to:(1, 2)", "add : to : (1, 2)", "add:to :(1, 2)", "add:to: (1, 2)", "add:\tto:(1, 2)", "add:\nto:(1, 2)", "add:\u00a0to:(1, 2)", "add:  to:(1, 2)", "add::to:(1, 2)", "add:to(1, 2)", "add: to(1, 2)", "add to:(1, 2)", "add: :to:(1, 2)", "ADD: TO:(1, 2)", "add: from:(1, 2)", "from: subtract:(1, 2)", "raise: toPower:(2, 3)", "abs :(-1)", "abs: (-1)", "abs : (-1)", "abs\t:(-1)", "abs(-1)", "abs (-1)", "count :({1, 2})", "sum : ({1, 2})", "uppercase :('a')", "objectFrom: withIndex:({7, 8}, 1)", "now ()", "now( )", "modulus: by:(7, 4)", "bitwiseAnd: with:(6, 3)", "a :(1)", "a : to:(1, 2)", "add:to:(1 , 2)", "add:to:( 1, 2 )", "add : to:(1)(2)", "add: to:(add: to:(1, 2), 3)", "abs :(abs :(-1))", "abs: a", "lowercase :('A').length"]


# questions_about_calls asks where a space can be in the name of a function.
def questions_about_calls():
    for i, call in enumerate(CALLS):
        # the time is never the same
        yield about("call:%d" % i, {"a": 5}, **({"format": call + " != nil"} if call.startswith("now") else {"expression": call}))


METHODS = ["uppercaseString", "lowercaseString", "capitalizedString", "lastPathComponent", "pathExtension", "stringByDeletingLastPathComponent", "stringByDeletingPathExtension", "pathComponents", "stringByRemovingPercentEncoding", "description", "stringValue", "self", "base64Encoding", "firstObject", "lastObject", "allObjects", "allKeys", "allValues", "decomposedStringWithCanonicalMapping", "precomposedStringWithCompatibilityMapping", "nope"]
RECEIVERS = {"text": "a b/\u00c9t%C3%A9.txt", "number": 5, "real": 2.5, "truth": True, "missing": ..., "null": None, "list": ["b", 1], "one": {"k": 1}, "members": {"set": [1]}, "data": b"abc", "date": {"date": "2001-01-02T00:00:00Z"}}


# questions_about_methods asks what FUNCTION gives for methods without arguments that give an object.
def questions_about_methods():
    for method in METHODS:
        for kind, value in RECEIVERS.items():
            yield about("method:%s:%s" % (method, kind), {} if value is ... else {"a": value}, expression="FUNCTION(a, '%s')" % method)
    forms = ["FUNCTION(a, k) == 'AB'", "FUNCTION(a, $v) == 'AB'", "FUNCTION('ab', 'uppercaseString') == 'AB'", "FUNCTION(nil, 'uppercaseString') == nil", "FUNCTION(5, 'stringValue') == '5'", "FUNCTION(a, \"uppercaseString\") == 'AB'", "FUNCTION(a, 'uppercaseString').length == 2", "FUNCTION(FUNCTION(a, 'uppercaseString'), 'lowercaseString') == 'ab'", "ANY FUNCTION(l, 'self') == 1", "FUNCTION(SELF, 'allKeys').@count == 3", "FUNCTION(a, 'uppercase') == 'AB'", "FUNCTION(a, '') == 'AB'", "FUNCTION(a, nil) == 'AB'", "FUNCTION(a, 5) == 'AB'", "function(a, 'uppercaseString') == 'AB'", "FUNCTION (a, 'uppercaseString') == 'AB'", "FUNCTION(a, 'uppercase' ) == nil", "FUNCTION(a) == nil", "FUNCTION() == nil"]
    for i, form in enumerate(forms):
        yield about("method:format:%d" % i, {"a": "ab", "k": "uppercaseString", "l": [1, 2]}, format=form, variables={"v": "uppercaseString"})


# each character of a list on its own shows which of them need quotes in the description of a list
SIGNS_OF_TEXT = {"ascii": [chr(c) for c in range(0x20, 0x7F)], "control": [chr(c) for c in range(1, 0x20)] + ["\x7f"], "after-letter": ["a" + chr(c) for c in range(0x20, 0x7F)], "digits": ["1", "12", "1.5", "-1", "1a", "a1"], "other": ["", "\u00e9", "\u0080", "\u00a0", "\u4e00", "\u2028", "\ufeff", "\U0001f600", "e\u0301", "abc def", "a\u0000b", "YES", "null", "<null>", "nil", "(1)", "a = b", "NSNull"]}
DESCRIBED = {
    "one": [1], "two": [1, 2], "none": [], "reals": [1.5, 0.1, 1.0, 1e20, 1e-7, -0.0, 123456789.123456789], "truths": [True, False], "large": [2**63 - 1, -(2**63), 0], "null": [None], "null-and-number": [None, 1], "nan": [{"decimal": "NaN"}], "decimal": [{"decimal": "0.1"}, {"decimal": "12"}], "float": [{"float": "0.1"}, {"float": "1.5"}], "date": [{"date": "2001-01-02T03:04:05Z"}], "data": [b"abc"], "data-long": [bytes(range(40))], "data-none": [b""],
    "text": ["a"], "texts": ["a", "b c", "d"], "quote": ['a"b'], "single-quote": ["a'b"], "backslash": ["a\\b"], "line": ["a\nb"], "tab": ["a\tb"], "accent": ["\u00e9"], "emoji": ["\U0001f600"], "long": ["a" * 100],
    "nested": [[1, 2], [3]], "nested-none": [[]], "nested-two-none": [[], []], "deep": [[[1]]], "deeper": [[[[1, 2]], 3]], "nested-text": [["b c"]], "nested-null": [[None]], "nested-date": [[{"date": "2001-01-02T03:04:05Z"}]], "nested-data": [[b"abc"]],
    "with-dictionary": [{"k": 1}], "with-empty-dictionary": [{}], "with-nested-dictionary": [{"k": [1, {"j": "b c"}]}], "with-set": [{"set": [1]}], "with-empty-set": [{"set": []}], "with-nested-set": [{"set": [[1, 2]]}],
    "dictionary": {"k": 1}, "dictionary-none": {}, "dictionary-text": {"k k": "a b"}, "dictionary-list": {"k": [1, 2]}, "dictionary-nested": {"k": {"j": {"i": 1}}}, "dictionary-null": {"k": None}, "dictionary-accent": {"\u00e9": "\u00e9"}, "dictionary-none-in": {"k": {}}, "dictionary-list-none": {"k": []}, "dictionary-set": {"k": {"set": [1]}}, "dictionary-two": {"b": 1, "a": 2}, "dictionary-date": {"k": {"date": "2001-01-02T03:04:05Z"}}, "dictionary-data": {"k": b"abc"}, "dictionary-empty-key": {"": 1}, "dictionary-digit-key": {"1": 1},
}


# questions_about_descriptions asks for the text that a CAST to NSString makes of a value.
def questions_about_descriptions():
    for name, texts in SIGNS_OF_TEXT.items():
        yield about("described:signs:" + name, {"a": texts}, expression="CAST(a, 'NSString')")
        # which of them are written as they are: each on its own, since a character can change what is around it
        yield about("described:each:" + name, {"a": [[t] for t in texts]}, expression="SUBQUERY(a, $t, CAST($t, 'NSString') CONTAINS '\"')")
    for name, value in DESCRIBED.items():
        yield about("described:" + name, {"a": value}, expression="CAST(a, 'NSString')")
        yield about("described:property:" + name, {"a": value}, expression="a.description")
    for name, value in {"set-one": {"set": [1]}, "set-none": {"set": []}, "set-text": {"set": ["b c"]}, "set-list": {"set": [[1]]}}.items():
        # on 10.4 the text of a set begins with its address
        yield about("described:%s:end" % name, {"a": value}, format="CAST(a, 'NSString') ENDSWITH %s" % quoted({"set-one": "1\n)}", "set-none": ")}", "set-text": '"b c"\n)}', "set-list": "    )\n)}"}[name]))
        yield about("described:%s" % name, {"a": value}, expression="CAST(a, 'NSString')")
    for n in [0, 1, 2, 3, 4, 5, 7, 8, 9, 12, 15, 16, 17, 20, 23, 24, 25, 32, 33, 100, 1000]:
        yield about("described:bytes:%d" % n, {"a": bytes(i % 256 for i in range(n))}, expression="CAST(a, 'NSString')")
    for i, e in enumerate(["CAST({1, 2}, 'NSString')", "CAST({}, 'NSString')", "CAST({'a', nil}, 'NSString')", "CAST({nope}, 'NSString')", "CAST(%@, 'NSString')", "CAST({a}, 'NSString')", "CAST(CAST({1}, 'NSString'), 'NSString')", "CAST({1}, 'NSString').length", "CAST(SUBQUERY(l, $i, $i > 1), 'NSString')", "CAST(l UNION {4}, 'NSString').length", "CAST({YES}, 'NSString')", "CAST({1.0}, 'NSString')", "CAST({CAST(0, 'NSDate')}, 'NSString')", "CAST(%@, 'NSNumber')", "CAST(l, 'NSNumber')", "CAST(l, 'NSDecimalNumber')", "CAST({5}, 'NSNumber')", "CAST(b, 'NSNumber')", "CAST(b, 'NSDecimalNumber')", "CAST(l, 'NSDate')", "CAST(b, 'NSDate')"]):
        yield about("described:expression:%d" % i, {"a": "b c", "l": [1, 2], "b": b"abc"}, expression=e, **({"arguments": [{"value": [1, 2]}]} if "%@" in e else {}))
    for i, form in enumerate(["CAST(l, 'NSString') CONTAINS '1'", "CAST(l, 'NSString') == CAST({1, 2}, 'NSString')", "CAST(l, 'NSString') LIKE '(*)'", "CAST(l, 'NSString').length == 14", "CAST(l, 'NSString') == '(\\n    1,\\n    2\\n)'", "CAST(l, 'NSString') MATCHES '(?s).*2.*'"]):
        yield about("described:format:%d" % i, {"l": [1, 2]}, format=form)


DATES = ["2001-01-02T00:00:00Z", "2000-01-01T00:00:00Z", "1999-12-31T23:59:59Z", "2000-12-31T23:59:59Z", "1970-01-01T00:00:00Z", "1900-06-01T00:00:00Z", "1582-10-14T00:00:00Z", "1500-06-01T00:00:00Z", "1000-06-01T00:00:00Z", "0999-06-01T00:00:00Z", "0100-06-01T00:00:00Z", "0099-06-01T00:00:00Z", "0010-06-01T00:00:00Z", "0004-06-01T00:00:00Z", "0001-06-01T00:00:00Z", "9999-06-01T00:00:00Z", "2020-06-01T12:34:56.789Z"]


# questions_about_dates_as_numbers asks for the number that a CAST to NSDecimalNumber makes of a date.
def questions_about_dates_as_numbers():
    for i, date in enumerate(DATES):
        for to in ["NSDecimalNumber", "NSNumber", "NSString"]:
            yield about("date-as:%s:%d" % (to, i), {"a": {"date": date}}, expression="CAST(a, '%s')" % to)
        yield about("date-as:text-first:%d" % i, {"a": {"date": date}}, expression="CAST(CAST(a, 'NSString'), 'NSDecimalNumber')")
    for i, e in enumerate(["CAST(CAST(0, 'NSDate'), 'NSDecimalNumber')", "CAST(CAST(%s, 'NSDate'), 'NSDecimalNumber')" % (400 * 86400 * 365), "CAST(CAST(-63200000000, 'NSDate'), 'NSDecimalNumber')", "CAST(CAST(253000000000, 'NSDate'), 'NSDecimalNumber')", "CAST(CAST(-64000000000, 'NSDate'), 'NSDecimalNumber')", "CAST(a, 'NSDecimalNumber') + 1", "CAST(a, 'NSDecimalNumber').stringValue", "CAST(CAST(a, 'NSDecimalNumber'), 'NSDate')"]):
        yield about("date-as:expression:%d" % i, {"a": {"date": DATES[0]}}, expression=e)
    for i, form in enumerate(["CAST(a, 'NSDecimalNumber') == 2001", "CAST(a, 'NSDecimalNumber') > 2000", "CAST(a, 'NSDecimalNumber') == CAST(a, 'NSNumber')"]):
        yield about("date-as:format:%d" % i, {"a": {"date": DATES[0]}}, format=form)


HOLDERS = {"dictionary-one": {"k": 1}, "dictionary-two": {"b": 1, "a": 2}, "dictionary-three": {"one": "x", "two": "y", "three": "z"}, "dictionary-none": {}, "dictionary-same": {"a": 1, "b": 1}, "dictionary-null": {"k": None}, "dictionary-nested": {"k": {"j": 1}}, "dictionary-with-first": {"FIRST": 1, "first": 2}, "set-one": {"set": [5]}, "set-three": {"set": [1, 2, 3]}, "set-none": {"set": []}, "set-texts": {"set": ["a", "b", "c"]}, "set-null": {"set": [None]}, "list": [1, 2, 1], "list-one": [7], "list-none": [], "list-of-dictionaries": [{"k": 1}, {"k": 2}], "text": "abc", "number": 5, "null": None, "missing": ...}
READ = ["%s.@allObjects", "%s.@allKeys", "%s.@allValues", "%s.@firstObject", "%s.@lastObject", "%s.@anyObject", "%s[FIRST]", "%s[LAST]", "%s[SIZE]", "%s[0]", "%s.@allObjects.@count", "%s.@allKeys.@count", "%s.@allValues.@count", "%s.@firstObject.k", "%s.@allValues.k", "%s.@allObjects.k", "%s.firstObject", "%s.lastObject", "%s.allObjects", "%s.allKeys", "%s.allValues"]


# questions_about_items asks for the items of a collection by the methods that give all of them, or the first or last.
def questions_about_items():
    for kind, value in HOLDERS.items():
        for i, form in enumerate(READ):
            yield about("items:%d:%s" % (i, kind), {} if value is ... else {"a": value}, expression=form % "a")
    given = {"s": {"set": [1, 2, 3]}, "d": {"b": 1, "a": 2}, "l": [3, 1, 2], "ds": [{"k": {"x": 1}}, {"k": {"y": 2}}]}
    for i, form in enumerate(["ANY d.@allKeys == 'a'", "ALL d.@allValues > 0", "'b' IN d.@allKeys", "3 IN d.@allValues", "s.@allObjects == {1, 2, 3}", "ANY s.@allObjects == 3", "d.@allKeys[0] IN {'a', 'b'}", "(d.@allKeys)[FIRST] IN {'a', 'b'}", "d[FIRST] IN {1, 2}", "d[LAST] IN {1, 2}", "d[FIRST] == d[LAST]", "d[FIRST] == (d.@allValues)[0]", "d[LAST] == (d.@allValues)[LAST]", "s[FIRST] == (s.@allObjects)[0]", "s[LAST] == (s.@allObjects)[LAST]", "d.@allValues.@sum.#self == 3", "d.@allValues.@max.#self == 2", "sum:(d.@allValues) == 3", "SUBQUERY(d.@allKeys, $k, $k == 'a').@count == 1", "SUBQUERY(d, $k, $k == 'a').@count == 1", "ANY d == 1", "'a' IN d", "1 IN d", "l.@firstObject == 3", "l.@lastObject == 2", "l.@firstObject == l[FIRST]", "$v.@allKeys == {'k'}", "$v.@allValues == {7}", "$v[FIRST] == 7", "{1, 2}.@firstObject == 1", "SELF.@allKeys.@count == 4", "@allKeys.@count == 4", "SELF[FIRST] != nil"]):
        yield about("items:format:%d" % i, given, format=form, variables={"v": {"dictionary": {"k": 7}}})
    joined = {
        "one-key": [{"v": {"k": 1}}], "one-key-each": [{"v": {"k": 1}}, {"v": {"j": 2}}], "same-key": [{"v": {"k": 1}}, {"v": {"k": 1}}], "two-keys": [{"v": {"b": 1, "a": 2}}], "with-list": [{"v": [1]}, {"v": {"k": 2}}], "with-set": [{"v": {"set": [1]}}, {"v": {"k": 2}}], "none": [{"v": {}}], "lists-of-one": [{"v": [1]}, {"v": [2]}, {"v": [1]}], "sets-of-one": [{"v": {"set": [1]}}, {"v": {"set": [2]}}, {"v": {"set": [1]}}], "sets-of-three": [{"v": {"set": [1, 2, 3]}}], "missing": [{"v": [1]}, {}], "null": [{"v": [1]}, {"v": None}], "number": [{"v": [1]}, {"v": 5}],
    }
    for kind, value in joined.items():
        for operator in ["unionOfArrays", "distinctUnionOfArrays", "unionOfSets", "distinctUnionOfSets", "unionOfObjects", "distinctUnionOfObjects"]:
            # where null comes in a set depends on its address
            if (operator, kind) != ("distinctUnionOfObjects", "null"):
                yield about("items:%s:%s" % (operator, kind), {"a": value}, expression="a.@%s.v" % operator)


NUMBERS = ["boolValue", "charValue", "unsignedCharValue", "shortValue", "unsignedShortValue", "intValue", "unsignedIntValue", "longValue", "unsignedLongValue", "longLongValue", "unsignedLongLongValue", "integerValue", "unsignedIntegerValue", "floatValue", "doubleValue"]
SUMS = ["%s", "%s + 1", "-%s", "~%s", "%s ** 2", "%s & 1", "abs:(%s)", "modulus:by:(%s, 2)", "sum:({%s, 1})", "max:({%s, 1})", "average:({%s, 1})", "median:({%s, 1})", "mode:({%s, 1})", "CAST(%s, 'NSNumber')"]
SUMS_OF_SMALL = ["1 + %s", "1 - %s", "%s * 2", "%s / 2", "2 / %s", "2 ** %s", "%s + %s", "1 | %s", "1 << %s", "sqrt:(%s)", "ceiling:(%s)", "exp:(%s)", "add:to:(%s, 1)", "stddev:({%s, 1})", "bitwiseAnd:with:(%s, 1)", "CAST(%s, 'NSString')", "CAST(%s, 'NSDecimalNumber')", "CAST(%s, 'NSDate')", "%s.stringValue", "{7, 8, 9, 6, 5, 4}[%s]"]


# questions_about_kinds_of_numbers asks which kinds of numbers every sort of arithmetic takes.
def questions_about_kinds_of_numbers():
    for name in NUMBERS:
        small = name in NUMBERS[:5]
        for i, form in enumerate(SUMS + (SUMS_OF_SMALL if small else [])):
            yield about("kind-of-number:%s:%d" % (name, i), {"a": 5}, expression=form.replace("%s", "a." + name))
        for i, form in enumerate(["%s == 5", "%s < 6", "%s BETWEEN {4, 6}", "%s IN {5}", "%s == 5.0", "%s == YES", "%s + 1 == 6"] if small else []):
            yield about("kind-of-number:%s:is:%d" % (name, i), {"a": 5}, format=form % ("a." + name))
    for i, (e, a) in enumerate([("a.charValue + 1", True), ("a.charValue + 1", 2.5), ("a.charValue + 1", 300), ("a.boolValue + 1", "yes"), ("a.boolValue + 1", True), ("a + 1", True), ("a.intValue + 1", "5"), ("a.intValue + 1", True), ("l.charValue", 5), ("l.@sum.charValue + 1", 5), ("l.@max.charValue + 1", 5), ("sum:(l.charValue)", 5), ("l.charValue[0] + 1", 5), ("nope.charValue + 1", 5), ("TERNARY(1 == 1, a.charValue, 1) + 1", 5), ("(a.charValue) + 1", 5), ("1 + a.charValue + 1", 5), ("a.charValue.intValue + 1", 5), ("$v + 1", 5), ("YES + 1", 5), ("NO - YES", 5), ("abs:(YES)", 5), ("sum:({YES, YES})", 5), ("a.charValue + a.nope", 5)]):
        yield about("kind-of-number:other:%d" % i, {"a": a, "l": [1, 2]}, expression=e, variables={"v": True})


# questions_about_equal_numbers asks when two predicates are equal that only differ by a number.
def questions_about_equal_numbers():
    def pair(name, one, other, constants=False):
        if constants:
            views = [{"nodes": [{"key_path": {"key_path": "a"}}, {"constant_value": {"constant_value": wire(v)}}, {"comparison": {"left_expression": 0, "right_expression": 1, "comparison_predicate_modifier": 0, "predicate_operator_type": 4, "options": 0}}], "root": 2} for v in (one, other)]
            return about("equal-number:" + name, view=views[0], other=views[1])
        return about("equal-number:" + name, format="a == " + one, other_format="a == " + other)

    written = [("9007199254740993", "9007199254740993.0"), ("9007199254740993", "9007199254740992"), ("9007199254740993", "9007199254740992.0"), ("9007199254740992", "9007199254740992.0"), ("9007199254740991", "9007199254740991.0"), ("9007199254740991", "9007199254740992"), ("9007199254740994", "9007199254740993.0"), ("9007199254740995", "9007199254740996.0"), ("-9007199254740993", "-9007199254740992.0"), ("9223372036854775807", "9223372036854775807.0"), ("9223372036854775807", "9223372036854775806"), ("9223372036854775296", "9223372036854775807.0"), ("1000000000000000001", "1000000000000000000.0"), ("1000000000000000001", "1000000000000000000"), ("{9007199254740993}", "{9007199254740992.0}"), ("{1, 9007199254740993}", "{1, 9007199254740992.0}"), ("1", "1.0"), ("1", "YES"), ("0.1", "0.10000000000000001"), ("9007199254740993 + 0", "9007199254740992.0 + 0")]
    for i, (one, other) in enumerate(written):
        yield pair("written:%d" % i, one, other)
    large, real = 2**53 + 1, float(2**53)
    held = [(large, real), (real, 2**53), (large, 2**53), ([large], [real]), ([True], [1]), ([True], [1.0]), ([1], [1.0]), ({"set": [True]}, {"set": [1.0]}), ({"set": [True]}, {"set": [1]}), ({"set": [1]}, {"set": [1.0]}), ({"set": [False]}, {"set": [0.0]}), ({"set": [True, 2]}, {"set": [1.0, 2]}), ({"set": [large]}, {"set": [real]}), ({"set": [2**53]}, {"set": [real]}), ({"set": [large]}, {"set": [2**53]}), ({"set": [[True]]}, {"set": [[1.0]]}), ({"set": [{"set": [True]}]}, {"set": [{"set": [1.0]}]}), ({"k": True}, {"k": 1.0}), ({"k": True}, {"k": 1}), ({"k": large}, {"k": real}), ([{"set": [True]}], [{"set": [1.0]}]), ({"k": {"set": [True]}}, {"k": {"set": [1.0]}}), ({"set": [{"k": True}]}, {"set": [{"k": 1.0}]}), (True, 1.0), (True, 1), ({"set": [2.5]}, {"set": [2.5]}), ({"set": [2**62]}, {"set": [float(2**62)]}), ({"set": [-1]}, {"set": [-1.0]})]
    for i, (one, other) in enumerate(held):
        yield pair("held:%d" % i, one, other, constants=True)
        # the same question for ==, IN and the values of a predicate
        if i != 8:  # {true} and {1} are in make_extra.py
            yield about("equal-number:compared:%d" % i, format="$x == $y", variables={"x": wire(one), "y": wire(other)})


PATHS = ["a/b.txt", "/", "", "/a/", "a//b", ".hidden", "a.b.c", "a.", "/a/b.tar.gz/", "~", "~/a", "a/..", "\u00e9/\u00fc.\u00f1", "a.txt/", "/a", "//a", "a b.t x", "a/.b", "..", "a\\b.c", "a.b/c", "http://x.y/z.w", "a.\u00e9", "/a.b"]
PATH_PROPERTIES = ["lastPathComponent", "pathExtension", "stringByDeletingLastPathComponent", "stringByDeletingPathExtension", "pathComponents", "isAbsolutePath", "absolutePath"]
PERCENTS = ["a%20b", "%C3%A9", "%c3%a9", "%zz", "%", "%4", "%E9", "", "a+b", "%2525", "\u00e9%41", "%00", "a%C3", "%F0%9F%98%80", "%41%42", "100%", "%u0041", "%ED%A0%80", "abc"]


# questions_about_late_properties asks for properties that only some releases have, and for those of a path.
def questions_about_late_properties():
    for name in PATH_PROPERTIES:
        for i, path in enumerate(PATHS):
            yield about("path:%s:%d" % (name, i), {"a": path}, expression="a." + name)
        for kind in ["number", "null", "list", "data", "date"]:
            yield about("path:%s:%s" % (name, kind), {"a": OTHERS[kind]}, expression="a." + name)
    for i, text in enumerate(PERCENTS):
        yield about("percent:%d" % i, {"a": text}, expression="a.stringByRemovingPercentEncoding")
    for n in [0, 1, 2, 3, 4, 48, 57, 58, 100]:
        yield about("base64:%d" % n, {"a": bytes(200 + i % 56 for i in range(n))}, expression="a.base64Encoding")
    for kind, value in {**OTHERS, "text": "abc"}.items():
        for name in ["base64Encoding", "stringByRemovingPercentEncoding"]:
            if (kind, name) not in (("text", "stringByRemovingPercentEncoding"), ("data", "base64Encoding")):
                yield about("late-property:%s:%s" % (name, kind), {"a": value}, expression="a." + name)


WIDE = ["1", "\uff11", "12", "\uff11\uff12", "x\uff11y", "x1y", "\u0661", "\u06f1", "\u0967", "\u00b9", "\u00b2", "\u2460", "\u2488", "\u2474", "\U0001d7cf", "\u00bd", "\uff21", "\uff41", "a", "A", "x\uff21y", "x\uff41y", "abc", "\uff21\uff22\uff23", "\uff41\uff42\uff43", "\uff45\u0301", "\u00e9", "e", "\uff45", "\U0001d400", "\u24b6", "\u24d0", "\u249c", "\u1d43", "\u00aa", "\u3042", "\u30a2", "\uff71", "\u30ac", "\uff76\uff9e", "\u30ab", "\uff76", " ", "\u3000", "\u00a0", "(", "\uff08", "-", "\uff0d", "\uffe5", "\u00a5", "\u3131", "\uffa1", "\u1100", "\u2163", "IV"]
PARTS = ["1", "\uff11", "2", "\uff12", "12", "\uff11\uff12", "\u0661", "\u00b2", "\u2460", "a", "A", "\uff41", "\uff21", "bc", "\uff22\uff23", "e", "\uff45", "\u30ab", "\uff76", "\uff71", "\u30a2", "\u3042", " ", "\u3000", "(", "\uff08", "-", "\u3131", "\uffa1", "\u1100", "\u00a5"]


# questions_about_width asks which of many texts have a part, where one is wide, small or in a circle.
def questions_about_width():
    for i, part in enumerate(PARTS):
        for op in ["CONTAINS", "==", "BEGINSWITH", "ENDSWITH"]:
            for option in ["", "[c]", "[d]", "[cd]"] if op in ("CONTAINS", "==") else ["[d]", "[cd]"]:
                name = {"==": "equal"}.get(op, op) + option.replace("[", "-").replace("]", "")
                yield about("width:%s:%d" % (name, i), {"texts": WIDE}, expression="SUBQUERY(texts, $t, $t %s%s '%s')" % (op, option, part))


# a character of each kind that the rules for words tell apart, or that ICU has a dictionary for
NEIGHBORS = ["a", "\u00e9", "\u03b1", "\u0436", "\u05d0", "\u0627", "\u0905", "\u0e01", "\ud55c", "\uac00", "\u1100", "\u1161", "\u11a8", "\u3131", "\uffa1", "\u3042", "\u30a2", "\uff71", "\u4e00", "\uff21", "1", "\u0661", "\uff11", "_", "'", ".", ",", "-", " ", "\u0301", "\u200d", "\U0001f600"]


# questions_about_word_boundaries asks between which two characters a word ends, by the rules of ICU and by those of Unicode, which (?w) is for.
def questions_about_word_boundaries():
    pairs = {"texts": [one + other for one in NEIGHBORS for other in NEIGHBORS]}
    triples = {"texts": [one + between + other for one in ["a", "\ud55c", "1", "\u05d0", "\u30a2"] for between in ["'", ".", ",", "_", "\u0301", "a", "\ud55c", "1", "\u200d", ":", "\u00b7", '"'] for other in ["a", "\ud55c", "1", "\u05d0", "\u30a2"]]}
    for i, pattern in enumerate([r".\b.", r"(?w).\b.", r"(?w).\B.", r"\X"]):
        yield about("word-boundary:two:%d" % i, pairs, expression="SUBQUERY(texts, $t, $t MATCHES %s)" % quoted(pattern))
    for i, pattern in enumerate([r".\b..", r"..\b.", r"(?w).\b..", r"(?w)..\b.", r"(?w).\B.\B."]):
        yield about("word-boundary:three:%d" % i, triples, expression="SUBQUERY(texts, $t, $t MATCHES %s)" % quoted(pattern))


CLASS_NAMES = ["[[:alpha}:]]", "[[:alpha}:]x]", "[[:}alpha:]]", "[[:al}pha:]]", "[[:alpha}}:]]", "[[:alpha} :]]", "[[:alpha}x:]]", "[[:^alpha}:]]", "[[:L}:]]", "[[:gc=L}:]]", "[[:Script=Latin}:]]", "[[:alpha:}]]", "[[:alpha{:]]", "[[:{alpha}:]]", "[^[:alpha}:]]", "[:alpha}:]", r"\p{alpha:}", r"[\p{alpha}:]", "[[:nope}:]]", "[[:alpha}:]--[a]]", "[[:alpha}-:]]"]


# questions_about_class_names asks what a brace is in the name of a class in a regular expression.
def questions_about_class_names():
    for i, pattern in enumerate(CLASS_NAMES):
        yield about("class-name:%d" % i, {"texts": ["a", "}", ":", "1", "{", "x", "p", "]", " ", "\u00e9", "a:]", "}:]", ":]", "-"]}, expression="SUBQUERY(texts, $t, $t MATCHES %s)" % quoted(pattern))


# lists and dictionaries with a text of about n letters in them, to see at which length the description takes several lines on 10.4
AROUND_A_LINE = {
    "text": lambda n: ["a" * n], "quoted": lambda n: ["a " + "a" * (n - 2)], "accent": lambda n: ["\u00e9" + "a" * (n - 1)], "backslash": lambda n: ["\\" * 5 + "a" * (n - 5)], "newline": lambda n: ["\n" * 5 + "a" * (n - 5)], "two": lambda n: ["b", "a" * n], "two-long": lambda n: ["b" * 30, "a" * (n - 30)], "ten": lambda n: [1, 2, 3, 4, 5, 6, 7, 8, 9, "a" * n], "numbers": lambda n: [1] * (n // 3), "data": lambda n: [b"a" * (n // 2)], "dictionary": lambda n: {"k": "a" * n}, "long-key": lambda n: {"a" * n: 1}, "two-keys": lambda n: {"j": 1, "k": "a" * n}, "set": lambda n: {"set": ["a" * n]}, "list-in-list": lambda n: [["a" * n]], "three-lists": lambda n: [[["a" * n]]], "five-lists": lambda n: [[[[["a" * n]]]]], "list-and-number": lambda n: [1, ["a" * n]], "two-lists": lambda n: [["b" * 30], ["a" * (n - 30)]], "dictionary-in-list": lambda n: [{"k": "a" * n}], "list-in-dictionary": lambda n: {"k": ["a" * n]}, "dictionary-in-dictionary": lambda n: {"k": {"j": "a" * n}}, "list-then-text": lambda n: [[1, 2], "a" * n], "text-then-list": lambda n: ["a" * n, [1, 2]],
}
LONG = "a" * 100
OVER_LINES = {
    "one": [LONG], "two": [LONG, 1], "list": [[LONG]], "list-of-lists": [[[LONG]]], "number-and-list": [1, [LONG]], "list-and-number": [[LONG], 1], "text-and-list": [LONG, [1, 2]], "short-lists": [[1, 2]] * 20, "short-dictionaries": [{"k": 1}] * 20, "short-in-short": [[[1, 2], [3]]] * 12, "numbers": list(range(1, 41)), "numbers-in-list": [list(range(1, 41))], "two-lists": [["b" * 45], ["a" * 45]], "none-and-text": [LONG, [], {}], "null-and-text": [LONG, None, "", "a b"], "dictionary": {"k": LONG}, "dictionary-of-two": {"j": 1, "k": LONG}, "dictionary-of-ten": {"key%d" % i: i for i in range(10)}, "dictionary-of-ten-in-list": [{"key%d" % i: i for i in range(10)}], "dictionary-in-list": [{"k": LONG}], "list-in-dictionary": {"k": [LONG]}, "lists-in-dictionary": {"j": [1, 2], "k": [LONG, [LONG]]}, "dictionary-in-dictionary": {"k": {"j": LONG}}, "dictionary-by-list": {"j": {"i": 1}, "k": [LONG, {"i": LONG}]}, "four-deep": [{"k": [{"j": LONG}]}], "long-key": {LONG: [1]}, "data": [b"a" * 60], "data-in-list": [[b"a" * 60]], "date": [{"date": "2001-01-02T00:00:00Z"}, LONG], "lines": ["a\nb", LONG],
}

# the same for a list that is in another one, with the spaces before its text once it is on several lines itself
INSIDE_LINES = {
    "list": (lambda n: [["a" * n]], 8), "third-list": (lambda n: [[["a" * n]]], 12), "fifth-list": (lambda n: [[[[["a" * n]]]]], 20), "list-before-long": (lambda n: [["a" * n], LONG.upper()], 8), "list-after-long": (lambda n: [LONG.upper(), ["a" * n]], 8), "list-deeper": (lambda n: [LONG.upper(), [LONG.upper(), ["a" * n]]], 12), "list-of-key": (lambda n: {"k": ["a" * n]}, 8), "list-of-long-key": (lambda n: {"k" * 20: ["a" * n]}, 8), "list-of-key-before-long": (lambda n: {"k": ["a" * n], "l": LONG.upper()}, 8), "dictionary": (lambda n: [{"a": "b" * n}], 8), "dictionary-of-key": (lambda n: {"k": {"a": "b" * n}}, 8), "list-in-set": (lambda n: {"set": [["a" * n]]}, 0),
}


# questions_about_lines asks how a description is laid out: on 10.4 it is on one line if it is short.
def questions_about_lines():
    lengths = range(50, 101)
    for name, made in AROUND_A_LINE.items():
        # the shortest of them that is on several lines, and how many are
        yield about("one-line:" + name, {"a": [{"n": n, "of": made(n)} for n in lengths]}, expression="SUBQUERY(a, $t, CAST($t.of, 'NSString') CONTAINS %s).@min.n" % quoted("\n"))
        yield about("one-line:%s:number" % name, {"a": [{"n": n, "of": made(n)} for n in lengths]}, expression="SUBQUERY(a, $t, CAST($t.of, 'NSString') CONTAINS %s).@count" % quoted("\n"))
    for name, (made, spaces) in INSIDE_LINES.items():
        for part, value in {"which": ".@min.n", "number": ".@count"}.items():
            yield about("inside-lines:%s:%s" % (name, part), {"a": [{"n": n, "of": made(n)} for n in range(40, 101)]}, expression="SUBQUERY(a, $t, CAST($t.of, 'NSString') CONTAINS %s)%s" % (quoted("\n" + " " * spaces + "a" * (spaces > 0)), value))
    for n in range(74, 82):
        yield about("inside-lines:text:%d" % n, {"a": [["a" * n], 1]}, expression="CAST(a, 'NSString')")
        yield about("inside-lines:key:%d" % n, {"a": {"k": ["a" * n], "l": 1}}, expression="CAST(a, 'NSString')")
    for name, value in {"list": {"set": [[LONG]]}, "dictionary": {"set": [{"k": LONG}]}, "in-list": [{"set": [LONG]}], "in-lists": [[{"set": [LONG]}]], "in-dictionary": {"k": {"set": [LONG]}}, "list-in-list": [{"set": [[LONG]]}], "list-in-set": {"set": [{"set": [[LONG]]}]}}.items():
        yield about("inside-lines:long-set:" + name, {"a": value}, expression="CAST(a, 'NSString')")
    for name, value in OVER_LINES.items():
        yield about("over-lines:" + name, {"a": value}, expression="CAST(a, 'NSString')")


# sets of one item each, as the order of more isn't fixed
SETS_IN_SETS = {
    "set": {"set": [{"set": [1]}]}, "empty": {"set": [{"set": []}]}, "three": {"set": [{"set": [{"set": [1]}]}]}, "four": {"set": [{"set": [{"set": [{"set": [1]}]}]}]}, "text": {"set": [{"set": ["b c"]}]}, "real": {"set": [{"set": [2.5]}]}, "null": {"set": [{"set": [None]}]}, "list-inside": {"set": [{"set": [[1, 2]]}]}, "empty-list-inside": {"set": [{"set": [[]]}]}, "dictionary-inside": {"set": [{"set": [{"k": 1}]}]}, "dictionary": {"set": [{"k": 1}]}, "dictionary-with-set": {"set": [{"k": {"set": [1]}}]}, "list-between": {"set": [[{"set": [1]}]]}, "lists-between": {"set": [[{"set": [1]}, {"set": [2]}]]}, "in-list": [{"set": [{"set": [1]}]}], "in-list-of-two": [{"set": [{"set": [1]}]}, 2], "in-lists": [[{"set": [{"set": [1]}]}]], "in-dictionary": {"k": {"set": [{"set": [1]}]}}, "in-dictionary-in-list": [{"k": {"set": [{"set": [1]}]}}], "three-in-list": [{"set": [{"set": [{"set": [1]}]}]}], "one-in-lists": [[{"set": [1]}]], "one-in-list-in-dictionary": {"k": [{"set": [1]}]}, "one-in-dictionary-in-list": [{"k": {"set": [1]}}], "one-in-dictionary-in-dictionary": {"k": {"j": {"set": [1]}}}, "long": {"set": [{"set": [LONG]}]},
}


# questions_about_sets_in_sets asks for the description of a set in a set, where each release has its own lines.
def questions_about_sets_in_sets():
    for name, value in SETS_IN_SETS.items():
        yield about("set-in-set:" + name, {"a": value}, expression="CAST(a, 'NSString')")
        yield about("set-in-set:property:" + name, {"a": value}, expression="a.description")
    for name, value in {"real": 2.5, "digits": "2.5", "negative": -5, "truth": True, "null": None, "data": b"abc", "date": {"date": "2001-01-02T00:00:00Z"}, "empty": "", "word": "abc", "accent": "\u00e9"}.items():
        yield about("set-in-set:one:" + name, {"a": {"set": [value]}}, expression="CAST(a, 'NSString')")
        yield about("set-in-set:one-in-list:" + name, {"a": [{"set": [value]}]}, expression="CAST(a, 'NSString')")


# pieces of a text which canonical: makes shorter, longer or leaves as long as they are
PIECES = ["a", "B", "c", "x", "\u00c9", "e\u0301", "E\u0323\u0301", "a\u0301\u0323\u0308", "\u00df", "\ufb01", "\ufb03", "\U0001d400", "\U0001d7cf", "\u334d", "\ud55c", "\u1112\u1161\u11ab", "\u304b\u3099", "\uff76\uff9e", "\uff21", "\u0130", "\u0149", "\u2122", "\u03ac", "\u0439", "\u00bd", "\U0001f600", "\ufdfa", "\u0939\u093f", "\u0e33", " "]
# a syllable or a kana of several characters, some of which canonical: puts together
SYLLABLES = ["\uff76\u3099", "\u30ab\uff9e", "\u304b\uff9e", "\uff8a\uff9f", "\u306f\u309a", "\uac00\u11ab", "\u1100\u1161", "\u1100", "\u1161\u11ab", "\uffa1\uffc2", "\u3131\u314f", "\u1112\u1161\u0301", "\u1112\u1161\u11ab\u11ab", "\u30ab\u3099\uff9e", "\uff9e", "\u3099", "\u304b\u0301\u3099", "\uff76\uff9e\u304b\u3099"]
LENGTHS = [30, 63, 64, 65, 100, 127, 128, 129, 200, 255, 256, 257, 400, 511, 512, 513, 1000, 1023, 1024, 1025, 3000]


# questions_about_what_is_left asks for canonical: of texts that get shorter and longer: up to 27.0.1 the answer is as long as the text was, with what was at the end of the buffer.
def questions_about_what_is_left():
    made = random.Random(5)
    for i, one in enumerate(PIECES):
        for name, text in {"alone": one, "first": one + "xyz", "last": "xyz" + one, "between": "x" + one + "yz", "twice": one + one, "after-mark": "e\u0301" + one + "yz", "before-mark": one + "e\u0301yz", "after-ligature": "\ufb01" + one + "yz", "before-ligature": one + "\ufb01yz"}.items():
            yield about("what-is-left:%s:%d" % (name, i), {"a": text}, expression="canonical:(a)")
    for i, one in enumerate(SYLLABLES):
        for name, text in {"alone": one, "between": "x" + one + "yz", "after-mark": "e\u0301" + one, "before-ligature": one + "\ufb01yz"}.items():
            yield about("what-is-left:syllable:%s:%d" % (name, i), {"a": text}, expression="canonical:(a)")
    for i in range(200):
        yield about("what-is-left:mixed:%d" % i, {"a": "".join(made.choice(PIECES) for _ in range(made.randint(3, 12)))}, expression="canonical:(a)")
    for n in LENGTHS:
        numbered = "".join(chr(ord("a") + i % 26) for i in range(n))
        for name, text in {"mark-first": "e\u0301" + numbered, "mark-last": numbered + "e\u0301", "marks": "e\u0301" * n, "ligature-first": "\ufb01" + numbered, "bold-first": "\U0001d400" + numbered, "bold": "\U0001d400" * n, "both": "e\u0301\ufb01" + numbered + "\ufb03a\u0301"}.items():
            yield about("what-is-left:%s:%d" % (name, n), {"a": text}, expression="canonical:(a)")
    texts = ["".join(made.choice(PIECES) for _ in range(8)) for _ in range(100)]
    for i, form in enumerate(["canonical:($t) == canonical:($t)", "canonical:($t).length == $t.length", "canonical:(canonical:($t)) == canonical:($t)"]):
        yield about("what-is-left:texts:%d" % i, {"texts": texts}, expression="SUBQUERY(texts, $t, %s)" % form)


WHOLES_FOR_KINDS = [0, 1, 127, 128, 200, 255, 256, 300, 32767, 32768, 40000, 65535, 65536, 70000, 2147483647, 2147483648, 4294967295, 4294967296, 5000000000, 9223372036854775807, -1, -5, -128, -129, -200, -300, -32769, -65536, -70000, -2147483648, -2147483649, -4294967296, -5000000000, -9223372036854775808]
REALS_FOR_KINDS = [2.5, -2.5, 300.7, -300.7, 1e10, -1e10, 1e20, -1e20]


# questions_about_unsigned_values asks for every number property of numbers which it can't hold.
def questions_about_unsigned_values():
    values = [*WHOLES_FOR_KINDS, *REALS_FOR_KINDS, True, "300", "-5"]
    for name in NUMBERS:
        for value in values:
            yield about("unsigned:%s:%s" % (name, str(value).replace("+", "")), {"a": value}, expression="a." + name)
    for name in NUMBERS:
        if name.startswith("unsigned"):
            for value in [300, -1, -300, 70000, 5000000000]:
                for i, form in enumerate(["%s + 1", "-%s", "%s * 2", "%s / 2", "abs:(%s)", "%s.stringValue", "%s.description", "CAST(%s, 'NSString')", "sum:({%s, 1})", "%s.longLongValue"]):
                    yield about("unsigned:%s:%d:%d" % (name, value, i), {"a": value}, expression=form % ("a." + name))
                yield about("unsigned:%s:%d:literal" % (name, value), expression=("(%d)." if value < 0 else "%d.") % value + name)
            for i, form in enumerate(["a.%s == -1", "a.%s < 0", "a.%s > 0", "a.%s == a", "a.%s IN {-1}", "a.%s == a.longLongValue", "a.%s BETWEEN {-2, 0}", "a.%s == 255 OR a.%s == 65535 OR a.%s == 4294967295", "(-1).%s < 0", "300.%s == 44", "300.%s == 300"]):
                yield about("unsigned:%s:is:%d" % (name, i), {"a": -1}, format=form.replace("%s", name))


# questions_about_joined_sets asks the operators which join lists for the values of a set, where a value is a dictionary or something else than a list.
def questions_about_joined_sets():
    held = {
        "one-key": [{"v": {"k": 1}}], "one-key-each": [{"v": {"k": 1}}, {"v": {"j": 2}}], "same-key": [{"i": 1, "v": {"k": 1}}, {"i": 2, "v": {"k": 1}}], "same-key-other-value": [{"v": {"k": 1}}, {"v": {"k": 2}}], "two-keys": [{"v": {"b": 1, "a": 2}}], "with-list": [{"v": [1]}, {"v": {"k": 2}}], "with-set": [{"v": {"set": [1]}}, {"v": {"k": 2}}], "no-keys": [{"v": {}}], "no-keys-and-list": [{"v": {}}, {"v": [1]}], "lists": [{"v": [1]}, {"v": [2, 1]}], "sets": [{"v": {"set": [1]}}, {"v": {"set": [2, 1]}}], "list-and-set": [{"v": [1]}, {"v": {"set": [2]}}], "missing": [{}], "missing-and-list": [{"v": [1]}, {}], "missing-and-dictionary": [{"v": {"k": 1}}, {}], "null": [{"v": None}], "null-and-list": [{"v": [1]}, {"v": None}], "number": [{"v": 5}], "text": [{"v": "abc"}], "none": [], "nested": [{"v": {"k": {"j": 1}}}],
    }
    for kind, items in held.items():
        for operator in ["unionOfArrays", "distinctUnionOfArrays", "unionOfSets", "distinctUnionOfSets", "unionOfObjects", "distinctUnionOfObjects"]:
            if (operator, kind) != ("distinctUnionOfObjects", "null-and-list"):
                yield about("joined-set:%s:%s" % (operator, kind), {"a": {"set": items}}, expression="a.@%s.v" % operator)
    for kind in ["one-key", "one-key-each", "two-keys", "with-list"]:
        for i, form in enumerate(["ANY a.@distinctUnionOfArrays.v == 'k'", "1 IN a.@distinctUnionOfArrays.v", "a.@distinctUnionOfArrays.v.@count == 1", "a.@distinctUnionOfArrays.v.@count == 2"]):
            yield about("joined-set:%s:is:%d" % (kind, i), {"a": {"set": held[kind]}}, format=form)


def main():
    seen = set()
    for q in [*questions(), *questions_about_dotted_keys(), *questions_about_the_byte_order_mark(), *questions_about_late_words(), *questions_about_casts_of_numbers(), *questions_about_apples_characters(), *questions_about_canonical(), *questions_about_types(), *questions_about_random_numbers(), *questions_about_calls(), *questions_about_methods(), *questions_about_descriptions(), *questions_about_dates_as_numbers(), *questions_about_items(), *questions_about_kinds_of_numbers(), *questions_about_equal_numbers(), *questions_about_late_properties(), *questions_about_width(), *questions_about_word_boundaries(), *questions_about_class_names(), *questions_about_lines(), *questions_about_sets_in_sets(), *questions_about_what_is_left(), *questions_about_unsigned_values(), *questions_about_joined_sets()]:
        if q["id"] not in seen:
            seen.add(q["id"])
            print(json.dumps(q, ensure_ascii=False))


if __name__ == "__main__":
    main()
