# Tandem design

Status: first proposal, waiting for review. All names, rows and log entries in the mockups are sample data.

| File | What it is |
| --- | --- |
| `mockups.html` | Every screen in one file. Open it in a browser. The strip at the very top switches screen, state, density and theme; it is not part of the product. |
| `shots/` | The same screens as images, light and dark, 1440 × 900 at 2x. |
| `tokens.json` | Colours, spacing, type and motion. The app should read its theme from this file. |
| `src/`, `build.mjs`, `shoot.cjs` | Sources. `node design/build.mjs` rebuilds the mockups and stops if a colour pair misses its contrast target. `node design/shoot.cjs` retakes the images (needs Playwright). The ones in the repository are reduced to 256 colours to keep it small. |

## Screens

| Screen | States shown |
| --- | --- |
| Workspace | agent working, agents paused, notes, command palette |
| Agent edits a tab | edit applied, edit held back while you type |
| Approval | waiting for approval, waiting for commit, cannot be rolled back |
| Logs beside SQL | pivot from a log field to SQL, and from a cell back to logs |
| Connect a source | tested connection with no agent role |
| First use | no source, connect an agent |
| States | nine states of the results panel, three of the agent panel and logs |
| Foundations | colours with contrast, marks, look-alike values, Vietnamese, density |

## The idea

Two people ride this window. At any moment you should be able to tell who did what without reading a log, and the data should still be the loudest thing on screen.

**Saturated colour means one of three things: who did it, production, or severity.** Everything else is neutral. Syntax colours are deliberately dull so that they never compete.

| Meaning | Colour | Never by colour alone |
| --- | --- | --- |
| You | blue | round mark, your initial |
| The agent | green | square mark, its initial, its name |
| Production | magenta | 3 px pane edge and the word PRODUCTION |
| Severity | red, amber, grey | `ERR`, `WRN`, `INF` |

Consequences worth knowing:

- Primary buttons are blue everywhere, including on the agent's approval card, because pressing one is your act.
- Success has no colour. A committed run says "committed".
- Diffs do not use red and green. Removed text is struck through, added text has the agent tint.
- The production edge belongs to the pane, not the window. With staging and production side by side, a window edge would be wrong for one of them.

## Agent presence

**Marks.** Round is you, square is the agent. The pair appears on tabs, history rows, activity entries, notes and approvals. In the editor gutter it shrinks to a 5 px dot or square that says who last changed each line.

**Caret.** The agent caret is 2 px wide with a name label. The label sits after the end of the line and never covers text. It disappears 3 seconds after the agent's last edit in that tab.

**Changed text.** The tint holds for 1 second, then fades until second 3. With reduced motion it stays for 3 seconds and disappears without a fade. The gutter square remains.

**Edit applied.** The toolbar says "Claude Code changed 2 lines" with Undo. It stays until your next edit. Undo reverts the whole agent edit in one step.

**Edit held back.** If you typed in the last 1.5 seconds, or an input method is composing, the edit becomes a proposal under the lines it touches. Nothing above your caret moves while you type: if the proposal would open above the caret, scroll position is adjusted so your line stays where it is. Accept and Reject never take focus.

**Following.** Off until you turn it on. Typing turns it off, and the toolbar says so once. When off, an agent tab shows a badge: `running`, `needs approval`, `not committed`, `cancelled`.

**Activity copy.** Plain past tense with the object in bold: "Ran a query on **payments**, 2 rows". Add what the agent received when it differs from what you see: "Received 20 of 34 rows, email masked". The agent's own reason is always in quotation marks, so its words are never mistaken for the app's.

**What the agent may do** is printed beside each source in the sidebar, in the agent colour: Read, Draft, `Write, ask`. Off shows nothing.

## Approval

