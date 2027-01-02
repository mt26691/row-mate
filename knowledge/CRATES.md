# Rules per crate

What is easy to get wrong in each crate. Folders are `crates/core` and so on; packages are called `tandem-core` and so on, because a package named `core` breaks every crate that uses `serde` or `thiserror`. Read your section before you start. The dependency graph is in `ARCHITECTURE.md` section 2.

Outside crates must pass `deny.toml`, which lists the allowed licences. Six unmaintained indirect crates are accepted there, each with its reason (checked on 2027-01-01). A new exception is the main session's decision.

## core, policy, connector-api, testkit

Read: architecture 2, 3, 5, 6, 7 and `SECURITY.md`.

- No UI, I/O, tokio, clock or randomness in `core`. Time and ids arrive in the envelope.
- `Workspace::apply` is the only way to change state. A rejected command changes nothing.
- Who may send what is decided here for every command, not in `mcp`.
- No human keystroke is ever lost to an agent edit. Prove it with property tests over random interleavings.
- `policy` is table-driven and only sees facts. The hostile statements themselves are tested in `connector-postgres`.
- `StatementFacts`, the audit trait, and which columns are masked and why live in `core`, since `policy`, `store` and the connectors need them. What becomes of a value lives in `policy`.
- Tests inside `core` that need `testkit` go to `tests/`, or its types exist twice.
- A test that promises a time measures it with `testkit::Watch`, in any crate. The clock also counts what the machine does for others.
- These types are frozen before other crates are built in parallel. Changing one afterwards is a task of its own.

## connector-postgres

Read: `facts/postgres.md`, `proof/`, architecture 8, `SECURITY.md`, ADRs 3 to 6.

- Report facts about a statement. Whether it may run is decided in `policy`.
- Facts come from the server's statement tree, never from our own name resolution. Anything unexpected in it is `Unknown`. Never guess towards "read".
- Every case in `proof/` gives the same answer as the Python version. A lookup that fails means `Unknown`, and so does a walk that is too deep, too long or panics. The walk never recurses without a limit, because a stack overflow ends the whole app.
- Never decide anything by a name that the statement can choose: no alias, no column name.
- An open transaction belongs to the human. Before a read in it, set a savepoint. Release it afterwards; go back to it only after a cancel or an error.
- Values become `E'…'` with quote and backslash doubled.
- Agent text is sent only through the extended protocol, in a session whose settings were verified. Simple queries carry only our own text.
- Agent reads use agent sessions, a cursor in a read-only transaction that has already run one query, and a deadline that we enforce ourselves.
- A `COMMIT` that returns without an error proves nothing. Ask for the transaction id first.
- Every type displays. If one cannot be mapped, show PostgreSQL's own text and the type name.
- A connection lost during commit means the outcome is unknown, and we say so.
- Test on real servers, versions 15 to 19, in throwaway databases.

## google

Read: `facts/gcp-databases.md`, architecture 9, [ADR 9](adr/0009-instance-by-name.md).

- The only crate that starts `gcloud`, `bq` or a proxy. What it finds reaches the app through the trait `Cloud`.
- Arguments are a list, with account and project always among them. No token, no change of the user's configuration, and nothing that switches on an API: `--quiet`, the variable for it and `/dev/null` as input are in every call of `gcloud`.
- First the exit code, then the output. Exit code 0 with anything else than the JSON we expect is `NotUnderstood` and never an empty list.
- Every call has a time limit, and ends as a whole group: at the limit, when its future is dropped, and when Tandem quits.
- A list never says that an instance is gone. Only `Presence::NotFound` does, after asking for its name, and only with Google's own words about this very instance. Everything else is "could not be checked".
- The account that we name answers, or nobody. What wins over it, or changes what gcloud prints, is overruled for every program in `for_google`, and never by leaving a variable out: the person's configuration can say the same.
- A shared authority without a DNS name proves nothing. It is `SharedWithoutName` and never `Own`. So is an authority of a kind that we do not know.
- The log gets the kind of call, its time and the refusal. Never the arguments or anything that the program wrote.
- A process group is only ended while its leader was not waited for. After that, its number can belong to a program of the person.
- Tests use the fake gcloud of `testkit`. Nothing here speaks to Google's real servers. Without a chosen file a test gives a `PATH` of its own, or it starts the gcloud of this computer, which writes into the person's settings.

