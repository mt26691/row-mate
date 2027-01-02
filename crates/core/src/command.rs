use std::sync::Arc;
use std::time::Duration;

use thiserror::Error;

use crate::{
    AgentMode, Caller, CancelReason, CheckOrder, ClientId, ColumnRef, CommandId, Environment,
    FoundColumns, GroupName, Hidden, InstanceAddress, Layout, MaskWish, PasswordAnswer,
    PasswordChange, PasswordQuestion, PasswordState, Reason, Revision, Run, RunEnd, RunError,
    RunId, RunLimits, RunTarget, Secret, Selection, Side, Source, SourceConfig, SourceId,
    StatementFacts, StorageState, StoreError, StoredAgents, StoredSources, StoredWorkspace, TabId,
    TabText, Tally, TextEdit, TextRange, Timestamp, TokenHash, VisibleRows,
};

/// Who sends a command. `core` alone decides who may send what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Actor {
    Human,
    Agent {
        client: ClientId,
        /// What the human calls it.
        label: Hidden<String>,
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
        /// As in [`Self::SetGroup`], the spelling of a group that is there stays.
        group: Option<GroupName>,
    },
    /// For a source that has none in the keychain, because it refused or because nobody gave one. Kept at once, without
    /// asking the server about it.
    SetPassword {
        source: SourceId,
        password: Secret,
    },
    /// Tries the keychain once more with the password that is held for this session.
    StorePassword {
        source: SourceId,
    },
    /// To [`Workspace::password_question`](crate::Workspace::password_question).
    AnswerPassword {
        source: SourceId,
        answer: PasswordAnswer,
    },
    /// What the form of a source says now. If it leads to [another login](crate::SourceConfig::is_same_login), the
    /// source has no password any more, unless a new one comes with it. Closes no connection, see
    /// [`SessionState`](crate::SessionState). The name and the environment count at once. The group stays:
    /// [`Self::SetGroup`] has that, so that a form which was open for a while does not bring back a group that was
    /// renamed meanwhile. What the disk refused is saved once more, also if nothing is different.
    ///
    /// Another host or port always counts as typed by hand, whatever `config` says about an instance of Google, see
    /// [`PostgresConfig::typed_over`](crate::PostgresConfig::typed_over).
    ///
    /// Copying a source needs no command of its own. It is [`Self::AddSource`] with what the human left in the form and
    /// with the group, but without the password, because that could go to another host.
    ChangeSource {
        source: SourceId,
        name: Hidden<String>,
        environment: Environment,
        config: SourceConfig,
        password: PasswordChange,
    },
    /// The human has ticked these addresses in a list that Google has just given. The sources get them in one step, or none
    /// of them does. The only command that brings an address of which Google says that the instance is still the same. So
    /// the password stays, and what agents may do, unless the address before was typed by hand.
    ///
    /// The keychain keeps its entry for the old address until T2012 takes it along, see
    /// [`PasswordLogin`](crate::PasswordLogin).
    FollowInstances(Vec<InstanceAddress>),
    /// Puts these sources into the group, or takes them out of theirs, in one step or not at all. Also for those that this
    /// version cannot read. If any other source is in the group, its spelling stays.
    ///
    /// With [`Workspace::in_group`](crate::Workspace::in_group) and no group, this is "Ungroup". Undoing that, or a
    /// [`Self::RenameGroup`] that put two groups together, is this again, with the sources that were in the group and
    /// with its old name.
    ///
    /// Folds and unfolds nothing. [`Layout::folded`] also keeps a name that no source has any more, so a group that is
    /// undone comes back as it was.
    SetGroup {
        sources: Vec<SourceId>,
        group: Option<GroupName>,
    },
    /// For all sources of the group in one step, or for none, and also for those that this version cannot read. If another
    /// group has the new name already, both become that one, with its spelling, and it stays folded or open as it was.
    /// Otherwise the group stays so under its new name.
    RenameGroup {
        from: GroupName,
        to: GroupName,
    },
    /// What the disk has refused of these, now that somebody hopes that it works. They are saved as they are now.
    SaveSourcesAgain {
        sources: Vec<SourceId>,
    },
    /// Also for a source that this version cannot read. Cancels what runs on it. Its tabs stay, with their text, and ask
    /// for another source. The source itself goes when its password and its record are gone, see [`Removal`]. Agents may do
    /// nothing with it from now on, also if it stays after all.
    ///
    /// [`Removal`]: crate::Removal
    RemoveSource {
        source: SourceId,
        /// Do not ask the keychain, and leave the password where it is. Only for a human who has seen it refuse:
        /// without this, a keychain that is broken for good would keep the source for ever.
        leave_password: bool,
    },

    /// Goes to the end of the focused side. What a human opens comes to the top of it, and what an agent opens does not.
    OpenTab {
        source: SourceId,
        title: Option<Hidden<String>>,
        text: TabText,
    },
    /// `None`, or a name of spaces alone, lets the tab be named after its text again.
    RenameTab {
        tab: TabId,
        title: Option<Hidden<String>>,
    },
    /// Within its side, or to the other one. Then it is on top there and has the focus, and a side without tabs ends the
    /// split.
    MoveTab {
        tab: TabId,
        side: Side,
        /// How many tabs of that side stand before it afterwards. More than there are means the end.
        index: usize,
    },
    /// Opens a second one right behind it, with the same source, name and text, and without its run.
    DuplicateTab {
        tab: TabId,
    },
    /// Cancels what runs in it and lets go of its rows and its session. Never asks, because it can be reopened.
    CloseTab {
        tab: TabId,
    },
    /// One of [`Workspace::closed_tabs`](crate::Workspace::closed_tabs), under its old id and where it stood. Runs
    /// nothing. Its source may be gone.
    ReopenTab {
        tab: TabId,
    },
    /// Runs nothing. Cancels what still runs on the source before, and lets go of the run, its rows or its error, and
    /// the session: they would stand under the name of the wrong source.
    SetTabSource {
        tab: TabId,
        source: SourceId,
    },
    /// For one that is not wanted any more, such as an outdated one. A run that is still on it ends first.
    EndSession {
        tab: TabId,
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
    /// All of it, because only the interface changes it: take [`Workspace::layout`](crate::Workspace::layout), change
    /// what was touched, and send it in the same moment. Also brings another tab to the top.
    SetLayout(Layout),

    /// Lets one more agent in. It may see what the modes of the sources allow. Whoever sends this has made the token, and
    /// shows it once: nobody can read it again.
    AddClient {
        name: Hidden<String>,
        token: TokenHash,
    },
    /// Another name, or a new token. With a new one the old one is worth nothing from this moment on.
    ChangeClient {
        client: ClientId,
        name: Hidden<String>,
        token: Option<TokenHash>,
    },
    /// Its next call is the one of a stranger. What it has done stays in the audit log.
    ClientRevoked {
        client: ClientId,
    },
    /// Agents hear that they are paused and nothing else, until the human resumes, also after a restart.
    PauseAgents {
        pause: bool,
    },
    /// When what agents may do [could not be read](crate::AgentsState::Stopped): nobody is connected, every source is off,
    /// and every mask by hand is forgotten. Without this, agents would be stopped for good.
    StartAgentsOver,
    /// For all agents. Only the modes in [`AgentMode::OFFERED`]. Going back to off takes everything from them at once.
    SetAgentMode {
        source: SourceId,
        mode: AgentMode,
        /// The human was told that this is a production source, and wants it all the same. Without it no production
        /// source gets a higher mode, and it makes no difference anywhere else.
        for_production: bool,
    },
    /// Whether agents see the tabs and results of the human on this source.
    SetSharing {
        source: SourceId,
        shares_work: bool,
    },
    /// Masks columns, or lets agents have their real values, in one step or not at all. Checks every result of the source
    /// again that agents could see, and until then they see none of them.
    SetMasks {
        source: SourceId,
        columns: Vec<(ColumnRef, MaskWish)>,
        /// The numbers of new tables whose columns the human has looked at, see [`KnownTables`](crate::KnownTables).
        seen: Vec<u32>,
    },
    /// Looks for the masked columns of the source again. The human can want that for a source that is off. The runtime
    /// sends it when it has read the schemas again, and then it does nothing for such a source.
    FindMasked {
        source: SourceId,
    },
    /// Tries again what has failed.
    CheckResult {
        run: RunId,
    },
    /// The human has selected something else, or nothing any more. Changes nothing that anybody sees, so there is no
    /// event.
    SelectionChanged {
        tab: TabId,
        selection: Selection,
    },
    /// The rows on the screen are others now. `None` if none are. For the end of a movement, not for each step of it.
    ViewportChanged {
        tab: TabId,
        visible: Option<VisibleRows>,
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
    /// A tab has a connection of its own now, or has none any more, whoever closed it.
    SessionChanged {
        tab: TabId,
        open: bool,
    },
    /// What is known about the schemas of a source is another thing now, or is being read, or could not be read. The
    /// catalog itself is large and stays with the runtime, so this only says that it is worth another look.
    CatalogChanged {
        source: SourceId,
    },
    /// What came of the check of a result. `None` if nothing did, for example because the connection is gone. An answer
    /// that says that a statement is not known is an answer.
    ResultChecked {
        run: RunId,
        /// [`CheckOrder::number`]
        order: u64,
        facts: Option<Box<StatementFacts>>,
    },
    /// Somebody called at the port for agents. Send it for the first call of an agent, and then once a second at most, with
    /// what was true when the call came.
    ClientSeen(Caller),
    /// What came of [`Effect::SaveAgents`], each time that it worked: all of this is on the disk.
    AgentsSaved(Arc<StoredAgents>),
    /// What came of it each time that it did not work, if the disk could be read afterwards: what is `there` now. It was
    /// saved in steps, so some of it can be.
    AgentsNotSaved {
        tried: Arc<StoredAgents>,
        there: Arc<StoredAgents>,
    },
    /// Saving stopped working, or works again.
    StorageChanged(StorageState),
    /// The same for what agents may do and for the record of what they do. If one of the two cannot be saved, agents are
    /// stopped.
    AgentStorageChanged(StorageState),
}

/// When [`Effect::ForgetPassword`] takes the password out of the keychain. Nobody uses it in the meantime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forget {
    /// The human wants it gone, whatever the disk does.
    Now,
    /// As soon as the disk has the source with its new server or role. Until then the next start would have the old one,
    /// and look for its password. That can be never.
    OnceSaved,
}

