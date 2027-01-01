//! Adding a source: the form, and what other programs on this computer already know.

mod address;
mod field;
mod form;
mod found;
mod set_aside;
mod start;

pub use form::{FormEvent, READING_ENDS_AFTER, SourceForm, TEST_ENDS_AFTER};
pub use found::Found;
pub(crate) use start::start_screen;
pub use start::{Start, StartEvent};
