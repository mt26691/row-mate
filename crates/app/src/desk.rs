//! The desk everyone works at: the workspace, the runtime that carries out its effects, and the ids of both.
//!
//! **A screen** holds an `Entity<Desk>` and does two things with it. It sends what the human wants and has the answer
//! at once:
//!
//! ```no_run
//! # use gpui_kit::{App, Entity};
//! # use tandem_app::desk::Desk;
//! # use tandem_core::{Command, Rejection, RunId};
//! # fn cancel(desk: &Entity<Desk>, run: RunId, cx: &mut App) -> Result<(), Rejection> {
//! desk.update(cx, |desk, cx| desk.send(Command::CancelRun { run }, cx))?;
//! # Ok(())
//! # }
//! ```
//!
//! And it subscribes with `cx.subscribe(&desk, …)` and calls `cx.notify()` only for an [`Event`] about what it shows.
//! An event says where to look. The state itself is in [`Desk::workspace`].
//!
//! Nothing here waits, so nothing stands between a key press and the paint.

mod on_disk;

use gpui_kit::{App, AppContext, AsyncApp, Context, Entity, EventEmitter, Task, WeakEntity};
use on_disk::SourcesOnDisk;
use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};
use tandem_core::{
    Actor, Applied, Command, Effect, Envelope, Event, Layout, PasswordState, PolicyGate, Rejection,
    Removal, Reply, Side, SourceChange, SourceId, Stored, StoredWorkspace, Tab, TabId, Workspace,
};
use tandem_runtime::{Answers, Ids, Runtime};

/// How many answers of the runtime are applied before a key press gets its turn.
pub const AT_ONCE: usize = 64;
/// How long the interface then has for itself. Short enough that several turns fit in one frame.
pub const PAUSE: Duration = Duration::from_millis(4);

/// What the desk is made of. `desktop` puts it together, and a test does with stand-ins.
pub struct Wiring {
    /// Everything the store knows.
    pub stored: Stored,
    pub runtime: Runtime,
    pub answers: Answers,
    /// The same that the runtime uses.
    pub ids: Ids,
    /// What `policy` says about agents, which this crate does not know.
    pub gate: Box<dyn PolicyGate>,
    /// Under which account the keychain has the password of a source. For the screen alone, and never for a log.
    pub account: Account,
    /// `None` while agents have no way to call. Then nothing in the window offers to connect one.
    pub for_agents: Option<ForAgents>,
}

/// How a client on this computer reaches us.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForAgents {
    /// On `127.0.0.1`.
    pub port: u16,
    /// What a client starts that cannot call an address. `None` if there is nothing.
    pub program: Option<PathBuf>,
}

type Account = Box<dyn Fn(SourceId) -> String + Send>;

/// Why there is nothing to work with, although the program runs. The window says so, and `strings::trouble` has the words.
///
/// The app never starts without the stored sources instead: an empty list looks as if they were lost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoWiring {
    pub trouble: Trouble,
    /// Where the data is, if anybody knows.
    pub folder: Option<PathBuf>,
}

/// The first seven are those of `store`, which this crate does not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Another Tandem has the data.
    InUse,
    /// A newer Tandem wrote it.
    Newer,
    Damaged,
    /// The data is fine, and the version that wrote it can still use it.
    NotUpgraded,
    /// Others can read the folder, and we cannot change that.
    NotPrivate,
    NotReadable,
    NotWritable,
    /// Nothing says where the data is.
    NoFolder,
    /// A fault of ours.
    Broken,
}

pub struct Desk {
    workspace: Workspace,
    runtime: Runtime,
    ids: Ids,
    gate: Box<dyn PolicyGate>,
    account: Account,
    for_agents: Option<ForAgents>,
    /// What the disk has of the tabs until something is saved: only what could be read from it.
    read: Arc<StoredWorkspace>,
    sources: SourcesOnDisk,
    /// The disk has taken these, and maybe a password has waited for that. The runtime has not said so yet.
    passwords: Vec<SourceId>,
    _listening: Task<()>,
}

/// Arrives when the update that caused it is over, in the order in which things happened.
impl EventEmitter<Event> for Desk {}

impl Desk {
    pub fn new(wiring: Wiring, cx: &mut App) -> Entity<Self> {
        let Wiring {
            stored,
            runtime,
            answers,
            ids,
            gate,
            account,
            for_agents,
        } = wiring;
        let read = Arc::new(stored.workspace.clone());
        let workspace = Workspace::new(stored);
        runtime.publish(workspace.snapshot());
        cx.new(|cx| Self {
            sources: SourcesOnDisk::new(&workspace),
            workspace,
            runtime,
            ids,
            gate,
            account,
            for_agents,
            read,
            passwords: Vec::new(),
            _listening: cx.spawn(async move |desk, cx| listen(desk, answers, cx).await),
        })
    }

