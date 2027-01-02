# Architecture

Status: reviewed independently twice on 2027-01-01, and built slice by slice. What exists is in the status column of `TASKS.md`; everything else here is the plan. Facts behind the choices are in `facts/`, hard-to-reverse choices in `adr/`.

## 1. In one paragraph

Tandem is one desktop process. All state that matters lives in a plain Rust value, `Workspace`, on the UI thread. Keystrokes, buttons, MCP calls and finished background work all become commands, and `Workspace::apply` is the only function that changes it. It does no I/O: it returns events for the screen and effects for the runtime. Connectors, the result store and SQLite sit behind the runtime. Row data never passes through `Workspace`, and everything an agent sees or does passes one door that checks, masks and records it.

## 2. Crates

```mermaid
flowchart TD
  desktop["desktop (new): wires everything, app binary"]
  cli["cli: tandem mcp bridge"]
  app["app: GPUI views"]
  mcp["mcp: server and tools"]
  runtime["runtime: effects, runs, result store, handle"]
  store["store: SQLite, keychain"]
  policy["policy: gate, masking rules"]
  capi["connector-api: Connector trait"]
  pg["connector-postgres"]
  bq["connector-bigquery"]
  gc["connector-gcloud"]
  google["google: starts gcloud and bq, finds databases"]
  core["core: Workspace, commands, events"]
  testkit["testkit"]
  desktop --> app & mcp & runtime & store & policy & pg & bq & gc & google
  app --> runtime & core
  mcp --> runtime & core
  runtime --> capi & policy & core
  store --> core
  policy --> core
  pg --> capi
  bq --> capi & google
  gc --> capi & google
  google --> capi
  capi --> core
  testkit --> runtime & policy & capi & core
```

Five changes to the brief's layout:

- **`desktop` is new.** `app` and `mcp` may not know each other or a concrete connector, yet something has to join them. Only `desktop` may depend on everything. It holds no logic.
- **Packages are called `tandem-core` and so on.** A package named `core` hides Rust's own, and crates that use `serde` or `thiserror` stop compiling (tested). Folders keep the short names. The app's binary is `tandem-desktop`: on a Mac, a file called `Tandem` would overwrite the `tandem` of `cli`. The bundle and the window still say Tandem.
- **`cli` stands alone.** It forwards messages and must start fast, so it links neither GPUI nor the connectors.
- **`google` is new,** and the only crate that starts a program of Google (section 9). Finding databases, BigQuery and the logs all need the same login, the same cleaned environment and the same refusals. It is no connector: what it finds reaches `runtime` through the trait `Cloud` of `connector-api`, so `app` can use it without knowing it.
- **`connector-bigquery` is new** beside `connector-gcloud`, which reads logs. They share `google` and nothing else.

A check over `cargo metadata` fails on any edge not in this picture. It runs locally before every merge, since there is no CI yet. Any crate may use `testkit` in its tests.

## 3. Commands

Every command carries an actor. The brief has two; a third is needed, because finished work also has to change state and `apply` is the only way in.

| Actor | May send |
| --- | --- |
| Human | everything except the System commands |
| Agent | `OpenTab`, `EditTab`, `SetParameters`, `RunTab`, `CancelRun` for its own runs, `SetResultView`, `Annotate`, `Reveal` |
| System | `RunClassified`, `RunProgress`, `RunFinished`, `ResultChecked`, `ResultEvicted`, `TxChanged`, `TimerFired`, `SourceChanged`, `SessionChanged`, `CatalogChanged`, `DelayMeasured`, `StorageChanged`, `AgentStorageChanged`, `ClientSeen` |

Human only, on top of the brief's list: everything about agents, which is `AddClient`, `ChangeClient`, `ClientRevoked`, `PauseAgents`, `SetAgentMode`, `SetSharing`, `SetMasks` and `CheckResult`; `SetFollow`, `SetComposing`, `SelectionChanged`, `ViewportChanged`, `HandOver`, `SetTabSource`, `SetTimeRange`, `RenameTab`, `MoveTab`, `DuplicateTab`, `CloseTab`, `ReopenTab`, `EndSession`, `SetLayout`, `LoadMore`, `RunMany`, `UndoAgentEdit`, `RestoreVersion`, and everything about sources: `ChangeSource`, `SetGroup`, `RenameGroup`, `RemoveSource`, `SetPassword`, `StorePassword`, `AnswerPassword`. Copying a source is `AddSource`. `FindMasked` comes from the human and from the System, which looks again after the catalog was read.

```rust
pub enum Actor { Human, Agent { client: ClientId, label: Hidden<String> }, System }

pub struct Envelope {
    pub id: CommandId,
    pub actor: Actor,
    pub at: Timestamp,
    pub request_key: Option<RequestKey>,   // agents only: the same key returns the first reply
    pub command: Command,
}

// What the sender saw. `core` freezes the whole text of that revision. The runtime finds the statement in it with
// `Language::split` and reports where it stands, because parsing is an effect.
RunTab { tab: TabId, revision: Revision, target: RunTarget, limits: RunLimits, reason: Option<String> }
pub enum RunTarget { AtCursor(usize), Selection(TextRange), All }

FinishTransaction { tx: TxId, how: Finish }       // human only

pub struct Applied { pub reply: Reply, pub events: Vec<Event>, pub effects: Vec<Effect> }

impl Workspace {
    pub fn apply(&mut self, env: Envelope, gate: &dyn PolicyGate) -> Result<Applied, Rejection>;
}

pub trait PolicyGate: Send + Sync {
    fn check(&self, actor: &Actor, source: &SourcePolicy, facts: &StatementFacts) -> Verdict;
}
pub enum Verdict {
    Allow(MaskPlan),
    Ask { concerns: Vec<Concern>, masks: MaskPlan },
    Deny(Reason),                              // Reason::code() is what the protocol calls it
}
```

Rules:

