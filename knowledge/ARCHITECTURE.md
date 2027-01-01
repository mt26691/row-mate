# Architecture

Status: proposal, reviewed independently on 2027-01-01. No product code exists yet. Facts behind the choices are in `facts/`, hard-to-reverse choices in `adr/`.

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
  gc["connector-gcloud"]
  core["core: Workspace, commands, events"]
  testkit["testkit"]
  desktop --> app & mcp & runtime & store & policy & pg & gc
  app --> runtime & core
  mcp --> runtime & core
  runtime --> capi & policy & core
  store --> core
  policy --> core
  pg --> capi
  gc --> capi
  capi --> core
  testkit --> runtime & policy & capi & core
```

Two changes to the brief's layout:

- **`desktop` is new.** `app` and `mcp` may not know each other or a concrete connector, yet something has to join them. Only `desktop` may depend on everything. It holds no logic.
- **`cli` stands alone.** It forwards messages and must start fast, so it links neither GPUI nor the connectors.

A check over `cargo metadata` fails on any edge not in this picture. It runs locally before every merge, since there is no CI yet. Any crate may use `testkit` in its tests.

## 3. Commands

Every command carries an actor. The brief has two; a third is needed, because finished work also has to change state and `apply` is the only way in.

| Actor | May send |
| --- | --- |
| Human | everything except the System commands |
| Agent | `OpenTab`, `EditTab`, `SetParameters`, `RunTab`, `CancelRun` for its own runs, `SetResultView`, `Annotate`, `Reveal` |
| System | `RunClassified`, `RunProgress`, `RunFinished`, `TxFinished`, `TimerFired`, `SourceChanged`, `ClientSeen`, `ClientRevoked`, `ResultEvicted` |

Human only, on top of the brief's list: `SetAgentMode`, `SetFollow`, `SetComposing`, `SelectionChanged`, `HandOver`, `SetTabSource`, `SetTimeRange`, `RenameTab`, `CloseTab`, `ReopenTab`, `LoadMore`, `RunMany`, `UndoAgentEdit`, `RestoreVersion`.

```rust
pub enum Actor { Human, Agent { client: ClientId, label: String }, System }

pub struct Envelope {
    pub id: CommandId,
    pub actor: Actor,
    pub at: Timestamp,
    pub request_key: Option<RequestKey>,   // agents only: the same key returns the first reply
    pub command: Command,
}

// Both the revision and the range are what the sender saw.
RunTab { tab: TabId, revision: Revision, range: Option<TextRange>, limits: RunLimits, reason: Option<String> }

pub struct Applied { pub reply: Reply, pub events: Vec<Event>, pub effects: Vec<Effect> }

impl Workspace {
    pub fn apply(&mut self, env: Envelope, gate: &dyn PolicyGate) -> Result<Applied, Rejection>;
}

