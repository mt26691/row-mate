//! Where the focus goes when that goes which had it.
//!
//! The next key can be a second Enter for what was there. So the focus goes to something on which Enter and Space do
//! nothing: a frame, or a list in which nobody has chosen a row.

use gpui_kit::{App, FocusHandle, Window};
use std::rc::Rc;

/// Whom the keys are for that come to a list. It has one place for the keyboard, and the arrow keys go from row to row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Keys {
    /// The list does not have the focus.
    #[default]
    Away,
    /// For the chosen row.
    Row,
    /// For none. The list has the focus because something else has gone, or the chosen row has gone and another one stands
    /// in its place. The first arrow key chooses that.
    Nobody,
}

impl Keys {
    /// Somebody has come to the list, unless it was given the focus for what has gone.
    pub fn come(&mut self) {
        if *self == Self::Away {
            *self = Self::Row;
        }
    }

    /// The chosen row is not there any more.
    pub fn lose_row(&mut self) {
        if *self == Self::Row {
            *self = Self::Nobody;
        }
    }
}

/// Where the focus goes when a question has its answer.
#[derive(Clone)]
pub(crate) struct Back {
    /// What had it before. It has it again only after the safe answer: nothing has changed then, and one more Enter asks
    /// once more.
    pub to: FocusHandle,
    /// Gives it to what lies around that and does nothing on Enter. `None` if the question covers that.
    pub rest: Option<Rest>,
}

type Rest = Rc<dyn Fn(&mut Window, &mut App)>;

impl Back {
    pub fn only(to: FocusHandle) -> Self {
        Self { to, rest: None }
    }

    pub fn or(to: FocusHandle, rest: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self {
            to,
            rest: Some(Rc::new(rest)),
        }
    }
}
