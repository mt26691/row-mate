use std::fmt;

use tandem_core::{ColumnMask, NameRule};

/// A value that may leave for an agent: masked, or looked at and found harmless. Nobody can make one from a text, so a
/// value in full does not fit where one of these is wanted:
///
/// ```
/// # use tandem_core::{ColumnMask, NameRule};
/// # use tandem_policy::{AgentValue, for_agent};
/// fn send(_: AgentValue) {}
///
/// let value = "anna@example.com";
/// send(for_agent(Some(value), &ColumnMask::Open, &NameRule::default()));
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
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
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

/// It may leave for an agent, and a log is no agent.
impl fmt::Debug for AgentValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[value]")
    }
}

/// What an agent gets of one value. `None` is `NULL`, and `names` are the words that make a key in JSON a sensitive one.
///
/// T302 says what becomes of each kind of column, and looks for what gives itself away, such as a token. Until then nobody
/// has looked at the value, so none leaves, not even the one of a column that is open.
pub fn for_agent(value: Option<&str>, column: &ColumnMask, names: &NameRule) -> AgentValue {
    let (_, _, _) = (value, column, names);
    AgentValue("[masked]".into())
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