pub trait PolicyGate {
    fn check(&self, actor: &Actor, source: &SourcePolicy, facts: &StatementFacts) -> Verdict;
}
pub enum Verdict {
    Allow(MaskPlan),
    Ask { concerns: Vec<Concern>, masks: MaskPlan },
    Deny(Code, Reason),
}
```

Rules:

- `core` checks who may send what. Nobody else repeats the check, and nobody can skip it.
- `RunTab` with an old revision is refused, for both actors. An agent gets `conflict`, a human "The text just changed. Press again."
- A `request_key` is reserved by `apply` before anything else, so two retries that arrive together cannot both start. The same key with different arguments is an error.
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

After each `apply`, the UI thread publishes an immutable `Snapshot`. Unchanged tabs are shared, not copied. Agent reads use the snapshot, through `AgentView` (section 10), and never wait for the UI thread. Rows go from the connector straight to the result store; the UI only receives progress, at most 30 times a second.

A full envelope channel slows the agent, never the human. Human commands do not use it.

## 5. Text: who owns it

The editor component owns what is on screen, and `Workspace` owns what counts. See [ADR 2](adr/0002-text-ownership.md).

**One rule for both directions:** whenever the editor reports a change, `app` compares its text with the workspace's. Equal means it was our own edit coming back, and nothing happens. Different means the human typed: `app` takes the smallest difference and sends it as `EditTab { actor: Human }` in the same frame. GPUI delivers the report before any other update runs, so no agent edit can land in between. The texts are compared again at every run, also in release builds.

Comparing is fast enough, a few hundred microseconds for 50,000 lines, and it is needed: after a composition the editor reports one edit that replaces the whole document, which would otherwise conflict with everything.

**Agent edit.** `apply` decides, then `app` calls `replace_ranges`.

**Composition.** While Telex or VNI composition is open, the editor reports nothing, and an outside edit would break it. `app` watches `is_composing()` on every notification from the editor, not only on edits, because a cancelled composition produces none. It sends `SetComposing`, and `core` turns every agent edit for that tab into a proposal until composition ends.

How an agent edit is decided, in order:

1. Agents are paused: reject, `paused_by_human`.
2. The tab is composing, or the human edited it within 1.5 seconds: store a proposal.
3. `base_revision` is current: apply.
4. It is older: move the edit through each later revision. If a later change touched the same lines, reject with `conflict`, the current text and revision. Otherwise apply.

Each tab keeps the revisions of the last 30 minutes, at most 10,000, as shared ropes. Anything older is a conflict. Proposals are moved along with the human's typing in the same way and are marked outdated when they no longer fit. What became of a proposal (accepted, rejected, outdated) is part of the tab, so the agent can read it.

**Undo.** `⌘Z` stays with the editor and walks back in order. The Undo button on an agent edit sends `UndoAgentEdit`, which reverses that edit alone and is refused if later typing overlaps it.

## 6. Runs

```mermaid
stateDiagram-v2
  [*] --> queued
  queued --> checking
  checking --> running: allowed
  checking --> awaiting_approval: needs the human
  checking --> failed: not allowed or invalid
  awaiting_approval --> queued_write: approved
  awaiting_approval --> rejected
  queued_write --> running: session free
  running --> streaming: first rows
  streaming --> succeeded
  running --> succeeded
  running --> awaiting_commit: write in a transaction
  awaiting_commit --> committing: human
  awaiting_commit --> rolled_back: human, 120 seconds, or connection lost
  committing --> committed
  committing --> failed: refused at commit
  committing --> commit_unknown: no answer
  commit_unknown --> committed: server says so
  commit_unknown --> rolled_back: server says so
```

Left out of the picture, because it is true everywhere: any state before `awaiting_commit` can become `cancelled`, `running` and `streaming` can become `failed`, and after a crash an unfinished run is `lost`. `cancelled` carries a reason: by the human, by the agent, paused, text or values or source changed, expired after 30 minutes, mode lowered, client revoked, tab closed.

States added to the brief, and why:

- **`checking`.** Classifying needs the catalog, which may need the network, so it cannot happen inside `apply`. The text is frozen when the run is created; the check, the approval and the execution all use that copy. If the tab's text changes while an agent run is being checked, the run is cancelled, so no card appears for text that is gone.
- **`queued_write`.** One agent write per source is open at a time. An approved one may have to wait, and says what for.
- **`committing`.** Once `COMMIT` is on its way, neither the timer nor a button can change anything.
- **`commit_unknown`.** If the connection drops after `COMMIT` was sent, the app reconnects and asks the server with `pg_xact_status`. It never guesses and never commits again.
- **`lost`.** The app ended while the run was open. Reads are gone, and open transactions were rolled back by PostgreSQL. A statement with automatic commit may still have finished on the server, so its outcome is unknown and shown that way.

**The human's own runs** take the same path, with two differences. The check needs only the grammar, never the catalog or the network, so `⌘↩` does not wait for either. And `awaiting_approval` is then the question from RUN-5, asked and answered by the same person. What the grammar cannot tell to be a read, such as `SELECT my_function()`, counts as a possible write.

An approval stores a hash of text, parameter values and source, and `apply` compares it again when the run starts.

`FinishTransaction` and the 120 second timer race for the same state, and the UI thread settles it: whichever arrives first moves the run out of `awaiting_commit`, and the other is refused. The server also gets `idle_in_transaction_session_timeout` of 130 seconds in case the app hangs. After a laptop sleeps longer than that, the run is shown as rolled back.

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
  RT->>DB: BEGIN, statement
  DB-->>RT: 37 rows
  RT->>UI: awaiting_commit, 120 s timer
  UI->>RT: human committed, state committing
  RT->>DB: transaction id, then COMMIT
  DB-->>RT: done
  RT->>UI: committed
  Agent->>MCP: query_status(run_42)
  MCP-->>Agent: committed, 37 rows
```

