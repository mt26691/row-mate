//! What an answer is made of. Nothing here takes a `String`, so no value gets into an answer before `policy` has looked at
//! it, whoever writes the answer.

use std::fmt;

use serde::Serialize;
use serde_json::Value;
use tandem_core::{RunId, SourceId, TabId};
use tandem_policy::AgentValue;

/// What may leave for the agent: one JSON object, masked and short enough. Send it as it is. Nothing may be added, because
/// its size was measured and its content was recorded.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer(String);

impl Answer {
    pub fn new<const N: usize>(entries: [(&'static str, Content); N]) -> Self {
        Self(Content::object(entries).0)
    }

    pub fn as_json(&self) -> &str {
        &self.0
    }
}

/// Masked values are rows all the same, and a log gets none.
impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{} bytes]", self.0.len())
    }
}

/// A part of an [`Answer`]: our own words, numbers, ids, what `policy` has let through, and lists and objects of these.
///
/// ```
/// # use tandem_core::{ColumnMask, NameRule, TabId};
/// # use tandem_policy::for_agent;
/// # use tandem_runtime::{Answer, Content};
/// let cell = for_agent(Some("anna@example.com"), &ColumnMask::NotKnown, &NameRule::default());
/// let answer = Answer::new([
///     ("tab", TabId::new(7).into()),
///     ("rows", vec![Content::from(vec![cell])].into()),
///     ("more", true.into()),
/// ]);
/// assert_eq!(answer.as_json(), r#"{"tab":"tab_7","rows":[["[masked]"]],"more":true}"#);
/// ```
///
/// A text that was made while the program runs does not fit, whether it is a value, a name or a message of the server:
///
/// ```compile_fail,E0277
/// # use tandem_runtime::Content;
/// let content: Content = String::from("anna@example.com").into();
/// ```
/// ```compile_fail,E0597
/// # use tandem_runtime::Content;
/// let value = String::from("anna@example.com");
/// let content = Content::from(value.as_str());
/// ```
/// ```compile_fail,E0277
/// # use tandem_core::Hidden;
/// # use tandem_runtime::Content;
/// let content: Content = Hidden::from("anna@example.com").into();
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct Content(
    /// The JSON of it. `serde_json` would sort the entries of an object, and what matters most belongs in front.
    String,
);

impl Content {
    /// Keeps the order.
    pub fn object<const N: usize>(entries: [(&'static str, Self); N]) -> Self {
        let entry = |(key, content): (_, Self)| format!("{}:{}", Value::from(key), content.0);
        Self(format!("{{{}}}", entries.map(entry).join(",")))
    }
}

impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[content]")
    }
}

impl From<Words> for Content {
    fn from(words: Words) -> Self {
        Self(Value::from(words.0).to_string())
    }
}

impl From<bool> for Content {
    fn from(yes: bool) -> Self {
        Self(yes.to_string())
    }
}

impl<T: Into<Self>> From<Option<T>> for Content {
    fn from(maybe: Option<T>) -> Self {
        maybe.map_or_else(|| Self("null".to_owned()), Into::into)
    }
}

impl<T: Into<Self>> From<Vec<T>> for Content {
    fn from(list: Vec<T>) -> Self {
        let list = list.into_iter().map(|one| one.into().0);
        Self(format!("[{}]", list.collect::<Vec<_>>().join(",")))
    }
}

/// Text for an agent, such as the message of an error.
///
/// ```
/// # use tandem_core::{ColumnMask, NameRule};
/// # use tandem_policy::for_agent;
/// # use tandem_runtime::Words;
/// let name = for_agent(Some("orders"), &ColumnMask::NotKnown, &NameRule::default());
/// let _ = Words::from(["There is no table ".into(), name.into(), ".".into()]);
/// ```
/// ```compile_fail,E0277
/// # use tandem_runtime::Words;
/// let message: Words = String::from(r#"invalid input syntax for type integer: "anna@example.com""#).into();
/// ```
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Words(String);

impl Words {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Words {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[words]")
    }
}

impl From<&'static str> for Words {
    fn from(our_own: &'static str) -> Self {
        Self(our_own.to_owned())
    }
}

impl From<AgentValue> for Words {
    fn from(value: AgentValue) -> Self {
        Self(value.into_string())
    }
}

impl<const N: usize> From<[Self; N]> for Words {
    fn from(parts: [Self; N]) -> Self {
        Self(parts.map(|part| part.0).concat())
    }
}

impl From<&'static str> for Content {
    fn from(our_own: &'static str) -> Self {
        Words::from(our_own).into()
    }
}

impl From<AgentValue> for Content {
    fn from(value: AgentValue) -> Self {
        Words::from(value).into()
    }
}

/// As numbers where they stand alone.
macro_rules! numbers {
    ($($number:ty)*) => {$(
        impl From<$number> for Content {
            fn from(number: $number) -> Self {
                Self(number.to_string())
            }
        }

        impl From<$number> for Words {
            fn from(number: $number) -> Self {
                Self(number.to_string())
            }
        }
    )*};
}

numbers! { u32 u64 usize i64 }

/// As text such as `tab_7`, because they are larger than what many programs can read as a number.
macro_rules! ids {
    ($($id:ty)*) => {$(
        impl From<$id> for Words {
            fn from(id: $id) -> Self {
                Self(id.to_string())
            }
        }

        impl From<$id> for Content {
            fn from(id: $id) -> Self {
                Words::from(id).into()
            }
        }
    )*};
}

ids! { SourceId TabId RunId }
