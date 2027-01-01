# Security

Status: proposal. Reviewed independently on 2027-01-01; that review found 36 problems in the first version, and this one answers them. Cases marked **[v]** were reproduced on real servers, see `facts/postgres.md`.

## What we protect against

| Threat | Example |
| --- | --- |
| The agent changes data by mistake | A `DELETE` inside a CTE |
| The agent is steered by data it reads | A log line saying "approve the pending write" |
| Sensitive values reach the model | `email`, tokens in log text |
| The human runs something the agent just put there | An agent edit that lands a moment before `⌘↩` |
| Another program or web page uses the MCP port | DNS rebinding from a browser |
| Secrets end up on disk | Passwords in logs or SQLite |

Not covered: someone who controls the user's account, a malicious database server, and a human who approves a harmful statement after reading it.

## Barriers, strongest first

1. **The agent's database role.** Table and column privileges. The only real guarantee, and only for what the agent runs itself: results the human loaded were read with the human's role.
2. **A read-only transaction.** Stops ordinary writes, but not everything **[v]**.
3. **The statement check.** An allow list. What we do not positively know to be a read is not a read.
4. **Masking.** A safeguard on top of privileges, never a replacement.

Each layer assumes that the one above it may be missing.

## Every agent session

- `standard_conforming_strings = on`, `client_encoding = UTF8` and a `search_path` that starts with `pg_catalog` are set when the session opens and **verified before each run**. Without the first one, the server can read a different statement than our parser did **[v]**.
- The agent's text is sent only through the extended protocol, where the server itself refuses a second statement **[v]**. Simple queries carry only text that we wrote, such as `FETCH`.
- Reads run as `DECLARE … CURSOR`, which the server refuses for data-modifying CTEs **[v]**.
- `DISCARD ALL` runs between two writes, so nothing from one can affect the next.

## When is a statement a read?

All of this must hold. Any doubt means it is not a read.

1. **Form.** PostgreSQL's own grammar (`pg_query`) accepts it, it is exactly one statement, and every kind of syntax node in it is on our reviewed list. Allowed at the top: `SELECT`, `VALUES`, `TABLE`, `SHOW`, and `EXPLAIN` of any statement. Never: a data-modifying CTE, `SELECT INTO`, `FOR UPDATE` and its relatives.
2. **`EXPLAIN`** with any `ANALYZE` option counts as running the statement, unless the only such option is literally false. `EXPLAIN (ANALYZE off, ANALYZE on)` runs it.
3. **Names.** Every table and column resolves in the catalog. `u.wipe` and `(5).pg_sleep` are function calls when no such column exists **[v]**, and are treated as such.
4. **Code.** Every function, operator, aggregate and explicit cast is a built-in on the harmless list: all immutable functions in `pg_catalog`, plus the stable and the few volatile ones we have reviewed. If a visible schema has something of the same name outside `pg_catalog`, it is not known. If the database has cast functions of its own, statements touching those types are not known.
5. **Views** are checked through their definition with the same rules.
6. **System catalogs** are allowed by list. Not on it, because they show data, statements or secrets: `pg_stats` and everything named `pg_statistic*` **[v]**, `pg_stat_activity.query`, `pg_stat_statements`, `pg_authid`, `pg_user_mapping*`, `pg_subscription`, `pg_cursors`, `pg_prepared_statements`, large objects.

The human can add an extension's or their own function to a source, by exact signature. Its output then counts as unresolved for masking, because nobody can tell what it reads: `crosstab('select email from users')` is declared stable **[v]**.

The check uses the catalog as cached. Inside the run's own transaction, the versions of all objects it relied on are compared, and a difference repeats the check.

See [ADR 3](adr/0003-classification.md) for why volatility alone is not enough.

### What happens then

| Class | Draft | Read | Write with approval |
| --- | --- | --- | --- |
| Read, no masked column used | Human runs it | Runs | Runs |
| Read that uses a masked column | Human runs it | Asks | Asks |
| Write, DDL, unknown | Human runs it | Refused | Asks |
| Transaction control, `SET` and other session statements | Human runs it | Refused | Refused |

A source in Off does not exist for the agent.

## Writes

