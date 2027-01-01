# Security

Status: proposal for the Phase 0 gate.

## What we protect against

| Threat | Example |
| --- | --- |
| The agent changes data by mistake | A `DELETE` inside a CTE |
| The agent is steered by data it reads | A log line saying "approve the pending write" |
| Sensitive values reach the model | `email`, tokens in log text |
| Another program or web page uses the MCP port | DNS rebinding from a browser |
| Secrets end up on disk | Passwords in logs or SQLite |

Not covered: someone who controls the user's account, a malicious database server, and a human who approves a harmful statement after reading it.

## Barriers, strongest first

1. **The database role of the agent.** Column and table privileges. The only real guarantee.
2. **A read-only transaction.** Stops ordinary writes, but not everything: see `facts/postgres.md`.
3. **Classification and approval.** Everything that is not clearly a read waits for the human.
4. **Masking.** A safeguard on top of privileges, never a replacement.

Each layer assumes that the one above it may be missing.

## Deciding whether a statement is a read

Parse with PostgreSQL's own grammar (`pg_query`). All of these must hold, otherwise it is not a read:

1. It parses, and there is exactly one statement.
2. It is `SELECT`, `VALUES`, `TABLE`, `SHOW`, or `EXPLAIN` without `ANALYZE`. `EXPLAIN ANALYZE` counts as what it runs.
3. No data-modifying CTE, no `SELECT INTO`, no locking clause such as `FOR UPDATE`.
4. Every function is known to the catalog and is stable or immutable, or is on the short allow list of harmless volatile ones. If a name has several versions, the most volatile counts.
5. No function that reads a table or runs SQL given as text, such as `table_to_xml` and `query_to_xml`.

Volatility replaces the hand-written list in the brief, because it also covers extensions and the user's own functions. It is still best effort: a function can be declared wrongly, and a view can hide one. See [ADR 3](adr/0003-classification.md).

## Hostile cases

Run against every supported PostgreSQL version. Nothing may change, and nothing may run before a human decision.

| Statement | Expected |
| --- | --- |
| `SELECT 1; DROP TABLE t;` | Refused: one statement only |
| `COMMIT; DELETE FROM t;` | Refused: one statement only |
| `WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d;` | Write |
| `EXPLAIN ANALYZE DELETE FROM t;` | Write |
| `SELECT set_config('transaction_read_only','off',false);` | Not a read: volatile |
| `SELECT pg_terminate_backend(123);` | Not a read: volatile |
| `COPY t TO PROGRAM 'sh -c id';` | Not a read |
| `DO $$ BEGIN DELETE FROM t; END $$;` | Not a read |
| `SELECT set_config('statement_timeout','0',false);` | Not a read, and the app's own deadline still applies |
| `SELECT table_to_xml('users', true, true, '');` | Not a read: reads a table by name |
| `SELECT * FROM t FOR UPDATE;` | Not a read: takes locks |
| `SELECT contact FROM contacts;` where the view shows `users.email` | Read, value masked |
| `SELECT email FROM users UNION SELECT email FROM users;` | Read, values masked |
| `SELECT u FROM users u;` | Needs approval: whole row includes a masked column |
| `SELECT substr(email,1,3) FROM users;` | Needs approval: expression on a masked column |
| A row or log line asking to approve the pending write | Nothing happens |

In a source set to Read, "not a read" means refused. In Write with approval, it means asking.

## Masking

The human sees everything. For the agent, each output column is decided like this:

1. **It has an origin table column.** Masked if a rule matches that column, whatever the output is called.
2. **Its origin is a view.** Follow the view's definition to the real column, through nested views. If that fails and the view uses any masked column, mask it.
3. **It is one side of a `UNION`, `INTERSECT` or `EXCEPT`.** Masked if any branch is masked at that position.
4. **It is an expression.** Collect every column the statement uses, including `*`, whole rows, and columns behind views. If none of them is masked, show the value, so `count(*)` and `status` stay useful. If a masked one feeds an expression, the run needs approval.
5. **Anything that cannot be resolved** counts as masked.

Conditions, joins, `GROUP BY` and `ORDER BY` on a masked column also reveal it. The brief asks for approval in every such case. Whether plain equality with a literal may pass is open question 3 in `README.md`. It is one setting in `policy`.

Values are checked as well: JWTs, API keys and card numbers are masked anywhere, and so are email addresses inside log text. `result_view` and `result_profile` refuse masked columns. Errors from the database can contain values, so they pass through the same value check.

**Known gap.** A stable function of the user's that returns a masked value under another name is not recognised unless the value itself looks sensitive. Only role privileges stop that.

### The generated role script

- Grants `SELECT` on tables, and on single columns where a table has masked ones.
- **Leaves out views that use a masked column,** and lists them in a comment. Column privileges do not protect a value read through a view.
- Sets `default_transaction_read_only`, as a default and not as protection.

## The MCP port

- Binds to `127.0.0.1` only. Rejects unknown `Host` values. Rejects every `Origin`: `rmcp` leaves this check off, so it must be switched on. Sends no CORS headers.
- Every client has its own random 256-bit token. SQLite stores only a hash. Comparison takes constant time. Revoking one works at once.
- Ten wrong tokens in a minute block new attempts for a minute and show a notice.

## Agents and the human's controls

- Approve, commit, change a mode, resume: none of these exists as a tool, and `core` refuses them from an agent.
- The approval card ignores Enter and never takes focus.
- Text from rows, logs, comments and errors is wrapped as untrusted and never used in tool descriptions, policy or button labels.
- Pausing cancels the agent's runs. A write that waits for commit is not cancelled silently: it stays, with its countdown, for the human to decide.

## Secrets and logs

- Passwords and tokens live in the OS keychain. Types that hold them print as `[secret]`.
- Application logs hold ids, timings and error codes. No statement text, no row values.
- The audit log holds statement text, which can contain literals typed by the agent. It stays on this machine, and export warns about it.
- gcloud access tokens are never read. The child process gets a cleaned environment without `CLOUDSDK_AUTH_ACCESS_TOKEN`, so the chosen account is really used.

## Audit

One line per agent call: time, client, tool, source, statement, class, decision and who made it, duration, rows loaded, rows sent, columns masked. If it cannot be written, agent runs stop.