/// What the runtime learned about a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceChange {
    Password(PasswordState),
    /// [`Effect::ForgetPassword`] has arrived. Once for each, and at once, whatever the keychain then says. Everything
    /// that was told before is about a password that is not wanted any more, so none of it is believed until this comes.
    Forgotten,
    /// The keychain has kept a password that nobody uses any more. It is never read again, and it goes when another one is
    /// stored or the source is removed. Comes right before [`Self::Removed`] if the source goes without it.
    PasswordLeftBehind,
    /// What came of [`Effect::SaveSource`] or [`Effect::SaveSources`].
    Saved(bool),
    /// Somebody waits for a password, or nobody does any more. Comes again with another run if the one it named has
    /// ended and others still wait.
    Question(Option<PasswordQuestion>),
    /// What came of [`Effect::RemoveSource`]. After an error the source is still there. So is its password if it was the
    /// keychain that refused. If the disk did, the password is gone by then, and [`Self::Password`] has said so.
    Removed(Result<(), StoreError>),
    /// What came of [`Effect::FindMasked`].
    MaskedColumns {
        /// [`CheckOrder::number`]
        order: u64,
        found: Result<FoundColumns, RunError>,
    },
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
    ClientAdded(ClientId),
}

/// Tells the screen what to look at again. The state itself is in the workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    SourceAdded(SourceId),
    SourceChanged(SourceId),
    SourceRemoved(SourceId),
    /// It is new, a copy, or was reopened.
    TabOpened(TabId),
    /// Its name, its source, its place or its connection. A change of its text is [`Self::TabEdited`], also if the name follows it.
    TabChanged(TabId),
    TabClosed(TabId),
    TabEdited {
        tab: TabId,
        revision: Revision,
    },
    /// It was created, came further, ended or lost its rows.
    RunChanged {
        run: RunId,
        tab: TabId,
    },
    /// Panels, sides, the window, or which tab is on top.
    LayoutChanged,
    CatalogChanged(SourceId),
    StorageChanged,
    /// Who is connected, when somebody called last, or whether agents get answers. What they may do with a source is
    /// [`Self::SourceChanged`], and what they get of a result is [`Self::RunChanged`].
    AgentsChanged,
}

