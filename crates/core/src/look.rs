//! What the human has in front of them in a tab. Only for agents: the interface knows it by itself.

use crate::{Revision, RunId, TextRange};

/// A piece of a result. The numbers count from 0 in the result as it was loaded, and stand in the order of the screen,
/// which can be another one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cells {
    rows: Vec<u64>,
    columns: Vec<usize>,
    /// How many rows the human means. More than `rows` has if there are many.
    pub all_rows: u64,
}

impl Cells {
    /// More than fit on a large screen, and more than an agent is ever sent in one answer. A human can select a million
    /// rows with one key.
    pub const MOST: usize = 200;

    /// Keeps the first [`Self::MOST`] of both.
    pub fn new(
        rows: impl IntoIterator<Item = u64>,
        columns: impl IntoIterator<Item = usize>,
        all_rows: u64,
    ) -> Self {
        Self {
            rows: rows.into_iter().take(Self::MOST).collect(),
            columns: columns.into_iter().take(Self::MOST).collect(),
            all_rows,
        }
    }

    pub fn rows(&self) -> &[u64] {
        &self.rows
    }

    pub fn columns(&self) -> &[usize] {
        &self.columns
    }
}

/// The rows of a run that are on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleRows {
    pub run: RunId,
    pub cells: Cells,
}

/// What the human has selected. Each part of a tab has a selection of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// In the text at this revision. `None` if only the cursor is there.
    Text {
        revision: Revision,
        range: Option<TextRange>,
    },
    /// In the rows of this run.
    Cells { run: RunId, cells: Option<Cells> },
}

/// Everything about one tab. Never about another text or another run than the tab has now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub text: Option<(Revision, TextRange)>,
    pub visible: Option<VisibleRows>,
    pub cells: Option<(RunId, Cells)>,
}

impl Look {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether all of it is about this text and this run.
    pub(crate) fn fits(&self, revision: Revision, run: Option<RunId>) -> bool {
        let text = self.text.is_none_or(|(of, _)| of == revision);
        let visible = self
            .visible
            .as_ref()
            .is_none_or(|rows| run == Some(rows.run));
        let cells = self.cells.as_ref().is_none_or(|(of, _)| run == Some(*of));
        text && visible && cells
    }

    pub(crate) fn let_go(&mut self, revision: Revision, run: Option<RunId>) {
        self.text.take_if(|(of, _)| *of != revision);
        self.visible.take_if(|rows| run != Some(rows.run));
        self.cells.take_if(|(of, _)| run != Some(*of));
    }
}
