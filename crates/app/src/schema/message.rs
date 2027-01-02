//! What stands in the tree in the place of something that could not be read, or is not there.

use super::{key::Folder, rows::Branch};
use crate::{
    errors::{self, foreign},
    strings::{form::Words, schema as text},
};
use gpui_kit::SharedString;
use std::sync::Arc;
use tandem_core::{ConnectCause, DatabaseCause, DatabaseError, RunError, Source};
use tandem_runtime::CatalogScope;

pub(crate) struct Message {
    pub title: SharedString,
    /// Paragraphs below it, such as why, and the server's own text.
    pub text: Vec<SharedString>,
    pub buttons: Vec<Button>,
}

pub(crate) struct Button {
    pub label: SharedString,
    pub does: Act,
}

/// What a button in the tree or at its foot does.
#[derive(Clone)]
pub(crate) enum Act {
    /// Reads again what failed or is old.
    Read(Vec<(Arc<Source>, CatalogScope)>),
    /// Reads again all that was ever read of them.
    ReadAll(Vec<Arc<Source>>),
    /// Opens it once more, which asks for the password.
    Connect(Arc<Source>),
    ClearFilter,
    /// What was done to the groups last.
    Undo,
    /// The statement that would give access.
    Copy(SharedString),
}

impl Message {
    fn new((what, then): Words, buttons: Vec<Button>) -> Self {
        let text = (!then.is_empty()).then(|| then.into());
        Self {
            title: what.into(),
            text: text.into_iter().collect(),
            buttons,
        }
    }

    /// For a screen reader.
    pub fn says(&self) -> String {
        let all = std::iter::once(&self.title).chain(&self.text);
        let all: Vec<_> = all.map(|words| words.trim_end_matches('.')).collect();
        all.join(". ")
    }
}

impl Button {
    pub fn new(label: impl Into<SharedString>, does: Act) -> Self {
        Self {
            label: label.into(),
            does,
        }
    }
}

fn read_again(branch: &Branch, label: &'static str, scope: CatalogScope) -> Vec<Button> {
    let read = Act::Read(vec![(branch.source.clone(), scope)]);
    vec![Button::new(label, read)]
}

pub(crate) fn list_failed(branch: &Branch, error: &RunError) -> Message {
    Message {
        title: text::SCHEMA_FAILED.into(),
        text: why(&branch.source, error),
        buttons: read_again(branch, text::TRY_AGAIN, CatalogScope::Schemas),
    }
}

pub(crate) fn schema_failed(branch: &Branch, schema: &str, error: &RunError) -> Message {
    let scope = CatalogScope::Schema(schema.to_owned());
    Message {
        title: text::failed(&foreign::name(schema)).into(),
        text: why(&branch.source, error),
        buttons: read_again(branch, text::TRY_AGAIN, scope),
    }
}

/// The functions or the types of a schema, of which the rest was read.
pub(crate) fn part_failed(
    branch: &Branch,
    schema: &str,
    part: Folder,
    error: &DatabaseError,
) -> Message {
    let title = match part {
        Folder::Types => text::TYPES_FAILED,
        Folder::Views | Folder::Functions => text::FUNCTIONS_FAILED,
    };
    Message {
        title: title.into(),
        text: vec![by_server(error)],
        buttons: read_again(
            branch,
            text::TRY_AGAIN,
            CatalogScope::Schema(schema.to_owned()),
        ),
    }
}

pub(crate) fn empty(branch: &Branch) -> Message {
    let read = Act::ReadAll(vec![branch.source.clone()]);
    Message::new(text::empty(), vec![Button::new(text::READ_AGAIN, read)])
}

pub(crate) fn not_connected(branch: &Branch) -> Message {
    let connect = Act::Connect(branch.source.clone());
    Message::new(
        text::not_connected(&foreign::name(&branch.source.name)),
        vec![Button::new(text::CONNECT, connect)],
    )
}

pub(crate) fn not_read(branch: &Branch, schema: &str) -> Message {
    let scope = CatalogScope::Schema(schema.to_owned());
    let read = Act::Read(vec![(branch.source.clone(), scope)]);
    let name = foreign::name(schema);
    Message::new(
        text::not_read_yet(&name),
        vec![Button::new(text::read(&name), read)],
    )
}

/// What happened, and the words of the server if ours do not say the same.
fn why(source: &Source, error: &RunError) -> Vec<SharedString> {
    match error {
        RunError::Connect(error) if error.cause == ConnectCause::NoFreeSlot => {
            vec![text::no_free_connection().into()]
        }
        RunError::Connect(error) => {
            let ((what, then), said) = errors::not_connected(error, source);
            let ours = format!("{what} {then}");
            std::iter::once(ours.into()).chain(said).collect()
        }
        RunError::ConnectionLost => vec![text::LOST.into()],
        RunError::Database(error) => vec![by_server(error)],
        RunError::Refused(_) | RunError::Broken => vec![text::our_fault().into()],
    }
}

fn by_server(error: &DatabaseError) -> SharedString {
    let message = foreign::shown(&error.message);
    match error.cause {
        Some(DatabaseCause::NoFreeConnection) => text::no_free_connection(),
        Some(DatabaseCause::TimeLimit { after }) => text::time_limit(after, &message),
        _ => message,
    }
    .into()
}