- `core` checks who may send what. Nobody else repeats the check, and nobody can skip it.
- **A command of an agent passes three questions before anything else:** may an agent send this at all, is it a client, and are agents neither paused nor stopped. A source that is off is then an unknown source.
- **What is missing counts as no.** `Workspace::agent_mode` is the only answer to what an agent may do with a source. It is Off for a source that nobody has touched, that is being removed, that is marked as production without the human's word for exactly that, and for every source while the rules for agents could not be read. `SourcePolicy` has no `Default`.
- Whatever changes what is stored about agents ends with one `SaveAgents`, in the same place as `SaveWorkspace`. Rules that could not be read are never saved over.
- `RunTab` with an old revision is refused, for both actors. An agent gets `conflict`, a human "The text just changed. Press again."
- **A revision must not come again for another text.** A crash can lose half a second of typing that an agent has already read, so the first change of a tab after a start jumps ahead by 1,000. One gap is left: a second crash before that change is saved.
- **The revision counts text and parameter values together.** `SetParameters` raises it and follows the same rules as an edit (section 5), so an agent cannot replace a value the human is typing.
- A `request_key` is reserved by `apply` before anything else, so two retries that arrive together cannot both start. The same key with different arguments is an error.
- Time comes from `Envelope::at`. `core` never reads a clock, so tests control it.
- `apply` finishes in well under a millisecond. Parsing, sorting and anything that grows with data is an effect.
- A rejection changes nothing.
- Whatever changes what is stored about tabs or the layout ends with one `SaveWorkspace`. `apply` adds it in one place, so no command can forget it.
- A source that is being removed takes no other command until that is done or refused, because saving it would bring it back.
- What a command creates takes its id. An id that has created something, of whatever kind, creates nothing else.
- A report about a run that is over or unknown is refused like any other command. Whoever sent it can ignore that.
- Numbers never repeat in one data folder. The file `starts` counts the starts of the app and is the upper half of every number, so a clock that is set back does no harm.

## 4. Threads

| Where | What runs there | Talks through |
| --- | --- | --- |
| UI thread | GPUI, `Workspace`, `apply` | direct calls |
| tokio, 2 to 4 workers | PostgreSQL, gcloud, timers | bounded channel of envelopes, 256 |
| A thread of tokio of its own | the port for agents: HTTP and the JSON of each request | calls of `AgentView`, whose work runs on the workers |
| Blocking pool | decoding to Arrow, sort and filter, parsing | tasks with cancellation |
| One SQLite thread | all writes and history search | queue |
| Processes of Google, each with a group of its own | `gcloud` and `bq`, started and ended by `google` alone (section 9) | pipes, read on tokio |

After each `apply`, the UI thread publishes an immutable `Snapshot`. Unchanged tabs are shared, not copied: with 60 tabs, one of them with 1 MB of text, and 1,000 older runs, it costs 0.5 ms in a debug build, and nothing while no agent is connected. What agents may not know is not in it, such as a source that is off and its tabs. Neither are hosts, roles and passwords. Agent reads use the snapshot, through `AgentView` (section 10), and never wait for the UI thread. Rows go from the connector straight to the result store; the UI only receives progress, at most 30 times a second.

A full envelope channel slows the agent, never the human. Human commands do not use it.

**Starting.** First, whether there is a Tandem with this folder already: then that one comes forward, and this one ends without a window. Otherwise the window comes first and waits for nothing but this look: 2 ms, 0.3 s at most if the disk is slow, and 3 s only if another one is there and neither answers nor ends. Beside it, on a blocking thread: the folder, the store with its lock, everything that was stored, `Ids`, which counts this start, and then the runtime. The window fills when they are there, and after half a second it says what it waits for. If they cannot be used, it says why and what to do, offers no work and ends with 1: an empty list would look like lost sources. The log opens its file on a thread of its own. Nothing connects to a server or asks the keychain before the human wants something.

**Before the end.** The key for quitting, the menu and the button of the window ask first whether the disk has every text and every name of a tab (`Desk::unsaved_tabs`, which compares with `Runtime::saved_tabs`), everything that somebody typed into a source (`Desk::unsaved_sources`), and everything that was decided about agents (`Workspace::comes_back` for what would be open again, `Workspace::is_forgotten` for the rest), and whether a source is still being removed (`Desk::sources_that_go`), which would be there again. If not, everything is saved at once, and then the window goes by itself. If that fails or takes longer than 0.3 s, the human is asked, and the app still ends by itself when saving works before the answer. Before that comes the question about forms of sources that nobody has saved, because nothing saves those by itself. Saving again does not help a removal: the human can only wait for it, and if it fails meanwhile, they are told before the window goes. The window goes only if the disk has all of it at that moment: a save that worked says nothing about what was typed after it began. Nobody is asked about something that the disk never had or that the next start does by itself: after an error the runtime reads what is there (`AgentsNotSaved`), and the workspace compares with that, and with what the start makes of rules that are about another label or database. Then a password that is on its way to the keychain gets another 0.3 s, and nobody is asked about it: once the window is gone, nobody writes down that the keychain has it. A signal asks nobody, and neither do Quit in the Dock and logging out on a Mac, because GPUI has no way to hold them up.

**Ending.** The last window, SIGTERM, SIGINT and SIGHUP take the same way: the windows close, then the runtime lets servers go and finishes what is being saved, for 2 s at most, then the log is written, for 0.5 s at most. Usually that is under 0.1 s. A second signal, or 5 s, ends the process at once. SIGHUP is left alone under `nohup`. A panic on the UI thread ends the app on the same way.

## 5. Text: who owns it

The editor component owns what is on screen, and `Workspace` owns what counts. See [ADR 2](adr/0002-text-ownership.md).

**One rule for both directions:** whenever the editor reports a change, `app` compares its text with the workspace's. Equal means it was our own edit coming back, and nothing happens. Different means the human typed: `app` takes the smallest difference and sends it as `EditTab { actor: Human }` in the same frame. GPUI delivers the report before any other update runs, so no agent edit can land in between. The texts are compared again at every run, also in release builds.

The comparison is needed: after a composition the editor reports one edit that replaces the whole document, which would otherwise conflict with everything. After a key, `app` compares the editor's text with what it was when both were equal last. Those two share their memory, so only about a kilobyte around the change is read and of the rest only the addresses are compared. In 50,000 lines that takes 0.25 ms. Byte by byte with the workspace's text is compared at every run, and in debug builds after every change.

**Agent edit.** `apply` decides, then `app` calls `replace_ranges`.

**The revision of a run** is that of the newest text the human has seen or typed. An agent edit that arrived after the last frame therefore stops the run, and fast typing never does.

**What Run would send** is shown by the bracket, from `Runtime::statements`, and takes a moment. Until the answer is there, the old bracket moves along with the edit and leaves when the cursor leaves it, or after half a second. Run waits for none of this: the runtime finds the statement in the revision it was given. Only if it is already known that there is none, or that several are selected, `app` says so and sends nothing, because a run drops the result of the one before.

**The place of an error** is the start of the statement in the text of the run plus the position in the error. `app` leads it through every change since the run started, whoever made it, and marks the word that is there now. The mark belongs to its line: it goes when the line says something else, and nothing brings it back but the next run.

**Several edits in one command** all refer to the text before any of them and are applied in the order of `replace_ranges`. If one does not fit or two overlap, all are refused.

