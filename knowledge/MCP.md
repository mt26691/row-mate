# MCP server

Status: proposal for the Phase 0 gate. Requirements are in `BRIEF.md` section 6. This file adds the decisions needed to build it.

## Shape

- `mcp` holds the server and the tools. It knows `runtime::Handle` (send a command, read a snapshot, wait for a change) and `AgentResults`, and nothing else.
- Built on `rmcp` 3.17.1, without sessions for every protocol version.
- The HTTP layer checks the token first and puts the `ClientId` in the request. Tools take the client from there, never from arguments.

## `tandem mcp`

A small separate program that copies messages between standard input and the app's HTTP port.

- It finds the app through a file in the user's data folder with port and process id, readable only by the user.
- Its token comes from `TANDEM_TOKEN`, which the setup screen writes into the client's configuration.
- If the app is not running, every call returns `source_unavailable` with "Open Tandem, then try again".
- macOS file systems usually ignore case, so `Tandem` and `tandem` cannot share a folder in the app bundle. The bridge goes to `Contents/Resources/bin/tandem`.

## Behaviour the brief leaves open

**A dropped connection.** In 2026-07-28 a closed stream cancels the request, and the client may send it again. So:

- Cancelling a request stops the waiting, not the query. The run stays in its tab, and the human can cancel it.
- `tab_open`, `query_run` and `note_add` take an optional `request_key`. The same key from the same client within 10 minutes returns the first result instead of starting again. Without a key, an identical `query_run` on the same tab and revision within 5 seconds returns the run that exists.

**Edits by text, not by position.** Models count characters badly. `tab_edit` takes pairs of `old_text` and `new_text`. Each `old_text` must occur exactly once in the base revision. `core` turns them into ranges, because only it still has that revision.

**Waiting.** A tool waits for the next change of its run in the snapshot, up to the limit, and does not poll.

**Partial visibility.** A source in mode Off is missing from every answer. Asking for it by id returns the same error as an id that does not exist.

## Tools

All tools return structured content plus the same JSON as text for older clients. They are listed in this order, always.

| Tool | Command or read | Changes something |
| --- | --- | --- |
| `workspace_context` | snapshot | no |
| `sources_list` | snapshot | no |
| `schema_search`, `schema_describe` | catalog cache, loading if missing | no |
| `tab_open` | `OpenTab`, then `RunTab` if asked | yes |
| `tab_read` | snapshot | no |
| `tab_edit` | `EditTab` | yes |
| `query_run` | `RunTab` | yes |
| `query_status` | snapshot, waiting | no |
| `query_cancel` | `CancelRun`, own runs only | yes |
| `result_read`, `result_profile` | `AgentResults` | no |
| `result_view` | `SetResultView` | yes |
| `note_add` | `Annotate` | yes |
| `reveal` | `Reveal` | yes |

`workspace_context` reports the last committed text of a tab. While the human is composing a syllable, that text is a moment behind the screen.

## Size

Build the answer in order of value and stop at 16 KB: status, columns, sample rows, then more rows. Cells are cut at 200 characters with the original length noted. When something is left out, the answer says what and which call returns it.

## Errors

`{ "code", "message", "hint", "retry" }`, where `retry` is `no`, `now` or `after_change`.

| Code | When | retry |
| --- | --- | --- |
| `conflict` | The edit overlaps later changes, or `old_text` is not found once. Includes current text and revision. | `after_change` |
| `not_allowed` | Mode or statement class forbids it. Says which mode applies. | `no` |
| `paused_by_human` | Agents are paused | `no` |
| `rejected_by_human` | With the human's note | `no` |
| `rate_limited` | Request budget used up, with seconds to wait | `now`, after the wait |
| `source_unavailable` | No connection, login expired, app closed | `after_change` |
| `syntax_error` | With position and the database's hint | `after_change` |
| `timeout` | The run passed its deadline | `after_change` |
| `stale_result` | Evicted or from a closed tab | `after_change` |

Waiting for approval is a status, not an error.

## Tests

The real server runs against a headless workspace. Each scenario runs on 2026-07-28 and 2025-11-25: open, edit, conflict, run, approval, rejection with a note, pause during a run, reconnect with the same `request_key`, wrong token, foreign `Origin`.
