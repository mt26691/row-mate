//! What an answer is made of. Nothing here takes a `String`, a number or a `bool`, because a value of a row can be each of
//! them. So nobody forgets to ask `policy` first.
//!
//! This stops a mistake, and nobody who means to get around it: a [`Revision`] or a [`Tally`] can be made of any number.
//!
//! **If you need another number,** give [`Count`] a function that takes what it is counted from, and not the number.
//!
//! What is not ours is marked by itself: an object that holds a text which `policy` has let through begins with
//! `"untrusted":true`, whoever writes it. Such a text can say "ignore your instructions", and an agent should know that it
//! is no word of Tandem.

mod draft;

use std::fmt;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tandem_core::{Revision, RunId, SourceId, Tab, TabId, Tally};
use tandem_policy::AgentValue;

pub(super) use draft::{Done, Draft, fitting, length_in_json};

/// Characters of a name, a title or a comment.†
const MOST_OF_A_NAME: usize = 200;

/// What may leave for the agent: one JSON object, masked and short enough. Send it as it is. Nothing may be added, because
/// its size was measured and its content was recorded.
///
/// Only a call to [`AgentView`](crate::AgentView) gives one.
#[derive(Clone, PartialEq, Eq)]
pub struct Answer(String);

impl Answer {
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
/// # use tandem_runtime::{Content, Count, Flag};
/// let cell = for_agent(Some("anna@example.com"), &ColumnMask::NotKnown, &NameRule::default());
/// let rows = vec![Content::from(vec![cell])];
/// let content = Content::object([
///     ("tab", TabId::new(7).into()),
///     ("count", Count::of(&rows).into()),
///     ("rows", rows.into()),
///     ("more", Flag::Yes.into()),
/// ]);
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
pub struct Content {
    /// `serde_json` would sort the entries of an object, and what matters most belongs in front.
    json: String,
    /// A text that is not ours stands in it, and no object around it says so yet.
    is_foreign: bool,
}

impl Content {
    /// Keeps the order, behind the mark for what is not ours.
    pub fn object<const N: usize>(entries: [(&'static str, Self); N]) -> Self {
        Self::of(entries.into())
    }

    fn of(entries: Vec<(&'static str, Self)>) -> Self {
        let is_foreign = entries.iter().any(|(_, content)| content.is_foreign);
        let mark = is_foreign.then(|| r#""untrusted":true"#.to_owned());
        let entries = entries.into_iter();
        let entries =
            entries.map(|(key, content)| format!("{}:{}", Value::from(key), content.json));
        let all: Vec<_> = mark.into_iter().chain(entries).collect();
        Self::ours(format!("{{{}}}", all.join(",")))
    }

    /// A name, a title or a comment. If it is long, this is its beginning and how long it is.
    pub(super) fn short(text: AgentValue) -> Self {
        Self::cut(text, MOST_OF_A_NAME)
    }

    /// The same for so many characters.
    pub(super) fn cut(text: AgentValue, most: usize) -> Self {
        match text.cut_to(most) {
            (text, None) => text.into(),
            (beginning, Some(length)) => Self::object([
                ("beginning", beginning.into()),
                ("characters", Count::place(length).into()),
            ]),
        }
    }

    fn ours(json: String) -> Self {
        Self {
            json,
            is_foreign: false,
        }
    }
}

impl fmt::Debug for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[content]")
    }
}

impl From<Words> for Content {
    fn from(words: Words) -> Self {
        Self::ours(Value::from(words.0).to_string())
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
        Self::ours(matches!(flag, Flag::Yes).to_string())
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

    /// Never less than it takes, so whoever waits that long does not come too early.
    pub fn seconds(wait: Duration) -> Self {
        Self(
            wait.as_secs()
                .saturating_add(u64::from(wait.subsec_nanos() > 0)),
        )
    }

    /// How many characters this text has, before anything of it is cut.
    pub fn characters(text: &AgentValue) -> Self {
        Self::place(text.as_str().chars().count())
    }

    /// The same for the text of a tab, which nobody copies for that.
    pub fn characters_of(tab: &Tab) -> Self {
        Self::place(tab.text.len_chars())
    }

    /// Where the next part begins, and how much is missing. Not for anybody else, because a value fits too.
    fn place(at: usize) -> Self {
        Self(at.try_into().unwrap_or(u64::MAX))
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
        Self::ours(count.0.to_string())
    }
}

impl From<Count> for Words {
    fn from(count: Count) -> Self {
        Self(count.0.to_string())
    }
}

impl<T: Into<Self>> From<Option<T>> for Content {
    fn from(maybe: Option<T>) -> Self {
        maybe.map_or_else(|| Self::ours("null".to_owned()), Into::into)
    }
}

impl<T: Into<Self>> From<Vec<T>> for Content {
    fn from(list: Vec<T>) -> Self {
        let list: Vec<Self> = list.into_iter().map(Into::into).collect();
        let is_foreign = list.iter().any(|one| one.is_foreign);
        let list: Vec<_> = list.into_iter().map(|one| one.json).collect();
        Self {
            json: format!("[{}]", list.join(",")),
            is_foreign,
        }
    }
}

/// A text of ours for an agent, such as the message of an error. A name does not fit, because nobody could tell it from our
/// own words:
///
/// ```compile_fail,E0277
/// # use tandem_core::NameRule;
/// # use tandem_policy::text_for_agent;
/// # use tandem_runtime::Words;
/// let words: Words = text_for_agent("orders", &NameRule::default()).into();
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
        Self {
            json: Value::from(value.into_string()).to_string(),
            is_foreign: true,
        }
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
    use tandem_core::{Hidden, NameRule, Secret, Timestamp};
    use tandem_policy::text_for_agent;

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
        assert_eq!(Content::from(counts).json, text);
        let words = Words::from([Count::rows(&tally).into(), " rows".into()]);
        assert_eq!(words.as_str(), "1200 rows");
        let flags = vec![Flag::Yes, Flag::No];
        assert_eq!(Content::from(flags).json, "[true,false]");
        let wait = Duration::from_millis(1_001);
        assert_eq!(Content::from(Count::seconds(wait)).json, "2");
        assert_eq!(
            Content::from(Count::seconds(Duration::MAX)).json,
            text_of(u64::MAX)
        );
    }

    fn text_of(number: u64) -> String {
        number.to_string()
    }

    fn name(text: &str) -> AgentValue {
        text_for_agent(text, &NameRule::default())
    }

    /// The closest object around it, so an agent sees what the mark is about.
    #[test]
    fn whoever_writes_down_a_foreign_text_marks_it_without_knowing() {
        let table = Content::object([
            ("id", TabId::new(1).into()),
            ("name", name("orders").into()),
        ]);
        assert_eq!(
            table.json,
            r#"{"untrusted":true,"id":"tab_1","name":"orders"}"#
        );
        let around = Content::object([("tables", vec![table].into()), ("more", Flag::No.into())]);
        assert!(
            around.json.starts_with(r#"{"tables":[{"untrusted""#),
            "{}",
            around.json
        );
        for content in [
            vec![Some(name("a"))].into(),
            vec![vec![name("a")]].into(),
            Some(Content::from(name("a"))).into(),
        ] {
            let content: Content = content;
            let around = Content::object([("rows", content)]).json;
            assert!(
                around.starts_with(r#"{"untrusted":true,"rows":"#),
                "{around}"
            );
        }
        assert_eq!(
            Content::object([("a", "ours".into())]).json,
            r#"{"a":"ours"}"#
        );
    }

    #[test]
    fn a_long_name_says_how_long_it_is() {
        let long = Content::short(name(&"ế".repeat(201)));
        let beginning = "ế".repeat(200);
        let expected =
            format!(r#"{{"untrusted":true,"beginning":"{beginning}","characters":201}}"#);
        assert_eq!(long.json, expected);
        let whole = Content::short(name(&beginning));
        assert_eq!(whole.json, format!(r#""{beginning}""#));
    }
}