    /// Sends a command of the human. What comes of it later, such as rows, arrives as [`Event`]s.
    pub fn send(&mut self, command: Command, cx: &mut Context<Self>) -> Result<Reply, Rejection> {
        self.apply(self.ids.envelope(Actor::Human, command), cx)
    }

    /// Changes the layout as it is at this moment. Nothing is sent if it stays the same.
    pub fn change_layout(&mut self, change: impl FnOnce(&mut Layout), cx: &mut Context<Self>) {
        let before = self.workspace.layout();
        let mut layout = before.clone();
        change(&mut layout);
        if layout != *before {
            // Refused only if it names a tab that is not there, and whoever changes that has just looked.
            let _ = self.send(Command::SetLayout(layout), cx);
        }
    }

    /// Brings a tab to the top of its side, and the person is there from now on.
    pub fn show_tab(&mut self, tab: TabId, cx: &mut Context<Self>) {
        let Some(side) = self.workspace.tab(tab).map(|tab| tab.side) else {
            return;
        };
        self.change_layout(
            |layout| {
                layout.focused = side;
                match side {
                    Side::Left => layout.left = Some(tab),
                    Side::Right => layout.right = Some(tab),
                }
            },
            cx,
        );
    }

    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// For rows, and for everything that changes no state and so needs no command.
    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    /// The tabs with a text or a name that the disk does not have. First the open ones in their order, then those that
    /// somebody could open again. What is lost with an empty text or with a caret is not worth a question.
    pub fn unsaved_tabs(&self) -> Vec<Arc<Tab>> {
        let saved = self.runtime.saved_tabs();
        let saved = saved.as_ref().unwrap_or(&self.read);
        let closed = saved.closed.iter().map(|closed| &closed.tab);
        let saved: HashMap<_, _> = saved
            .tabs
            .iter()
            .chain(closed)
            .map(|tab| (tab.id, tab))
            .collect();
        let closed = self.workspace.closed_tabs().iter();
        let all = self.workspace.tabs().iter();
        all.chain(closed.map(|closed| &closed.tab))
            .filter(|tab| {
                let saved = saved.get(&tab.id);
                let has_text = saved.is_some_and(|saved| saved.text == tab.text);
                let has_name = saved.is_some_and(|saved| saved.title == tab.title);
                (!has_text && tab.text.len() > 0) || (!has_name && tab.title.is_some())
            })
            .cloned()
            .collect()
    }

    /// The sources of which the disk does not have what somebody typed or chose, because it has refused that or has not
    /// answered yet. Last those that this version cannot read: they too can have been given another group.
    pub fn unsaved_sources(&self) -> Vec<SourceId> {
        let mut unsaved = self.sources.lacks(&self.workspace);
        unsaved.retain(|source| !self.goes(*source));
        unsaved
    }

    /// Those whose removal has not ended. Until then the next start would have them again.
    pub fn sources_that_go(&self) -> Vec<SourceId> {
        let unreadable = self.workspace.unreadable_sources().iter();
        let all = self.workspace.sources().map(|one| one.id);
        let all = all.chain(unreadable.map(|one| one.id));
        all.filter(|source| self.goes(*source)).collect()
    }

    fn goes(&self, source: SourceId) -> bool {
        self.workspace.removal(source) == Some(Removal::UnderWay)
    }

    /// Whether the disk has not answered yet about some source. When it has, [`Event::StorageChanged`] says so.
    pub fn is_saving_sources(&self) -> bool {
        self.sources.is_at_work()
    }

    /// Whether some password is on its way to the keychain. When none is, [`Event::StorageChanged`] says so.
    pub fn is_storing_passwords(&self) -> bool {
        let saving = self.workspace.sources();
        let saving = saving.filter(|one| one.password == PasswordState::Saving);
        let mut saving = saving.map(|one| one.id);
        let mut waiting = self.passwords.iter().copied();
        saving.any(|one| !self.goes(one)) || waiting.any(|one| !self.goes(one))
    }

