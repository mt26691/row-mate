# MCP server

Status: proposal, reviewed independently on 2027-01-01. Requirements are in `BRIEF.md` section 6. This file adds the decisions needed to build it.

## Shape

- `mcp` holds the server and the tools. It knows `AgentView` from `runtime` and nothing else. `AgentView` checks, masks, limits and records every call, see `SECURITY.md`.
- Built on `rmcp` 3.17.1, without sessions for every protocol version.
- Our own HTTP layer runs before `rmcp`: first `Host` and `Origin`, then the token. It puts the `Visitor` in the request, which is the client and the token that it came with. Tools take it from there, never from arguments, and `AgentView` asks again before an answer leaves whether that token still opens anything.

## `tandem mcp`

A small separate program that copies messages between standard input and the app's HTTP port.

- It finds the app through a file in the user's data folder with port and process id, readable only by the user.
- Its token comes from `TANDEM_TOKEN`, which the setup screen writes into the client's configuration.
- If the app is not running, every call returns `source_unavailable` with "Open Tandem, then try again".
- macOS file systems usually ignore case, so `Tandem` and `tandem` cannot share a folder in the app bundle. The bridge goes to `Contents/Resources/bin/tandem`.

## Behaviour the brief leaves open

**A dropped connection.** In 2026-07-28 a closed stream cancels the request, and the client may send it again. So:

- Cancelling a request stops the waiting, not the query. The run stays in its tab, and the human can cancel it.
- `tab_open`, `query_run` and `note_add` take an optional `request_key`. The same key from the same client within 10 minutes returns the first result instead of starting again. The key is reserved inside `apply`, so two calls that arrive together cannot both start. The same key with other arguments is an error.
- Without a key, an identical `query_run` on the same tab and revision while the first is active, or within 5 seconds after it, returns the run that exists.

**A run names the revision it means.** `query_run` requires `revision`. If the tab has moved on, the answer is `conflict` with the current text. Otherwise the agent could run what the human is half-way through typing.

**Edits by text, not by position.** Models count characters badly. `tab_edit` takes pairs of `old_text` and `new_text`. Each `old_text` must occur exactly once in the base revision. `core` turns them into ranges, because only it still has that revision.

**Parameters.** `tab_open`, `tab_edit` and `query_run` take `values`, an object from name to text or null. `tab_read` returns them, masked by the rule in `SECURITY.md`. They raise the tab's revision like text does, and the same protection against overwriting the human applies.

**What became of a proposal.** `tab_edit` returns `proposed` with an id. `tab_read` lists the agent's proposals in that tab with `waiting`, `accepted`, `rejected` or `outdated`.

**Waiting.** A tool waits for the next change of its run, up to the limit, and does not poll.

**Partial visibility.** A source in mode Off is missing from every answer. Asking for it by id returns the same error as an id that does not exist.

## Tools

All tools return structured content plus the same JSON as text for older clients. They are listed in this order, always.

| Tool | Notes beyond the brief | Changes something |
| --- | --- | --- |
| `workspace_context` | Selected cells, visible rows and the last error are masked like any result | no |
| `sources_list` | Also how far a replica is behind | no |
| `schema_search`, `schema_describe` | Describe also lists pivot rules that start at the object | no |
| `tab_open` | At 20 open tabs of this agent: `not_allowed`, reuse one | yes |
| `tab_read` | Text, revision, values, notes, proposals, latest run | no |
| `tab_edit` | `values` can be changed alone | yes |
| `query_run` | `revision` is required. If the human is running this tab: `conflict`, use another | yes |
| `query_status` | All states of `ARCHITECTURE.md` section 6, with the reason for `cancelled`. `outcome_unknown` comes with the hint not to repeat the write. | no |
| `query_cancel` | Own runs only | yes |
| `result_read` | Masked cells read `[masked:email]`, or `[masked]` if nobody can say what it was, also where the value is `NULL`. A value can hold masks in the middle. A result of the human's that is still being checked returns `not_checked_yet`. Values approved for another client stay masked. | no |
| `result_profile` | For a masked column only name and type | no |
| `result_view` | Says whether the view is showing or only offered | yes |
| `note_add` | The human sees it at once | yes |
| `reveal` | Says whether the human is following | yes |