/// Work for the runtime. What comes of it returns as a command of [`Actor::System`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Answer with [`SourceChange::Saved`] either way, or the human believes that it will be there tomorrow.
    SaveSource(Arc<Source>),
    /// The same for several that have changed together, all or none, see [`SourceStore::save_sources`]. Keep it in order with
    /// [`Self::SaveSource`], because the last state of a source has to win. Answer for each of them, and also for those
    /// that this version cannot read.
    ///
    /// [`SourceStore::save_sources`]: crate::SourceStore::save_sources
    SaveSources(StoredSources),
    /// Hold it for this session, try the keychain, and answer with [`SourceChange::Password`] either way.
    SavePassword {
        source: SourceId,
        password: Secret,
        /// Whether the keychain has an older one, as far as is known. If so, and it refuses this one, say
        /// [`SourceChange::PasswordLeftBehind`] too.
        may_be_stored: bool,
    },
    /// Try the keychain again with the one that is held, and answer as before.
    StorePassword { source: SourceId },
    /// Go on with everything that waits for this source, or end it. Answer with [`SourceChange::Question`]: none if it
    /// is settled, or why it is asked again. Say what became of the password with [`SourceChange::Password`].
    ///
    /// With [`PasswordAnswer::AskKeychainAgain`], it also comes behind a [`Self::SavePassword`]: the password was typed
    /// elsewhere meanwhile.
    ///
    /// Nothing fails for want of a password before somebody was asked. Only the keychain and the connector come first.
    AnswerPassword {
        source: SourceId,
        answer: PasswordAnswer,
    },
    /// The source has none any more, or is another server or role now. Answer with [`SourceChange::Forgotten`], and take it
    /// out of the keychain. Nobody reads it there again, also if the keychain keeps it: never answer with `InKeychain`,
    /// or the old password goes to the new host.
    ForgetPassword {
        source: SourceId,
        /// As far as is known. If so, and the keychain refuses, say [`SourceChange::PasswordLeftBehind`].
        may_be_stored: bool,
        when: Forget,
    },
    /// Take the password out of the keychain, then the source off the disk, then forget everything that is held for
    /// it: its password, its catalog and the session for that. Answer with [`SourceChange::Removed`]. If the first step
    /// fails, leave the rest. With `leave_password` there is no first step: do not ask the keychain, and say
    /// [`SourceChange::PasswordLeftBehind`] before the answer. Also for a source that needs none, and then that says
    /// nothing to anybody.
    RemoveSource {
        source: SourceId,
        leave_password: bool,
    },
    /// Find the statement, connect if needed, run it. If [`Run::check`] is under way, fetch what the check needs along
    /// with it, in the same session, and answer with [`Command::ResultChecked`]. The human does not wait for that.
    StartRun { run: Arc<Run>, source: Arc<Source> },
    /// Read on, up to the limit of the run once more.
    ContinueRun { run: RunId },
    /// End a paused run where it is, because the tab runs something else. Nobody cancelled it.
    EndPause { run: RunId },
    /// The reason comes back in [`RunEnd::Cancelled`] or [`RunEnd::Abandoned`], unless the run ended by itself first.
    CancelRun { run: RunId, reason: CancelReason },
    /// Nobody can see this result any more.
    DropResult { run: RunId },
    /// The tab is closed or has another source, or the human does not want the connection. Let go of it, with its
    /// settings and temporary tables, as soon as the run has ended that may still be on it. Comes behind
    /// [`Self::CancelRun`]. If the tab runs again, it gets a new one. Answer with [`Command::SessionChanged`].
    EndSession { tab: TabId },
    /// Comes after every change to what is stored, so after every key. Wait half a second for more, then save the newest
    /// one alone: each holds everything. Say [`Command::StorageChanged`] when saving stops working and when it works
    /// again. An error loses nothing as long as the app lives, see
    /// [`WorkspaceStore::save_workspace`](crate::WorkspaceStore::save_workspace).
    SaveWorkspace(Arc<StoredWorkspace>),
    /// Save it now, without waiting for more: a token that was revoked must not be back after a crash. Each holds
    /// everything, so an old one is not worth saving any more. It names no source that was not
    /// [saved](SourceChange::Saved) before. Say [`Command::AgentsSaved`] when it is done, and
    /// [`Command::AgentStorageChanged`] when that stops working and when it works again.
    SaveAgents(Arc<StoredAgents>),
    /// Look at all columns of the source with these masks, and answer with [`SourceChange::MaskedColumns`] either way. An
    /// older order for the same source is not worth finishing.
    FindMasked {
        source: Arc<Source>,
        order: CheckOrder,
    },
    /// Check the statement of a run that is there already. The order is in [`Run::check`]. Answer with
    /// [`Command::ResultChecked`] either way, and an older order for the same run is not worth finishing.
    CheckResult { run: Arc<Run>, source: Arc<Source> },
}

