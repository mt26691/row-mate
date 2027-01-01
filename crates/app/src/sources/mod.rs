//! Adding and changing a source: the form, and what other programs on this computer already know.

mod address;
mod ask;
mod field;
mod form;
mod found;
mod rows;
mod set_aside;
mod start;

pub(crate) use ask::Ask;
pub use form::{FormEvent, READING_ENDS_AFTER, SourceForm, TEST_ENDS_AFTER};
pub use found::Found;
pub(crate) use start::start_screen;
pub use start::{Start, StartEvent};

use tandem_core::SourceId;

/// Goes to the form that changes this source. For a button that stands where something about the source went wrong.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = sources, no_json)]
pub(crate) struct Edit(pub SourceId);