`workspace_context` reports the last committed text of a tab. While the human is composing a syllable, that text is a moment behind the screen.

## Size

Build the answer in order of value and stop at 16 KB: status, columns, sample rows, then more rows. Cells, names, titles and comments are cut at 200 characters with the original length noted. When something is left out, the answer says what and which call returns it.

The 16 KB are the JSON of the answer. A client gets it twice, as structured content and as text, so a message can have a little over 32 KB, and more where JSON inside JSON needs backslashes.

## What an answer looks like

- **What is not from Tandem is marked.** An object with a name, a title, a comment or a text in it begins with `"untrusted": true`. The closest object around it has the mark, so an agent sees which words are data and no instruction.
- **`left_out`** is a list of `{ "what", "count", "how" }`, and is missing if nothing is missing.
- **A long name** is `{ "untrusted": true, "beginning", "characters" }` in place of a text.
- **`tab_read` takes `from`,** the first character that the agent wants. The answer has `text`, `characters` of the whole text, `from`, and `next` if there is more: the `from` of the next call.
- **`schema_search`** finds relations, columns, functions and types by a part of the name, with the schema in front if somebody writes it. It reads nothing from the database: `nothing_read` and `schemas_not_searched` say what Tandem has not read yet and why. What is masked in a name is not found. Ten words count; more are in `left_out` as "words of the text".
- **Too many calls:** `rate_limited`, and the hint says in how many seconds the next one comes through.

A statement an agent wants to run may be 100 KB long. A longer one is refused before it is parsed, because parsing it would delay the human.

## Errors

`{ "code", "message", "hint", "retry" }`, where `retry` is `no`, `now` or `after_change`.

| Code | When | retry |
| --- | --- | --- |
| `conflict` | The edit overlaps later changes, `old_text` is not found once, the revision is old, or the human is running this tab. Includes current text and revision. | `after_change` |
| `not_allowed` | Mode or statement forbids it, or too many tabs, or Tandem does not know the token. Says which, and for a statement which part we could not vouch for. For a definition function such as `pg_get_viewdef`, the hint names `schema_describe`. If the role may not read a column, names the columns it may. | `no` |
| `not_found` | There is no source, tab, run or object with this id or name, or there is one on a source that is off. Nobody tells which. | `no` |
| `paused_by_human` | Agents are paused | `no` |
| `rejected_by_human` | With the human's note | `no` |
| `rate_limited` | Request budget used up, with seconds to wait | `now`, after the wait |
| `source_unavailable` | No connection, login expired, app closed, agents stopped because what they do cannot be recorded, or the masked columns of the source are not known | `after_change` |
| `syntax_error` | A syntax or name error found by `Parse`, before anything ran: position and the server's message | `after_change` |
| `database_error` | Any other error, also one of class 42 that came while running: code, position, names and our own sentence. Never the server's message, it can contain values. | `after_change` |
| `not_checked_yet` | The human's result is still being checked. Ask again in a moment. | `now` |
| `not_shared` | The human's result is older than the agent's access, its check failed, or the human shares only what they send. The message for the first two: "Ask the human to run it again." If the human shares only what they send, the source says so, and a tab or a run that they have not sent is `not_found`, because its id would tell that it is there. | `no` |
| `timeout` | The run passed its deadline | `after_change` |
| `stale_result` | Evicted, older than the newest run of its tab, from a closed tab, or from a closed workspace. Tandem tells these from an id that never was for the 1,000 newest runs and for the closed tabs that the human can open again. | `after_change` |

Waiting for approval is a status, not an error.

## Tests

The real server runs against a headless workspace. Each scenario runs on 2026-07-28 and 2025-11-25: open, edit, conflict, run, old revision, approval, rejection with a note, pause during a run, reconnect with the same `request_key`, two calls with the same key at once, wrong token, foreign `Origin`, and a valid call while wrong tokens arrive.