1. The card takes the place of the editor in the agent's tab, so the exact statement is shown once. "Edit first" brings the editor back and cancels the request.
2. Order of content: what it wants, environment, statement, effect, source and role, statement type, the agent's reason in quotation marks.
3. The button says what happens next: "Run, then ask to commit", "Commit 37 rows", "Run without rollback". Never "OK" or "Approve".
4. The card never takes focus and has no default button. Enter does nothing.
5. Run is `⌃⌘R` and commit is `⌃⌘K`. They differ so that a double press cannot approve and commit in one go. Commit also ignores input for 600 ms after the rows appear.
6. The countdown says what is being held: "other sessions cannot update these 37 rows". At 15 seconds left it is announced to screen readers and the tab badge shows the time.
7. A statement that cannot be rolled back says so first, in a warning block, and the button repeats it.

## Layout

| Part | Size |
| --- | --- |
| Title bar, tab bar, toolbar, results bar, status bar | 40, 34, 36, 32, 24 px |
| Sources sidebar | 256 px, resizable 200 to 400 |
| Agent panel | 300 px, resizable 260 to 480 |
| Rows | 24 compact, 28 regular, 32 roomy |
| Grid header | 36 px, name above type |
| Spacing | 4, 8, 12, 16, 24, 32 px |
| Corners | 4 px controls, 6 px cards and menus |

Minimum window is 1240 × 680. Below 1400 px wide, opening a split hides the agent panel first, then the sidebar. In a split, only the focused pane has the blue tab line.

## Type

System font for the interface, system monospace for code and data. Sizes: 11, 12, 13, 15, 20. Two weights: 400 and 600.

- Ligatures are off in the editor, grid and logs. `>=` and `<>` must look like what was typed.
- Line height is 1.65 in the editor and at least 1.5 in rows, which leaves room for Ễ, Ặ and Ộ at 24 px. The Foundations screen has the test string. The images were rendered with Inter and JetBrains Mono, so SF Pro and SF Mono still need checking on a Mac.
- Numbers are tabular and right-aligned.

## Editor, grid and logs

- A thin bracket beside the line numbers shows which statement `⌘↩` will run. Other statements are not dimmed, so their text keeps its contrast.
- When the text is newer than the result, the results bar says "Result of revision 4. The text has changed since."
- NULL is grey italic, an empty string is a dashed `empty` label, whitespace is shown as dots on a grey patch. The word NULL as data is plain text.
- Masked columns say "masked for agent" in the header. You still see full values.
- Notes put a small corner on the cell in the colour of whoever wrote them.
- The results bar always states the scope: "Filter and sort apply to loaded rows".
- The histogram is titled with the number of loaded entries and "not the full count in Cloud Logging". Its red and amber have their own tokens (`error-mark`, `warning-mark`), because the text versions are too close for people with deuteranopia.
- Actions for a JSON field appear on hover and on keyboard focus. The pivot rule's name is the button text.
- A tab opened by a pivot shows where it came from, with a link back.

## Keyboard

From the brief: `⌘K` palette, `⌘↩` run, `⌘.` cancel, `⌘P` search, `⌘⇧A` send to agent, `⌘⇧.` pause agents.

Added here. The approval keys use `⌃⌘` because `⌘⇧R`, `⌘⇧K` and `⌘⇧N` have other meanings in the DataGrip keymap (from memory, jetbrains.com could not be reached), and habit must never run or commit a write:

| Action | macOS |
| --- | --- |
| Accept a proposal | `⌃⌘Y` |
| Reject a proposal or approval, roll back | `⌃⌘N` |
| Run an approved write | `⌃⌘R` |
| Commit | `⌃⌘K` |
| Explain | `⌘⇧E` |

## States and copy

The results panel is drawn on the States screen. The other panels use these words.

