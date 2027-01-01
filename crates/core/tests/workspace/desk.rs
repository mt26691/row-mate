//! A workspace with short words for what the tests send again and again.

use std::ops::Deref;
use std::time::Duration;

use tandem_core::*;

/// Ids below this one are free for tests that choose their own.
pub const FIRST_ID: u64 = 100;

pub struct Desk {
    workspace: Workspace,
    pub now: Timestamp,
    next: u64,
}

impl Deref for Desk {
    type Target = Workspace;

    fn deref(&self) -> &Workspace {
        &self.workspace
    }
}

impl Desk {
    pub fn new() -> Self {
        Self::with(vec![source(1)])
    }

    /// Everything stored has an id below [`FIRST_ID`].
    pub fn with(stored: impl Into<Stored>) -> Self {
        Self {
            workspace: Workspace::new(stored),
            now: Timestamp::from_micros(1_000_000),
            next: FIRST_ID,
        }
    }

    pub fn with_tab(text: &str) -> (Self, TabId) {
        let mut desk = Self::new();
        let tab = desk.open(text);
        (desk, tab)
    }

    /// Checks on the way that a rejection changed nothing.
    pub fn send_as(
        &mut self,
        id: u64,
        actor: Actor,
        command: Command,
    ) -> Result<Applied, Rejection> {
        let before = self.workspace.clone();
        let envelope = Envelope::new(CommandId::new(id), actor, self.now, command);
        let result = self.workspace.apply(envelope);
        if result.is_err() {
            assert!(
                self.workspace == before,
                "a rejected command changed something"
            );
        }
        result
    }

    pub fn send(&mut self, actor: Actor, command: Command) -> Result<Applied, Rejection> {
        self.next += 1;
        self.send_as(self.next, actor, command)
    }

    pub fn human(&mut self, command: Command) -> Result<Applied, Rejection> {
        self.send(Actor::Human, command)
    }

    pub fn system(&mut self, command: Command) -> Result<Applied, Rejection> {
        self.send(Actor::System, command)
    }

    pub fn wait(&mut self, time: Duration) {
        self.now = self.now + time;
    }

    pub fn open(&mut self, text: &str) -> TabId {
        let opened = self.human(open_tab(text)).unwrap();
        let Reply::TabOpened { tab, .. } = opened.reply else {
            panic!("{opened:?}")
        };
        tab
    }

    pub fn run_all(&mut self, tab: TabId) -> Result<Applied, Rejection> {
        let revision = self.tab(tab).unwrap().revision;
        self.human(run_tab(tab, revision, RunTarget::All))
    }

    pub fn started(&mut self, tab: TabId) -> RunId {
        let applied = self.run_all(tab).unwrap();
        let Reply::RunStarted(run) = applied.reply else {
            panic!("{applied:?}")
        };
        run
    }

    pub fn report(&mut self, run: RunId, progress: Progress) -> Result<Applied, Rejection> {
        self.system(Command::RunProgress { run, progress })
    }

    pub fn finish(&mut self, run: RunId, end: RunEnd, tally: Tally) -> Result<Applied, Rejection> {
        self.system(Command::RunFinished { run, end, tally })
    }

    /// A run that waits at its limit for a minute.
    pub fn paused(&mut self, tab: TabId) -> RunId {
        let run = self.started(tab);
        self.report(run, Progress::Started).unwrap();
        let progress = Progress::Paused {
            tally: tally(10_000),
            left: Duration::from_secs(60),
        };
        self.report(run, progress).unwrap();
        run
    }

    /// What comes of a start after the newest [`Effect::SaveWorkspace`].
    pub fn restarted(&self, saved: &Applied) -> Self {
        let Some(Effect::SaveWorkspace(workspace)) = saved.effects.last() else {
            panic!("nothing was saved: {saved:?}")
        };
        let readable = self.sources().map(|source| Source::clone(source));
        let sources = StoredSources {
            readable: readable.collect(),
            unreadable: self.unreadable_sources().to_vec(),
        };
        let workspace = Workspace::new(Stored {
            sources,
            workspace: StoredWorkspace::clone(workspace),
            set_aside: None,
        });
        Self { workspace, ..*self }
    }

    pub fn state(&self, run: RunId) -> RunState {
        self.run(run).unwrap().state.clone()
    }

    pub fn text(&self, tab: TabId) -> String {
        self.tab(tab).unwrap().text.to_string()
    }
}

/// Without saving, which comes last after every change of a tab. `any_order.rs` has an eye on that.
pub fn work(applied: &Applied) -> Vec<Effect> {
    let work = applied.effects.iter();
    let work = work.filter(|effect| !matches!(effect, Effect::SaveWorkspace(_)));
    work.cloned().collect()
}

pub fn agent() -> Actor {
    Actor::Agent {
        client: ClientId::new(7),
        label: "an agent".into(),
    }
}

pub fn source(id: u64) -> Source {
    Source {
        id: SourceId::new(id),
        name: "test".into(),
        environment: Environment::Local,
        config: config(),
        password: PasswordState::NotGiven,
        group: None,
    }
}

pub fn config() -> SourceConfig {
    SourceConfig::Postgres(PostgresConfig {
        host: "localhost".into(),
        port: 5432,
        database: "test".into(),
        role: "test".into(),
        schema: None,
        tls: TlsMode::Off,
        authority: None,
    })
}

pub fn add_source(password: Option<&str>) -> Command {
    Command::AddSource {
        name: "test".into(),
        environment: Environment::Local,
        config: config(),
        password: password.map(Secret::new),
        group: None,
    }
}

pub fn open_tab(text: &str) -> Command {
    Command::OpenTab {
        source: SourceId::new(1),
        title: None,
        text: text.into(),
    }
}

pub fn edit_tab(tab: TabId, base_revision: Revision, edits: Vec<TextEdit>) -> Command {
    Command::EditTab {
        tab,
        base_revision,
        edits,
    }
}

pub fn run_tab(tab: TabId, revision: Revision, target: RunTarget) -> Command {
    Command::RunTab {
        tab,
        revision,
        target,
        limits: RunLimits::default(),
        reason: None,
    }
}

pub fn edit(start: usize, end: usize, text: &str) -> TextEdit {
    TextEdit {
        range: TextRange::new(start, end),
        text: text.into(),
    }
}

pub fn tally(rows: u64) -> Tally {
    Tally {
        rows,
        took: Duration::from_millis(rows),
    }
}
