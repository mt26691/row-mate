//! The colors of a filter, line by line.

use tandem_connector_api::{LineState, Syntax, TextRange};

use super::behind_space;
use super::scan::{Inside, Kind, Scanner, operator};

// The bits of `LineState::code`.
/// Always there. So only the first line has the default above it.
const NOT_FIRST: u64 = 1;
/// A value has to follow.
const COMPARES: u64 = 1 << 1;
const IN_TEXT: u64 = 1 << 2;
const IN_UNSURE: u64 = 1 << 3;

pub(super) fn color(
    line: &str,
    above: &LineState,
    found: &mut Vec<(TextRange, Syntax)>,
) -> LineState {
    let mut compares = above.code & COMPARES != 0;
    let mut scanner = Scanner::below(
        line,
        match above.code {
            code if code & IN_TEXT != 0 => Inside::Text,
            code if code & IN_UNSURE != 0 => Inside::Unsure,
            _ => Inside::Nothing,
        },
    );
    if *above == LineState::default() {
        scanner.skip_to(line.len() - behind_space(line).len());
    }
    let mut sign = None;
    let mut unsure = false;
    for token in scanner.by_ref() {
        let text = &line[token.start..token.end];
        let mut start = token.start;
        let syntax = match token.kind {
            Kind::Comment => Some(Syntax::Comment),
            Kind::Text => Some(Syntax::String),
            // The name of a field, whatever it looks like.
            Kind::Word if operator(line[token.end..].trim_ascii_start()) > 0 => None,
            Kind::Word if matches!(text, "AND" | "OR" | "NOT") => {
                (!compares).then_some(Syntax::Keyword)
            }
            Kind::Word if is_number(text) => {
                if sign.is_some_and(|sign| sign + 1 == start) {
                    start -= 1;
                }
                Some(Syntax::Number)
            }
            _ => None,
        };
        // To Google a comment stands between words. What this is instead, nobody says, and so for the rest of the line.
        unsure |= token.kind == Kind::Word && text.contains("--");
        if let Some(syntax) = syntax
            && !unsure
        {
            found.push((TextRange::new(start, token.end), syntax));
        }
        // Without a comparison before it, a dash stands for NOT.
        sign = (token.kind == Kind::Dash && compares).then_some(token.start);
        compares = match token.kind {
            Kind::Operator => true,
            Kind::Comment | Kind::Dash => compares,
            _ => false,
        };
    }
    let inside = match scanner.inside() {
        Inside::Nothing => 0,
        Inside::Text => IN_TEXT,
        Inside::Unsure => IN_UNSURE,
    };
    LineState {
        code: NOT_FIRST | if compares { COMPARES } else { 0 } | inside,
        until: None,
    }
}

/// Digits, perhaps with a fraction and an exponent. So no version, no date and no duration.
fn is_number(word: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let (number, exponent) = match word.split_once(['e', 'E']) {
        Some((number, exponent)) => (number, Some(exponent)),
        None => (word, None),
    };
    let (whole, fraction) = match number.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (number, None),
    };
    digits(whole)
        && fraction.is_none_or(digits)
        && exponent.is_none_or(|text| digits(text.strip_prefix(['+', '-']).unwrap_or(text)))
}
