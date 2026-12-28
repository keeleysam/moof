//! The lexer: like NSPredicate's scanner, it stops at a non-ASCII character that follows a value.

use crate::foundation::behavior::{Switch, APPLY_IS_READ_AS_A_KEY, SET_OPERATORS_ARE_KEYS, STRING_ESCAPES, TERNARY, TOKENMATCHES_IS_READ_AS_A_KEY, UTI_OPERATORS};
use crate::foundation::error::{syntax_err, PredicateParseError};
use crate::foundation::messages::msg;
use crate::foundation::parser::{PredicateArgument, UTI_EQUALS};
use crate::foundation::value::Value;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Eof,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Dot,
    /// ==, !=, <, <=, >, >=, &&, ||, !, +, -, *, /, **, &, |, ^, ~, <<, >> and :=
    Op,
    /// a quoted string, with text its decoded value
    Str,
    Number,
    /// a bare identifier or keyword (AND, BEGINSWITH, UNION, TRUE, ...), or a function name with colons such as add:to:
    Word,
    /// $name
    Var,
    /// an @name, such as @count
    AtWord,
    /// %K, with arg the key path of its argument
    ArgKey,
    /// %@, with val its argument
    ArgValue,
}

#[derive(Clone, Debug)]
pub(crate) struct Token {
    pub kind: Kind,
    /// the raw text, or the decoded value of a string
    pub text: String,
    /// for AtWord and Var: the name
    pub name: String,
    /// for ArgKey: the key path
    pub arg: String,
    /// for ArgValue: the value
    pub val: Value,
    pub pos: usize,
    pub end: usize,
    /// for Word: written with # before it, so it is a key path even when it is a keyword
    pub esc: bool,
    /// for Str: its bytes aren't valid UTF-8, so NSPredicate reads it as nil
    pub nil_s: bool,
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let s = match self.kind {
            Kind::Eof => msg!("token-end"),
            Kind::Str => msg!("token-string", "text" => self.text),
            _ => msg!("token", "text" => self.text),
        };
        f.write_str(&s)
    }
}

// is_digit is an ASCII digit: NSPredicate's scanner reads no other digits in a number.
fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

pub(crate) fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic()
}

pub(crate) fn is_ident_part(c: char) -> bool {
    c == '_' || c.is_ascii_alphanumeric()
}

/// is_ident is a whole word: what a $variable, a modifier and a key path in a subscript are written with.
pub(crate) fn is_ident(s: &str) -> bool {
    s.starts_with(is_ident_start) && s.chars().all(is_ident_part)
}

// ends_value reports whether the last token ends a value, so a following dot is a key path, not the start of .5.
/// is_space is the whitespace NSPredicate skips: ASCII only. Other spaces, such as U+00A0 and U+2003, are non-ASCII characters to it.
pub(crate) fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
}

/// OPERATOR_WORDS are the keywords that can't end a value: after them a dot starts a number such as .5.
const OPERATOR_WORDS: &[&str] = &[
    "AND",
    "OR",
    "NOT",
    "ANY",
    "SOME",
    "ALL",
    "NONE",
    "IN",
    "BETWEEN",
    "BEGINSWITH",
    "ENDSWITH",
    "CONTAINS",
    "LIKE",
    "MATCHES",
];

/// RESERVED_WORDS are NSPredicate's keywords, which can't follow $ or @.
const RESERVED_WORDS: &[&str] = &[
    "AND",
    "OR",
    "NOT",
    "ALL",
    "ANY",
    "SOME",
    "NONE",
    "IN",
    "LIKE",
    "MATCHES",
    "CONTAINS",
    "BEGINSWITH",
    "ENDSWITH",
    "BETWEEN",
    "NULL",
    "NIL",
    "SELF",
    "TRUE",
    "YES",
    "FALSE",
    "NO",
    "FIRST",
    "LAST",
    "SIZE",
    "ANYKEY",
    "SUBQUERY",
    "FETCH",
    "CAST",
    "FUNCTION",
    "TERNARY",
    "TRUEPREDICATE",
    "FALSEPREDICATE",
    "UNION",
    "INTERSECT",
    "MINUS",
    "APPLY",
    "TOKENMATCHES",
];

