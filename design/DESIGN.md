# Tandem design

The visual direction was approved by the user on 2027-01-01. Extend it, do not restyle it. All names, rows and log entries are invented.

| File | What it is |
| --- | --- |
| `mockups.html` | Every screen in one file. Open it in a browser. The strip at the very top switches screen, state, density and theme; it is not part of the product. |
| `shots/` | The first state of every screen in light, the preview and the question of `bigquery`, logs beside SQL of `first-logs`, and `solo`, `agent-edit`, `approval`, `logs` and `first-logs` in dark as well. `workspace` is not there in dark, because those show all of it. `shoot.cjs` makes every other state and theme. |
| `tokens.json` | Colours, spacing, type and motion. The app reads its theme from this file. |
| `src/` | Sources. `lib.mjs` has the shared parts, `app.css` the shared look. `screens`, `data`, `agents` and `logs` hold the screens of the approved core, Phase 1, Phase 2 and Phases 3 and 4. `first-logs` holds logs as they are built now. `tabs` holds tabs, split and schema tree, also Phase 1. `cloud` holds the databases of a Google Cloud project, `bigquery` what its name says; both use `cloud.css`. |

```bash
node design/build.mjs                                   # rebuilds mockups.html, stops if a contrast or a screen list is wrong
node design/shoot.cjs /tmp/shots 2 run-states,solo dark # any screen, every state, any theme, needs Playwright
node design/shoot.cjs && python3 design/shrink.py       # retakes design/shots, which stays under 13,000,000 bytes
```

Direct address of a state: `mockups.html?theme=dark#solo/2`. States count from 0.

## Find a screen

Look up the feature id from `knowledge/FEATURES.md`. In the mockups, choose the screen by the name in `code`, then the state. `states`, `foundations`, everything ending in `-states` (also `tab-states`, `schema-states`, `google-states`, `bigquery-states` and `first-agent-states`), and `grid-tools`, `agent-setup`, `approval-cards`, `write-endings`, `working-together`, `activity-notes`, `connect-extras` are sheets: many small states side by side, each with its feature id, at real size. The phase belongs to the feature, so one screen can hold states of a later phase.

