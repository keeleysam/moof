/*
Where grapheme clusters and words begin, by the rules of UAX #29 as ICU has them (char.txt and word.txt), for \X and for \b under the flag w.

ICU also has dictionaries, for text without spaces between words: Thai, Lao, Khmer, Burmese, Chinese and Japanese. There are none here, so in those scripts nearly every character is a word. Its rules leave the syllables of Hangul to a dictionary too, but it has none for them, so they are only a word with each other.
*/

use super::property::{grapheme_break_for, indic_conjunct_break, is_extended_pictographic, word_break};
use super::tables::{GraphemeBreak as G, IndicConjunctBreak as I, WordBreak as W};
use alloc::vec;
use alloc::vec::Vec;

// The characters of a text with the places where they start. A surrogate by itself is None, and for ICU an ordinary character, not the control character that UAX #29 has it as.
fn characters(text: &[u16]) -> Vec<(usize, Option<char>)> {
    let mut at = 0;
    char::decode_utf16(text.iter().copied())
        .map(|c| {
            let c = c.ok();
            let start = at;
            at += c.map_or(1, char::len_utf16);
            (start, c)
        })
        .collect()
}

// The class of a character before ICU 68, which knew only marks and Hangul: a joiner was a control character, and flags stood alone.
fn old_class(c: char, class: G, icu: u32) -> G {
    match class {
        // a mark before Unicode 9
        G::Zwj if icu < 58 => G::Extend,
        G::Zwj => G::Control,
        G::Extend if ('\u{1f3fb}'..='\u{1f3ff}').contains(&c) => G::Other,
        G::SpacingMark | G::Prepend | G::RegionalIndicator => G::Other,
        class => class,
    }
}

pub(crate) fn graphemes(text: &[u16], icu: u32, apple: bool) -> Vec<bool> {
    let mut starts = vec![false; text.len()];
    // what went before: the break class, whether a pictograph and extenders came just before, and before a joiner
    let mut before = G::Control;
    let mut regional_indicators = 0;
    let mut pictograph = false;
    let mut joined_pictograph = false;
    // a consonant with extenders after it, and whether a linker was among them
    let mut consonant = false;
    let mut linker = false;
    for (start, c) in characters(text) {
        let (class, conjunct, pictographic) = match c {
            None => (G::Other, I::Other, false),
            Some(c) if icu < 68 => (old_class(c, grapheme_break_for(icu, apple, c), icu), I::Other, false),
            Some(c) => (grapheme_break_for(icu, apple, c), indic_conjunct_break(c), is_extended_pictographic(c)),
        };
        let joins = match (before, class) {
            (G::Cr, G::Lf) => true,
            (G::Control | G::Cr | G::Lf, _) | (_, G::Control | G::Cr | G::Lf) => false,
            (_, G::Extend | G::Zwj | G::SpacingMark) | (G::Prepend, _) => true,
            (G::L, G::L | G::V | G::Lv | G::Lvt) | (G::Lv | G::V, G::V | G::T) | (G::Lvt | G::T, G::T) => true,
            (G::RegionalIndicator, G::RegionalIndicator) => regional_indicators % 2 == 1,
            _ => pictographic && joined_pictograph || conjunct == I::Consonant && consonant && linker,
        };
        starts[start] = !joins;
        joined_pictograph = pictograph && class == G::Zwj;
        pictograph = pictographic || pictograph && class == G::Extend;
        match conjunct {
            I::Consonant => (consonant, linker) = (true, false),
            I::Linker => linker = true,
            I::Extend => {}
            I::Other => consonant = false,
        }
        regional_indicators = if class == G::RegionalIndicator { regional_indicators + 1 } else { 0 };
        before = class;
    }
    starts
}

// Whether a unit is a syllable of Hangul to ICU's rules for words, which took it for a letter like any other before ICU 50.
fn is_syllable(unit: u16, icu: u32) -> bool {
    icu >= 50 && (0xac00..=0xd7a3).contains(&unit)
}

// Whether a colon ends a word although Unicode has it in the middle of one, as in a:b. ICU did this from version 72 to 76, and Apple's rules for words still do.
fn is_colon(c: char, icu: u32, apple: bool) -> bool {
    let ends = |apples_first: u32| (72..77).contains(&icu) || apple && icu >= apples_first;
    match c {
        ':' => ends(57),
        '\u{fe55}' | '\u{ff1a}' => ends(72),
        _ => false,
    }
}

// Whether a character is Chinese or Japanese, which ICU has a dictionary for.
fn is_kana_or_han(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{2fd5}' | '々' | '〇' | '〡'..='〩' | '〱'..='〵' | '〸'..='〻' | 'ぁ'..='ゖ' | 'ゝ'..='ゟ' | 'ァ'..='ヺ' | 'ー'..='ヿ' | 'ㇰ'..='ㇿ' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | 'ｦ'..='ﾝ' | '\u{20000}'..='\u{3ffff}')
}

