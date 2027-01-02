//! Reads a filter in Google's Logging query language. Needs neither Google nor `gcloud`.
//!
//! What Google says about the language, and what we only believe, is in `knowledge/facts/gcloud.md`.

mod color;
mod scan;
#[cfg(test)]
mod tests;

use tandem_connector_api::{
    Answer, Language, LineState, QuickLook, RelationRef, StatementClass, StatementSpan,
    StatementWish, Syntax, TextRange,
};

use scan::{Inside, Kind, Scanner};

/// Filters of Google Cloud Logging. The whole text is one of them, or none if nothing but space and comments is in it.
#[derive(Clone, Copy, Debug, Default)]
pub struct LogLanguage;

impl Language for LogLanguage {
    /// None is an empty filter, which Google allows, and no mistake of the human.
    fn split(&self, text: &str) -> Vec<StatementSpan> {
        if is_empty(text) {
            return Vec::new();
        }
        let filter = behind_space(text);
        let start = text.len() - filter.len();
        vec![StatementSpan {
            range: TextRange::new(start, start + filter.trim_end().len()),
            reach: TextRange::new(0, text.len()),
        }]
    }

    /// `gcloud logging read` can do nothing but read, whatever the filter says.
    fn quick_look(&self, _filter: &str) -> QuickLook {
        QuickLook {
            class: StatementClass::Read,
            missing_where: Answer::No,
        }
    }

    /// Logs have no tables, so nobody should ask.
    fn build(&self, wish: &StatementWish) -> String {
        match wish {
            StatementWish::OpenTable(_) => "-- Logs have no tables.".into(),
        }
    }

    /// As with [`Self::build`], nobody should ask.
    fn name(&self, name: &RelationRef) -> String {
        name.name.clone()
    }

    fn color(
        &self,
        line: &str,
        above: &LineState,
        found: &mut Vec<(TextRange, Syntax)>,
    ) -> LineState {
        color::color(line, above, found)
    }
}

/// Some files begin with a byte order mark. An editor does not show it, and to Google it would be a letter of the first
/// word.
fn behind_space(text: &str) -> &str {
    text.trim_start_matches(|first: char| first == '\u{feff}' || first.is_whitespace())
}

/// Whether nothing but space and comments is in it. Google would take brackets around it for a mistake.
pub(crate) fn is_empty(filter: &str) -> bool {
    Scanner::new(behind_space(filter).trim_end()).all(|token| token.kind == Kind::Comment)
}

/// Whether the filter compares the field `timestamp` with something. Then the human has chosen the range there.
///
/// A function of it is no such comparison: `CAST(timestamp, STRING) =~ "T03:"` reads one hour of every day.
pub(crate) fn sets_range(filter: &str) -> bool {
    let filter = behind_space(filter);
    let (mut is_timestamp, mut in_path) = (false, false);
    for token in Scanner::new(filter) {
        let text = &filter[token.start..token.end];
        let name = match token.kind {
            Kind::Comment => continue,
            Kind::Operator if is_timestamp => return true,
            Kind::Word => text,
            Kind::Text | Kind::Unsure => text.get(1..text.len() - 1).unwrap_or_default(),
            _ => "",
        };
        // Google takes the names of its own fields in capitals too.
        is_timestamp = !in_path && name.eq_ignore_ascii_case("timestamp");
        in_path = token.kind == Kind::Word && text.ends_with('.');
    }
    false
}

/// What has no partner, and the byte where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unpaired {
    /// The start of a string that has no end.
    Quote(usize),
    Open(usize),
    Close(usize),
}

/// A filter without any of these cannot end brackets around it, and not hide their end, as long as that stands in a line
/// of its own.
///
/// Google's documentation does not say whether `'…'` is a string. So both have to be right: in `') OR ('` the apostrophes
/// may hide the brackets or may not.
pub(crate) fn unpaired(filter: &str) -> Option<Unpaired> {
    unpaired_in(Scanner::new(filter)).or_else(|| unpaired_in(Scanner::without_apostrophes(filter)))
}

fn unpaired_in(mut scanner: Scanner<'_>) -> Option<Unpaired> {
    let (mut open, mut last) = (Vec::new(), 0);
    for token in scanner.by_ref() {
        last = token.start;
        match token.kind {
            Kind::Open => open.push(token.start),
            Kind::Close if open.pop().is_none() => return Some(Unpaired::Close(token.start)),
            _ => {}
        }
    }
    // A string without an end has hidden the brackets behind it, so it comes first.
    match scanner.inside() {
        Inside::Nothing => open.pop().map(Unpaired::Open),
        Inside::Text | Inside::Unsure => Some(Unpaired::Quote(last)),
    }
}