    /// Nobody else does that: what the disk has refused would wait for somebody who saves it again in its form.
    ///
    /// Also what is no reason to ask anybody: where the password is. The next start would ask for one that it has.
    pub fn save_sources_again(&mut self, cx: &mut Context<Self>) {
        let mut again = self.unsaved_sources();
        let others = self.workspace.sources().map(|one| one.id);
        again.extend(others.filter(|one| !self.workspace.is_saved(*one) && !self.goes(*one)));
        again.retain(|source| !self.sources.is_at_work_on(*source));
        if !again.is_empty() {
            // Nobody refuses that.
            let _ = self.send(Command::SaveSourcesAgain { sources: again }, cx);
        }
    }

    /// Where a person finds the password of this source in the keychain, if Tandem could not delete it.
    pub fn account(&self, source: SourceId) -> String {
        (self.account)(source)
    }

    pub fn for_agents(&self) -> Option<&ForAgents> {
        self.for_agents.as_ref()
    }

    /// As if the runtime had said it. For tests, and for `examples/look`, which plays what nobody reports yet.
    #[cfg(any(test, feature = "driver"))]
    pub fn hear(&mut self, command: Command, cx: &mut Context<Self>) -> Result<Reply, Rejection> {
        self.apply(self.ids.envelope(Actor::System, command), cx)
    }

    fn apply(&mut self, envelope: Envelope, cx: &mut Context<Self>) -> Result<Reply, Rejection> {
        let has_room = match &envelope.command {
            Command::SourceChanged { source, change } => {
                self.hears(*source, change, cx).then_some(*source)
            }
            _ => None,
        };
        let Applied {
            reply,
            events,
            effects,
        } = self.workspace.apply(envelope, &*self.gate)?;
        self.carry_out(effects);
        self.runtime.publish(self.workspace.snapshot());
        for event in events {
            cx.emit(event);
        }
        if let Some(source) = has_room {
            self.store_refused_password(source, cx);
        }
        Ok(reply)
    }

    /// If one has waited for the disk. Only the runtime knows that: a source can have a password "until you quit" for
    /// other reasons, and then it may not go to the keychain by itself.
    fn store_refused_password(&mut self, source: SourceId, cx: &mut Context<Self>) {
        let now = self.workspace.source(source).map(|one| one.password);
        if now != Some(PasswordState::OnlyThisSession) {
            return;
        }
        self.passwords.push(source);
        let waited = self.runtime.store_refused_password(source);
        let answered = cx.spawn(async move |desk, cx| {
            // If there is one, its state says so, and until then it counts as on its way.
            if waited.await {
                return;
            }
            // The only error is that the window is gone.
            let _ = desk.update(cx, |desk, cx| {
                let mut passwords = desk.passwords.iter();
                if let Some(at) = passwords.position(|one| *one == source) {
                    desk.passwords.swap_remove(at);
                }
                cx.emit(Event::StorageChanged);
            });
        });
        answered.detach();
    }

    fn carry_out(&mut self, effects: Vec<Effect>) {
        self.sources.is_asked(&effects);
        self.runtime.carry_out(effects);
    }

    /// Also if the workspace does not know the source any more. Returns whether the disk has taken it.
    fn hears(&mut self, source: SourceId, change: &SourceChange, cx: &mut Context<Self>) -> bool {
        match change {
            SourceChange::Saved(saved) => {
                self.sources.has_answered(source, *saved);
                if !self.sources.is_at_work() {
                    cx.emit(Event::StorageChanged);
                }
                *saved
            }
            SourceChange::Password(state) => {
                if *state == PasswordState::Saving {
                    self.passwords.retain(|waiting| *waiting != source);
                }
                cx.emit(Event::StorageChanged);
                false
            }
            // Whoever wants to quit waits for it.
            SourceChange::Removed(_) => {
                cx.emit(Event::StorageChanged);
                false
            }
            _ => false,
        }
    }
}

async fn listen(desk: WeakEntity<Desk>, mut answers: Answers, cx: &mut AsyncApp) {
    while let Some(first) = answers.next().await {
        let taken = desk.update(cx, |desk, cx| {
            let mut next = Some(first);
            let mut taken = 0;
            while let Some(envelope) = next {
                // A refusal means that a command of the human passed this one on its way, such as a cancel.
                let _ = desk.apply(envelope, cx);
                taken += 1;
                next = (taken < AT_ONCE).then(|| answers.try_next()).flatten();
            }
            taken
        });
        match taken {
            Ok(AT_ONCE) => cx.background_executor().timer(PAUSE).await,
            Ok(_) => {}
            // The window is gone, and with it everybody who wanted to know.
            Err(_) => return,
        }
    }
}