/*
The class that the rules of a version of ICU have a character in.

- Unicode 5.1, which ICU 4.0 has, put . and ' in the middle of both words and numbers. Before that ICU went by Grapheme_Cluster_Break for the marks.
- Unicode 6.3, in ICU 52, gave Hebrew and the quotation marks in it classes of their own.
- Unicode 11, in ICU 62, keeps several spaces together.
*/
fn class_of(c: char, icu: u32, apple: bool) -> W {
    match word_break(c) {
        _ if is_colon(c, icu, apple) => W::Other,
        _ if icu < 40 && grapheme_break_for(icu, apple, c) == G::Extend => W::Extend,
        W::SingleQuote | W::MidNumLet if icu < 40 => match c {
            '.' => W::MidNum,
            '\'' | '\u{2019}' => W::MidLetter,
            _ => W::Other,
        },
        W::HebrewLetter if icu < 52 => W::ALetter,
        W::SingleQuote if icu < 52 => W::MidNumLet,
        W::DoubleQuote if icu < 52 => W::Other,
        W::WSegSpace if icu < 62 => W::Other,
        class => class,
    }
}

pub(crate) fn words(text: &[u16], icu: u32, apple: bool) -> Vec<bool> {
    let mut starts = vec![false; text.len()];
    let syllable = |at: usize| is_syllable(text[at], icu);
    let characters: Vec<(usize, W, bool)> = characters(text)
        .into_iter()
        .map(|(start, c)| {
            (
                start,
                c.filter(|_| !syllable(start)).map_or(W::Other, |c| class_of(c, icu, apple)),
                icu >= 58 && c.is_some_and(is_extended_pictographic),
            )
        })
        .collect();
    let ignored = |class: W| matches!(class, W::Extend | W::Format | W::Zwj);
    let ends_line = |class: W| matches!(class, W::Cr | W::Lf | W::Newline);
    let letter = |class: W| matches!(class, W::ALetter | W::HebrewLetter);
    // before ICU 74 a word ended where Chinese or Japanese began or ended, also before a mark
    let looked_up = |at: usize| (50..74).contains(&icu) && char::decode_utf16(text[at..].iter().copied()).next().is_some_and(|c| c.is_ok_and(is_kana_or_han));
    // the last two characters that count, without extenders and format characters, since the last line break
    let mut last: Option<W> = None;
    let mut last_but_one: Option<W> = None;
    let mut regional_indicators = 0;
    for (index, &(start, class, pictographic)) in characters.iter().enumerate() {
        let before = index.checked_sub(1).map(|i| characters[i].1);
        let joins = match (before, last) {
            (None, _) => false,
            (Some(W::Cr), _) if class == W::Lf => true,
            (Some(before), _) if ends_line(before) || ends_line(class) => false,
            _ if looked_up(start) != looked_up(characters[index - 1].0) => false,
            (Some(W::Zwj), _) if pictographic => true,
            (Some(W::WSegSpace), _) if class == W::WSegSpace => true,
            _ if ignored(class) => true,
            _ if syllable(start) && syllable(start - 1) => true,
            (_, None) => false,
            (_, Some(last)) => {
                let next = characters[index + 1..].iter().map(|c| c.1).find(|&class| !ignored(class));
                let next_letter = next.is_some_and(letter);
                match (last, class) {
                    (W::ALetter | W::HebrewLetter | W::Numeric, W::ALetter | W::HebrewLetter | W::Numeric) => true,
                    (W::HebrewLetter, W::SingleQuote) => true,
                    (W::ALetter | W::HebrewLetter, W::MidLetter | W::MidNumLet | W::SingleQuote) => next_letter,
                    (W::MidLetter | W::MidNumLet | W::SingleQuote, W::ALetter | W::HebrewLetter) if last_but_one.is_some_and(letter) => true,
                    (W::HebrewLetter, W::DoubleQuote) => next == Some(W::HebrewLetter),
                    (W::DoubleQuote, W::HebrewLetter) => last_but_one == Some(W::HebrewLetter),
                    (W::Numeric, W::MidNum | W::MidNumLet | W::SingleQuote) => next == Some(W::Numeric),
                    (W::MidNum | W::MidNumLet | W::SingleQuote, W::Numeric) => last_but_one == Some(W::Numeric),
                    (W::Katakana, W::Katakana) => true,
                    (W::ALetter | W::HebrewLetter | W::Numeric | W::Katakana | W::ExtendNumLet, W::ExtendNumLet) => true,
                    (W::ExtendNumLet, W::ALetter | W::HebrewLetter | W::Numeric | W::Katakana) => true,
                    (W::RegionalIndicator, W::RegionalIndicator) => regional_indicators % 2 == 1,
                    _ => false,
                }
            }
        };
        starts[start] = !joins;
        if ends_line(class) {
            (last, last_but_one, regional_indicators) = (None, None, 0);
        } else if !ignored(class) || !joins {
            last_but_one = last;
            last = Some(class);
            regional_indicators = if class == W::RegionalIndicator { regional_indicators + 1 } else { 0 };
        }
    }
    starts
}