## connector-bigquery

Read: `facts/bigquery.md`, architecture 6 and 9, [ADR 8](adr/0008-bigquery-through-bq.md), and the rules of `google` above, which hold here too.

- Programs are started by `google`, with `--bigqueryrc=/dev/null` in every call.
- A statement goes in through the input of the process, never as an argument.
- No job without an id that is on the disk, and no second job for one run.
- A limit of 0 is never passed on, because `bq` drops it in silence.
- What BigQuery does not call a `SELECT` is no read, and bytes that are missing in an answer are "cannot say" and not 0.
- Values come from the answer in the log of `bq`. If they come from elsewhere, each loss is named.
- The log line, statements and rows go to the parser and into no log of ours.

## connector-gcloud

Read: `facts/gcloud.md`, architecture 9.

- Arguments are an array. Never a shell string, on any platform.
- Never change the user's gcloud configuration. Never read, store or print an access token. Remove `CLOUDSDK_AUTH_ACCESS_TOKEN` from the child's environment.
- The exit code decides success: a failed login prints `[]`.
- Cancelling ends the whole process group.
- Numbers describe loaded entries. Never claim a total.
- Tests use the fake gcloud: normal, short pages, duplicate timestamps, a full page with one timestamp, slow, expired login, quota error, broken JSON. Never a live project.

## runtime, store, desktop

Read: architecture 2, 4, 6, 10, 11, 13.

- Nothing here makes the UI thread wait. Channels to it are bounded, and human commands never go through one.
- `AgentView` is the only thing `mcp` receives. It checks, masks, limits and records every call, reads included. Unmasked rows are out of reach by type.
- Every task can be cancelled. A panic in a connector fails that run only.
- Types that hold secrets print as `[secret]`. SQLite, logs and errors never contain one. Results are never written to disk.
- If the audit log cannot be written, agent runs stop.
- `desktop` only wires things together. An `if` about behaviour belongs elsewhere.

## mcp, cli

Read: `MCP.md`, `facts/mcp.md`, `SECURITY.md`.

- Talk to `AgentView` only.
- No tool approves, commits, resumes or changes a mode, whatever a client asks.
- The client is known from its token, never from an argument.
- Check Host and Origin before the token, in our own layer. Listen on 127.0.0.1 only. Wrong tokens never block a valid one.
- Row values, log text, comments and database errors are marked untrusted and never reach a tool description.
- A closed connection ends the waiting, not the run. The same `request_key` returns the first result.
- Answers stay under 16 KB and say what was left out.

## app

Read: `facts/gpui-kit.md`, `../design/DESIGN.md`, architecture 4, 5, 12, and the coding-agent skills inside the pinned `gpui-kit` source.

- Depend on `core` and `runtime`, never on `mcp` or a connector. Show or hide features from `Capabilities`.
- Nothing between a key press and the paint waits on a channel, a lock, the network or the disk.
- Agent activity never moves keyboard focus, the caret or the human's scroll position.
- While an input method is composing, send `SetComposing` and never call `replace_ranges`. Watch `is_composing()` on every notification, because a cancelled composition reports no edit.
- Never trust the edit list of the editor. Compare the texts and send the smallest difference.
- `RunTab` carries the revision that was painted, not the newest one.
- The approval card has no default button, and Enter does nothing on it.
- All use of the kit's editor and table goes through one module.
- The kit's `driver` is for development builds. It could press the approval buttons, so it never ships.
- Colours, sizes and motion come from `design/tokens.json`. Text comes from the one strings module.