## 7. Connector contract

The brief's trait stays, with `classify` split from policy. A connector reports facts; `policy` decides.

```rust
pub struct StatementFacts {
    pub class: StatementClass,           // Read, Write, Ddl, Session, Transaction, Unknown
    pub unknown: Vec<UnknownPart>,       // syntax, function, operator, cast, relation: what we could not vouch for
    pub relations: Vec<RelationRef>,     // with the version the check relied on
    pub outputs: Vec<OutputColumn>,      // one per result column: name and Origin (Column, Computed, Unknown)
    pub other_uses: Vec<ColumnUse>,      // columns used anywhere but as a plain output
    pub undo: Undo,                      // Yes, No, CannotTell
    pub side_effects: Vec<SideEffect>,   // cascades and triggers
    pub missing_where: bool,
}

async fn classify(&self, text: &str, catalog: &CatalogView) -> Result<StatementFacts, ClassifyError>;
```

- `policy` turns facts into a `Verdict`. Its `MaskPlan` says per output position what the agent may see.
- Anything in `unknown` means the statement is not a read. New syntax therefore asks or is refused instead of slipping through.
- The UI reads `Capabilities` and never asks which connector it has.
- The Google Cloud connector always reports `Read`, one request cost, and field paths as columns, so masking works the same way.

## 8. PostgreSQL connector

**Sessions.** One for each of the human's SQL tabs, opened on first run, so `SET` and temporary tables behave as they do in DataGrip. For the agent, up to two read sessions and one write session. One for the catalog. All set `application_name`. A write waiting for commit would otherwise block the agent's reads for two minutes. See [ADR 6](adr/0006-sessions.md).

**Reading.** See [ADR 5](adr/0005-reading-rows.md). Every statement is prepared first, which gives types and origin columns and makes the server confirm that it is a single one.

| | Human | Agent |
| --- | --- | --- |
| Rows | Direct, as text, paused at the row limit | `DECLARE … CURSOR`, `FETCH 500`, as text |
| Transaction | None for a read, see writes below | `READ ONLY`, local timeouts, then `SELECT 1` |
| Load more | Goes on reading for 60 seconds | Next `FETCH` for 60 seconds |
| Afterwards | Cancelled, result marked partial | Cursor closed, result marked partial |

Numbers, booleans, dates and timestamps become Arrow columns. Everything else stays text with its type name. A batch ends at 500 rows or 4 MB, whichever comes first. A result that reaches the memory cap stops there and says so.

**Parameters.** `:order_id` and `$1` are found with the SQL grammar, not with a search, so `'12:30'::time` has none. The connector rewrites names to `$1`, `$2` and keeps a map for error positions. Values are bound, never pasted into the text. Classification and the approval hash use the rewritten text and the values.

For an agent, `SHOW` and `EXPLAIN` cannot use a cursor and run through the extended protocol. For agent runs the runtime also enforces a deadline for the whole run, because the server's timeout counts each `FETCH` on its own, and because a function we trusted by mistake could switch it off. At the deadline it sends a cancel request, and after 5 more seconds it drops the connection.

**Writing.** The same path serves both actors:

1. The estimate comes from plain `EXPLAIN` in a read-only transaction, from the node below the top one.
2. The statement runs in a transaction. Rows from `RETURNING` are read to the end, as text.
3. Affected rows, cascades and triggers are shown. The before and after sample is possible only for an `UPDATE` or `DELETE` on one table with a primary key: up to 50 matching rows are read first, and the same keys again afterwards, inside a savepoint. Otherwise the card shows the count only.
4. Before `COMMIT`, `SET CONSTRAINTS ALL IMMEDIATE` and the transaction id. See `SECURITY.md` for what goes wrong without them.