// is_key says whether a reserved word is a key like any other on the release, which reserved it later.
fn is_key(w: &str, version: [u32; 3]) -> bool {
    let is = |(switch, word): &(&Switch, &str)| w.eq_ignore_ascii_case(word) && switch.on(version);
    [
        (&APPLY_IS_READ_AS_A_KEY, "APPLY"),
        (&TOKENMATCHES_IS_READ_AS_A_KEY, "TOKENMATCHES"),
        (&TERNARY, "TERNARY"),
        (&SET_OPERATORS_ARE_KEYS, "UNION"),
        (&SET_OPERATORS_ARE_KEYS, "INTERSECT"),
        (&SET_OPERATORS_ARE_KEYS, "MINUS"),
    ]
    .iter()
    .any(is)
}

/// is_reserved reports a word NSPredicate reserves, in any case.
pub fn is_reserved(w: &str) -> bool {
    RESERVED_WORDS.iter().any(|r| w.eq_ignore_ascii_case(r))
}

/// VALUE_WORDS are the reserved words that are values (or key path components) to NSPredicate; the other reserved words can't be a value, a key or a modifier.
const VALUE_WORDS: &[&str] = &["NULL", "NIL", "YES", "NO", "TRUE", "FALSE", "FIRST", "LAST", "SIZE", "SELF"];

/// POSITION_WORDS are the subscripts that name a position in a collection.
pub(crate) const POSITION_WORDS: [&str; 3] = ["FIRST", "LAST", "SIZE"];

/// MARK is a byte order mark, one of which is dropped at the start of a quoted string.
pub(crate) const MARK: &str = "\u{feff}";

/// is_position_word reports one of POSITION_WORDS, in any case.
pub(crate) fn is_position_word(w: &str) -> bool {
    position_word(w).is_some()
}

/// position_word is the one of POSITION_WORDS that a word is, in any case.
pub(crate) fn position_word(w: &str) -> Option<&'static str> {
    POSITION_WORDS.into_iter().filter(|_| (4..=5).contains(&w.len())).find(|p| w.eq_ignore_ascii_case(p))
}

/// constant_word is what TRUE, YES, FALSE, NO, NIL or NULL is, in any case.
pub(crate) fn constant_word(w: &str) -> Option<Value> {
    Some(match w.to_ascii_uppercase().as_str() {
        "TRUE" | "YES" => Value::Bool(true),
        "FALSE" | "NO" => Value::Bool(false),
        "NIL" | "NULL" => Value::Null,
        _ => return None,
    })
}

/// is_keyword reports a word (not written with #) that NSPredicate reserves and that isn't a value.
pub(crate) fn is_keyword(t: &Token) -> bool {
    t.kind == Kind::Word && !t.esc && is_keyword_word(&t.text)
}

/// is_keyword_word is is_keyword for the word itself.
pub(crate) fn is_keyword_word(w: &str) -> bool {
    is_reserved(w) && !is_value_word(w)
}

/// is_value_word reports one of VALUE_WORDS, in any case.
pub(crate) fn is_value_word(w: &str) -> bool {
    // most keys are longer, and evaluating asks this of each
    (2..=5).contains(&w.len()) && VALUE_WORDS.iter().any(|v| w.eq_ignore_ascii_case(v))
}

fn is_operator_word(t: &Token) -> bool {
    t.kind == Kind::Word && OPERATOR_WORDS.iter().any(|w| t.text.eq_ignore_ascii_case(w))
}

fn ends_value(toks: &[Token]) -> bool {
    // the ] of a modifier, as in ==[cd] .5
    if let [.., op, lb, w, rb] = toks {
        if rb.kind == Kind::RBracket && w.kind == Kind::Word && lb.kind == Kind::LBracket && (op.kind == Kind::Op || is_operator_word(op)) {
            return false;
        }
    }
    match toks.last() {
        Some(t) if t.kind == Kind::Word => t.esc || !OPERATOR_WORDS.iter().any(|w| t.text.eq_ignore_ascii_case(w)),
        Some(t) => matches!(
            t.kind,
            Kind::Number | Kind::Str | Kind::Var | Kind::ArgKey | Kind::ArgValue | Kind::AtWord | Kind::RParen | Kind::RBracket | Kind::RBrace
        ),
        None => false,
    }
}

