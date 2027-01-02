//! Adding, changing and removing a source: the form, the questions about a source, and what other programs on this
//! computer already know.

mod address;
mod ask;
mod field;
mod form;
mod found;
mod leave;
mod remove;
mod rows;
mod set_aside;
mod start;
mod unreadable;

pub(crate) use ask::Ask;
pub use form::{FormEvent, READING_ENDS_AFTER, SourceForm, TEST_ENDS_AFTER};
pub use found::Found;
pub(crate) use leave::{Leave, LeaveEvent, Unsaved};
pub(crate) use remove::{Failed, Remove, RemoveEvent};
pub(crate) use rows::Choices;
pub(crate) use start::start_screen;
pub use start::{Start, StartEvent};
pub(crate) use unreadable::{Unreadable, UnreadableEvent};

use tandem_core::SourceId;

/// Goes to the form that changes this source. For a button that stands where something about the source went wrong.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = sources, no_json)]
pub(crate) struct Edit(pub SourceId);