**Composition.** While Telex or VNI composition is open, the editor reports nothing, and an outside edit would break it. `app` watches `is_composing()` on every notification from the editor, not only on edits, because a cancelled composition produces none. Composed letters go to the workspace like all others, so what it holds is always what is on the screen. Run and Cancel do not end a composition. Run sends the text with the letters that are still composed: the editor could end it, but not tell the input method, which would then send its letters once more. From S4 on `app` also sends `SetComposing`, and `core` turns every agent edit for that tab into a proposal until composition ends.

How an agent edit is decided, in order:

1. Agents are paused: reject, `paused_by_human`.
2. The tab is composing, or the human edited it within 1.5 seconds: store a proposal.
3. `base_revision` is current: apply.
4. It is older: move the edit through each later revision. If a later change touched the same lines, reject with `conflict`, the current text and revision. Otherwise apply.

Each tab keeps the revisions of the last 30 minutes, at most 10,000, as shared ropes. Anything older is a conflict. Proposals are moved along with the human's typing in the same way and are marked outdated when they no longer fit. What became of a proposal (accepted, rejected, outdated) is part of the tab, so the agent can read it.

**Undo.** `⌘Z` stays with the editor and walks back in order. The Undo button on an agent edit sends `UndoAgentEdit`, which reverses that edit alone and is refused if later typing overlaps it.

## 6. Runs and transactions

Two things have a state: a **run** is one statement, a **transaction** holds one or more runs. A session has at most one transaction, and it belongs to a tab or to one agent write.

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> checking
  checking --> running: allowed
  checking --> awaiting_approval: needs the human
  checking --> failed: not allowed or invalid
  awaiting_approval --> queued: approved
  awaiting_approval --> rejected
  running --> streaming: first rows
  streaming --> succeeded
  running --> succeeded
  running --> in_transaction: changed something, transaction open
  running --> failed: the server said so
  running --> outcome_unknown: connection lost, no rollback possible
```

```mermaid
stateDiagram-v2
  [*] --> open
  open --> aborted: a statement failed
  open --> committing: human, or a typed COMMIT
  open --> rolled_back: human, 120 seconds for an agent, connection lost
  aborted --> rolled_back
  committing --> committed
  committing --> rolled_back: the server refused
  committing --> outcome_unknown: no answer
  outcome_unknown --> committed: server says so
  outcome_unknown --> rolled_back: server says so
```

What the interface and `query_status` report for a run `in_transaction` is read from its transaction: `awaiting_commit`, `committing`, `committed`, `rolled_back` or `outcome_unknown`. It is stored once, so the two can never disagree.

Left out of the pictures, because it is true everywhere: a run that has not finished can become `cancelled`, `streaming` can become `failed`, and after a crash an unfinished read is `lost`. `cancelled` carries a reason: by the human, by the agent, paused, text or values or source or facts changed, run by the human, expired after 30 minutes, mode lowered, client revoked, tab closed.

States added to the brief, and why:

- **`paused` and `cancelling`.** At the limit a run waits up to 60 seconds for "Load more", and a cancelled one waits for the server's answer. Both are shown, so both are states. `paused` can go back to `streaming`.
- **`checking`.** The check needs the server, so it cannot happen inside `apply`. The text is frozen when the run is created; the check, the approval and the execution all use that copy. If the tab's text changes while an agent run is being checked, the run is cancelled, so no card appears for text that is gone.
- **Queued again after approval.** One agent write per source is open at a time. An approved one may have to wait, and says what for. An approved read does not wait for writes.
- **`committing`.** Once `COMMIT` is on its way, neither the timer nor a button can change anything.
- **`outcome_unknown`.** The connection was lost after `COMMIT` was sent, or during something that cannot be rolled back: automatic commit, `CREATE INDEX CONCURRENTLY`. For a commit, the app reconnects and asks with `pg_xact_status`. It never guesses, never says "failed" and never sends the statement again.
- **`lost`.** The app ended while a read was open.

**Written down first.** `runtime` waits until SQLite has the record before it sends anything that is not a read, and has the transaction id and `committing` before it sends `COMMIT`. So after a crash the app knows what may have happened: an open transaction was rolled back, one that was committing is asked about, a write with automatic commit is `outcome_unknown`.

**The human's own runs** take the same path, with these differences:

- The grammar alone decides what is clearly a read. What it cannot tell, such as `SELECT my_function()`, counts as a possible write. Nothing waits for the catalog.
- Exception: if the text or a value contains an agent's change that the human has neither accepted nor run before, the full check comes first, and `awaiting_approval` is then the question of RUN-5, asked and answered by the same person.
- With manual commit, the first statement that is not clearly a read opens a transaction. Later runs join it. A `BEGIN` the human types does the same.
- While the tab's own agent write waits for commit, Run leads to its card.
- Run is refused while another run of the human works in the tab, also until the server has answered a cancel.
- Run ends a paused one at once, as stopped at the limit and not as cancelled. The effects say so to the runtime before they start the new one.
- A tab shows its newest run only. So each run drops the rows of the one before, and keeps the rest of its record. Without its rows a paused run cannot load more.

**How a run ends** is decided by `runtime`, from what the connector returns. It sends exactly one `RunFinished` for every run that was started, also if it never reached a server.

| What happened | The run | Its session |
| --- | --- | --- |
| Cancelled, and the connector says that the server confirmed it (`DatabaseCause::Cancelled`), or the read stops at its limit | `cancelled` | kept |
| Cancelled, but all rows or another error came first | `succeeded` or `failed`, because that is what happened | kept |
| Cancelled, or stopped at the limit or for memory, and no end in the time that `Capabilities::cancel` allows, 5 seconds for PostgreSQL | `abandoned`: it may still run on the server, and both the human and the agent are told | dropped |
| The server reports an error | `failed` | kept |
| The connection is lost | `failed` | dropped |
| The connector panics or breaks its contract | `failed`, as a fault of ours | dropped |
| The app closes | `cancelled`, as if its tab was closed | dropped |
| The human did not want to give the password | `cancelled`, and nothing was sent | there was none |

**A missing password is a question, not an error.** If the keychain and the connector have none, or the server refuses the one we have, everything that needs the source waits: its runs stay `queued`, and there is one question for all of them (`PasswordQuestion`). One answer lets them all go on or ends them all. What was typed goes to the keychain only after the server has taken it. Until the server has taken the newest password, only one of those who wait tries it: many wrong logins at once can lock a role.

**When a source changes,** its name, environment and group count at once. A session that was opened with another config or password is `Outdated`: the next run opens a new one, and the human can close the old ones before. With another host, port or role the password is forgotten, because it must not reach a server that it was not given for. Runs that still wait for the old place end as `cancelled`.

**When a source is removed,** its password leaves the keychain first, then the source leaves the disk, then memory. So a crash in between leaves a source that asks for its password, and never a password that nobody knows of. If the keychain refuses, the source stays as it was.

**A connection that nobody wants** is closed at once, also while it is being opened: when its tab closes or gets another source, when its source is removed, and when the human ends it. The runtime says of every tab when it has a connection and when it is gone.

A session is used again only if its state is known, and only after a cancel that was still on its way has arrived: it would hit the next statement.

An approval stores a hash of text, parameter values, source and facts. `apply` compares the first three when the run starts, and the connector repeats the check inside the run's own transaction and compares the facts.

`FinishTransaction` and the 120 second timer race for the same state, and the UI thread settles it: whichever arrives first moves the transaction out of `open`, and the other is refused. The server also gets `idle_in_transaction_session_timeout` of 130 seconds for agent writes in case the app hangs. After a laptop sleeps longer than that, the transaction is shown as rolled back. The human's own transactions have no time limit.

### A BigQuery run is a job

The server finishes it without us, and it costs money. So a run on a source with `Capabilities::rows_later` differs in four ways; everything else is as above.

**First the number, then `core` decides.** `Connector::estimate` is free and creates no job. Its answer belongs to one tab, one revision and one statement, and goes with the next key, in the same `apply`. Run without one that fits is `checking` until it is there. Then `core` compares it with the two limits of the source (the table in BQ-5): the run is queued, or it is `awaiting_approval` until the human answers the question of the costs, or it ends as refused. `RunLimits::most_bytes` is what was agreed to. A run without it is never sent, neither by `core` nor by the connector.

**Written down first.** `runtime` makes the id of the job, 128 random bits, and waits until SQLite has it beside the run. If that fails, nothing is sent and the human is told. Random and not counted, because a copied data folder would count the same numbers again and could then be shown the rows of another job.

**Never sent twice.** From then on the connector stays in `run` until it knows how that job ended. After every doubt, such as a killed `bq`, a lost network or "Already Exists", it asks for the state of the id. Meanwhile the run says that it is out of reach.

**Nothing is held open at the limit.** The run ends with `Extent::Limit`. "Load more", rows that had to leave the memory and rows after a restart are all the same call: `Session::read` from row N of the finished job. The run stays finished meanwhile, and that it is being read is said beside its end. So there is still exactly one `RunFinished` for each run.

**A preview is no run.** It has an id in the result store and its own place in the tab, so it can never pass for the result of the statement, and it is in no history.

| What happened | The run | The job |
| --- | --- | --- |
| The human cancels, or closes the tab | `cancelled`, with what was billed | is asked to stop, also when the tab is gone already |
| No answer to the cancel for 30 seconds | `abandoned`, with the id to copy | may go on |
| The network is lost | goes on, out of reach | goes on |
| The id is unknown to BigQuery after a doubtful start | `failed`: it never arrived, nothing was charged | there is none |
| More than was agreed to | `failed`, nothing was charged | refused by BigQuery |
| The app quits or crashes | there is none after the start | goes on. The tab offers its rows, as long as BigQuery has them. |

### An agent write, end to end

```mermaid
sequenceDiagram
  participant Agent
  participant MCP as mcp
  participant UI as Workspace (UI thread)
  participant RT as runtime
  participant DB as PostgreSQL
  Agent->>MCP: query_run(tab, reason)
  MCP->>UI: RunTab (Agent)
  UI->>RT: effect: classify frozen text
  RT->>UI: RunClassified: facts, estimate
  UI-->>MCP: awaiting_approval, run_42
  MCP-->>Agent: awaiting_approval, run_42
  Note over UI: approval card, no focus taken
  UI->>RT: human approved: start write
  RT->>DB: BEGIN, check again, statement
  DB-->>RT: 37 rows
  RT->>UI: in transaction, 120 s timer
  UI->>RT: human committed, state committing
  RT->>DB: transaction id, then COMMIT
  DB-->>RT: done
  RT->>UI: committed
  Agent->>MCP: query_status(run_42)
  MCP-->>Agent: committed, 37 rows