/// is_base_digit is a digit of a 0x, 0o or 0b literal.
fn is_base_digit(base: char, c: char) -> bool {
    match base {
        'x' | 'X' => c.is_ascii_hexdigit(),
        'o' | 'O' => ('0'..='7').contains(&c),
        _ => c == '0' || c == '1',
    }
}

/**
lex_string reads a string literal starting at its quote, the way NSPredicate does: it builds the string as UTF-8 bytes, then reads them as a C string.

So \n, \t, \r, \f, \b, \a and \v are control characters, \x or \X and two hexadecimal digits is a byte, a backslash and three octal digits is a byte (modulo 256), \u or \U and four hexadecimal digits is a character (a surrogate is dropped), and a backslash before any other character is that character (\x and \u without their digits are x and u). A backslash and a digit without three octal digits, and a line break, are syntax errors. A NUL byte ends the string, one byte order mark at its start is dropped, and bytes that aren't valid UTF-8 make it nil.
*/
// With units_end, \u or \U and four hexadecimal digits end the string as a NUL byte does, which is what Mac OS X 10.4 and 10.5 do (behavior::STRING_ESCAPES).
fn lex_string(rs: &[char], start: usize, units_end: bool) -> Result<(String, bool, usize), PredicateParseError> {
    let q = rs[start];
    let mut i = start + 1;
    let mut b: Vec<u8> = Vec::new();
    let push = |b: &mut Vec<u8>, c: char| {
        let mut buf = [0u8; 4];
        b.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
    };
    let hex = |a: usize, n: usize| -> Option<u32> {
        if a + n > rs.len() || !rs[a..a + n].iter().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(&rs[a..a + n].iter().collect::<String>(), 16).ok()
    };
    let octal = |c: char| ('0'..='7').contains(&c);
    let mut closed = false;
    while i < rs.len() {
        let c = rs[i];
        if c == '\\' && i + 1 < rs.len() {
            let n = rs[i + 1];
            match n {
                'n' => b.push(b'\n'),
                't' => b.push(b'\t'),
                'r' => b.push(b'\r'),
                'f' => b.push(0x0c),
                'b' => b.push(0x08),
                'a' => b.push(0x07),
                'v' => b.push(0x0b),
                'x' | 'X' if hex(i + 2, 2).is_some() => {
                    b.push(hex(i + 2, 2).unwrap() as u8);
                    i += 4;
                    continue;
                }
                'u' | 'U' if hex(i + 2, 4).is_some() && units_end => {
                    b.push(0);
                    i += 6;
                    continue;
                }
                'u' | 'U' if hex(i + 2, 4).is_some() => {
                    if let Some(ch) = char::from_u32(hex(i + 2, 4).unwrap()) {
                        push(&mut b, ch);
                    }
                    i += 6;
                    continue;
                }
                d if d.is_ascii_digit() => {
                    // exactly three octal digits, with no digit after them
                    if i + 3 < rs.len() && octal(rs[i + 1]) && octal(rs[i + 2]) && octal(rs[i + 3]) && !(i + 4 < rs.len() && rs[i + 4].is_ascii_digit()) {
                        let v = u32::from_str_radix(&rs[i + 1..i + 4].iter().collect::<String>(), 8).unwrap();
                        b.push((v % 256) as u8);
                        i += 4;
                        continue;
                    }
                    return Err(syntax_err!(i, "string-octal-escape"));
                }
                other => push(&mut b, other),
            }
            i += 2;
            continue;
        }
        if c == q {
            i += 1;
            closed = true;
            break;
        }
        if c == '\n' {
            return Err(syntax_err!(i, "string-line-break"));
        }
        push(&mut b, c);
        i += 1;
    }
    if !closed {
        return Err(syntax_err!(start, "unclosed-string"));
    }
    if let Some(n) = b.iter().position(|&x| x == 0) {
        b.truncate(n);
    }
    if b.starts_with(MARK.as_bytes()) {
        b.drain(..MARK.len());
    }
    match String::from_utf8(b) {
        Ok(text) => Ok((text, false, i)),
        Err(_) => Ok((String::new(), true, i)),
    }
}

