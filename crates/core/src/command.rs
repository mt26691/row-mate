use std::sync::Arc;
use std::time::Duration;

use thiserror::Error;

use crate::{
    CancelReason, ClientId, CommandId, Environment, Hidden, PasswordState, Revision, Run, RunEnd,
    RunId, RunLimits, RunTarget, Secret, Source, SourceConfig, SourceId, TabId, TabText, Tally,
    TextEdit, TextRange, Timestamp,
};

/// Who sends a command. `core` alone decides who may send what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Actor {
    Human,
    Agent {
        client: ClientId,
        label: String,
    },
    /// Finished work and timers, because `apply` is the only way in for them too.
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    pub id: CommandId,
    pub actor: Actor,
    pub at: Timestamp,
    pub command: Command,
}

impl Envelope {
    pub fn new(id: CommandId, actor: Actor, at: Timestamp, command: Command) -> Self {
        Self {
            id,
            actor,
            at,
            command,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    AddSource {
        name: Hidden<String>,
        environment: Environment,
        config: SourceConfig,
        password: Option<Secret>,
    },
    /// For a source that has none in the keychain, because it refused or because nobody gave one.
    SetPassword {
        source: SourceId,
        password: Secret,
    },
    OpenTab {
        source: SourceId,
        title: Option<Hidden<String>>,
        text: TabText,
    },
    EditTab {
        tab: TabId,
        base_revision: Revision,
        edits: Vec<TextEdit>,
    },
    /// `revision` is the one the sender saw. An older one than the tab's does not run.
    RunTab {
        tab: TabId,
        revision: Revision,
        target: RunTarget,
        limits: RunLimits,
        reason: Option<Hidden<String>>,
    },
    CancelRun {
        run: RunId,
    },
    /// Goes on with a paused run.
    LoadMore {
        run: RunId,
    },

    // From here on System only.
    SourceChanged {
        source: SourceId,
        change: SourceChange,
    },
    RunProgress {
        run: RunId,
        progress: Progress,
    },
    RunFinished {
        run: RunId,
        end: RunEnd,
        tally: Tally,
    },
    ResultEvicted {
        run: RunId,
    },
}

/// What the runtime learned about a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceChange {
    Password(PasswordState),
    /// What came of [`Effect::SaveSource`].
    Saved(bool),
}

/// What the runtime tells about a run until it ends, in this order. `Rows` and `Paused` can repeat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Where in the text of the run its statement stands.
    Found(TextRange),
    /// The statement is on its way to the server.
    Started,
    Rows(Tally),
    /// At the limit, and for this long "Load more" can go on.
    Paused {
        tally: Tally,
        left: Duration,
    },
}

/// What came of a command that was not rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub reply: Reply,
    pub events: Vec<Event>,
    /// To be carried out in this order.
    pub effects: Vec<Effect>,
}

/// What the sender wants to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Done,
    SourceAdded(SourceId),
    TabOpened { tab: TabId, revision: Revision },
    Edited { revision: Revision },
    RunStarted(RunId),
}

/// Tells the screen what to look at again. The state itself is in the workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    SourceAdded(SourceId),
    SourceChanged(SourceId),
    TabOpened(TabId),
    TabEdited {
        tab: TabId,
        revision: Revision,
    },
    /// It was created, came further, ended or lost its rows.
    RunChanged {
        run: RunId,
        tab: TabId,
    },
}

/// Work for the runtime. What comes of it returns as a command of [`Actor::System`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Answer with [`SourceChange::Saved`] either way, or the human believes that it will be there tomorrow.
    SaveSource(Arc<Source>),
    /// Hold it for this session, try the keychain, and answer with [`SourceChange::Password`] either way.
    SavePassword { source: SourceId, password: Secret },
    /// Find the statement, connect if needed, run it.
    StartRun { run: Arc<Run>, source: Arc<Source> },
    /// Read on, up to the limit of the run once more.
    ContinueRun { run: RunId },
    /// End a paused run where it is, because the tab runs something else. Nobody cancelled it.
    EndPause { run: RunId },
    /// The reason comes back in [`RunEnd::Cancelled`] or [`RunEnd::Abandoned`], unless the run ended by itself first.
    CancelRun { run: RunId, reason: CancelReason },
    /// Nobody can see this result any more.
    DropResult { run: RunId },
}

/// Why a command changed nothing.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Rejection {
    #[error("this sender may not do that")]
    NotAllowed,
    #[error("no such source")]
    UnknownSource,
    #[error("no such tab")]
    UnknownTab,
    #[error("no such run")]
    UnknownRun,
    /// Two commands came with the same id, and the first one created something.
    #[error("the id was used before")]
    IdTaken,
    /// Comes with what is there now, so that the sender need not ask again and get a third version.
    #[error("the tab is at a newer revision")]
    OldRevision { current: Revision, text: TabText },
    /// A position behind the end, in the middle of a character, or in what another edit of the same command replaces.
    #[error("the position is not in the text")]
    OutsideText,
    #[error("the tab is running something else")]
    AlreadyRunning(RunId),
    /// The run is over, or no longer paused.
    #[error("too late for that")]
    TooLate,
}