| Feature | Phase | Screens and states |
| --- | --- | --- |
| SRC-1 Add and test a PostgreSQL source | 1 | `source-form` Tested · Found on this Mac · Test failed · Just added · Keychain refused<br>`first-use` No source<br>`source-states` Unknown host · Closed port · Untrusted certificate · Unknown database · No free slot · Saved with fields missing · URL pasted with a password |
| SRC-2 Change, copy and remove a source | 1 | `source-states` Menu of a source · Question before removing · Removing, nothing is open there · Removing, while the keychain is asked · The keychain keeps the password · The keychain cannot be looked into · The disk is full · Removed, its password stayed · Tab whose source is gone · Changed while tabs are connected · A copy<br>Left without saving: `source-form` Closing, not saved · Quitting, not saved; `source-states` Closing, changes to a source · Quitting, changes to a source · Quitting, several forms<br>Its password while it is changed: `source-form` Changing a source · Changed to another host; `source-states` Nothing is changed · Held only until you quit · Forget the password, pressed · Another host or port · Another role · Tested without typing one · Saved without typing one · Saved, but not on the disk · Saved, its old password stayed<br>Password: `solo` Password needed; `source-states` Asked, when you press Run · Asked, when you open its schema · Refused · The keychain does not give it · Typed, but the keychain did not take it · You did not connect · A second tab needs the same password<br>Not readable: `source-states` In the sidebar · What one can do · Removing one of them · A tab on one of them<br>Words and rules: [Sources that need something](#sources-that-need-something) |
| SRC-3 Keep sessions usable | 1 | `source-form` Tested<br>`source-states` New session, settings lost · Lost during a transaction · Session limit reached |
| SRC-4 Mark environments | 1 | `source-form` Tested<br>`source-states` Write refused by “Read-only for me” · Label chosen from the name |
| SRC-5 Show how far a replica is behind | 1 | `solo` Ready · Replica behind<br>`source-states` Delay of a replica in the status bar |
| SRC-6 Give the agent its own role | 2 | `source-form` With agents and logs<br>`write-endings` Privilege missing · Masked read, privilege taken away<br>`agent-setup` Script for Read · Script for Write with approval · Test passed · Test finds masked columns it can read |
| SRC-7 SSH tunnel | 4 | `connect-extras` Entered by hand · Alias from the SSH config · First time, unknown host key · Host key has changed · SSH failed · SSH works, PostgreSQL failed |
| SRC-8 Sources in groups | 1 | `solo` Sources in groups<br>`schema-states` All folded · One open, down to a table · A folded group needs something · A source of it is being removed · Filter · Sources this version cannot use · From the menu of a source, ⌘G · Dragged onto a group · Dragged out, all others have a group · Menu of a group · Renamed to one that exists · Moved · Not changed · Ungrouped · Put together<br>`source-form` Tested<br>`source-states` Choosing a group in the form · Typing a new name · In the form, chosen · The list of sources above a tab<br>Words, keys: [Sources in groups](#sources-in-groups) |
| SCH-1 Browse the schema | 1 | `solo` Ready · Every kind of row · Every kind of row, 200 px<br>`schema-states` all, with Read again after an error · Read again, and it is in another schema · Read again, and there is no such schema · Read again, the server gave no place<br>Words, keys: [Schema tree](#schema-tree) |
| SCH-2 Object details and definition | 1 | `object` Details · Definition<br>`schema-states` Short card, F1 on a name |
| SCH-3 Open a table's rows | 1 | `schema-states` Menu of a table<br>`object` Details<br>`export` Choose |
| EDIT-1 Write SQL | 1 | `solo` Ready<br>`editor-states` Find and replace · Text that cannot be formatted |
| EDIT-2 Completion | 1 | `agent-edit` You are typing<br>`editor-states` Completion while the schema loads · Join condition from a foreign key |
| EDIT-3 Show which statement runs | 1 | `solo` Ready<br>`own-transaction` Open · Dangerous statement<br>`states` First use |
| EDIT-4 Parameters | 1 | `solo` Ready<br>`editor-states` Value missing · Wrong type · NULL is not empty text · The last values |
| EDIT-5 Errors where they happened | 1 | `run-all` One failed<br>`own-transaction` Aborted after an error<br>`states` Error<br>`editor-states` Stopped by the replica · Missing privilege · Time limit of the server |
| EDIT-6 Vietnamese everywhere | 1 | `foundations`<br>`history` Search |
| TAB-1 Manage tabs | 1 | `tabs` What other tabs are doing · Twelve tabs · Sixty tabs, one wanted · No tab is open<br>`tab-states` all<br>`own-transaction` Quitting<br>`activity-notes` Its tab is closed<br>Words, keys: [Tabs](#tabs) |
| TAB-2 Never lose typed text | 1 | `tabs` After a restart<br>`tab-states` After a restart · Reopened · After a restart, and nothing had run · Several, and saving was tried again · The disk takes its time<br>`solo` After a crash · Not being saved · Quitting, text not on the disk · Damaged file |
| TAB-3 Earlier versions of a tab | 2 | `versions` Comparison · Restored<br>`working-together` Undo refused |
| TAB-4 Keep agent tabs manageable | 2 | `working-together` Close finished agent tabs · Refused, seen in Activity |
| TAB-5 One workspace per incident | 3 | `incident` Workspace menu · Question when switching<br>`pivot-states` New workspace · Delete a workspace · The agent asks for a closed workspace |
| RUN-1 Run and cancel | 1 | `solo` Ready<br>`states` Loading · Streaming · Disconnected<br>`run-states` Before, during and after a run · Queued · Checking · Cancelling · Cancel gets no answer, transaction open · Cancelled · Connection lost during a read |
| RUN-2 Row limit and "Load more" | 1 | `export` Choose<br>`states` Partial<br>`run-states` More rows, still connected · After 60 seconds · Stopped at the memory cap<br>With S6: `run-states` Choosing a number · Typing a number that is too large · After choosing 10,000 |
| RUN-3 Run several statements | 1 | `run-all` Three results · One failed · One failed, manual commit<br>`run-states` Statement 2 of 5 running |
| RUN-4 Your own writes | 1 | `own-transaction` Open · Open for long · Aborted after an error · Quitting<br>`run-states` Commit mode of a tab · Committing · Committed · Rolled back · Commit refused · A write with automatic commit |
| RUN-5 Warn before a dangerous statement | 1 | `own-transaction` Dangerous statement<br>`run-changed` Text changed · Value changed<br>`run-states` No WHERE, hidden in a CTE · Emptying a table · Dropping a table · Cannot be rolled back |
| RUN-6 Runs lost in a crash | 1 | `solo` After a crash<br>`run-states` Lost read · Lost write with automatic commit<br>`write-endings` Lost when Tandem quit |
| RUN-7 Commit with unknown outcome | 1 | `history` All runs<br>`run-states` Outcome unknown, asking · The server says committed · The server says rolled back · The server cannot say · The server cannot say, keys not known<br>`write-endings` Commit with unknown outcome |
| GRID-1 Show rows truthfully | 1 | `solo` Ready<br>`foundations`<br>`states` Empty |
| GRID-2 Sort, filter and find | 1 | `grid-tools` Filter on a partial result · No loaded row matches · Applied in the query · Find in the grid |
| GRID-3 Arrange and find columns | 1 | `grid-tools` Column list · Menu of a column |
| GRID-4 Select, copy, add up | 1 | `solo` Ready<br>`grid-tools` Copy as · Copying many cells |
| GRID-5 Look at one value or one row | 1 | `solo` Value viewer<br>`grid-tools` Single row · Binary or very long |
| GRID-6 Follow foreign keys | 1 | `grid-tools` Where a row leads · Opened from another row |
| GRID-7 Keep, pin and reload results | 1 | `run-states` Pinned results fill the memory · Result no longer in memory · No longer in memory, and it was a write<br>`grid-tools` Pinned result beside a newer one |
| GRID-8 Export | 1 | `export` Choose · Writing · Failed<br>`grid-tools` Done · Cancelled · Connection lost |
| GRID-9 Raw | 1 | `grid-tools` Raw, with messages from the server |
| GRID-10 Column summary | 2 | `working-together` Column summary · Summary of a masked column |
| GRID-11 Chart | 4 | `chart` Bars · Line of a partial result<br>`connect-extras` Nothing to draw · Four series, the most there can be |
| GRID-12 Edit rows in the grid | 4 | `row-edit` Pending edits · Review the SQL · Row changed meanwhile<br>`connect-extras` Rows that cannot be edited · Empty text and NULL · Review on production |
| PLAN-1 Explain as text | 1 | `grid-tools` Plan as text · Real times run the statement · Plan with real times |
| PLAN-2 Plan view | 4 | `plan-tree` With real times · Estimates only |
| LIB-1 History | 1 | `history` All runs · Search · Delete<br>`workspace` Agent working |
| LIB-2 Saved queries | 1 | `solo` Ready<br>`editor-states` Saved query with unsaved changes · Its source is gone · Renaming, deleting and undoing |
| LIB-3 Starter queries | 1 | `editor-states` Starter queries · Who blocks whom · Extension missing |
| LIB-4 Open and save .sql files | 1 | `editor-states` File refused, not UTF-8 · File refused, too large |
| AGT-1 Connect an agent | 2 | **S3:** `first-agent` Connect an agent<br>`first-agent-states` Another client, by address · Another client, by program · Copied, waiting · Connected, with nothing to see yet · A call came, with another token · A second one of the same kind · Statements stay in the server’s log<br>**From S5:** `first-use` Connect an agent<br>**Both:** `agent-setup` First call arrived · No call after 2 minutes · Token no longer shown |
| AGT-2 Manage connected agents | 2 | **S3:** `first-agent` Agents and their last calls<br>`first-agent-states` Wrong tokens · Revoking · A new token<br>**Later:** `agents` List · Revoke · New token<br>`write-endings` Agent revoked<br>`agent-setup` Token no longer shown · Two agents with the same initial |
| AGT-3 MCP server state | 2 | `first-agent-states` The title bar, in every state<br>`agents` List · Wrong tokens · Port taken<br>`agent-setup` Server switched off · Port changed |
| AGT-4 Agent modes | 2 | **S3, Off and Draft:** `first-agent-states` Menu of a source, off · Menu of a source on production · Question on production · Off again<br>**Later:** `source-form` With agents and logs<br>`write-endings` Mode lowered<br>`agent-setup` Mode menu · Mode menu on production · Switch for writes on production<br>`working-together` Refused by mode |
| AGT-5 Pause agents | 2 | **S3:** `first-agent` Agents paused<br>**Later:** `workspace` Agents paused<br>`requests` Agents paused<br>`states` Agents paused<br>`write-endings` Paused while it ran |
| AGT-6 Follow and reveal | 2 | `agent-edit` Edit applied · You are typing<br>`workspace` Agent working |
| AGT-7 See who did what | 2 | `workspace` Agent working<br>`agent-edit` Edit applied<br>`foundations`<br>`agent-setup` Two agents with the same initial |
| AGT-8 Agent edits and proposals | 2 | `agent-edit` Edit applied · You are typing<br>`working-together` Two suggestions in one tab · Suggestion that no longer fits · Undo refused |
| AGT-9 Agent runs | 2 | `workspace` Agent working<br>`allow-function` Refused<br>`masked-read` Refused<br>`working-together` Queued · Refused by mode · Stopped at the time limit · Refused, seen in Activity |
| AGT-10 The agent arranges a result | 2 | `working-together` The agent offers a view · The agent’s view is showing · Refused, seen in Activity |
| AGT-11 Send to agent | 2 | `workspace` Agent working<br>`working-together` Handed over · Not handed over |
| AGT-12 What the agent can read | 2 | **S3:** `first-agent` Beside your work · What agents get<br>`first-agent-states` What masking does not cover · Only the schema is left · the group “What agents get from a result of yours”<br>**Later:** `masked-read` Refused<br>`source-form` With agents and logs<br>`agent-setup` What masking does not cover |
| AGT-13 Activity | 2 | `workspace` Agent working<br>`states` Agent panel, no client yet · Agent panel, client went quiet<br>`activity-notes` Failed and refused calls · Since you last looked · Filter open · Its tab is closed |
| APR-1 Approve, edit or reject a write | 2 | `approval` Waiting for approval<br>`states` Waiting for approval<br>`approval-cards` With parameter values · Copies a masked column · No estimate · Other tables change too<br>`write-endings` Edited: a line, not a card |
| APR-2 Several requests and expiry | 2 | `requests` One transaction open · Agents paused<br>`write-endings` Expired · Mode lowered · Agent revoked · Edited: a line, not a card · Tab closed: only in the panel |
| APR-3 Commit or roll back | 2 | `approval` Waiting for commit<br>`approval-cards` Far more rows than expected · No before and after · Fifteen seconds left · Committing · Nothing matched |
| APR-4 Statements that cannot be rolled back | 2 | `approval` Cannot be rolled back<br>`write-endings` Cancelled, no rollback |
| APR-5 Approve a masked read | 2 | `masked-read` Waiting for approval · Values sent · Refused<br>`write-endings` Masked read, privilege taken away<br>`working-together` Refused, seen in Activity |
| APR-6 How an approved write ends | 2 | `write-endings` Committed · Rolled back by you · Rolled back by the timer · Connection lost before commit · Commit with unknown outcome · Lost when Tandem quit · Failed · Lock not free · Privilege missing · Paused while it ran · Rejected |
| SAFE-1 Masking rules | 2 | **S3:** `first-agent` Masked columns<br>`first-agent-states` A new table · The columns were not read yet · Unmasking a copy · Unmasking a column that has copies<br>**From S5:** `masking` Rules · Unmask a false hit · Add a column<br>`approval-cards` Copies a masked column<br>`working-together` Summary of a masked column |
| SAFE-2 Untrusted content | 2 | `first-agent-states` Its last calls: every reason<br>`approval-cards` Other tables change too |
| SAFE-3 Audit log and daily review | 2 | **S3:** `first-agent` Cannot be recorded · Agents and their last calls<br>**S10:** `audit-log` A day · Export · Cannot be recorded<br>`activity-notes` Delete old audit entries |
| SAFE-4 Allow a function for agents | 2 | `allow-function` Refused · The question · The question, it writes · In the source settings |
| NOTE-1 Notes | 2 | `workspace` Notes<br>`activity-notes` Only for this run · Its row is not here · Edit your own note · Deleted, with the way back |
| NOTE-2 Incident summary | 3 | `incident` Summary · Summary with values |
| LOG-1 Add a source of Google Cloud logs | 1, L1 | `first-logs-source` all<br>`first-logs-states` the group “The source, the zone and the status bar”<br>**Later, with agents:** `log-source`; `first-use` No source, with logs and agents<br>Words, keys: [Google Cloud logs](#google-cloud-logs) |
| LOG-2 Write and run a filter | 1, L1 | `first-logs` Entries · A new tab<br>`first-logs-states` Severity menu · A bracket or quote is never closed · Longer than Google takes · Google refuses the filter · From Run to the entries · Nothing found · Nothing found, with a severity · Empty answer, but failed · The word for every severity<br>**The goal:** `logs` |
| LOG-3 Time range | 1, L1 | `first-logs` Choosing a range<br>`first-logs-states` At 03:05, somebody types 23:50 · The end is before the start · What a typed time can mean · The filter sets the range itself · The day changes |
| LOG-4 Histogram | 1, L2 | `logs`<br>`log-tab` Partly loaded<br>`log-states` Range set by dragging |
| LOG-5 Entries, details and older entries | 1, L1 | `first-logs` Entries · A field as a column · Five columns at 1240 · Beside SQL<br>`first-logs-states` the group “Entries” · The bar when nothing runs · Older entries failed |
| LOG-6 Filter from a field or a trace | 1, L2 | `log-tab` Trace<br>`logs`<br>`log-states` Added from a field, not run yet |
| LOG-7 Entries around this one | 3 | `log-tab` Around one entry |
| LOG-8 Follow new entries | 3 | `log-tab` Following while scrolled<br>`log-states` Stopped after 30 minutes · Two tabs follow already · Following, no requests left |
| LOG-9 Request budget | 1, L1 | `first-logs-states` the group “Requests to Google”<br>**Later, with agents and following:** `log-tab` Following while scrolled; `log-states` Following, no requests left · No requests left for the agent |
| LOG-10 Login and gcloud problems | 1, L1 | `first-logs-source` gcloud not found<br>`states` Logs, login expired<br>`first-logs-states` Nothing for 60 s · Nothing for 60 s, with entries there · Nothing for 10 minutes · Nothing for 10 minutes, with entries there · Login expired · No permission · Unknown project · API is off · No network |
| LOG-11 Take logs elsewhere | 3 | `log-states` Copy or export · The command that is copied · Export |
| GCP-1 Choose a Google account and project | 1, G1 | `google-cloud` Choose a project<br>`google-states` In the form for a new source · The first source of all · In the palette · While the list loads, an id works · The list is refused · No project in the list · Another account · Nothing matches<br>Words, keys: [From Google Cloud](#from-google-cloud) |
| GCP-2 See which databases a project has | 1, G1 | `google-cloud` Databases to tick<br>`google-states` One kind refused, the other works · Both are being read · A region without an answer · Nothing found |
| GCP-3 Make sources from them | 1, G1 | `google-cloud` Databases to tick · Ticked, before signing in · Some added, some not<br>`google-states` Already one of your sources · Every row refuses the password · One row refuses it, and gets its own · Nothing to open · The environment, and why · Added without looking · Three sources added |
| GCP-4 How an instance is reached | 1, G1 | `google-cloud` Databases to tick<br>`google-states` Trying the addresses · No address at all · How an instance is reached · Cloud SQL’s certificate · AlloyDB’s certificate, asked once for all |
| GCP-5 Look again | 1, G1 | `google-again` What has changed · Could not be checked<br>`google-states` The menu of the group · Gone, after Apply · Gone, in a folded group · A source cannot be reached · Nothing has changed · The network goes away · Changes, and a new cluster ticked |
| GCP-6 When Google says no | 1, G1 | `google-states` the group “When Google says no” · One kind refused, the other works · AlloyDB is switched off |
| BQ-1 Add a BigQuery source | 1, B1 | `bigquery-form` Tested<br>`bigquery-states` Queries work, the list does not · The list works, queries do not · Among the databases of a project<br>Words, keys: [BigQuery](#bigquery) |
| BQ-2 Browse datasets and tables | 1, B1 | `bigquery` Rows, and what they cost<br>`bigquery-states` Daily tables are one row · A table with nested columns · Views and tables outside · A dataset without permission |
| BQ-3 Look at a table for free | 1, B1 | `bigquery` Preview of a table<br>`bigquery-states` A view has no stored rows · Several days |
| BQ-4 See what a statement will read | 1, B1 | `bigquery` Rows, and what they cost<br>`bigquery-states` The number beside Run |
| BQ-5 Stop an expensive run | 1, B1 | `bigquery` Question before an expensive run · Rows, and what they cost<br>`bigquery-form` Tested<br>`bigquery-states` Above the second limit · BigQuery cannot say how much · A model is billed on its own · The tables grew since the check · No limit at all |
| BQ-6 Run and cancel in BigQuery | 1, B1 | `bigquery-states` Not a SELECT · Other things that do not run · From Run to the rows · Cancelled · The network is lost |
| BQ-7 More rows, also after a restart | 1, B1 | `bigquery` After a restart<br>`bigquery-states` The rows are no longer there · Tandem closed before it was sent · Quitting, said once<br>Load more: as `states` Partial |
| BQ-8 Show BigQuery’s values truthfully | 1, B1 | `bigquery` A nested value<br>`bigquery-states` bq has changed: to the second · bq has changed: one of two fields is lost |
| BQ-9 Write GoogleSQL | 1, B1 | `bigquery` Rows, and what they cost<br>`bigquery-states` Other things that do not run |
| BQ-10 When BigQuery says no | 1, B1 | `bigquery-states` the group “When BigQuery says no” · A dataset without permission |
| BQ-11 Keep agents out of BigQuery | 1, B1 | `bigquery-states` The mode stays Off |
| PIV-1 Pivot rules | 3 | `pivot-rules` New rule tried · Cannot be saved · Broken rule |
| PIV-2 From a log entry to rows | 3 | `logs`<br>`pivot-states` Value has the wrong type · No rows, and the replica is late · You edited the tab of this rule |
| PIV-3 From a cell to logs | 3 | `logs`<br>`pivot-states` Cell without a rule · Time cell · Logs around a time · Time without a zone · Awkward value, no entries |
| APP-1 Window, panels and split | 1 | `solo` Ready<br>`split` all<br>`workspace` Agent working<br>`logs` |
| APP-2 Palette and search | 1 | `solo` Search<br>`workspace` Command palette |
| APP-3 Shortcuts and keymaps | 1 | `settings` Shortcuts |
| APP-4 Settings, appearance, time zone | 1 | `settings` General · Results and files<br>`foundations`<br>**Time zone, L1:** `first-logs` Zone of all times<br>`first-logs-states` The computer does not say its zone |
| APP-5 Trouble with our own storage | 1 | `solo` Not being saved · Quitting, text not on the disk · Damaged file<br>`split` Not being saved · Not being saved, 1240 wide |
| APP-6 Diagnostics | 1 | `settings` Diagnostics |
| APP-7 Accessibility | 1 | `foundations`<br>Also [Accessibility](#accessibility) |
| APP-8 Notifications | 2 | `activity-notes` Notifications, only while Tandem is in the background · Which ones, and the Dock icon |
| APP-9 Install and update | 4 | `connect-extras` Ready · Ready, but a transaction is open · Package not accepted · Failed while installing · In Settings |
| APP-10 User guide | 4 | No screen, it is a document |

## The idea

Two people ride this window. At any moment you can tell who did what without reading a log, and the data is still the loudest thing on screen.

**Saturated colour means one of three things: who did it, production, or severity.** Everything else is neutral, also syntax and charts.

| Meaning | Colour | Never by colour alone |
| --- | --- | --- |
| You | blue | round mark, your initial |
| An agent | green | square mark, its initial, its name |
| Production | magenta | 3 px pane edge and the word PRODUCTION |
| Severity | red, amber, grey | `ERR`, `WRN`, `INF`, or a sentence |

- Primary buttons are blue everywhere, also on the agent's approval card, because pressing one is your act.
- Success has no colour. A committed run says "committed".
- Diffs do not use red and green. Removed text is struck through, added text has the tint of its author.
- The production edge belongs to the pane, not the window. Staging and production can stand side by side.
- Amber is a warning about safety or completeness. Why something has to wait is a grey note.
- Chart series are four greys, `series-1` to `series-4`. Names and a dashed second line tell them apart.

## Rules on every screen

**Toolbar of an SQL tab.** Always the same, in this order: source with its environment, Run, Run all, Cancel, Explain, then at the right the commit mode and Send to agent. What someone just did to the tab takes the place of Send to agent: "Claude Code changed 2 lines", Undo. In a narrow pane first the key hints go, then Run all, then the word "commit". Source, Run and commit mode always stay.

- Cancel is off while nothing runs. Run stays on when the connection is lost, and connects again.
- A BigQuery tab has source, Run, the number of bytes and Cancel. What it cannot do is not there, also not greyed.
- A log tab has source, range, Severity, Run and Cancel. In a narrow pane first the key hints go, then Severity, which stays in the palette, then PRODUCTION becomes PROD. Source, range, Run and Cancel always stay. A range that is still too long loses its end, and its tooltip has all of it.
- The commit mode is a button that says "Manual commit" or "Automatic commit". It is per tab.

**Results.** Tabs are Results, Plan, Raw. Chart joins after Results in Phase 4. Raw shows a number when the server sent messages.

**Status bar.** It is never empty, `run-states` has its words for every moment. Left: connection, version, replica delay, rows, time, revision. While the form of a source is in front: Not saved yet, Nothing is changed yet, or Saved until the next change. "No tab open" stands there only if nothing is open. Right: the log requests left while a tab with logs is in front, for its project, such as “Log requests left: 31 of 40”. What agents have left is added only once an agent may read logs. Then always the time zone, “Times in UTC+7”. These words are a button with a menu. They look like words until the mouse or the focus is on them.

**Lines across a tab.** One thing to know, with its buttons at the right. Neutral for facts, amber for a risk, red for a failure. They cover nothing.

**Questions.**

- They cover the tab, or the window only when the window closes.
- The action comes first, the safe answer last. Esc always gives the safe answer. If something can be lost, focus starts there too, so Enter never does the dangerous thing.
- No blue button if the action destroys, shows values to agents, or weakens a protection. Where nothing can be lost, such as an export or a new workspace, the action is blue and has the focus.
- Behind a question its own tab says nothing of what the card says, because the card would cut through it. Other tabs that wait say so.
- The approval card is not a question: it takes no focus at all.

**Forms.**

- A field has the ground `raised` and an edge in `line-strong`, in both themes and also in a card. What stands in an empty field is `text-3`, so that nobody takes it for a value.
- A field with an error keeps its red edge while it has the focus, and the blue ring lies around it. After a failed test the focus is always there.
- After Save and Test the form scrolls until the first message at a field is whole. Without one, until everything below the buttons is. At 1240 × 680 the outcome is below the edge otherwise.
- The menu of a field is as wide as its column and does not hang out of the form.

**Tooltips.** A row has one only if it says more than the row: a name that is cut, what a mark means, what a number counts. It never lies over the message that belongs to its own row.

**Words.**

| Say | Not |
| --- | --- |
| What happens next: "Delete all 8.4M rows", "Commit 37 rows" | OK, Yes, Confirm, Approve |
| "Cancel" only to stop a run. Leave a question with what stays true: "Do not run", "Keep the source", "Stay here" | Cancel on a dialog |
| "Connect again", "Connect and run again" | Reconnect |
| "Try again" | Retry |
| "Go to the tab", "Open the source settings" | Show, View, Manage |
| "500 rows, more available" | 500+ |
| "It is not known whether this was committed" | Probably committed, Commit failed |
| "agents" for settings and rules, the name for what one did | The AI |

An error says what happened, then what to do. Sentence case except environment labels. No exclamation marks, no apologies.

**Phase 1 window.** The same window without who-marks, workspace menu, Follow, Pause and agent panel. The title is "Tandem". In the mockups `shell({ solo: 1 })`. With the first agent (S3) its state and Pause join at the right of the title bar, `shell({ solo: 1, agent })`. See [The first agent](#the-first-agent-s3).

## Agent presence

**Marks.** Round is you, square is an agent. They appear on tabs, history, activity, notes and approvals. In the editor gutter the mark shrinks to a 5 px dot or square that says who last changed each line. Two agents with the same initial both get a second letter, Cl and Co, in every place at once.

**Caret.** The agent caret is 2 px wide with a name label after the end of the line, never over text. It disappears 3 seconds after the agent's last edit in that tab.

**Changed text.** The tint holds for 1 second, then fades until second 3. With reduced motion it stays for 3 seconds and disappears without a fade. The gutter square remains.

**Edit applied.** "Claude Code changed 2 lines" with Undo stays in the toolbar until your next edit. Undo reverts the whole agent edit in one step. If you changed the same lines since, it says "This edit cannot be undone alone" and leads to the earlier versions.

**Edit held back.** If you typed in the last 1.5 seconds, or an input method is composing, the edit becomes a suggestion under the lines it touches. Nothing above your caret moves while you type. Accept and Reject never take focus. With several suggestions the keys act on the outlined one, then on the next. One that no longer fits is greyed and says "Outdated."

**Following.** Off until you turn it on. Typing turns it off, and the toolbar says so once. When off, an agent tab shows a word: `running`, `needs approval`, `not committed`, `cancelled`, `refused`.

**Activity.** Plain past tense with the object in bold: "Ran a query on **payments**, 2 rows". It adds what the agent received when that differs from what you see: "Received 20 of 34 rows, email masked". The agent's own reason is always in quotation marks, so its words are never mistaken for the app's.

**What agents may do** stands beside each source in the sidebar, in the agent colour: Read, Draft, `Write, ask`. Off shows nothing. The mode belongs to the source and is the same for every agent.

## Approval

1. The card takes the place of the editor in the agent's tab, so the exact statement is shown once. "Edit first" brings the editor back and cancels the request.
2. Order: what it wants, environment, warning if any, statement, values, effect, source and role, the agent's reason in quotation marks.
3. The card never takes focus and has no default button. Enter does nothing.
4. Run is `⌃⌘R` and commit is `⌃⌘K`. They differ so that a double press cannot approve and commit in one go. Commit also ignores input for 600 ms after the rows appear.
5. The countdown says what is being held: "other sessions cannot update these 37 rows". At 15 seconds left it is announced to screen readers and the tab shows the time.
6. A statement that cannot be rolled back says so first, and the button repeats it.
7. If far more rows changed than expected, or none, Roll back is the blue button.
8. Every ending keeps the card until you dismiss it. It loses the green border, says what happened and has a line "Claude Code was told: …". After an edit the editor is back, so that ending is a line in the toolbar. After closing the tab it is only in the panel.

## Decisions

| Case | Decision |
| --- | --- |
| You close a tab with a waiting request | The request is cancelled, not rejected. The agent is told "cancelled". |
| The server connection is lost | Run stays available and connects again. Nothing that may have reached the server is sent twice. |
| The agent's role may not read a masked column | No card. The agent is told which columns it may use, and Activity has a line. "Its role may no longer read this" appears only if the privilege was taken away after the request. |
| A commit with unknown outcome | "Open a SELECT for the 37 rows" only if their keys are known: UPDATE or DELETE on one table with a primary key, at most 50 rows, keys read before. Otherwise the button opens the table: "Open payments". |
| The agent changed what you are about to run | Tandem asks. Running it after the question counts as accepting the change. |
| The port of the MCP server changes | Agents set up with the address get "Copy new address". Tokens stay valid, because only their hash is kept and no new command can be shown. |
| You pause agents while an approved write runs | The run is cancelled: "You paused agents", nothing changed. A write that waits for commit stays, and its countdown goes on. |
| A write copies a masked column | The card says so: "Copies customers.email into notes.body. notes.body will be masked too." |
| Tandem is still checking what a result of yours contains | The agent gets no values of it until the check ends. Your rows never wait. The results bar says “Agents: checking”, nothing else. If the check fails, nothing is shared. |
| You allow a function for agents | For the exact signature, on one source, for every agent there. It ends when the definition changes. Nothing runs by itself. On a source with masked columns agents receive `[masked]` instead of its result. |
| A transaction of yours stays open | Its line is neutral at first and amber after 5 minutes. After an error it is red and only Roll back works. |
| Lost write with automatic commit | No number of rows, because no answer came. |
| Real times for a plan | It runs the statement, so a write is asked about first: "Run this UPDATE to measure it?" |
| Rows edited in the grid | All changes go as one transaction. UPDATE compares the old values, DELETE the whole row. |
| Databases of a Google Cloud project | One tab that grows, not steps. With steps, a row that failed would have to be left behind or block the next step, and the way back would be a walk through pages. Here the row keeps its reason and its own way out, beside the rows that worked. |
| What a BigQuery statement costs | The look changes only where Run would do something else: quiet as long as it runs, bold when it asks, amber when it refuses. A number that always shouts is not read after a week. |
| The question before an expensive run | The button is not blue and the focus is on “Do not run”, because money is lost like rows are. |
| Log histogram | Folds to one line for a trace and for entries around one entry. |
| "Load older" | "Asks for up to 1,000 more". It never promises a number. |
| Incident summary | Row values and log lines are off until ticked. |

## Copy

Exact words are in the mockups. This list is for finding and reusing them. Numbers and names are examples. `/` separates buttons, `·` separates variants, bold marks a title that has a text under it. Titles have no period.

### Panels

The results panel is drawn on `states`. The other panels use these words.

| State | Sources | Editor | Logs | Agent panel |
| --- | --- | --- | --- | --- |
| First use | Sources you add appear here. | Write SQL, or open a table from the sidebar. | **Nothing has run here yet** and four examples | No agent connected. Connect Claude Code and everything it does is listed here. |
| Empty | No tables in this schema. · This database has no tables yet | as first use | **No entries in this range**, with the times that were asked for | Nothing yet. Claude Code is connected. |
| Loading | Reading the schemas… · Reading public… | not used | Running for 2 s. gcloud takes a moment to start. | not used |
| Streaming | 1,200 so far | not used | **400 entries so far**, back to 10:08:12 | Live entry, tinted, with Cancel |
| Partial | Some schemas need privileges you do not have. | not used | **1,000 entries**, loaded back to 10:04:31. Load older. | not used |
| Error | billing could not be read, with the server’s text. Try again. | Underline at the position, hint inline | Google Cloud login has expired. Run this in your terminal, then try again. | Could not edit attempts for 8841. You had changed the same line. It was given the current text. |
| Disconnected | Connection to prod-replica lost. This schema was read 48 min ago and may have changed since. Connect again. | no change, editing and Run both work | not used | Claude Code last called at 10:34. This app cannot wake it. |
| Waiting for approval | Badge on the source | Replaced by the approval card | not used | Approvals (1) |
| Agents paused | no change | no change | no change | You paused agents. New calls are told you paused them. Nothing runs until you resume. |

### Sources and schema

| When | Text | Buttons |
| --- | --- | --- |
| Unknown host | No server has this name. | |
| Closed port | The server refused the connection on port 5433. | |
| Certificate | This Mac does not trust the server’s certificate. | Choose the certificate file |
| Certificate that no file helps with | The server’s certificate is not valid. Then why: expired, or for another host | none |
| Unknown database | There is no database “biling” on this server. | |
| No free slot | The server has no free connection. | |
| Below every refusal by the server, small and in its own words | 53300: sorry, too many clients already | |
| A test failed | The test failed. You can save the source anyway. | Test again |
| Fields missing at Save or Test, all at once | Give it a label. The sidebar and the tabs call the source by it. · Choose what this source is. Production carries a colour and the word everywhere. · Enter the host. A name, an address or the folder of a socket. · Enter the database. One source is one database. · Enter your role. The user name that you have on this server. | |
| TLS, always below its button | Verify certificate and host: Nobody can read along, and no other server can pose as this one. · Verify certificate: Nobody can read along. Another server with a certificate of the same authority could pose as this one. · Encrypt only: Nobody can just read along, but another server could pose as this one. · Off: Not encrypted. Everyone on the way can read along. Fine on one computer. | |
| A source was added | **billing-replica is in the sidebar.** Nothing connects until you use it. | Open a tab / Close |
| Leaving the form | | Close without saving, if something would be lost. Otherwise Close |
| `⌘W` on a form with something typed, new or a copy | **Close “New source”?** This source is not saved. What you typed is lost, and ⌘⇧T does not bring it back. | Close without saving / Keep editing |
| The same, a source that exists | **Close “billing-replica”?** Your changes are not saved and are lost. The source stays as it was. | Close without saving / Keep editing |
| Quitting, new or a copy | **“New source” is not saved** If you quit now, what you typed there is lost. | Quit without saving / Keep editing |
| Quitting, a source that exists | **Your changes to “billing-replica” are not saved** If you quit now, they are lost. The source stays as it was. | Quit without saving / Keep editing |
| Quitting, several forms | **2 forms are not saved** If you quit now, what you typed in “New source” and “billing-replica” is lost. | Quit without saving / Keep editing |
| Wrong password | PostgreSQL refused this password for linh_ro. | Test again, in the question Open the source settings |
| Keychain refused | **macOS did not let Tandem use the keychain.** The source is saved without its password. Tandem keeps it until you quit. After that it asks when you use the source. | Store in the keychain again / Forget the password |
| Password missing | **Password for prod-primary** PostgreSQL asks for the password of linh_rw. Tandem has none. | Connect and run · Connect and read the schema / Do not connect |
| Keychain does not give it | macOS did not let Tandem use the keychain, where this password is. | Ask the keychain again |
| Keychain does not take it | Connected, but the password was not stored. | Store in the keychain again |
| You did not connect | **Not connected** prod-primary needs a password. The statement was not sent. | Enter the password |
| Another tab asks already | **Waiting for the password of prod-primary** The question is in “check order 8841”. | Go to the question |
| Cannot be read by this version | 2 sources cannot be used · This version cannot use reports-archive | Remove… / Close · Choose a source |
| Removing | Remove staging-primary? | Roll back and remove, without a transaction Remove the source / Keep the source |
| Edited while connected | **Saved.** 2 tabs still have a connection from before. Their next run opens a new one by itself. | Close both connections |
| Password field, nothing changed | Stored. Type to replace it, beside it: Kept in the keychain. Held for this session: Type to replace it, beside it: Until you quit. While you type: Goes to the keychain. While the keychain works: Storing in the keychain | Forget the password. Save changes is off, with "Nothing is changed yet." |
| Forget the password, pressed | **Saving forgets the stored password.** Then Tandem looks in ~/.pgpass, and asks when you use the source. | Keep the password |
| Saved, but not on the disk | **The source could not be written to the disk.** It works like this until you quit. Check that the disk has room, then save again. | Save changes |
| Another host, port or role, before Save | ~/.pgpass is used if empty, below it: **The stored password was for linh_ro on replica-2.db.example.com:5432.** Tandem does not send it to another server. Saving forgets it. · With only another role: Tandem does not send it for another role. | Save changes / Test connection |
| Tested like that | **PostgreSQL did not let linh_ro in.** Type the password for this server. The stored one was not sent: it was for linh_ro on replica-2.db.example.com:5432. · In the list: Login refused. You can save the source anyway, then Tandem asks when you use it. | Test again |
| Saved like that | **Saved.** Tandem has no password for billing-replica now. It asks when you use the source. | |
| Saved, old password stayed | **Saved.** The old password is still in the keychain. Tandem does not use it. Delete it in Keychain Access: entry “Tandem”, account 3f…c9/source_6. | Copy the account |
| A copy | A copy starts without a password, so that none goes to another server by mistake. | |
| Being removed | removing, in its row · macOS may ask you now whether Tandem may use its password. Nothing runs on this source meanwhile. | |
| Its password, in the question before removing | Is deleted from the keychain · Is forgotten. It is not in the keychain · Tandem has none | |
| Keychain keeps the password | **staging-primary was not removed** macOS did not let Tandem delete the password. Nothing was removed, and the source works as before. | Try again / Remove all but the password / Keep it |
| Keychain cannot be looked into | **checkout_dev was not removed** macOS did not let Tandem look whether it still has a password of this source. Tandem knows of none. Nothing was removed, and the source works as before. | Try again / Remove the source / Keep it |
| Disk refuses the removal | **staging-primary was not removed** The disk is full, or: Tandem cannot write to its folder. Then one of: The source is still there and works as before. · The source is still there, but its password is deleted already. Tandem asks for it when it needs it. · If you typed it since the start: The source is still there, but its password is deleted from the keychain already. Tandem keeps it until you quit. After that it asks when you use the source. · The source is still there. If it had a password, that is deleted already. | Try again / Keep it |
| The same three, if agents saw the source | Below what Tandem knows of the password: “Agents: They do not see this source any more”. It was closed when its removal began. | |
| Removed without it | **staging-primary is removed.** Its password is still in the keychain. Delete it in Keychain Access: entry “Tandem”, account 3f…c9/source_7. | Copy the account |
| The same, and nobody knows whether there was one | If it had a password, that is still in the keychain. Then as above | Copy the account |
| A name does not exist | **Tandem has read the schema again.** Neither public nor billing has an order_notes now. | Go to the error / Search every source |
| It is in another schema | There is a settlements in billing. Write billing.settlements to use it. | Go to the error |
| Its schema does not exist | **Tandem has read the schema again.** There is no schema reporting now. | Go to the error / Search every source |
| The server gave no place | The server did not say where in your statement the error is. The name may stand inside a function or a view that it uses. | Search every source |
| Schema not read | The schema could not be read · billing could not be read · The functions could not be read, then the server’s text | Try again |
| Row of an extension | From postgis, at the right 782, or 5 found while filtering. Tooltip: Extension postgis: 1 table, 2 views, 770 functions, 9 types | |
| Filter finds nothing | **Nothing is called “paymet”** Tandem looked at the tables, views, functions and types of public, read 2 h ago. billing is not read yet. | Clear the filter / Read billing too |
| Filter finds nothing, and the system schemas are not read | **Nothing is called “pg_stat_act”** Tandem looked at the tables, views, functions and types of public and billing, read 2 h ago. The system schemas are not read yet. | Clear the filter / Read them too |
| Filter begins with pg_ and finds something of yours | The system schemas are not read yet, so nothing of them is here. | Read them too |
| Filter begins with information_, and the role may not look in there | **Nothing is called “information_”** Tandem looked at the tables, views, functions and types of public and billing, read 2 h ago. In orders-dev your role may not look into information_schema. Found elsewhere: In orders-dev your role may not look into pg_catalog, so nothing of it is here. | Clear the filter |
| Tooltip of System schemas | Belongs to PostgreSQL itself: information_schema, pg_catalog | |
| Group | No group · New group “kho hàng” · A group only sorts the list. The environment decides what Tandem asks before it runs. | |
| A name that no group can have | This name is too long. It can have 40 characters. · This name has a character that nobody sees. Type it instead of pasting it. | |
| A source moved | **refund-rehearsal is in prod now** · **refund-rehearsal has no group now** | Undo |
| Groups cannot change now | **The groups were not changed** staging-primary is being removed. Try again when it is gone. | |
| Group renamed to an existing one | prod exists already. ↩ puts both together, Esc keeps test. · “test” is part of “prod” now | Undo |
| Ungroup, in the menu with "keeps 2 sources" | **“test” is no longer a group** Its 2 sources stand above the groups now. | Undo |
| Folded group | 1 lost · 1 not read · password · removing · reading · 2 need you | |
| Source gone | Source removed. Choose another. | Choose a source |
| Settings of a session lost | This is a new session. The old one was lost while the Mac slept, and with it: | Put both statements in this tab |
| Lost in a transaction | Your transaction was lost with the connection | Connect again |
| Session limit | 10 of 10 sessions are in use | Close 3 and run / Do not run |
| Read-only for me | prod-primary is read-only for you. | Open the source settings |
| Late replica | prod-replica is 94 s behind. Rows written since 10:49:12 may be missing here. | Run again / Run on prod-primary |
| SSH key unknown | Is this the right server? | Trust this key and connect / Do not connect |
| SSH key changed | The host key of bastion.example.com has changed | Copy both keys / Close |
| SSH or PostgreSQL | SSH: bastion.example.com refused your key · PostgreSQL: nothing answers at db-1.internal:5432 | Choose another key · Edit host and port |

### Google Cloud databases

| When | Text | Buttons |
| --- | --- | --- |
| Where it starts | Choose a project. Tandem lists its AlloyDB and Cloud SQL databases and changes nothing there. | From Google Cloud… · in the palette Add sources from Google Cloud… |
| List of projects loads | Reading the projects of linh@example.com. With many of them this takes a moment. · Use the id **shop-data-eu** | |
| List refused | **Not allowed** linh@example.com may not list projects. Type the id, it works without the list. | |
| List empty | **No project for linh@example.com.** gcloud shows only projects where this account has a role. Type the id, or choose another account. | |
| One kind refused | **linh@example.com may not see AlloyDB in shop-prod.** Ask for the role roles/alloydb.viewer in this project. | Copy role name / Try again |
| API off | Beside AlloyDB: switched off in shop-prod, below it: So there is probably no cluster. Tandem does not switch it on. | none |
| A region is silent | **asia-southeast2 did not answer.** There may be more clusters than these. | Read again |
| Below every list of Cloud SQL | Cloud SQL does not say when a region is silent. If an instance is missing here, read again. | none, Read again stands at the top |
| Nothing there | **No AlloyDB and no PostgreSQL in Cloud SQL in shop-prod** 3 instances that Tandem cannot open: 2 MySQL, 1 SQL Server. Cloud SQL does not say when a region is silent. If an instance is missing, read again. | Another project / Read again |
| Ticked | Tandem signs in to the 3 ticked instances to list their databases. No other instance is contacted. | Sign in to 3 instances |
| Trying | Signing in to 10.20.0.6 as linh_ro · 10.30.0.3 gave no answer in 3 s. Trying 203.0.113.20, its public address | |
| Signed in | 3 sources: **checkout / orders**, **checkout / payments**, **billing-db / billing**. catalog-main stays here until it answers. | Add 3 sources |
| No answer | **10.24.0.9 gave no answer in 3 s.** A private address answers only inside its network. Connect your VPN, or choose a proxy that runs on this machine. | Try again / Through a proxy… or add it without looking, Database [its name] |
| No address | **Google lists no address for it.** It can only be reached through a proxy that you run on this machine. | |
| Certificate, AlloyDB | **This Mac does not trust the certificates of checkout-read and catalog-main.** Google’s list of AlloyDB does not say who signs them. Nothing was sent to them, also no password. | Choose the certificate file… / Encrypted only |
| Certificate, Cloud SQL | **Certificate checked**, against the authority in Google’s list. The address is not part of this check. | |
| Password refused | On every row: **PostgreSQL refused this password for linh_ro on all 3.** Tandem tried once on each, so no role gets locked. Type it again. · On one: Tandem tried once. Type the role and password for this instance alone. | Sign in again · Sign in to billing-db |
| No database | **linh_ro may open no database here.** Sign in with another role, or untick it. | Other role… |
| Some added | **3 sources are in the group shop-prod now.** catalog-main gave no answer, so it was not added. | Try catalog-main again |
| Look again | Now primary · Now read-only · New address · Gone. Nothing in your sources changes before you apply it. Names, groups and environments stay as you chose them. | Apply 3 changes · Apply 3 changes, add 1 source |
| A region is silent, while looking again | **asia-southeast2 did not answer.** 1 source could not be checked: catalog / products. Tandem does not know whether it is still there, so it stays as it is. | Read again |
| Nothing changed | **Nothing has changed in shop-prod** All 6 sources are as Google lists them. There is nothing new. | Close / Read again |
| Gone, in the foot of the sidebar | **loyalty-old is gone** Google no longer lists it in shop-prod. The source stays until you remove it. | Remove… |
| Nothing answers, and it came from Google | **Nothing answers at 203.0.113.20:5432** billing-db / billing comes from the Google Cloud project shop-prod. Its address may have changed. | Look again in shop-prod / Try again |
| No account · login expired | **gcloud knows no account** Sign in once in your terminal, then try again. · **Google Cloud login has expired** Run this in your terminal, then try again. | Copy command / Try again |
| Unknown project | **Google does not know the project “shop-prd”** It does not exist, or linh@example.com has no role in it. Google does not say which. | Another project / Try again |
| Too many requests | **Google takes no more requests for shop-prod right now** Its limit holds for everybody who uses the project. It is over in about a minute. | Try again |
| Silent | **gcloud gave no answer for 60 s** Tandem ended it. | Try again / Copy gcloud command |

### BigQuery

| When | Text | Buttons |
| --- | --- | --- |
| Beside Run | Checking · Reads 1.2 GiB · Reads 1.2 GiB, about $0.01 · Reads 317 MiB, under $0.01 · Reads at most 18 GiB · Reads at least 3.1 GiB · BigQuery cannot say · From the cache, free · Error in line 2 · Checked when you run · Not checked, no network | |
| Tooltip of at most, and of 0 B | The table is clustered. It can be much less. · With row policies BigQuery always says 0 B. The limit of 20 GiB still holds. | |
| Above the first limit | **Read 340 GiB in BigQuery?** Source, price, tables, today so far. **LIMIT 500 does not make it cheaper.** Naming the columns you need does, and fewer days: _TABLE_SUFFIX >= '20261226' | Read 340 GiB / Do not run · Change the limits… |
| No number | **Run without knowing how much it reads?** billing_export.rates is a table outside BigQuery. Tandem tells BigQuery to stop at 20 GiB, and then nothing is charged. | Run, 20 GiB at most / Do not run |
| A model | **Run AI.GENERATE?** Google bills models separately. The 1.2 GiB beside Run do not contain that, and the limit of 20 GiB may not stop it. | Run with the model / Do not run |
| Above the second limit | **2.4 TiB is more than shop-events allows** Its limit is 1 TiB. Nothing was sent, and nothing was charged. | Open the source settings / Go to the statement |
| The tables grew | **Nothing was charged** It would read more than the 374 GiB you agreed to, because the tables have grown. | Check again |
| Not a SELECT | **This version only reads. This is an INSERT.** It was not run, and nothing was charged. · **This is a script of 3 statements.** This version runs one SELECT at a time. · **Tandem cannot fill in parameters for BigQuery yet.** Write the value in place of @order_id. | Go to the statement · Go to the second · Go to it |
| A run | Checking what this reads · Waiting in BigQuery for 2 s · Running in BigQuery for 6 s · Reading the first 500 rows | Cancel |
| Afterwards | Billed 1.2 GiB, tooltip: Today on shop-events: 3.4 GiB in 41 runs, counted by Tandem on this machine | |
| Cancelled | **Cancelled after 6 s.** BigQuery may still charge up to 1.2 GiB. · BigQuery billed 310 MiB. | Run again |
| No answer to Cancel | **BigQuery does not react to Cancel.** The query may go on, and is paid for. | Cancel again / Copy the job’s id |
| Network lost | **The query goes on in BigQuery.** The connection to Google is lost. Tandem asks for its rows when it is back, and does not send it again. | Ask now |
| After a restart | **BigQuery has these rows until about 18:40 tomorrow** Tandem was closed meanwhile. The query ran once and is paid for. Loading its rows costs nothing. | Load rows, free / Run again |
| Rows gone · never sent | **BigQuery no longer has this result** It keeps one for about a day. Run again reads 1.2 GiB. · **It did not reach BigQuery** Nothing was charged. | Run again · Run |
| Quitting | **One query goes on in BigQuery** “double clicks” is paid for either way. Its rows can be loaded after the next start, for about a day. | Quit / Stay in Tandem |
| Preview | **Preview of events_20270101, free.** Not the result of the statement above. · 500 stored rows, more available · **press_pay_daily is a view, so there is nothing to preview** Its rows exist only when it runs. That reads 86 GiB. | Load more · Run… |
| Values | Tooltip of []: Empty or NULL: BigQuery stores both in the same way | |
| Values, when `bq` has changed | TIMESTAMP, to the second. Tooltip: BigQuery’s own program cuts off fractions of a second. Write STRING(event_at) in the query to see them. · 1 of 2 fields is missing | |
| Tree | 1,097 days · 1 January 2024 to 1 January 2027, newest first · Show 100 more, of 1,097 · 12 GiB. Needs a filter on created_at · The first 50,000 tables. Write the name of another one in a statement. | |
| No permission for a dataset | **marketing cannot be read** linh@example.com has no role there. Ask for roles/bigquery.dataViewer on this dataset. | Copy role name |
| Test | **14 datasets** can be listed in shop-events-prod. · **linh@example.com may run queries**, paid by shop-events-prod. Half of it: You can save it. Write the names of the tables yourself, the tree stays empty. · You can save it, look at tables and preview their rows. | Save source / Test again, free |
| First limit 0 | **It has to be more than 0.** With 0, BigQuery would get no limit at all. | |
| Agents | Tandem cannot yet tell what to mask in BigQuery. | |
| BigQuery says no | bq is missing beside gcloud · Google Cloud login has expired · linh@example.com may not run queries in shop-events-prod · … may not read marketing.campaigns · There is no table events_20270102 in web_events · orders_mirror needs a filter on created_at · These tables are in two regions · shop-events-prod has used up its quota for today · Too many queries run in shop-events-prod | Copy command · Copy role name · Go to the error · Try again |

### Editor, tabs and library

| When | Text | Buttons |
| --- | --- | --- |
| Value missing | Enter a value, or use NULL. Nothing was run. | Use NULL |
| Wrong type | “hôm nay” is not a timestamptz. | |
| Cannot format | Not formatted. Line 3 has a bracket that never closes. | Go to line 3 |
| Stopped by the replica | The replica had to apply a change from the primary and stopped your query. | Run again |
| Missing privilege | linh_ro may not read billing.payouts. | Go to the error |
| Error of a run | The server’s own text, whole, and below it how long the run took and how many rows had arrived. An error after some rows stands below them | Go to the error / Copy the error |
| No answer: not connected, connection lost before the first row, cancelled, not sent | The same words above the rows of the last run that had some. The bar between both says “These 34 rows are from an earlier run, 3 min ago.” While the new run works, its time stands in front of that, and nothing moves | As without rows |
| Line with the error changed | The line with the error has changed since. | Go to the error, switched off |
| Server time limit | The server stops this role after 30 s. | Run again / Explain |
| Closing a tab | Close “release stuck orders”? | Roll back and close / Keep the tab open |
| After a restart | **Results are not kept after a restart. Run again.** Text and values are back. Nothing has connected yet. | Run |
| Reopened | **Results are not kept when a tab is closed. Run again.** Text and values are back. | Run |
| Nothing has run | **Nothing has run here yet** Put the cursor in a statement. | |
| Source changed | **This tab is on staging-primary now** Nothing has run there yet. The text is unchanged. | Run |
| No tab | **No tab is open** Open a table from the sidebar, or start with an empty tab. | New tab on prod-replica / Reopen “refunds today” |
| No such tab | **No tab is called “invoice”** 60 open and 23 closed tabs were searched. | Clear the filter |
| Restored version | You restored revision 4 | Undo |
| Saved query changed | Not saved. | Save / Save as new / Undo changes |
| Saved query, source gone | This query was saved for staging-old | Choose a source |
| Extension missing | pg_stat_statements is not installed here | Open Active sessions |
| File refused | dump-staging.sql was not opened | Copy the command / Close |
| Workspace | Switch to “Slow search”? Nothing continues out of sight, so this happens first: | Cancel, roll back and switch / Stay here |
| Workspace | Delete “Slow search”? | Delete 5 tabs and 2 notes / Keep it |
| Agent tabs | Close 14 finished agent tabs? | Close 14 tabs / Keep all |

### Runs and commits

| When | Text | Buttons |
| --- | --- | --- |
| Before the run | Waiting for a connection · Checking what this statement does | Cancel |
| Cancelling | Cancelling… · prod-primary does not react | Close it and roll back / Keep waiting |
| Cancelled | Cancelled after 4.2 s. 320 rows had arrived. | Run again |
| Lost during a read | Connection lost after 320 rows. More rows exist. | Connect and run again |
| Transaction | Transaction open for 2:10, 37 rows changed. | Commit 37 rows / Roll back |
| Aborted | An error ended this transaction. | Roll back 37 rows |
| Dangerous | Delete every row in orders? · Empty payment_attempts? · Drop refunds_backup? · Create this index on production? | Delete all 8.4M rows · Empty the table · Drop the table · Run without rollback / Do not run |
| Agent changed it | Claude Code changed this after you wrote it · Claude Code changed a value after you set it | Update about 2 rows / Undo Claude Code’s change / Do not run |
| Several statements | Statement 3 of 5 failed. 1 and 2 are committed. 4 and 5 did not run. | Go to the error |
| Commit | Committing 37 rows · 37 rows committed · Nothing was committed. | |
| Commit, connection lost | The connection was lost while committing · It was committed · It was not committed | |
| Commit, nobody knows | It is not known whether this was committed | Open a SELECT for the 37 rows, or Open payments |
| After a crash | Tandem closed unexpectedly at 10:44. · This run was lost when Tandem closed · Tandem closed before the answer came | Show the lost runs · Open the run in History · Open orders |
| Quitting | One transaction is still open | Go to the tab / Roll back and quit / Stay in Tandem |

### Results, plans, export, storage

| When | Text | Buttons |
| --- | --- | --- |
| Row limit | 500 rows, more available | Load more, after 60 s Rerun to load more, after another number was chosen Load 10,000 more |
| Another number (S6) | Only for this tab. Its next runs also stop after as many rows. · At most 1,000,000 at a time. For more, export all rows. | Load 500 more · Load 1,000 more · Load 10,000 more · Load 100,000 more · Load [20,000] more |
| Memory | Stopped at 512 MB, 812,000 rows. · Stopped after 61,000 rows | Export all rows · Unpin orders by status |
| No longer kept | No longer in memory. Run again to load. | Run again, for a write Open the run in History |
| No room | No room for a single row. Run again to load. · The statement returned rows, but other results fill the memory, or the first row alone is too large for it. | Run again |
| Filter | 146 of 500 loaded rows. More rows exist. · No loaded row matches | Apply in the query / Clear the filter |
| Old result | Result of revision 4. The text has changed since. | Show that text |
| Export | Runs the query again, without the row limit, straight to the file | Run again and export all rows / Do not export |
| Export stopped | The export stopped because the disk is full. The unfinished file was removed. | Choose another folder / Export again |
| Plan | Run this UPDATE to measure it? | Run and measure / Keep the estimate |
| Chart | Not the whole result. · No column with numbers | Load more |
| Editing rows | 4 changes not sent: 2 rows edited, 1 new, 1 deleted | Set to NULL / Discard all / Review SQL |
| Changes as SQL | 4 changes as SQL | Run and commit 4 changes, on production Run without committing / Keep editing |
| Row conflict | **Nothing was written** Order 8841 was changed by someone else after you loaded it. | Drop my change to 8841 / Replace “refunded” with “paid” |
| Not editable | These rows come from 3 tables | Open order 8841 in orders |
| Storage full | Tabs and history are not being saved. The disk is full. · Tandem may not write to its folder. | Try saving again / Save “orders by status” as a file |
| Agents closed, not saved | Claude Code is revoked, but this could not be saved. The disk is full. After the next start this agent could connect again. | Try saving again |
| Quitting, text not on the disk | **“orders by status” is not saved** The disk is full. If you quit now, what you typed there last is lost. As soon as everything is saved, Tandem quits by itself. | Try saving again / Quit without saving / Stay in Tandem |
| The same, its other titles | “orders by status” and 2 more are not saved · “orders by status” is still not saved · “orders by status”, which you closed, is not saved | |
| The same, a source that the disk refused, while the tabs are saved | **“billing-replica” is not saved** The disk did not take it. If you quit now, what you typed there last is lost. As soon as everything is saved, Tandem quits by itself. | Try saving again / Quit without saving / Stay in Tandem |
| The same, the disk is slow | **Saving “orders by status”…** The disk takes its time. If you quit now, what you typed there last is lost. As soon as everything is saved, Tandem quits by itself. | Trying… / Quit without saving / Stay in Tandem |
| Quitting, a decision about agents not on the disk | **What you decided about “Claude Code” is not saved** The disk is full. **Claude Code is revoked** After the next start this agent could connect again. As soon as everything is saved, Tandem quits by itself. | Try saving again / Quit without saving / Stay in Tandem |
| Quitting while a source is being removed | **“customers” is not removed yet** The keychain may be waiting for an answer from you. If you quit now, the source is still there after the next start. As soon as it is removed, Tandem quits by itself. | Quit all the same / Stay in Tandem |
| The same, and then it failed | **“customers” was not removed** It is still there. Stay in Tandem to see why and to try it again. | Quit all the same / Stay in Tandem |
| The same, with a decision about agents | **What you decided about “Claude Code” and 2 more are not saved** The disk is full. If you quit now, what you typed last in “orders by status” and 1 more is lost. | |
| Storage damaged | Your sources, tabs and history could not be read | Show the file in Finder / Copy its path |
| Updates | Tandem 1.4.1 is ready · Tandem 1.4.1 waits for your transaction · Tandem 1.4.1 was not installed · Tandem 1.4.1 could not start | Quit and install · Go to the tab · Download again · Try again when I quit |

### Agents, approval, safety, notes

| When | Text | Buttons |
| --- | --- | --- |
| Card | Claude Code wants to change data · Claude Code wants to create an index · Claude Code wants to call a function | Run, then ask to commit / Edit first / Reject |
| Masked read | Claude Code wants values from a masked column · Values leave this app | Run and send the values / Edit first / Reject |
| Warning on a card | Cannot be rolled back · Effect unknown · Copies a masked column · Far more than expected | Run without rollback · Open the function |
| Waiting | Waiting for the open transaction · You paused agents. This request stays, but cannot run until you resume. | Go to the tab |
| Before commit | 37 rows changed, not committed yet · Rolls back in 15 seconds. · Only the count · No rows changed | Commit 37 rows / Roll back |
| Good endings | You committed 37 rows · You rolled back 37 rows · You rejected this | Run it yourself / Dismiss |
| Ended by time or loss | Rolled back after 2 minutes · Expired after 30 minutes · Rolled back, connection lost · Lost when Tandem quit | Run it yourself / Dismiss, when lost first Connect again |
| Ended by an error | Failed, nothing changed · Stopped, the rows are locked · tandem_agent may not do this · Its role may no longer read this | Show who blocks whom / Run it yourself / Dismiss |
| Ended by you | You cancelled it after 41 s · Something may be left · You paused agents · You set staging-primary to Read · You revoked Payments terminal | Check the index · Resume agents · Change the mode |
| Agent refused | Claude Code was not allowed to run this · Claude Code may not run this here · Stopped after 30 s | Run it yourself / Change the mode |
| Unknown function | Tandem does not know what price_with_tax(numeric) does, so it cannot tell that this is only a read. | Run it yourself / Allow on staging-primary… |
| Allowing it | Allow price_with_tax(numeric) for agents? Claude Code can then use it in reads without asking you. | Allow price_with_tax(numeric) / Do not allow |
| Allowed functions | Ended on 30 December, its definition changed | Take back · Allow again… |
| Unmasking | Unmask customers.email_domain for agents? · Its 3 copies are unmasked with it | Unmask email_domain · Unmask email and its 3 copies / Keep it masked |
| Mode, S3 | Off: They do not know this source · Draft: See your tabs and results, run nothing · Hide my tabs and results | |
| Draft on production | **Let agents see prod-replica?** Every agent, from now on. They run nothing. They see: | Let agents see it / Masked columns… / Keep it off |
| Off again | **Agents no longer see prod-replica.** What they have received cannot be taken back. | |
| Above the rows | Agents: 1 column masked · every column masked · checking · not shared · paused · stopped | |
| Not shared | Loaded before agents could see prod-replica · This result could not be checked · You hide your tabs and results here | Run again · Check again · Share tabs and results |
| Not known | Tandem does not know what price_with_tax(numeric) reads · Tandem cannot follow this statement | |
| New table | **New: refund_contacts** Its column phone is masked because of its name. Agents can see the other 4. | Look at its columns, then Mask recipient too / Leave them visible |
| Columns not read | The list of columns of prod-replica could not be read. Until it is, agents get nothing from this source. | Read the schema again |
| Last calls | **Nothing.** Then the reason: You loaded it before agents could see prod-replica. · Tandem was still checking it. · It was told that there is none. · You had paused agents. | |
| Writes on production | Write requests on prod-primary | Allow on prod-primary / Keep it at Read |
| Connecting | No call from Claude Code yet · A program called with a token that Tandem does not know. · Claude Code is connected · The full token cannot be copied again | Copy command, once · Go to your tabs · Make a new token |
| Revoking | Revoke Claude Code? Its next call is refused like one from a stranger. | Revoke Claude Code, from S5 on Revoke and end its query / Keep it connected |
| Server | Port 7433 is used by another program, so agents cannot connect. · The MCP server is off · Wrong token, 10 times. Further ones are slowed down. Agents with a valid token are not. | Use this port · Turn on · Dismiss |
| Audit log | Agent activity cannot be recorded, so agents are stopped. | Show the file / Try again |
| Deleting entries | Delete audit entries up to a date | Delete 318 entries / Keep them |
| View | Claude Code suggests a view · Claude Code’s view | Show its view / Dismiss · Back to your view |
| Sending | Nothing was sent to Claude Code | Change the mode |
| Notes | Only for this run. · Row not in this result · You deleted it | Add note / Discard · Undo |
| Notifications | Claude Code is waiting for you · Commit or roll back? · 15 seconds left · Your run finished | |

Notifications name the source and the kind, never the statement or a value.

### Log tabs, as they are built now

| When | Text | Buttons |
| --- | --- | --- |
| Nothing has run | **Nothing has run here yet** Run reads the newest 1,000 entries of the last hour. Or start from an example. It is written into the filter and does not run. | The four examples |
| No text in the filter | Without a filter, everything is read | |
| It starts · entries arrive | Running for 2 s. gcloud takes a moment to start. · **400 entries so far**, back to **10:08:12** | Cancel in the toolbar |
| 1,000 are there | **1,000 entries**, loaded back to **10:04:31** Asked for 10:00:00 to 10:13:00, UTC+7 | Load older |
| Older ones are read | **1,000 entries**, loaded back to **10:04:31**. Looking further back | Cancel in the toolbar |
| There is no more | **1,412 entries**, all loaded | |
| Cancelled | **Cancelled after 12 s.** 400 entries, back to **10:08:12** | Run again |
| Range or filter changed | From before your change: **1,000 entries**, loaded back to **10:04:31** | |
| A bracket or quote is open | **The bracket in line 2 is never closed.** · **The quote in line 2 is never closed.** Nothing was sent to Google. | Go to it |
| Too long | **This filter is too long.** It has 21,300 characters. Google takes 20,000, with the range. Nothing was sent. | |
| Google refuses the filter | **Google refused the filter in line 2.** Google’s words, unchanged. If they name a line: Google counts one line more, because Tandem puts the range around your filter. Without a place: **Google refused the filter.** | Go to the error |
| Entries below a refused filter | From the run at 11:02: **1,000 entries**, loaded back to **10:04:31** | |
| The filter sets `timestamp` | On the button: Range set in filter. Your filter sets `timestamp`, so the range above is off. It comes back when you take that out. | |
| An end that cannot be | This is before the start · This is not a time. Write 10:00 or 2027-01-01 10:00. · The clock went from 02:00 to 03:00 that night, so there was no 02:30. | Use this range is off |
| Nothing found | **No entries in this range** Tandem asked for 10:04:12 to 11:04:12, UTC+7. Choose a longer range, or take a condition out of the filter. With a severity: Entries without a severity are not among them. | Choose a longer range |
| Nothing for 60 s | **Google has sent nothing for 60 s.** A rare match in a long range can take minutes. | Cancel |
| Nothing for 10 minutes | **No answer for 10 minutes** Nobody knows whether there is more. Choose a shorter range, or add a condition on `resource.type`, which Google finds faster. | Choose a shorter range / Run again · with entries: Run again |
| No requests left | **Your run starts by itself in 23 s** Tandem has made its 40 requests of this minute to checkout-prod. You can go on working. · for older entries: **More in 23 s.** **1,000 entries**, loaded back to **10:04:31** | Cancel |
| Google’s own limit | **Google takes no more requests for checkout-prod right now.** Its limit holds for everybody who uses the project. What is here stays. If you run again now, Tandem waits until the minute is over. | Run again |
| Older entries failed | **Older entries could not be loaded.** Google could not be reached. What is here stays. | Run again |
| Empty but failed | **gcloud failed** It sent an empty list and then ended with code 1, so this does not mean that there are no entries. And gcloud’s words. | Run again |
| Login expired | **Google Cloud login has expired** Run this in your terminal, then try again. And the command. | Copy command / Try again |
| No permission | **linh@example.com may not read logs in checkout-prod** Ask for this role in the project: `roles/logging.viewer` | Copy role name / Try again |
| Unknown project | **Google does not know the project “checkout-prd”** It does not exist, or linh@example.com has no role in it. Google does not say which. | Edit the source / Try again |
| API off | **The Logging API is off in checkout-staging** Tandem cannot read logs there, and does not switch it on. Someone who manages the project can. After that it takes a few minutes. | Try again |
| No network | **Google could not be reached** Nothing was loaded. Check your connection, then try again. | Try again |
| gcloud missing | **gcloud not found** Tandem reads logs through the Google Cloud CLI. Choose the file, or install it and look again. And the places it looked at. | Choose file… / Look for it again |
| One entry cannot be read | **Could not be read, shown as received** · **One entry of 21 MiB was left out.** Tandem reads up to 16 MiB. | |
| Around an entry | In the new tab: **Nothing has run here yet** This is the filter of “capture errors”, 5 minutes before and after the entry. Take out the line that hides the cause, then run. · Off, because your filter sets timestamp itself | Open around this time |
| The test | **linh@example.com may read logs in checkout-prod.** The newest entry is from 11:02:40 today, UTC+7. Reading it took 1.4 s. · **No entry in the last hour.** Is it the right project, or are its logs collected in another one? · **gcloud gave no answer for 60 s.** The source can be saved, and tested again later. | Read one entry |
| Part of a bucket | Fill in all three, or none | |
| Agents | Off: They do not know this source · Draft: Not here yet. Tandem cannot yet tell what to mask in logs. | |
| The zone | All times in Tandem: UTC · This computer’s zone, UTC+7. What you copy stays as the server sent it. · This computer does not say which zone it is in, so times stay in UTC. | |

### Later logs, and pivots

| When | Text | Buttons |
| --- | --- | --- |
| Following | Following stopped at 11:33. No input for 30 minutes. · Two tabs already follow checkout-prod · No requests left until 11:04:12. Then it catches up, without a gap. | Follow again · Stop it and follow here |
| Rule is no read | **This is not a read** A rule runs as soon as you press its button, so it can only read. | Save rule is off |
| Broken rule | This rule is not offered. | Try with this value |
| Pivot, wrong type | Not run. “web-8841” is not an int8. Change the value, then run. | Run |
| Pivot, no row | **No row in orders with id 8902** prod-replica is 42 s behind, so the row may not have arrived yet. | Run again |
| Time without a zone | Which zone is settled_at in? | Show logs around it / Not now |
| Summary with values | **Full values** The text now contains 2 email addresses. | Copy Markdown / Save as file… |

## Parts to build once

| Part | In `src/` | Used for |
| --- | --- | --- |
| Window | `shell`, `sidebar`, `panel`, `tabs`, `stat` | Every window. `solo` is Phase 1, `top` a line across the window, `over` and `cover` a layer |
| SQL tab | `tools`, `commitMode`, `notice`, `send`, `paramRow`, `editor`, `rtabs`, `rowTools`, `grid`, `val` | Toolbar, parameters, editor, results |
| Marks | `who`, `H`, `A`, `env` | Who did it, environment |
| Line with buttons | `bar(text, buttons, class)`, class empty, `w` or `e` | Transactions, exports, lost connections, limits |
| Message in the middle | `.mid-c` | Empty, failed, waiting |
| Note in a card | `.note`, with `.w`, `.e`, `.g-quiet` | Warning, error, why it waits |
| Question | `veil` around `.card`, `safe` for the safe answer. The colour is the token `veil`, its strength is in the token's description: 22 % in light, 50 % in dark, where less is hardly seen | See Questions |
| Tab | `t1` with `mark`, `from`, `rename`; `many` for a bar that is too full | `tabs`, `tab-states`, `split` |
| Approval card and endings | `.card.agent`, `.g-done`, `.g-told` | `approval`, `write-endings` |
| Comparison | `.g-diff`, `.g-out` | Versions, changed before a run |
| Log list | `.l-list`, `.l-head`, `.l-cols`, `.l-raw`, `.fl-daybar` | Every log tab |
| Bar of a run above the entries | `entriesBar(text, more, buttons)` | How many, how far back, Load older |
| The zone in the status bar | `zoneMenu(zone, open)` | Every window |
| Chart | `.l-chart`, `.l-plot`, `.l-chip` | Bars and lines |
| Agent and log settings of a source | right half of `source-form` and `first-logs-source`, later `log-source` | What agents can do here, roles, masking |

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

Minimum window is 1240 × 680. What a split does is under [Split and panels](#split-and-panels). Pages such as Agents, Masking, Audit log and Settings are tabs. Versions and the details of an audit entry take the place of the agent panel.

## Tabs

Screens `tabs` and `tab-states`.

**What a tab says while you are in another one.** The mark takes the place of its icon. The word stands at the right while there is room.

| Mark | Word | When | Goes |
| --- | --- | --- | --- |
| Ring that turns, neutral | running | Its statement works | when it ends |
| Dot, neutral | done | It ended, also at the row limit | when you go to the tab |
| `!` in a circle, red | failed | An error, or the connection was lost during the run | when you go to the tab |
| `!` in a triangle, amber | no answer | You cancelled, and the server did not say so | when you go to the tab |

- The tab on top never has a mark, and a run you cancelled leaves none. The ring turns also with reduced motion, slower: it is the only sign that something works.
- If two marks fit, the stronger one shows: failed, no answer, running, done.
- The tab shows no time and no number of rows. Its tooltip and the list do: whole name, source with environment, "Done 3 min ago, 34 rows".

**Widths.** A name takes at most 220 px. If not all tabs fit:

1. The words "running", "done" and so on go. The marks stay.
2. All tabs narrow together, down to 120 px, or 200 px for a name with its source. The tab on top never narrows. The number of “payments 2” is never cut: “billing-p… 2”.
3. Then the row scrolls. The tab on top is always in view, and a cut end fades. `+` and the list button stay at the right.

The list button shows the number of tabs, and the strongest mark among those out of sight. It exists only while not all tabs fit at their full width.

**Names.** Two open tabs of one name on two sources show the source behind it. On the same source the later one is "payments 2". A new tab goes to the end, a duplicate right behind its original.

**The list, `⌘3`.** It works with any number of tabs. Open tabs in the order of the bar, then the closed ones, the last one first. Typing looks at name, source and the state word, and "hoan" finds "hoàn". It starts at the tab on top and shows 14 rows before it scrolls.

**Renaming.** Double click, `⇧F6` or the menu. The field stands in the tab with the whole name selected. Enter or leaving the field keeps the name, Esc the old one. An empty field gives the tab its own name back, which follows the text. Enter during a Telex or VNI composition only ends the composition.

**Closing.** The × lies over the end of a tab while the mouse is on it or it has the focus, so that nothing moves. A middle click closes too. Then the right neighbour comes up, else the left one. Reopened, a tab stands where it stood. With no tab open, `⌘W` does nothing.

**Quitting.** Tandem saves first and asks only if that fails or takes longer than 0.3 s. The question covers the whole window, also the line about the disk, because it has the same button. “Try saving again” is blue, because nothing is lost by it. “Stay in Tandem” has the focus, and it ends the wish to quit: when the disk answers later, nothing closes by itself. Quitting again asks again, also on a disk that never answers. After another try that failed the focus stays on “Try saving again” and the title says “still”. While the question stands, Tandem tries again every 5 s. A source that the disk refused is named like a tab, also if only its group is missing. So is what was decided about agents. If the disk says nothing about a source for 5 s, the button says “Try saving again” as for a text, and the question “is not saved” and “The disk takes its time.” Below the title, up to four decisions about agents† say what each of them was and what holds after the next start; the rest is counted. What could be open to agents again comes first, also in the title, because it is more than lost work. The title begins with what the person has before them, then with a source, because it is more work than a text. A source that is being removed asks too, after the same 0.3 s. There is nothing to try again, so it has two answers, and among other things it is the last row. A name of a tab stands in quotes, everywhere outside the tab bar. Signing out of the computer asks nobody.

If more than one thing is open, the questions come one after the other: first the forms of sources, then the text that is not on the disk, then an open transaction. Nothing is thrown away or rolled back before the last one is answered, and “Stay in Tandem” or “Keep editing” ends all of them.

**Changing the source.** The result goes and a running read is cancelled. An open transaction asks first, as when closing.

**After a restart or reopening.** The text "Results are not kept…" stands only in a tab that had run. Before values exist (EDIT-4) it says "The text is back."

"Save as .sql file…" appears in the menu with LIB-4, not before.

| Action | macOS | Linux |
| --- | --- | --- |
| New, close, reopen | `⌘T`, `⌘W`, `⌘⇧T` | `Ctrl` in place of `⌘` |
| Next, previous tab | `⌃Tab`, `⌃⇧Tab` | the same |
| List of all tabs | `⌘3`† | `Ctrl+3`† |
| Rename | `⇧F6`† | `Shift+F6`† |
| Menu of the tab | `⇧F10`†, right click | `Shift+F10`†, the menu key |
| Move left, right | `⌃⇧PgUp`†, `⌃⇧PgDn`† | the same |
| To the other side, go to the other side | `⌘\`, `⌥⌘\`† | `Ctrl+\`, `Ctrl+Alt+\`† |

† is our choice, as in `FEATURES.md`. In the tab bar itself `←` and `→` go from tab to tab.

**Screen reader.** The bar is a tab list. A tab is read as "refunds today, done, prod-replica, Production, tab 3 of 12". When a run ends in another tab it says "refunds today: done, 18 rows" or "failed captures: failed", politely and at most once in 5 seconds; several at once become "3 tabs are done, 1 failed". The list says "4 of 60 open tabs, 2 of 23 closed tabs" when typing pauses.

## Split and panels

Screen `split`, each window at its real size.

| Window | One side | Split |
| --- | --- | --- |
| 1400 px and wider | Sidebar and pane | Sidebar and two panes, 592 px each at 1440 |
| 1240 to 1399 px | Sidebar and pane | The sidebar hides, 620 px each at 1240 |
| Narrower, only if a window manager forces it | Sidebar and pane | As above, 512 px each at 1024 |

- The rule behind it: each side needs 570 px. The agent panel goes first, then the sidebar. They come back when there is room again, unless you changed them yourself. A sidebar made wider by hand therefore also goes above 1400 px, as soon as a side would get less than that.
- The edge of the sidebar moves with the mouse, from 200 to 400 px, and with `←` and `→` when it has the focus. Pulled below 100 px the sidebar hides, and the left edge of the window brings it back.
- `⌘1` puts the focus into the sidebar, and hides it if the focus is there already. A sidebar that the split has hidden comes back over the left side, and goes with Esc or after opening something.
- `⌘\` moves the tab on top to the other side. The only tab stays where it is, and the other side gets an empty tab on the same source. The split ends when a side has no tab left.
- Each side has its own tab bar. Only the side with the focus has the blue tab line, and the status bar speaks about that side.
- The divider moves with the mouse, and with `←` and `→` when it has the focus. A double click makes both sides equal.
- In a narrow pane, below 560 px, the word "commit" and Explain go. Explain stays in the search box. The note "Filter and sort apply to loaded rows" goes below 640 px and is then the tooltip of Filter.
- The line about our own storage stands above sidebar and both sides. Its button names the tab of the side with the focus. Until there is a history it says "Your tabs are not being saved.", and until LIB-4 it has only "Try saving again". Announced at once, and "Your tabs are being saved again" when it is over.

## Schema tree

Screen `schema-states`, at the real width of the sidebar.

- **Order.** Schemas of the search path stand first, in its order, then the others by name, those you may not open behind them, and the row System schemas last. Tables stand right under their schema, by name. Behind them one folded row each for Views, Functions and Types, only if there are any. Materialized views are among the views and say so, foreign tables are among the tables. Last comes one folded row for each extension. The number beside a schema counts its tables, without those of an extension.
- **Numbers.** Rows are the server's estimate. A table it never counted shows none, not 0. Partitions are one row with their number.
- **Partitions** start under the word Partitions, so nobody takes them for tables of the schema. One that has partitions itself has an arrow in the free place before its name, and they start one step further in. Deeper than that nothing moves in any further.
- **Extensions.** What an extension put into a schema stands in one row at its end, "From postgis", with the number of all it holds. Several stand there by name. One that put something into two schemas has a row in both. Inside are tables, views, functions and types, in this order and without folders of their own: the icon says what each is. They open, copy and say the same as anywhere else. If Tandem cannot tell which tables and views belong to an extension, they stand among the others and the number is smaller.
- **System schemas.** `information_schema` and `pg_catalog` stand in one row at the end of each source, in `text-2` and folded. It opens like a folder, connects to nothing new and reads a schema when you open that one. It has no number, because it would be 2 in every database; the tooltip names both. Inside everything is as in any other schema, one step further in. From the columns of a view on nothing moves any further. `pg_toast` and the temporary schemas of other sessions are nowhere, since an ordinary role may not look into them. Your own temporary tables are among the other schemas. Most screens of the mockups leave the row out.
- **Functions** have the types they take at the right, because several can have one name.
- **When there is little room,** numbers stay whole. First the type of a column and the types a function takes are cut at their end, down to 40 px. Then the name loses its middle (`text_ellipsis_middle`): "paym…2019" and "paym…2020" stay apart. A partition loses its front (`text_ellipsis_start`), because its table stands above it: "…026_02". Below 240 px the words "function", "type" and "materialized" and the types a function takes go altogether. The tooltip always has the whole name and what was cut. Our own words, such as Keys and indexes, are cut at their end.
- **Icons,** by their names in Lucide: `database`, `folder`, `table-2`, `panel-top` for views, `braces` for types, `hash` for keys and indexes, `package` for an extension. `key` means only that Tandem waits for a password.
- **Reading.** A ring takes the place of the icon. Rows can be used as they arrive, and so can every other schema.
- **Failing.** The message stands where the missing part would be, with the server's own text and "Try again". What was read stays.
- **Menu of a source.** "Read the schema" if it was never read, then "Read the schema again" with its age. "Close idle sessions" stands there always and is off when none is idle, so the entries keep their places.
- **Age.** Only in the menu of the source, its tooltip, and the foot while you filter or the connection is gone. A lost connection also puts the red `!` in the place of the source's icon. The right end of a source row stays free for the agent mode of Phase 2.
- **After "does not exist".** The schema is read again by itself. PostgreSQL names the missing thing in no field of its own, so Tandem takes the word at the error's position in the statement, with its schema if one is written. It names the schemas it looked in, or the one that has it. Without a position it names nothing and offers no "Go to the error". It never takes the name out of the server's message and never changes your text.
- **Filter.** Start typing in the tree, or use the magnifier. It looks at the names of tables, views, functions and types that were read, and the foot says which schemas were not. The folders vanish, and a function or type says what it is at the right. The row of an extension stays, behind everything else of its schema, with "5 found". It is open. Only if it has more than 10 hits, and something outside an extension was found too, it stays folded, so that 300 functions of PostGIS do not hide the next schema. The number beside the schema counts every hit. The filter reads nothing by itself.
- **Filter and system schemas.** It looks into them in three cases: their row is open, nothing else matches, or the text begins with `pg_` or `information_`. So `status` finds `payment_status` and not what PostgreSQL has of that name. What it finds there stands last, and the row says “4 found”. If they were not read yet, the foot or the message says so and has “Read them too”, but only in the last two cases, otherwise it would stand below every filter. For “nothing else matches” your own schemas have to be read first, so their button comes first. One that your role may not look into is named if the text begins like its names, and without a button. The search in `⌘K` and `⌘P` follows the same three cases.
- **5,000 tables.** The rows of the source and the schema stay at the top while you scroll. So does the table while its columns and partitions pass, and the row of an extension while its contents do.
- **After a restart** every source is folded, because nothing connects by itself.

| Key or click | Does |
| --- | --- |
| `↑` `↓`, Home, End | Go through the rows |
| `→`, or the arrow | Unfolds. On a source this connects |
| `←` | Folds, then goes to the parent |
| Enter, double click | On a table, view or partition opens its rows. On a source goes to its last tab, or opens one. On Views, Partitions, an extension and the like folds or unfolds |
| Click | Selects, on a source as Enter |
| `⌘C` | Copies the name, with its schema and quotes where needed. On an extension its name alone |
| `⇧F10`†, right click | Menu |
| Letters | Filter. Esc clears it, a second Esc goes back to the tab |

Enter on a table whose unchanged tab is open brings that tab forward. If the tab lost its result in a restart, it runs again. Enter on a function or type does nothing until SCH-2.

**Screen reader.** A tree with levels: "orders, table, about 8.4 million rows, level 3, 12 of 41". Polite: "Reading public", "public, 41 tables", "4 found". At once: "billing could not be read". "No access" is part of the row. Names are always said in full. "System schemas, folded, level 2". "From the extension postgis, 782 objects, folded, level 3". Inside: "box, function, takes geometry, level 4, 6 of 782". A partition: "orders_2026_02, partition of orders, about 351 thousand rows, level 5, 2 of 24". Polite while filtering: "29 found, 27 of them from extensions".

## Sources in groups

Screens `schema-states` and `source-states`, feature SRC-8. A group is a name on a source, and a source has one or none. It only sorts the list. What Tandem asks before it runs something depends on the environment alone, so PROD stands on a source in the group "test" as well.

- **Order.** Sources without a group come first, in the order they were added, as today. Then the groups by name, upper and lower case alike, "test 2" before "test 10". Inside a group the sources stand in the order they were added. Nobody can change the order: whoever wants a group first puts a number before its name.
- **What gives way in 256 px: the indent.** A group is a heading with a line above it, and its sources stand as far left as without one. That is why sources without a group come first. Below the groups they would seem to belong to the last one.
- **Without groups** there is no heading and no line.
- **The row of a group** has an arrow, the name, and the number of its sources. A long name loses its middle, and its tooltip has all of it. While a table list scrolls, only source and schema stay at the top, not the group.
- **Folding.** A group stays as you left it, also after a restart. Unfolding one connects nothing. A source that you add or move unfolds its group.
- **Names.** "Prod" and "prod" are one group, and the spelling that exists stays. Renaming changes the spelling. Spaces at the ends go. An empty name keeps the old one.
- **Putting a source in, and taking it out.** In the form, field Group. In the tree with `⌘G` or the menu: a field with the names that exist, and "No group" at the top. A name that does not exist makes a group. With the mouse: drag the source to any row of a group, folded or not. Dropped among the sources without a group it has none. If there are none, a row "No group" stands at the top while you drag. Nothing is connected, closed or asked.
- **A group without sources does not exist.** When its last source leaves or is removed, its heading goes without a word.
- **Moving a source, Ungroup and putting two groups together** ask nothing, because no source is lost. The foot of the sidebar says what happened and offers Undo until the next change, or until Esc.
- **"Fold all others"** folds the other groups and is missing if there is only one.
- **A copy** of a source is in the same group. Sources move one at a time.
- **Sources of logs** have the same field after Label and stand in the same groups.
- **The list of sources above a tab** has the same order, with the names of the groups as headings. Nothing is folded there, and the arrow keys skip the headings. Every other list of sources to choose from is the same.
- **Filter.** Groups without a match go, the others are open and show no number. Clearing the filter folds them as they were. It looks at names of tables, views, functions and types, not at names of groups.
- **Sources this version cannot read** are one line below all groups, with a line above it. Their group is not shown. Renaming or ungrouping counts for them too, so that no old name comes back with a newer Tandem.

**A folded group speaks for its sources.** What one of them needs stands in place of the number. If several need something from you: the strongest mark and "2 need you". Removing and reading ask nothing of you, so they are not counted. The tooltip has a line for each: "prod-replica: connection lost". Unfolded, the group shows its number again and the source has the mark in the place of its icon. The key is then as dark as the name, and its tooltip says "Tandem waits for the password of prod-primary".

| Mark, strongest first | Word | When |
| --- | --- | --- |
| `!` in a circle, red | 1 lost | The connection is lost |
| `!` in a circle, red | 1 not read | Its schema could not be read |
| `!` in a triangle, amber | 1 gone | Google no longer lists it, and you applied that |
| Key, neutral | password | Tandem waits for its password |
| Ring, neutral | removing | It is being removed, and the keychain may be asking |
| Ring, neutral | reading | It connects or reads the schema |

| Key or click on a group | Does |
| --- | --- |
| Enter, click | Folds or unfolds |
| `→` `←` | Unfolds, folds. `←` on a folded source goes to its group |
| `⇧F6`† | Renames in its place, as in the menu. Not a double click, because a click folds. Enter keeps the name, Esc the old one |
| `⇧F10`†, right click | Menu |
| `⌘G`†, on a source | Chooses its group. Linux `Ctrl+G` |
| `⌘Z`, in the sidebar | Undoes the last move, Ungroup or joining, while the foot offers it |

**Screen reader.** "prod, group, 3 sources, folded, level 1", then what needs something: "prod-replica, connection lost". A source in a group is one level deeper for the ear, though not for the eye. Polite: "staging-primary is in prod now", "staging-primary has no group now", "test is no longer a group, its 2 sources stay". Trouble in a folded group is announced like any other. While renaming: "prod exists already, Enter puts both together".

## Sources that need something

Screen `source-states`, and `solo` Password needed.

- **Password.** Tandem asks when the source is used, and never at the start. First it tries the keychain, then `~/.pgpass`. The question covers the tab. If it came from the tree it covers the tab on top, or its place if none is open. The field has the focus. Keeping it in the keychain is the default; "Until you quit" never touches the disk.
- There is one question per source. Other tabs wait for it and say so. "Do not connect" answers for all of them.
- A wrong password is not stored. After a refusal the question stays, with the field selected.
- The password is never read aloud, and never stands in an error or a log.
- **A stored password** belongs to one source, one host, one port and one role. The field never holds it. It is empty and says "Stored. Type to replace it", so nothing shows how long it is. "Kept in the keychain" goes below the field where there is no room beside it. A screen reader says "Password, stored in the keychain, type to replace it". If it is only held for this session, the field says "Type to replace it", and beside it stands "Until you quit". Emptying the field brings the stored one back.
- **Forget the password** stands beside the field where there is room, else below it, and only while Tandem has one and nothing is typed. Pressing it changes nothing yet: the sentence says what Save will do, and "Keep the password" takes the place of the button, with the focus. It is a switch in one place: a second Enter takes back what the first one did. After Save the line is the same as for another host.
- **Another host, port or role** in the form: the stored password is not used any more, neither by Test nor by Save. The sentence below the field appears when you leave the changed field, or when you press Test or Save, and not while you type. It names whom the password was for. Changing it back before Save brings "Stored" back. Spaces at the ends do not count, nor does upper or lower case in the host. Another name for the same server counts as another server, because Tandem does not guess. Another label, group, environment, database, schema or certificate keeps the password.
- A password that you type is the new one for what stands in the form, and stays if you change the host again. One in a pasted URL counts as typed.
- **A label or host that newly reads as production** preselects Production, in a copy and in a change too, as long as nobody has touched the environment in this form. The line below it says why, as for a new source. Nothing moves a source away from Production by itself. Whoever chose another environment for a source that already read as production is not corrected when only its port changes.
- **Saving without typing one** is allowed and asks nothing. Tandem looks in `~/.pgpass`, then it asks when the source is used. If tabs are still connected, the line about the password comes first and "2 tabs still have a connection from before…" behind it.
- **If the keychain does not let go of the old password,** the source is saved all the same. That is safe: Tandem asks the keychain only if the source says that its password is there, and the new host and "no password" are written in one step. What stays is an unused entry, and the line says where to delete it. It takes the place of "Tandem has no password for billing-replica now". It also comes after "Forget the password", where the host stays, and if the keychain refuses a newer password. While the disk refuses the new host, the old password is still needed, so the line does not come before that is saved. It goes when you hide it, or when a password that you give later is stored, because that replaces the old one.
- **A copy** of a source has no password, also before anything in it is changed, because it is a source of its own. The original keeps its password.
- **Just added.** The form stays, so that the outcome of a test does not go, and nothing connects. Its next step is "Open a tab". It is not blue, because nobody has to take it, and the focus stays on the greyed "Save changes", so that a second Enter does not take it.
- **Leaving a form that is not saved.** `⌘W`, the × and a middle click ask, but only if something in the form is not as it was when it opened. An untouched form closes at once. What a pasted URL or “Found on this Mac” filled in counts, and so do a typed password and “Forget the password”. The form’s own button “Close without saving” says it already and asks nothing. The question covers the tab, and has no word about the environment, since no database is touched. Neither button is blue.
- **Quitting with such a form** brings it to the front and asks there, over the whole window, because the window is what goes. Several forms are one question that names them, the one in front first. “Keep editing” shows the form, the first one of several, and the focus goes back to the field that had it. It is a question of its own and no line in the one about tabs: nothing saves a form by itself, so waiting does not help.
- **Editing** closes no connection. Each tab opens a new one by itself with its next run, so nobody has to do anything. The button ends the old ones at once. One that still runs a statement ends after it. Before S7 everything only reads, so nothing asks. From S7 on an open transaction asks first. If the old session had settings or temporary tables, the next run says so, as in New session, settings lost.
- **Removing** takes the password out of the keychain first, then the source. Meanwhile its row says "removing", and nothing covers the window, because the keychain has its own question. If the keychain refuses, nothing is removed. The question then says what would stay behind and where to delete it. "Remove all but the password" appears only after such a refusal. If Tandem knows of no password there, the button says "Remove the source", and no account is named. If the disk refuses, the same question says so, with Try again and Keep it alone. By then the password may be deleted already, and the question says that too. It does not go back into the keychain by itself when there is room again: the last thing you said about it was that it may go.
- The line afterwards is the only place that still knows the name of the entry, so it stays until you hide it. On Linux it names the password app instead: "in Passwords and Keys".
- **Sources this version cannot read** are one row at the end of the list. The card names them with their environment, because both are stored apart from the rest. Nothing about them is changed unless you remove one. Their tabs keep the text and ask for another source.
- **Screen reader.** The question is announced with its title and text. A refusal at once. The row says "Warning, 2 sources cannot be used".

## From Google Cloud

Screens `google-cloud`, `google-again` and `google-states`, features GCP-1 to GCP-6, built with G1. Nothing here belongs to S2: until G1 the button “From Google Cloud…” is not in the form.

**One tab that grows.** Account and project on top, the list in the middle, role, password and group at the bottom with the one blue button. What is next appears inside the row it belongs to: first a line that says so, then the databases, or the reason why there are none. Nothing above a row moves when it changes, and top and bottom stay in view at 1240 × 680. It is a tab and not a window of its own, so you can look up a password in another tab meanwhile. Closing it adds nothing and forgets the password.

**Enter always goes to the next thing that is missing, and never further.** One project, two clusters and one password take: type “shop”, `↩`, Space on both, `↩`, the password, `↩`, `↩`.

| Where | `↩` does | Then the focus is |
| --- | --- | --- |
| Project | Takes the marked project, or the typed id | on the first row of the list |
| A row, something is ticked | Nothing is sent | in Password, or in Role if it is empty |
| Role or password | Signs in to the ticked instances | on the first row with databases and none ticked, otherwise on Add 3 sources |
| While signing in | Nothing. A second `↩` from habit does not add anything | |
| Add 3 sources | Adds them | on the first new source in the sidebar. The tab closes, unless something is left |

| Key or click in the list | Does |
| --- | --- |
| `↑` `↓`, Home, End | Go through the rows, also through the databases below an instance |
| Space, click on the tick | Ticks. On a cluster its read pool, or its primary if it has none. Again: unticks all of it |
| `⌘A` | Ticks every cluster and instance by the same rule, never a stopped one |
| `→` `←` | Go to the buttons of the row: how it is reached, the environment, the role. `↓` opens one |
| Letters | Go to the row of this name |
| `⌘W`, Esc in the list | `⌘W` closes. Esc does nothing, because typed work would be lost |

- **Project.** The field filters name and id at each letter, and sorts those you used last first. An id that is long enough and not in the list appears as the last line, “Use the id …”; while the list loads or is refused it is the first. Another project or account empties the list, the ticks and the password.
- **The list.** AlloyDB and Cloud SQL each have a heading with their own state, so a refusal stands below its own heading. What can only be read stands above its primary. A stopped instance has no tick.
- **A silent region of Cloud SQL.** gcloud leaves it out without a word, so Tandem never knows that something is missing. One line in `text-3` says so, without an icon, because nothing is known to be wrong. It is the last line of Cloud SQL, below the folded one, and directly below the heading if there is no instance. It comes with the list and goes only with it: while Cloud SQL is read again, and when it refuses or is switched off, since those have their own text. Ticking, signing in and adding do not take it away. “Nothing found” has it too, because there the doubt matters most. Look again has not, because there each of your instances is asked for by its name. AlloyDB does not need it: it names its silent regions.
- **Role and password** at the bottom hold for all ticked rows. “Other role…” gives one row its own two fields, and after signing in the row says “as linh_ro”. If the password is refused everywhere, the field at the bottom is red and the rows are quiet. If it is refused in one place, the fields appear there.
- **Databases.** A single one besides `postgres` is ticked already, with several none is. One that is a source already has no tick and says which. The line at the bottom names what will be added; more than three names become two “and 5 more”.
- **Names** are “checkout / orders”. In Cloud SQL the instance takes the place of the cluster. If the name exists, it gets a 2.
- **Environment.** The mark is a button once the row is ticked, with the reason beside it: “prod” in shop-prod, “staging” in the label env, or “you chose it”. `stag`, `test` and `dev` preselect Staging and Development in the same way. Without any hint it is Production, “no hint, so the careful one”.
- **How it is reached.** “Private, then public” until it was tried, then what answered. The menu has the other ways with what Tandem knows about them, and below them the certificate. A way chosen by hand is the only one tried.
- **AlloyDB’s certificate** is asked about once for all its rows, before any password is sent. The answer holds for this tab. Each row can still have its own in the menu.
- **Without an answer.** “or add it without looking” takes the name of a database. The row then counts in the button.
- **Afterwards** a strip says what was added and what was not, and the rows that were added can be ticked again for another database.

**Look again** is the same tab with what has changed on top. It starts from the menu of a source or group, the palette, and the page of a source that cannot be reached. A group with sources of two projects has two entries.

- One line for each instance, in this order: Now primary, Now read-only, New address, Gone. They are ticked, except an address you typed yourself. New instances follow with the list as above, unticked.
- **New** means that it was not there at the last look. What was there and is no source is one folded line, otherwise every look would offer again what you left out.
- The focus starts on the first line, not on the button, so an Enter from habit applies nothing. Ticking something new brings back role, password and group, and the button says both: “Apply 3 changes, add 1 source”.
- **Gone** needs a complete answer. Applied, the source has an amber triangle in the place of its icon, and selecting it says why in the foot of the sidebar. It works as before until you remove it.

**Screen reader.** The list is a tree with levels and ticks: “checkout-read, read pool, 2 nodes, in AlloyDB checkout, Production because of prod in shop-prod, ticked, level 2, 1 of 2”. A cluster with one of two ticked is “partly ticked”. The heading of Cloud SQL is read with the line below its list, and the arrows pass that line. Polite: “AlloyDB, 2 clusters”, “billing-db, 2 databases, 1 ticked”. At once: “catalog-main, no answer”. The blue button is read anew when its text changes, at most once in 2 seconds. In Look again: “New address, billing-db / billing, from 203.0.113.20 to 203.0.113.41, ticked”.

## BigQuery

Screens `bigquery`, `bigquery-form` and `bigquery-states`, features BQ-1 to BQ-11, built with B1.

**The number beside Run.** A statement is paid by what it reads, so the number stands where the hand goes. Three looks, one for each thing that Run can do:

| Look | Run | When |
| --- | --- | --- |
| Quiet, `text` and `text-2` | runs | Up to the first limit, or from the cache |
| Bold, and the button says “Run…” | asks | More than the first limit, or BigQuery cannot say |
| Bold with an amber triangle, and “Run…” | refuses | More than the second limit |

- Its place is 214 px wide, also while it is empty, and Run is as wide as “Run…”, so Cancel stays where it is. The longest text is “Reads at most 340 GiB, about $2.08”. In a pane below 760 px the place shrinks with its text and the money goes into the tooltip.
- With the next key the number goes at once. The ring comes only when a check is sent, and stays 1.5 to 3 s, because `bq` needs that to start. After a restart nothing is checked until you type or press Run, because nothing connects by itself.
- `⌘↩` without a number that fits waits for the check. Then it runs, asks or refuses. Pressing it again meanwhile does nothing.
- An error found by the check is underlined as after a run. Run then goes to the error and sends nothing.

**The question.** It has the number in its title and on its button. “Today so far” stands below the price, because 340 GiB means little alone and much beside 3.4 GiB. The line about `LIMIT` appears only if the statement has one, and what it suggests fits the table: fewer days for daily tables, the partition column for others. With a number that is “at most”, it says “It can be much less, because orders_mirror is clustered.” The focus is on “Do not run”. Agreeing holds for this text and this number; the next run of the same text asks again, unless the cache answers.

**Rows and stored rows never look alike.** A result fills the place below the editor and has the tabs Results and Raw. A preview has the tab Preview, a frame, a title that says what it is, and no row numbers, because stored rows have no order. After the first run Results and Raw come first, and Preview stays behind them as the last tab, where you can look up a column. The bar of a preview has no Export and no Filter.

**After a run** the results bar says “Billed 1.2 GiB”, before everything else at its right end. In a narrow pane it is the last to go. The status bar names the project that pays.

**Amber in a run** only where you may pay for something you do not get: no answer to Cancel, and a lost network. A cancelled run is neutral.

**Values.** A `TIMESTAMP` has all six digits of its fraction and looks as everywhere. Tandem reads the values from the log of `bq`. If a newer `bq` writes that log differently, rows still come, and each loss is named where it happens: the head of the column says “to the second”, and a cell says “1 of 2 fields is missing”. An empty ARRAY and NULL are both `[]`, in either case, and the tooltip says why.

**The tree.**

- Datasets are like schemas. Tables come by name, then views and the rest, each with its word at the right: view, materialized, external.
- Daily tables are one row with the number of days. First and last day are in the tooltip, and above the days when it is unfolded: at 256 px there is no room for both in the row. The days lose their front when they are cut, as partitions do.
- Rows and size are known only after a table was unfolded, so before that nothing stands at the right. “Needs a filter on created_at” stands above the columns.
- On a column, “partition” and “cluster 1” stand before the type, because the type is cut first. Fields of a STRUCT or ARRAY are one step further in. Deeper than that nothing moves in any further, and the tooltip has the whole path.
- `⌘C` on the row of daily tables copies the name with `*`, on a day its own name.

**The form.** BigQuery is one more button in the row Kind, from B1 on and not before. Left is what the source is, right what a run may read. “Refuse above” must be at least as much as “Ask above”. A price is never guessed: the field is empty at first, and empty means that no money appears anywhere.

**Agents.** Off is chosen and Draft is greyed with its reason below. Only here and on a source of logs is a mode greyed, because other sources have it. “Masked columns…” and “Hide my tabs and results” are not in the menu, and no word about agents stands above the rows.

| Key | Does |
| --- | --- |
| `⌘↩`, `⌘.` | Runs, cancels, as everywhere |
| `F2` | Goes to the error, also before a run |
| Tab after Run | Reaches the number and shows its tooltip |
| Enter on a table or a day | Opens its preview and runs nothing |
| `→` on “Show 100 more”, Enter | Shows them |

**Screen reader.** When typing pauses and the check is done, politely: “Reads 1.2 gibibytes”, “Reads 340 gibibytes, about 2 dollars 8, Run asks first”. At once: “Error in line 2”. Run is read with the number: “Run, reads 1.2 gibibytes”. The question is announced with its title, price and tables. The preview is a table called “Preview of events_20270101, not a result”. A run says “Running in BigQuery” once, then “7 rows, billed 1.2 gibibytes”. Nested values are read as their number of fields or elements, and the viewer has them whole.

## Google Cloud logs

Screens `first-logs`, `first-logs-source` and `first-logs-states`, features LOG-1, 2, 3, 5, 9, 10 and the time zone of APP-4, built with L1.

`logs` is the picture of the goal and stays. `log-tab`, `log-states` and `log-source` hold what comes after L1: histogram, filter from a field, trace, following, export, pivot, agents. Nothing of it is in the app before it works, also not greyed.

**The bar above the entries** says how many are loaded, how far back they go, and which times were asked for. “Load older” stands there, because a line below 1,000 entries is never seen. Nothing ever says how many Google has. Its place is the same for every moment of a run, and a message stands between the filter and this bar.

**Older than the filter.** The entries of the last run stay until the first entry of the next one arrives. Until then the bar says where they are from: “From before your change”, or after a refusal “From the run at 11:02”.

**Waiting, or over.** A bar with the blue line above it means that the run goes on, and its button is Cancel. Without that line it is over, and the button is Run again. Our own 40 requests are a wait: the run starts by itself. Google’s limit ends the run, and Run again then waits with a countdown.

**The list.**

- Four columns: time, severity, service, message. All others are in the details, and each can become a column between service and message. The message keeps 180 px. With less, the list scrolls sideways.
- A line with date and zone stands at the top and wherever the day changes. So the time needs no date, and the head no zone.
- Severity is a word of three letters: `DEF`, `DBG`, `INF`, `NTC`, `WRN`, `ERR`, `CRT`, `ALR`, `EMG`. Red from Error on, amber for Warning, grey for the rest. Its tooltip has the whole word.
- Without a message, the first fields stand there, with their names in grey. A line break is `↵`, and colour codes and signs that turn the direction of writing stand as their number, as in the grid.
- In a column a dash means that the entry has no such field, `null` is grey italic, and an empty text is the dashed `empty`. The `×` of a column appears with the mouse or the focus. In a column of numbers it stands before the name, so that nothing moves.

**An entry, unfolded.** Above its fields stands what one can do with the whole entry, beside a field what one can do with that field. Times there are as Google sent them, in UTC with a `Z`. A text of several lines keeps them, with a line at its left. Nothing copies a command that reads logs; only the login command can be copied.

**The range.** The button always has the zone: “Last 1 hour, UTC+7”, “10:00 to 10:13, UTC+7”. Over midnight it has both days: “31 Dec, 23:50 to 1 Jan, 00:20, UTC+7”. If the clock changed in between, each end has its own zone: “27 Mar, 23:00, UTC+1 to 28 Mar, 04:00, UTC+2”. Below each field the picker says the full date that it understood. Choosing runs nothing.

**The zone.** One for the whole app, UTC at first, and remembered. The mockups show UTC+7 chosen. Switching writes every moment anew and asks Google nothing. Settings has the same choice.

**The source.**

- Kind is the first row of the form: PostgreSQL or Google Cloud logs. “From Google Cloud…” finds databases, so it stands beside PostgreSQL only. Changing the kind keeps label, group and environment.
- Account and project are the parts of [From Google Cloud](#from-google-cloud). Nobody types a project, but a whole id works in the field of the list.
- Off is chosen for agents. Draft is greyed, with the reason below. No Read and no masking, because nothing of it exists yet.
- In the sidebar the source has no arrow, because there is nothing to unfold. Enter or `⌘T` opens a tab.

| Key | Does |
| --- | --- |
| `⌘↩`, `⌘.` | Runs, cancels, as everywhere |
| `F2` | Goes to the error or to the open bracket |
| `↑`, `↓` | Go through the entries, and through the fields of one that is unfolded. They skip the line of a day |
| `→`, `←` | Unfold and fold an entry or a field |
| `⌘C` | On an entry the entry as JSON, on a field its value. The hint stands on the button that it means |
| Tab | From the entry to its buttons, from a field to “Show as column” and “Copy” |
| `↓`, `↩` in an empty tab | Goes to the examples, writes one. With the first letter typed they go |
| Tab, `↩` in the status bar | Opens the choice of the zone |

**Screen reader.** An entry: “10:12:07, error, checkout-api, capture failed: lock timeout on payments, folded, 8 of 1,000 loaded”. The line of a day is a heading. Polite: “400 entries”, grouped to one every 5 seconds, then “1,000 entries, back to 10:04:31”, “Google has sent nothing for 60 seconds”, “Your run starts in 23 seconds” once and not every second. At once: “Google refused the filter in line 2”, “Older entries could not be loaded”.

## The first agent, S3

Screens `first-agent` and `first-agent-states`. In S3 an agent reads what you look at. It writes nothing and runs nothing.

**What is not there.** No later mode, also not greyed or locked. No agent role, no allowed function, no "Send to agent", Follow, Activity panel, who-marks on tabs, or view of the audit log. The screens `agents`, `agent-setup` and `masking` show those and are for S5 and later. Taken from them as they are: No call after 2 minutes, Server switched off, Port taken, Port changed, Unmask a false hit, Add a column.

**Off and Draft.**

- **Every source starts at Off,** also a new one, a copy, and all that existed before the first agent. Connecting an agent shows it nothing.
- Draft says what it does now: "See your tabs and results, run nothing". With S4 it becomes "Writes SQL in tabs. You press Run."
- On production Draft asks, once for each source. Elsewhere it holds at once. If a source is relabelled as production, its mode goes back to Off.
- Going to Off never asks and holds from the next call. "masked for agents" and the word above the rows go too.
- "Hide my tabs and results" leaves only the schema. It gets the name "Agents see only what I send them" when sending exists (S10).
- The question says what the server's log keeps, if the role may not switch that off. `first-agent-states` Statements stay in the server’s log has the way out.

**Above the rows** one word says what agents get of this result, and its card says why. With Off it is not there. It is green while something can leave, grey when nothing does.

- A result from before the mode was set is not shared until you run it again.
- What Tandem cannot follow is masked. If that is a part, only the columns made from it.
- The card lists at most 8 columns, masked ones first.
- Under it stands what is replaced in every column, whatever its name is, because "as you see them" alone is not so.
- Rows that stay from an earlier run, below the error of the newest one, are not shared either.

**Masked columns.** Each has its reason and its own "Unmask…", copies too. Unmasking a copy leaves the original masked. Unmasking an original lists the copies that go with it. The question does not promise real values: an email address in an unmasked column still leaves as `[masked:email]`. A copy stays masked and is not in that list if it also has a reason of its own, such as its name or a mask set by hand, or if it is made from another masked column too. What was unmasked since the list was read counts as open. While the columns are read again, or after that has failed, the question says that a copy can be missing in it and opens too. Before they were read for the first time nothing can be unmasked, and the page says why. To mask one is always possible. A new table never interrupts: names that look sensitive are masked at once, the other columns wait as a line in the list and as "1 new table" in the menu. Without a list of columns that was read, agents get nothing from the source.

**Connecting.**

- An agent exists once its command was copied. Leaving the page before that leaves nothing behind.
- The full token is copied once, by you. Afterwards the button is "Make a new token", also after 2 minutes without a call.
- A revoked token, an old one and a wrong one are the same to Tandem. It says "a token that Tandem does not know" and never guesses whose it was.
- One folder has one agent, because the server is always called `tandem` there. The page says that the next one takes its place. Two terminals with one token cannot be told apart. The page says so and does not pretend to notice.

**Stopping.** Pause is in the title bar from the first connected agent on and stays on after a restart. Off, Revoke and the switch of the server work as well. None of them touches your own work.

**Last calls** on the page of an agent are the last 50 entries of its audit log, in plain words: what it asked, and what it got or why not. Never a value. Several equal calls are one line. They follow you into Activity with S4.

**Keys and screen reader.** The state in the title bar, the word above the rows and every row of the menu are reached with Tab and arrow keys. Esc closes the card and returns to the rows. The card is read as "What agents get: 34 rows, 1 of 8 columns masked". "Agents stopped" is announced at once, calls are not announced.

## Type

System font for the interface, system monospace for code and data. Sizes: 11, 12, 13, 15, 20. Two weights: 400 and 600. Headings and blue buttons are 600. Some headings in the mockups are bolder, because a browser draws them so; that is not meant.

- Ligatures are off wherever something was typed or came from a server: editor, grid, logs, fields, names in the tree and accounts, in both fonts. `>=`, `<>`, `->` and `//` must look like what they are.
- Line height is 1.65 in the editor and at least 1.5 in rows, which leaves room for Ễ, Ặ and Ộ at 24 px. `foundations` has the test string. The images were rendered with Inter and JetBrains Mono, so SF Pro and SF Mono still need checking on a Mac.
- Numbers are tabular and right-aligned.

## Editor, grid and logs

- A thin bracket beside the line numbers shows which statement `⌘↩` will run. Other statements are not dimmed, so their text keeps its contrast.
- When the text is newer than the result, the results bar says so.
- NULL is grey italic, an empty string is a dashed `empty` label, whitespace is shown as dots on a grey patch. The word NULL as data is plain text.
- Whatever else nobody would see stands on the same grey patch: a tab as `→`, a line break as `↵`, a no-break space as `␣`, an accent that is a character of its own as `◌̂`, and all others as their number, such as `U+200B`. Single spaces between words stay as they are. The same holds for the names of columns.
- So does a sign that passes for one of `- , . : '`, such as U+2212 in front of a number. Dashes and curly quotes of ordinary writing stay as they are.
- Some values look the same and are not, and nothing says so: letters and digits of two alphabets, other signs that look alike, an accent that stands twice on its letter, numbers in another order beside Hebrew or Arabic, and characters for which the computer has no font.
- A value that the computer cannot draw whole is a dashed `cannot be drawn` label on the grey patch. No part of it stands there as if it were all.
- A value that does not fit ends with `…` on that patch, never in the middle of a letter. `⌥→`, `⌥←` and `⌥↓` widen, narrow and fit the column of the active cell, and so does its edge with the mouse.
- No number is grouped: `1290000`, because what stands there is what the server sent. Our own counts and sums are, such as 8,412,077 rows.
- A `timestamptz` is shown in the zone of the app, with the offset of its own day, such as `+07`. In UTC it is `+00`. What is copied stays as the server sent it.
- There is one results bar, above the rows, with at most one button. "Load more" stands there, because a line below the rows would be 500 rows away or more.
- A run stops after 500 rows, and "Load more" brings 500 more. **With S6** the button gets an arrow for more at a time, drawn in `run-states` Choosing a number. Choosing one loads that many at once and keeps the number for this tab, also after a restart. The button then names it: "Load 10,000 more". A typed number may have commas, dots or spaces between its digits. `↓` on the button opens the choices. A screen reader hears "Rows at a time, for this tab, 500, menu". The number for new tabs is in Settings, "Rows at a time". Before S6 the arrow is nowhere.
- While a statement runs, a whole line of 2 px stands above its place. It never shows a share, because nobody knows how much is left.
- Masked columns say "masked for agents" in the header, and "sent to agent" where you allowed it. You always see full values.
- Notes put a small corner on the cell in the colour of whoever wrote them.
- The results bar states the scope: "Filter and sort apply to loaded rows".
- The value viewer and the row viewer are one side panel. The grid scrolls so that the active cell stays visible beside it.
- Changed rows say new, edited, deleted or conflict where the row number was.
- The histogram is titled with the number of loaded entries and "not the full count in Cloud Logging". Its red and amber have their own tokens (`error-mark`, `warning-mark`), because the text versions are too close for people with deuteranopia.
- Actions for a JSON field appear on hover and on keyboard focus. The pivot rule's name is the button text.
- New log entries wait behind "12 new entries" in the header of the list while you are scrolled away.
- A tab opened from elsewhere says "Opened from", with a link back.

## Keyboard

`settings` Shortcuts has the list for both keymaps. Everything else is in the palette and reachable with Tab and arrow keys. These keys are also drawn:

| Action | macOS |
| --- | --- |
| Accept a suggestion | `⌃⌘Y` |
| Reject a suggestion or approval, roll back | `⌃⌘N` |
| Run an approved write | `⌃⌘R` |
| Commit | `⌃⌘K` |
| Send to agent, pause agents | `⌘⇧A`, `⌘⇧.` |
| Go to the error, short card of a name | `F2`, `F1` |
| Columns | `⌘F12` |
| First action of a cell's menu, add a note | `⌥↩`, `⌥⌘N` |
| Hide the agent panel | `⌘2` |
| Tabs, split, schema tree | Their own sections above |

The approval keys use `⌃⌘` because `⌘⇧R`, `⌘⇧K` and `⌘⇧N` have other meanings in the DataGrip keymap, and habit must never run or commit a write. The DataGrip keys are from memory; jetbrains.com could not be reached. Check them in DataGrip before Phase 1 ends.

## Accessibility

- `build.mjs` checks 136 pairs: 4.5:1 for text and 3:1 for control outlines, bars and chart series, in both themes. Four more checks see that a card stands out from the veil, by its surface or its edge. Chart series stand on `canvas` only.
- The focus ring is a solid line of 1 px in blue with 2 px at half strength around it, as GPUI Kit draws it. The mockups draw 2 px solid. The solid line alone has its 3:1. It appears with the first key and not after a click. Every hover action is also reachable by keyboard.
- A tab comes back with the focus where it was, in the text or in the rows. Otherwise the next key would change the statement.
- **What goes while it has the focus gives it to something on which Enter and Space do nothing,** because the next key can be a second Enter for what was there. Never to a button, to a row that acts, or to a text:
  - a list in which no row is chosen. The first arrow or page key chooses the row that stands there, and then the keys are for it again;
  - the results, if the keys were there before;
  - otherwise the frame around it: of the tab, the form, the row of a source, the question. Tab goes on from there. In a tab with SQL the first arrow key goes into the text. Every frame has a name for a screen reader.
  - Where nobody has thought of it, the nearest frame around it takes it. Without a focus no shortcut works.
- **A button that comes back stays,** such as “Try again” while it works. It is greyed, keeps the focus, and Tab goes on from it. So does a button that has nothing more to do, such as “Save” after saving.
- **What was only opened over something gives the focus back to where it was:** a menu, the list of tabs, the field for the name of a tab, a question after its safe answer. The question for a password gives it back to the text in which somebody has run something. A new question starts on its safe answer.
- **Whoever opens a tab goes into it,** and with `⌘W` into the next one. After a button that closes a form, one is beside the text.
- In a list, the arrow keys scroll to where they go.
- Screen readers get the agent's activity as polite announcements, grouped to at most one every 5 seconds. Approval requests are announced at once.
- Dragging over the histogram has no keyboard version. The time picker gives the same result.
- Not verified yet: VoiceOver with the GPUI grid and editor, and keyboard use of these screens. The mockups are static.

## What GPUI Kit 1.2.0 supports, from its source

Details are in `knowledge/facts/gpui-kit.md`.

| Design element | Support |
| --- | --- |
| Gutter marks, changed-text tint, error underline | Gutter, text and range decorations exist |
| Large grid, pinned and movable columns | `DataTable` virtualises rows and columns and sets table roles |
| Agent edit as one undo step | `replace_ranges` does this |
| Agent edit during Telex or VNI composition | **Unsafe.** `replace_ranges` ends the composition in progress. Check `is_composing()` first and hold the edit back. |
| Suggestion box between lines | The editor reserves empty rows, and the box is drawn on them. Tried in a real window. The box has a fixed number of text rows as its height. Never lay it over text. |
| Undo of an agent edit after you typed more | Not built in. The undo stack is linear. |

## Open

What the user still has to decide is in `knowledge/README.md`, "Waiting for the user". The mockups show the defaults listed there: an agent without its own role reads as you, with a warning, and every use of a masked column in an expression is asked about.

| Not drawn | Use instead |
| --- | --- |
| Confirmation of "Delete all history…" | The pattern of `activity-notes` Delete old audit entries |
| Renaming a saved query in place | As renaming a tab, in `tab-states` |
| Export of a write's result | As `export` Choose, with All rows off, because it would run the write again |
| Raw for logs, and Raw and History for BigQuery | The parts of `grid-tools` Raw and of `history` |
| Column summary of a log field | As that of a column, in `working-together` |
| GCP-7, GCP-8, BQ-12, BQ-13 | Nothing yet. They belong to the steps G2 and B2 |
| Several carets in the editor | As the editor of GPUI Kit draws them |
| History and Saved in the sidebar, when the tree is longer than the window, as always at 680 px | The tree scrolls by itself. Both headings stay at the bottom, folded |
| Where a trusted SSH host key is forgotten | A line in the source form, beside the SSH settings |
