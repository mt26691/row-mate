use std::fmt;
use std::ops::Deref;

use serde::{Deserialize, Serialize};

/// A value that never shows itself in `Debug`, because a statement, a row value or a server's message could be in it.
///
/// It has no `Display`, so showing one on screen takes a deliberate step: `&*value`.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Hidden<T>(T);

impl<T> Hidden<T> {
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> Deref for Hidden<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> From<T> for Hidden<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl From<&str> for Hidden<String> {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl<T> fmt::Debug for Hidden<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[hidden]")
    }
}

/// A password or a token. It prints as `[secret]` and can be neither shown nor serialized by accident:
///
/// ```compile_fail,E0277
/// let password = tandem_core::Secret::new("x");
/// println!("{password}");
/// ```
///
/// ```compile_fail,E0277
/// fn store<T: serde::Serialize>(_: T) {}
/// store(tandem_core::Secret::new("x"));
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The value itself, for the keychain and the server only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[secret]")
    }
}