// token is a token with nothing but its text.
fn token(kind: Kind, text: String, pos: usize, end: usize) -> Token {
    Token {
        kind,
        text,
        name: String::new(),
        arg: String::new(),
        val: Value::Null,
        pos,
        end,
        esc: false,
        nil_s: false,
    }
}

// lex_name reads what is after the $ of a variable or the @ of a collection operator at start: its name, and where it ends.
#[inline(never)]
fn lex_name(rs: &[char], start: usize, version: [u32; 3]) -> Result<(String, usize), PredicateParseError> {
    let mut i = start + 1;
    // NSPredicate allows spaces between the sign and the name, as in @ count
    while i < rs.len() && is_space(rs[i]) {
        i += 1;
    }
    // $#name and @#name escape a reserved word
    let escaped = i + 1 < rs.len() && rs[i] == '#' && is_ident_start(rs[i + 1]);
    if escaped {
        i += 1;
    }
    let name_start = i;
    while i < rs.len() && is_ident_part(rs[i]) {
        i += 1;
    }
    if i == name_start || !is_ident_start(rs[name_start]) {
        return Err(match rs[start] {
            '$' => syntax_err!(start, "variable-without-name"),
            _ => syntax_err!(start, "at-without-name"),
        });
    }
    let name: String = rs[name_start..i].iter().collect();
    if !escaped && is_reserved(&name) && !is_key(&name, version) {
        return Err(syntax_err!(start, "reserved-word", "word" => rs[start..i].iter().collect::<String>()));
    }
    Ok((name, i))
}

// number_end is where the number that starts at start ends.
#[inline(never)]
fn number_end(rs: &[char], start: usize) -> usize {
    let mut i = start;
    let r = rs[i];
    if r == '0' && i + 2 < rs.len() && "xXoObB".contains(rs[i + 1]) && is_base_digit(rs[i + 1], rs[i + 2]) {
        // 0x1F, 0o17 or 0b101 (parse_number gives its value)
        let base = rs[i + 1];
        i += 2;
        while i < rs.len() && is_base_digit(base, rs[i]) {
            i += 1;
        }
        return i;
    }
    while i < rs.len() && is_digit(rs[i]) {
        i += 1;
    }
    if i < rs.len() && rs[i] == '.' {
        // 1.e2, 1. 5 and 1.(2) are the number 1 with a key path after it, as NSPredicate reads them
        if i > start && !rs.get(i + 1).is_some_and(|&c| is_digit(c)) {
            return i;
        }
        i += 1;
        while i < rs.len() && is_digit(rs[i]) {
            i += 1;
        }
    }
    if i < rs.len() && (rs[i] == 'e' || rs[i] == 'E') {
        let mut j = i + 1;
        if j < rs.len() && (rs[j] == '+' || rs[j] == '-') {
            j += 1;
        }
        if j < rs.len() && is_digit(rs[j]) {
            i = j;
            while i < rs.len() && is_digit(rs[i]) {
                i += 1;
            }
        }
    }
    i
}

/*
lex_specifier reads the format specifier at start: %K takes argument, the next one, as a key path, and %@ or a printf letter as a constant; %% is the string "%".

NSPredicate reads the % and then a token of its own, so there may be spaces between them, and a letter is the first of a whole word, after any length modifiers: %ld, but also %dx, and the AND of %dAND is lost. With an argument array the letter doesn't convert the argument.
*/
#[inline(never)]
fn lex_specifier(rs: &[char], start: usize, argument: Option<&PredicateArgument>) -> Result<Token, PredicateParseError> {
    let mut i = start + 1;
    while i < rs.len() && is_space(rs[i]) {
        i += 1;
    }
    if rs.get(i) == Some(&'#') && rs.get(i + 1).is_some_and(|&c| is_ident_start(c)) {
        i += 1;
    }
    let word = i;
    while i < rs.len() && is_ident_part(rs[i]) {
        i += 1;
    }
    let letter = match rs[word..i].iter().find(|c| !matches!(c, 'h' | 'l' | 'q' | 'L')) {
        Some(&c) => Some(c),
        None if word == i => rs.get(i).copied().inspect(|_| i += 1),
        None => None,
    };
    let spec: String = rs[start..i].iter().collect();
    let key_path = match letter {
        Some('%') => return Ok(token(Kind::Str, "%".to_string(), start, i)),
        Some('K') => true,
        Some('@' | 'd' | 'i' | 'u' | 'x' | 'X' | 'o' | 'O' | 'D' | 'U' | 'f' | 'F' | 'e' | 'E' | 'g' | 'G' | 'a' | 'A' | 'c' | 'C' | 's' | 'S' | 'p') => false,
        _ => return Err(syntax_err!(start, "format-specifier-unsupported", "spec" => spec)),
    };
    let Some(a) = argument else {
        return Err(syntax_err!(start, "format-specifier"));
    };
    let mut t = token(if key_path { Kind::ArgKey } else { Kind::ArgValue }, spec.clone(), start, i);
    match (key_path, a) {
        (true, PredicateArgument::KeyPath(path) | PredicateArgument::Value(Value::String(path))) => t.arg = path.clone(),
        (false, PredicateArgument::Value(v)) => t.val = v.clone(),
        _ => return Err(syntax_err!(start, "format-argument-kind", "spec" => spec, "want" => if key_path { "key path" } else { "value" })),
    }
    Ok(t)
}