```

## 7. Connector contract

The brief's trait stays, in three parts. Connectors report facts; `policy` decides.

```rust
/// One kind of server. Also reads pasted addresses and finds sources in files of other programs.
#[async_trait]
pub trait Connector {
    async fn test(&self, to: &SourceConfig, password: Option<&Secret>) -> Result<SourceReport, ConnectError>;
    async fn connect(&self, to: &SourceConfig, password: Option<&Secret>) -> Result<Arc<dyn Session>, ConnectError>;
}

/// One connection with at most one running statement. Dropping the last `Arc` closes it.
#[async_trait]
pub trait Session {
    async fn run(&self, statement: &Statement, limits: RunLimits, rows: &mut dyn RowSink) -> Result<RunSummary, RunError>;
    async fn cancel(&self);
    async fn catalog(&self, scope: &CatalogScope, found: &mut dyn CatalogSink) -> Result<(), RunError>;
    async fn classify(&self, statement: &Statement) -> Result<StatementFacts, ClassifyError>;
    // commit, roll back, outcome of a transaction: see the brief
}

/// Reads and writes query text. Pure functions, no network.
pub trait Language {
    fn split(&self, text: &str) -> Vec<StatementSpan>;          // parameters come with EDIT-4
    fn quick_look(&self, statement: &str) -> QuickLook;         // clearly a read (not FOR UPDATE), missing WHERE, DDL, BEGIN or COMMIT
    fn complete(&self, text: &str, at: usize, catalog: &CatalogView) -> Vec<Completion>;
    fn format(&self, text: &str) -> Result<String, FormatError>;
    fn name(&self, name: &RelationRef) -> String;               // with its schema, quoted where it has to be
    fn build(&self, wish: &StatementWish) -> String;            // open a table, filter, follow a key
    fn hide_secrets(&self, text: &str) -> String;               // password literals, for history
}

