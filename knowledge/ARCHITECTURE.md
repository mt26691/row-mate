# Architecture

Status: proposal for the Phase 0 gate. No product code exists yet. Facts behind the choices are in `facts/`, hard-to-reverse choices in `adr/`.

## 1. In one paragraph

Tandem is one desktop process. All state that matters lives in a plain Rust value, `Workspace`, on the UI thread. Keystrokes, buttons, MCP calls and finished background work all become commands, and `Workspace::apply` is the only function that changes it. It does no I/O: it returns events for the screen and effects for the runtime. Connectors, the result store and SQLite sit behind the runtime. Row data never passes through `Workspace` or the agent's path unmasked.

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
  gc["connector-gcloud"]
  core["core: Workspace, commands, events"]
  testkit["testkit"]
  desktop --> app & mcp & runtime & store & policy & pg & gc
  app --> runtime & core
  mcp --> runtime & core
  runtime --> capi & core
  store --> core
  policy --> core
  pg --> capi
  gc --> capi
  capi --> core
  testkit --> runtime & policy & core
```

Two changes to the brief's layout:

- **`desktop` is new.** `app` and `mcp` may not know each other or a concrete connector, yet something has to join them. Only `desktop` may depend on everything. It holds no logic.
- **`cli` stands alone.** It forwards messages and must start fast, so it links neither GPUI nor the connectors.

CI reads `cargo metadata` and fails on any edge not in this picture.

## 3. Commands

Every command carries an actor. The brief has two; a third is needed, because finished work also has to change state and `apply` is the only way in.

| Actor | May send |
| --- | --- |
| Human | everything except the System commands |
| Agent | `OpenTab`, `EditTab`, `RunTab`, `CancelRun` for its own runs, `SetResultView`, `Annotate`, `Reveal` |
| System | `RunClassified`, `RunProgress`, `RunFinished`, `TxFinished`, `TimerFired`, `SourceChanged`, `ClientSeen`, `ResultEvicted` |

Human only, on top of the brief's list: `SetAgentMode`, `SetFollow`, `SetComposing`, `SelectionChanged`, `HandOver`, `CloseTab`, `UndoAgentEdit`.

```rust
pub enum Actor { Human, Agent { client: ClientId, label: String }, System }

pub struct Envelope { pub id: CommandId, pub actor: Actor, pub at: Timestamp, pub command: Command }

pub struct Applied { pub reply: Reply, pub events: Vec<Event>, pub effects: Vec<Effect> }

impl Workspace {
    pub fn apply(&mut self, env: Envelope, gate: &dyn PolicyGate) -> Result<Applied, Rejection>;
}

pub trait PolicyGate {
    fn check(&self, actor: &Actor, source: &SourcePolicy, class: &StatementFacts) -> Verdict;
}
pub enum Verdict { Allow, Ask(Vec<Concern>), Deny(Code) }
```

Rules:

- `core` checks who may send what. The MCP crate does not repeat the check and cannot skip it.
- Time comes from `Envelope::at`. `core` never reads a clock, so tests control it.
- `apply` finishes in well under a millisecond. Parsing, sorting and anything that grows with data is an effect.
- A rejection changes nothing.

## 4. Threads

| Where | What runs there | Talks through |
| --- | --- | --- |
| UI thread | GPUI, `Workspace`, `apply` | direct calls |
| tokio, 2 to 4 workers | MCP server, PostgreSQL, gcloud, timers | bounded channel of envelopes, 256 |
| Blocking pool | decoding to Arrow, sort and filter, parsing | tasks with cancellation |
| One SQLite thread | all writes and history search | queue |

After each `apply`, the UI thread publishes an immutable `Snapshot`. Unchanged tabs are shared, not copied. MCP reads use the snapshot and never wait for the UI thread. Rows go from the connector straight to the result store; the UI only receives progress, at most 30 times a second.

A full envelope channel slows the agent, never the human. Human commands do not use it.

## 5. Text: who owns it

The editor component owns what is on screen, and `Workspace` owns what counts. See [ADR 2](adr/0002-text-ownership.md).

**Human typing.** The editor changes its text and emits the edits. `app` turns them into `EditTab { actor: Human }` in the same frame. GPUI delivers that event before any other update runs, so no agent edit can land in between.

**Agent edit.** `apply` decides, then `app` calls `replace_ranges`. The editor echoes an event, which `app` recognises by order and drops. In debug builds both texts are compared after every change.

**Composition.** While Telex or VNI composition is open, the editor emits nothing and an outside edit would break it. `app` sends `SetComposing`, and `core` turns every agent edit for that tab into a proposal until it closes.

How an agent edit is decided, in order:

1. Agents are paused: reject, `paused_by_human`.
2. The tab is composing, or the human edited it within 1.5 seconds: store a proposal.
3. `base_revision` is current: apply.
4. It is older: move the edit through each later revision. If a later change touched the same lines, reject with `conflict`, the current text and revision. Otherwise apply.

Each tab keeps its last 200 revisions as shared ropes. Anything older is a conflict. Proposals are moved along with the human's typing in the same way and are marked outdated when they no longer fit.

**Undo.** `⌘Z` stays with the editor and walks back in order. The Undo button on an agent edit sends `UndoAgentEdit`, which reverses that edit alone and is refused if later typing overlaps it.

## 6. Runs

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> checking
  checking --> running: allowed
  checking --> awaiting_approval: needs the human
  checking --> failed: not allowed or invalid
  awaiting_approval --> running: approved
  awaiting_approval --> rejected: rejected
  awaiting_approval --> cancelled: text, source or parameters changed
  running --> streaming: first rows
  streaming --> succeeded
  running --> succeeded
  running --> failed
  streaming --> failed
  running --> cancelled
  streaming --> cancelled
  running --> awaiting_commit: write in a transaction
  awaiting_commit --> committed
  awaiting_commit --> rolled_back: human, or 120 seconds
  awaiting_commit --> commit_unknown: connection lost during commit
```