/// Why a command changed nothing.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Rejection {
    #[error("this sender may not do that")]
    NotAllowed,
    #[error("no such source")]
    UnknownSource,
    /// Or a layout has one on top of a side where it does not stand, or nothing on top of a side with tabs.
    #[error("no such tab")]
    UnknownTab,
    #[error("no such run")]
    UnknownRun,
    /// No source is in it.
    #[error("no such group")]
    UnknownGroup,
    /// Two commands came with the same id, and the first one created something. Or two agents would have the same token.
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
    /// The run is over or no longer paused, the question for a password is answered or gone, no password is held that
    /// could be stored, the source is being removed, or there is nothing to start over.
    #[error("too late for that")]
    TooLate,
    #[error("no such agent")]
    UnknownClient,
    /// What agents may do could not be read, so nobody can change it, or what is stored would be lost.
    #[error("what agents may do is not known")]
    AgentsNotKnown,
    /// This version does not have that mode yet, or agents never get anything of this kind of source.
    #[error("this mode cannot be chosen yet")]
    NotOffered,
    /// A source stays what it is. For a server of another kind the human adds another one.
    #[error("the source is of another kind")]
    OtherKind,
    /// A source of this kind has none.
    #[error("the source needs no password")]
    NeedsNoPassword,
    /// Google has not named this address for the instance of the source, or nobody can tell whether it is the same one.
    #[error("that is not the instance of the source")]
    OtherInstance,
    /// It is a production source, and the human was not asked.
    #[error("the human has to be asked first")]
    AsksFirst,
    /// For an agent. It hears nothing else about what it wanted.
    #[error("the agent may not do that: {0:?}")]
    Refused(Reason),
}