pub struct StatementFacts {                                     // lives in `core`, has no default
    pub class: StatementClass,           // Read, Write, Ddl, Session, Transaction(step), Unknown
    pub unknown: BTreeSet<UnknownPart>,  // syntax, function, operator, type, relation: what we could not vouch for
    pub relations: BTreeSet<RelationRef>,
    pub outputs: Outputs,                // NotKnown, or per column: Clean, Plain(origins), Made(origins), Json(origins), Unknown
    pub other_uses: BTreeSet<MaskedUse>, // masked values used for more than being shown, and whether only for `= value`
    pub fills: BTreeMap<ColumnRef, Output>,       // for a write: each column that gets something masked
    pub parameters: BTreeMap<u32, ParameterUse>,  // per value: compared only with these unmasked columns, or anything else
    pub undo: Answer,                    // Yes, No, CannotTell
    pub side_effects: BTreeSet<SideEffect>,       // cascades and triggers
    pub missing_where: Answer,
}
```

- Facts are sets and maps, so that two checks of one statement compare equal in whatever order they found things.
- **The catalog is read by scope:** first the list of schemas, then a schema when somebody opens it, with the columns, keys and indexes of all its tables. Tables arrive in pieces and can be used while the rest is on its way. Functions or types that cannot be read do not take the tables with them.
- The runtime keeps the catalog as a `CatalogView` and tells `Workspace` only that it changed. A view never changes, so any thread can search it, and a new one shares every table that stayed the same. Never read, being read, failed, closed to this role and empty are different values, each with its reason.
- `Language::build` gives the same text for the same wish. So a tab whose text is still that of "open this table" was not changed, and comes forward instead of a second one.
- Connectors depend on `connector-api` alone. It hands on the types of `core` that they need.
- `app` may not know which connector it has. It calls `Language` through `runtime`, and shows or hides features by `Capabilities`.
- `Json` is a JSON value, or text that may be one. Masked keys in it are replaced when it leaves. `Unknown` is always masked: `policy` does not know whether the source masks anything. Where it masks nothing, whoever collects the facts can say `Clean`.
- `policy` turns facts into a `Verdict`. Its `MaskPlan` says per output position what the agent may see.
- Anything in `unknown` means the statement is not a read. New syntax therefore asks or is refused instead of slipping through.
- The Google Cloud connector always reports `Read`. An entry is one value of JSON, so masking by key and by content works as for a column of JSON. What a run costs in requests is not known, before or after. Its `Language` is the log filter's.

### What Google's databases change in it

Decided here, built by T2001 to T2003 (G1) and T2101 (B1). What changes existing fields is in G1, so nobody meets it twice. T2101 only adds.

```rust
// core
pub enum SourceConfig { Postgres(PostgresConfig), BigQuery(BigQueryConfig) }
pub struct InstanceLink {                     // PostgresConfig::instance: Option<Box<InstanceLink>>, see ADR 9
    pub name: InstanceName,                   // AlloyDb { project, region, cluster, instance } or CloudSql { project, region, instance }
    pub id: Option<String>,                   // None is never the same instance as another
    pub way: Way,                             // Private, Public, ByHand
    pub certificate: Option<GoogleCertificate>,   // Own { authority } or Shared { authority, dns_name }; an authority has Google's fingerprint for the human
}
pub struct FoundInstances {                   // what one service says about one project
    pub instances: Vec<FoundInstance>,        // what it is, its two addresses, its certificate, whom it lets in, `needs_proxy()`
    pub silent: SilentRegions,                // Named(regions), or NeverSaid for Cloud SQL
    pub not_postgres: NotPostgres,            // how many of MySQL and SQL Server
}
pub enum Presence { There, NotFound }         // only NotFound means gone; "could not be checked" is a CloudRefusal
pub struct BigQueryConfig {                   // no password, and agents are always Off
    pub account: String, pub project: String, pub shown: Vec<String>, pub dataset: Option<String>,
    pub limits: CostLimits,                   // ask above, refuse above, price per TiB if the human typed one
}
pub struct Estimate { pub kind: StatementKind, pub bytes: Bytes, pub cached: bool, pub billed_apart: bool, pub tables: Vec<TableRead> }
pub enum Bytes { Exactly(u64), AtMost(u64), AtLeast(u64), Unknown }

// connector-api
trait Connector {
    /// The databases that this login may open. Gives up on a silent address after `reach`.
    async fn databases(&self, to: &SourceConfig, password: Option<&Secret>, reach: Duration) -> Result<Vec<String>, ConnectError>;
    /// What a statement would read, or the error that it would give. Runs nothing. Needs no session, so it can go beside a run.
    async fn estimate(&self, to: &SourceConfig, statement: &Statement) -> Result<Estimate, RunError>;
}
trait Session {
    /// From row `from` on, what the server keeps anyway. Runs nothing.
    async fn read(&self, what: &Kept, from: u64, limits: RunLimits, rows: &mut dyn RowSink) -> Result<RunSummary, RunError>;
}
pub enum Kept { Job(JobRef), Table(RelationRef) }
pub struct Statement { pub text: Hidden<String>, pub job: Option<JobId> }
pub struct RunSummary { pub extent: Extent, pub billed: Option<u64> }
trait RowSink { fn stage(&mut self, stage: Stage); }      // Waiting, Running, OutOfReach