Two states are added to the brief:

- **`checking`.** Classifying a statement may need the catalog, which may need the network, so it cannot happen inside `apply`. The text is frozen when the run is created; the check, the approval and the execution all use that copy.
- **`commit_unknown`.** If the connection drops after `COMMIT` is sent, nobody knows the outcome. The app says so and never guesses.

An approval stores a hash of text, source and parameters, and `apply` compares it again when the run starts.

`FinishTransaction` and the 120 second timer race for the same state, and the UI thread settles it: the first wins. The server also gets `idle_in_transaction_session_timeout` of 130 seconds in case the app hangs. If the app dies, PostgreSQL rolls back.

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
  RT->>UI: RunClassified: write
  UI-->>MCP: awaiting_approval, run_42
  MCP-->>Agent: awaiting_approval, run_42
  Note over UI: approval card, no focus taken
  UI->>RT: human approved: start write
  RT->>DB: BEGIN, statement
  DB-->>RT: 37 rows
  RT->>UI: awaiting_commit, 120 s timer
  UI->>RT: human committed
  RT->>DB: COMMIT
  Agent->>MCP: query_status(run_42)
  MCP-->>Agent: committed, 37 rows
```

## 7. Connector contract

The brief's trait stays, with `classify` split from policy. A connector reports facts; `policy` decides.

```rust
pub struct StatementFacts {
    pub class: StatementClass,          // Read, Write, Ddl, Session, Transaction, Unknown
    pub relations: Vec<RelationRef>,
    pub columns: Vec<ColumnUse>,        // which column, and whether plain, in a predicate or in an expression
    pub functions: Vec<FunctionRef>,    // with volatility
    pub can_roll_back: bool,
    pub missing_where: bool,
}

