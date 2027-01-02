use std::fmt;

use tandem_core::{ColumnMask, Masked, NameRule, Origin, Origins, Tab, TextRange};

use crate::contents::{MASKED, cleaned, is_broken_json, mask};

/// A value that may leave for an agent: masked, or looked at and found harmless. A value in full does not fit where one of
/// these is wanted, so nobody forgets to ask. That stops a mistake and no intent: [`Self::of_tab`] takes what a tab says as
/// it is, and somebody could make up a tab.
///
/// ```
/// # use tandem_core::{ColumnMask, NameRule};
/// # use tandem_policy::{AgentValue, for_agent};
/// fn send(_: AgentValue) {}
///
/// let value = "anna@example.com";
/// send(for_agent(Some(value), &ColumnMask::Open, &NameRule::default()).unwrap());
/// ```
/// ```compile_fail,E0308
/// # use tandem_policy::AgentValue;
/// fn send(_: AgentValue) {}
///
/// let value = "anna@example.com";
/// send(value.to_owned());
/// ```
/// ```compile_fail,E0277
/// # use tandem_policy::AgentValue;
/// let value: AgentValue = "anna@example.com".into();
/// ```
/// ```compile_fail,E0423
/// # use tandem_policy::AgentValue;
/// let value = AgentValue(String::from("anna@example.com"));
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct AgentValue(String);

impl AgentValue {
    /// The text of a tab, just as it is. An agent changes it by position, so it has to see every sign that is there, also an
    /// email that the human has typed into a condition. `SECURITY.md` and the setup screen say so.
    pub fn of_tab(tab: &Tab) -> Self {
        Self(tab.text.to_string())
    }

    /// The same for the part that the human has selected. `None` if the text has no such part.
    pub fn of_selection(tab: &Tab, part: TextRange) -> Option<Self> {
        let part = part.fits(&tab.text).then(|| part.start()..part.end())?;
        Some(Self(tab.text.slice(part).to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }

    /// Leaves out the characters in front of this one, for an agent that has read them. As with [`Self::cut_to`], nobody can
    /// do that before it was looked at: what is masked does not depend on where a part begins.
    pub fn from_character(mut self, from: usize) -> Self {
        let start = self.0.char_indices().nth(from);
        let start = start.map_or(self.0.len(), |(start, _)| start);
        self.0.drain(..start);
        self
    }

    /// Keeps the first `most` characters. If that leaves something out, it also says how many there were, because the answer
    /// has to say so.
    ///
    /// Only here can a value be cut, and so never before it was looked at: the first half of a token does not look like one.
    pub fn cut_to(mut self, most: usize) -> (Self, Option<usize>) {
        let Some((end, _)) = self.0.char_indices().nth(most) else {
            return (self, None);
        };
        let length = self.0.chars().count();
        self.0.truncate(end);
        // A megabyte of it may wait in an answer with many others.
        self.0.shrink_to_fit();
        (self, Some(length))
    }
}

impl Masked for AgentValue {
    fn masked(&self) -> &str {
        &self.0
    }
}

/// It may leave for an agent, and a log is no agent.
impl fmt::Debug for AgentValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[value]")
    }
}

/// What an agent gets of one value of a result. `None` is `NULL`, and `names` are the words that make a key in JSON a
/// sensitive one. In a column that is hidden nobody hears that a value is `NULL`, because that says something about a
/// person too.
///
/// A column that is open can still hold what must not leave, so every value is looked into.
pub fn for_agent(value: Option<&str>, column: &ColumnMask, names: &NameRule) -> Option<AgentValue> {
    let hidden = match column {
        ColumnMask::Masked(origins) | ColumnMask::Made(origins) => label(origins, names),
        ColumnMask::NotKnown => MASKED.into(),
        ColumnMask::Json(_) if is_broken_json(value?, names) => MASKED.into(),
        ColumnMask::Open | ColumnMask::Json(_) => return Some(text_for_agent(value?, names)),
    };
    Some(AgentValue(hidden))
}

/// What an agent gets of a text that comes from no column of a result, such as the comment on a table or a message of the
/// server.
pub fn text_for_agent(text: &str, names: &NameRule) -> AgentValue {
    AgentValue(cleaned(text, names).unwrap_or_else(|| text.to_owned()))
}

/// As PostgreSQL has it.
const LONGEST_NAME: usize = 63;

/// Says what was there if all of it comes from columns or keys of one kind. The name of a column is no secret.
fn label(origins: &Origins, names: &NameRule) -> String {
    // Anything else could look like more than a mask, or end it early.
    let is_plain = |name: &&str| {
        let is_sign = |sign: char| sign.is_alphanumeric() || sign == '_';
        !name.is_empty() && name.chars().count() <= LONGEST_NAME && name.chars().all(is_sign)
    };
    let mut words = origins.iter().map(|origin| {
        let name = match origin {
            Origin::Column(column) => Some(&column.name),
            Origin::JsonKey { key, .. } => key.as_ref(),
        }?;
        names.word_in(name).or(Some(name.as_str()).filter(is_plain))
    });
    match words.next() {
        Some(Some(word)) if words.all(|other| other == Some(word)) => mask(word),
        _ => MASKED.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_cut_between_two_characters_and_says_how_long_it_was() {
        let value = "ế🐘 và a";
        for (most, left, length) in [
            (0, "", Some(7)),
            (1, "ế", Some(7)),
            (2, "ế🐘", Some(7)),
            (6, "ế🐘 và ", Some(7)),
            (7, value, None),
            (usize::MAX, value, None),
        ] {
            let cut = AgentValue(value.to_owned()).cut_to(most);
            assert_eq!(cut, (AgentValue(left.to_owned()), length), "{most}");
        }
        assert_eq!(AgentValue(String::new()).cut_to(0).1, None);
    }
}
