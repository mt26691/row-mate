//! What an answer is made of. Nothing here takes a `String`, a number or a `bool`, because a value of a row can be each of
//! them. So nobody forgets to ask `policy` first.
//!
//! This stops a mistake, and nobody who means to get around it: a [`Revision`] or a [`Tally`] can be made of any number.
//!
//! **If you need another number,** give [`Count`] a function that takes what it is counted from, and not the number.

use std::fmt;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tandem_core::{Revision, RunId, SourceId, TabId, Tally};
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

/// A part of an [`Answer`]: our own words, ids, [counts](Count) and [flags](Flag), what `policy` has let through, and lists
/// and objects of these.
///
/// ```
/// # use tandem_core::{ColumnMask, NameRule, TabId};
/// # use tandem_policy::for_agent;
/// # use tandem_runtime::{Answer, Content, Count, Flag};
/// let cell = for_agent(Some("anna@example.com"), &ColumnMask::NotKnown, &NameRule::default());
/// let rows = vec![Content::from(vec![cell])];
/// let answer = Answer::new([
///     ("tab", TabId::new(7).into()),
///     ("count", Count::of(&rows).into()),
///     ("rows", rows.into()),
///     ("more", Flag::Yes.into()),
/// ]);
/// assert_eq!(answer.as_json(), r#"{"tab":"tab_7","count":1,"rows":[["[masked]"]],"more":true}"#);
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
///
/// Neither do a number and a `bool`. A salary and a diagnosis can be one:
///
/// ```compile_fail,E0277
/// # use tandem_runtime::{Cell, Content};
/// # fn answer(cell: Cell<'_>) -> Option<Content> {
/// let Cell::Integer(salary) = cell else { return None };
/// Some(salary.into())
/// # }
/// ```
/// ```compile_fail,E0277
/// # use tandem_runtime::{Cell, Content};
/// # fn answer(cell: Cell<'_>) -> Option<Content> {
/// let Cell::Boolean(is_ill) = cell else { return None };
/// Some(is_ill.into())
/// # }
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

/// Something that is so or not, such as whether there are more rows. In JSON it is `true` or `false`.
///
/// There is no way from a `bool` to it, so whoever makes one writes down both cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Yes,
    No,
}

impl From<Flag> for Content {
    fn from(flag: Flag) -> Self {
        Self(matches!(flag, Flag::Yes).to_string())
    }
}

/// A number that comes from counting or measuring. One from a row does not fit by itself.
///
/// ```compile_fail,E0423
/// # use tandem_runtime::Count;
/// let count = Count(4_111_111_111_111_111);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Count(u64);

impl Count {
    /// How many there are in this list.
    pub fn of<T>(list: &[T]) -> Self {
        Self(list.len().try_into().unwrap_or(u64::MAX))
    }

    /// How many rows a run has loaded.
    pub fn rows(tally: &Tally) -> Self {
        Self(tally.rows)
    }

    pub fn milliseconds(took: Duration) -> Self {
        Self(took.as_millis().try_into().unwrap_or(u64::MAX))
    }
}

/// For the call that goes on from it.
impl From<Revision> for Count {
    fn from(revision: Revision) -> Self {
        Self(revision.number())
    }
}

impl From<Count> for Content {
    fn from(count: Count) -> Self {
        Self(count.0.to_string())
    }
}

impl From<Count> for Words {
    fn from(count: Count) -> Self {
        Self(count.0.to_string())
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
/// # use tandem_core::NameRule;
/// # use tandem_policy::text_for_agent;
/// # use tandem_runtime::Words;
/// let name = text_for_agent("orders", &NameRule::default());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::Cell;
    use tandem_core::{Hidden, Secret, Timestamp};

    /// Does not compile as soon as one of them fits: then there are two ways to read `_`, and the compiler says that it
    /// needs a type.
    macro_rules! fits_nowhere {
        ($($from:ty)*) => {
            $(fits_nowhere! { @ $from => Content Words Count Flag AgentValue })*
        };
        (@ $from:ty => $($to:ty)*) => {$(
            const _: fn() = || {
                trait Fits<How> {
                    fn fits() {}
                }
                struct ByItself;
                impl<T: ?Sized> Fits<()> for T {}
                impl<T: Into<$to>> Fits<ByItself> for T {}
                <$from as Fits<_>>::fits();
            };
        )*};
    }

    fits_nowhere! {
        bool char
        i8 i16 i32 i64 i128 isize
        u8 u16 u32 u64 u128 usize
        f32 f64
        String Box<str> std::sync::Arc<str> std::borrow::Cow<'static, str>
        Vec<u8> &'static [u8]
        Vec<String> Option<String> Option<i64> Vec<Option<i64>>
        Value Cell<'static>
        Hidden<String> Secret
        Timestamp
    }

    #[test]
    fn what_was_counted_is_a_number() {
        let tally = Tally {
            rows: 1_200,
            took: Duration::from_micros(2_900),
        };
        let counts = vec![
            Count::of(&["a", "b"]),
            Count::rows(&tally),
            Count::milliseconds(tally.took),
            Count::milliseconds(Duration::MAX),
            Count::from(Revision::new(7)),
        ];
        let text = format!("[2,1200,2,{},7]", u64::MAX);
        assert_eq!(Content::from(counts).0, text);
        let words = Words::from([Count::rows(&tally).into(), " rows".into()]);
        assert_eq!(words.as_str(), "1200 rows");
        let flags = vec![Flag::Yes, Flag::No];
        assert_eq!(Content::from(flags).0, "[true,false]");
    }
}