pub trait Cloud {                             // `google` implements it, `runtime` has one
    async fn program(&self, chosen: Option<&Path>) -> Result<CloudProgram, CloudRefusal>;
    async fn accounts(&self) -> Result<Vec<CloudAccount>, CloudRefusal>;
    async fn projects(&self, account: &str) -> Result<Vec<CloudProject>, CloudRefusal>;
    async fn instances(&self, of: &CloudPlace, service: CloudService) -> Result<FoundInstances, CloudRefusal>;
    async fn is_there(&self, account: &str, name: &InstanceName) -> Result<Presence, CloudRefusal>;
}
```

- **`Capabilities`** says what `app` shows: new are `password`, `estimate` and `rows_later`. `cancel` is an `Option<Duration>`, the time in which a run has to end after one: 5 seconds for PostgreSQL, 30 for BigQuery. Then `runtime` gives its session up. `databases`, `estimate` and `read` have a default body that reports a fault of ours: nobody calls the last two without their capability, and the first only for an instance that Google named.
- **A cancel is recognised by its cause,** `DatabaseCause::Cancelled`, and no longer by the code `57014`. Only the connector knows whether it was ours: PostgreSQL uses the same code when an administrator or its own time limit ends a statement, and that is a failed run.
- **What an instance is and what Google said about it is in `core`,** not only the link of a source, because `core` remembers a look and compares two of them. `connector-api` hands it on and adds the calls. Whether it is the same instance is asked with `InstanceLink::is_same_instance`, never with `==`: two unknown ids are equal and say nothing.
- **`CloudRefusal`** is in `core`, one case for each text of GCP-6, and is also a cause of `ConnectError`. So an expired login reads the same in a list, in a test and in a run. `ConnectCause::NoAnswer` is new too: today silence is among the others.
- **The password** of a source without one is `PasswordState::NotNeeded`. The runtime then asks neither the keychain nor the human.
- **Two configs lead to the same place** if they differ only in `CostLimits`. Sessions, catalog and estimates compare the place, or a new price would throw the catalog away.
- **What a human typed** goes through `SourceConfig::typed_over`, which keeps the instance and forgets that Google named the address if it is another one. `core` and `Runtime::test_change` do that whatever the form sent.
- **An entry of the keychain belongs to `SourceConfig::password_login`:** host, port and role, also for a source that knows its instance, and nothing for BigQuery. A source never changes its kind, so no password is left for one that needs none.
- **The catalog has a third scope,** `CatalogScope::Relation { schema, name }`. `Relation::columns` is `None` while nobody has read them, and `SchemaInfo::tables` is `None` while nobody knows. Search and completion find such a table by its name only. Nested fields are columns inside `Column::fields`. Tables with a date at the end of their names are one relation with `days`.
- **What was read alone stands beside the schemas,** in `CatalogView::relations`, and not in `Schema::relations`: a schema never changes once it is read, and 50,000 tables would be copied for one. Whoever shows a table takes the one from there if `columns` of the other is `None`. With its schema it is read again and goes.
- **`RelationRef::schema` is `project.dataset`** for BigQuery. `Language::build` takes it apart to quote it.
- **`SourceReport::found`** says either what a database has (role, TLS, tables) or what BigQuery allows: see datasets, run queries, each with its own refusal.
- **No mode but Off for BigQuery** is a rule of `core`: `SetAgentMode` is refused, and `Workspace::agent_mode` answers Off whatever the disk says (BQ-11). So a tab that changes to such a source leaves the agents' view in the same `apply`.

## 8. PostgreSQL connector

**Sessions.** One for each of the human's SQL tabs, opened on first run, so `SET` and temporary tables behave as they do in DataGrip. For the agent, up to two read sessions and one write session. One for the catalog. All set `application_name`. A write waiting for commit would otherwise block the agent's reads for two minutes. See [ADR 6](adr/0006-sessions.md).

**Checking.** See [ADR 3](adr/0003-classification.md). `Parse` inside a read-only transaction returns the server's own tree of the statement; the walker turns it into facts. `proof/` is the reference. For the human's own runs the tree comes along when the statement is prepared, in the same session so that temporary tables and `search_path` count, and is examined afterwards in the background (`ResultChecked`).

**Reading.** See [ADR 5](adr/0005-reading-rows.md). Every statement is prepared first, which gives the types and makes the server confirm that it is a single one.

| | Human | Agent |
| --- | --- | --- |
| Rows | Direct, as text, paused at the row limit | `DECLARE … CURSOR`, `FETCH 500`, as text |
| Transaction | `BEGIN READ ONLY` of its own, with `ROLLBACK` sent right behind the statement. `SET`, `RESET` and `DISCARD` end with `COMMIT`. Inside an open one (S7), a savepoint first: released at the end, back to it after a cancel or an error | `READ ONLY`, local timeouts, then `SELECT 1` and the check |
| Load more | Goes on reading for 60 seconds | Next `FETCH` for 60 seconds |
| Afterwards | Cancelled, result marked partial | Cursor closed, result marked partial |

Integers, booleans, finite dates and timestamps without a time zone become Arrow values, because their exact text can be rebuilt. Everything else keeps the server's text, such as `1.50`, `infinity` or any `timestamptz`, with its type name. Sorting and sums parse it. A batch of a human's read ends at 8,192 rows or 1 MB, whichever comes first. A result that reaches the memory cap stops there and says so.

**Parameters.** `:order_id` and `$1` are found with the SQL grammar, not with a search, so `'12:30'::time` has none. The connector rewrites names to `$1`, `$2` and keeps a map for error positions. Values are bound, or written as `E'…'` with quote and backslash doubled where a simple query needs them (ADR 5). Classification and the approval hash use the rewritten text and the values.

For an agent, `SHOW` and `EXPLAIN` cannot use a cursor and run through the extended protocol. For agent runs the runtime also enforces a deadline for the whole run, because the server's timeout counts each `FETCH` on its own, and because a function we trusted by mistake could switch it off. At the deadline it sends a cancel request, and after 5 more seconds it drops the connection.

**Writing.** The same path serves both actors:

1. The estimate comes from plain `EXPLAIN` in a read-only transaction, from the node below the top one. None if anything in the statement is not known, because planning can run it.
2. The statement is checked again and runs in a transaction. Rows from `RETURNING` are read to the end, as text.
3. Affected rows, cascades and triggers are shown. The before and after sample is possible only for an `UPDATE` or `DELETE` on one table with a primary key: up to 50 matching rows are read first, and the same keys again afterwards, inside a savepoint. The keys are kept for RUN-7. Otherwise the card shows the count only.
4. Before `COMMIT`, `SET CONSTRAINTS ALL IMMEDIATE` and the transaction id. See `SECURITY.md` for what goes wrong without them.

What differs is who decides. An agent write always waits for approval and then for the commit. The human's own writes commit automatically, except on production or when the tab is set to manual commit: then the transaction stays open, without a time limit, until they end it. What the app asks the human before a dangerous statement is in RUN-5.

**Open transaction or not.** The driver does not report it. The connector follows `BEGIN`, `COMMIT` and `ROLLBACK` through the grammar, and asks the server after anything it cannot tell (`facts/postgres.md`).

**Catalog.** Loaded by schema when somebody opens it, kept in memory for search, and read again after a DDL statement: the list and every schema that was read before, because only the server knows what the statement touched. Masks are worked out here, copies included: views, partitions, generated columns. So is the list of types with code of the user's own. Inside an agent run's transaction, the connector compares one number over all of this with the server's (`SECURITY.md`, rule 10).

## 9. Google Cloud

### The one place that starts Google's programs

`google` starts every `gcloud` and every `bq`, and with G2 the proxies. Nobody else may use `tokio::process` for them. A call says what it wants, and never which environment it gets.

- **Found** in this order: the file that the human chose, the `PATH` of the login shell, the usual folders. A file that was chosen and does not work is an error, and no other is taken in its place. `bq` is the one beside that `gcloud`. Asking the login shell has a limit of 3 seconds and happens once; only if gcloud was not found, the next look asks again.
- **Each call** has an array of arguments, account and project always among them, the environment of `facts/gcp-databases.md` and `facts/bigquery.md`, `/dev/null` or the statement as its input, and a time limit: 60 seconds for a list, 30 for the state of a job. None of Google's programs has one that helps.
- **Ended** as a whole group, when the limit is reached, when nobody waits for the answer any more, and when Tandem quits. `rustix` does that without `unsafe`, and is in `Cargo.lock` already. If Tandem is killed, a call goes on to its end and only reads; the shell of `bq` ends, because its input closes.
- **Read strictly:** first the exit code, then the output. Exit code 0 with something that is not the JSON we expect is an error and never an empty list.
- **Logged** is which command it was, how long it took and which refusal came of it. Not the arguments, and nothing that the program wrote: both name projects, and can hold statements and rows.

### Finding databases

`runtime`, module `cloud`, leads it, and each answer is a `Pending` as for the form of a source. AlloyDB and Cloud SQL are two calls with two answers. Signing in is the connector's `databases`, at most 8 instances at once: first the private address with 3 seconds, then the public one. Whatever fails before the password is sent, silence or a wrong certificate, leads on to the next. A refused password ends that instance, so it costs one failed login.

What was seen in a project is kept as a **look**: account, time, and name, id, kind and "gone" of each instance. `core` compares a new one with it. That comparison is a plain function, and a source is only changed by `FollowInstances`, one command for all ticked lines.

### BigQuery connector

See [ADR 8](adr/0008-bigquery-through-bq.md), and section 6 for a run. The connector keeps the shells, one for each pair of account and paying project, so a `Session` is only a handle and opens at once. `connect` starts the shell in the background. Its module `raw` reads the answers of the API, `values` makes rows of them, `jobs` checks, starts, watches and cancels, `catalog` and `language` are what they are in `connector-postgres`.

### Logs

Built in L1. What is measured is in `facts/gcloud.md`.

- **Each read is one call through `google`,** whose output is handed on as it arrives. So entries appear after the first page, and cancel ends the children too. Its limit is a time without output. gcloud is also silent while Google searches and finds nothing, so the run says it after 60 seconds and ends only after 10 minutes.
- **The filter goes in through the input** and not as an argument, where every user of the computer could read it.
- **The exit code decides success.** `[]` with a failed exit is an error, not an empty result. So is a whole array with one, and its entries stay.
- **A range is fixed when a run starts.** `core` calculates it from the time of the command, the run keeps it, and `Statement` hands it to the connector. If the filter sets `timestamp`, no range is added.
- **Older entries belong to the same run.** After 1,000 entries the connector answers `limit_reached` and waits, for a day if need be, without a process. "Load more" then starts the next call. So an open result has one range, and `core` needs no result made of several runs. `rows_later` stays false.
- **Paging and following share one rule:** ask by time with an overlap, drop duplicates by log name, timestamp and `insertId`. The next page asks for as many more as will come again, so each page brings something new, however many entries have one timestamp. Up to 100 that come again are not worth another request: then 1,000 are asked for, and 900 to 999 are new.
  - What is not an entry has no id. The same bytes at the same border count as the one that we had, and for one that was too large the same size. So nothing comes twice, but the second of two equal ones may be missing.
  - What Google receives late, and what is newer than the oldest entry we have, is missing until the next run.
- **Request budget,** one for each project in `connector-gcloud`, over all its sources. Reserve one request per 1,000 entries asked for. The real number can be higher and is not visible from outside, so a quota error empties the budget until the next minute. The run that met it is over and keeps its entries. Follow mode at 5 seconds uses 12 a minute per tab, so at most two tabs may follow per project. What is left is read from memory through `Connector::allowance`, and waiting is a `Stage` of the run.
- **Columns that the human adds** are found in the entry by `runtime`. The connector sends the same columns for each run.

## 10. Results, and the agent's door

- `runtime` owns the store: Arrow batches, 512 MB, least recently viewed evicted first, pinned results kept.
- Only a result whose run is over can be evicted, and never the one on the screen. If that is not enough for the next batch, nothing is evicted and the run that asked stops with what it has, as `Extent::Memory`. This also holds for a run on the screen.
- Several runs that fill the memory together usually all stop in the same moment, and each keeps its share. Only if one of them is over before another one asks, it can be evicted for that one. Paused runs are not over and keep their rows, so many of them can leave no room for a new run.
- What counts is the memory that is taken and not the values in it, until the last view has let go of it.
- Sorting and filtering produce a list of row numbers on the blocking pool. Data is never moved.
- The interface reads results through `HumanResults`, which returns full values.
- **Rows never seem to belong to another run.** `Grid::follow` in `app` takes the newest run and its rows in one go. The rows of an earlier run stay until the newest one has its first answer from the server: rows, a result without any, or an error of its own. Until then the bar above them says that they are from an earlier run, and how long ago that was. A failed connection, a cancelled run and a refused one are no answer, and neither is a log filter that Google refuses, because nothing was read. `Workspace::rows_before` says which run it is, so there are at most two results per tab. A run that needs their memory gets it.
- "Load more" reads on while the run is paused. Afterwards the same statement runs again from the start with a higher limit, and only while it still stands in the text of the tab: nobody gets the rows of another statement than the one above them.
- **`AgentView` is the only thing the `mcp` crate receives.** `identify` says whose token this is, and every call of a tool is one `Call` through one function, so there is no way around a step: reads of tabs, schema and results as well as commands. It checks the client, the pause, the number of calls and the source's mode, writes the call into the log, holds back results whose check is not done, applies the `MaskPlan` for that client, marks data as untrusted, limits the size, writes what became of the call, and asks everything once more before the answer leaves. The order and its reasons are in `SECURITY.md`. Selected cells, visible rows, errors and parameter values in `workspace_context` take the same path as results.
- **An agent is answered from the newest `Snapshot`,** on the executor and two threads for work, and never asks the thread of the interface for anything. Who has called is told to the interface once a second, and at once for the first call of a client after the start. Nobody waits for that.

The masking engine itself is in `policy`, as plain functions over columns, so it can be tested without a database. Only `policy` can make an `AgentValue`, so a value in full does not fit where one is wanted. Which columns are masked is in `core` (`Masks`), because `store` and `runtime` need it too, and so is the rule for names (`NameRule`), which the connectors get from `connector-api`. A mask by hand goes by the numbers of table and column. It also holds for a column that gets the same name later, and "shown" holds only for the exact column that the human has looked at.

**Whether a result may be shown to agents** is in its run: `NotWanted`, `UnderWay`, `Done` with a `MaskPlan`, or `Failed`. Each check has a number, and an answer to an older one is refused. When the masks change, every result of the source is checked again, and until then agents get nothing of it.

## 11. What is stored on disk

SQLite, in the user's data folder, readable only by the user: sources without secrets, masks and allowed functions, tabs with their text, values and earlier versions, closed tabs, run history, saved queries, notes, handed-over items, pivot rules, settings and layout, clients with a hash of their token, audit log. Each slice adds its own tables. Secrets go to the OS keychain. Results are never written.

- **One process per data folder.** `tandem.lock` in the folder is held until the process ends, and its owner listens on `tandem.sock`. A second start asks there for the window, which is all that can be asked for, and ends. If nobody answers for 3 s, it says so in a window. The lock of SQLite stays below that and keeps a second one out also where `tandem.lock` cannot be had.
- **What is saved for a tab** is everything in `Tab`: text, name, source, side, revision and that something had run. What it found is not. So a tab after a restart says why it has no rows (`NoRun`).
- `Workspace` hands out its whole `StoredWorkspace` after each change, which costs little because unchanged tabs are shared. The runtime waits and saves the newest one, and the store writes only what differs from the one before, all or nothing. If that fails, the next try catches up, and `StorageState` says so until it works again.
- **A layout may come from a damaged file.** Each number has its range in its type and becomes the nearest possible one. A folded group that no source has means nothing. Only the interface can say whether a position is still on a screen.
- **The group of a source** is a name on it, and there is no list of groups. Case and the way an accent is typed make no other group. Nothing reads it for safety. Ungrouping, joining two and undoing both are one command and one transaction, and they include sources that this version cannot read.
- **Sources stand in the order of their ids,** which is the order in which they were added: every start takes numbers above all that are stored, also if its count was lost.
- **Tab text is saved 500 ms after the first change that is not saved yet,** so somebody who never stops typing is saved too. After an error the runtime tries again every 5 s, and at once when the human asks (`Runtime::save_again`; `save_agents_again` for what was decided about agents). When the app ends, the last state is saved first, before anything waits for a server.
- **The file is never lost to trouble.** Before an update changes the format, the old file stays as `tandem-version-N.db`. A damaged one is moved to `tandem-damaged-N.db` with its journal, and a new one begins. What only a newer version can read stays in its row until the human changes that very thing. The names are in `store/src/lib.rs`.
- **What agents may do is read as a whole or not at all.** Everywhere else, what this version does not understand costs only itself. Here a mask that is missing looks like a column that is free, so one rule that cannot be read stops all agents until the human starts them over. An older version never gets that far, because it refuses a newer file: so **a new field or word in there always needs a migration,** also inside JSON.
- **Who is connected and the pause are saved in one step, and the policy of each source in one of its own.** So a policy that is refused neither brings back an agent that was revoked nor leaves another source open. A policy goes with its source. What is deleted is overwritten (`secure_delete`), and the journal is emptied after a token has gone.
- **The log of agents only grows,** with one row for each call and one for what became of it, because no row is ever changed. A million calls take 255 MB, and the check at the start reads them too, which takes 0.7 s in a debug build.
- **Two more tables for Google.** A row for each project that was looked at, with its look; and a row for each job of BigQuery: id, place, source, tab, revision, limit, bytes billed and times. No statement, no value and no error. Jobs older than two days go at the start, when BigQuery has forgotten their rows. The program that the human chose and the last projects stand with the looks.
- After a crash, open reads are `lost`, a write without a known end is `outcome_unknown` (RUN-7), and waiting approvals are gone.
- A note on a row needs to find that row again after a rerun. If the result comes from one table and includes its primary key, the note stores the key. Otherwise it belongs to that run only, and the app says so.

## 12. Performance

| Target | What protects it |
| --- | --- |
| Key to paint under 16 ms | No channel, lock or I/O between key and paint. `apply` for typing touches one tab. |
| 60 fps at 1,000,000 × 50 | Only visible cells are formatted. Arrow gives constant-time access. |
| Cold start under 1 s | Window first. Sources connect, MCP starts and history loads afterwards. |
| `tab_open` visible in 100 ms | One hop from MCP to the UI thread, one frame to paint |
| First rows within 50 ms | The first rows are published at once, later ones are grouped |

## 13. When things fail

| Failure | Behaviour |
| --- | --- |
| Network drops during a read | Rows so far stay, marked partial. The session is replaced on the next run. |
| Network drops during commit | `outcome_unknown`, then the server is asked |
| Network drops during a write with automatic commit | `outcome_unknown`. The app never repeats it. |
| The app crashes | Open transactions are rolled back. A statement with automatic commit may still finish. Tabs return as of the last save, and each open run says what may have happened (section 6). |
| A connector panics | Caught at the task boundary. The run fails and the app stays up. |
| Anything else of ours panics | Its place is in the log and on stderr, and its text nowhere, because that can hold a value |
| MCP port is taken | The app starts without MCP and says which port and how to change it |
| A program of Google hangs, or dies | Its group is ended at the limit. A dead shell of `bq` is started again. A job is asked for by its id. |
| `gcloud` is missing, or its login expired | Only what needs it stops. Sources that came from a look work on: they are ordinary PostgreSQL sources. |
| SQLite cannot be written | Work continues, a banner says so, and **agents stop**, because every call must be audited. Nothing is sent to BigQuery, because the id of the job could not be written down. |

## 14. Spikes

Phase 0 checks, each thrown away afterwards.

**Done here, on Linux:**

| Question | Answer |
| --- | --- |
| Does the kit build and run? | Yes, with a software renderer and a virtual display. Screens can be built, driven and photographed without a Mac. |
| Vietnamese input through a real system engine (Unikey, Telex, X11) | Letters were lost. The cause is one line in a dependency and concerns X11 only; with the line fixed, the test sentence was exact. See `facts/gpui-kit.md`. |
| Cursor against direct reading, 15 to 19 | Direct, see ADR 5 |
| PostgreSQL types as text with parameters | Works through `PREPARE` and `EXECUTE` |
| Box between editor lines | Works with the kit's public API, see `facts/gpui-kit.md` |
| Grid with 1,000,000 × 50, without a GPU | 5 to 7 ms to build a frame, the same as with 10,000 rows |
| Can the server tell us what a statement touches? | Yes, see ADR 3 and `proof/` |
| gcloud streaming, paging, exit codes | `facts/gcloud.md`, against a stand-in for the API |

**Still open:**

| Question | Go if | Otherwise | Needs |
| --- | --- | --- | --- |
| Grid, 1,000,000 × 50, on a real GPU | No frame over 33 ms | Own grid on GPUI, or Tauri | the user's Mac |
| Vietnamese on macOS, system and third-party tools, while an agent edits | No lost or doubled character in 200 edits | Tauri | the user's Mac |
| gcloud on a real project, with `--log-http` | Request count known for three typical filters | Lower the budget | the user's project |
| External MCP call edits an open tab | Under 100 ms to paint | Find the slow hop | nothing |
