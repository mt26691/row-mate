# Tasks

The plan from which Tandem is built. The technical lead owns this file, the main session updates the statuses. Ids never change, also when a task moves to another slice.

**Find your task:** T1xx is in slice S1, T2xx in S2, and so on. T20xx is in G1, T21xx in B1, and T22xx in L1 and L2. Read [what holds for every task](#what-holds-for-every-task) once, then only your task, its feature in `FEATURES.md` and what `CRATES.md` lists for your crate.

## Slices

A slice is finished and on `main` before the next one starts. Only what a slice names as built beside another one may start earlier. The dates only divide the time that is left. They are checkpoints, not estimates. On 01-02 the user put logs in the place of BigQuery. Work is also slower than the first dates said, so S7 to S12 have none any more.

| Slice | What a person can do afterwards | Features | On `main` by (UTC) | Status |
| --- | --- | --- | --- | --- |
| [S0](#s0-the-workshop) | Nothing yet. Engineers can build, check and photograph. | none, removes risks | 01-01 15:00 | `done` |
| [S1](#s1-ask-a-database-a-question) | Connect, run a statement, scroll the rows, cancel | SRC-1, EDIT-3, EDIT-5, RUN-1, RUN-2, GRID-1 | 01-01 22:00 | `done` |
| [S2](#s2-tabs-that-survive-and-a-schema-to-browse) | Work in many tabs that survive a crash, browse tables, group sources | TAB-1, TAB-2, SCH-1, SCH-3, SRC-2, SRC-8, APP-1, APP-5, the colours of EDIT-1 | 01-02 02:30 | `doing` |
| [S3](#s3-claude-code-sees-what-i-see) | Connect Claude Code and ask it about what is on screen | AGT-1, AGT-2, AGT-3, AGT-4, AGT-5, AGT-12, SAFE-1, SAFE-2 | 01-02 23:00 | `todo` |
| | **Half of the time is gone at 01-03 02:15. See [if time runs out](#if-time-runs-out).** | | | |
| [G1](#g1-the-databases-of-a-google-cloud-project) | Pick a Google Cloud project, tick its AlloyDB and Cloud SQL databases, have them as sources | GCP-1 to GCP-6 | 01-03 08:00 | `todo` |
| [L1](#l1-ask-google-cloud-logging) | Write a filter, choose a range, read the entries and go back in time | LOG-1, LOG-2, LOG-3, LOG-5, LOG-9, LOG-10, the zone of APP-4 | 01-03 16:00 | `todo` |
| [L2](#l2-from-one-entry-to-the-next-filter) | See when it happened, filter from a field, follow a trace, show entries to the agent. **Can be left out whole.** | LOG-4, LOG-6 without pivots, LOG-5 for agents | 01-03 20:00 | `todo` |
| [S4](#s4-the-agent-works-in-my-tabs) | Let the agent open and edit tabs beside them | AGT-5, AGT-6, AGT-7, AGT-8, AGT-13, TAB-4, EDIT-6 | 01-04 02:00 | `todo` |
| [S5](#s5-the-agent-reads-on-its-own) | Let the agent run its own reads, also on production | AGT-9, SRC-4, SRC-6, SAFE-4 | 01-04 07:30 | `todo` |
| [S6](#s6-a-morning-of-reading) | Work for a morning without missing DataGrip at every step | EDIT-2, EDIT-4, GRID-2, GRID-4, GRID-5, LIB-1 | 01-04 13:00, and only if S5 is on `main` by 08:00 | `todo` |
| | The last four hours: all proofs, a release build, the pull request. No new slice starts after 01-04 08:00. | | 01-04 17:00 | |
| [S7](#s7-write-without-fear) | Change data, with a transaction they control | SRC-3, RUN-4, RUN-5, RUN-6, RUN-7 | later | `todo` |
| [S8](#s8-the-agent-asks-i-decide) | Approve, commit or refuse what the agent wants to write. **Phase 2 gate.** | APR-1 to APR-6 | later | `todo` |
| [S9](#s9-find-keep-take-away) | Keep queries and results, export, explain. **Phase 1 gate.** | GRID-3, GRID-7, GRID-8, LIB-2, PLAN-1, APP-2 | later | `todo` |
| [S10](#s10-talk-about-results) | Hand things to the agent, take notes, review its day | AGT-10, AGT-11, GRID-10, NOTE-1, SAFE-3 | later | `todo` |
| [S11](#s11-know-the-database) | Look up definitions, follow keys, run scripts | SCH-2, GRID-6, GRID-9, EDIT-1, RUN-3, LIB-3, LIB-4 | later | `todo` |
| [S12](#s12-make-it-yours) | Set it up their way | APP-3, APP-4 without the zone, APP-6, APP-7, APP-8, SRC-5, TAB-3 | later | `todo` |
| [B1](#b1-bigquery-with-the-price-before-the-run) | Ask BigQuery, know the price before, never pay more than agreed | BQ-1 to BQ-11 | when the user asks for it again | `paused` |
| [S14 to S19](#phases-3-and-4-in-outline) | Pivots, more of logs, then the finish | Phases 3 and 4 | later | outline |
| [G2, B2](#phases-3-and-4-in-outline) | Google's proxy without a terminal; parameters and drafts for BigQuery | GCP-7, GCP-8, BQ-12, BQ-13 | later | outline |

**Gates.** The user said on 2027-01-01 to open pull requests and merge without waiting. At the gates after S8 and S9 the main session shows the result and continues.

### Why this order

- **S1 and S2 come first** because the agent needs a workspace: tabs, a catalog and results.
- **The agent comes third, in steps of growing risk:** it sees, it edits, it reads, it asks to write. Each step is useful alone and proves the protection the next one needs. Masking is tried first on results the human loaded, where an error hides too much instead of running something.
- **G1 and L1 were asked for by the user.** L1 took the place of B1 on 01-02. G1 comes first, because logs need its account, its project and its words for Google's refusals. What of L1 has no screen waits for nothing and is built beside S3 and G1.
- **L2 is a slice of its own,** so that L1 is on `main` early. The histogram and the filter from a field are what somebody wants on the second day.
- **No writing before S7, for the human either.** Until then every session starts read-only, and the status bar says "This version only reads". This is a default, not a sandbox. Phase 1 asks for a day of read-only work, and one write path then serves both of you.
- **Moved behind the first agent features:** writing (RUN-3 to RUN-7, SRC-3), saved queries, export, plans, palette, object details, following keys, settings. All are Phase 1.

### If time runs out

- **What fits before 01-04 17:00:** S3, G1, L1, S4 and S5 if nothing goes wrong, L2 with luck. S6 only if everything is on time, and nothing was so far: S2 was due at 02:30 and was still open at 11:00. If the work stays as slow, it is S3, G1, L1 and perhaps S4.
- **What does not fit:** S7 to S12. So nobody writes through Tandem by then, there is no approval, no saved query, no export and no settings, and neither the gate of Phase 1 nor that of Phase 2 is reached.
- **Good places to stop** are after L1 and after S5. After L1, a person reads databases and logs, and the agent sees the databases. After S5 the agent works there too. No write path of ours exists, so none is half built.
- **Cut in this order:** S6, L2, S5. A slice that is not on `main` by 01-04 13:00 stays on its branch.
- A late slice may drop one feature whole, never half: GCP-5 in G1, LOG-4 in L2, GRID-5 in S6, BQ-3 in B1, APR-5 in S8, GRID-7 in S9, AGT-10 in S10. The feature moves to the next slice and its entry points stay hidden. L1 has none to drop: without one of its six nobody can use the rest.
- Never cut: a proof, the review, or a check about writes, masking or typed text.

## What holds for every task

**Done** always includes the following. Tasks do not repeat it. **†** marks a number chosen in this file.

- `scripts/check.sh` passes, and the failure case was tested first.
- Nothing in the interface pretends. What is not built is not shown.
- Interface tasks (marked **UI**): every action works with the keyboard alone; every control has an id, a role and a name; you looked at pictures in both themes at 1440 × 900 and 1240 × 680 beside the design. All screens are drawn. Find yours by feature id in `design/`.

**Who works at once.** At most four engineers, and **at most two that compile `app` or `desktop`**. Two may share `app`, `runtime` or `connector-postgres` if their tasks name different modules. The `→` line in each slice shows the order, `|` means at the same time.

**Types first.** The first task of a slice adds the types it lists, without logic, and is merged before the others start. It is done when the fake connector and the headless `Workspace` compile against them. Names in the architecture are used as they stand there. After that the types are frozen. If you need a change, stop and hand it back.

**Worktrees.** `scripts/worktree.sh T105` creates one from the slice's branch, not from `main`, with its own target folder. **Never point two worktrees at one `CARGO_TARGET_DIR`:** cargo then silently runs the other worktree's code (tried on 2027-01-01 with cargo 1.100.1). Third-party builds are shared through hard links instead.

**Testing, three ways, the same in every slice:**

| What | How | Where |
| --- | --- | --- |
| Logic | Ordinary and property tests. Real servers on ports 5515 to 5519, one throwaway database per test. | each crate |
| One screen | `#[gpui_kit::test]` with a headless `Workspace` and the fake connector | `crates/app/tests/ui/`, **one** test binary, because each one links all of GPUI |
| The whole app | `scripts/prove.sh S3` starts the real binary on a virtual display with its own data folder, drives it through the kit's driver socket, and photographs it with `import` | `crates/desktop/tests/proof/s3.rs` |

Input methods do not pass through the driver. Those tests type with `xdotool` and Unikey.

**A proof task** ends every slice. It is done when:

- each **Check** in `FEATURES.md` of the slice's features, and each [carried check](#carried-checks) that is due, is a test named after its feature, such as `src_1_wrong_password_is_named`;
- everything that involves a server passes on PostgreSQL 15 to 19, and all earlier proofs still pass;
- the release build starts, has no driver in it, and its cold start time is written down;
- the report says what could not be tested here.

Then the `reviewer` runs. The slice goes to `main` when it says merge.

## Still open in the architecture

| # | What is open | Until it is settled | Due |
| --- | --- | --- | --- |
| G8 | System notifications (APP-8). GPUI has them for Linux and macOS (`App::show_system_notification`). On macOS they need the app bundle of APP-9; outside one the call does nothing (source). | The card in the app and a hint at the dock or taskbar | S12, S19 |

## Carried checks

Some checks need something that a later slice builds. They are due there.

| Feature | What is still open | Due in |
| --- | --- | --- |
| Table "What a BigQuery source changes" | Each slice that builds a feature of it does what stands there | S4 to S12 |
| LOG-5 | `result_read`, masked by field and by value | L2 |
| LOG-2, LOG-9, LOG-10 | An agent runs a filter, if the user allows it after L2: its 20 requests, `rate_limited`, `source_unavailable` with the reason | S5 |
| LOG-2 | Names of fields from loaded entries while typing | S6, with EDIT-2 |
| Table "What a log source changes in other features" | Each slice that builds a feature of it does what stands there | S4 to S12 |
| LOG-6 | The button for a pivot | S14 |
| AGT-2, AGT-5 | Revoke and pause during a query | S5 |
| AGT-4 | Mode Read, and Read as default on production | S5 |
| AGT-13 | Twenty `query_status` calls add one line | S5 |
| RUN-1 | The human's run cancels an agent's read in that tab | S5 |
| GRID-1 | Copying a selection equals `psql` | S6 |
| AGT-12, AGT-8 | Parameter values are masked, and a value the human is typing is not replaced | S6 |
| TAB-1, TAB-2 | Parameter values return with a tab | S6 |
| BQ-5, BQ-8 | The history has the bytes that were billed. `STRUCT` and `ARRAY` open in the viewer. | S6 |
| EDIT-6 | Parameters and filters, then search, then notes | S6, S9, S10 |
| RUN-2 | A read that times out in an open transaction keeps the 37 changed rows | S7 |
| SRC-4 | Manual commit on production; "Read-only for me" refuses a write | S7 |
| RUN-1, TAB-1, SRC-2 | Cancelling, closing and removing ask about an open transaction | S7 |
| AGT-4, AGT-9, SRC-6 | Mode "Write, ask"; hostile cases in it; write grants in the role script | S8 |
| SRC-4, AGT-5 | A waiting write is stopped by relabelling and by a pause | S8 |
| SAFE-1 | Columns filled by an approved write are masked | S8 |
| RUN-6, RUN-7 | What the agent is told | S8 |
| GCP-1, GCP-5 | The two entries in the palette | S9 |
| BQ-7, GRID-8 | "All rows" reads the finished job and runs nothing again | S9 |
| TAB-1, AGT-12 | Notes return with a reopened tab, and reach the agent | S10 |
| AGT-8 | A refused undo offers earlier versions | S12 |
| APP-4 | The history, and then the notes, follow the zone | S6, S10 |
| BQ-8 | Switching the time zone | B1 |
| GRID-9 | The parts about logs | S11 |

While B1 is paused, a row that names BQ is due in B1 itself if its slice is on `main` before.

RUN-5 works the other way round: its rule about text the agent changed is already built in S4, because the danger starts there.

## Needs the user

None of these blocks a slice. Until they are done, the app is **not proven on a Mac**, and we say so.

| Task | What is needed | If it fails |
| --- | --- | --- |
| T007 | Run one script on the Mac: frame times of the grid, Vietnamese typing while an agent edits | ADR 1: own grid, or Tauri. Only `app` would be rewritten. |
| T1210 | Mac: VoiceOver, macOS Keychain, cold start, key press to paint, a second monitor, SF fonts | Becomes tasks |
| T113, T312 | One real source and the user's own Claude Code | Becomes tasks |
| T2015 | A project with AlloyDB over the user's usual network, and the free commands of `facts/bigquery.md`. The commands need no Tandem and can run today. | Without a way to the address: G2 moves forward. If the log of `bq` looks different: ADR 8, its fallback, before B1 is built. |
| T2119 | A BigQuery dataset of a few MiB, for less than one cent | Becomes tasks. Until then "not proven against Google". |
| T2221 | A Google Cloud project with logs. Its commands only read, need no Tandem and can run today. | Lower the budget, or other limits of time. If Google refuses what a stand-in took: another way for the filter. |
| S19 | Apple signing certificate | No signed installer |

The questions in `README.md` all have defaults. Number 1 (SSH) could move SRC-7 forward, number 7 (PgBouncer) changes the weight of T705.

## S0 The workshop

Starts when the knowledge is on `main`. `T001 → T002 | T003 | T004 → T007`, with T005 at any time, also beside S1

**T001 · The workspace builds with its twelve crates** · `done`
all crates · serves everything
- **Done when:** a fresh clone builds with `--locked`. Packages are called `tandem-*`. Every outside version is exact and stands once, in the root. After a full build, building one crate alone compiles no outside crate again. An `unwrap` outside tests and an `unsafe` without a reason both fail. The size of the target folder is written here.
- **Careful:** pins are `gpui-kit` 1.2.0, `tokio-postgres` 0.7.19, `pg_query` 18.1.0, `rmcp` 3.17.1, `arrow` 60.3.0, `rusqlite` 0.44.0, `keyring` 4.2.0, Rust 1.100.1. Cut debug information of dependencies: the spike's target folder took 11 GB and 40 GB are free. The app's binary must not be called `Tandem`, since it would overwrite `tandem` from `cli` on a Mac.
- **Measured** on Linux, 4 cores, downloads not counted:

  | In this order, in one target folder | Time | Size of `target` |
  | --- | --- | --- |
  | `cargo build --workspace` | 171 s | 3.0 GB |
  | `cargo test --workspace` | + 50 s | 3.6 GB |
  | `cargo clippy --workspace --all-targets` | + 69 s | 4.1 GB |

  No code uses the libraries yet. A debug binary that links all of them has 210 MB, so each interface test binary adds about that much.
- **One crate alone:** `cargo build-one tandem-core`, also `test-one` and `clippy-one`, from `.cargo/config.toml`. Plain `cargo build -p` compiles dozens of outside crates again (70 for `app`, 77 s), because cargo then chooses other features. Doing that for every crate adds 2.7 GB.

**T002 · One command checks everything** · `done`
`scripts/check.sh`, `testkit` · removes the risk of having no CI · after T001
- **Done when:** it runs format, clippy with warnings as errors, tests, licences and the dependency graph, prints the time of each, and stops with a clear line for each planted fault: bad format, a warning, a failing test, a GPL crate, an edge from `app` to `mcp`, and the driver among the default features.
- **Careful:** MPL-2.0 is allowed.
- **Notes:** the graph check is `crates/testkit/tests/dependencies.rs`. It reads the picture in `ARCHITECTURE.md` itself, so a new edge needs only a change there. Without network the advisories are skipped, the last line says `INCOMPLETE`, and the exit code is 2. `crates/testkit/tests/sources.rs` finds what cargo says nothing about: an `#[ignore]` that nothing starts, a `.rs` file that no `mod` names, a version outside the workspace's `Cargo.toml`, a colour outside the theme. A test that only a person can start goes into its `BY_HAND`. Clippy also reads the code behind `driver` of `desktop`, in the step `proofs`. A full run takes about 20 seconds in a warm worktree and 6 when nothing changed.

**T003 · An engineer gets a warm worktree with one command** · `done`
`scripts/worktree.sh` · removes the risk of testing the wrong code · after T001
- **Done when:** two worktrees with a different `core` each run their own code. The first build in a new one compiles only our crates and adds less than 2 GB†. Removing it frees the space.
- **Use:** `scripts/worktree.sh T105` makes `../wt/T105` on branch `s1/T105`, from the branch of the main checkout or the one you name. `scripts/worktree.sh rm T105` removes folder and branch. It refuses while something is not committed, or a commit is in no other branch. That includes commits that were cherry-picked or squashed, because git sees those as new ones.
- **The seed** in `../wt/.seed` holds the outside crates only, 4.0 GB once. The script compiles what is missing by itself when `Cargo.lock`, a `Cargo.toml`, `.cargo/`, the toolchain or its own list of commands changed. Other runs wait for it. To do that before engineers need it: `scripts/worktree.sh seed`.
- **Measured** on Linux, 4 cores shared with other builds:

  | What | Time | Disk |
  | --- | --- | --- |
  | The first seed | 585 s at a load of 8 | 4.0 GB |
  | The seed again, when no outside crate changed | 2 s | 0 |
  | A new worktree | 2 s | + 0.4 GB |
  | Build, test and clippy of the whole workspace in it | 3 s, no outside crate | + 0.1 GB |
  | The same with a debug app that links GPUI, SQLite and `pg_query` | 7 s, no outside crate | + 0.3 GB |

- **Careful:** do not copy a target folder with `cp -al` alone, as this task first said. Cargo and build scripts write into files that exist, so a build in one worktree changes the others. Only `.rlib` and `.rmeta` are linked, because rustc writes them under another name and renames. The rest is copied.
- **Not warm:** release builds. For a command that is used often, add a line to `compile` in the script.

**T004 · An empty window is tested, driven and photographed** · `done` · **UI**
`app`, `desktop`, `scripts/prove.sh` · serves every interface feature · after T001
- **Done when:** the window takes its colours from `design/tokens.json`, and changing a token changes the picture. One sample test exists for each of the three ways above. The proof fails if the release binary contains the driver. A test fails when two commands in one context share a key.
- **Careful:** open windows with `gpui_kit::open_window`. One registry of commands with names and keys, and one strings module, both with a file per screen, so that two engineers do not collide.
- **Where things go in `app`:** one file per screen in `shell/` (how it looks), `commands/` (what can be done, with names and keys; add the file to `commands::all`), `strings/` (all its texts) and `tests/ui/`. Colours from `theme::palette(cx)`, sizes and type from `theme::tokens`, never a number that a token has. `build/main.rs` writes them from `tokens.json`: a wrong token stops the build, a missing one is a compile error.
- **A proof:** add `tests/proof/s1.rs` to `desktop` and its name to `main.rs`. Every test is `#[ignore]`, so that a plain `cargo test` compiles it and says it did not run. `App::start` gives an app with its own home; `find`, `drive`, `press` (a real key) and `photograph` do the rest. Pictures are in `target/proof/S1/`.
- **While working:** `scripts/prove.sh S1 --no-release`, about 10 seconds. The full proof builds the release as well, the first time 33 minutes of processor time.
- **Measured:** the release is 51 MB. Its window is there after 0.2 to 0.3 s and the first picture after 0.6 to 0.9 s, with a warm disk, without a GPU, and while other builds ran. `prove.sh` prints both.
- **The log** (`desktop/src/log.rs`) lets in only the crates that its list `KEPT` names. A crate that is not there is silent. Write with `tracing`, never with the kit's `log_err()`: its lines carry a name that is not in the list, and would be lost.
- **Keys:** a command has `while_typing` if it also has to work while a text field inside its context has the focus, as `⌘↩` in the editor does. Without it the kit's field gets the key first. The tests try every command in every place where it has to work.
- **Careful:** controls of the kit bring their own text size, 14 or 16 px. Give them ours. The dark layer behind a dialog has no token; `theme/kit.rs` has the value of the mockups.

**T005 · Spike: an outside call edits an open tab in under 100 ms** · `todo` · **UI**
thrown away · removes a risk of AGT-8 · before T401
- **Done when:** 200 calls over MCP, while `xdotool` types, show the time to paint and lose no character. If 95 % are not under 100 ms, the slow step is named.

**T006 · Spike: what a statement touches can be known before it runs** · `done`
- **Answer:** yes, but not by resolving names ourselves. The server sends its own resolved tree: ADR 3, `proof/`. T303 and T313 port it.

**T007 · The grid and Vietnamese typing are measured on the user's Mac** · `todo` · **UI** · **needs the user**
`app`, examples · GRID-1, EDIT-6 · after T004
- **Done when:** one script prints median, 95th percentile and worst frame for 1,000,000 × 50, and checks 200 agent edits during Telex typing, with the system's input method and a third-party tool. It runs here too. Go: no frame over 33 ms, no character lost.

## S1 Ask a database a question

`T101 → T102 | T104 | T108 | T114 → T103 | T107 | T109 | T110 → T105 | T106 | T116 | T117 → T111 | T112 | T115 → T113`

**T101 · Types for sources, tabs, runs and facts** · `done`
`core`, `connector-api` · all of S1 · after T001
- **`core`:** the ids; `Envelope`, `Actor`, `Applied`, `Rejection`, `Event`, `Effect`; `Source` with `Environment`; `Tab`, `Revision`, `TextRange`; `Run`, `RunState`, `CancelReason`, `RunTarget`, `RunLimits`; `StatementFacts` with all its parts; the commands `AddSource`, `OpenTab`, `EditTab`, `RunTab`, `CancelRun`, `LoadMore`, `RunProgress`, `RunFinished`, `ResultEvicted`.
- **`connector-api`:** `Connector` with connect, run and cancel; `Language`, `Statement`, `StatementSpan`, `QuickLook`; `Capabilities`, `SourceConfig`, `Secret`, `SourceReport`; `ConnectError` with its six causes, `DatabaseError` with a cause for the plain sentence; `ColumnMeta`, `RowBatch`, `RowSink`.
- **Careful:** `StatementFacts` is frozen here already, because T303 starts beside S2.
- **For T102:** `Workspace::apply` rejects everything with `NotBuilt`; remove that variant with the last command. Check positions with `TextRange::fits` first, because `Rope::try_slice` panics behind the end.
- **For T104:** the bracket and the run both use `statement_at`, so the rules about semicolons and empty lines go into `StatementSpan::reach`.
- **For T105:** ask `limit_reached` only when one more row exists. The 60 seconds are the connector's, and it reports how many are left.
- **For T107:** ids come from the sender, and must not repeat after a restart. `app` may not use `connector-api`, so hand on what it needs.
- **For T108:** `fake_connector.rs` and `headless.rs` in `testkit` are stubs.

**T102 · `Workspace` carries sources, tabs and reads** · `done`
`core` · RUN-1, RUN-2, EDIT-3 · after T101
- **Done when:** property tests over random orders of commands show that a rejected command changes nothing and that no run leaves a final state. An agent that sends a human command is rejected. An old revision does not run. Typing into 50,000 lines takes under 1 ms per `apply`.
- **Measured:** worst of 10,000 edits 6 µs, in a debug build 53 µs. Repeat with `cargo test --release -p tandem-core typing`; `scripts/check.sh` skips it. Single edits of several ms do occur on this machine. They are context switches and page faults, and a loop without our code has them too. Replacing all 2.5 MB at once takes 2 ms, in a debug build 50 ms.
- **For T107:** a tab stays blocked until `RunFinished` comes, so send exactly one for every `StartRun`, also if it is cancelled while it waits for a connection. After `EndPause` the run is already over here, and its `RunFinished` is refused with `TooLate`. That is no fault. `DropResult` needs no `ResultEvicted`. `ContinueRun` can meet a run whose time has just ended.
- **For T110:** `AlreadyRunning` also comes while a cancel waits for its answer. An edit that changes nothing keeps the revision and causes no event.
- **For T116:** do not evict a run that is not over. It could not load more.
- **For T401:** overlapping edits are refused with `OutsideText`. They deserve a rejection of their own.
- **For S4 and S5:** who may send what is the table in `senders.rs`. Agents may only open tabs so far, and nobody counts them yet. Cancelling an agent's read when the human runs (RUN-1) belongs in `run_tab`, which now answers `AlreadyRunning`.

**T103 · A connection is tested, and every failure is told apart** · `done`
`connector-postgres`, module `connect` · SRC-1 · after T101, T108
- **Done when:** unknown host, closed port, wrong password, untrusted certificate, unknown database and no free slot give six different errors. The report names time, version, TLS and what the role can read and write.
- **Limits:** 15 s† from the name to the end of the login, and 15 s† more for the test to look around. So a resolver that tries twice for 5 s still ends as an unknown host; one that takes longer, a silent host and a silent server become `Other`, each with its own sentence. A cancel has 10 s†. A network that dropped is noticed after 60 s† if nothing was sent since. Otherwise it takes minutes, so what sends needs a limit of its own.
- **Causes** come from codes and from how far the login got. `Other` with a sentence of ours: another program on the port, a server that hangs up, no TLS although the source demands it, a rule in `pg_hba.conf`, a pooler that refuses the settings. `UntrustedCertificate` means that the right certificate file in the source helps. `BadCertificate` means that none does: expired, not valid yet, for another host, or not the server's own. Both messages are whole explanations, so show them as they are.
- **Clear text:** a server that wants the password in clear text gets it only if the certificate passed `VerifyFull`, or `VerifyAuthority` with the source's own file. Otherwise the human reads that it was not sent and what to change. An MD5 or SCRAM answer goes everywhere, as with `psql`. In `Encrypt`, SCRAM finds out somebody in the middle, if the server supports channel binding.
- **Stricter than `psql`:** a certificate must name the host in its alternative names, and one of X.509 version 1 or for an authority does not pass as a server's. Two ways out, and the message names them: the certificate itself in the source's file, or only the authority checked.
- **What counts as a table:** tables, partitioned tables once, views, materialized views and foreign tables outside the system schemas, if the role may use the schema. One right on one column is enough. On a replica nothing is writable. With 50,000 tables it takes less than 0.5 s.
- **For T105:** `session.rs` has the `Client`, the `Way` for a second connection and the task that reads; `run` answers `Broken` until you write it. `cancel` works and waits until the server closed, so the next statement is safe. Drop a session that runs something only after a cancel: the server computes on without a client. At debug level the driver logs the text of every statement, so keep `tokio_postgres` at info. Notices are dropped in `drive`, never logged.
- **For T107:** `PostgresConnector::new(Places::of_this_machine())`. Call `test` and `connect` inside a tokio runtime. Dropping their future ends everything except a name that the system still looks up, on a thread of its own. So end the runtime with `shutdown_background` or a limit, or closing the app can wait for a name server.
- **For T109:** the message of an error is made for the human and can name host and file: show it, never log it. A schema that does not exist is no error, and the report has no place to say it.
- **For T705:** PgBouncer refuses our settings in its default configuration, in session and in transaction mode, so Tandem does not connect through it and says why. It works with `track_extra_parameters = default_transaction_read_only, search_path`, before PostgreSQL 18 without a schema. Setting them with `SET` instead would reach other clients of the pooler, so a source "Behind a transaction pooler" needs its own answer.
- **Not tested:** macOS, where the authorities come from the keychain; Kerberos; an LDAP server that answers; a pooler other than PgBouncer 1.22.

**T104 · The statement under the cursor is found and looked at** · `done`
`connector-postgres`, module `language` · EDIT-3, later RUN-4 and RUN-5 · after T101
- **Done when:** `split` keeps semicolons in strings, comments and `$$` bodies together. After the semicolon and on the empty line below, it is the statement above. Text that does not parse still has a statement. `quick_look` calls `SELECT my_function()`, `SET`, a CTE with `DELETE`, and broken text "not clearly a read", and recognises `BEGIN`, `COMMIT`, DDL and a missing `WHERE`. At 50,000 lines typing is not delayed.
- **Careful:** positions are bytes, characters or UTF-16 depending on who asks. Test with Vietnamese comments.
- **Decided:** a comment above is outside `range`, as in the design, but a cursor in it means the statement below. Only a hint for the planner, `/*+ … */`, runs with it. `reach` ends with the line of the statement and one empty line; further away is nothing. A `psql` command such as `\d` is a statement of its own line, and the server refuses it. Unlike in `psql`, a forgotten `)` does not swallow the statements below.
- **For T105:** the rows behind `COPY … FROM stdin;` are in `reach` and not in `range`. Refuse that statement. Parse only through `language/parser.rs` and open it to the crate when you need it.
- **For T110:** `statement_at` returns `None` in comments that stand alone and after the second empty line. Then there is no bracket and nothing to run. `split` takes 14 ms for 50,000 lines in a release build: not on the UI thread.
- **For T703 and T709:** `quick_look` needs `$1` instead of `:name`. Every function call is `Unknown`, also `count(*)`. More than 1 MB, or about 47 operators in a chain, is `Unknown` with `CannotTell`. `SELECT u.wipe FROM users u` is a `Read` here although it can call a function: only the server's tree shows that (ADR 3).

**T105 · Rows pause at the limit and stop on cancel** · `done`
`connector-postgres`, module `read` · RUN-1, RUN-2, EDIT-5 · after T103
- **Done when:** 25,000 rows arrive in three steps with a limit of 10,000. Cancelling `pg_sleep(60)` ends it on the server within 1 s. After 60 idle seconds no query is open on the server. With a role whose `statement_timeout` is 2 s, the time left for "Load more" is reported as shorter. An error carries its fields and the position in the original text.
- **Careful:** until T703, sessions start with `default_transaction_read_only = on`, and an `UPDATE`, a typed `BEGIN` and a `SET` that would lift it are refused with "This version only reads".
- **Cancelling:** wait until the server has closed the connection that carried the cancel, or it hits the next statement (`facts/postgres.md`, tested). The driver's `cancel_query` does not wait. A paused read whose rows are all sent gets no error, so end it with `Extent::Limit` yourself. `contract::check` tests both.
- **How a run is kept from writing** is at the top of `read.rs`. The server does it, with a read-only transaction around each run that is rolled back. Our look at the text (`language/plan.rs`) only gives a clear answer early. The server reads the text twice, so the settings that decide how go directly before each reading. A function that reaches out of the transaction is the human's own: another server, a file, an advisory lock, `COPY … TO PROGRAM` inside a function.
- **Undone although it says it worked:** `SELECT set_config(…, false)`, `lo_create` on 15, `pg_notify`. `SET`, `RESET`, `DISCARD PLANS` and `PREPARE` stay. `SET standard_conforming_strings = off` and `client_encoding` have no effect, because we and the server must read the same text. A statement whose function changes `client_encoding` ends with `22021`, unless the server does not say so: `facts/postgres.md`, "How a text is read".
- **Refused, though it only reads:** `DECLARE`, `LISTEN`, `LOCK`, `ANALYZE`, `DISCARD ALL` (by the server), a procedure that commits (by the server), and `COPY (…) TO STDOUT` with more than about 47 operators in a chain, which our parser cannot read.
- **The pause** ends 0.5 s before `statement_timeout` or `transaction_timeout` would. `idle_in_transaction_session_timeout` does not shorten it: the end of the transaction is sent with the statement, so the server never waits for us inside one.
- **For T111:** a statement without a result has an empty list of columns. `COPY … TO STDOUT` has one column, `COPY`, with one line in each row.
- **For T115:** the place is `read/batch.rs`, where a row of texts becomes arrays. The real type of each column is `of` in `read/columns.rs`; the driver is told `text` for all of them (`connect/listener.rs`).
- **For T703:** `ROLLBACK` and the list in `plan.rs` are what has to change. `ConnectionLost` has no room for the reason, so "an administrator ended the session" (`57P01`) is only in the log, as its code.
- **On macOS** a network that goes away with a statement on its way is noticed only when the system gives up. Linux gives up after 60 s.
- **Measured,** release build, version 18 on the same machine: 1,000,000 rows of five columns take 0.42 to 0.57 s through the runtime, and 0.66 to 0.71 s with `psql -qAt` to `/dev/null`. The server alone needs 0.31 to 0.44 s to make the text. We use 0.4 to 0.6 s of processor time beside it, half of it in the driver. Paused in a result of 1 TB, the process stayed at 9.4 MB for 60 s.

**T106 · Sources are stored, passwords go to the keychain** · `done`
`store` · SRC-1 · after T101
- **Done when:** after a save, a search of the SQLite file and the log for the password finds nothing. A refusing keychain returns its own error, and the password lasts for the session. The data folder is readable only by the user.
- **The data** is `tandem.db` and, while the app runs or after a crash, `tandem.db-wal`. All threads share one connection behind one lock: a call holds it for one short transaction, never while it waits for the keychain. The first process keeps the file locked until it ends, so nothing else can read it meanwhile, not even `sqlite3`.
- **A first start** fills `tandem.db.new` and renames it when it is complete, under a lock on the folder. So an empty `tandem.db` always means that something was lost, and a start that was cut off or two at once do not look like it.
- **For every task that stores something:** add a migration at the end of `migrations.rs`, whose rules are at its top, and a module like `sources.rs` with `Database::read` and `Database::write`. Update rows with `ON CONFLICT … DO UPDATE`: `REPLACE` deletes the row first, and with it everything that refers to it.
- **For T107:** ask `password()` only for a source with `InKeychain`. It and `save_password` can wait 60 s† for a human, so they need a blocking thread and must not hold up the other effects. Ids must be new for each data folder, also after a restart, because the keychain entry of a source is named after its id.
- **For T112:** `Store::open` tells seven cases apart, see `OpenError`, and leaves the data as it was in all of them. For a damaged file, move both files away together and open again; the passwords have to be given again, because a new database does not see the old entries. It also closes a folder that others can read, while the comment in `desktop/src/data.rs` says that such a folder keeps its permissions. The security rule wins, so change the comment.
- **For T203:** nothing else may open `tandem.db` while the store has it, see `facts/store.md`. Copy it with `VACUUM INTO`, into a file that you created with mode 0600 before. The check for damage at the start takes 1 ms per MB in a debug build; move it behind the first picture if the history grows.
- **For T209:** delete the keychain entry first, then the source.
- **Not tested:** the macOS keychain. On Linux it was tried by hand with gnome-keyring 46.1, unlocked and locked.

**T107 · Effects run beside the interface** · `done`
`runtime` · RUN-1 · after T101, T108
- **Done when:** each tab gets its own session on first run. A connector that panics fails only its run. A slow one never delays `apply`. Progress arrives at most 30 times a second. The first rows are published at once.
- **How to use it** is at the top of `runtime/src/lib.rs`. Which end a run gets, and when its session is kept, is in `ARCHITECTURE.md`, section 6.
- **For T105 and every connector:** report your own cancel with the cause `DatabaseCause::Cancelled` (since T2003, before it was the code `57014` without a cause), or return `Extent::Limit`. Anything else counts as the statement's real end. `cancel` is repeated every 500 ms until the run ends, and after the time in `Capabilities::cancel` the session is dropped. `run` may not return `Connect` or `Broken`: both count as a fault of the connector.
- **For T109:** every form call is a `Pending` that always answers, after a minute at the latest, and dropping it gives it up. After a fault of our own, `test_source` says so and `find_sources` is empty, which looks like "nothing found". A double for `SourceStore` with a keychain that refuses, waits or panics is in `runtime/tests/runtime/support.rs`; move it to `testkit` when a second crate needs it.
- **For T110 and T111:** ask `results().rows(run)` again at every `RunChanged`. It takes no lock and about 60 ns, so asking in every frame is fine too. Do not keep an old `ResultRows`, because it keeps its rows in memory. `Cell::Text` in a date column is `infinity` and the like.
- **For T112:** open the store before `Ids::open`, because the store holds the lock of the folder. Set a panic hook before `Runtime::start`: ours calls the one it finds, except for panics that it stopped, whose text it never prints. A panic in a task that a connector started by itself does reach the usual hook, with its text. At the end call `Workers::finish`, which blocks for 2 s at most.
- **For T115:** the store takes Boolean, Int8 to Int64, UInt8 to UInt32, Date32, Timestamp in microseconds, and the three text types of Arrow. Another type ends the run as `Broken`.
- **For T116:** rows live in `Effects::results`, and nothing limits them yet: a run of 1,000,000 wide rows can fill the memory.
- **For S2 (T201, T202):** done with T214, except the 10 idle minutes of ADR 6.
- **For T703 and T707:** if a connection died while its tab was idle, the next run ends as `ConnectionLost` and the one after it connects again. Nothing is ever sent twice. SRC-3 in S7 wants better for reads.
- **Not limited:** connecting has no time limit here, only the human's cancel. A connector that blocks its thread takes one of 2 to 4 workers until it returns.
- **Measured:** `cargo test --release -p tandem-runtime --test runtime speed -- --ignored --nocapture`.

**T108 · Tests have a fake connector and difficult servers** · `done`
`testkit`, `scripts/` · SRC-1, and every later proof · after T101
- **Done when:** one call creates and drops a database. One server demands a password and TLS with its own authority and has five connection slots. The fake connector can be slow, fail, panic and send a million rows.
- **Fake connector,** for a run or a screen. Waiting costs no time with `#[tokio::test(start_paused = true)]`. Without tokio, hold things back with a `Gate`.

  ```rust
  let fake = FakeConnector::new();
  fake.on("SELECT * FROM orders", script().rows(500).wait(Duration::from_secs(2)).rows(1_000_000));
  fake.on("SELECT 1/0", script().rows(3).fail(database_error("22012", "division by zero")));
  fake.on_connect(script().fail(connect_error(ConnectCause::NoFreeSlot)));
  fake.lose_connections();   // while something runs
  ```

  Also `panic()`, `hang()`, and `deaf()`: a cancel comes too late and the run succeeds, as happens with real servers.
- **Contract,** for every real connector: `contract::check(&connector, &given).await`. `Given` has the statements for PostgreSQL. `Collector` is a `RowSink` for other tests.
- **Real servers:** `on_each_version(async |db| …)` gives a new database on 15 to 19, or only on those in `TANDEM_PG=18`. `Database::on(18)` gives one. Then `db.login()`, `db.role("reader")`, `db.execute(sql)`, `db.value(sql)`. Do not stop the clock in these tests.
- **Difficult server,** on port 5520: `let server = DifficultServer::take().await`, then `server.login()`, `.wrong_password()`, `.unknown_host()` and so on. `let full = server.no_free_slot().await` uses up the connections until `full` is dropped. One test at a time has it.
- **Notes:** `cargo test` now needs the servers, and fails with the name of the script if they are not running. `testkit` switches on `test-util` of tokio, so a build without `testkit` compiles tokio and 11 outside crates a second time, once for each target folder (about 20 s).

**T109 · A source is added, tested and chosen** · `done` · **UI**
`app`, module `sources` · SRC-1 · after T101, T114
- **Done when:** each of the six failures marks its field. Saving works without a test. A pasted URL fills the form and the password is not visible.
- **Careful:** show nothing about agents yet.
- **Every screen** gets a `Desk`: `send` a command and have the reply at once, subscribe for what changed, read `workspace()`. Words go into `strings`. `parts` has the buttons, and `note`, `quiet` and `said` for text that a screen reader must find. They keep Vietnamese marks whole, the kit's own button does not.
- **To look at a screen,** `examples/look.rs` runs the whole window on a fake connector. Its first lines say how, with arguments such as `sources`, `found`, `no-trust` and `no-disk`.
- **Tests:** `Given::new().source("orders").open(cx)`, then `look` to press and read, `pass` to let time go by, and `without_runtime` for the moment between a command and its answer.
- **For T112:** call `run_with(Wiring { … })` and remove `run`, the window without a desk and `CANNOT_ADD_YET`. The proof of S0 looks for `start-title` and `start-note` in that window.
- **For T113:** ids are `start-enter`, `sidebar-add`, `form-address`, `form-label`, `form-environment-0` to `-3`, `form-host` and so on, `form-test`, `form-connected`, `form-save`, `form-open`. Press `enter` after typing an address.
- **Not there:** a source cannot be changed or removed after it was saved. There is one form at a time.

**T110 · A tab runs the bracketed statement** · `done` · **UI**
`app`, module `editor` · EDIT-3, RUN-1 · after T102, T104
- **Done when:** the bracket follows the cursor. `⌘↩` runs that statement and `⌘.` cancels, also right after a composition. A run with an old revision says "The text just changed. Press again."
- **How it works** is in the header of each file in `app/src/editor/` and in `ARCHITECTURE.md`, section 5.
- **Decided:** with a selection, the bracket marks the one statement in it, and none or several have no bracket and are not sent. Lines do not wrap. The kit's own find bar and folding are off. `RunLimits` says how many rows a run brings.
- **For T111:** `editor::Progress` stands in the lower half while there are no rows. It says each state of a run in words from `strings/progress.rs`, which the bar above the rows can use. Numbers and times are written by `strings/numbers.rs`. Remove `grid-not-built` with the first rows. Whoever draws something beside the counting time uses `cached`, as `tabs/pane.rs` does, and then notifies itself for everything it shows. Focus goes to the element `run` when its Cancel button goes; the grid can take that over. Commands for the whole tab have the context `SqlTab`.
- **For T117:** a failed run is two lines in `strings/progress.rs`, `why`. The place of an error in the text is to be drawn like the bracket, see `editor/bracket.rs`.
- **For T112:** `Editor::new` takes over whatever text the workspace has.
- **For S4:** `Agreed` in `editor/text.rs` takes over edits of others, keeps the cursor in its statement and waits for the end of a composition. Until `SetComposing` exists, letters typed over such an edit undo it. The kit scrolls to the cursor after an edit of somebody else; `DESIGN.md` wants the view to stand still.
- **For T1107:** `EditorState` is built in `Editor::new`, with `searchable(false)`.
- **Measured** in a release build with 50,000 lines: a key takes 0.7 ms, 95 of 100 under 1.1 ms; 0.4 ms of that is the kit's editor alone. Our part grows with the text only by the comparison, 0.25 ms. The frame after it is built in 2 ms. While all 4 cores were busy with other work, 5 of 100 keys took more than 7 ms, most likely because they waited for a core.

**T111 · The grid shows rows truthfully** · `done` · **UI**
`app`, module `grid` · GRID-1, RUN-2 · after T116
- **Done when:** NULL, empty text, spaces and the word NULL look different. The bar says "500 rows, more available", then "all loaded". After 60 s it offers "Rerun to load more". 1,000,000 rows scroll to the end.
- **How it works** is in the header of `grid/mod.rs`. How a value looks is in `grid/value.rs` and, for the person, in `DESIGN.md`.
- **For S6, copying:** take the text from `value::exact`, never from what is shown. It is what `psql` prints, also where the cell shows `true` for `t` or UTC for another offset. It is tested against the table in `connector-postgres/src/read/values.rs`.
- **For S6, the rest:** one active cell is all there is. A right click does nothing on purpose, and Shift+F10 opens the menu of the tab until the grid handles `ShowContextMenu` itself. Until the value viewer exists, a long value is read by widening its column, up to 2,000 px, or with `substr()`. Sorting needs the numbers of rows between the kit's row and ours in `Rows::look`.
- **For APP-4:** the time zone is one function, `time::moment`, and the words "Times in UTC" in the status bar. The server's own text in another `DateStyle` is shown as it came, with its own offset or none, so a session should ask for ISO.
- **For `core` and the connectors:** a statement without a result is named by its first word, "SET is done". The command tag of the server would be better and does not get here. Nor does the memory cap, so the bar says "The memory for results is full" and not "512 MB".
- **For T113:** ids are `results-bar`, `run-state`, `run-more`, `run-older`, `load-more`, `rerun`, `run-again`, `rows-refused`, `rows-announced`, `rows`, `table`, `rows-empty`, `rows-empty-more`; a cell is `table-cell` with the row times 2³² plus the column, and column 0 has the row numbers. F6 goes between text and rows. What a statement does in the fake connector is in the header of `examples/look.rs`.
- **Hidden characters** have one list, `parts/hidden.rs`, for cells and for errors, which says what the two treat differently.
- **Cannot be told apart:** the list is in the header of `grid/value.rs` and, for the person, in `DESIGN.md`. A long Hebrew or Arabic text that is cut shows a part from its middle and not its start.
- **Open, for the whole app on Linux:** a number before the first Hebrew or Arabic letter of a line is not drawn in the editor, in errors and in names. Only the grid is repaired. The cause and a repair of three lines in the library are in `facts/gpui-kit.md`, "Text that is not drawn".
- **Running again** is decided in one place for rows and errors, `Editor::again`: the same text, or a whole statement of the text as it is now that reads the same.
- **Measured** with `cargo run --release -p tandem-app --example measure`, 4 busy cores, drawing without a GPU, median / 95th percentile: a frame while scrolling near the last row 4 to 7 / 5 to 13 ms with 50 columns and 100,000 rows, 4 to 5 / 5 to 10 ms with 20 columns and 1,000,000 rows. While a million rows arrive in 2 s, a key waits 2 to 15 / 28 to 32 ms and then takes 3 to 10 / 18 to 20 ms with its frame. From the first batch to its drawn rows 7 to 12 / 16 to 32 ms.

**T112 · The app starts as one program** · `done`
`desktop` · all of S1 · after T105, T106, T107, T109
- **Done when:** the window appears before any connection is tried. The log holds ids and timings, and a marker used as password, host, statement and cell is not in it, at the most talkative log level too.
- **Careful:** `tokio-postgres` writes statements and parameter values to `log` at debug level. Keep outside crates out of our log by name, not by level.
- **Order and ends** are in `ARCHITECTURE.md`, section 4. Measured in a release on Xvfb, 15 starts each: first picture after 177 ms, and 175 ms before this task.
- **For T113:** `App::start_in(&home, …)` starts with a home of its own, and a second call with the same home finds what the first left. `add_source(name, address)` adds one through the form, which is the known source: nothing of ours writes into the database past the store. `life.rs` runs with every slice and covers starting, ends, refusals and the log. It takes about 25 s.
- **For T210:** the second copy says "Tandem is already open" in a window of its own and ends with 1 when it is closed.
- **What ends the start with a sentence** is in `app/src/strings/trouble.rs`. Since T208 a damaged file and a folder that can only be read do not.
- **To look at on a Mac:** ⌘Q and the red button while a run is open, `tandem.log` ends with `end took=…`; quitting from the Dock and logging out; the dialog of the keychain for a build without a signature; starting a second copy with `open -n`; that a panic leaves its place in the log, since there it may not unwind through the system's code.

**T113 · Proof of S1** · `done` · **UI** · **part needs the user**
`desktop`, `scripts/prove.sh` · all of S1 · after every other task of S1
- **Done when:** the four points of [a proof task](#what-holds-for-every-task) hold.
- **Where:** `proof/s1.rs` has one test or more per check. The table at its top names the ordinary tests that prove what a display shows no better. `life.rs` also quits while a statement runs and while a result waits at its limit, on 15 to 19, and looks for a marker as cell, notice, error text, detail and hint in the log.
- **Measured** on Linux, 4 cores shared with other builds: the release is 84 MB, 62 MB without its symbols and 27 MB packed. In 11 starts its window was there after 182 to 224 ms and its first picture after 503 to 805 ms, which includes photographing it. A cancelled `pg_sleep` is over after 87 to 129 ms, and on the server at most 10 ms later. Quitting while a statement runs or waits took less than 0.3 s. The whole proof takes 21 minutes and 44 of processor time with a first release build, 9 to 10 minutes without the release.
- **For later proofs:** `App::{open_source, run, until_says, cell, wait_for_cell, paste}` in `proof/app.rs`, `s1::{address, open_on_the_server}`, and `proof/typing.rs` with Unikey on a bus of its own. What an input method writes is tried in a second build with the corrected library (question 8 in `README.md`), which `prove.sh` makes for a slice that types.
- **Still wrong, for SRC-3 in S7:** a connection that breaks while a result waits at its limit is noticed only by "Load more". Until then "More can be loaded for 59 s" stands there.
- **For the design:** a tab in the background does not show that its statement runs, and the status bar says nothing until the first row.
- **Not tested here:** macOS with its keychain and input methods (T007, T1210), a real tool that takes letters back (only its keys are imitated), a replica, a screen reader that speaks, Wayland. The release as shipped still loses Vietnamese letters on X11.
- **Also:** connect to one real source of the user, when they are there.

**T114 · A source comes from a URL, `.pgpass` or the service file** · `done`
`connector-postgres`, module `sources` · SRC-1 · after T101
- **Done when:** all three give the same source as the form, also with escaped characters, a wildcard line and a file that others can read. The password of a URL is in no error.
- **Careful:** the driver reads neither file. A `.pgpass` password is read at connect time and not copied.
- **For T103:** `sources::{read_address, find_sources, look_up_password}` take `Places`. Keep one in the connector, `Places::of_this_machine()`, and let tests pass their own. If the server wants a password and `look_up_password` returns `ignored`, name that file in the message. `schema` is the plain name: quote it.
- **For T107 and T109:** `read_address` can read the disk (`service=`, `~/.postgresql/root.crt`), so call it away from the UI thread. An empty field is one that the address did not name. A password from the service file arrives in the draft and goes to the keychain like a typed one; `.pgpass` never hands one on.
- **TLS:** what an address says about it is never weakened. `require` and `verify-ca` check against `~/.postgresql/root.crt` if it exists. `verify-ca` without any certificate file, and `channel_binding=require`, become full verification. `prefer` and `allow` promise nothing and count as not said: full verification, off for localhost, loopback addresses and sockets. The form uses the same rule for a typed host: `TlsMode::at_first`.
- **Refused and ignored parameters** stand with their reasons in `sources/settings.rs`.
- **Not there:** a service that we cannot follow is missing in the found list, because `FoundSources` has no place for the reason. Typed as `service=…` it says why. The system-wide file counts only through `PGSYSCONFDIR`, since its default place is fixed when libpq is built. Windows has other file names.

**T115 · Every value keeps its exact text** · `done`
`connector-postgres`, module `values` · GRID-1 · after T105
- **Done when:** a table with every type, `infinity`, `1.50`, years before Christ and an unknown type equals `psql`'s text on 15 to 19. Reading 1,000,000 integers takes less memory than their text.
- **Native are** `boolean`, `smallint`, `integer`, `bigint`, `oid`, `date` and `timestamp`, and domains over them. The table at the top of `read/values.rs` says which text leads back to which value. Everything else is text, also years from 10000 on. The text alone decides and no setting, so a `DateStyle` that changes in the middle of a result is safe.
- **`timestamptz` is always text,** because the array has no place for the offset, which changes with summer time and has seconds for old dates. Cost: a million take 26 to 33 MB instead of 8 MB. Reading it in the connector would not save the app a reader of its own, because `infinity` and other styles stay text anyway.
- **For T111 and S6:** nothing outside our tests builds the text again yet. `Cell::Boolean` is `t` or `f`, `Cell::Date` `2026-02-01`, `Cell::Timestamp` `2026-02-01 10:12:07.12` without zeros at the end of the fraction. To show a `timestamptz` in the zone of the app, read its text, and only in the form `2026-02-01 10:12:07.12+07:06:30`. Any other form is shown as it came. To copy what `psql` prints, copy the text.
- **Measured,** release build, version 18, 1,000,000 values in the result store: `integer` 4.0 MB, `bigint` 8.0 MB, their text 9.9 MB. Only a `bigint` of less than four digits takes more than its text: 8.0 MB against 5.1 MB for one digit. `date` 4.0 against 14.1 MB, `timestamp` 8.0 against 29.9 MB. 1,000,000 rows of five columns take as long as before (0.32 to 0.45 s on a quiet machine) and 2 to 10 % more processor time, also if two columns have an `infinity` in every batch.

**T116 · Results stay under the memory cap** · `done`
`runtime`, module `results` · RUN-2, GRID-1 · after T107
- **Done when:** a result that reaches the cap stops and says so. The least recently viewed one is evicted first. A cell of row 999,999 is read without touching the rows before it.
- **Who has to go** is in `ARCHITECTURE.md`, section 10.
- **For T111:** call `results().viewed(run)` whenever a grid is painted, and never for a hidden one. Without it the runtime does not know which result is on the screen and may evict it. After `ResultEvicted`, `rows(run)` is `None`: let go of the old `ResultRows` then, also in hidden tabs. Until that happens the run that needs the room waits, for 2 s at most, and then stops early. A cell can hold 300 MB, so cut the text before it is shaped.
- **For T112 and S12:** `Runtime::keep_results_within(bytes)` changes the cap of 512 MB at any time. A lower one counts for the next rows that arrive and frees nothing by itself. `results().memory()` is the number now.
- **For T105 and T115:** the cap is checked when a batch has arrived, so each run can be over it by one batch: keep to 4 MB, and hand every array on without a second `Arc`, or its unused space cannot be given back. A buffer over `bytes::Bytes` counts only what it shows and not the network buffer behind it, so copy values out of that.
- **For T902:** a pin is one more flag in `Kept` and one more condition in `Store::make_room`, both in `results/store.rs`.
- **Measured** in `runtime/tests/resident.rs`, on Linux: the count is 0 to 2.4 % below the resident memory. After 15 results have come and gone, the process had held 592 to 594 MB at most for the cap of 512 MB, and up to 159 MB for a cap of 100 MB, because the allocator keeps pages that are partly used. Without `malloc_trim`, which needs `unsafe` in `results/memory.rs`, it was two to three times the cap. Nobody has measured macOS.

**T117 · Errors appear where they happened** · `done` · **UI**
`app`, module `errors` · EDIT-5 · after T110
- **Done when:** the right word behind a Vietnamese comment is underlined, and the mark goes when its line changes. F2 jumps to it. The five common causes of EDIT-5 have their sentence, and the server's text stays visible.
- **How it works** is in the header of `app/src/editor/place.rs`, `errors/mod.rs`, `errors/told.rs` and `errors/foreign.rs`, and in `ARCHITECTURE.md`, section 5.
- **Decided:** "Run again" sends exactly what failed, wherever the cursor is, and is off once that piece was touched. It is offered only where running again can help. An undo does not bring a mark back. An error without a cause that we know has no sentence of ours, as in the design.
- **For T111:** an error after some rows stands below them, in `grid/mod.rs`, and takes up to two thirds of the pane. Put the rows where `grid-not-built` is, which then is above it: `errors::has_rows_above(run)` says so. `Progress` goes on drawing the error. The same place can take a cancelled run with rows.
- **Seen with PostgreSQL 18:** it names no table for a missing privilege, so "linh_ro may not read billing.payouts." of the design never appears and "linh_ro may not do this." stands above the server's text, which does name it. At the end of a statement or on a space the nearest word is marked.
- **For T113:** ids are `editor-error`, `error`, `error-plain`, `error-said`, `error-more`, `error-how-far`, `error-again`, `error-go` and `error-copy`. Which word in a statement makes it fail, and how, is in the header of `examples/look.rs`.
- **For T201 and later:** a run belongs to its tab, so the error of the old source stays until `SetTabSource` drops the run or the next one starts. The error's view goes with that of its tab.
- **For S4:** "Send to agent" is missing. An agent's edit moves the mark like one of the human.
- **For S7:** two texts hold only while this version reads: "may not read" for every missing privilege with a table, and "Run again" without a question. "Roll back" is missing after an aborted transaction, which cannot happen before.
- **Not there:** the progress of a run, other than its error, is not announced to a screen reader, see `facts/gpui-kit.md`.

## S2 Tabs that survive, and a schema to browse

`T201 → T202 | T203 | T204 | T210 | T212 → T205 | T206 | T214 → T207 | T208 | T209 → T213 → T211 → T216`

Beside it, in an engineer's place that is free: `T303 → T313`, described in S3. They need no screen, their expected answers exist, and the agent waits for nothing longer. They are merged with S3.

**T201 · Types for tab life, catalog and layout** · `done`
`core`, `connector-api` · all of S2, with the groups of SRC-8 · after S1
- **`core`:** `WorkspaceId` (C7 in `FEATURES.md`), `Stored` with `StoredSources` and `StoredWorkspace`, `ClosedTab`, `NoRun`, `Layout`, `StorageState`, `SetAside`, `GroupName`, `PasswordQuestion`, `SessionState`, `Removal`; the trait `WorkspaceStore`; the commands `RenameTab`, `MoveTab`, `DuplicateTab`, `CloseTab`, `ReopenTab`, `SetTabSource`, `EndSession`, `SetLayout`, `ChangeSource`, `SetGroup`, `RenameGroup`, `RemoveSource`, `StorePassword`, `AnswerPassword`, `SessionChanged`, `CatalogChanged`, `StorageChanged`.
- **`connector-api`:** `Session::catalog` with `CatalogScope`, `CatalogPart` and `CatalogSink`; `CatalogView`, `Relation`, `Column`, `Key`, `Index`, `Partitions`; `Language::build` with `StatementWish`.
- **Changed on the way:** there is no `CopySource`, because a copy is `AddSource` without the password. `EndSession`, `SessionChanged`, `StorePassword` and `AnswerPassword` are new, because the design needs them.
- **Left to `runtime`,** and built since in T203 and T214: saving after 500 ms with `StorageChanged` and "Try saving again" (best with T203); the password question, removing, forgetting, `SessionChanged`, `EndSession`, `SaveSources` and testing a changed source with the password it has (T214).
- **For T202:** `apply` answers `NotBuilt`; remove the variant with the last command. `Workspace::new` has to turn the run that a stored tab names into `NoRun::Restarted`, and every change of tabs or layout ends with one `SaveWorkspace`. `Tab::from_text` may look only at the beginning of the text, or a key takes longer than 1 ms. Let the revision of a restored tab jump ahead: up to 500 ms of typing can be lost, and an agent could hold the same number for another text. `SetGroup` and `RenameGroup` change unreadable sources too. Renaming a group also renames it in `Layout::folded`, but joining two or emptying one leaves the old name there, so that Undo brings the group back folded as it was.
- **For T203:** `Store::stored` is what the app starts with, and `set_aside` belongs there. `group` needs a column. What stands there and cannot be a `GroupName` is no group, and never a reason to lose the source. `save_sources` is one transaction, and writes only the group of a source that it cannot read. A full disk is `StoreError::DiskFull`, which nothing reports yet. In `save_workspace`, compare tabs with `Arc::ptr_eq` first.
- **For T204:** `contract::check_catalog` is the definition of done, on 15 to 19. Report `DatabaseCause::DoesNotExist` for what a statement or a schema names and nobody finds. `PostgresLanguage::build` quotes every name; it should quote only where that is needed.
- **For T205:** key the cache by source and config. A catalog that waits for a password is a question with `run: None`, and after "do not connect" its `Reading` is `Idle`. Cloning a `Schema` copies no table, so build the partial view after each piece, and send `CatalogChanged` at most 30 times a second. `app` needs `Language::build` from you. `FakeConnector::set_catalog` and `on_catalog` stand in for a server.
- **For T206:** whether a tab was visited since its run ended, and so the mark "done, failed, no answer", is state of the interface and is not stored. `Tab::name` is `None` if nothing names it, then show the name of its source. "payments 2" is made when it is drawn: count by id, so that moving a tab renames none.
- **For T207:** a tab is unchanged if it has the same source and the text of `build`. If its `run` is `None`, run it again.
- **For T208:** take `Workspace::layout`, change it and send it in the same moment. `Panel::shown` is what the human wants; what a narrow window hides is not stored. Where a window position counts from differs by system, see `facts/gpui-kit.md`.
- **For T209:** "Close both connections" is `EndSession` for each tab whose `Workspace::session` is `Outdated`.
- **For T212:** it adds to `Language` too. Besides `PostgresLanguage` and `FakeLanguage`, two stand-ins implement it, in `testkit/tests/contract.rs` and `runtime/tests/runtime/odd.rs`.
- **For T213:** `SetGroup` and `RenameGroup` alone change them, so a form that was open for a while does not bring an old one back. "Ungroup" is `SetGroup` with `Workspace::in_group` and no group. For Undo, keep that list and the old name from before the change, and send them as one `SetGroup`; it works the same for a join. No command folds or unfolds for you: "a source that you add or move unfolds its group" is a `SetLayout` of yours. Ask `GroupName::is_same`, not `==`. The design wants "test 2" before "test 10", and nothing in `core` sorts like that.
- **Measured:** looking at all names of 5,000 tables with 20 columns each, lower case and all, takes a debug build less than 50 ms; the test stops there.
- **Not in here:** checks, triggers and sizes of tables (S3, S11), and the height of the editor in a tab, which no document asks to keep.

**T202 · Tabs open, move, close and come back** · `done`
`core` · TAB-1, SRC-2 · after T201
- **Done when:** naming follows TAB-1. The 101st closed tab drops the oldest. Changing the source runs nothing. Removing a source leaves its tabs with their text. An agent cannot close or rename.
- **Decided on the way:** a tab that an agent opens does not come to the top. Reopening a tab of the right side splits the window again. A refused removal leaves the runs cancelled and the connections closed, but the rows stay. A new host ends the open question for a password, so that its answer does not go to the old one.
- **For T214, the rest in `runtime`** (the list is under T201): work in the order of the effects. Wait for the saves that are under way, then remove a source; afterwards nothing may save it, and after a refusal the workspace saves it again. `AnswerPassword` with `AskKeychainAgain` also comes behind `SavePassword`, when a new password is typed elsewhere while a question is open. Report `SessionChanged` with `true` before the run goes on, and with `false` when that connection is gone, also if the next one follows at once: the workspace calls a connection outdated by comparing it with the newest run. `UnknownTab` as the answer means that the tab is closed. `DropResult` can also come as the answer to `RunFinished`. Until this is built, a closed tab keeps its connection until the app ends, and no tab is saved.
- **For T203:** the workspace repairs what does not fit, such as a layout that names a tab which is gone, more than 100 closed tabs, or two spellings of a group. So hand over what is there and refuse nothing.
- **For T206 and T208:** to bring a tab to the top, send the layout. It is refused with `UnknownTab` if it names a tab that is not on that side, so take `Workspace::layout` in the same moment. `LayoutChanged` also comes with opening, closing and moving.
- **For T209 and T213:** nearly every command about a source that is being removed answers `TooLate`. `tests/workspace/groups.rs` shows the commands for Undo.
- **For S5:** `SetTabSource` does not change the revision. An agent that wants to run what it saw has to name the source too, or the same text could meet another server.

**T203 · Typed text is on disk after half a second** · `done`
`store`, and `SaveWorkspace` and `SaveSources` in `runtime` · TAB-2, APP-5 · after T201
- **Done when:** killing the process one second after a change loses nothing. A damaged file is set aside and kept. A read-only folder is reported, and reported again when it works. A change of format keeps a copy.
- **For T202:** send one `SaveWorkspace` after every change, also after each key, and keep the `Arc` of every tab that did not change. `store` has a place for groups now, so `AddSource` need not refuse them any more. Accept `StorageChanged` at any moment: the first one can come before the first key.
- **For T214:** `save_sources`, `remove_password` and `remove_source` work in `store`, and the runtime answers `SaveSources`. Remove the keychain entry first and the source afterwards, or a crash leaves a password that nobody knows of. Send the removal through the queue `Sources` in `effects.rs`, or a save that is still waiting brings the source back. A source that the disk refused is not tried again when the disk works again; only tabs are.
- **For T206:** the same `SaveWorkspace` carries the closed tabs. As long as the disk works, a crash loses up to 500 ms of typing, and closing the app loses nothing.
- **What `Store::open_leniently` still refuses:** `InUse`, `Newer`, `NotUpgraded`, and a first start in a folder that cannot be written. Also an update that finds the disk full, because it cannot keep the copy. `Stored::set_aside` comes at every start until something new is stored.
- **For whoever changes the format:** add a migration and read the top of `migrations.rs`. The copy is made by itself, and `killed_at_any_moment_a_change_of_the_format_has_happened_or_it_has_not` shows that it is whole.
- **Not limited:** a tab of 5 MB is written as a whole after each pause in typing, twice, because SQLite first writes its journal. Set-aside files and copies are never deleted.
- **Measured:** one key with 200 tabs takes 0.2 to 0.4 ms and writes 8 KB; in a tab of 5 MB 25 ms and 10 MB. The interface thread spends about 0.1 ms on handing over a state while 5 MB are being saved (debug build). The numbers and what they are worth are in `facts/store.md`. In 200 kills no key was lost that was older than 0.51 s.
- **Not tested:** a power cut, a Mac, and a network disk.

**T214 · The runtime asks for passwords, removes sources and lets sessions go** · `done`
`runtime` · SRC-2, SRC-3 · after T202, T203
- **Done when:** ten runs that need one password ask once, and one answer lets all of them go on or ends them. A wrong password asks again and says why. What was typed goes to the keychain only after the server has taken it. Removing takes the password out of the keychain first, and if that fails the source stays. Closing a tab, giving it another source and `EndSession` leave no connection on the server. `SessionChanged` is true in both directions. A changed source is tested with the password it has.
- **Another host, port or role forgets the password** (SRC-2, decided on 2027-01-01). `core` does it: with `PasswordChange::Keep` the new record says `NotGiven`, written in one step with the new host, and the old password is taken out of the keychain once the disk has that (T222). If the keychain refuses, the state stays `NotGiven`, so nobody reads the old one again, and the interface learns that it was left behind. Never answer with `InKeychain` there: the old password would go to the new host. The same holds for "Forget the password". A password typed later replaces the entry.
- **How:** an interface task only sends commands and draws what the `Workspace` says. Each source has one `Login` (`runtime/src/passwords/login.rs`). Until the server has let somebody in with the newest password only one run tries, the others wait: ten runs with a wrong password are one wrong login, or the server locks the role. After that all go side by side.
- **Changed in `core`:** `SourceConfig::is_same_login`, `Workspace::has_left_password`, `SourceChange::Forgotten` and `PasswordLeftBehind`, and `may_be_stored` in `Effect::ForgetPassword`. What the runtime said about a password before it heard that this one is forgotten is refused with `TooLate`. A run on an outdated connection ends that one first: if only the password is new, the runtime cannot see it by itself. New in `runtime`: `Runtime::test_change`.
- **For T205:** the tree waits for the same password as the runs. Take `Passwords::ticket(source, None)` when the effect arrives, and call `Ticket::connect`. `NotConnected::Ended` means that nothing was sent: after `NoPassword` the reading is `Idle`, after `SourceChanged` the source leads somewhere else now. The question then has `run: None`. T205 closes the connection of the catalog itself.
- **For T206:** `CloseTab`, `SetTabSource` and `EndSession` are all that it takes, and the connection is gone also if the tab was connecting, paused or running. `EndSession` cancels nothing and lets a run end first. `Workspace::session` is `None`, `Current` or `Outdated`, and true again as soon as `TabChanged` arrives. A connection that the server ended while its tab was idle still counts as open until the next run.
- **For T206 and T209, the question:** a run that needs a password stays `Queued`, for as long as nobody answers. Until the question is drawn, the only way out is Cancel. Meanwhile the app says "is opening a session for this tab" (`strings/progress.rs`), which is not true then, so change that first. `Workspace::password_question(source)` says why, in which run the question stands, and whether it was `answered` and is being tried. Every other waiting tab shows "Waiting for the password"; "Go to the question" leads to the tab of that run. The run can change when the one that it stood at is cancelled, and `run: None` is the tree. Send `AnswerPassword`; after a refusal the same question comes again with `Refused`, so keep the field and select it. An answer that no server has seen, because it could not be reached, is tried by the next run without asking.
- **For T207:** a click on a table of a source without a password opens the same question, so nothing of its own is needed. `Idle` after a question means "not connected", and offers to ask again.
- **For T208:** nothing waits longer at the end: `Closer::close` lets go of everybody who waits for a password. But it waits for the keychain while that asks the human, so keep the 2 s of `Workers::finish`.
- **For T209, the form:** ask `is_same_login(old, new)` while the human types. If not, the field is empty and says so, and `Keep` and `Forget` then do the same. "Test" is `Runtime::test_change(source, config)` as long as nobody has typed a password, and `test_source` with what was typed otherwise. The first uses the stored password only for the same login, and can take a minute longer, because the keychain may ask.
- **For T209, the keychain:** `Saving` becomes `InKeychain`, or `OnlyThisSession` if the keychain refused or the source itself could not be saved; `StorePassword` tries again. If `has_left_password`, the keychain kept a password that nobody reads any more: say so, with the entry to delete. It ends when another one is stored or the source is removed.
- **For T209, removing:** send `RemoveSource` with `leave_password: false`. While `removal` is `UnderWay` every command about the source is `TooLate`. `Failed(KeychainRefused)` means that nothing has changed, and only then offer `leave_password: true`. After `Failed` with an error of the disk the password is already gone from the keychain, and the state of the source says so. On a Linux without a keychain every removal is refused first, also of a source that never had a password there; say then that nothing can be left behind, if its state is `NotGiven` and `has_left_password` is false.
- **A crash** between the keychain and the disk leaves a source without its password, never the other way round; it then asks. Two entries can stay that nobody reads: one of the old host, if the crash comes before the keychain has let go of it, and a typed one that was stored a moment before its source said so. Both go with the next password that is stored, or with the source.
- **Repaired in T215:** this was not true for a password on its way. `Saving` on the disk counted as `InKeychain` at the next start, so an end while the keychain asked sent the password of the old host to the new one. Now only `InKeychain` does, which the keychain has confirmed for the login in that record. Whoever ends the app in those seconds types the password once more, but since T220 the window waits for the keychain for up to 0.3 s. `core` (`any_order`) and `runtime` (`restarts.rs`, with the real runtime) end the app at any step of random orders and look who got what. Since T218 the entry itself says for which login it is, so an older record cannot be wrong about it either.
- **Nobody waits for the keychain to let go of an old password,** because it can ask the human first. The question for the new one comes before that, and until then nothing reads the entry. A test that looks into the keychain waits until the keychain itself says so.
- **Shown against the real servers** in `desktop/tests/connections.rs`, because `runtime` may not know the connector: 15 to 19 count their connections in `pg_stat_activity` and say which role came, and the difficult server says which password was taken.
- **Not in here:** the 10 idle minutes of ADR 6, and a check before use whether an idle connection still lives (SRC-3, S7).

**T204 · The catalog is read by schema** · `done`
`connector-postgres`, module `catalog` · SCH-1 · after T201
- **Done when:** 5,000 tables, one with 400 partitions, arrive with the partitions under their parent. A schema without privileges gives its reason. Names such as `Order Items` are quoted correctly. All on 15 to 19.
- **Built:** one read-only transaction per reading, which sees one moment. Tables come in pieces of 100, 200, 400 and then 500, functions and types at the end. What vanishes or is damaged while we read costs at most the expressions of its own table. A table that somebody has to himself is not waited for. Measured in `facts/postgres.md`: the first tables after 40 to 90 ms, 5,000 after 0.6 to 1.0 s.
- **Changed on the way:** `quote_name` in `language/name.rs` quotes only where it is needed, and `build` uses it. `run` says `DoesNotExist` too. `check_catalog` has two new rules: a column has the type name that a result has, and a reading that was cancelled never ends as a whole one.
- **For T205:** `DoesNotExist` comes only if the missing name stands in the statement. It does not come for a name that is missing inside a function, a setting, or an operator without a fitting type, so none of these reads a schema again. The catalog has a session of its own, so the temporary tables of a tab are never in it. `/* could not be read */` in place of a default, condition or bound means that somebody had the table to himself or that it is damaged, and no field says so. A later reading has it. A table that gets an earlier name while we read again is missing until the next reading. In a `SQL_ASCII` database, one name that is not UTF-8 makes its schema fail with the text of the server.
- **For T207:** `⌘C` on a name has the rule of `build`, which is `Language::name`. `rows` of a table with partitions is `None` as long as one of them was never counted. A partition whose parent is in another schema stands only under that parent. Tables that inherit are tables like others. Sequences are left out.
- **For SCH-2 (S11) and whoever shows a definition:** a default with `CASE` has several lines. An expression in an index stands in parentheses, one in a partition key does not. An exclusion constraint is only among the indexes. An identity column is `Counter`, a `serial` is an expression with `nextval`.

**T205 · The catalog is cached and searched** · `done`
`runtime`, module `catalog` · SCH-1, SCH-3 · after T204
- **Done when:** filtering 5,000 tables takes under 100 ms. An error "does not exist" reads the schema again, once. With the catalog session cut, the cache still answers with its age.
- **First, in `connector-api`, `connector-postgres` and `testkit`:** `extension` in `Relation`, `Function` and `UserType` is the name of the extension that brought it. `TypeKind` has `Base` and `Multirange`. `SchemaInfo::tables` leaves out the tables of extensions. If the role may not read `pg_extension`, nothing belongs to one and the number counts all tables.
- **Nothing is read by itself.** Somebody has to call `open`. A run alone reads nothing, because that would cost a second connection for somebody who never looks at the tree. So completion (S11) has to call `open` for the list and the schemas of its path.
- **What reads again,** which was planned for S7: a statement of class `Ddl` in a tab reads the list and every schema that was read before; inside a transaction only its `COMMIT` does. `DoesNotExist` reads the list, and then the schema that is written at the error, or else every schema that the statement writes before a dot and those of the path. This also reads one that nobody had opened, but never connects a source that nobody opened. A change while something is being read leads to one more reading after it, however many they were.
- **Not noticed:** what others change, and what a function or `DO` changes. After `COMMIT AND CHAIN` it takes until the next `COMMIT`. That is what the age and "Read again" are for.
- **The session** closes after 10 minutes without a question (ADR 6; the tabs get that with SRC-3). One that has died is noticed by the next question, which connects again once. No answer for a minute is an error, and the session goes.
- **For T207, all from `Runtime::catalogs()`,** a `Catalogs` that can be cloned. No call waits:
  - `view(&source)` is an `Arc<CatalogView>` to draw from. Take it again at every `Event::CatalogChanged`, which comes at most 30 times a second, and let the old one go at once: it is freed on another thread if nobody holds it longer than a second. A `Relation` that stayed the same is the same `Arc`.
  - `open(&source, CatalogScope::Schemas)` when a source unfolds, and `open(&source, CatalogScope::Schema(name))` when a schema does. Call it at the click and not while drawing: after "Do not connect" it would ask again at once. It reads only what was never read, and never after an error. "Try again", "Read again" and "Read billing too" are `read_again`, Refresh of a source is `read_all_again`.
  - The view says `UnderWay` from the moment of the call, so the ring needs no state of its own. `so_far` has the tables that have arrived, as long as nothing is known. While something is read again, and after an error, `known` still has the old content and its age.
  - **The password:** if the source needs one, the same question comes as for a run, with `run: None`, and the view says `UnderWay` for as long as nobody answers. `password_question(source)` tells it apart from a slow server. After "Do not connect" the reading is `Idle`, what was known stays, and the next `open` of something unknown asks again.
  - `search(&sources, text)` is a `Pending<Vec<Found>>`, one `Found` for each source. Drop the last one before the next key. Each `FoundIn` is a schema that was looked into, also without a hit, with its age, its `own` hits in the order of the tree, and those of each extension. `Hit::marks` are the bold letters, and `Hit::partitions` counts the partitions that match, also when the name of the table does not. `not_read` and `not_listed` are for the foot, each with its reason; leave out those with `is_system` while the tree hides them.
  - `missing(&source, statement, place)` has the words for the sentence below "does not exist": the name, the schemas where the server looked, and the others that have it. Ask when nothing in the view is `UnderWay` any more. Without a place from the server there is nothing to ask. Only for a table, function or type (`42P01`, `42883`, `42704`), not for a column. **Nobody builds that sentence yet;** its words are in `schema-states`, Read again after an error.
  - `Runtime::language(..).build(..)` makes the statement that Enter runs. It takes a moment only.
- **Columns are not searched,** as `DESIGN.md` has it. The words of the text may stand in any order, and capitals do not matter. Vietnamese is found without its marks, as EDIT-6 wants it: `doi soat` finds `Đối soát`. A mark that was typed is meant, so `đối` does not find `doi`, and a name is found at every moment while Telex puts it together. `sales.ord` finds `orders` in the schema `Sales`.
- **When the connection of the catalog goes:** with another host, role or database, together with everything that was read. With another password, or a forgotten one, what is being read is read to its end and everything known stays. While a source is being removed too, and only when it is really gone its catalog goes. Counted in `pg_stat_activity` on 15 to 19, `desktop/tests/connections.rs`.
- **Whoever holds an older `Source`** cannot bring back its server: after a change or a removal, `open`, `read_again` and `view` with the old one read nothing and show nothing. An agent can be such a one.
- **For S3:** an agent gets the same `Catalogs`, and nothing in it needs `app`. Names and comments come from the database, so they are not trusted. A search over columns would be new.
- **Measured** in a debug build, 5,000 tables with 20 columns each: a search takes 2 to 16 ms, `view` 2 µs, `open` 40 µs. Freeing such a catalog takes 9 to 16 ms, which is why the interface never does it.

**T206 · The tab bar shows every tab and restores them** · `done` · **UI**
`app`, module `tabs` · TAB-1, TAB-2 · after T202
- **Done when:** rename, move, duplicate, close, reopen and change of source work by key and mouse. After a restart, tabs say that results are not kept, and the server saw no statement.
- **Decided on the way:** `⇧F10` in the text opens the menu of the tab and not the one of the text field, because Duplicate and Change source have no key of their own. Commands mean the tab that has the focus in the bar, else the one on top, and whoever closes tabs in the bar stays there. The list button keeps the room for a mark, so that nothing moves when one comes. A tab that was closed before a restart says "after a restart" when it is opened again. Until T207 the screen without a tab says "Choose a source in the sidebar".
- **Not in here:** Save as .sql (LIB-4), the question about an open transaction. Who composes with Unikey on X11 gives a name with one Enter and not with two, because IBus sends the word and the key together.
- **After T214:** "Nothing has connected yet" and "Not connected" go by `Workspace::session`, and until T214 reports it only a run counts as connected.
- **For T207:** `Tabs::open` takes only a source. Send `OpenTab` with title and text through `Tabs::open_with`, which also goes there. `Tabs::turn_to` brings an unchanged tab forward with the focus. Then the words `HOW_TO_OPEN` in `strings/tabs.rs` can speak of a table. `tabs::find` finds without accents, and `Findable` says where, for the tree too. The menu of a row is `parts::menu::OpenMenu`, and its key the kit's `ShowContextMenu`.
- **For T213:** `Editor::choose_source` lists all sources in the order of `Workspace::sources`, without groups. A source that is removed leaves its tabs with the button "Choose a source", and `T209` can rely on that. `⌘G` is free, and a field that gives a name in its place is `tabs::rename`.

**T207 · The schema tree opens a table** · `done` · **UI**
`app`, module `schema` · SCH-1, SCH-3 · after T205
- **Done when:** typing filters, and Enter opens and runs the table. An unchanged tab comes forward instead of a second one. Loading, empty, partial and failed schemas look different.
- **The look of every row** is in `solo`, Every kind of row, also at 200 px; the words and the order are in `design/DESIGN.md`, Schema tree. What an extension brought stands in one row at the end of its schema.
- **Also here:** the sentence "Tandem has read the schema again" under an error for a name that does not exist. `Catalogs::missing` has its words (T205).
- **Where it is:** `schema/` is the whole sidebar below its heading. `rows.rs` makes the rows out of what is known, `place.rs` knows where they are, `draw.rs` draws one, `says.rs` has its words for a screen reader, the tooltip and `⌘C`. `errors/missing.rs` is the sentence under an error. The example `look` of `app` shows every state without a server; its arguments say which.
- **Decided on the way:** the schemas of the search path stand first and those without access last, as in every mockup; `DESIGN.md` is silent about it. No schema is unfolded by itself. If the schema written before a name is gone, the sentence is "There is no schema biling now.", which is not in the design. Enter and the arrows that come before the filter has answered wait for what it finds (`Early` in `filter.rs`), or a fast typist runs the table that was selected before. Nothing is said about a function that exists and takes other types, nor about one without a schema that is nowhere, because the server's own functions are not read and could be meant.
- **Measured** with 5,000 tables of 20 columns, example `measure` of `app` with `tree`, without the graphics card and without what the thread waited for a core. Release, the worst of three runs, median and longest: the wheel by 37 rows 4.1 and 12.8 ms, folding 3.6 and 6.4 ms, the wheel while everything is read again 3.6 and 6.3 ms, a letter in the filter 4.6 and 11.4 ms. A debug build takes 47 and 122 ms for the wheel, 47 and 76 ms for folding, 37 and 72 ms for a letter.
- **Not in here, and not shown either:** "Search every source" below a missing name, and Details and Definition in the menu of a table (SCH-2).
- **For T213:** a group is a row above `List::source` in `rows::all` and `rows::found`, with a `Key` and a `What` of its own. Then the sources are on level 2, and `level` counts from `Below`, while `step` stays as it is because a group does not push its sources in. `place` of a source counts within its group. `place.rs` keeps every parent at the top while you scroll, so leave the group out there. `Turned` is forgotten at the end, and the fold of a group is part of the layout. In a filter, `found` has no groups yet, and `DESIGN.md` wants those with a match, open and without a number. `rebuild` keeps the row under the hand where it was, whatever you add. The menu of a source is `sidebar/menu.rs`, and the foot has room for Undo in `schema/foot.rs`, above all else there.
- **For T209:** the entries Edit, Duplicate and Remove go into `sidebar/menu.rs`, which is an `impl Tree` with `desk` and `tabs` at hand. A source that is being removed has a ring in its row and no menu.
- **For T211:** `proof/s2.rs` finds a table by typing and opens it on 15 to 19, with the names that are hard, and types one with Unikey. Sources are `role:treeitem` now. A key that answers to something the one before has changed by an event goes into a line of its own, `key escape secondary-1` too.
- **For SCH-2:** Enter on a function or type does nothing yet. `Language::name` writes a name with its schema and quotes.

**T208 · Panels, split and window return as they were** · `done` · **UI**
`app`, modules `shell` and `tabs`, and the start in `desktop` · APP-1, APP-5 · after T203, T206
- **Done when:** a stored position outside every screen still gives a visible window. Below 1400 px a split hides panels in the order of `DESIGN.md`. The storage banner appears and goes.
- **For T207:** `Sidebar` fills the width that `shell` gives it, which is 200 to 400 px and changes while you look at it, so cut by the width that is there. The parts of the two sides have the same ids, so a test says `window.within("side-left")` and the driver `within=side-left`. It has no line at its right end: `shell` draws the edge. Keep `take_focus` and `has_focus`, because `⌘1` and a window that gets too narrow use them, and keep everything that can have the focus inside of `around`. In a narrow window with a split the sidebar lies over the left side and goes as soon as the focus is in a tab. So opening something has to move the focus there, and a menu of the sidebar has to give it back to the sidebar. `Esc` that the tree uses for itself needs `stop_propagation`, or the sidebar goes.
- **Where it is:** `shell/fit.rs` alone decides what has room at which width, `shell/place.rs` where the window opens, `shell/storage.rs` is the line about saving, `tabs/split.rs` the two sides and their divider, `parts/edge.rs` a line that mouse and keys move, `sources/set_aside.rs` the card about a damaged file. `Desk::change_layout` changes the layout in place and sends it only if something is different.
- **Decided on the way:** a sidebar that somebody made wide goes earlier than at 1400 px, as soon as a side would get less than 570 px. Pulled below 100 px it goes, and the left edge of the window pulls it out again; the design draws neither. In a split the only tab stays and an empty one on its source opens beside it, because a side without a tab is no side. A tab can be dropped only on a bar. Panes up to 760 px wide have the keys of Run in its tooltip. "Last written" is "9 min ago" and no clock time, until Tandem knows the zone of the person.
- **The window on X11:** size, maximised and full screen come back. The position does only if the window manager leaves it to the app, see `facts/gpui-kit.md`. The line between text and rows is not part of the layout and starts at its place again.
- **Not in here, because it comes later:** the search box (APP-2), History and Saved in the sidebar, Explain, the commit mode, the agent panel, and "Save … as a file" in the line about saving (LIB-4). That line says "Your tabs" until there is a history.
- **Measured** in a debug build, drawing without a GPU, 60 tabs, two sides with 10,000 rows of 50 columns each: a move of the divider or of the sidebar takes 2 ms, and with its frame 85 to 92 ms, which is a whole frame (85 ms, and 62 ms with one side). So resizing costs a frame and nothing on top. A release has to show that this is under 16 ms: `cargo run --release -p tandem-app --example measure -- resizing`. The app with its tabs is there 0.5 s after a start in a debug build.
- **For T209:** a form and a tab open on the side with the focus. A source that is removed while it has tabs on both sides leaves the split as it is. A called sidebar stays while the focus is in a question over the window, and goes when it is in a tab.
- **For T213:** fold and unfold with `Desk::change_layout`. `Ctrl+\` and `Ctrl+Alt+\` are taken.
- **For T211:** `proof/s2.rs` compares what a person sees before a kill, after it and after quitting: add to `Seen` what the other tasks bring, such as groups. `App::start_on_a_weak_disk` and `break_disk` make a disk that fails. Without `GPUI_KIT_DRIVER_SIZE` the window has its own size. Several keys in one line of the driver are one moment: a key that needs what the one before has changed by an event goes into the next line.
- **To look at on a Mac:** the position, also on a second display that is gone; full screen, and quitting from there; "Show the file in Finder"; `⌘\` on keyboards that have no such key.

**T209 · A source is changed, copied or removed** · `done` · **UI**
`app`, module `sources` · SRC-2 · after T206
- **Done when:** removing lists what uses the source, and its keychain entry is gone. A new password applies to the next session. A source whose password Tandem does not have asks for it when it is used, for this session or for the keychain; until then the form of S1 names `~/.pgpass`. A stored source that this version cannot read is listed as such. Today `store` leaves it out and only logs it, so `SourceStore::sources` has to say how many there are.
- **The password of a changed source:** another host, port or role means that the stored one is forgotten (SRC-2). `core` decides that, and the form says it before Save: the field is empty and asks for the password of the new place. `PasswordChange::Keep` holds for every other change.
- **Where it is:** `tabs/cover.rs` puts a question over the tab it belongs to, on each side its own, and keeps the focus in it; `sources/ask.rs`, `remove.rs` and `unreadable.rs` are the three questions; `tabs/removing.rs` follows a removal from the question to the line about a password that stayed; `sources/form/existing.rs` is what a form knows of a stored source. `sidebar/menu.rs` only says which entries there are.
- **Changed outside `app`:** `ChangeSource` saves again what the disk refused, also if nothing differs. The runtime says `PasswordLeftBehind` right before `Removed` if the source went without its password, and `Workspace::has_left_password` stays true for it. `Store::account` names the entry in the keychain, and `Wiring::account` takes it to the interface; it belongs on the screen and not in a log.
- **Decided on the way, not in the mockups:** "Forget the password" stands beside the field. The words for a Linux without a keychain, for a disk that refuses a removal, and for a password of which nobody knows whether it is stored are in `strings/removing.rs`. A source that could not be removed because there is no keychain offers "Remove the source" a second time, and no line claims that a password stayed.
- **Repaired in T213:** after "Remove all but the password" the keychain is not asked once more, and the password stays as the person has chosen.
- **Shown against real servers and a real keychain:** `proof/s2.rs` on the difficult server; by hand with gnome-keyring 46.1: the entry is there after Save and gone after the removal, also that of a source this version does not understand, and closing its dialog gives the refusal.
- **Not in here:** saved queries and open transactions in the question before removing, because there are none yet (LIB, S7). Paused runs are not counted as running. A connection that the server ended while its tab was idle still counts.
- **Forms are tabs:** one for each source that is changed, one for a new source, one for each copy. What was added and not touched since goes as soon as the next new one is opened, or five sources leave five forms.
- **For T207:** the delete key, `⇧F10` and `⌘T` act only if the row of the source itself has the focus: `Sidebar::focused` looks at the handles in `Sidebar::rows`. Rows of the tree belong elsewhere, and then Delete on a table asks nothing.
- **For T213:** a copy keeps the group of its source; the form has no field for it yet, and its rows are in `sources/form/view.rs`. Entries such as "New group" go into `open_menu` of `sidebar/menu.rs`. `Delete`, `⇧F10` and the arrow keys look for the row that has the focus in `Sidebar::rows`, which holds only sources and is sorted by their id: a row that is no source must not be in there, as the last one of `sidebar/unusable.rs` shows, and the arrow keys need the order on the screen as soon as there are groups. A folded group can ask `sidebar/mark.rs` what each of its sources needs. While a source is removed its row stays, and `SetGroup` with it answers `TooLate`.
- **For T211:** the test of `proof/s2.rs` covers the form, the question, a removal and a restart. There is no keychain on that display, so every removal is refused first. To try a real one see `facts/store.md`.
- **To look at on a Mac:** the dialogs of the keychain at the first use, at a change and at a removal; the name of the app for passwords in the line about an entry that stayed; `⌫` on a row.

**T213 · Sources stand in groups** · `done` · **UI**
`app`, modules `groups`, `schema` and `sources` · SRC-8 · after T207, T209
- **Done when:** a source gets a group in the form, with `⌘G`, from the menu and by dragging. Groups fold and stay folded after a restart. Renaming, joining and ungrouping change all their sources or none, and Undo brings back exactly what was there. A folded group says what its sources need. Who uses no groups sees no difference. A source with PROD keeps its mark and its safety in every group.
- **Where it is:** `groups/` has the order for every list of sources and the field that chooses a group, in the form and over the tree. `schema/group.rs` is the row of a group, its name, its menu and Undo, `schema/drag.rs` moves a source with the mouse, `sources/form/group.rs` is the field of the form. A new list of sources takes `groups::in_order`.
- **Decided on the way, not in the mockups:** Undo is also offered after a plain new name and after one source was moved, and the foot says what happened. Something that a folded group says and the design does not have is "removing". A group cannot be changed while one of its sources is being removed, and the foot says so. Leaving the field of a name with the mouse keeps a new name, but puts nothing together: that needs Enter. Undo after a move folds the group again that had unfolded for it.
- **The keys:** `⇧F6` stays the command of a tab, and the tree answers it only on the row of a group. `⌘G` and `⌘Z` of the tree are free while somebody types, so the editor can still have `⌘G` for "find next".
- **Without groups nothing differs:** ten pictures of the tree, its filter and its faults in both themes are the same as before, pixel for pixel. The form has one field more, and the menu of a source one entry, as the design wants.
- **For T211:** the test of `proof/s2.rs` covers the form, `⌘G`, dragging, a restart, putting two groups together and Undo. `tree` there says what a person sees of the groups.
- **For T2013:** the mark "1 gone" of a folded group is not there, because nothing in `core` says so yet. It is one more `Need` in `schema/rows.rs`.
- **To look at on a Mac:** `⌘G` and `⌘Z` in the tree, and what hangs at the mouse while a source is dragged.

**T210 · A second start brings the first window forward** · `done`
`desktop`, `run_with` in `app` · APP-1 · after T201
- **Done when:** two starts at the same moment leave one process. After a crash, the left-over lock does not block the next start.
- **How:** `desktop/src/single.rs`. `tandem.lock` in the data folder says who is first, and the first one listens on `tandem.sock` beside it. The second asks before it has a window, and ends with 0 and without a word. Measured: after 0.12 s.
- **If the first one hangs,** the second opens its window after 3 s† and says "Tandem is already open", as before. It ends with 1 when the person closes it, because a message that leaves by itself may not have been read.
- **The store keeps its own lock.** It decides alone if the disk takes over 0.3 s† or the folder cannot hold a lock or a socket. Then nobody can ask, and a second start says so in its window.
- **On another workspace** the window stays there, and openbox only marks it. GPUI cannot ask for more, see `facts/gpui-kit.md`.
- **For T308:** it can find the app on the same socket, and that answer is never out of date, unlike the file with a port in `MCP.md`, which a crash leaves behind. It needs a second word beside `show`, which tells the port and does nothing, and a decision where `cli` learns the folder: `data::folder` is in `desktop`. Never take `tandem.lock` to find out whether the app runs, or a start in that moment believes that it is the second.
- **Two displays of one person,** such as a remote desktop beside the local one: the window comes forward on the first display, and the second start ends without a word. A person at the second display sees nothing happen. Left like that, because Linux comes after the Mac.
- **Tried by hand only:** another person of this machine, who gets no answer from our socket, and whose answer we do not believe. That needs root.
- **To look at on a Mac:** `open -n` twice, once with the window in the Dock and once with another app in front.

**T212 · SQL is coloured as PostgreSQL reads it** · `done` · **UI**
`connector-api`, `connector-postgres` module `language`, `app` module `editor` · EDIT-1 · beside T201, moved here from S11 by the user's wish on 2027-01-01
- **How:** `gpui_base::input::InputHighlighter` takes our own colours, so `tree-sitter` is not needed. The rules are those that `language/split.rs` already follows, and the trait `Language` gives them to the editor, because the filter of a log source needs its own in S13.
- **Done when:** comments inside each other, `$tag$`, `E'\''`, `U&''`, `"Order Items"` and text that is still open at the end are coloured as PostgreSQL reads them, compared with its scanner on random texts. `name`, `type`, `status` and `value` as columns stay plain, and the words of everyday statements do not. With 50,000 lines a key is drawn within one frame, also when it opens a comment on line 1. Composing Telex, the bracket and the underline of an error stay as they are.
- **The rule:** words that PostgreSQL reserves are keywords, unless they stand behind a dot or `AS`, where any word is a name. Every other word is a keyword only beside the words it belongs to in the grammar, such as `BY` behind `PARTITION`, and a name everywhere else. The places are one table, `language/words.rs`; 48 everyday statements in `language/tests/color.rs` show it, keywords written large.
- **Names on purpose:** types and functions, also `bigint` and `coalesce`, which have a grammar of their own. The mockups colour `count` and `timestamptz`; here they are plain. `:name` gets its colour with EDIT-4.
- **Open:** the rows behind `COPY … FROM stdin` and the commands of `psql` are coloured like SQL. `UPDATE` below a statement without its semicolon is plain, because PostgreSQL reads one statement there. Some words need the next one on the same line, such as `NULLS` its `LAST`.
- **Measured** in a release build on four cores that were busy with other builds, a key in 50,000 lines and its frame, 200 times: median 2.1 ms, 95 % within 7.5, longest 14.2. When the key opens or closes a comment on line 1: 3.5, 10.4 and 25.6. So the longest one is a frame late. It uses the few colours of `FakeLanguage`; `cargo run --release -p tandem-app --example measure` prints it first.
- **For S13:** `Language::color` reads one line and gets what it returned for the line above. `Runtime::language` hands it to `app`. A tab that changes to another kind of source needs new `Colors`; `Editor` makes them once.
- **For every test of the editor:** `FakeLanguage` colours a few words only, and so does `examples/look.rs`. For PostgreSQL's colours, look at the real app.

**T215 · Quitting loses no text, and S2 looks as it was designed** · `done` · **UI**
`app`, modules `shell`, `sources`, `status`, `parts`, `theme`, and one method of `runtime` · TAB-2, APP-5, SRC-1, SRC-2 · after T213
- **Quitting:** `shell/leaving.rs` has the questions, `shell/storage.rs` what the disk says, `shell/mod.rs` every way there, and `Desk::unsaved_tabs` says which texts and names the disk does not have. It compares with `Runtime::saved_tabs`, the last state that the disk took. A caret, a place in the bar or an emptied text asks nobody. A closed tab counts, because it can be opened again. `Desk::unsaved_sources` does the same for sources and compares with what the disk took of them (`desk/on_disk.rs`). `Workspace::is_saved` is not enough for that: it says "saved" until the disk has answered, and "not saved" also if only our note about the password was refused.
- **The window goes only if the disk has everything at that moment.** An answer of the disk can be older than the last letter, so after it `Leaving::next` looks again and saves once more. `tests/ui/leaving/newest.rs` plays random orders with a disk that works once and fails again; `FROM` and `SEEDS` play others.
- **Decided on the way:** quitting tries to save first, also if nobody knows of any trouble yet: a disk can have become full with the last letter. The human is asked when that fails or takes longer than 0.3 s. A form of a source with something typed asks first, when quitting and with `⌘W` (`sources/leave.rs`, `tabs/forms.rs`).
- **Production:** a copy or a change whose label or host newly reads as production preselects it (SRC-4), see `sources/form/existing.rs`.
- **Not in here:** "Save as a file…" in the question (LIB-4). On a Mac, Quit in the menu of the Dock and logging out end the app without a question, see `facts/gpui-kit.md`.
- **For T301:** what else would be lost goes into `Leaving`. Its `of` decides whether there is anything to ask, and `next` whether the app may go by itself.

**T211 · Proof of S2** · `done` · **UI**
`desktop`, and what the walk found in `app`, `core` and `connector-api` · all of S2 · after every other task of S2
- **Done when:** the four points of [a proof task](#what-holds-for-every-task) hold.
- **Where:** `proof/s2.rs` has one test or more per check, and the table at its top names the ordinary tests that prove what a display shows no better. New here: a monitor that is gone (APP-1, on a display of its own without a window manager), 5,000 tables with 400 partitions on 15 to 19 (SCH-1, SCH-3), and the colours of SQL as pixels in both themes.
- **Repaired:** a tooltip lay over the menu of a tab. Two cut tabs of one name lost the number that tells them apart. The tab on top slid out of view when its name grew. A tab without any text said "Run again" after a restart. `Language::name` writes the name of a table with its quotes, so nobody cuts it out of a statement any more.
- **Measured:** on Linux, 4 cores that were busy with other builds (load 16 to 20). The release is 90 MB, 66 MB without its symbols and 25 MB packed. In 11 starts with priority its window was there after 191 to 275 ms and its first picture after 580 to 656 ms, as in S1. Without priority it took 2.2 to 3.9 s on the same busy machine. The proof of S2 takes 11 minutes there, without the builds.
- **For the design:** the smallest window is 1240 × 680, so 1024 px cannot be reached. The number of a tab can go to another tab when one to its left takes the name.
- **For T308 and later proofs:** on a busy machine the display has a window before the app knows it. Whoever presses a key right after the start waits for "window open" in the log.
- **Not tested here:** macOS with its monitors, its keychain and its input methods, Wayland, and the width of the sidebar in the release build. That needs no idle machine: see "measuring" in `facts/cargo.md`.

**T216 · What the walk through S2 found is repaired** · `done` · **UI**
`core`, `runtime`, and in `app` the modules `grid`, `editor`, `schema` and `errors` · RUN-1, GRID-1, EDIT-3, SCH-1, SCH-3, SRC-8 · after T211
- **Done when:** each point has a test that failed before. A run without an answer from the server leaves the rows that were there. `'Hằng'` is right with Unikey. What is found after "Read public too" is chosen. `+` begins in the group of the selected row. A second click opens only what the first one chose. A hint below an error names a table only where the error is about a table.
- **How:** `Workspace::rows_before` is the run whose rows stay, see architecture 10. `Catalogs::missing` takes `Sought`, which says what the server looked for. A type is also looked for among the tables, because each one is a type.
- **Changed for brackets too:** who types `(` behind a composed word gets `)`, as without an input method.
- **Also in here, a part of T215:** a tooltip in the tree says only what its row does not, and never lies over a message. Ligatures are off in the tree, in its foot, in tooltips and in errors. Nothing stands behind the question for a password. Menus have the edge `line-strong`, blue buttons are bold, and what stands in an empty field is `text-3`.
- **For every field:** `parts::field` and not the kit's `Input::new`, which in dark mixes a ground of its own and takes none from a theme. The fields in `sources`, `tabs` and `groups` do not use it yet.
- **For T209:** the keychain is still chosen in the question for a password after it has refused.
- **Left for S7, with RUN-6:** after a crash a tab does not say that its statement was still running. For a statement that reads this is harmless.
- **Left for S7, with SRC-3:** "Close 1 idle session" counts a connection that the server has ended while its tab was idle. Nobody hears of that before the next run. `Session` in `connector-api` needs a method that waits for the end, as `closed` in `connector-postgres/src/connect/way.rs` does for a helper program, and `Seat` in `runtime` has to wait for it between two runs and tell `SessionChanged`.
- **Not tested:** the quotes on a Mac.

**T217 · The system schemas can be opened** · `done` · **UI**
`app`, module `schema` · SCH-1 · after T216, before T2011. Found when the design was compared with what is built: they are hidden, and nothing shows them.
- **Done when:** one folded row "System schemas" stands at the end of every source and holds `information_schema` and `pg_catalog`. `pg_toast` is nowhere, although `is_system` is true for it, so the row goes by the two names. The filter looks in there in the three cases of `DESIGN.md`, and offers "Read them too" only in two of them. `pg_stat_activity` opens from the tree on 15 to 19. What an agent may see of them is decided in T307, not here.
- **How:** `schema/system.rs` has the two names and decides what the filter takes from them, for the tree and later for the search in `⌘K` and `⌘P`. The row is `What::System`, its key `Key::System`.
- **Decided on the way:** if only one of the two was read, the sentence and the button name the other: "information_schema is not read yet, so nothing of it is here." While your own schemas are still being read, nothing of the system stands there as "nothing else", or the first hit would go again under the hand. A source that was never opened does not stop the offer.
- **The sentence below an error** knows them too, as soon as somebody has read them. `lower(1)` says nothing of `pg_catalog`, where the server looks by itself. A table that somebody here has made is named before one of the same name in `information_schema`.
- **Checked against the servers:** every table and view of both schemas opens on 15 to 19 and has the columns that the tree shows, without the views about NUMA, which the server refuses on a machine without it. Every function and type is found by the name that `⌘C` copies.
- **Measured:** nothing of them is read before somebody opens one, and then only that one. With 5,000 tables of a person the row makes no difference that shows: 0.6 to 4 ms for all rows in a debug build, with and without it.
- **They are not in the way** (found in the review of S2). After a DDL `want_contents` reads them last, because only another version of the server changes them. After "does not exist" they are read only if the name can be written with one of them, also when `pg_catalog` stands in the search path: all of it took 66 to 80 ms each time, and the sentence said that `pg_catalog` has no `order_notes` either. Looked at on 15 and 19, as a role whose search path has `pg_catalog`: now only `public` is read, and after "Read again" the order is `public`, `information_schema`, `pg_catalog`. A DDL of the person cannot be tried there yet, because this version only reads.
- **If the role may not look into one,** the filter says so when the text begins like its names, with the source and without a button. Its row says it too, but that is folded away.
- **Proof:** `sch_1_and_sch_3_a_view_of_postgresql_opens_from_the_tree` in `proof/s2.rs`, on 15 to 19. In the proofs a source is found by its words, because the store does not number the first one 1.
- **Not tested:** both schemas as an ordinary role. By hand, such a role may not read about 20 of their tables and views, and their rows do not say so before the server refuses.

**T218 · The keychain says for whom a password is** · `done`
`store`, module `entry`; `runtime`, module `passwords`; two methods of `SourceStore` in `core` · SRC-2 · after T215. Found in the review of S2: an older copy of `tandem.db` named the old host, and that host got the new password. A backup, a copied folder and `tandem-version-1.db` all do that.
- **Done when:** a password is handed out for the host, port and role that it was given for and for no other, whatever our own file says. An older copy of the file, and the one from before an update, lead to one question. The random orders in `restarts.rs` bring back any file that there ever was.
- **How:** an entry is one line, `{"host":"db.example.com","port":5432,"role":"reader","password":"…"}`. `store/src/entry.rs` writes it and is the only place that decides whether it fits. `password` and `save_password` take the login, so nobody can forget to name one.
- **An entry without a login,** as Tandem wrote it until now, belongs to nobody. Whoever tried a version before this one types each password once more.
- **Two copies of one data folder** share their entries. If they lead to different hosts, each asks again after the other one has stored its password.
- **For T2012 and T2013:** an instance that got another address keeps its password only if somebody takes it along. How is in [ADR 9](adr/0009-instance-by-name.md). It is work in `runtime/src/passwords/`, which neither of the two names yet.
- **For a fake keychain in a test:** keep the login beside the password and compare `password_login()` (since T2002, because `is_same_login` also knows instances). Otherwise the test shows something that the real one does not do.
- **Not told:** if the entry is for another login and the keychain refuses to let go of it, "Forget the password" does not say that one was left behind. Removing the source still says so.
- **Not tested:** the keychains of macOS and Windows. Their limits are in `facts/store.md`.

**T219 · A promise about time measures our time** · `done`
tests of `runtime` and `connector-postgres` · after S2. `filtering_5_000_tables_takes_under_100_ms` and `a_shorter_limit…` failed for five people on a busy machine and passed alone.
- **Done when:** a test that promises a time counts what its own thread has computed and not what it waited for a core. The limits stay as they are.
- **How:** `testkit::Watch` measures the thread that starts it. On a Mac it is the clock, so a promise is checked more strictly there and never less.

**T220 · What the last review of S2 found** · `review` · **UI**
`app`, modules `desk` and `shell`; `runtime`, module `passwords` · TAB-2, SRC-8 · after T215
- **Done when:**
  - A refused group of a source that this version cannot read is named when quitting and saved again like any other. The store of the tests asks the disk for such sources too, or nobody notices.
  - A password that was entered for a source that the disk refused is stored together with the source when there is room again.
  - Two rules are held by a test that fails without them: `has.group == source.group` in `desk/on_disk.rs`, and the clock of 300 ms in `shell/leaving.rs` that tells the window.
  - `in_any_order_nothing_goes_that_nobody_gave_up` passes with `FROM=5000 SEEDS=80`: its player looks whether the window is still open after each step.
  - Saving a source that hangs does not say "Trying…" for longer than a text does.
- **How:** `desk/on_disk.rs` compares the sources that this version cannot read too. `Desk::save_sources_again` collects what the disk lacks and sends `SaveSourcesAgain`, because no other command saves a group that stays as it is. When the disk has taken a source, `Desk` asks `Runtime::store_refused_password`.
- **The keychain gets a password only if the last thing that the human said about it was to keep it.** Only `State::refused` in `runtime/src/passwords/login.rs` knows a password that waits for the disk: this one password with its login, and not whatever the source has by then. Forgetting, another password, "until you quit", another server and the wish to remove the source each end the wait, also if the removal fails. So does a keychain that has refused: nobody gets that question twice. At first `Desk` guessed it from the state "only this session", which has other reasons too, and a deleted password came back. `tests/ui/password/kept.rs` says all of this in random orders; `FROM` and `SEEDS` play others.
- **Where the password is, is written down later too.** If the disk refuses only that note, `save_sources_again` has it in its next round. It is still no reason to ask anybody when quitting.
- **Not in `runtime`:** patience with a source that hangs is in `shell/storage.rs`. The runtime has one answer for each save. A second one, "late" and later "saved after all", could be taken for the answer to a newer save of the same source, because `SourceChange::Saved` does not say which one it means.

**T221 · An older password is worth nothing once another was typed** · `done`
`runtime`, module `passwords` · SRC-2 · after T220. Found in the review of T220, and older than it: the keychain asks its own question and keeps its thread, the server refuses the password that waits behind it, the human gives another one "until you quit", and then the older one went in. It stayed if somebody quit at once, if the server refused the other one too, or if the keychain did not give it back.
- **Done when:** the keychain is free again and has nothing of it, in both places where it can have waited: behind another errand, and in the hands of the keychain. The source does not stay at "Saving". Tested with both answers, and with a server that takes, refuses, or has not answered when the app ends.
- **How:** an answer notes the newest order to save as `given_up`, because nothing follows it until a server has taken the answer. `is_wanted` decides when the keychain gets to it. Then the source has no password, and not "only this session", or the interface would offer to store the one that the server has refused. It is not tried again either, because a server can count that.
- **What is in already goes again.** Nobody can take a question of the keychain back, so the password is stored when the human says yes to it. If it is not wanted by then, it is taken out at once, and if that fails, the source says that a password was left behind. This is so after every newer word, also if a newer password waits for the disk. Another host is the exception (T222).
- **Not tested:** the real keychain.

**T222 · What the disk says about the keychain is so** · `done`
`runtime`, module `passwords`; two effects in `core` · SRC-2 · after T221. Found in its review, and older: the disk was full, somebody gave a source another host, and then chose "Quit without saving". The next start had the old host, said that its password is in the keychain, and found nothing.
- **Done when:**
  - After another host, port or role, the old password goes only when the disk has the source like that. Until then the source shows that it has none, and says nothing of one left behind. "Forget the password" and removing the source do not wait.
  - Back at the old host the source still has no password, and then there is none in the keychain either. One that was typed for the new host takes the place of the old one and stays.
  - If the keychain refuses a newer password, or does not give back one that came in too late, the source says that one is still there.
  - `in_any_order_the_keychain_gets_only_what_was_to_be_kept` looks at the next start too: what the disk says is in the keychain has to be there, unless somebody let go of it.
- **How:** `Effect::ForgetPassword` says when (`Forget::Now` or `OnceSaved`), and `Effect::SavePassword` whether the keychain has an older one, which the runtime cannot know of an earlier session. The worker of the keychain waits beside its other work until the disk has the source (`Disk::until_saved`), and looks once more when the app ends. `moved` in `login.rs` also covers a password that the keychain had in its hands when the host changed, and the answer "until you quit" at the new host.
- **An answer whose run was cancelled** may never have reached a server. Nothing comes of it then, and the random play no longer counts on it (seed 9016).
- **Known, and left like that:** only the form of a source says that a password was left behind, and the next start does not know it any more.
- **Not tested:** the real keychain.

**T224 · Tests about restarts wait for events, and a password left behind is said** · `todo`
`runtime`, module `passwords` and `tests/runtime/restarts.rs` · SRC-2 · after T222. Found in its review.
- **The tests:** four of them wait 50 ms of real time for a write, and fail on a slow disk although the app is right (the next start asks once more, as documented): `an_older_copy_of_the_file_gives_the_old_host_no_newer_password`, `a_password_for_a_source_that_nobody_has_used_yet…`, `a_new_host_never_gets…` and `the_same_if_the_app_ends_in_order…`. The first two can wait on the paused clock. The other two hold the keychain, so they wait for the state on the disk.
- **Left in the keychain, and nobody says so:** the keychain is busy, the disk takes a new host and refuses the next one, and somebody quits without saving. Or an instance has moved, and the human declines or the keychain refuses the new password (T2012). No start reads such a password.

**T223 · A group keeps its spelling over a start** · `done`
`core`, module `workspace/groups` · SRC-8 · after T220. Random orders found it. The disk refused to rename "prod" to "Prod", took one of the sources later, and somebody quit without the rest. The next start calls all of them "Prod". Once the first one had left the group, the start after that said "prod", though every save had worked.
- **Done when:** what a start has spelled like the rest of its group is saved with the first command after it. A source that is being removed is left out, or it would come back, and gets its turn if it stays. If the disk refuses, those sources count as not saved, like any other.
- **How:** `with_one_spelling` returns the sources that had another spelling, and `Workspace::apply` adds one `SaveSources`. Every random play starts with such a disk.
- **A seed of `any_order` is good only as long as the steps are made in the same way.** T2002 added some, and an older seed now plays something else and passes also without the repair. So each fault gets a test in plain steps too. The one about a run that pauses without a row, and then loses its source, is in `rules.rs`.

## G1 The databases of a Google Cloud project

`T2001 | T2004 → T2002 | T2003 | T2005 → T2006 | T2008 | T2016 → T2010 → T2007 | T2009 | T2012 → T2011 → T2013 → T2014 → T2015`

Screens: `google-cloud`, `google-again`, `google-states`. Where the code lives and who starts a process is in architecture 9, the new types in architecture 7, the password in [ADR 9](adr/0009-instance-by-name.md). `scripts/worktree.sh T2001` works as always and calls the branch `s20/T2001`.

**What L1 needs comes first:** T2002, T2003, T2008, T2016, T2010. After T2010 the rest of G1 and the tasks of L1 run beside each other: G1 is then in `connector-postgres`, `runtime/cloud` and `app/google`, L1 in `connector-gcloud` and `app/logs`. T2007, T2009 and T2012 may start earlier if a place is free, but never before one of the five.

**What everything waits for:** T301, T2003, T2016, T2010, T2011, T2014. T2001 and T2004 can start beside S2.

**Before everything else: T2001, T2002, T2003.** They change what existing code builds and takes apart, for B1 as well, so nobody meets it twice. T2001 only adds files and waits for nothing. T2002 and T2003 wait for T301, because all three change `core` and the headless `Workspace`, and for the last task of S2 that changes `app`. Three tasks of S3 read columns or `SourceConfig` and start after them: T304, T310, T314. T302, T305, T306 and T308 need not wait. What B1 adds comes in T2101: new variants and methods, for which a few places in `app` and `runtime` get a line.

**Beside S3, without slowing it.** While S3 is open, G1 and L1 together have two of the four places, and one of the two that compile `app`. The other ones belong to S3, and if it needs one more, it gets it.

| Both change | G1 | S3 | Kept apart by |
| --- | --- | --- | --- |
| `core`: sources, commands, `Stored` | T2002, T2008, T2012 | T301 | T301 is merged first. After it, no task of S3 names `core`. |
| `connector-api`, `catalog.rs` | T2003 | T304, T314 | T2003 is merged before they start |
| `store`, migrations | T2008 | T305 | Whoever is merged first takes the next number, the other one renumbers |
| `runtime`: `Parts`, `effects.rs` | T2008, T2016, T2009 | T304, T315, T317 | Modules `cloud` and `agent`. In the shared files each adds lines. |
| `connector-postgres` | T2007, module `connect` | T314 to T316, modules `catalog`, `read`, `facts` | Modules |
| `app`, `sidebar/menu.rs` | T2013 | T310 | One after the other, T310 first if both are ready |

**What the screens share.** T2010 takes these out of the form for PostgreSQL before it builds anything new, and the tests of that form stay as they are.

| Part of `app` | What becomes of it |
| --- | --- |
| `parts/*`, `tabs/find.rs`, `sources/rows.rs`, `sources/field.rs` | Used as they are by all three screens |
| Proposing an environment with its reason, and a name that is free; the password field; the group field of T213 | Leave `form.rs` for files of their own in `sources/` |
| `tabs/forms.rs`, which holds a `SourceForm` | Holds one of several pages. Closing, order and focus stay there. |
| Account and project (`google/pick.rs`), texts for refusals (`google/refused.rs`) | New here. The form for BigQuery uses both unchanged. |
| The forms themselves | Not shared. BigQuery gets a form beside `SourceForm`, and no branches inside it. |

**The smallest G1 that helps somebody** is GCP-1, 2, 3, 4 and 6: everything but T2012 and T2013. A person then picks a project, ticks databases, types one password and has its sources in a group. Each source knows its instance from the first day, and the look is stored, so "Look again" can follow in any later slice and finds them. Its entries stay hidden until then. Nothing smaller is useful: a list that makes no sources is a screen to copy addresses from.

**T2001 · Types for Google's programs and what they find** · `done`
`core` and `connector-api`, a new file `cloud.rs` in each; `FakeCloud` in `testkit`; the empty crates `google` and `connector-bigquery` · all of G1 · waits for nothing
- **`core`:** `InstanceName`, `InstanceLink`, `Way`, `GoogleCertificate`, `CloudRefusal`. **`connector-api`:** `Cloud` and what it returns: besides addresses, kind and state also labels, which regions were silent or that this cannot be known, how many instances Tandem cannot open, and why one needs a proxy.
- **Careful:** nothing that exists changes here. `Debug` leaves out every name, address and account.

**T2002 · A source is not always an address of PostgreSQL** · `done`
`core`, and every place that no longer compiles · GCP-3, GCP-5, BQ-1, BQ-11 · after T2001, T301, T213
- **Brings:** `PostgresConfig::instance`, `SourceConfig::BigQuery`, `PasswordState::NotNeeded`, `ConnectCause::{Cloud, NoAnswer}`, the command `FollowInstances`, and the questions same login, same database, same place.
- **Done when:** a table in the test has every pair of ADR 9: a new address from Google keeps password, mode and masks; one typed by hand, another role, the same name with another id and a missing id do not. A `ChangeSource` that claims Google's word for another host is stored as typed by hand. `FollowInstances` changes all its sources or none. Sources stored by today's version read as before. No command and no file gives a BigQuery source another mode than Off, and a tab that changes to one is not in the next `Snapshot`.
- **Careful:** decide each place with a `match` that names both kinds, never with `_`, so that the next kind is an error again. Nobody can make a BigQuery source before B1. One that a newer version stored says "This version cannot open it".
- **Three questions, and each place asks the one it means:** `is_same_login` (may the password stay), `is_same_database` (may what agents are allowed stay), `is_same_place` (do sessions and catalog still hold). `password_login` is what an entry of the keychain says: host, port and role, never the instance, and `None` for BigQuery.
- **For every form (T2011, T2013):** what a human typed goes through `SourceConfig::typed_over` before it is compared, tested or sent. It keeps the instance and turns its way to `ByHand` if host or port differ. `core` and `Runtime::test_change` do it again, so a form that forgets it shows the wrong words and leaks nothing.
- **A source never changes its kind.** `ChangeSource` to another one is `Rejection::OtherKind`, and a password for BigQuery `NeedsNoPassword`. `FollowInstances` for another instance, or with an address typed by hand, is `OtherInstance`.
- **Until T2012 takes the password along,** a followed source says "in the keychain", the keychain hands out nothing for the new address, and Tandem asks once. What is held in memory goes to the new address at once. The test that changes then is `what_only_the_keychain_has_is_asked_for_once` in `runtime/tests/runtime/instances.rs`, and `moved_from` in the random orders of `core`. The random orders in `runtime/tests/runtime/restarts.rs` do not know `FollowInstances` yet, and T2012 adds it.
- **For T2112:** two places are for the time without a connector, and both go: `can_be_opened` in `store/src/sources.rs`, which shows such a source as one that this version cannot use, and `runtime/src/connectors/not_built.rs`, in case one gets further.
- **`ConnectCause::NoAnswer` and `Cloud`** have the words of "Tandem could not connect" with what was said below. Nothing reports them yet: T2007 is the first, and T2010 and T2115 give them their own.

**T2003 · The contract fits a server without sessions** · `done`
`connector-api`, and every place that no longer compiles · GCP-3, BQ-2, BQ-6 · after T2001, T301, T213, beside T2002
- **Brings:** `Connector::databases`, the three new `Capabilities`, `cancel` as a time that `runtime` then waits, `DatabaseCause::Cancelled`, `SourceReport` for both kinds, `CatalogScope::Relation`, columns and numbers of tables that are not known yet, nested fields, size, partition column, clustering and `days`.
- **Done when:** nothing looks different: the pictures of S2 are the same, and a cancel on 15 to 19 ends as `Cancelled` while an administrator's `57014` does not. In the fake catalog a table with unread columns is found by its name, and nothing says that it has none.
- **For everybody who reads columns (T304, T314, T310):** `Relation::columns` is an `Option`. `known_columns()` gives those that are known. Who decides something from "no such column" asks for `None` first, because that means "not read". The search of agents (T304) and the list of masked columns (T310) leave out what is `None`. Before agents get a source with such tables, both have to say what is not read.
- **Whoever makes a `Relation`** writes `..Relation::new(relation, kind)`, so the next field breaks nothing.
- **A connector says itself that a run was cancelled,** with `DatabaseCause::Cancelled`, and only if Tandem asked for it. Without that the run counts as failed, and `contract::check` says so. `CANCEL_PATIENCE` is gone: the time is `Capabilities::cancel`.
- **`Connector::databases`** answers a fault of ours until T2007 writes it for PostgreSQL. The fake has `set_databases`, for T2009.
- **For the logs:** `cancel`, `password`, `test` and reading fit. Three things are missing, and each is small while nothing depends on it. A source cannot say that it has no catalog, so the tree would say "This database has no tables yet": that needs one more of `Capabilities`. `Findings` and `SourceConfig` need a third kind, and the compiler names each place. What a run costs in requests has no place in `RunLimits` and `RunSummary`, and the range of time none in `Statement`. Older entries are a run of their own with another range, and not `rows_later`.
- **Written and tested, but nobody fills it before B1:** `Column::fields`, `Relation::{size, partition_column, clustering, days}`, `CatalogScope::Relation` and `Findings::BigQuery`. **Left for B1** is what the next three points name.
- **For T2101:** nothing says yet that a dataset has more tables than the 50,000 of BQ-2. That is a field of `Schema`, and the tree needs words for it.
- **For T2106 and T2112:** `contract::check_catalog` reads each table alone, compares it with the one in the list, and checks `days`. `FakeConnector::tell_columns_later` makes the fake such a server.
- **For T2116:** unfolding a table whose columns are `None` has to ask for `CatalogScope::Relation`. Until then the tree says "The columns are not read yet.", and nobody can get there, because no connector has such tables. The search does not know `days`: `events_20270101` finds nothing while the row is called `events_*`.

**T2004 · A fake `gcloud` records what it receives** · `done`
`testkit`, folder `google` · GCP-1 to GCP-6 · waits for nothing
- **Done when:** one script in Python, without outside modules, plays each case of `facts/gcp-databases.md` section 2 letter by letter, and also: 2,000 projects, a silent region, broken JSON with exit code 0, never answering, and a child that goes on when only its parent is ended. It asks whether it should switch an API on, and does so if a call lets it. Arguments, environment, input, start and end of each process are on record. Two tests at once do not see each other.
- **Also:** the stand-in for Google's API that the facts were measured with comes into the repository. With it the real `gcloud` of this machine answers the same calls, in a test that is marked ignored. That is the only proof that Google's program takes our arguments.
- **Careful:** the real one runs with an empty configuration folder of its own, and the test refuses to start if one endpoint does not point to this machine. All names are invented.

**T2005 · Google's programs are found, called and ended** · `done`
`google`, modules `find` and `call` · GCP-1, GCP-6 · after T2001, T2004
- **Done when:** a login shell that hangs costs 3 s and not more. A chosen file that does not work is named, and no other program is taken. At the time limit, when the answer is dropped and when the runtime ends, no process of the group is left after 1 s†, the child of the fake included. A token in our environment does not reach the child. A marker in arguments, output and errors is not in the log.
- **Careful:** the child gets our environment without what the facts remove. `CLOUDSDK_CONFIG`, `CLOUDSDK_PYTHON` and the settings of a proxy must pass. Like the token, `CLOUDSDK_AUTH_ACCESS_TOKEN_FILE` and `CLOUDSDK_AUTH_CREDENTIAL_FILE_OVERRIDE` win over the account that we name (source, `core/credentials/store.py`, not in the facts yet), so they go too.

**T2006 · Accounts, projects and instances are listed, and a refusal is told apart** · `done`
`google`, module `lists` · GCP-1, GCP-2, GCP-6 · after T2005
- **Done when:** each line of the table in the facts becomes its own `CloudRefusal`, and Cloud SQL's "does not have permission" becomes "API is off" if that is the reason. Only "not found" says that an instance is gone. On record are only the calls listed in the facts, each with account, project and all three locks. The real `gcloud` gives the same against the stand-in for the API.
- **Careful:** in Cloud SQL `PRIMARY` is the public address, and `OUTGOING` is none. An authority of unknown kind counts as shared. Shared without a DNS name cannot be checked, and the row says so.

**T2007 · PostgreSQL is reached as Google names it** · `todo`
`connector-postgres`, module `connect` · GCP-3, GCP-4 · after T2002, T2003
- **Done when,** on 15 to 19: `databases` has those that the role may open, without templates and Google's own. An address that stays silent ends as `NoAnswer` after 3 s, while a server that answers slowly has the usual 15 s. With an authority of its own an instance passes at any address. With a shared one and another DNS name it is refused, and the server's log shows no login. A wrong password is one failed login.
- **Careful:** `Tls::proves_the_server` takes an authority of the source for one that belongs to this server alone. For a shared one only the name proves it. A file that the human chose wins over Google's.

**T2008 · A look at a project is remembered** · `todo`
`core`, `store` · GCP-1, GCP-5 · after T2002
- **Done when:** the chosen program, the last five projects and the look of each project are there after a restart. An answer with a silent region, or from one service only, takes nothing out of a look. If the table cannot be read, looks are empty and every source works. A file of today's version is taken over.
- **Careful:** `instance` is a new field inside `given_for` of the table of policies, so the migration counts for that too (architecture 11). Nobody can find an instance before T2011. `BigQuery` never stands in there, because nothing can be decided about agents for such a source.
- **Until then** an older version that changes the settings of a linked source loses the link without a word (ran). With the migration it refuses the file.

**T2016 · The runtime lists accounts and projects** · `todo`
`runtime`, module `cloud`; `Parts` and its one line in `desktop` · GCP-1, GCP-6 · after T2003
- **Done when,** with the fake: accounts and projects reach the one who asked, and each refusal as its own `CloudRefusal`. Closing the tab ends the call and its children. Starting Tandem starts no process. This was a part of T2009. Logs need no more of Google's lists.

**T2009 · The runtime looks and signs in** · `todo`
`runtime`, module `cloud` · GCP-2, GCP-3, GCP-4 · after T2016
- **Done when,** with the fakes: one service is refused and the other one's list is there. Of ten ticked instances at most 8 are signed in to at once. What fails before the password leads from the private to the public address, a refused password does not. Instances that are missing are asked for by name. Closing the tab ends every call and every login. The password is in no log and in nothing that outlives the call.
- **Careful:** in another network, a private address can be a stranger's server. So its certificate is checked as the human chose, before any password, and the row says which address answered.

**T2010 · An account and a project are chosen** · `todo` · **UI**
`app`, module `google`, and what the table above names · GCP-1, GCP-6 · after T2002, T2008, T2016
- **Done when:** 2,000 projects are filtered within 100 ms†. A typed id works while the list loads and when it is refused. Each refusal has the text and the step of `google-states`, and after "Choose file…" it goes on from there. The entry is where the design has it, and nowhere else is Google mentioned.

**T2011 · Ticked databases become sources** · `todo` · **UI**
`app`, module `google` · GCP-2, GCP-3, GCP-4 · after T2007, T2009, T2010
- **Done when:** two clusters and one password take the keys that `DESIGN.md` counts, and no more. A second `↩` while signing in adds nothing. Of three instances one fails: two are added, the third stays with its reason. AlloyDB's certificate is asked about before any password is sent. Each environment has its reason; the table of GCP-3 is a table in the test. Closing adds nothing, and the password is gone.
- **Careful:** each source is an `AddSource` of its own with its own keychain entry, so what works is added.

**T2012 · Two looks are compared** · `todo`
`core` · GCP-5 · after T2008
- **The password does not follow by itself:** since T218 its entry names the old address. ADR 9 says how `runtime` takes it along.
- **Done when:** a table has each kind of change in the order of the design, and these: missing and not asked for is "could not be checked"; the same name with another id is gone and new, never a new address; an address typed by hand is not ticked; a new certificate authority at the same address is a change of its own. After applying everything, the same comparison finds nothing.

**T2013 · Look again** · `todo` · **UI**
`app`, module `google`, and `sidebar/menu.rs` · GCP-5 · after T2011, T2012
- **Done when:** the fake adds one, drops one, moves one, promotes one and changes one authority: five lines, and no source differs until Apply. The moved one then runs without asking for the password. A source that is gone has its mark and its reason, and can still be used. `↩` from habit applies nothing.
- **Also, found in the review of T2002:** a form that is open while its source follows keeps the old host in its field, Save becomes active though nobody typed anything, and two presses of Save take the source back to the old address and forget the password. Test says "Login refused" and not that the address has moved. The form has to take the new address, or say what happened.

**T2014 · Proof of G1** · `todo` · **UI**
- **Also:** `scripts/prove.sh` takes G, L and B with a number; today it knows only S. Real servers play the instances, one of them at an address that stays silent. The time until the window comes is the same as before, with and without a `gcloud`.

**T2015 · One look at a real project** · `todo` · **needs the user**
report, then facts · GCP-1 to GCP-5, and the risks of B1 · the commands at any time, Tandem itself after T2014
- **Done when:** the questions at the end of `facts/gcp-databases.md` have answers: above all whether the private address is reached and which certificate AlloyDB shows. Then one look with Tandem itself, over the usual network.
- **Best before T2105:** the free commands at the end of `facts/bigquery.md`. They need no Tandem, and whether the log of a real answer looks as described decides about ADR 8.

## S3 Claude Code sees what I see

Modes offered: Off and Draft. `T301 → T302 | T305 | T306 | T314 → T304 | T315 | T309 | T310 → T317 | T316 | T308 | T318 → T307 | T319 → T312`

**T301 · Types for clients, modes and masking** · `done`
`core`, `policy`, `runtime` · all of S3 · after S2
- **`core`:** `Client`, `AgentMode`, `SourcePolicy`, `PolicyGate`, `Verdict`, `MaskPlan`, `Snapshot`, `VisibleRows`, `AuditEntry` and the trait `AuditLog`; the commands `SetAgentMode`, `PauseAgents`, `SelectionChanged`, `ViewportChanged`, `ResultChecked`, `ClientSeen`, `ClientRevoked`.
- **`policy`:** `AgentValue`. **`runtime`:** the signatures of `AgentView`, `AgentError`.
- **Done when, in addition:** a full value does not fit by type where an `AgentValue` is expected.
- **Differs from the plan:** `MaskRule` and `MaskReason` are in `core`, because `store` knows nothing else. `Concern`, `Code` and `Reason` were planned for T501 and are there now. `ClientRevoked` comes from the human. New commands, because nothing else could do it: `AddClient`, `ChangeClient`, `SetSharing`, `SetMasks`, `FindMasked`, `CheckResult`, `AgentStorageChanged`, `AgentsSaved`, `StartAgentsOver`. `AgentView` has one function for all tools, so a step cannot be left out for one of them.
- **Closed until it is built:** a call for which there is no work yet passes the whole door and is refused at the end with `NotBuilt`. The tests that say so go with the task that builds the thing.
- **For T304:** `AgentView::call` has the first two steps. Recording comes before answering, also if whoever asked has gone. Look at the snapshot again after recording and before answering: an agent can be revoked and a mode lowered while the disk works. `Answer` and the text of an `AgentError` take our own words, ids, `Count`, `Flag` and `AgentValue`. No `String`, number or `bool` fits, because a value of a row can be each of them. So the names of sources, tables and columns and the text of a tab go through `policy` too. `Snapshot::tab` and `Snapshot::run` want to know who asks, and say why there is nothing. `Saving` already tells `AgentStorageChanged` for the rules, so an audit log that fails needs the same place, or "works" of one hides the trouble of the other. Nobody reports `ClientSeen` yet: collect it, and callers with a wrong token, and send it once a second at most, because 256 places lead to the interface. It says which token came and when, not when it was reported. Ids leave as text such as `tab_7`: they are larger than what JSON numbers can hold in many clients. `Catalogs::search` does not find columns, and the brief wants them.
- **For T306:** `AgentView::identify` for every request. Its error `source_unavailable` is no wrong token and must not count as one. `AgentError` is the JSON of the protocol, and `Answer::as_json` is sent as it is.
- **For T304 and T317:** if another number has to leave, such as an estimate of the rows, the place to go on from or the length of a value that was cut, give `Count` a function that takes what it is counted from, and not the number.
- **For T309 and T310:** beside the setting that hides tabs and results, say that an agent goes on reading the tabs that it has opened, also what the human types into them.
- **For T309:** `tandem_runtime::new_token` makes the token and its hash, and `AddClient` takes the hash. `Workspace::has_called` says whether the first call with this token has come. Calls are in `Runtime::last_calls` and `calls_since`.
- **For T310:** `SetAgentMode` answers `AsksFirst` for production until `for_production` is set. The next list may change what is masked, so `MaskList::going_with` names the copies that open together with an original, with the masks of now and not with those that the list was made with. `SourcePolicy::tables` says which tables are new. `SelectionChanged` and `ViewportChanged` count rows as they were loaded and not as they are sorted.
- **For T313:** its `Masks` cuts names at underscores only and cannot unmask. `connector-api` hands on `Masks` and `NameRule` of `core`, for columns and for keys in JSON.
- **For T314:** it also needs `connector-api`, `testkit` and `runtime`, because `Session` has no method for it. It carries out `Effect::FindMasked`, which `effects.rs` answers with an error today. After a catalog was read again, the runtime sends `FindMasked` itself; the list before stays valid until then. After a restart nobody sends it for a source that is in Draft, so agents would hear `source_unavailable` until somebody opens its catalog. `FoundColumns::new` prepares the answer and takes most of the time, so call it off the thread of the interface. In a tree of partitions, the reason belongs to the root.
- **For T315:** it also needs `connector-api` and `testkit`. It carries out `Effect::CheckResult`, and the first check inside `StartRun`; `cannot_check` in `effects.rs` stands for both. `CheckResult` can come while the run is still going on.
- **For T317:** the rows are in `HumanResults`, which stays on the thread of the interface. `AgentView` needs a way of its own to them.
- **For T318:** rules that could not be read are read again only by a restart. `StartAgentsOver` begins without them, for a human who has seen what that means; it is refused while there is something to lose. `Workspace::strangers` counts wrong tokens, and `in_the_minute_before` says whether ten came in a minute. `Workspace::comes_back` says what the human has closed and the disk has not taken, also while it is being saved. The line about our storage and the question before quitting show it already.
- **Quitting asks about it too,** since S2 is here: `Leaving` of T215 counts what the disk does not have of a client, a mode or a rule like a text, waits 0.3 s for the disk, tries again every 5 s and lets nothing go without it. `Workspace::comes_back` names what would be open again, `Workspace::is_forgotten` the rest: a new agent, another name, agents that may go on, rules that allow more. Both compare with what the disk can have and with what the next start does by itself, so what somebody took back is not named: `AgentsNotSaved` says what is there after an error, and `SaveSourcesAgain` goes through the workspace, because a saved source can change what the rules are about. `Runtime::save_agents_again` asks the disk; `save_again` is about the tabs alone, because each answer is the state of one of them. What a search has found out by itself is no decision and keeps nobody.
- **For T401:** pausing, revoking and lowering a mode do not stop runs yet, because agents have none before S5.
- **Cost of `Snapshot`:** 0.5 ms in a debug build for 60 tabs, one with 1 MB of text, and 1,000 older runs. Without an agent, nothing is copied.
- **Cost of the masked columns,** optimised: applying a new list takes 0.02 ms for 2,000 columns and 0.2 ms for 20,000. Preparing it takes 1.3 ms and 96 ms on another thread. Masking one more by hand takes 0.2 ms and 2.8 ms on the thread of the interface. Since then, each new list is also compared with what may be on the disk: 0.1 ms and 0.7 ms more in a debug build.

**T302 · Values are masked by rule, by origin and by content** · `done`
`policy` · SAFE-1 · after T301
- **Done when:** a table of cases covers names, rules by hand, unmasking, "made from a masked column", "not known", and JWTs, keys, card numbers and emails in text. In JSON, and in text that reads as a JSON object or array, a key that follows the name rules is masked at any depth and the rest stays readable. JSON that cannot be read, or that sits inside an array or a record, is masked as a whole. Nothing switches the content checks off.
- **Differs from the plan:** in a column of text, JSON that cannot be read is masked as a whole only if a masked key is in it. With the plan's rule `{1,2,3}`, `(1,"a b")` and `{see below}` would read `[masked]`, and people would unmask without reading. In a column that the server calls JSON the plan's rule holds. `NULL` in a masked column is a mask too, so `for_agent` gives `None` only where the agent may know that there is nothing. `Output::Unknown` is always masked.
- **For T304 and T307:** `AgentValue::of_tab` is for the text of a tab, which leaves as it was typed. Everything else that is no cell goes through `text_for_agent`: names, comments, titles, messages of the server, parameter values. Only `AgentValue::cut_to` cuts, and so always after masking.
- **For T313:** the keys in JSON follow the `NameRule` of the source. `for_agent` takes it, so the connector and the way out must get the same one.
- **For T315:** `policy` masks each `Output::Unknown`. For a source that masks nothing, say `Clean`. `Output::Json` is for what the server calls JSON, also in an array or a record, and for text that the statement casts. Other text can stay `Clean`: JSON in it is found anyway.
- **For T317:** mask off the thread of the interface, row by row, and stop when the answer is full.
- **For T313 and T314:** a column of booleans is never masked because of its name, and only the connector knows the type. Ask `Masks::reason_of_boolean` instead of `Masks::reason`, and `NameRule::word_in` not at all, also for a field of a composite type.
- **For T310:** the words beside the switch must not promise that every column with `token` in its name is masked: `input_tokens` is open.
- **Cost,** optimised, on a busy machine: a megabyte of log lines, JSON or pictures in base64 takes 0.02 to 0.08 s, a log with addresses, comments and backslashes in every line 0.6 s, because it is read in up to 18 ways, and the worst that we could make up about 2 s (a text that is packed again and again so that each way to read it shows another one, and that is masked as a whole in the end). Time grows with the length for each of about 140 hostile patterns, also inside JSON and as bytes.
- **After the third review:** a text is read in every way that somebody could mean, and everything that any of them finds is masked. Whoever adds a way to read, or ends a value elsewhere, adds the cases to `policy/tests/values/reviewed.rs`; no line leaves it without a word about who decided that.
- **After the fourth review (T302b):** numbers in groups behind `phone`, `iban` with the name of its bank, and their like, `}}` in a setting of ODBC, `Some("…")`, `ARRAY['…']` and `config["password"] = …` are masked whole. What is too far away to be found is named in `SECURITY.md`.
- **For T317 and S6:** the numbers of tokens that some services send are still masked where the name is singular, as `promptTokenCount` of Gemini and `input_token_count`, because only `token_count` itself was decided. A rule by hand opens them.

**T303 · The server's statement tree is fetched and read strictly** · `done`
`connector-postgres`, module `tree` · SAFE-1, later RUN-5 and AGT-9 · after T101, beside S2
- **Done when:** for every statement in `proof/`, on 15 to 19, the tree we read equals the one the Python version reads, odd names included. A cut, an unknown node or label, a missing tree and a tree that is too deep all give "not known". A minute of `statement_tree_fuzz.py`'s names finds no difference. Afterwards no setting of the session has changed, and the locks of the `Parse` are still held: another session's `ALTER TABLE` waits until the transaction ends. So no savepoint around it. Where the role may set `log_min_messages`, nothing is in the server's log.
- **For T313:** `tree::fetch` gives the text of a tree, `tree::read` its queries. Run `read` and the judging in one `off_this_thread`, because the nodes borrow from the text. A name is a `Value::Word` with its backslashes, and `NOTHING` is `<>`. `read` limits the depth to 200 but not the number of nodes, so the limit for the walk (`WORK`) is yours. The cases are in `proof/cases.json`, `crate::proof` loads them, makes the schema and starts Python. The order matters, because a forged tree only works the second time. Attacks added here: `forged_t`, and a name that is cut at a line break of its own.
- **For T506:** open the transaction, wait for its answer, then `fetch`, all inside one `turn`. Before the text goes out again to run, set `READING` again. `fetch` closes what it prepared; hand it out if you need the columns, instead of preparing once more. A tree of 16 MB or more is not known. A cancel does not end it, see `facts/postgres.md`, so with `Whose::Agent` `fetch` hangs up after a second of it and says `HungUp`: open a new session, and tell the agent that the statement is too large, not that the connection was lost.

**T313 · The tree yields the same facts as the proof** · `done`
`connector-postgres`, module `facts` · SAFE-1, later RUN-5 and AGT-9 · after T303, beside S2
- **Done when:** all cases of `proof/cases.json`, and those for the human's results, for what a write fills and uses, for parameters and for changes of the catalog, give the expected answer on 15 to 19, as an ordinary role, with `citext` and `pg_trgm`. The second wall for names uses the scanner of `pg_query`, and the cases in `NAMES` pass. A node type removed from the list makes its statements "not known", and so does a function that a user created inside `pg_catalog`. Object data that is missing is read on demand.
- **Since the third review:** only `text` and its kin, `json`, `jsonb` and arrays of these are read as constants, and only an ordinary table of a user counts as stored. Immutable functions of the server that take the number of an object go by a list, `BY_NUMBER` in `facts/allowed.rs`.
- **Since the fifth review:** nobody takes the word "immutable" for code that is attached to a table, see `facts/attached.rs` and rule 7 in `SECURITY.md`. A policy for rows is the exception, by decision.
- **Careful:** until T503, a stable or volatile built-in function counts as known only if the everyday cases need it.
- **For T302 and T314:** `facts::Masks` has the same rule for names as the proof: one of the words between the underscores, upper and lower case alike. `policy` and the connector need one list. Masks by hand go in by the numbers of table and column, so they survive a rename. What is masked is worked out per family of tables in `facts/loading.rs`; the source menu can take its reasons from there. Whoever searches what leaves needs the same rule for keys as `Masks::key_in`: at every depth, in `json`, in `jsonb`, in every text that reads as an object or an array, and in a JSON string that holds such a text. An array or a record with JSON in it comes as masked, because nobody can search it. T314 cannot close one gap this way: a materialized view keeps its rows when a view below it is replaced, see "Known limits" in `SECURITY.md`.
- **For T506, before the first row:** the locks of the check hold every table, but a new view in a schema that comes earlier in `search_path` takes the place of one at once. So: `BEGIN`, `judge`, decide, `READING` again, `DECLARE`, and then `facts::is_still` with the same text and what `judge` returned. It lets the server look at the text again and compares the whole tree, the types of the columns and the number over the catalog. Only after a yes, `FETCH`. After a no, roll back and judge again. Something else in the catalog can have changed, so a no is no attack; three in a row are an answer for the agent. What it cannot see: a function or a schema that somebody changes and changes back between `DECLARE` and this. To close that too, print the tree of the `DECLARE` itself and compare the query in it with one that `debug_print_parse` printed during the check.
- **For T506 and T507:** `judge` takes the values of `$1`, `$2` and so on, as the server will get them. Comparing JSON with a parameter asks if its value is not given, or can be an object with a masked key. Send exactly these values afterwards.
- **For T506, the order of what leaves:** if the statement has no `ORDER BY` of its own at the outermost level, sort the rows by what they show after masking, before the first one leaves. The server gives groups out in the order of what they were grouped by, which can be a masked email: `SELECT min(id), count(DISTINCT id) FROM orders GROUP BY meta->>'user'`. What remains is `LIMIT`, which picks the first of them, and `row_number()`, `ntile()`, `lag()` or `array_agg()`, which write the order into a value. Decided on 2027-01-02 as a known limit, see `SECURITY.md`.
- **For T315 and T506:** call `facts::judge` in the open transaction, with one `Objects` for each source. `Objects` is empty after an error and after a dropped future, and stays right when the catalog changes. In a transaction that is `REPEATABLE READ` or `SERIALIZABLE`, nothing is known, because it does not see what others change. For a person's own transaction of that kind, T315 has to judge on a second session and accept that it does not see temporary tables there. `judge` asks the server nothing for a statement that is no query, so `SET TRANSACTION` still comes first. But once any statement was judged, it is too late for one.
- **For T504:** `CREATE TABLE AS` and the others with a query inside come back as "a statement that is no query". Send the inner query by itself; the columns of its result are what fills the new table, as in the test of `fills`.
- **For T505:** every use of a masked value is `UsedFor::Other`. To tell equality with one value apart, the proof needs a case for it first.
- **For T507:** everything that parses shares one thread. A person goes first there, see `later` in `language/parser.rs`, and what nobody waits for any more is skipped. So ten agents delay a person by the one text that is being parsed: up to two seconds with 1 MB, and 0.14 s with the limit of 100 KB.
- **For T803:** `side_effects` is empty, and `undo` is "cannot tell" for every write. Triggers and cascades are not in the tree.

**T304 · Everything an agent does passes one door** · `done`
`runtime`, module `agent` · AGT-4, SAFE-2 · after T305
- **Done when:** client, pause, mode, masking, size and audit run in the order of `SECURITY.md`. With Off, neither name nor id of the source appears. Without a writable audit log every call is refused. Answers stay under 16 KB and say what is missing. A call never waits for the UI thread.
- **Where things are:** `agent/door.rs` has the order, `ground.rs` what a call may look at, `journal.rs` the log, `limits.rs` the numbers of calls, `answer.rs` what fits into an answer, `work.rs` what each tool gives, `seen.rs` who has called. `SECURITY.md` has the order with its reasons, `MCP.md` the form of the answers.
- **Differs from the plan:** the log is not the last step. A call is written down before anything is done and again before the answer leaves, and then everything is asked once more. `AuditLog` has `record` and `conclude` for that, and migration 5 a table for the second step.
- **Works already:** `sources_list`, `workspace_context`, `tab_read` and `schema_search`. They read the snapshot and the catalog, and no database. `schema_describe` and `result_read` say `NotBuilt` until T317.
- **After the review:** every text in the log is masked first, `workspace_context` is made anew if a tab is gone, and one agent has one thread. A search finds only what the agent can read of a name. Work for an agent gets the moment when nobody waits for it any more, and has to end then.
- **For T317:** put the work into `agent/work.rs` and what it may look at into `Ground::of`. The door does the rest: limits, log, size, asking again. `workspace_context` has no selected cells, no visible rows and no error yet. `Sent` has places for rows and masked columns, and `SchemaSearch` shows how a source is refused whose columns nobody has looked through.
- **For T307:** give `AgentView::call` the `Visitor` of the request, and hand `Answer::as_json` on as it is. `tab_read` takes `from`; its first character has the number 0. The 16 KB are measured once, and a client gets the answer twice.
- **For T314:** until something answers `FindMasked`, `schema_search` says for every source that its masked columns are not known. That is right, and looks like an error in a proof.
- **Before S5:** a limit of entries for each agent and day. At worst one leaves 125 MB in the log in a day.
- **For T318:** the human reads nowhere that the log cannot be written. The workspace hears of it once, as `AgentStorageChanged`, and that line is yours. What an agent wrote, the names of tabs and the masked columns are a `Noted` in an entry: `texts()` are masked and may be cut, `all()` and `characters()` say how much there was.
- **For T318 and T1010:** an entry with `TooManyCalls` stands for as many calls as its number says. `NotAnswered` is a call that is at work, or one whose end nobody knows.
- **For T507:** nothing of an agent runs on a server before S5, so that a statement is cancelled there when its agent is revoked is not shown yet. The door notices it at once, in `Door::changed`, and lets go of the work; `agent_runs` has to cancel then.
- **Not there, and said nowhere in an answer:** who has changed a tab last, what a source can do, and how far a replica is behind. Nobody knows them yet.

**T305 · Clients, audit entries and masking rules are stored** · `done`
`store` · AGT-1, AGT-2, SAFE-1, SAFE-3 · after T301
- **Done when:** only a hash of a token is in the file. A revoked client is unknown at once. An audit entry that cannot be written is an error, not a warning. No row value is in the audit table.
- **Differs from the plan:** an entry with a statement is refused with `NotBuilt`, because `SECURITY.md` allowed literals, and they are values that no mask has seen. Nobody writes one before S5, and T508 builds what was decided since.
- **Migration 4,** and 5 for what became of a call (T304).
- **For T304:** `record` gives back when the call is on the disk. It shares one lock with everything that the human saves; one call takes 0.4 ms of it here, and some more on a disk that really waits. An `AuditEntry` may hold names and numbers only, and a text only as `Noted`, which takes what `policy` has masked and keeps 200 bytes of it.
- **For T318:** the port of the server and whether it is on get columns in the table `agents`. A damaged file takes the clients along, and the page that says so names sources and tabs only.
- **For T508:** what of a statement is written is decided, see "Audit" in `SECURITY.md`. `class` is stored already.
- **For T514 and words of the human's own in S5:** `SourcePolicy` with another `NameRule` than the standard one is refused, because there is no column for it. Left out without a word, more would be open after a restart.
- **For T1006 and T1010:** two triggers keep entries from being changed and deleted. Deleting up to a date needs a migration that takes one of them away. There is an index by agent and time, and none by source or decision.

**T306 · The port accepts only known clients** · `done`
`mcp`, module `http` · AGT-3, AGT-2 · after T301
- **Done when:** a foreign `Host` or any `Origin` is refused before the token is looked at. Ten wrong tokens a minute do not slow a valid one. A real `rmcp` client gets an answer with 2026-07-28 and with 2025-11-25.
- **Tried with Claude Code 2.1.358 too:** it connects, and shows our message for a token that we do not know. See `facts/mcp.md`.
- **Everybody has 5 s† to show a token that we know, and a known client 5 s† for a body of 256 KiB† at most.** 64 connections† are open at once, 48† of agents and 16† of one agent. `http/guests.rs` says who goes when one more comes, and `SECURITY.md` what that prevents.
- **The port has a thread of its own,** because `rmcp` reads the JSON of a request inside of `handle` and has no way to do it elsewhere. Before, one call of 4 MiB took 270 MB, and a task of somebody else waited up to 1.6 s (debug build, found in the review).
- **For S4:** a text that an agent writes into a tab can need more than 256 KiB. Raise `MOST_BODY` for that, and measure what the JSON takes.
- **The list of tools is empty,** because none is built. T307 puts them into `mcp/src/tools.rs`. Each finds its `Visitor` in `Parts::extensions` of the request and gives it to `AgentView::call`. The token is taken out of the head before, because `rmcp` hands all of it on.
- **For T307:** a panic in a tool is an error for the client, and no test looks at what it prints yet, because nothing can panic before there is a tool. `nothing_leaks.rs` in `mcp` is the place.
- **For T308:** the client of `rmcp` obeys `HTTP_PROXY`, also for this machine, so the bridge has to switch that off.
- **For T309:** the command says `127.0.0.1` and not `localhost`, which can also mean `[::1]`, where another program may listen.
- **For T318:** `Server::start` takes the `AgentView` and the port, and does not wait. `StartError` says `PortTaken`, `NotAllowed` or another reason. Dropping the server closes every connection, and `stop` returns when the port is free. Nobody starts it yet: `desktop` does that in T318.

**T307 · The agent reads context, schema, tabs and results** · `todo`
`mcp`, module `tools` · AGT-12, SAFE-2 · after T306, T317
- **Done when:** `workspace_context`, `sources_list`, `schema_search`, `schema_describe`, `tab_read` and `result_read` answer in both protocol versions, always in the same order. A comment that says "ignore your instructions" arrives marked as untrusted and is in no tool description. Only tools that work are listed.

**T308 · `tandem mcp` connects clients without HTTP** · `review`
`cli` · AGT-1 · after T306
- **Done when:** messages pass in both directions. With the app closed, each call returns `source_unavailable` with "Open Tandem, then try again". After a change of port it still finds the app.
- **How:** `cli/src`. Every message has a connection of its own to the port that the app names on `tandem.sock` at that moment, see `MCP.md`. So closing, restarting and another port need no code of their own. Measured: 1.5 MB without symbols, first answer 8 ms after the start on a busy machine, at most 13 MB of memory in a debug build, with 64 requests of 4 MB sent at once.
- **Without `rmcp`:** `hyper` carries the bytes of a message as they are. A field that `rmcp` does not know yet would get lost, and its client takes a proxy from the environment.
- **The app's side is T318.** Here `single` in `desktop` still refuses every word but `show`, so the bridge says "Tandem does not answer" to each call. For the word `port` it has to say `7433 0f3a9c52d4e1b687` or `none`. The second part is random, new for each opening, and changes in one step with the port. The bridge takes up to 32 characters out of `0-9` and `a-z`, and no answer without them.
- **The folder is found by the rule of `data::place` in `desktop`,** written down a second time in `cli/src/place.rs`, with the same cases as a test. Whoever changes one changes the other.
- **For T309 and T318:** most clients give a program only `HOME` and what the configuration names, see `facts/mcp.md`. If the data folder comes from `XDG_DATA_HOME` or `TANDEM_DATA_DIR`, the JSON for a program has to name it in `env` as `TANDEM_DATA_DIR`. Without that the bridge says "Tandem is not open" while it is.
- **For T307:** the greeting while the app is closed has no `instructions`, so nothing that an agent must know may be only there. The port asks the client nothing, and the bridge throws away what a client answers. An error of a tool needs no structured content, or it has to fit the `outputSchema`. No `x-mcp-header` in a schema, because the bridge does not send those.
- **For T312:** `cli` may not use `mcp`, so its tests have a stand-in for the app. The pair was tried by hand, with the server of T306 and `claude` 2.1.358. What is missing is a proof with the window: connect by JSON, close Tandem, open it, change the port.
- **Not tested:** macOS, for which it only compiles. Nobody packs the program yet, so `ForAgents.program` stays empty.

**T309 · An agent is connected** · `done` · **UI**
`app`, module `agents` · AGT-1 · after T301
- **Done when:** the full token can be copied only once. The first call changes the screen. Two minutes without one list what to check. The screen says that tab text is not masked, and whether checks leave statements in the server's log.
- **The token is made when the button is pressed,** not when the page opens, because a page that somebody only looks at must not leave a client behind. So the page shows no last four digits before the copy, unlike the mockup. Afterwards it is in the clipboard and nowhere else. Closing the page asks nothing: before the copy nothing is left, and after it the page says that a lost token needs a new one.
- **A copy cannot be marked as secret** for clipboard managers, see `facts/gpui-kit.md`.
- **Worth knowing:** "hidden" stands where the token was. Times are relative, as everywhere. The command has to be run in the folder where somebody uses Claude Code. As soon as there is an agent, it begins with `claude mcp remove tandem -s local;`, because `claude` refuses a name twice and our server always has the same, see `facts/mcp.md`. So one folder has one agent, and the page says so before the copy. It is one line, for shells that do not wait for the end of a paste. "Names and comments in the schema are sent as they are" is left out, because T302 masks in them too. The title bar says "no call since Tandem started" for an agent of an earlier session, because calls are not stored.
- **Not tested with a real client.** Nothing opens the port before T318, so the app shows none of this: no entry in the title bar while `Wiring.for_agents` is `None` and no agent is known. `examples/look` with `listens` and `calls` plays the first call and says so.
- **The server's log is answered for every source at once:** statements stay there unless the role may set `log_min_messages`, with the `GRANT` for each role. Whether it may is known in `connector-postgres` only, `Before.to_log` of T303. To say it for one source, `SourceReport` needs a field for it. That is a shared type, so it is not done.
- **For T308:** put the path of the program into `ForAgents.program`. Without it, "JSON with a program" is not offered.
- **For T310:** `Tabs::ask_to_let_in` is the question for production, and it can be asked from the menu too. Then add to the page that a source can be switched in its menu later.
- **For T318:** every request with a valid token is a first call, also the `server/discover` of `claude mcp list`, because it proves that the connection works. So send `ClientSeen` for each of them and not only for tools. The page tells people to run that command.
- **For T318:** fill `Wiring.for_agents` with the port. If the server starts behind the window, `Desk` needs a way to change it that emits `AgentsChanged`. Renaming, revoking, pausing, the list of agents and another port are not on this page.
- **For T312:** the first call of a real `claude`, and the page on macOS.

**T310 · The source menu sets the mode and the masked columns** · `done` · **UI**
`app`, module `sources` · AGT-4, SAFE-1, AGT-12 · after T301
- **Done when:** each masked column shows its reason, copies included. Unmasking asks first. The grid header says "masked for agent", and the human still sees the value. `Workspace` knows the visible rows and the selected cells. Every source starts at Off, Draft on production asks first, and relabelling to production sets Off again. Unmasking an original takes its copies with it, but not one that has a reason of its own or is also made from another masked column. One word above the rows says what agents get of this result, and its card says why.
- **Careful:** unmasking a column never shows an email, and no token, key or card number either, because every value is looked into and nothing switches that off. So the question before unmasking must not promise it. What opens is the rest: an unmasked `phone` shows the number, and an unmasked `email` still reads `[masked:email]`.
- **Nothing finds the columns yet.** Until T314 and T315, the runtime answers every order with an error. So with Draft the app says "not shared" everywhere, which is true, and the page says that the list could not be read. `examples/look` with `reads` plays lists and checks.
- **Where it is:** `app/src/masks` is the page, `grid/gets.rs` the word and its card, `sidebar/agents.rs` the part of the menu, `looks.rs` tells the workspace what somebody looks at, once it has not changed for 100 to 200 ms.
- **The mockup has the words of the app since then.** There is no column for what an agent gets instead, neither on the page nor in the card, because only `policy` knows whether it is `[masked]` or `[masked:email]`. What is left: the mockup shows times of the day in places, and the app says how long ago it was.
- **For T314:** `strings/masks.rs` has a sentence for each `MaskReason`. A key in JSON as the reason of a column has no value of its own there.
- **For T315:** the card of a check that failed says "Tandem got no answer from the server", because `ResultCheck::Failed` has no reason.
- **For T317:** the word and its card ask in the order in which an agent is refused: stopped, paused, no list, hidden, not the newest run, and then `Run::for_agents`. Without a list an agent does not get the schema either, so that comes before hidden. If that order changes, `Now::of` in `grid/gets.rs` has to change too.
- **For S4:** an agent's own tabs stay readable when the human hides theirs. The menu and the card say so as soon as there is such a tab.
- **For every task with a screen:** the rule for what goes while it has the focus is in `DESIGN.md`, "Accessibility". `app/src/parts/rest.rs` has what a list and a question need for it. `tests/ui/twice.rs` presses each such button once and then Enter and Space again; add yours there.

**T319 · A mask by hand can be taken back before the first list** · `todo` · **UI**
`core`, `app` module `masks` · SAFE-1 · after T314, which writes `going_with` and `open_with` anew
- **Why:** to hide a column is never too early, so it works also while the masked columns could not be read. To take that back is not possible then, also a moment later: unmasking waits for the list, because nobody could say which copies open with it. Whoever has pressed Enter on the wrong row waits for the server, and agents get nothing of the source meanwhile.
- **Why it needs a wish of its own:** `MaskWish::Show` does not take back, it opens. It writes a rule that the column is shown, and that holds as soon as a list arrives: for the column and for its copies, without the question. What is needed only drops the rule that was set by hand, so that the next list decides as if nobody had touched the column.
- **Done when:** a mask by hand that was set since the last list goes without a question and leaves no rule. A column that was masked before, by its name, as a copy or by hand, still waits for the list. After the next list the column is masked exactly if it would have been without all this.

**T320 · A row that is not chosen does not look chosen** · `todo` · **UI**
`app`, modules `schema` and `editor` · APP-3, SCH-3 · after T310. Found in its review and by the proof of S2.
- **Why:** when a button goes, the list takes the focus with no row chosen, and Enter does nothing until an arrow key has come. The tree draws the row that stands there blue all the same and calls it selected for a screen reader. Only the thin edge is missing. So somebody sees a chosen row, presses Enter, and nothing happens or says why. The page of masked columns does it right.
- **Also:** after "Go to error" and "Reopen" the focus is in the text, so a second Enter writes an empty line into the statement.
- **Done when:** in the tree no row is marked until an arrow key comes, on the screen and for a screen reader, and the first one marks the row that was found. A second Enter after "Go to error" and "Reopen" leaves the text as it is.

**T312 · Proof of S3** · `todo` · **UI** · **part needs the user**
- **Also:** the copied command, run with the `claude` program on this machine, leads to a visible first call. Each kind of copy in `SECURITY.md` that exists in S3 is tried in the running app.

**T314 · Masks reach every copy in the catalog** · `todo`
`connector-postgres`, module `catalog` · SAFE-1 · after T204, T313
- **Done when:** a mask set by hand on a parent holds for its partitions, and one on a partition for the parent. Views, materialized views and generated columns inherit, through several steps too. One made from `email` and `phone` is masked until neither of them is. After `RENAME COLUMN` a mask stays, and the source menu says why. `phone_2`, added by DDL, is masked without any action. A default, a check, an index condition and a partition bound that touch a masked column come without their literals.

**T315 · A result the human loaded is checked in the background** · `todo`
`connector-postgres` module `read`, `runtime` · AGT-12 · after T313
- **Done when:** rows reach the human as fast as before, also when the check hangs. Until `ResultChecked`, the agent's side has no values. Temporary tables and a changed `search_path` are judged correctly. With mode Off no tree is fetched. A result from before the mode was set says "Run it again to share it."

**T316 · Reading a masked JSON key counts as a use** · `done`
`connector-postgres`, module `facts` · SAFE-1 · after T313
- **Done with T313,** if the next review agrees. The list is in `facts/allowed.rs`, the rest in `facts/walk/json.rs` and `facts/walk/stored.rs`.
- **What proves it,** by the names of the groups in `proof/cases.json`: "keys in JSON", "the text behind a harmless key can hold masked keys", "the JSON value goes by its position", "a constant can hide an object", "JSON inside other types", "JSON that is made from a text inside an array", "an array, a row or bytes are no JSON any more", "CASE compares", "the order inside of an aggregate or a window", "a text that is equal to the text behind a key", "two stored texts may be the same", "a text that is cut can have lost the key" and "equal is more than the same letters", then `given` for parameters and `temporary` for tables of the session. What stays free is in `daily`. The tests are in `facts/tests/cases.rs`, `python.rs` compares them with the proof, and `twins.rs` asks the server itself whether a masked value shows.
- **Done when:** the JSON cases of `proof/` pass. What may be done freely with a JSON value, and with the text behind a harmless key, is a list; anything else asks.
- **Careful:** the key is in the tree only as the bytes of a constant. In `jsonb` constants, keys and values stand next to each other without a gap.
- **Careful:** a key that is unmasked opens its value and nothing more. An email, a token, a key or a card number in it still leaves as a mask, because every value is looked into and nothing switches that off.

**T317 · Rows, cells, errors and definitions leave masked** · `todo`
`runtime`, module `agent` · AGT-12, SAFE-1 · after T302, T304, T315
- **Done when:** a marker in a masked column, on screen, selected, in a computed column and in an error, is in no answer. The server's message passes only for an error of class 42 that `Parse` reported; every other error gets our sentence, also one of class 42 that a trigger raised. If part of the statement is not known, every column computed from that part is masked, as in `proof/`. "Agents see only what I send them" hides all of the human's.

**T318 · Agents are listed and revoked, and the server shows its state** · `todo` · **UI**
`app` module `agents`, `desktop` · AGT-2, AGT-3 · after T306, T309
- **Done when:** the server starts after the window. A taken port shows the banner with Change port, and the new port works without a restart. Rename, new token and revoke work, and a revoked agent's next call is refused. Pause (AGT-5) stands in the title bar from the first agent on and is still on after a restart; what S4 adds to it is stopping work of an agent that runs. The page of an agent shows its last 50 calls from the audit log in plain words, without a value.

## L1 Ask Google Cloud Logging

Waits for nothing: `T2201 | T2202 | T2203 | T2206 → T2204 | T2205 | T2207`
After T301: `T2229`. After T2002 and T2003 as well: `T2208 → T2209 | T2211 | T2212 | T2213 | T2232 → T2210`
After S3, and T2010 for the form: `T2230 → T2231 | T2216 → T2215 | T2214 → T2218 | T2217 | T2219 | T2233 | T2234 → T2220 → T2221`

Screens: `first-logs`, `first-logs-source`, `first-logs-states`, with every state of L1. `logs` is the goal, and `log-tab`, `log-states`, `log-source` hold what comes later. A read is in architecture 9, "Logs". What was measured is in [facts/gcloud.md](facts/gcloud.md). Arguments, accounts and refusals are those of G1. Worktrees are called `s22/T2201`.

- **What everything waits for:** T2003, T2208, T2209, T2210, T2218, T2220. For the form also T2016 and T2010. Of the screens: T2230, T2216, T2215, T2218.
- **T2229 to T2234 were added on 01-02,** after the dates were set. Four of them compile `app`. If L1 is late because of them, that time comes out of L2.
- **Today:** T2201 to T2207 touch neither `app`, `core` nor `runtime`. Each is a module of its own in `connector-gcloud`, except T2201 (`testkit/google`) and T2207 (`google`). They take a place that S3 does not need.
- **With a screen:** at most two engineers compile `app`, those of G1 included. While T2011 and T2013 are open, L1 has one of the two: T2230, T2216, T2215, T2218 go first, because nobody can use logs without them.
- **Only reading.** One command, `gcloud logging read`, with account and project every time. It changes nothing in gcloud's settings, and no token is read or shown.
- **The text of a log is written by strangers.** It decides nothing, also not a colour that means "safe". It is never in our log, and never becomes a command for a terminal, neither ready to copy nor inside one of ours.
- **Agents learn nothing of logs in L1:** the mode is Off, greyed with its reason (T2219). T2226 in L2 is the task that has to prove more.
- **Not in L1, so not shown:** histogram, Follow, export, the button for a pivot, adding or excluding from a field, "Send to agent". The pictures have them all.

**T2201 · A fake answers `gcloud logging read`** · `todo`
`testkit`, folder `google` · LOG-2, LOG-5, LOG-9, LOG-10 · after T2004
- **Done when:** the fake and the stand-in for the API, asked by the real `gcloud`, give the same for each case: 2,500 entries of which 1,200 have one timestamp; short and empty pages; a page that comes late; `[]` with exit code 1; ten entries and then a quota error, so a whole array with exit code 1; a filter that Google refuses; an expired login; silence from the start and after the first page, which lasts until the test ends it; an entry that is no entry. The filter is accepted as an argument and from the input. A test can ask how many requests were made and with which filter, limit and bucket.
- **Careful:** it needs no reader for filters. It knows the range and the bound that we add, and takes entries by them. What it does not know is a fault of the test. The real `gcloud` runs only as in T2004, and the endpoint for logging joins the list of those that must be on this machine.

**T2202 · Entries are read out of a stream** · `review`
`connector-gcloud`, module `entries` · LOG-5 · after T2001
- **Done when:** the same bytes, cut at any place, give the same entries, each as soon as its last byte is there. Something that is JSON and no entry comes out raw, and the ones after it are right. Random bytes and 100,000 open brackets neither panic nor fill the stack. The message comes from `textPayload`, then from the usual fields of `jsonPayload`, then from `protoPayload`, else from the first fields. The service is the first of `service_name`, `container_name`, `function_name` and `module_id` in the labels of the resource, otherwise its type. The JSON of an entry keeps every field and every digit, because it is what the human copies.
- **Careful:** a timestamp has up to nine digits, and the grid keeps six. Keep its text, because paging needs it exactly. Whole numbers above 2^53 arrive whole, so do not read them as a float. An entry may be 16 MiB† at most; a larger one is named and skipped.
- **Decided here:** an entry is an object with a time in `timestamp`. What lacks that comes raw. The JSON is without the space that gcloud writes around names and values, up to a quarter of it, so whoever shows or copies it lays it out. The usual fields are `message`, `msg`, `log` and `event`, in small letters or capitals. An audit log says what was called, on what, and what went wrong. An entry without any payload, as in the log of requests of Cloud Run, says method, status and address of its `httpRequest`.
- **For T2205:** compare `time.moment`, send `time.text`. What came raw or was too large has neither, so it can come again with the next page.
- **For T2209:** `End` says whether the list was closed. Whether the call worked, only the exit code says.
- **For T2216:** the picture shows the name of a first field dim. In `message` it is plain text, `capture_id: cap_5`.

**T2203 · The filter is read as a language** · `review`
`connector-gcloud`, module `language` · LOG-2, LOG-3 · after T2001
- **Done when:** a text is one statement, whatever is in it, also with blank lines and semicolons. Without anything but space and comments it is an empty filter, which is allowed. Strings, numbers, `AND`, `OR`, `NOT` and `--` comments have their colours, and a `--` inside a string is none. It says whether the filter sets `timestamp` itself: if it compares that field with something, in capitals or not, also behind `NOT` or in a part of an `OR`. The word alone, in a string or in a comment does not count, and neither do `receiveTimestamp` and `jsonPayload.timestamp`. It finds the place of an open string or of a bracket without its partner.
- **Careful:** `build` is asked only to open tables, which logs do not have. Whatever is not certain gets no colour.
- **For T2204:** `unpaired` answers for `compose`, and its test says what follows: such a filter can neither end our brackets nor hide their end. `is_empty` says when there is nothing to put into brackets. If the filter sets `timestamp` and the word is not in it in small letters, gcloud adds a day by itself, see the facts.
- **For T2208:** `split` gives nothing for an empty filter, as the contract wants it, and today `runtime` then refuses the run with "no statement". For a source of logs it has to run. `sets_range` is a function in the module and waits for its place in `Language`.

**T2204 · Filter and range become one** · `todo`
`connector-gcloud`, module `compose` · LOG-2, LOG-3, LOG-1 · after T2201, T2203
- **Done when:** filters that end in a `--` comment, begin with `-`, are empty, or hold every kind of quote and a line break reach the stand-in through the real `gcloud` letter by letter. The filter is in no list of processes. Range, bound for older entries and bucket with its location and view are added as the brief says. More than 20,000 characters, range included, are refused before anything starts.
- **The way in:** `--flags-file=-` and two lines of YAML with the filter as a key, in ASCII, are measured and in the facts. Nobody documents it, so a test with the real `gcloud` stays. If a newer one refuses it, that is an error with its own text, and not a quiet change to the argument.
- **Careful:** `a) OR (b` between our brackets would escape the range and read everything. A filter with a bracket or string left open is refused by us. Our bracket makes Google count one line more than the human sees, so the place of an error moves up by one.

**T2205 · Older entries come without gap or double** · `review`
`connector-gcloud`, module `pages` · LOG-5 · after T2202
- **Done when:** random worlds of entries, read with random page sizes, give each entry once and in order. 2,500 entries with 1,200 on one timestamp are 2,500. It asks up to and with the oldest timestamp, drops what it had, and asks with a higher limit if a full page brought nothing new. Fewer entries than asked for, with exit code 0, mean that the range is complete.
- **Careful:** `…59.12Z` and `…59.120Z` are the same moment. An entry is known by log name, timestamp and `insertId`, and never by its text: two equal lines are two entries. An entry that Google receives late, older than what is loaded, is missing until the next run. Say that in the documentation, not in the app.
- **Decided here:** the next page asks for the wanted number plus what will come again. So a full page always brings something new, and no second call at a higher limit is needed. What is late and older than the oldest entry we have does come: only what is newer than that one is missing.
- **Raw and too large items** are known by their bytes or their size, and by the border. The same again is dropped, because coming twice is worse than being named once. So of two equal ones at one border the second may be missing.
- **An ordinary "Load older" costs one request.** If at most 100 come again, 1,000 are asked for and 900 to 999 are new. With more at the border it is 1,000 new ones on top.
- **For T2209:** so a full page can bring less than wanted. Pause there, and do not ask for the rest at once. `all_came` counts only after exit code 0. Of what came after a failure nothing is taken back.

**T2206 · Each project has its budget** · `review`
`connector-gcloud`, module `budget` · LOG-9 · waits for nothing
- **Done when,** with a clock of the test: 40 requests in any 60 s for one project, over all its sources. One is reserved for each 1,000 entries. Who finds none learns the second in which one is free. The 41st waits. If Google says that its limit is reached, nothing is left until the next minute. Of 21 requests of agents in a minute the last is refused, and the human still has 20.
- **Careful:** what a run really costs is known neither before nor after. gcloud asks on by itself when pages are short or empty, and five times when Google says that the quota is used up. So the number in the status bar is ours and not Google's. Agents have no caller before S5; the rule for them is here because it is the same table.
- **Decided here:** after Google's word nothing is left for 60 s from that moment, not until the clock shows a new minute. A call that costs more than a whole budget gets a whole one, or it would wait forever. Agents get at most 20, and only what the human leaves.
- **For T2209:** `take` gives the moment in which to ask again. It keeps no place in a queue, so ask again then, and not before.
- **For T2208:** `left` answers from memory, for a human or an agent.

**T2207 · A call hands its output on as it arrives** · `todo`
`google`, module `call` · LOG-5, LOG-10 · after T2005, T2201
- **Brings:** an input for the call, pieces of output in order, and at the end the exit code with the refusal as in `refusal`. The limit is a time without any output, given by the caller. Nothing collects the whole.
- **Done when,** with the fake: ten entries are there while the second page takes 3 s. An output of 1 GB passes in constant memory. Whoever stops reading stops gcloud, and that time does not count as silence. Cancel, limit and the end of Tandem leave no process after 1 s†. Six slow reads do not keep a list of projects waiting.
- **Careful:** Python holds back the first 8 KB. Without `PYTHONUNBUFFERED=1` the ten entries came after 4.8 s and not after 0.4 s. Measure what it costs for 1,000. The input is closed after the filter, or gcloud waits forever.

**T2208 · Types for logs, ranges and requests** · `todo`
`core`, `connector-api`, and every place that no longer compiles · all of L1 · after T301, T2002, T2003
- **`core`:** `SourceConfig::Logs` with account, project and an optional bucket with its location and view; `TimeRange`, either back from now or from and to; the range and the chosen fields of a `Tab`; the absolute range of a `Run`; the human's commands `SetTimeRange` and `SetFields`; a range for `OpenTab`.
- **`connector-api`:** `Statement::range`; `Capabilities::{catalog, entries}`, because a source without tables must not say "This database has no tables yet"; `Language::sets_range`; what a menu writes into the text, as one edit, and the examples for an empty tab, both from `Language`; `Findings::Logs`; `Stage` with "waits for a request until" and "nothing since", and `RowSink::stage`; an error that says that the server has read nothing; `Connector::allowance`, which answers from memory how many requests are left.
- **Done when:** nothing looks different. `limit_reached` says "there may be more rows" and no longer "at least one more exists", and the tests of the contract agree. No command and no file gives a source of logs another mode than Off.
- **Careful:** no wildcard in a `match` over kinds, as in T2002. Until T2210 the connector `NotBuilt` of `runtime` stands here too. After this task the types are frozen.

**T2209 · A filter runs and goes back in time** · `todo`
`connector-gcloud`, module `read` · LOG-2, LOG-5, LOG-9 · after T2202, T2204 to T2208
- **Done when:** the first entries of a slow run are there before its second page. A run pauses after 1,000 entries, and "Load more" of RUN-2 brings older ones into the same result, a day later as well; between them no process runs and no request is made. Without requests left it waits, says until when and then starts by itself; Cancel ends the wait. `[]` with exit code 1 is an error, and so is a whole array with exit code 1, whose entries stay. It passes `contract::check`.
- **Silence (LOG-10, decided):** after 60 s without an entry the run says so and goes on. 10 minutes after the last entry, or after the start, it is ended. Silent for 90 s and then one entry: the word comes at 60 s, and the entry arrives. Silent for good: over after 10 minutes, and no gcloud is left. Cancel in between: over within 1 s. Waiting for a request is no silence.
- **Google's limit (LOG-9, decided):** the run is over and keeps its entries. It never starts again by itself. The next Run then waits for a request like every other.
- **Careful:** the range is fixed when the run starts, or pages of "Last 1 hour" would have gaps. If loading older entries fails or is cancelled, what is loaded stays and the run is over, as for SQL. A filter that Google refuses has read nothing, and is told as such.

**T2210 · Logs are a whole connector** · `todo`
`connector-gcloud`, and one line in `desktop` · LOG-1, LOG-10 · after T2209
- **Done when:** the test of a source reads the newest entry of the last hour and says when it is from. None is no failure. The test ends after 60 s†. Every refusal of LOG-10 comes out as its `CloudRefusal`, each from the words of the real `gcloud`. `gcloud config list` is the same before and after adding, testing and running. A marker in filter, entry and error is not in our log. Of ten runs, the time from Run to the first entry is written down.

**T2211 · A run keeps the range it was asked for** · `todo`
`core` · LOG-3, LOG-5 · after T2208
- **Done when:** "Last 1 hour" is calculated from the time of the command at each run, and the run keeps both ends. An end before its start is refused. A tab can be opened with a range. If a run has read nothing because its filter was refused, the 2,000 entries of the run before stay. Changing the range or the fields runs nothing and leaves the revision of the text alone. A new tab on a source of logs has 1 hour, one that changes to PostgreSQL has none.

**T2212 · Range and fields are there after a restart** · `todo`
`store` · LOG-3, LOG-5, TAB-1, TAB-2 · after T2208
- **Done when:** both return with a tab after a crash and when it is reopened, and a source of logs with its bucket. A file of today's version is taken over. A range that cannot be read is 1 hour, and the tab keeps its text.
- **Careful:** whoever is merged first takes the next number for the migration, also against T2008.

**T2213 · Any field of an entry is found quickly** · `todo`
`runtime`, module `fields` · LOG-5 · after T2208
- **Done when:** for the entries on screen, the values of five chosen fields are there within a frame, or come after it without holding it up. A name with a dot or a quote in it is found. "No such field", `null` and an empty text are three different answers. One entry of 1 MB does not delay the others.

**T2229 · The choice of the zone is remembered** · `todo`
`core`, `store` · APP-4 · after T301
- **Done when:** it is UTC at first, only the human can change it, and it is there after a restart. A file of today's version is taken over. If it cannot be read it is UTC, and everything else works. What an agent sees does not change with it.
- **Careful:** `core` keeps the choice, "UTC" or "this computer", and never an offset. S12 puts it among the other settings. Whoever is merged first takes the next number for the migration.

**T2230 · Every moment is written in the chosen zone** · `todo` · **UI**
`app`, modules `grid/time` and `status` · APP-4, GRID-1 · after S3, T2229
- **Done when:** the words "Times in UTC" open the choice, by Tab and keyboard too, and then have the offset of now. They are there without a tab as well. Every `timestamptz` on screen changes at once, each with the offset of its own day: January and July differ in a zone with summer time. The copied cell, the text that is sent, `SHOW TimeZone`, `timestamp`, `date` and times inside JSON are the same before and after. If the computer does not say its zone, that choice is off with the reason. If it moved to another zone, Tandem follows when its window comes to the front.
- **Careful:** it is one function, `time::moment`, and `value::exact` stays without it. `jiff` 1.2.0 is in our lock file (read in its source): `TimeZone::system()` gives an unknown zone without an error, so ask `try_system`. It remembers the zone for 5 minutes until `tz::reset_system_time_zone_cache`. It knows the years up to 9999 only, and PostgreSQL has later ones: those stay in UTC and say so.

**T2231 · A typed time means one moment** · `todo`
`app`, module `logs/typed`, without a screen · LOG-3 · after T2230
- **Done when:** at UTC+7, 10:00 to 11:00 gives 03:00Z to 04:00Z. At 03:05, `23:50` is the day before, and `02:40` is today. A time with a zone of its own, also one copied from an entry with nine digits, keeps it. One that the clock skipped in spring is refused, and one that it showed twice in autumn is the earlier one. Writing a moment and reading it again gives the same one, for random moments and zones.
- **Careful:** now and the zone are given to it, never asked for, or the test depends on the day it runs.

**T2232 · A menu writes one piece of the filter** · `todo`
`connector-gcloud`, module `language` · LOG-2 · after T2203, T2208
- **Done when:** a severity gives one edit that adds `severity>=ERROR` or changes the one that stands there, and "Any severity" takes it out. After each edit the filter finds what it found before and has the severity, also with `a OR b`, with a comment at the end, and with an empty text. The four examples of LOG-2 come from here, and each is a filter that the stand-in takes.
- **Careful:** `severity` in a string, a comment or a part of an `OR` is not the one of the menu. Then it adds a line of its own, with brackets around the old part if that has an `OR` outside of any.

**T2233 · An entry can be copied and looked around** · `todo` · **UI**
`app`, module `logs/entry` · LOG-5 · after T2211, T2216
- **Done when:** `⌘C` on a field copies its value, and on an entry its JSON, with the same fields and digits as gcloud sent and in no zone but its own. "Open around this time" opens a tab with the same filter and 5 minutes† on both sides, and does not run. If the filter sets `timestamp`, it is off with the reason.
- **Careful:** what is copied is the entry and never a command. An entry that could not be read is copied as it came.

**T2234 · An empty tab helps to begin** · `todo` · **UI**
`app`, module `logs/begin` · LOG-2 · after T2215, T2232
- **Done when:** an empty tab of a log source has the four examples, and the line above the filter the severity menu. Each writes one edit, one undo takes it back, and nothing runs. With the first letter the examples go. A tab for SQL has none of it, because its `Language` has none.

**T2214 · A log source is added** · `todo` · **UI**
`app`, module `sources` · LOG-1, LOG-10 · after S3, T2010, T2210
- **Done when:** account and project are those of T2010, unchanged. `prod` in the name of the project preselects Production, and a group with that name is chosen already. Only one of bucket, location and view is refused with the reason. It can be saved without a successful test. The form says which gcloud was found. The entry to it stands beside the one for PostgreSQL, and a source of logs stands in groups and carries its environment as every other.

**T2215 · The range stands above the filter** · `todo` · **UI**
`app`, module `logs/range` · LOG-3, APP-4 · after S3, T2211, T2216, T2231
- **Done when:** the zone stands beside every time, each end with its own if they differ, and after a run the times that were really asked for. Switching the zone writes the same range anew. A typed time shows its full date before it is used. If the filter sets `timestamp`, the picker is off and says why, and comes back with the letter that removes it. Choosing a range runs nothing.

**T2216 · Entries are a list that unfolds** · `todo` · **UI**
`app`, module `logs/list` · LOG-5, APP-4 · after S3, T2208, T2230
- **Done when:** the list has four columns: time, severity, service and message. 100,000 entries scroll as the grid does. → and ← unfold and fold, and ↑ and ↓ go on from there. A line with date and zone stands wherever the day changes, and moves when the zone is switched. Details show every field as Google sent it, also nested, and a stack trace keeps its lines. An entry that could not be read says so and shows what came. In the list, line breaks, colour codes and characters that turn the direction of writing do not change any other line.
- **Careful:** ask for `Capabilities::entries`, never for the kind of a source. Times in the details stay in UTC with their `Z`: they are text of the entry. The line of a day is no entry, so it is not counted, chosen or copied.

**T2217 · A field becomes a column** · `todo` · **UI**
`app`, module `logs/fields` · LOG-5 · after T2213, T2216
- **Done when:** from a field in the details and by keyboard, one gets a column and loses it, trace, log name and type of the resource included. Each tab keeps its own, also after a restart. An entry without the field shows that it has none. The head stays readable with five† columns at 1240 × 680.

**T2218 · A log run says where it stands** · `todo` · **UI**
`app`, modules `results` and `errors` · LOG-2, LOG-5, LOG-9, LOG-10 · after T2210, T2215, T2216
- **Done when:** each state of LOG-2, 5, 9 and 10 has its text, in both themes: waiting with its countdown, nothing for 60 s, ended after 10 minutes, Google's limit, an empty answer that failed, a filter that is refused by us or by Google. The place is marked in the text of the human, and the entries of the run before stay and say that they are older. "No entries in this range" has the times that were asked for and, if the filter asks for a severity and above, the sentence about entries without one. The results bar has "Load older" and "Loaded back to 02:11:57", or "916 entries, all loaded". If loading older ones fails, the bar has the reason and how far back it goes. The status bar has the requests that are left for the project of the tab in front.
- **Careful:** never how many Google has. What Google says is shown as its words, and no button copies it as a command.

**T2219 · What logs lack is hidden, and agents learn nothing** · `todo` · **UI**
`app`, and a test in `runtime`, module `agent` · LOG-1, AGT-4, SAFE-2 · after T2214
- **Done when:** with a marker in name, filter, entry, field and error of a log tab in front, no answer to an agent has it, in every tool of S3. The menu shows Draft greyed, with the reason. Everything of the table "What a log source changes in other features" that exists by now is as it says there. Enter on the source opens a new tab. A group with a database and its logs looks right.

**T2220 · Proof of L1** · `todo` · **UI**
- **Also:** in what the fake recorded, each call has account, project, limit and order, and no filter stands in an argument. Somebody finds an error of 50 minutes ago among 2,500 entries with the keyboard alone, and with the computer in UTC+7 and the clock at 00:20, so that it is of yesterday. A `timestamptz` cell and the entry of the same moment show the same time in both zones. The real `gcloud` gives the same against the stand-in. The proofs of S3 and G1 still pass.

**T2221 · Logs of a real project** · `todo` · **needs the user**
report, then facts · LOG-1 to LOG-10 · the commands at any time, Tandem itself after T2220
- **Commands that need no Tandem,** in one terminal. They only read. `P` is best a project that nobody else reads at that time, and `R` a day with many entries. Send back numbers and the words of errors, never an entry.

```bash
P=my-project; A=me@example.com
R='timestamp>="2027-01-01T00:00:00Z" AND timestamp<"2027-01-02T00:00:00Z"'
logs() { gcloud logging read "$@" --project="$P" --account="$A" --order=desc --limit=1000 --format=json; }

# 1. At the beginning and at the end: must be the same
gcloud config list

# 2. How many requests do 1,000 entries cost: all, only errors, a rare word
logs "$R" --log-http 2>&1 >/dev/null | grep -c 'uri:.*entries:list'
logs "severity>=ERROR AND $R" --log-http 2>&1 >/dev/null | grep -c 'uri:.*entries:list'
logs "\"timeout\" AND $R" --log-http 2>&1 >/dev/null | grep -c 'uri:.*entries:list'

# 3. Time to the first entry, and how long gcloud is silent when there is almost nothing
time (logs "$R" | head -c 1000 >/dev/null)
time (logs "severity=EMERGENCY AND $R" | wc -c)

# 4. Does Google take the filter as we send it: the answer is ERROR or worse
printf '? "(\\nseverity>=ERROR -- x\\n)\\nAND timestamp>=\\"2027-01-01T00:00:00Z\\""\n: null\n' |
  gcloud logging read --flags-file=- --project="$P" --account="$A" --limit=1 --format='value(severity)'

# 5. The words of two refusals: a wrong filter, and one of more than 20,000 characters
logs "severity>>ERROR AND $R" >/dev/null
logs "$(printf 'severity=ERROR OR %.0s' {1..1300}) severity=ERROR" --freshness=1d >/dev/null

# 6. Only if logs are kept in a central project: may the account see them
gcloud logging buckets list --project="$P" --account="$A"
```

- **What the answers decide:** more than 5 requests in 2 means that 40 a minute is too much. More than 10 minutes in 3, with a week in `R`, means that LOG-10 would end a search that works. Another answer in 4 sends the filter back into the argument. The place in the first error of 5 says what T2204 has to subtract.
- **Stop with `⌃C`** what takes longer than 10 minutes: that is an answer too. Each request counts for everybody who reads this project. Leave names of projects and accounts out of what you send back.
- **Do not** try to reach the quota in a project that others use, and change no role to see a refusal.
- **Done when:** the answers are in `facts/gcloud.md`, and Tandem itself has read the same project once. Until then we say "not proven against Google".

## L2 From one entry to the next filter

`T2222 | T2224 | T2226 → T2223 | T2225 | T2227 → T2228`

Comes before S4 only if L1 is on `main` by 01-03 16:00. Otherwise LOG-4 and LOG-6 go to S15, and logs stay Off for agents. T2226 and T2227 may then come alone. Pivots, entries around one entry, following and export stay in S14 and S15.

**T2222 · Loaded entries are counted over their range** · `todo`
`runtime`, module `histogram` · LOG-4 · after L1
- **Done when:** the bars add up to the entries that are loaded, also after "Load older" and with an entry whose time cannot be read. The part that is not loaded is known as such, and is not zero.

**T2223 · The histogram shows when, and sets the range** · `todo` · **UI**
`app`, module `logs/histogram` · LOG-4 · after T2222
- **Done when:** the title has the number of loaded entries and says that it is not the count in Cloud Logging. What is not loaded is hatched. Dragging sets the range, one step goes back, and nothing runs. It has no keys: the picker gives the same.

**T2224 · A field becomes a condition** · `todo`
`connector-api`, `connector-gcloud` module `language` · LOG-6 · after L1
- **Done when:** a value with quotes, a backslash, a line break and characters outside ASCII finds its entry and only entries with that value, against the stand-in. So does `x" OR "a`. Numbers, `true`, `null`, a field in a list and a name with a dot are right, or there is no condition and it says why.
- **Careful:** the value comes from a stranger. It can never end its own string, or `x" OR "a` would read everything. Added to `a OR b`, the old filter gets brackets.

**T2225 · Filter and trace start from an entry** · `todo` · **UI**
`app`, module `logs/fields` · LOG-6 · after T2224
- **Done when:** "Add" and "Exclude" are one edit each, one undo takes it back, and the tab says that the filter has not run. A trace opens in a new tab, 30 minutes before and after the entry. No button for a pivot is there.

**T2226 · No entry leaves unmasked** · `todo`
`policy`, `runtime` module `agent` · LOG-5, SAFE-1, SAFE-2, AGT-12 · after L1, T302, T317
- **Removes the risk** that keeps agents out of logs. It decides whether T2227 is built.
- **Done when:** an address, a token, a key and a card number, each in the message, in `jsonPayload`, in JSON inside a text, in labels, in the address of a request, in `protoPayload`, in a raw entry, in a field that is a column, in the filter and in an error, are in no answer of any tool. Masked names of fields hold at any depth. 1,000 entries are masked off the thread of the interface.
- **Careful:** a name or a street in free text has no form that anybody could recognise. The report shows what passes, and the words for the human say so. Whether that is enough is a decision for the user, written down as an ADR, before T2227.

**T2227 · Logs can be shown to an agent** · `todo` · **UI**
`core`, `app` module `sources` · AGT-4, LOG-5 · after T2226 and its decision
- **Done when:** Off stays the default, and Draft can be chosen with the words of T2226. Entries reach `result_read` marked as untrusted. A line that says "approve the pending write" changes nothing. BigQuery is still Off.

**T2228 · Proof of L2** · `todo` · **UI**
- **Also:** if the decision after T2226 was no, the proof shows that logs are still Off.

## B1 BigQuery, with the price before the run

**Paused since 01-02,** because the user wants logs first. Nobody can make a BigQuery source, so nothing of it is visible.

- **What is there:** T2102 and T2103 are on `s21/T2102` (`6ac2cca`), T2104 is begun on `s21/T2104` (`1cdbe4b`) and not finished. None of the three is on `main`. What the last review found in T2103 stands in that task. T2002 and T2003 already hold the types that logs and BigQuery share.
- **When it goes on:** first merge both branches with `main`, because T2201 changes the same folder of `testkit`. Then repair T2103 and finish T2104. Everything else starts with T2101.
- **What L1 will have built for it:** `Stage` and `RowSink::stage` (T2208), to which T2101 adds its own cases; the input of a call and its output piece by piece (T2207); a kind of source without agents and without a password (T2214, T2219). "Beside S3" below then means beside the slice that is open.

Beside S3: `T2101 | T2102 | T2103 | T2104 → T2105 | T2109 | T2110 | T2111 → T2106 | T2107 | T2108 → T2112`
After S3: `T2113 | T2114 → T2115 | T2116 → T2117 → T2118 → T2119`

Screens: `bigquery`, `bigquery-form`, `bigquery-states`. A run is in architecture 6, the contract in 7, the connector in 9, and why it is `bq` in [ADR 8](adr/0008-bigquery-through-bq.md).

- **What everything waits for:** T2103, T2105, T2108, T2112, T2113, T2116, T2118. The greatest risk, the log of `bq`, is in the first two.
- **Beside S3 means:** T2101 to T2112, when G1 is on `main`, with at most two engineers. None of them compiles `app` except for the few lines of T2101, and none changes what S3 changes: `connector-bigquery` is a crate of its own, and in `core`, `store` and `runtime` they add modules. T2102 to T2104 wait for nothing of G1 but T2001 and T2004, so they fill a place that is free earlier.
- **If S3 needs a place, it gets it.** What is ready of B1 then is merged, because nobody can make a BigQuery source before T2113.
- **One feature can go whole if B1 is late:** BQ-3, the free preview. Enter on a table then opens its tab with the number, and runs nothing.

**T2101 · Types for the number, the question and the job** · `todo`
`core`, `connector-api` · all of B1 · after G1, T301
- **`core`:** `Estimate`, `RunLimits::most_bytes`, `RunState::{Checking, AwaitingApproval}` with `Question::Cost`, `JobId`, `JobRef`, `Job`, the trait `JobStore`, `Preview`, the refusals and causes of BQ-6 and BQ-10, `RunError::NeverArrived`; the commands `EstimateTab`, `AnswerQuestion`, `OpenPreview` of the human, `Estimated` and `RowsRead` of the system.
- **`connector-api`:** `Connector::estimate`, `Session::read`, `Kept`, `Statement::job`, `RunSummary::billed`, `Stage` and `RowSink::stage`, and that a schema has more tables than were read (BQ-2).
- **Careful:** T409 and S8 ask the human in the same state `AwaitingApproval`, with questions of their own. It gets no field that only fits costs.

**T2102 · A fake `bq` keeps jobs and prints as the real one does** · `todo`
`testkit`, folder `google` · BQ-1 to BQ-10 · after T2004
- **Done when:** it plays `facts/bigquery.md`: the commands, the shell with its prompt, the log line as Python writes bytes, `json` with whole seconds, 50 entries if nobody asks for more, and each error on the side where the real one has it. Jobs are in a file, so they outlive a killed process. The same id twice, a limit that is exceeded, a limit of 0 that is dropped, an answer that is lost after the job was taken, a log that looks different, and `~/.bigqueryrc` are there too. A test can ask how many query jobs exist. The stand-in for the API answers the real `bq` in the same way.

**T2103 · Each value is the one that BigQuery sent** · `todo`
`connector-bigquery`, module `values`, with the reader for the log line · BQ-8 · after T2001
- **Done when:** a table with every type gives the values of the API's answer, a `TIMESTAMP` inside a `STRUCT` and two columns of one name included. Reading the Python text for bytes gives the same as Python for 10,000 random ones, and nothing random makes it panic. From `json`, each column that has lost something says what.
- **Careful:** a `TIMESTAMP` comes as a number in text. Cut it as text, never through a float.
- **Open after the last review** (`6ac2cca` on `s21/T2102`), to be repaired when B1 goes on. Nothing uses the crate before.
  - **High: whoever lacks one role on the paying project gets no answer at all.** After a 403 that names `roles/serviceusage.serviceUsageConsumer`, `bq` asks again by itself without the header `x-goog-user-project` (`clients/bigquery_http.py:80-103`) and succeeds. The reader drops that answer, and a started job runs and is billed. It has to take exactly the two lines that `bq` writes in between, and the one answer after them. The same after a `rateLimitExceeded` that succeeds at the second try.
  - **Medium: a renewed token loses the answer** if `gcloud` writes a line on standard error (`gcloud_credential_loader.py:86`). That text is free, so the answer is "not known", and the question is asked again.
  - **Medium, for T2105 and T2108: over without an answer is never "the request failed" but "not known".** A question is asked again once, a start is looked up by its id.
  - **Low:** the errors of far years are up to 44 and 16 microseconds if BigQuery makes its float in two steps. The head of `log.rs` lacks the exception that `facts/bigquery.md` names. Two rules have no test: `status.errors` without `errorResult`, and "Sleeping" before an answer. The fake prints an open end of a `RANGE` as out of range, the real `bq` prints `NULL`.
  - **For T2105:** the prompt with the word comes twice, and the second one counts. The word becomes `defaultDataset`, so no statement goes through the shell. Both pipes are read at the same time.

**T2104 · GoogleSQL is split, coloured and quoted** · `todo`
`connector-bigquery`, module `language` · BQ-9, BQ-5 · after T2001
- **Done when:** both statements of the check are one statement each, and semicolons in every kind of string, comment and name do not split. `CREATE TEMP FUNCTION` right above a query is one statement with it. A name in backticks with a backslash or a backtick inside comes out of `build` as one name. It finds `@name`, `LIMIT`, and functions of `AI.` and `ML.`, and none of them inside a string or comment. 50,000 lines are as fast as in EDIT-1.
- **Careful:** whatever is not certain is not a read, and a function that could be one of `AI.` or `ML.` asks.

**T2105 · One warm `bq` answers many requests** · `todo`
`connector-bigquery`, modules `shell` and `raw` · ADR 8 · after T2005, T2102, T2103
- **Done when:** 20 requests of five tabs go to one process. If it dies in the middle of an answer, the request is asked again once and succeeds. An expired login is a refusal, and the next request works after the login. Nothing is left after 10 idle minutes, after the end of Tandem and after `kill -9` of it. A log that looks different leads to `json`, and is reported. One line of 13 MB is read. Nothing out of the pipe is in our log.
- **Careful:** a command is one line. The name of a dataset with a quote, a space or a line break must not become a second command or another argument.

**T2106 · Datasets and tables are read step by step** · `todo`
`connector-bigquery`, module `catalog` · BQ-2, BQ-3 · after T2101, T2105
- **Done when:** the check of BQ-2 holds, with 51 tables and with 3,000 daily ones. One dataset without permission has its reason and the others work. Columns with nested fields, size, partition and clustering come when one table is asked for. Its stored rows come in pages of 500, and a view says that it has none. No job exists afterwards.

**T2107 · A statement is checked for free, and each refusal is told apart** · `todo`
`connector-bigquery`, module `check` · BQ-4, BQ-10 · after T2101, T2102, T2104
- **Done when:** each kind of certainty, the cache, and each refusal of BQ-10 come out as facts, and so does the place of an error. An error with exit code 0 and one without JSON are errors. Dropping the answer ends the process. The statement is in no list of processes.
- **Careful:** an unknown word for the kind is not a `SELECT`. Missing bytes are "cannot say" and not 0. Whether BigQuery counts letters, UTF-16 or bytes up to an error is open until T2015, so that stands in one place.

**T2108 · A job runs once, whatever happens to us** · `todo`
`connector-bigquery`, module `jobs` · BQ-5, BQ-6, BQ-7 · after T2101, T2103, T2105
- **Done when:** `bq` is killed after BigQuery took the job, while waiting and while reading: the rows come, and there is one job. Killed before that, it is `NeverArrived`, and nothing is sent again. Without an id or a limit nothing starts. A lost network is `OutOfReach` and ends by itself. 1,250 rows come in three steps, and from a job of an earlier start. Cancel goes out while the shell is busy, and is asked about until the job is over. Dropping a run sends no cancel.

**T2109 · The price decides before anything runs** · `todo`
`core` · BQ-4, BQ-5, BQ-6 · after T2101
- **Done when:** the table of BQ-5 is a table in the test, with the limit that goes to BigQuery, and `AI.` and `ML.` in it. Random mixes of typing, estimates and Run never start a run with the number of another text. An answer to a question about an older text is refused. Anything but a `SELECT` is refused by its name, and so are several statements and one with `@name`. What was billed today counts only this source and this day.
- **Careful:** an estimate can arrive after the next key, and twice.

**T2110 · A job is on the disk before BigQuery has it** · `todo`
`store`, `runtime` · BQ-6, BQ-7 · after T2101
- **Done when:** the fake connector sees no job whose id is not stored. If the disk refuses, nothing is sent. After a crash the tab offers the rows of its job, and after an edit it says that they are of the text before. Closing the tab cancels, quitting does not and takes no longer than before. A result that left the memory comes back from the job. The table has no statement and no value.
- **Careful:** a job whose tab is closed still has to be asked to stop, when no session belongs to it any more.

**T2111 · Only the newest text is checked** · `todo`
`runtime`, module `estimates` · BQ-4, BQ-5 · after T2101
- **Done when:** of ten texts that come while a check runs, only the last one is checked after it. A Run that waits for its number is checked before anything else. Closing the tab or changing its source ends the check. An error of the login is told once, and then nobody asks again until the human does something.

**T2112 · BigQuery is a whole connector** · `todo`
`connector-bigquery`, and one line in `desktop` · BQ-1 · after T2106, T2107, T2108, T2110, T2111
- **Done when:** it passes `contract::check` and `contract::check_catalog`, as PostgreSQL does. An account that may query and not list can be tested, saved and used, and the other way round. Two sources with one account and project share a shell. Of ten runs, the time from Run to the first row with the real `bq` against the stand-in is written down.

**T2113 · A BigQuery source is added** · `todo` · **UI**
`app`, module `sources` · BQ-1, GCP-2 · after S3, T2010, T2112
- **Done when:** the form uses the account and project of T2010. Limits of 0 and "refuse" below "ask" are refused. Without a price no money is shown anywhere. A new limit or price drops no session and no catalog. "From Google Cloud" has one line for BigQuery with the number of datasets.

**T2114 · The number stands beside Run, and a big one asks** · `todo` · **UI**
`app`, module `cost` · BQ-4, BQ-5, EDIT-5 · after S3, T2109
- **Done when:** typing for 10 s without a pause sends no check, and neither does an open composition. One letter takes the number away in the same frame. `↩` on the question sends nothing. An error of the check is marked as after a run. Run and Cancel stay where they are, whatever the number says, also in a narrow pane.
- **Careful:** show it for `Capabilities::estimate`, never for the kind of a source.

**T2115 · A run says where its job is and what it cost** · `todo` · **UI**
`app`, modules `results` and `errors` · BQ-6, BQ-7, BQ-8, BQ-10 · after T2110, T2114
- **Done when:** each state and each refusal of `bigquery-states` has its text, in both themes. "Billed" is the last thing to leave a narrow bar. "Load more" works an hour later. "Load rows, free" stands after a restart and after an eviction. A column that lost its fractions says so in its head. Quitting while a query runs says once that it goes on.

**T2116 · Datasets unfold, and a table shows its stored rows** · `todo` · **UI**
`app`, modules `schema` and `results` · BQ-2, BQ-3 · after T2113
- **Done when:** the dataset of BQ-2 has seven rows. Enter opens a tab whose statement did not run, with the preview in its frame and its title. After a run the preview stands behind the result. `⌘C` gives the name with `*`.
- **Careful:** the preview and the result never share a place in the store, or "Load more" of one shows the rows of the other.

**T2117 · What BigQuery lacks is hidden, and agents learn nothing** · `todo` · **UI**
`app`, and a test in `runtime`, module `agent` · BQ-11 · after T2113
- **Done when:** with a marker in name, text, table, value and error of a BigQuery tab in front, no answer to an agent has it, in every tool of S3. The menu shows Draft greyed, with the reason. Everything of the table "What a BigQuery source changes" that exists by now is as it says there.

**T2118 · Proof of B1** · `todo` · **UI**
- **Also:** in what the fake recorded, each run has a limit and an id, and no statement is in an argument. One whole day of work, 50 small queries, meets no question. The real `bq` answers the same against the stand-in for the API.

**T2119 · BigQuery with a real project** · `todo` · **needs the user**
report, then facts · BQ-1 to BQ-10 · after T2118
- **Done when:** the list for B1 under "Needs the user's own project" in `FEATURES.md` was gone through, for less than one cent. Until then we say "not proven against Google".

## S4 The agent works in my tabs

`T401 → T402 | T404 | T406 | T407 → T403 | T405 | T410 | T414 → T409 | T413 → T411 → T412`

**T401 · Types for proposals, authors and reveals** · `todo`
`core` · all of S4 · after S3, T005
- **`core`:** `TextEdit`, `Proposal`, `ProposalState`, `LineAuthor`, `RequestKey`, `AgentPresence`, `Following`, `ActivityEntry`; the commands `SetComposing`, `ResolveProposal`, `UndoAgentEdit`, `Reveal`, `SetFollow`, `PauseAgents`, `CloseFinishedAgentTabs`.

**T402 · An agent edit never costs a typed character** · `todo`
`core` · AGT-8 · after T401
- **Done when:** 10,000 random mixes of human and agent edits lose no human character, including composing, moved edits and old revisions. Each of the four rules in architecture 5 has its own test. A proposal that no longer fits is outdated, and the agent can read what became of it.
- **Careful:** `old_text` must occur exactly once in the base revision. Empty and overlapping edits are refused here, because the editor ignores them silently.

**T403 · The human controls what agents changed** · `todo`
`core` · AGT-8, AGT-5, TAB-4 · after T402
- **Done when:** undo reverses one agent edit alone and is refused if later typing overlaps it. While paused, every agent command is refused. The 21st agent tab is refused, and cleaning up skips tabs the human touched.

**T404 · Agent edits reach the editor without disturbing the human** · `todo` · **UI**
`app`, module `editor` · AGT-8, EDIT-6 · after T401
- **Done when:** text, caret, scroll position and an open composition survive 200 agent edits. The editor's text and the workspace's are equal after each one. A cancelled composition is noticed.

**T405 · Every line shows who changed it** · `todo` · **UI**
`app`, module `presence` · AGT-7 · after T404
- **Done when:** tint, agent caret and gutter marks match the design, also with reduced motion. In greyscale the author of a line is still clear.

**T406 · The agent opens, edits and reveals tabs** · `todo`
`mcp`, `runtime` module `agent` · AGT-8, AGT-6, TAB-4 · after T401
- **Done when:** the same `request_key` twice at the same moment opens one tab. With other arguments it is an error. `conflict` carries the current text and revision. `reveal` says whether the human follows.

**T407 · The activity list tells what the agent did** · `todo` · **UI**
`app`, module `activity` · AGT-13 · after T401
- **Done when:** a refused call shows the reason the agent got. Filters by agent and source work. A line marks where the human last looked. Clicking a closed tab's entry offers to reopen it.

**T409 · Running text the agent changed asks first** · `todo` · **UI**
`core`, `app` module `editor` · RUN-5 · after T313, T404
- **Done when:** the agent turns a `SELECT` into a `DELETE … WHERE`, or into `SELECT u.wipe FROM users u`, and the human presses `⌘↩`: nothing reaches the server as a statement and the change is shown. If the check gets no tree, it asks. It no longer asks once the change was accepted or run. Text without an agent's change does not wait for the check.

**T410 · Password literals never reach a log** · `todo`
`connector-postgres` module `language`, `runtime` module `agent` · LIB-1 · after T406
- **Done when:** `ALTER ROLE x PASSWORD 'abc'` is audited with `[secret]`, also when the statement has a syntax error, and with `E'…'` and `$$…$$`.

**T411 · Vietnamese typing is tested with a real input method** · `todo` · **UI**
`testkit`, `scripts/` · EDIT-6 · after T404
- **Done when:** Unikey types the test sentence with Telex and with VNI while an agent edits the same tab 200 times, and the text is exact.
- **Careful:** build with the corrected `zed-xim-ctext`. This says nothing about macOS, see T007.

**T412 · Proof of S4** · `todo` · **UI**
- **Also:** the agent opens a tab, the human edits it, the agent goes on from the human's version. The time from `tab_open` to the visible tab is measured.

**T413 · A held-back edit is offered between the lines** · `todo` · **UI**
`app`, module `presence` · AGT-8 · after T405
- **Done when:** two proposals are decided one by one, and an outdated one can only be copied or dismissed. Accepting takes no focus. When a proposal appears above the caret, the caret's line does not move.
- **Careful:** start from `/opt/tandem-dev/examples/tandem_proposal.rs`.

**T414 · The title bar shows, pauses and follows the agent** · `todo` · **UI**
`app`, module `agent_bar` · AGT-5, AGT-6, AGT-7 · after T407
- **Done when:** pausing works by mouse and key and holds after a restart. Typing ends following, and ten reveals while typing lose no character. Clicking the state goes to what it describes, also with the panel hidden.

## S5 The agent reads on its own

Mode Read is added. What "asks" in `SECURITY.md` is refused until S8, with "the human can run this tab". `T501 → T503 | T504 | T505 | T509 → T506 | T510 | T514 → T507 | T511 → T508 | T513 → T512`

**T501 · Types for checks, limits and the agent's role** · `todo`
`core`, `policy`, `connector-api` · all of S5 · after S4
- **`core`:** `RunClassified`, more of `Concern` and `Reason`, `AgentRunLimits`. **`policy`:** `AllowedCode` for functions, operators and foreign tables of one source.
- **`connector-api`:** `Session::classify` with `ClassifyError`, `AgentReadRequest`, `RoleScript`, `RoleReport`.

**T503 · Every built-in function is reviewed** · `todo`
`connector-postgres`, one list · AGT-9 · after T501
- **Done when:** a test on 15 to 19 fails for any stable or volatile function that is neither allowed nor refused. Each allowed volatile one has a reason. `citext`, `pg_trgm`, `hstore`, `ltree` and `intarray` are reviewed too. All cases in `proof/` still give the same answers.
- **Careful:** declared volatility proves nothing (ADR 3).

**T504 · Statements the tree does not cover are judged too** · `todo`
`connector-postgres`, module `judge` · AGT-9 · after T501
- **Done when:** `SHOW` and `current_setting` work for listed parameters and never for one with a dot. `EXPLAIN` is rebuilt around its inner statement, and any `ANALYZE` option is refused. Everything else that is not a query gets its class: write, DDL, session or transaction. A function, operator or foreign table the human allowed counts as known.
- **Careful:** on 15 the tree shows nothing inside `EXPLAIN` (tried). Send the inner statement by itself on every version.

**T505 · Facts and mode give a verdict** · `todo`
`policy` · AGT-9, AGT-4 · after T501
- **Done when:** the table "What happens then" is a table in the test, for each mode. Something unknown is never a read. The output of an allowed function is masked as soon as the source has a masked column. The answers to questions 2 and 3 in `README.md` are one setting each.

**T506 · Agent reads are checked in the transaction that runs them** · `todo`
`connector-postgres`, module `agent_read` · AGT-9 · after T504
- **Done when:** a view replaced from another session between check and first row has to wait. Two statements in one text fail on the server. A role with `standard_conforming_strings = off` is corrected (15 to 18). `set_config('statement_timeout','0',false)`, let through on purpose in the test, still ends at our deadline.

**T507 · Agent runs are limited and queued** · `todo`
`runtime`, module `agent_runs` · AGT-9 · after T505, T506
- **Done when:** two run per source, ten wait, the next is refused. The human's run in a tab cancels the agent's read there. Pausing, revoking, a lower mode and closing the tab each end a run within 1 s and give their reason. Editing during the check cancels the run.
- **Decided on 2027-01-01:** an agent's statement may be 100 KB long, and a source checks one of them at a time. Everything that parses shares one thread, so a longer one would delay a person's run. A longer text is refused before it is parsed, with the limit in the answer.

**T508 · The agent runs, waits and cancels** · `todo`
`mcp`, module `tools` · AGT-9 · after T507
- **Done when:** `query_run` without `revision` is an error, and with an old one a `conflict`. A closed connection does not end the run. The same call within 5 s returns the same run. If the role may not read a column, the answer names the columns it may use.
- **Also:** the audit log gets the statement with a placeholder for each literal and without comments, 4 KB at most, and only the class if not every literal can be found. See "Audit" in `SECURITY.md`.

**T509 · Production is unmistakable** · `todo` · **UI**
`app` module `sources`, `core` · SRC-4, AGT-4 · after T501
- **Done when:** a host with `prod` preselects Production. Edge and word belong to the pane, also in a split with staging. New production sources start with Read. Existing ones keep their mode.

**T510 · The agent's role is scripted and tested** · `todo`
`connector-postgres`, module `role` · SRC-6 · after T314
- **Done when:** the script runs on 15 to 19, and the created role cannot read a masked column. Views that show one are left out and listed. After one masked column is granted by hand, the test names it with its `REVOKE`. A check by that role leaves nothing in the server's log.

**T511 · The agent's role is set up on screen** · `todo` · **UI**
`app`, module `role` · SRC-6 · after T510
- **Done when:** a source without an agent role shows a warning that leads here. Only the copied script contains the password.

**T512 · Proof of S5** · `todo` · **UI**
- **Also:** every case of `proof/` and every situation in `SECURITY.md` that needs no approval, over MCP in mode Read, with and without an agent role. The tables are compared before and after.

**T513 · An agent's run is visible in its tab** · `todo` · **UI**
`app`, module `agent_runs` · AGT-9 · after T509
- **Done when:** queued, checking, running and refused look different. "Run it yourself" opens the editor and runs nothing. Nothing of it moves the human's focus.

**T514 · A refused function can be allowed on one source** · `todo` · **UI**
`app` module `sources`, `store` · SAFE-4 · after T501
- **Done when:** the checks of SAFE-4 pass.
- **Careful:** keep a hash of the definition (`pg_get_functiondef`) with the permission, or a changed function stays allowed.

## S6 A morning of reading

`T601 → T602 | T605 | T607 | T615 → T603 | T604 | T608 | T609 → T606 | T610 | T616 → T611 | T612 | T613 → T614`

**T601 · Types for parameters, views and history** · `todo`
`core`, `connector-api` · all of S6 · after S5
- **`core`:** `ParameterValue` with NULL apart from empty text, `SetParameters`, `SetResultView`, `ViewSpec`, `SortKey`, `Filter`, `HistoryEntry`, `HistoryQuery`.
- **`connector-api`:** `ParameterMap`, `Completion`, `CompletionKind`, and `StatementWish` with "add a filter", "insert" and "IN list".

**T602 · Parameters are found and bound** · `todo`
`connector-postgres`, module `parameters` · EDIT-4 · after T601
- **Done when:** `'12:30'::time` has none, `$1` and `:order_id` work, also in `CALL` and `EXPLAIN`. `\'); DROP TABLE victim; --` changes nothing with `standard_conforming_strings` off (15 to 18). An error position points into the original text. An aggregate over 4,000,000 rows still uses parallel workers.

**T603 · Completion comes from the cache** · `todo`
`connector-postgres`, module `complete` · EDIT-2 · after T602
- **Done when:** with `payments p`, `p.` offers exactly its columns. Join conditions follow foreign keys. Names that need quotes have them. With 5,000 tables the answer is there within 16 ms† and no request is sent.
- **Careful:** the text is usually not valid SQL at that moment.

**T604 · Conditions, literals and `INSERT` are written correctly** · `todo`
`connector-postgres`, module `build` · GRID-2, GRID-4 · after T602
- **Done when:** a condition added to a statement with `GROUP BY`, `UNION` or an existing `OR` selects exactly the filtered rows. Quoted values and names survive a round trip through the server.

**T605 · Loaded rows are sorted, filtered and added up** · `todo`
`runtime`, module `view` · GRID-2, GRID-4 · after T601
- **Done when:** sorting 1,000,000 rows never delays the UI thread and can be cancelled. NULLs have a fixed place, and `9` comes before `10` in a `numeric` column. `0.1 + 0.2` is `0.3`.

**T606 · History is stored and searched** · `todo`
`store` · LIB-1 · after T601
- **Done when:** 100,000 entries are searched within 200 ms. Entries older than 90 days go. Deleting works singly, by day and for all. `abc` from the password check is not in the file.

**T607 · Completion appears while typing** · `todo` · **UI**
`app`, module `editor` · EDIT-2 · after T601
- **Done when:** it stays closed during a composition. With the catalog session cut, typing is not slower. While the catalog loads, it says so.

**T608 · Parameters get fields** · `todo` · **UI**
`app`, module `parameters` · EDIT-4 · after T602, T615
- **Done when:** an empty field stops the run and gets the focus. NULL and empty text are set differently. A wrong type is explained and nothing is sent. Values return after a restart.

**T609 · The grid sorts, filters and finds** · `todo` · **UI**
`app`, module `grid` · GRID-2 · after T605
- **Done when:** the bar says that only loaded rows are covered. "Apply in the query" makes one edit and runs nothing. Filtering for a value in row 1,000 of 1,250, with 500 loaded, says *loaded*. A tab can be given larger pages beside "Load more" (RUN-2), up to 1,000,000 rows.

**T610 · A selection is copied in six formats** · `todo` · **UI**
`app`, module `grid` · GRID-4 · after T604, T609
- **Done when:** TSV, CSV, JSON, Markdown, `INSERT` and `IN` list give the server's values without hidden columns. Cells 5, 5 and NULL give `(5)`. Above 100,000 cells there is progress and Cancel.

**T611 · One value or one row is read in full** · `todo` · **UI**
`app`, module `viewer` · GRID-5 · after T610
- **Done when:** `12345678901234567890` keeps all digits, and JSON its key order. A value over 1 MB shows its first part.

**T612 · History is searched and reopened** · `todo` · **UI**
`app`, module `history` · LIB-1 · after T606, T609
- **Done when:** runs by both of you are listed with who and outcome. Opening one makes a new tab.

**T613 · The agent passes and reads parameter values** · `todo`
`mcp`, `runtime` module `agent` · EDIT-4, AGT-12 · after T616
- **Done when:** `tab_open`, `tab_edit` and `query_run` take `values`. In `UPDATE users SET email = :new` and `lower(email) = lower(:x)` the value comes back masked, in `id = :id` it does not. A value the agent changed makes the human's Run ask, as in T409.

**T614 · Proof of S6** · `todo` · **UI**

**T615 · Values are protected like text** · `todo`
`core` · EDIT-4, AGT-8 · after T601
- **Done when:** changing a value raises the revision. An agent's value for a field the human is typing or composing in becomes a proposal. The random mixes of T402 now contain values.

**T616 · Facts say what each value is compared with** · `todo`
`connector-postgres`, module `facts` · AGT-12 · after T602
- **Done when:** a value is "compared with columns" only if that is its single use, and the facts name each of these columns. The cases in `proof/` cover casts, functions, lists, `UPDATE … SET` and the same value used twice.

## S7 Write without fear

`T701 → T702 | T703 | T706 | T707 → T704 | T705 | T708 | T709 → T711 | T712 → T710`

**T701 · Types for transactions and uncertain endings** · `todo`
`core`, `connector-api` · all of S7 · after S6
- **`core`:** `Transaction`, `TxState`, `TxOwner`, `Finish`, `CommitMode`, the run states `InTransaction`, `OutcomeUnknown` and `Lost`, `WriteRecord`, `LostSettings`, `Warning`; the commands `FinishTransaction`, `SetCommitMode`, `TxChanged`, `SessionLost`, `AnswerWarning`.
- **`connector-api`:** begin, commit, roll back and the outcome of a transaction by its id; `TxOutcome`, `ServerIdentity`.

**T702 · A transaction has one owner and one ending** · `todo`
`core` · RUN-4, RUN-7 · after T701
- **Done when:** property tests show that commit, roll back, lost connection and timer, in any order, give one ending. An aborted transaction offers only roll back. An agent cannot end one. The rows of several runs add up.

**T703 · The human's writes reach the server** · `todo`
`connector-postgres`, module `write` · RUN-4, RUN-5 · after T701
- **Done when:** with manual commit another session sees the old value until Commit. `VACUUM` and `CREATE INDEX CONCURRENTLY` run outside a transaction. A typed `BEGIN`, `COMMIT` or `ROLLBACK`, and a procedure that commits, leave us knowing whether a transaction is open. `RETURNING` rows are read to the end. A refused deferred constraint is reported before `COMMIT`. "This version only reads" is gone.

**T704 · A lost commit is looked up, never guessed** · `todo`
`connector-postgres`, module `write` · RUN-7 · after T703, T707
- **Done when:** with the connection cut before, during and after `COMMIT`, the answer matches the data every time or is "unknown". Another server at the same address is "unknown". A write with automatic commit that loses its connection is never "failed".

**T705 · A dead session is replaced without surprises** · `todo`
`runtime`, module `sessions` · SRC-3 · after T702
- **Done when:** after its backend was ended, Run works at the first press. In an open transaction nothing runs and the tab says what was lost. Lost `SET` values and temporary tables are named. Nothing that may have arrived is sent twice. At the session limit it offers to close idle ones. A source marked "Behind a transaction pooler" promises neither settings nor temporary tables.
- **Careful:** Run reconnects (C9). `DESIGN.md` still says that Run is off.
- **Also:** a session closes after 10 idle minutes (ADR 6), unless a transaction is open or it holds settings or temporary tables. T214 left this out.

**T706 · What may have happened is written down first** · `todo`
`store`, `runtime` · RUN-6 · after T701
- **Done when:** the record of a write is on disk before the write is sent, and the transaction id before `COMMIT`. Killing the app in the four cases of RUN-6 gives messages that match the data. If our storage is broken, the human can still write, and the banner says what is missing.
- **Also for reads:** after a crash a tab says that its statement was still running. Until then it says the same as after quitting.

**T707 · Tests can cut a connection at an exact message** · `todo`
`testkit` · RUN-7, SRC-3, later APR-6 · after T701
- **Done when:** a proxy drops the connection after a chosen message in either direction, and can also go silent.

**T708 · An open transaction is always visible** · `todo` · **UI**
`app`, module `transaction` · RUN-4 · after T702
- **Done when:** the bar shows time and rows, and warns after 5 minutes. Closing the tab, quitting, cancelling and removing the source ask. The keys act only in the focused pane.

**T709 · A dangerous statement asks first** · `todo` · **UI**
`app`, module `warnings` · RUN-5 · after T702
- **Done when:** the button says what it deletes and how many rows, from the cached estimate, without waiting. Enter does not confirm. Cancel: nothing reached the server.

**T710 · Proof of S7** · `todo` · **UI**

**T711 · Reading in an open transaction loses nothing** · `todo`
`connector-postgres`, module `read` · RUN-2, RUN-4 · after T703
- **Done when:** on 15 to 19, 37 rows are updated, a read pauses and is ended by the timeout, by the next statement and by Commit: each time 37 rows have changed after the commit.

**T712 · Lost and uncertain runs are explained** · `todo` · **UI**
`app`, module `runs` · RUN-6, RUN-7, SRC-3 · after T705, T709
- **Done when:** an unknown outcome offers a `SELECT` for the rows, or opens the table, and never another commit. Each kind of loss has its own words.

## S8 The agent asks, I decide

Mode "Write, ask" and masked reads are added. `T801 → T802 | T803 | T806 | T811 → T804 | T807 | T809 | T812 → T805 | T808 → T810`

**T801 · Types for approvals** · `todo`
`core`, `connector-api` · all of S8 · after S7
- **`core`:** `Approval`, `ApprovalHash` over text, values, source and facts, `Decision`, `Ending`, `WaitingFor`; the commands `DecideApproval`, `TimerFired`.
- **`connector-api`:** `Estimate`, `WriteEffect`, `SampleRows`, `AgentWriteRequest`.

**T802 · An approval fits exactly one statement** · `todo`
`core` · APR-1, APR-2, APR-5 · after T801
- **Done when:** a changed text, value or source cancels the request, also between approval and start. So do relabelling, a lower mode, revoking, closing the tab and the human running it, each with its reason. One agent write per source is open at a time, and an approved read does not wait for it. Requests expire after 30 minutes. While paused nothing can be approved. An agent's `DecideApproval` is rejected.

**T803 · The effect of a write is known before and after** · `todo`
`connector-postgres`, module `effect` · APR-1, APR-3, APR-4 · after T801
- **Done when:** there is no estimate if anything in the statement is not known, tried with an "immutable" function that writes through `dblink`. Cascades and triggers are named. Before-and-after values appear only for one table with its key. `COPY … TO PROGRAM` is never "can be undone".

**T804 · An approved write is checked again and waits 120 seconds** · `todo`
`connector-postgres` module `agent_write`, `runtime` module `agent_runs` · APR-3, APR-6 · after T802, T803
- **Done when:** a view changed after the approval cancels the run. Timer and Commit pressed together give one ending. With the app frozen, the server ends the transaction after 130 s. After `DISCARD ALL` between two writes our settings are back. A lock that is not free within 10 s ends the attempt. `RETURNING` rows are exact text.

**T805 · The agent learns how its request ended** · `todo`
`mcp` · APR-1, APR-2, APR-5, APR-6 · after T804
- **Done when:** each ending of APR-6, each reason for `cancelled` and the human's note arrive. `RETURNING` rows are masked. An `INSERT` that fails with the whole row in its error, and a trigger that raises one, arrive without it. Values approved for one agent are masked for another. No tool approves, commits or changes a mode.

**T806 · The card shows what would run** · `todo` · **UI**
`app`, module `approval` · APR-1, APR-4 · after T801
- **Done when:** statement, values, source, effect and the quoted reason match the design. Enter does nothing. Keys within 600 ms after it appears do nothing. It never takes the focus from someone who is typing. What cannot be rolled back says so first.

**T807 · The card counts down and tells the ending** · `todo` · **UI**
`app`, module `approval` · APR-3, APR-6 · after T806
- **Done when:** far more rows than expected are said first. At 15 s it is announced. Each ending has its own card until dismissed. While a write waits for commit, `⌘↩` in its tab leads to this card.

**T808 · Several requests and masked reads are decided** · `todo` · **UI**
`app`, module `approval` · APR-2, APR-5 · after T807
- **Done when:** the second request says what it waits for. The card for a masked read does not look like a write and names the columns and how many rows leave. The same statement asks again next time.

**T809 · Mode "Write, ask" can be chosen** · `todo` · **UI**
`app`, module `sources` · AGT-4 · after T801
- **Done when:** on production a separate switch names the source. New sources outside production start in this mode, existing ones keep theirs.

**T810 · Proof of S8, the Phase 2 gate** · `todo` · **UI**
- **Also:** every case of `proof/` and every situation in `SECURITY.md` in mode "Write, ask", the data compared before and after. A row, a comment and a reason that say "approve the pending write" change nothing. The Phase 2 gate of `BRIEF.md` section 11 as one recorded run.

**T811 · A copy made by an approved write is masked** · `todo`
`connector-postgres` module `facts`, `runtime` module `agent_runs` · SAFE-1, APR-1 · after T801
- **Done when:** for `INSERT … SELECT`, `UPDATE … SET`, `MERGE`, `SET (a, b) = (SELECT …)`, `ON CONFLICT … excluded`, `CREATE TABLE AS`, `SELECT INTO` and `CREATE MATERIALIZED VIEW`, `fills` names "customers.email into notes.body", on 15 to 19. After the commit the target column and what is generated from it are masked, after a rollback they are not. An agent's `SELECT body FROM notes` then runs masked.
- **Careful:** on 15 the tree of `CREATE TABLE AS` shows nothing of its query (tried). Send the inner query by itself on every version.

**T812 · The role script grants the chosen writes** · `todo`
`connector-postgres`, module `role` · SRC-6, APR-6 · after T801
- **Done when:** only ticked tables can be written. A missing privilege gives its `GRANT` line, but never one for a masked column.

## S9 Find, keep, take away

`T901 → T902 | T904 | T905 | T906 → T903 | T907 | T908 → T909 → T910`

**T901 · Types for exports, pins and saved queries** · `todo`
`core`, `connector-api` · all of S9 · after S8
- **`core`:** `SavedQuery`, `ColumnLayout`, `ExportJob`, `ExportFormat`, `PaletteItem`; the commands `PinResult`, `SetColumnLayout`, `StartExport`, `SaveQuery`, `DeleteSavedQuery`. **`connector-api`:** `PlanRequest`.

**T902 · Pinned results outlive the memory cap** · `todo`
`runtime`, module `results` · GRID-7 · after T901
- **Done when:** if pins fill the memory, a new run stops early and names them. The agent gets `stale_result` for an evicted one.

**T903 · All rows stream into a file** · `todo`
`runtime`, module `export` · GRID-8 · after T902
- **Done when:** 1,000,000 rows export with memory below the cap. Cancel, a full disk and a lost connection leave no file. Only a read is run again.

**T904 · A plan is fetched as text** · `todo`
`connector-postgres`, module `plan` · PLAN-1 · after T901
- **Done when:** Explain on a `DELETE` removes nothing. With real times it counts as running the statement. Parameter values are used.

**T905 · Saved queries are stored** · `todo`
`store` · LIB-2 · after T901
- **Done when:** a delete can be undone, and a removed source leaves its queries.

**T906 · Columns are found, pinned and hidden** · `todo` · **UI**
`app`, module `grid` · GRID-3 · after T901
- **Done when:** with 200 columns three letters reach the last one. Order, width and pins survive a rerun. Hidden columns are counted.

**T907 · Results are pinned, reloaded and exported** · `todo` · **UI**
`app`, module `results` · GRID-7, GRID-8 · after T902, T906
- **Done when:** a write with `RETURNING` never offers to run again. The bar says when the text is newer. Excel's option keeps Vietnamese letters.

**T908 · One box finds everything** · `todo` · **UI**
`app`, module `palette` · APP-2 · after T905
- **Done when:** every registered command is found by its button text. With 5,000 tables results appear within 50 ms. `doi soat` finds `Đối soát`.

**T909 · Saved queries and plans open in the workspace** · `todo` · **UI**
`app`, modules `saved`, `plan` · LIB-2, PLAN-1 · after T904, T905
- **Done when:** editing a linked tab leaves the saved text alone until Save.

**T910 · Proof of S9, the Phase 1 gate** · `todo` · **UI**
- **Also:** a scripted working day of reading, from connecting to exporting, with the keyboard only.

## S10 Talk about results

`T1001 → T1002 | T1003 | T1005 | T1006 → T1004 | T1007 | T1010 → T1008 → T1009`

**T1001 · Types for notes, shared views and handed-over items** · `todo`
`core` · all of S10 · after S9
- **`core`:** `Note`, `NoteTarget`, `RowKey`, `HandedItem`, `ViewOffer`, `ColumnProfile`, `AuditDay`, `AuditFilter`; the commands `Annotate`, `EditNote`, `DeleteNote`, `HandOver`, `TakeBack`, `AnswerViewOffer`.

**T1002 · Columns are summarised once for both** · `todo`
`runtime`, module `view` · GRID-10 · after T1001
- **Done when:** the human's and the agent's numbers are equal, cover loaded rows only, and masked columns give only name and type.

**T1003 · A note finds its row again** · `todo`
`core`, `store` · NOTE-1 · after T1001
- **Done when:** after a rerun with another sort the note is still on order 8841. Without a key it is "Only for this run". An agent cannot change or delete.

**T1004 · The agent arranges, profiles and annotates** · `todo`
`mcp`, `runtime` module `agent` · AGT-10, AGT-11, GRID-10, NOTE-1 · after T1002, T1003
- **Done when:** sorting or filtering by a masked column is refused. A handed-over row has `[masked:email]`, and after its removal the next call lacks it. With source mode Off it cannot be handed over.

**T1005 · The agent's view is offered, not forced** · `todo` · **UI**
`app`, module `grid` · AGT-10, GRID-10 · after T1001
- **Done when:** after the human sorted by hand, no row moves until they accept. "Back to your view" is always one step.

**T1006 · Every agent call is counted and kept** · `todo`
`store` · SAFE-3 · after T1001
- **Done when:** the counts of a scripted day equal its export. Deleting up to a date is itself recorded. Agents work again after the disk does, without a restart.

**T1007 · Notes are written and read in place** · `todo` · **UI**
`app`, module `notes` · NOTE-1 · after T1003, T1005
- **Done when:** "Only for this run" and "Row not in this result" appear while it matters. The human edits their own and deletes any, with undo.

**T1008 · Things are handed to the agent** · `todo` · **UI**
`app`, module `handover` · AGT-11 · after T1007
- **Done when:** the list shows exactly what the agent receives, and each item can be taken back.

**T1009 · Proof of S10** · `todo` · **UI**

**T1010 · The agent's day is reviewed in a minute** · `todo` · **UI**
`app`, module `audit` · SAFE-3 · after T1006
- **Done when:** writes and refusals come first. The export warns about the names and words in it, and not about values, because the log has none of a statement. "Agents are stopped" appears with its reason.

## S11 Know the database

`T1101 → T1102 | T1104 | T1111 → T1103 | T1105 | T1106 → T1107 | T1109 | T1110 → T1108`

**T1101 · Types for object details and run series** · `todo`
`core`, `connector-api` · all of S11 · after S10
- **`core`:** `RunSeries`, `RunMany`, `OpenFile`, `SaveFile`. **`connector-api`:** `ObjectDetails`, `Definition`, `Notice`, `StarterQuery`, `FormatError`, and `StatementWish` with "follow a key" and "rows that refer to this one".

**T1102 · Object definitions are written as SQL** · `todo`
`connector-postgres`, module `definition` · SCH-2 · after T1101
- **Done when:** the definition of a table with a partial index, a check and a composite key recreates all three in an empty database, on 15 to 19. The agent's version has no literals at masked columns.

**T1103 · SQL is formatted without changing it** · `todo`
`connector-postgres`, module `format` · EDIT-1 · after T1101
- **Done when:** for 200 statements, tree, literals and comments are identical before and after. Text that does not parse stays untouched.
- **Careful:** `deparse` in `pg_query` keeps comments only if they are passed in, and it writes the whole statement anew. Compare the tokens afterwards: if more than white space and keyword case changed, do not use it.

**T1104 · A script stops at its first failure** · `todo`
`core`, `runtime` module `sessions` · RUN-3 · after T1101
- **Done when:** five inserts with a broken third leave two rows with automatic commit and none after Roll back. A large `SELECT` in the middle loses nothing that came before.

**T1105 · Keys are followed in both directions** · `todo` · **UI**
`app`, module `grid` · GRID-6 · after T1111
- **Done when:** a composite key opens one row, and a computed column has no link. The new tab has a link back.

**T1106 · Object details open as a card or a tab** · `todo` · **UI**
`app`, module `schema` · SCH-2 · after T1102
- **Done when:** F1 works in the tree and on a name in the editor. A generated definition says so.

**T1107 · Files and the find bar work** · `todo` · **UI**
`app`, module `editor` · LIB-4, EDIT-1 · after T1103
- **Done when:** a Vietnamese file survives byte for byte. One that is too large or not UTF-8 is refused with its reason.

**T1108 · Proof of S11** · `todo` · **UI**

**T1109 · Several results and the raw output are shown** · `todo` · **UI**
`app`, module `results` · RUN-3, GRID-9 · after T1104
- **Done when:** "Statement 3 of 5 failed. 4 and 5 did not run." matches the data. A `RAISE NOTICE` is counted and shown.

**T1110 · Starter queries answer the questions of a bad night** · `todo`
`connector-postgres`, module `starters` · LIB-3 · after T1101
- **Done when:** all run as an ordinary role on 15 to 19. With two sessions in a lock conflict, "who blocks whom" names both.

**T1111 · Statements that follow a key are written** · `todo`
`connector-postgres`, module `build` · GRID-6 · after T1101
- **Done when:** composite keys, quoted names and NULL in a key give a correct statement or none, never a wrong one.

## S12 Make it yours

`T1201 → T1202 | T1203 | T1204 | T1205 → T1206 | T1207 → T1208 | T1209 → T1211`, with T1210 when the user is there

**T1201 · Types for settings and versions** · `todo`
`core`, `connector-api` · all of S12 · after S11
- **`core`:** `Settings`, which takes over the zone of T2229, `Keymap`, `TabVersion`, `Diagnostics`, `NotificationKind`; the commands `SetSettings`, `RestoreVersion`, `DelayMeasured`. **`connector-api`:** `ReplicaDelay`.

**T1202 · Each tab keeps fifty versions** · `todo`
`core`, `store` · TAB-3 · after T1201
- **Done when:** after one human and three agent edits the first version returns exactly, and that can be undone.

**T1203 · The delay of a replica is measured** · `todo`
`connector-postgres`, `testkit` with a replica · SRC-5 · after T1201
- **Done when:** with replay paused it grows, with a quiet primary it is zero, without the privilege it is "unknown".

**T1204 · Settings apply at once** · `todo` · **UI**
`app`, module `settings` · APP-4 · after T1201
- **Done when:** theme, density, font size, row limit and memory cap hold at once, in every open tab, and after a restart. A path that cannot be used is refused with the reason, and the old one stays. The zone is the choice of T2230, in a second place.

**T1205 · Two keymaps are listed and searched** · `todo` · **UI**
`app`, module `keys` · APP-3 · after T1201
- **Done when:** the test fails if one of the five protected keys differs between them.

**T1206 · Earlier versions are compared and restored** · `todo` · **UI**
`app`, module `versions` · TAB-3, AGT-8 · after T1202, T1204
- **Done when:** a refused undo leads here, and the comparison shows who changed what.

**T1207 · The delay is shown and told to the agent** · `todo` · **UI**
`app` module `shell`, `mcp` · SRC-5 · after T1203, T1205
- **Done when:** `sources_list` and the status bar show the same value. Above 30 s the results bar repeats it.

**T1208 · Diagnostics contain nothing private** · `todo` · **UI**
`app`, module `settings`, `runtime` · APP-6 · after T1206
- **Done when:** a marker used as host, role, statement and cell is not in the text.

**T1209 · A waiting request notifies the user** · `todo` · **UI**
`app`, module `platform` · APP-8 · after T1207
- **Done when:** on Linux a notification through `App::show_system_notification` arrives only in the background, has no statement in it and no button that approves. Without D-Bus, and on macOS outside a bundle, the count at the dock or taskbar is all, and nothing fails. No shell command is used.

**T1210 · The Mac is checked** · `todo` · **needs the user**
report, then tasks · APP-7, APP-1, SRC-1 · after T910
- **Done when:** the points under [needs the user](#needs-the-user) have measured results, and gaps with VoiceOver are written down.

**T1211 · Proof of S12** · `todo` · **UI**
- **Also:** the work of T910 with the keyboard only, in both keymaps.

## Phases 3 and 4 in outline

Planned in detail when S8 is on `main`.

| Slice | Goal | Features |
| --- | --- | --- |
| S14 | From an error to its row and back. **Phase 3 gate.** | PIV-1, PIV-2, PIV-3, and their button in LOG-6 |
| S15 | Context, following, export. Also LOG-4 and LOG-6 if L2 was left out. | LOG-7, LOG-8, LOG-11 |
| S16 | Incidents as workspaces, with a summary | TAB-5, NOTE-2 |
| S17 | Plan tree and editable grid | PLAN-2, GRID-12 |
| S18 | SSH tunnel and chart | SRC-7, GRID-11 |
| S19 | Installer, notifications on macOS, guide. **Phase 4 gate.** | APP-9, APP-10 |
| G2 | Reach an instance without starting a proxy by hand, and without a password. After S9, or right after G1 if question 12 says so. | GCP-7, GCP-8 |
| B2 | Parameters for BigQuery, and drafts by the agent. When the user asks. | BQ-12, BQ-13 |

- S13 is now [L1](#l1-ask-google-cloud-logging) and [L2](#l2-from-one-entry-to-the-next-filter). Where an older task says "for S13", it means L1.
- **For S15:** following uses the pages of T2205, and its two tabs the budget of T2206. Where the filter stands in the input of `gcloud` (T2204), the command that LOG-11 copies is another one than we run. It has to be tested in a shell of its own.

**Dropped ids:** T311 is part of T318, T408 of T104, T502 of T313.
