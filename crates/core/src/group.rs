use serde::{Deserialize, Serialize};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

use crate::{Hidden, is_hidden};

/// What the human calls a group of sources, such as `prod` or `test`. A group is nothing more than this name on its
/// sources, so there is none without a source.
///
/// It says nothing about safety, whatever it is called. That is the [`Environment`](crate::Environment) of each source.
///
/// Ask [`Self::is_same`] whether two names mean one group. `==` also compares how they are written, because another
/// spelling is a change that has to be shown and stored.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GroupName(Hidden<String>);

impl GroupName {
    /// In characters. Longer than any name that fits into the sidebar.
    pub const MOST: usize = 40;

    /// Without the spaces around it, and with its accents composed, because both ways to type an `ế` look the same.
    pub fn new(typed: &str) -> Result<Self, BadGroupName> {
        let name: String = typed.trim().nfc().collect();
        if name.is_empty() {
            return Err(BadGroupName::Empty);
        }
        if let Some(character) = name.chars().find(|one| is_hidden(*one)) {
            return Err(BadGroupName::HiddenCharacter(character));
        }
        if name.chars().count() > Self::MOST {
            return Err(BadGroupName::TooLong);
        }
        Ok(Self(name.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether both mean one group. Upper and lower case make no difference.
    pub fn is_same(&self, other: &Self) -> bool {
        self.key() == other.key()
    }

    /// Equal for all names of one group. To look up. Not to show, and not to sort by: "test 10" would stand before
    /// "test 2".
    pub fn key(&self) -> String {
        // Letter by letter, because `str::to_lowercase` writes a sigma at the end of a word in another way.
        self.0.chars().flat_map(char::to_lowercase).collect()
    }
}

impl TryFrom<String> for GroupName {
    type Error = BadGroupName;

    fn try_from(name: String) -> Result<Self, BadGroupName> {
        Self::new(&name)
    }
}

impl From<GroupName> for String {
    fn from(name: GroupName) -> Self {
        name.0.into_inner()
    }
}

/// Why something cannot be the name of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum BadGroupName {
    #[error("the name is empty")]
    Empty,
    #[error("the name has more than {} characters", GroupName::MOST)]
    TooLong,
    /// Such as a line break, or one that has no width. Two names could look the same with it.
    #[error("the name has a character that nobody sees")]
    HiddenCharacter(char),
}
