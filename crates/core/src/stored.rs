//! What outlives the program, and the trait that keeps it. Sources and passwords have theirs in `source.rs`.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use crate::{ClosedTab, Layout, Source, StoreError, StoredSources, Tab, Timestamp, WorkspaceId};

/// Everything that a [`Workspace`](crate::Workspace) starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    pub sources: StoredSources,
    pub workspace: StoredWorkspace,
    /// Says that all of this is empty because the file was damaged, and not because nobody worked here before.
    pub set_aside: Option<SetAside>,
}

impl Stored {
    /// The highest number that anything in here was given. Ids never repeat in one data folder, so the next one is
    /// higher.
    pub fn highest_number(&self) -> Option<u64> {
        let Self {
            sources:
                StoredSources {
                    readable,
                    unreadable,
                },
            workspace:
                StoredWorkspace {
                    id: _,
                    tabs,
                    closed,
                    layout: _,
                },
            set_aside: _,
        } = self;
        let sources = readable.iter().map(|source| source.id);
        let sources = sources.chain(unreadable.iter().map(|source| source.id));
        let tabs = tabs.iter().chain(closed.iter().map(|closed| &closed.tab));
        // A tab can be the last one that names a source or a run.
        let named = tabs.flat_map(|tab| {
            let run = tab.run.map_or(0, |run| run.number());
            [tab.id.number(), tab.source.number(), run]
        });
        sources.map(|id| id.number()).chain(named).max()
    }
}

impl From<StoredSources> for Stored {
    fn from(sources: StoredSources) -> Self {
        Self {
            sources,
            ..Self::default()
        }
    }
}

impl From<Vec<Source>> for Stored {
    fn from(sources: Vec<Source>) -> Self {
        StoredSources::from(sources).into()
    }
}

/// The tabs of one workspace and how they were laid out.
///
/// A tab is stored with everything in [`Tab`], and the run it names tells the next start that something had run. What
/// that run found is not stored. Parameter values (S6) and notes (S10) become part of `Tab`, and then they are in here
/// too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredWorkspace {
    pub id: WorkspaceId,
    /// In the order of the tab bar.
    pub tabs: Vec<Arc<Tab>>,
    /// The one that was closed last comes first. At most [`ClosedTab::MOST`].
    pub closed: Vec<ClosedTab>,
    pub layout: Layout,
}

impl StoredWorkspace {
    /// One that nobody has worked in yet.
    pub fn empty(id: WorkspaceId) -> Self {
        Self {
            id,
            tabs: Vec::new(),
            closed: Vec::new(),
            layout: Layout::default(),
        }
    }
}

impl Default for StoredWorkspace {
    fn default() -> Self {
        Self::empty(WorkspaceId::FIRST)
    }
}

/// Where tabs and layout are kept. `store` implements it and `runtime` calls it, as with
/// [`SourceStore`](crate::SourceStore). Every call may block.
pub trait WorkspaceStore: Send + Sync {
    /// `None` if nothing was ever saved under this id.
    fn workspace(&self, id: WorkspaceId) -> Result<Option<StoredWorkspace>, StoreError>;

    /// Brings what is stored from `before` to `now`, all or nothing.
    ///
    /// `before` is what was read or saved last, and `None` if that is not known. Whatever both share is not written
    /// again, and a tab that did not change is the same `Arc` in both. After an error `before` is still what is stored,
    /// so the next try catches up with everything that was missed.
    fn save_workspace(
        &self,
        now: &StoredWorkspace,
        before: Option<&StoredWorkspace>,
    ) -> Result<(), StoreError>;
}

/// Whether what the human does now will be there tomorrow. About tabs, layout and history; whether a source was saved
/// says [`Workspace::is_saved`](crate::Workspace::is_saved).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StorageState {
    #[default]
    Works,
    /// Work goes on, and is lost when Tandem closes. Never because of the keychain.
    NotSaved(StoreError),
}

/// The file of an earlier session that could not be used. Nothing was deleted. `Debug` leaves out the path, which has
/// the name of the user in it.
#[derive(Clone, PartialEq, Eq)]
pub struct SetAside {
    /// Where it is now.
    pub path: PathBuf,
    /// As far as the disk knows.
    pub last_written: Option<Timestamp>,
}

impl fmt::Debug for SetAside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SetAside")
            .field("last_written", &self.last_written)
            .finish_non_exhaustive()
    }
}