async fn classify(&self, text: &str, catalog: &CatalogView) -> Result<StatementFacts, ClassifyError>;
```

- `Unknown` is never a read. New syntax therefore asks for approval instead of slipping through.
- The UI reads `Capabilities` and never asks which connector it has.
- The Google Cloud connector always reports `Read`, one request cost, and field paths as columns, so masking works the same way.

## 8. PostgreSQL connector

**Sessions.** One for each of the human's SQL tabs, opened on first run, so `SET` and temporary tables behave as they do in DataGrip. For the agent, up to two read sessions and one write session. One for the catalog. All set `application_name`. A write waiting for commit would otherwise block the agent's reads for two minutes. See [ADR 6](adr/0006-sessions.md).

**Reading.** See [ADR 5](adr/0005-reading-rows.md).

1. Prepare the statement to learn types and origin columns.
2. Open a transaction. For the agent: `READ ONLY`, local timeouts, then `SELECT 1`.
3. `DECLARE` a cursor with text parameters, then `FETCH 500` as simple queries. Every type arrives as text.
4. Convert numbers, booleans, dates and timestamps to Arrow columns. Keep everything else as text with its type name.
5. At the row limit, keep the cursor for 60 seconds, then close it and mark the result partial.

`SHOW` and `EXPLAIN` cannot use a cursor and run directly. The runtime also enforces a deadline for the whole run, because the server's timeout counts each `FETCH` on its own and the agent can switch it off. At the deadline it sends a cancel request, and after 5 more seconds it drops the connection.

**Cost to accept or reject at the gate:** a cursor disables parallel query. A large aggregate took 2.6 times as long in our test.

**Writing.** The row estimate comes from plain `EXPLAIN`, from the node below the top one. The before and after sample in the approval design is possible only for an `UPDATE` or `DELETE` on one table with a primary key: read up to 50 matching rows first, run the exact statement, then read the same keys again. In all other cases the card shows the row count only.

**Catalog.** Loaded by schema on first use, kept in memory for search, and refreshed for the objects a DDL statement touched.

## 9. Google Cloud connector

- Each read is one `gcloud` process with an argument array, a cleaned environment and its own process group, so cancel ends its children too.
- The JSON array is parsed as it arrives. Entries appear after the first page.
- The exit code decides success. `[]` with a failed exit is an error, not an empty result.
- **Request budget.** Reserve one request per 1,000 entries asked for. The real number can be higher and is not visible from outside, so a quota error empties the budget until the next minute. Follow mode at 5 seconds uses 12 a minute per tab, so at most two tabs may follow per project.
- Paging and follow mode share one rule: ask by time with an overlap, drop duplicates by log name, timestamp and `insertId`. If a full page shares one timestamp, ask again with a higher limit at that timestamp.

## 10. Results

- `runtime` owns the store: Arrow batches, 512 MB, least recently viewed evicted first, pinned results kept.
- Sorting and filtering produce a list of row numbers on the blocking pool. Data is never moved.
- There are two readers. `HumanResults` returns full values. `AgentResults` returns masked ones and marks them untrusted. `desktop` gives the `mcp` crate only the second, so unmasked rows are out of its reach by type.

## 11. What is stored on disk

SQLite, in the user's data folder, readable only by the user: sources without secrets, tabs and their text, run history, saved queries, notes, pivot rules, layout, clients with a hash of their token, audit log. Secrets go to the OS keychain. Results are never written.

- Tab text is saved 500 ms after the last change. After a crash, open runs are marked as lost and waiting approvals are gone.
- A note on a row needs to find that row again after a rerun. If the result comes from one table and includes its primary key, the note stores the key. Otherwise it belongs to that run only, and the app says so.

## 12. Performance

| Target | What protects it |
| --- | --- |
| Key to paint under 16 ms | No channel, lock or I/O between key and paint. `apply` for typing touches one tab. |
| 60 fps at 1,000,000 × 50 | Only visible cells are formatted. Arrow gives constant-time access. |
| Cold start under 1 s | Window first. Sources connect, MCP starts and history loads afterwards. |
| `tab_open` visible in 100 ms | One hop from MCP to the UI thread, one frame to paint |
| First rows within 50 ms | First batch is published at once, later ones are grouped |

## 13. When things fail

| Failure | Behaviour |
| --- | --- |
| Network drops during a read | Rows so far stay, marked partial. The session is replaced on the next run. |
| Network drops during commit | `commit_unknown` |
| The app crashes | PostgreSQL rolls back. Tabs return as of the last save. |
| A connector panics | Caught at the task boundary. The run fails and the app stays up. |
| MCP port is taken | The app starts without MCP and says which port and how to change it |
| SQLite cannot be written | Work continues, a banner says history and audit are not being saved, and **agent runs stop**, because they must be audited |

## 14. Not proven yet

Phase 0 spikes, each thrown away afterwards. The first three need the user's Mac.

| Spike | Go if | Otherwise |
| --- | --- | --- |
| Grid, 1,000,000 × 50 | No frame over 33 ms | Own grid on GPUI, or Tauri |
| Telex and VNI, system and third-party tools, while an agent edits | No lost or doubled character in 200 edits | Tauri |
| gcloud on a real project, with `--log-http` | Request count known for three typical filters | Lower the budget |
| Box between editor lines | Possible without forking the kit | Dock it under the editor, as `DESIGN.md` describes |
| External MCP call edits an open tab | Under 100 ms to paint | Find the slow hop |
| PostgreSQL types as text, 15 to 19 | Every type in the test list shows correctly | Binary decoding for the failing ones |
| Cursor against direct reading, on real queries | The user accepts the cost | Direct reading for human runs |
