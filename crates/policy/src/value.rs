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