/// lex reads a predicate's tokens as the release of that version does, each %K and %@ outside a string taking the next of args. A word that only later releases reserve is as if it had a # before it. truncated is where it stops at a non-ASCII character after a value: NSPredicate silently ignores the rest. Anywhere else such a character is a syntax error.
#[inline(never)]
pub(crate) fn lex(rs: &[char], args: &[PredicateArgument], version: [u32; 3]) -> Result<(Vec<Token>, Option<usize>), PredicateParseError> {
    let mut next = 0;
    // NSPredicate reads the predicate as a C string, so a NUL ends it wherever it is
    let nul = rs.iter().position(|&c| c == '\0');
    let rs = &rs[..nul.unwrap_or(rs.len())];
    let mut toks: Vec<Token> = Vec::new();
    let mut truncated = None;
    let mut i = 0;
    let s = |a: usize, b: usize| -> String { rs[a..b].iter().collect() };
    while i < rs.len() {
        let r = rs[i];
        if is_space(r) {
            i += 1;
            continue;
        }
        let start = i;
        let tok = |kind: Kind, text: String, end: usize| token(kind, text, start, end);
        let single = match r {
            '(' => Some(Kind::LParen),
            ')' => Some(Kind::RParen),
            '{' => Some(Kind::LBrace),
            '}' => Some(Kind::RBrace),
            '[' => Some(Kind::LBracket),
            ']' => Some(Kind::RBracket),
            ',' => Some(Kind::Comma),
            '.' if !(i + 1 < rs.len() && is_digit(rs[i + 1]) && !ends_value(&toks)) => Some(Kind::Dot),
            _ => None,
        };
        if let Some(k) = single {
            i += 1;
            toks.push(tok(k, r.to_string(), i));
            continue;
        }
        if r == '\'' || r == '"' {
            // a key or a subscript is read as the release reads it; of any other string evaluation has the release's reading (eval::old_literal)
            let is_key = matches!(toks.last(), Some(t) if matches!(t.kind, Kind::Dot | Kind::LBracket));
            let (text, nil_s, next) = lex_string(rs, start, is_key && STRING_ESCAPES.on(version))?;
            i = next;
            let mut t = tok(Kind::Str, text, i);
            t.nil_s = nil_s;
            toks.push(t);
            continue;
        }
        if r.is_ascii() && (is_digit(r) || r == '.') {
            i = number_end(rs, start);
            toks.push(tok(Kind::Number, s(start, i), i));
            continue;
        }
        if r == '$' || r == '@' {
            let name;
            (name, i) = lex_name(rs, start, version)?;
            let mut t = tok(if r == '$' { Kind::Var } else { Kind::AtWord }, s(start, i), i);
            t.name = name;
            toks.push(t);
            continue;
        }
        if r == '#' && i + 1 < rs.len() && is_ident_start(rs[i + 1]) {
            // #word is a key path even when the word is a keyword, such as #like, or a function name such as #trunc:
            let name;
            (name, i) = lex_word(rs, start + 1);
            let mut t = tok(Kind::Word, name, i);
            t.esc = true;
            toks.push(t);
            continue;
        }
        if !r.is_ascii() {
            if !ends_value(&toks) {
                return Err(syntax_err!(start, "non-ascii-character", "char" => r));
            }
            truncated = Some(i);
            i = rs.len();
            continue;
        }
        // UTI-CONFORMS-TO and UTI-EQUALS at the start of a word are the operator, whatever follows: a UTI-EQUALSb is a UTI-EQUALS b. Where a release doesn't have UTI-EQUALS yet it is UTI, a minus and EQUALS.
        if let Some(op) = uti_operator(&rs[start..]).filter(|op| *op != UTI_EQUALS || !UTI_OPERATORS.on(version)) {
            i += op.len();
            toks.push(tok(Kind::Op, op.to_string(), i));
            continue;
        }
        if is_ident_start(r) {
            let name;
            (name, i) = lex_word(rs, start);
            let mut t = tok(Kind::Word, name, i);
            t.esc = is_key(&t.text, version);
            toks.push(t);
            continue;
        }
        let two = if i + 1 < rs.len() { s(i, i + 2) } else { String::new() };
        if matches!(two.as_str(), "==" | "!=" | "<>" | "<=" | "=<" | ">=" | "=>" | "&&" | "||" | "**" | "<-" | "<<" | ">>" | ":=") {
            i += 2;
            toks.push(tok(Kind::Op, two, i));
            continue;
        }
        if r == '%' {
            let t = lex_specifier(rs, start, args.get(next))?;
            next += usize::from(t.kind != Kind::Str);
            i = t.end;
            toks.push(t);
            continue;
        }
        if matches!(r, '=' | '<' | '>' | '!' | '+' | '-' | '*' | '/' | '&' | '|' | '^' | '~') {
            i += 1;
            toks.push(tok(Kind::Op, r.to_string(), i));
            continue;
        }
        return Err(syntax_err!(start, "unexpected-character", "char" => r));
    }
    let truncated = truncated.or(nul);
    let end = truncated.unwrap_or(rs.len());
    toks.push(token(Kind::Eof, String::new(), end, end));
    Ok((toks, truncated))
}

