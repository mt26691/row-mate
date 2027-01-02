//! A workspace with short words for what the tests send again and again.

use std::ops::Deref;
use std::sync::Mutex;
use std::time::Duration;

use tandem_core::*;

/// Ids below this one are free for tests that choose their own.
pub const FIRST_ID: u64 = 100;

pub struct Desk {
    workspace: Workspace,
    pub gate: Judge,
    pub now: Timestamp,
    next: u64,
}

/// Says what the test wants, and remembers what it was asked.
pub struct Judge {
    pub verdict: Verdict,
    pub asked: Mutex<Vec<(Actor, SourcePolicy, StatementFacts)>>,
}

impl PolicyGate for Judge {
    fn check(&self, actor: &Actor, source: &SourcePolicy, facts: &StatementFacts) -> Verdict {
        let asked = (actor.clone(), source.clone(), facts.clone());
        self.asked.lock().unwrap().push(asked);
        self.verdict.clone()
    }
}

impl Judge {
    pub fn new(verdict: Verdict) -> Self {
        Self {
            verdict,
            asked: Mutex::default(),
        }
    }
}

/// For a test in which no statement is judged.
pub fn nobody_asks() -> Judge {
    Judge::new(Verdict::Deny(Reason::NotBuilt))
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
            gate: Judge::new(Verdict::Allow(MaskPlan::Everything)),
            now: Timestamp::from_micros(1_000_000),
            next: FIRST_ID,
        }
    }

    /// The source `1` is a draft source with known columns, and the agent of [`agent`] is connected.
    pub fn with_agent() -> Self {
        let mut desk = Self::with(Stored {
            agents: Ok(agents(AgentMode::Draft)),
            ..vec![source(1)].into()
        });
        desk.columns_are_known(SourceId::new(1), Vec::new());
        desk
    }

    /// Looks for the masked columns and finds these.
    pub fn columns_are_known(&mut self, source: SourceId, masked: Vec<MaskedColumn>) -> Applied {
        let applied = self.human(Command::FindMasked { source }).unwrap();
        self.found(source, last_search(&applied), masked, &[])
            .unwrap()
    }

    pub fn found(
        &mut self,
        source: SourceId,
        order: u64,
        masked: Vec<MaskedColumn>,
        tables: &[u32],
    ) -> Result<Applied, Rejection> {
        let list = MaskList {
            at: self.now,
            masked,
            tables: tables.iter().map(|table| relation(*table)).collect(),
        };
        let masks = self.policy(source).masks.clone();
        let number = order;
        let found = Ok(FoundColumns::new(&CheckOrder { number, masks }, list));
        let change = SourceChange::MaskedColumns { order, found };
        self.system(Command::SourceChanged { source, change })
    }

    pub fn set_mode(&mut self, source: u64, mode: AgentMode) -> Result<Applied, Rejection> {
        self.human(set_mode(source, mode, false))
    }

    /// With the number of its order now.
    pub fn checked(&mut self, run: RunId) -> Result<Applied, Rejection> {
        let order = self.order(run).expect("nobody checks it");
        let facts = Some(Box::new(StatementFacts::not_known(UnknownPart::Tree)));
        self.system(Command::ResultChecked { run, order, facts })
    }

    /// Of the check that is under way.
    pub fn order(&self, run: RunId) -> Option<u64> {
        match &self.run(run)?.check {
            ResultCheck::UnderWay(order) => Some(order.number),
            _ => None,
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
        let result = self.workspace.apply(envelope, &self.gate);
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
            ..Stored::default()
        });
        Self {
            workspace,
            gate: Judge::new(self.gate.verdict.clone()),
            ..*self
        }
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

pub const CLIENT: ClientId = ClientId::new(7);

pub fn client() -> Client {
    Client {
        id: CLIENT,
        name: "an agent".into(),
        token: TokenHash::new([7; 32]),
        token_since: Timestamp::from_micros(0),
    }
}

/// The client above, and one source that somebody has set to this mode.
pub fn agents(mode: AgentMode) -> StoredAgents {
    let policy = SourcePolicy {
        given_for: Some(GivenFor::of(&source(1))),
        mode,
        ..SourcePolicy::at_first()
    };
    StoredAgents {
        paused: false,
        clients: [(CLIENT, client().into())].into(),
        policies: [(SourceId::new(1), policy.into())].into(),
    }
}

/// A call of that client now, with its token.
pub fn seen(at: Timestamp) -> Command {
    let Client { id, token, .. } = client();
    Command::ClientSeen(Caller::Client { id, token, at })
}

pub fn set_mode(source: u64, mode: AgentMode, for_production: bool) -> Command {
    Command::SetAgentMode {
        source: SourceId::new(source),
        mode,
        for_production,
    }
}

pub fn relation(number: u32) -> RelationRef {
    RelationRef {
        number: Some(number),
        schema: Some("public".into()),
        name: format!("t{number}"),
    }
}

pub fn column(table: u32, number: u32, name: &str) -> ColumnRef {
    ColumnRef {
        relation: relation(table),
        number: Some(number),
        name: name.into(),
    }
}

/// The number of the order that this command has caused.
pub fn last_search(applied: &Applied) -> u64 {
    let mut searches = applied.effects.iter().filter_map(|effect| match effect {
        Effect::FindMasked { order, .. } => Some(order.number),
        _ => None,
    });
    searches
        .next_back()
        .expect("nobody looks for masked columns")
}

pub fn agent() -> Actor {
    Actor::Agent {
        client: CLIENT,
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
        instance: None,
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