| State | Sources | Editor | Logs | Agent panel |
| --- | --- | --- | --- | --- |
| First use | Sources you add appear here. | Write SQL, or open a table from the sidebar. | Choose a time range and run. | No agent connected. Connect Claude Code and everything it does is listed here. |
| Empty | No tables in this schema. | as first use | No entries in this range. Widen it or change the filter. | Nothing yet. Claude Code is connected. |
| Loading | Reading public… | not used | Running for 2.1 s. gcloud takes a moment to start. | not used |
| Streaming | 120 tables so far | not used | 400 entries so far | Live entry, tinted, with Cancel |
| Partial | Some schemas need privileges you do not have. | not used | First 1,000 entries. Load older. | not used |
| Error | Could not read billing: permission denied. Retry. | Underline at the position, hint inline | Google Cloud login has expired. Run this in your terminal, then retry. | The call failed: conflict. Claude Code was given the current text. |
| Disconnected | Connection lost. Reconnect. | Editing still works. Run is off until you reconnect. | not used | Claude Code last called at 10:34. This app cannot wake it. |
| Waiting for approval | Badge on the source | Replaced by the approval card | not used | Approvals (1) |
| Agents paused | no change | no change | no change | You paused agents. New calls are told so. Nothing runs until you resume. |

Writing rules: buttons name the action. Errors say what happened, then what to do. Sentence case everywhere except environment labels. No exclamation marks, no apologies.

## Accessibility

- `build.mjs` checks 122 pairs: 4.5:1 for text and 3:1 for control outlines and bars, in both themes.
- The focus ring is 2 px blue. Every hover action is also reachable by keyboard.
- Screen readers get the agent's activity as polite announcements, grouped to at most one every 5 seconds. Approval requests are announced at once.
- Not verified yet: VoiceOver with the GPUI grid and editor. This belongs to the Phase 0 spikes.

## What GPUI Kit 1.2.0 supports, from its source

| Design element | Support |
| --- | --- |
| Gutter marks, changed-text tint, error underline | Gutter, text and range decorations exist |
| Large grid, pinned and movable columns | `DataTable` virtualises rows and columns and sets table roles |
| Agent edit as one undo step | `replace_ranges` does this |
| Agent edit during Telex or VNI composition | **Unsafe.** `replace_ranges` ends the composition in progress. Check `is_composing()` first and hold the edit back. |
| Proposal box between lines | The editor reserves empty rows, and the box is drawn on them. Tried in a real window, see `facts/gpui-kit.md`. The box has a fixed number of text rows as its height. Never lay it over text. |
| Undo of an agent edit after you typed more | Not built in. The undo stack is linear. |

## Open questions

Each has a default, used in the mockups.

1. **Agent without its own database role on production.** The brief lets it read as you, read-only, with a warning. Default: follow the brief. I recommend limiting it to Draft until a role exists, because a read-only transaction still allowed `COPY … TO PROGRAM` (as superuser), `pg_notify` and turning off `statement_timeout` when tested on PostgreSQL 16.
2. **Masked column in a condition**, such as `WHERE email = 'a@example.com'`. The brief asks for approval whenever a masked column is in an expression. Recommended: allow equality with a literal, ask for everything else.
3. **Approval in Read mode.** Production defaults to Read, which has no approval step, yet question 2 needs one. Recommended: Read mode can ask for a masked read, and still cannot ask for a write.
4. **How you reach production PostgreSQL today.** An SSH tunnel is planned for Phase 4. If you need one daily, the connection form needs it in Phase 1.

## Found while designing

These affect `ARCHITECTURE.md` and `SECURITY.md` more than the screens.

- Masking by origin column misses views. PostgreSQL 16 reports a view's column as belonging to the view, so `contacts.contact` over `users.email` is not recognised. `UNION`, aggregates and subqueries report no origin. Resolve view definitions, and treat an unknown origin as masked.
- When login fails, `gcloud logging read` prints `[]` to standard output and exits with 1. Read the exit code before showing "No entries".
- `CLOUDSDK_AUTH_ACCESS_TOKEN` in the environment wins over `--account`. Clear it for the child process.
- `app` and `mcp` may not depend on each other or on a connector, so something else has to join them. The layout needs one more crate that only wires things together.
- PostgreSQL 14 is out of support and 19 is released, so tests cover 15 to 19. `pg_query` 18.1 parses PostgreSQL 18 syntax. Newer syntax must count as "not a read".