/*
lex_word reads a word, and the function name that it begins, such as add:to:. It gives the text and where it ends.

There can be spaces around the colons of a name that has its arguments after it, and a # before its later words, as in add : #to :(1, 2). They aren't a part of the name.
*/
#[inline(never)]
fn lex_word(rs: &[char], start: usize) -> (String, usize) {
    let space = |mut i: usize| {
        while rs.get(i).is_some_and(|&c| is_space(c)) {
            i += 1;
        }
        i
    };
    let word = |mut i: usize| {
        while rs.get(i).is_some_and(|&c| is_ident_part(c)) {
            i += 1;
        }
        i
    };
    let first = word(start);
    let mut name: String = rs[start..first].iter().collect();
    let mut end = first;
    while rs.get(space(end)) == Some(&':') {
        name.push(':');
        end = space(end) + 1;
        let sign = usize::from(rs.get(space(end)) == Some(&'#'));
        let from = space(end) + sign;
        if rs.get(from).is_some_and(|&c| is_ident_start(c)) {
            name.extend(&rs[from..word(from)]);
            end = word(from);
        }
    }
    if name.contains(':') && rs.get(space(end)) == Some(&'(') {
        return (name, end);
    }
    // without arguments it isn't a call, and only what is written together is a word
    end = first;
    while rs.get(end) == Some(&':') {
        end = word(end + 1);
    }
    (rs[start..end].iter().collect(), end)
}

// uti_operator is UTI-CONFORMS-TO or UTI-EQUALS when rs starts with it.
fn uti_operator(rs: &[char]) -> Option<&'static str> {
    ["UTI-CONFORMS-TO", UTI_EQUALS]
        .into_iter()
        .find(|op| rs.len() >= op.len() && op.chars().zip(rs).all(|(a, b)| a.eq_ignore_ascii_case(b)))
}

// old_string reads a string literal, quotes included, as Mac OS X 10.4 and 10.5 do: its text, or None for nil.
pub(crate) fn old_string(literal: &str) -> Option<String> {
    let rs: Vec<char> = literal.chars().collect();
    match lex_string(&rs, 0, true) {
        Ok((text, false, _)) => Some(text),
        _ => None,
    }
}