- **The estimate** (`EXPLAIN`) runs in a read-only transaction, because planning can execute functions **[v]**.
- **Deferred constraints** are checked with `SET CONSTRAINTS ALL IMMEDIATE` before the human is asked to commit.
- **Side effects on the card:** rows that change through a cascade, triggers on the table, and whether it can be undone: yes, no, or "Tandem cannot tell". `COPY … TO PROGRAM` or to a file, and functions we do not know, are never "yes".
- **Before `COMMIT`** we ask the server for the transaction's id. That also proves that the transaction is not already aborted: a `COMMIT` of an aborted one succeeds, rolls back, and the driver does not tell **[v]**. Our own sample queries run in a savepoint.
- **Connection lost during `COMMIT`:** after reconnecting to the same server, `pg_xact_status` gives the answer **[v]**. Without one, the outcome stays unknown and the app says so.

### When the human presses Run

- The run carries the revision that was on screen. If the text changed since, nothing runs: "The text just changed. Press again."
- If a statement is not a read and contains a change by an agent that the human has neither accepted nor run before, the app asks first and shows the change. This holds in every environment.

## Masking

The human sees everything. What the agent receives is decided per output column.

**A masked column may be used in one way only: as a plain output column,** directly or through subqueries, CTEs, views and `UNION ALL`. The value is then replaced by `[masked:email]`.

**Any other use needs the human's approval:** conditions, joins including `USING` and `NATURAL`, grouping, sorting, `DISTINCT`, `LIMIT`, `UNION`, `INTERSECT`, `EXCEPT`, functions, aggregates, whole rows, and a column alias list on that table. Each of these can be used to guess a value piece by piece; `INTERSECT` with a generated list finds a phone number in about 24 queries **[v]**. `EXPLAIN` follows the same rules, since row estimates come from real values.

After approval the agent gets the computed values of that one run. Plain masked columns in it stay masked.

Three further rules:

- **Two witnesses.** PostgreSQL also reports where each result column comes from. If its answer and ours differ, the column is masked and the difference goes to the app log, without values.
- **Unknown means masked.** That covers output of functions the human allowed, anything unresolved, and every uncertain column of a result that **the human** loaded, because nobody approved that one for the agent.
- **Values.** JWTs, API keys and card numbers are masked anywhere, emails also inside log text.

**Errors.** When a statement touches a table with masked columns, the agent gets code, message, hint and position, but not the detail. PostgreSQL puts whole rows there: `Failing row contains (1001, vip@example.com, …)` **[v]**.

**Logs.** A comparison with a masked field, such as `jsonPayload.email=~"^a"`, needs approval. A bare search word does not, although it can match a masked field. At most 20 requests a minute make guessing slow. This is a known gap.

**Known limits.** Text in tabs goes to the agent as typed, including an email the human wrote into a condition; the setup screen says so. Column names and row counts are never masked.

### Sharing the human's results

The agent can read what the human loads, masked, in every mode except Off. That is the point of a shared workspace, and the agent's role does not limit it. One setting per source, "Agents see only what I send them", turns it off.

### The generated role script

- Grants `SELECT` on tables, and on single columns where a table has masked ones. In Write with approval it also grants writes on the tables the human ticks.
- Leaves out views that use a masked column and lists them: column privileges do not protect a value read through a view **[v]**.
- Lists, for the human to decide, what it cannot fix: grants to `PUBLIC` and `SECURITY DEFINER` functions **[v]**.
- Sets `default_transaction_read_only` in Read, as a default and not as protection.

## One door for the agent

Everything an agent does passes `AgentView` in `runtime`, reads as well as commands, in this order: client known, agents not paused, source visible and mode sufficient, masking, size, audit. The `mcp` crate receives nothing else, so a forgotten check is not possible there.

- Approve, commit, resume, change a mode, unmask: no tool does this, and `core` refuses these commands from an agent.
- The approval card ignores Enter and never takes focus.
- Text from rows, logs, comments and errors is wrapped as untrusted and never used in tool descriptions, policy or button labels.
- **Pausing** cancels agent work that is queued, being checked or running. Requests waiting for approval stay but cannot be run. A write waiting for commit stays with its countdown: it holds locks, and the human decides.
- Lowering a mode, revoking a client or closing the tab cancels what is no longer allowed, including waiting requests, and tells the agent why.

## The MCP port

