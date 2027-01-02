//! Which columns of a source agents do not get, for the human who decides it (AGT-12).
//!
//! | File | |
//! | --- | --- |
//! | `known` | what the workspace knows about the columns, and the rows that come of it |
//! | `words` | a column in a sentence, and why it is masked |
//! | `page` | the page of one source, on which columns are masked and unmasked |
//! | `draw` | how it looks |
//! | `unmask` | the question before agents get the values of a column |
//!
//! Nothing here decides what leaves. That is `policy`, which looks into every value too, so no word here may promise that
//! unmasking shows one.

mod draw;
mod known;
mod page;
#[cfg(test)]
mod tests;
mod unmask;
mod words;

pub(crate) use known::Known;
pub(crate) use page::{Page, PageEvent};
pub(crate) use unmask::{Unmask, UnmaskEvent};
pub(crate) use words::column;