What differs is who decides. An agent write always waits for approval and then for the commit. The human's own writes commit automatically, except on production or when the tab is set to manual commit: then the transaction stays open, without a time limit, until they end it. What the app asks the human before a dangerous statement is in RUN-5.

**Catalog.** Loaded by schema on first use, kept in memory for search, and refreshed for the objects a DDL statement touched.

## 9. Google Cloud connector

- Each read is one `gcloud` process with an argument array, a cleaned environment and its own process group, so cancel ends its children too.
- The JSON array is parsed as it arrives. Entries appear after the first page.
- The exit code decides success. `[]` with a failed exit is an error, not an empty result.
- **Request budget.** Reserve one request per 1,000 entries asked for. The real number can be higher and is not visible from outside, so a quota error empties the budget until the next minute. Follow mode at 5 seconds uses 12 a minute per tab, so at most two tabs may follow per project.
- Paging and follow mode share one rule: ask by time with an overlap, drop duplicates by log name, timestamp and `insertId`. If a full page shares one timestamp, ask again with a higher limit at that timestamp.

## 10. Results, and the agent's door

- `runtime` owns the store: Arrow batches, 512 MB, least recently viewed evicted first, pinned results kept.
- Sorting and filtering produce a list of row numbers on the blocking pool. Data is never moved.
- The interface reads results through `HumanResults`, which returns full values.
- **`AgentView` is the only thing the `mcp` crate receives.** Every agent call goes through it: reads of tabs, schema and results as well as commands. It checks the client, the pause, the source's mode, applies the `MaskPlan`, limits the size, writes the audit entry, and marks data as untrusted. Selected cells, visible rows, errors and parameter values in `workspace_context` take the same path as results.

The masking engine itself is in `policy`, as plain functions over columns, so it can be tested without a database.

## 11. What is stored on disk

SQLite, in the user's data folder, readable only by the user: sources without secrets, tabs and their text, run history, saved queries, notes, pivot rules, layout, clients with a hash of their token, audit log. Secrets go to the OS keychain. Results are never written.

- Tab text is saved 500 ms after the last change. After a crash, open runs are `lost` and waiting approvals are gone.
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
| Network drops during commit | `commit_unknown`, then the server is asked |
| The app crashes | Open transactions are rolled back. A statement with automatic commit may still finish. Tabs return as of the last save, runs are `lost`. |
| A connector panics | Caught at the task boundary. The run fails and the app stays up. |
| MCP port is taken | The app starts without MCP and says which port and how to change it |
| SQLite cannot be written | Work continues, a banner says so, and **agents stop**, because every call must be audited |

## 14. Spikes

Phase 0 checks, each thrown away afterwards.

**Done here, on Linux:**

| Question | Answer |
| --- | --- |
| Does the kit build and run? | Yes, with a software renderer and a virtual display. Screens can be built, driven and photographed without a Mac. |
| Vietnamese input through a real system engine (Unikey, Telex, X11) | Letters were lost. The cause is one line in a dependency and concerns X11 only; with the line fixed, the test sentence was exact. See `facts/gpui-kit.md`. |
| Cursor against direct reading, 15 to 19 | Direct, see ADR 5 |
| PostgreSQL types as text with parameters | Works through `PREPARE` and `EXECUTE` |
| Grid with 1,000,000 × 50, without a GPU | 5 to 7 ms to build a frame, the same as with 10,000 rows |
| gcloud streaming, paging, exit codes | `facts/gcloud.md`, against a stand-in for the API |

**Still open:**

| Question | Go if | Otherwise | Needs |
| --- | --- | --- | --- |
| Grid, 1,000,000 × 50, on a real GPU | No frame over 33 ms | Own grid on GPUI, or Tauri | the user's Mac |
| Vietnamese on macOS, system and third-party tools, while an agent edits | No lost or doubled character in 200 edits | Tauri | the user's Mac |
| gcloud on a real project, with `--log-http` | Request count known for three typical filters | Lower the budget | the user's project |
| Box between editor lines | Possible without forking the kit | Dock it under the editor, as `DESIGN.md` describes | nothing |
| External MCP call edits an open tab | Under 100 ms to paint | Find the slow hop | nothing |