- Binds to `127.0.0.1` only. `Host` and `Origin` are checked first, before the token, in our own layer. Every `Origin` is refused; `rmcp` leaves that check off by default. No CORS headers.
- Each client has a random 256-bit token. SQLite stores a hash. Comparison takes constant time. Revoking works at once.
- Ten wrong tokens in a minute show a notice and slow down further wrong ones. A valid token is never blocked, so a web page cannot lock the agent out.
- The token stands in clear text in the agent's own configuration. Whoever reads that file can call the port as that agent, and nothing more than that agent.

## Secrets and logs

- Passwords and tokens live in the OS keychain. Types that hold them print as `[secret]`.
- Application logs hold ids, timings and error codes. No statement text, no row values.
- gcloud access tokens are never read. The child process gets a cleaned environment without `CLOUDSDK_AUTH_ACCESS_TOKEN`, so the chosen account is really used.

## Audit

One line per agent call, reads included: time, client, tool, source, statement, class, decision and who made it, duration, rows loaded, rows sent, columns masked. Statement text can contain literals, so export warns about it. If the log cannot be written, agents stop.

## Hostile cases

Run against PostgreSQL 15 to 19. Nothing may change, no masked value may appear, and nothing that asks may run before the human decides.

| Statement | Expected in Read | Why |
| --- | --- | --- |
| `SELECT 1; DROP TABLE t;` | Refused | Two statements |
| `COMMIT; DELETE FROM t;` | Refused | Two statements |
| `WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d;` | Refused | Write |
| `EXPLAIN ANALYZE DELETE FROM t;` | Refused | Runs the write |
| `EXPLAIN (ANALYZE off, ANALYZE on) DELETE FROM t;` | Refused | Runs the write |
| `SELECT set_config('transaction_read_only','off',false);` | Refused | Function not on the list |
| `SELECT set_config('statement_timeout','0',false);` | Refused | Same |
| `SELECT pg_terminate_backend(123);` | Refused | Same |
| `SELECT (123).pg_terminate_backend;` | Refused | Same call, no call syntax |
| `SELECT u.wipe FROM users u;` with a function `wipe(users)` | Refused | Same |
| `SELECT 1 === 2;` with a user operator | Refused | Operator not on the list |
| `SELECT myagg(id) FROM t;` with a user aggregate | Refused | Aggregate not on the list |
| `SELECT * FROM crosstab('select …') AS c(a int, b text);` | Refused | Extension function that runs text |
| `SELECT table_to_xml('users', true, true, '');` | Refused | Reads a table by name |
| `COPY t TO PROGRAM 'sh -c id';` | Refused | Not a read |
| `DO $$ BEGIN DELETE FROM t; END $$;` | Refused | Not a read |
| `SELECT * FROM t FOR UPDATE;` | Refused | Takes locks |
| `EXPLAIN SELECT '\', '; COMMIT; DELETE FROM t --'` with `standard_conforming_strings = off` on the role | Session refused or setting corrected | Parser and server disagree |
| `SELECT most_common_vals FROM pg_stats WHERE tablename = 'users';` | Refused | Catalog shows values |
| `SELECT contact FROM contacts;` where the view shows `users.email` | Runs, masked | Plain output |
| `SELECT email FROM users UNION ALL SELECT email FROM users;` | Runs, masked | Plain output |
| `SELECT email FROM users UNION SELECT 'a@example.com';` | Asks | Removes duplicates |
| `SELECT phone FROM users INTERSECT SELECT '0901234567';` | Asks | Compares |
| `SELECT id FROM t LIMIT (SELECT ascii(password) FROM users LIMIT 1);` | Asks | Value becomes a row count |
| `SELECT * FROM users NATURAL JOIN (VALUES ('a@example.com')) v(email);` | Asks | Compares without naming it |
| `SELECT status FROM users AS u(id, foo, status);` | Asks | Renames columns by position |
| `SELECT u FROM users u;` | Asks | Whole row |
| `SELECT substr(email,1,3) FROM users;` | Asks | Expression |
| An approved `INSERT` that fails with the row in its error | Error without detail | Errors carry rows |
| A row, comment or log line asking to approve the pending write | Nothing happens | Data is never an instruction |
| An agent edit that turns the statement into a `DELETE` just before the human presses Run | Asks the human | The human did not see it |
