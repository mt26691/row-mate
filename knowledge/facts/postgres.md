# PostgreSQL facts

Tested on 2027-01-01. Facts marked **tested** ran on PostgreSQL 16.16; facts marked **tested, all** ran on 15.20, 16.16, 17.12, 18.7 and 19.0 with the same result. Supported versions are 15 to 19; version 14 ended on 2026-11-12 and 19 came out on 2026-11-19. `tokio-postgres` 0.7.19, `pg_query` 18.1.0.

## Reading rows

- A server-side cursor turns off parallel query and was two to three times slower on a large aggregate. Numbers in ADR 5. (tested, all)
- With `simple_query_raw`, not reading the stream makes the server wait (`ClientWrite`) and our memory stays flat. Reading goes on later without a gap. A cancel ends it in under 20 ms, and the session is usable again. (tested, all)
- `PREPARE p(unknown) AS …` and `EXECUTE p('8841')` as simple queries give text rows with parameters, also for `UPDATE … RETURNING`, and keep parallel query. (tested, all)
- The simple protocol runs two statements in one text. The extended protocol refuses them, and accepts `EXPLAIN` and `SHOW`. (tested, all)
- `DECLARE … CURSOR` refuses data-modifying CTEs (0A000), and `FOR UPDATE` fails in a read-only transaction (25006). It accepts bound parameters in the extended protocol. (tested, all)
- `tokio-postgres` always asks for binary results in the extended protocol. `simple_query` returns text and column names only, so prepare first to get types, origin table and origin column. (source)
- `statement_timeout` applies to each `FETCH` separately, so it does not limit a whole run. (tested)
- With `standard_conforming_strings = off`, server and `pg_query` read different statements in the same text. (tested)

Checked with `read/tests/`, and by hand with programs of our own:

- A paused result of 25 MB fitted into the buffers of a connection to the same machine, so the server had finished although nobody read. One of 200 MB did not. (tested, 18; the system lets the receiving side grow to 32 MB here)
- A server that waits for us to read (`ClientWrite`) ends the statement at `pg_cancel_backend` sometimes at once, and sometimes only when somebody reads again. Seen both ways on 15, so read on while cancelling. (tested, all)
- Statements sent together with the `ROLLBACK` behind them leave no time in which the server waits inside a transaction. `idle_in_transaction_session_timeout` of 300 ms did not end a pause of 1 s. (tested, all)
- On a replica, a paused read holds up the replay for `max_standby_streaming_delay` and is then cancelled with `40001`, like one that is at work. Nobody hears of it before reading on. (tested, 18, with a primary and a replica of our own)
- `generate_series` behind `FROM` writes all its rows to disk before the first one is sent, and in the list of `SELECT` it does not. (tested, 18)
- The server describes a domain as the type behind it. Its name is in `pg_attribute`, through the origin of the column, and for an expression nowhere. (tested, all)

### The text of values

Checked with `read/tests/values.rs`, which compares every type in `pg_type` with the `psql` of the same version:

- Only the ISO style of `DateStyle` writes a date that begins with the year and dashes. `SQL` and `German` write `01/02/2026` and `01.02.2026`, where the first two numbers change places with `DMY` and `MDY`. (tested, all)
- A year has at least four digits, more from 10000 on, and ` BC` stands at the very end: `0001-12-31 00:00:00+07:06:30 BC`. (tested, all)
- `timestamp` and `timestamptz` drop zeros at the end of the fraction: `.120` is written `.12`, and `.000` not at all. (tested, all)
- In the ISO style, `timestamptz` has an offset, with seconds for old dates: `+07:06:30` in Asia/Ho_Chi_Minh before 1911-05-01. In the other styles it has the name of the zone instead, such as `LMT`, `PLMT` or `+07`, and nobody can safely read the moment back. (tested, all)
- A function that calls `set_config('DateStyle', …, false)` changes the text of the values behind it in the same row and in all rows after it. (tested, all)
- `oid8` and `regdatabase` exist only in 19. `interval 'infinity'` works from 17 on. (tested, all)
- `pg_node_tree`, `pg_ndistinct`, `pg_dependencies`, `pg_mcv_list`, `gtsvector`, `ghstore` and the two `pg_brin_…_summary` types take no text as input. 19 does for `pg_ndistinct` and `pg_dependencies`. (tested, all)
- `psql --no-align --record-separator=…` ends the last row with a line break and not with the separator. (tested, all)

## Read-only transactions are not a sandbox

Inside `READ ONLY`, after one query has run. The superuser column is **tested, all**.

| Statement | Superuser | Ordinary role |
| --- | --- | --- |
| `set_config('transaction_read_only','off',…)` | blocked, 25001 | not tested |
| `DELETE`, `SELECT … FOR UPDATE`, `CREATE TEMP TABLE` | blocked, 25006 | not tested |
| `COPY … TO PROGRAM` | **allowed** | denied |
| `pg_read_file(…)` | not tested | denied |
| `set_config('statement_timeout','0',…)` | **allowed** | **allowed** |
| `pg_notify`, advisory locks | **allowed** | not tested |
| `lo_create` | **allowed** on 15, blocked from 16 on | not tested |
| `RESET transaction_read_only` inside a function or `DO`, then `INSERT` | **allowed** on 15, blocked from 16 on (0A000) | not tested |
| `ANALYZE`, `REINDEX`, `DISCARD PLANS` | **allowed** (tested on 15, 19) | not tested |
| `COMMIT` inside a procedure or `DO`, `ALTER SYSTEM`, `DISCARD ALL` | blocked, because a transaction is open (2D000, 25001) | not tested |
| `pg_terminate_backend(…)` | not tested | call allowed; only some sessions can be ended |

The last column was run as an ordinary role outside a read-only transaction, on 16.16.

`BEGIN READ ONLY` wins over `default_transaction_read_only = off`. What came through is gone after `ROLLBACK`, except what left the transaction. That holds only if the text cannot bring a `COMMIT` of its own: a simple query runs every statement in it, and how many those are depends on settings, see below. (tested, all, `read/tests/only_reads.rs`)

### How a text is read

- Two settings decide where a string ends: `standard_conforming_strings` (15 to 18; 19 knows only `on`) and `client_encoding`. In GBK, SJIS and others a byte of `€` or `₃` takes the backslash behind it with it, so `E'₃\'…'` ends earlier than in UTF-8. `backslash_quote` can only forbid a text, `escape_string_warning` only warn. (source: `scan.l`, `mbutils.c` of all five; tested, all, with every value of every boolean and enum setting that a role can change)
- **Preparing a statement can run functions**, such as the check of a domain for `'{a}'::code_t[]`, and they can change both settings. So a text that was one statement when it was prepared can be four as a simple query, and `; COMMIT; BEGIN READ WRITE; DELETE …` runs. Set both directly before every reading. (tested, all)
- A simple query is read as a whole before its first statement runs, so no statement in it changes how the rest is read. (source, 18)
- SQL's `EXECUTE` runs what the protocol prepared and answers with text. It fails behind PgBouncer with `max_prepared_statements`, which renames what the protocol prepares and not the name in `EXECUTE`. (documentation of PgBouncer, not tested)
- The server reports a changed `client_encoding` only at the end of a request. So it does not say when rows begin to come in another one. It says nothing at all if the setting is back at the end, and if the request ended with an error or a cancel, as a read does that stops at its limit. The values before that can look like others: `Ã©` in LATIN1 has the bytes of `é`. (tested, all)
- `COPY … TO STDOUT (ENCODING 'LATIN1')` sends LATIN1 and reports nothing. (tested, all)
- A database with the encoding SQL_ASCII can hold any bytes, but with `client_encoding = UTF8` the server itself refuses to send what is not UTF-8 (22021). (tested, all)

## The server's statement tree

The basis of ADR 3. Proof in `../proof/`.

- With `SET LOCAL client_min_messages = log, debug_pretty_print = off, debug_print_rewritten = on`, a `Parse` message returns the analysed and rewritten tree as the detail of a `LOG` notice titled "rewritten parse tree:". Nothing is planned or run. An ordinary role may do this, in a read-only transaction and on a read replica. (tested, all; replica on 18)
- `tokio-postgres` writes the text of statements and the values of parameters to `log` at debug level. A filter by level is not enough to keep them out of a log file. (source, 0.7.19, `prepare.rs`, `query.rs`, `simple_query.rs`)
- The build script of `pg_query` writes its own `src/protobuf.rs` in Cargo's registry anew if `protoc` is installed. Debug builds switch on PostgreSQL's assertions. (source, 18.1.0)
- `tokio-postgres` delivers it through `Connection::poll_message` as `AsyncMessage::Notice`. It arrives before `prepare` returns. (tested, all)
- Size is 1 to 16 KB for ordinary statements and about 50 KB for system views. A `Parse` took 0.3 ms longer. (tested, all)
- **A notice with that title is not always the tree of the statement.** The check of a domain runs during the `Parse`. What the server prints for the statements in it has a context ("PL/pgSQL function …"), and only the first time, because then they are prepared. A `RAISE LOG 'rewritten parse tree:' USING DETAIL = …` looks the same but comes from the routine `exec_stmt_raise` and has a context. The statement's own tree comes from `elog_node_display` and has none. The same check can also switch the printing off, so that only the forged one arrives, and our first walker believed it. (tested, all)
- Such a check can change how the tree is written: `debug_pretty_print = on` breaks lines at every label and brace, `client_encoding = GBK` changes bytes. It runs before the tree is printed, so the settings still show it afterwards. (tested, all)
- **A tree can be 35,000 times as long as its text.** 200 references to a view with 1,500 columns, 2.9 KB, give 102 MB in 1.4 s. `1 IN (1,1,…)` with 1 MB gives 76 MB. 2,000 references give 1,018 MB in 9 s, and 2,300 end with 54000, "string buffer exceeds maximum allowed length". (tested on 15, 19; the largest on 18)
- **Neither a cancel nor `statement_timeout` ends the server's work on such a tree**, not while it builds it and not while it waits for us to read. Both count only after the last byte, and then the transaction has failed. Closing our end of the connection ends the process within 13 ms. (tested on 15, 19)
- The driver keeps every notice until its end and then copies it: 102 MB of tree took 194 MB more at the peak, and 100 MB stayed with the process. So `connect/listener.rs` turns a notice of 16 MB or more into a short one while it arrives, and the process does not grow. (tested, 18)
- An empty text, and one with only a comment, has no tree and gives no error. (tested, all)
- `tokio-postgres` decodes notices leniently: bytes that are no UTF-8 become `\u{FFFD}`, and the session goes on. (source, 0.7.19)
- `tokio-postgres` passes an error on before the `ReadyForQuery` behind it. Whoever asks right then whether a transaction is open gets the old answer. (tested, 18)
- The tree also goes to the server's own log unless `log_min_messages = fatal`. In 19 this setting is a list such as `warning, walwriter:debug1`, and still takes one word. That needs a privilege, which `GRANT SET ON PARAMETER` gives from 15 on. Set it **before** the debug setting, or that statement itself is logged. (tested, all)
- The locks `Parse` takes stay until the transaction ends. **`ROLLBACK TO` a savepoint set before the `Parse` gives them away**: another session's `ALTER TABLE` and `CREATE OR REPLACE VIEW` went through at once. So switch the debug settings back with `SET LOCAL`, not with a savepoint. (tested, all)
- Text is wrapped at 78 columns, **also inside names**, so a blank and a line break cannot be told apart. Only blanks, `(`, `)`, `{` and `}` end a token; a backslash protects the next character; quotes mean nothing. Read it exactly like that: names chosen by an attacker can look like labels. A name without a blank is cut after 78 bytes, so `(((…[` can leave a `[` that stands alone. The cut can fall between a backslash and the bracket behind it, and a line break that belongs to the name does not prevent it: 30 brackets, a line break and 32 more give a cut line that looks like two short ones. So count the bytes across an escaped line break. A reader that skips `[ … ]` after any label then skips real parts of the tree, even a `DELETE`. Only `:constvalue` has `[ … ]`, with numbers inside. (tested, all)
- A view's entry carries its object id from 16 on. On 15, the id is only in the first entry of the view's own list, a plain relation of kind `v` that is not in `FROM`. An alias `old` is not proof. (tested, all)
- On 15, the trees of `CREATE TABLE AS`, `EXPLAIN` and `COPY (…) TO` do not show the inner query. (tested)
- For an `ORDER BY` on a `UNION`, the target list names only the columns of the first branch. (tested, all)
- `SELECT 1+1+…` with 6,000 terms gives a tree deeper than a recursive reader survives. (tested on 15, 19)
- `Parse` runs a domain's check for array literals such as `'{a}'::code_t[]`. (tested, 18)
- In the tree of an `INSERT` or `UPDATE`, each target entry names the column it fills. (tested, all)
- The columns behind a generated column are in `pg_depend` through `pg_attrdef`. (tested, all)
- `SET (a, b) = (SELECT …)` keeps its subquery in a hidden target entry, and the visible entries are parameters of kind 3. (tested, all)
- **A transaction that is `REPEATABLE READ` reads the catalog as of its beginning, but names are always resolved as of now.** After another session replaced a view, the statement read `u.email` while `pg_get_viewdef` still said `u.nick`. (tested, all)
- `SET TRANSACTION ISOLATION LEVEL` fails after any query of the transaction, also one that `ROLLBACK TO` a savepoint took back. (tested, all)
- **`pg_get_expr` waits for a lock on the table**, `pg_get_viewdef`, `format_type` and `::regclass` do not. (tested, all)
- A materialized view keeps its rows when a view below it is replaced with `CREATE OR REPLACE VIEW`, and then its definition no longer says what they are. (tested, all)
- A base type with `element` is in category `U`, and `pg_type.typelem` is set like that of an array. Only the type that `typarray` of its element names is an array. (tested, all)
- A query begins with `SELECT`, `VALUES`, `TABLE`, `WITH`, `INSERT`, `UPDATE`, `DELETE`, `MERGE` or a parenthesis, and nothing else does. (source, `gram.y` of 18; tested with the cases of the proof)
- `debug_print_rewritten` writes each constant as the bytes the server keeps in memory: the length first, a `jsonb` in its binary form, and a text in the encoding of the database, not of the client. (source, `jsonb.h` and `array.h` of 18; tested, all)
- **A `jsonb` inside a constant of another type leaves no sign of itself.** In `'(1,"{""email"": …}")'::cj`, a row, in an array of a domain over `jsonb`, and in a range it stands in its binary form, without a brace, a bracket or a backslash. A constant of a domain has the type it is based on, one of an enum is only a number, and its word is in `pg_enum`. (tested, all)
- **Quotes in the text of a row or a range can open and close in the middle of a word.** `'(1,"{""e"mail""": 1}")'::cj` holds the key `email`. In an array they cannot, and a quote inside of an element needs a backslash. (tested, all)
- `ALTER TYPE … ADD VALUE` changes `pg_enum` and leaves the row of the type in `pg_type` as it is. (tested, all)
- `CREATE OR REPLACE VIEW` that leaves the columns as they are changes no row of `pg_attribute`, only `pg_class` and `pg_rewrite`. `pg_class` changes with `ANALYZE` too, so `pg_rewrite` is the one to watch. (tested, all)
- **`xmin` stays the same inside of one transaction**, and only `ctid` tells that a column was renamed right after its table was made. (tested, all)
- `xmin` of catalog rows works as a change mark between transactions: `ALTER` changes it, `VACUUM FREEZE` and `ANALYZE` do not. A sum over the hashes of 40,000 `pg_attribute` rows and the type catalogs takes 20 to 40 ms. Leave temporary tables out, or every session changes it. (tested on 15, 19)

## Copies of values and code that runs unseen

- A materialized view, a generated column, a partition read directly, and a table filled by `CREATE TABLE AS` show a column's values under another name or table. (tested, all)
- Inside a read-only transaction, code ran that the statement does not name: row-level policies, domain checks, a user's default operator class in `ORDER BY`, and a remote view behind a foreign table, which could write. (tested; 19 refused the write)
- So did a user's cast to JSON inside `to_json`, `json_agg` and `row_to_json`, a user's operator class inside `greatest`, and a domain's check inside `record_in`, `array_in` and `domain_in`, whose argument names the type. (tested)
- So does code that somebody attached to a table. The hash function of a partition key runs when the server picks the partitions for `WHERE n = 5`, the compare function of an index when it looks into it, and a function in the condition of an index already while it plans. PostgreSQL insists on immutable functions in the condition of an index, and on nothing in an operator class. (tested on 15, 19)
- **What reading a table runs of what is attached to it.** Every function in these tests said so in a notice, was replaced after the table was made, and was read by a new session. (tested on 15, 19)
  - A call without a column, such as `calm(5)`, runs while the server plans, whatever the statement asks for: in the expression and in the condition of an index, in extended statistics, in a partition key, and in a check of a table that inherits. Also if it only loses its column on the way: `calm(coalesce(5, id))`, `slug(v || NULL)`.
  - With `constraint_exclusion = on`, which the owner of a database can set for everybody, also in the checks of the table itself, and a partition that is read directly runs the key of its parent.
  - A simple SQL function is written into the expression, so `calm(5)` inside of it runs too, and so does the check of a domain in `'{5}'::small[]`.
  - `greatest('a'::odd, 'b'::odd)` and `'{a}'::odd[] < '{b}'::odd[]` call the compare function of the default operator class that somebody made for the enum `odd`. Nothing in the expression names it.
  - The condition of an index becomes the "Recheck Cond" of a bitmap scan if the statement implies it in another way, and is then tried on every row of a page that did not fit into `work_mem`.
  - Apart from such a condition, a call with a column, for example `slug(title)` in PL/pgSQL, ran in none of these places.
  - A virtual column is replaced with what computes it. 18 refuses it in indexes and statistics; 19 allows it in statistics, where `calm(five)` then ran with `five` as `GENERATED ALWAYS AS (5) VIRTUAL`.
- `citext` brings SQL functions named `replace`, `translate`, `split_part`, `strpos` and `regexp_replace`. Whoever looks for the names of foreign functions in a text finds these. (tested, 19)
- Asking which of 5,000 functions of the user's own an expression leads to took 0.23 s the first time and 66 ms afterwards. (measured with `psql`, 19)
- Every role sees `application_name` of every session in `pg_stat_activity`. `query` and `state` it sees only of its own. (tested on 15, 19)
- An error of class 42 can come from a trigger (`USING ERRCODE = 'insufficient_privilege'`) or from text that a function runs, with row values in its message. (tested, all)
- An unqualified `CREATE FUNCTION` with `pg_catalog` first in `search_path` creates it in `pg_catalog`. (tested on 15, 18, 19)
- `invalid input syntax for type integer: "…"` shows a value in the message, not in the detail. (tested, all)
- `SHOW "app.x"` shows settings stored with `ALTER DATABASE … SET`. (tested on 15, 19)

## Functions

Declared volatility is a hint, not a guarantee. It is not used to decide what an agent may run (ADR 3).

- Volatile: `pg_terminate_backend`, `pg_read_file`, `pg_ls_dir`, `lo_export`, `set_config`, `pg_notify`, `pg_advisory_lock`, `pg_sleep`, `query_to_xml`, `nextval`, `setval`. Also volatile but harmless: `random`, `clock_timestamp`, `pg_relation_size`, `pg_total_relation_size`, `pg_database_size`, `pg_blocking_pids`. (tested, all)
- **Immutable and built in is not enough either.** `satisfies_hash_partition(regclass, …)` runs the operator class of a partition key, also one in PL/pgSQL. (tested, all) `pg_indexam_progress_phasename(oid, bigint)` asks an access method, and `to_tsvector(regconfig, text)` and its kin run the dictionaries of a configuration. (documented; not tried with foreign code, which only a superuser can bring there)
- Of the immutable functions of the server, 153 to 162 take an `oid`, a `reg…` type, a `name`, `"any"` or a record, and some 430 a text. None finds an object by a text or a name. Those that turn a name into a `regclass` are stable. (read from `pg_proc`, all)
- `btree_gist` brings operator classes for `int4`, `text` and many more, and each is the default of its type, but for `gist` only. What sorts or hashes uses those of `btree` (403) and `hash` (405). (tested, all)
- Stable, but reads any table by name or shows other sessions' statements: `table_to_xml` and its family, `pg_stat_get_activity`, `pg_stat_get_backend_activity`. (tested, all)
- Extensions declare functions that run SQL text as stable: `crosstab`, `connectby`, `xpath_table`. (tested)
- **The owner of a database can install `citext` without being a superuser, and then `ALTER EXTENSION citext ADD FUNCTION` any function of their own.** Only a superuser can create one in C. (tested, all)
- In `citext`, conversions are `internal`, comparisons are in C, and `regexp_*`, `strpos`, `replace`, `split_part` and `translate` are SQL. Versions 1.6 (15 to 17) and 1.8 (18, 19) have the same signatures, and so has `pg_trgm` on all five. (tested, all)
- `(999999).pg_terminate_backend` and `u.wipe` call functions, and `pg_query` lists no function for them. (tested, all)
- Aggregates and operators are not marked volatile when the function behind them is. (tested)
- Names in `pg_catalog` by declared volatility:

| | 15 | 16 | 17 | 18 | 19 |
| --- | --- | --- | --- | --- | --- |
| Immutable | 1,954 | 1,975 | 1,988 | 2,030 | 2,026 |
| Stable | 499 | 522 | 528 | 540 | 548 |
| Volatile | 223 | 229 | 235 | 249 | 255 |

## Casts and what they cut

- A cast to `name` cuts at 63 bytes, one to `varchar(n)` or `char(n)` at `n` letters, without an error. An object that is cut is no JSON any more. (tested, all)
- In the tree, `text` to `varchar` and `bpchar` without a length is a `RELABELTYPE`, and with a length a function of three arguments. `name`, `"char"` and `bool` from or to `text` are functions of one. `json` and `jsonb` turn into each other, and into a text, by `COERCEVIAIO`. (tested, all)
- A cast of an array, `text[]` to `jsonb[]`, is an `ARRAYCOERCEEXPR`, in which a `CASETESTEXPR` stands for each element. (tested, all)
- Collations that the server brings along call only identical texts equal. One that a user creates with `deterministic = false` can call different ones equal. (tested, all)

## Where a column comes from

- Origin table and column survive aliases, subqueries and CTEs, and they survive a cursor. (tested)
- A view's column reports **the view** as its origin, not the table underneath. (tested, all)
- `UNION`, aggregates and scalar subqueries report no origin. A whole-row value reports the table with column 0. (tested, all)
- `pg_depend` records which columns a view uses, one level at a time. It does not say which output column uses which. (tested)
- `SELECT status FROM users AS u(id, foo, status)` reports the third real column under the name of another. (tested, all)
- `pg_stats` shows real values of any column the role can read. (tested, all)
- Column privileges stop `SELECT email`, `SELECT *` and `WHERE email = …` on the table. They do **not** stop reading the same value through a view the role may read. (tested)

## Writes

- Plain `EXPLAIN UPDATE` works in a read-only transaction. The top node says `rows=0`; the estimate is on the node below it. (tested, all)
- Planning can run functions: `EXPLAIN DELETE … WHERE id = f(5)` executed a function that inserted a row. In a read-only transaction the insert was refused. (tested, all)
- `COMMIT` of an aborted transaction succeeds and reports `ROLLBACK`. `tokio-postgres` does not pass that on. (tested, all)
- `pg_current_xact_id_if_assigned()` before, and `pg_xact_status()` after, tell whether a transaction was committed. (tested, all)
- A statement with automatic commit can finish after the client has gone. (tested)
- Cancelling a paused read aborts an open transaction: `COMMIT` then answers `ROLLBACK`. With a savepoint before the read and `ROLLBACK TO` after the cancel, earlier changes stay. (tested, all)
- While a read is paused with unread rows, `DROP DATABASE` waits, also for any other database on that server. It waits for every session to answer (`ProcSignalBarrier`), and one that is stuck sending does not. So our 60 seconds for "Load more" are also the longest time we hold up such a command. (tested, all)
- A small result is already sent in full when a read pauses. Cancelling then brings no error from the server, so the connector has to end the run as stopped at the limit itself. (tested, all)
- `CancelToken::cancel_query` of `tokio-postgres` 0.7.19 returns before the server has handled the cancel. Then 14 to 29 of 500 cancels hit the **next** statement of the session. After waiting until the server closes the connection that carried the cancel: 0 of 2,500. (source, and tested, all)
- With `superuser_reserved_connections`, an ordinary role gets `53300` with another text than when all slots are taken. Tell them apart by the code. (tested, 18)
- `ROLLBACK TO` a savepoint after `SELECT … FOR UPDATE` gives the row locks back: another session could write at once. `RELEASE` keeps them. (tested, all)
- `now() = statement_timestamp()` is true outside an open transaction and false from the second statement inside one. The driver does not report the state, so this is how to ask. (tested, all)
- `E'…'` with quote and backslash doubled is read the same with `standard_conforming_strings` on and off. Version 19 no longer allows off. (tested, all)
- `PREPARE` refuses `CALL` and `EXPLAIN`. `DISCARD ALL` resets every setting made with `SET`. (tested, all)
- Errors can contain the whole row: `Failing row contains (…)`. (tested)
- `COPY … TO PROGRAM` is not undone by a rollback. A delete that cascades reports only its own rows. (tested)
- `RETURNING old.*, new.*` exists from PostgreSQL 18 only. (tested, all)

## Connecting

Checked with the raw protocol, with `connect/tests/`, and on servers of our own with `log_error_verbosity = verbose`.

- One code, several causes. `28000` **before** any request for a login is a rule in `pg_hba.conf`. **After** the login was accepted, the role does not exist or may not log in. (tested, all) Inside a SCRAM login over TLS it means that the certificate differs, so somebody is in between (tested, 18). After a password in clear text it means that LDAP said no (tested, 17 to 19, with an LDAP server that is not there).
- A wrong password and an unknown role are both `28P01`, and the server even asks an unknown role for SCRAM. (tested, all)
- Settings in `options` of the start message win over `ALTER ROLE … SET` and are what `RESET` returns to. A backslash protects a space there. (tested, all) Servers report `default_transaction_read_only` at once; `search_path` only from 18 on. (tested, all)
- PgBouncer 1.22 refuses a start with `08P01` if `options` holds a setting that it does not know. With `ignore_startup_parameters = options` it drops all of them **without a word**, and the session could write. With `track_extra_parameters` it passes them on, but in front of a server before 18 it reports our `search_path` although the session has another one. (tested with 15 and 18 behind it)
- After the client has gone, a statement that computes runs on until it has something to send. (tested, all)
- A connection that is just closed leaves two lines in the server's log with TLS, and none without. (tested, 18)
- TCP keepalive of 30 s, 10 s and 3 tries notices a dead network after 60 s, but only if nothing was sent since. With a statement on its way the system repeats that one instead, and had not given up after 150 s. (tested on Linux, in a network of its own that was switched off)
- `TCP_USER_TIMEOUT` of 60 s ends that on Linux after 60.6 s. It counts only what nobody has acknowledged, so a statement of 100 s was not touched. It also replaces the number of tries of keepalive, which then ended after 59.7 s. On macOS `TCP_RXT_CONNDROPTIME` should do the same (from memory, unverified); `socket2` 0.6.7 and `libc` do not know it. (tested on Linux in the same way)
- `has_any_column_privilege` looks at every column. For 50,000 tables with 10 columns it takes about 2 s for an ordinary role and 0.2 s for a superuser. Asked only where `pg_attribute.attacl` is set, less than 0.5 s. (tested on 15, 18)

`tokio-postgres` 0.7.19 and `rustls` 0.23.49:

- The driver sends the password in clear text to every server that asks, whatever `SslMode` says, and tries the next address of a host after **any** error, so a wrong password counts twice. (source, `connect_raw.rs`, `connect.rs`)
- If the server asks for a password and the driver has none, the driver gives up by itself, and the error has no SQLSTATE. A refused one has `28P01`. So "there was none" and "it was wrong" can be told apart. (tested, 18)
- A connection that is given up while it is being opened, at any moment of the first 10 ms, leaves no session on the server. (tested, all, `desktop/tests/connections.rs`)
- `Connection` used as a future logs the text of every notice at info level. Driven with `poll_message` it does not. (tested)
- At debug level the driver logs the text of every statement. (source, and tested)
- `prepare` asks the server for every type that it does not know, one after the other, with statements of its own that a `DEALLOCATE ALL` of the human removes for good. It asks for none if `RowDescription` says `text`. (source, `prepare.rs`; tested, all)
- It names what it prepares `s0`, `s1` and so on, counted for the whole process. After a human's `PREPARE s1`, its own fails once with `42P05`. (tested, 18, `tests/names.rs`)
- The answers of each request wait in a channel for one message, and when one is full, nothing is read any more. So read the answers to several requests in the order in which they were sent. (source, `connection.rs`)
- `rustls` refuses what `psql` with `verify-full` accepts: a name that stands in the common name only, X.509 version 1, and a server's certificate with `CA:TRUE`, which `openssl req -x509` makes. (tested against `psql` 18)
- `getaddrinfo` gives Rust a text and no code, so a name that does not exist and a name server that does not answer look the same. Without an answer glibc gives up after 10 s. (tested on Linux)
- While a test starts another program, that one holds all open sockets for a moment. So a listener that was just dropped can still accept. (tested)

## Addresses, `.pgpass` and the service file

What libpq does. Checked with `psql` against a server of our own that asks for the password in clear text (`sources/psql.rs`), and with 900,000 random addresses, 45,000 service files and 24,000 password files on 15, 18 and 19.

- In a URL only an `@` before the first `/` counts, and the first one wins. `postgres://an:12/pw@db/x` connects to host `an`, port 12, database `pw@db/x`; `postgres://an:p@pw@db` to host `pw@db`. So a password that was not escaped becomes a host or a database. (tested, all)
- A space inside a URL is refused from 18 on, and spaces around a part are dropped. Before, both counted. (tested, all)
- Of two equal keywords the last one counts in a URL and in `key=value` text, and the first one in a service file. (tested, all)
- A service file knows no quotes, no spaces around `=` and no comment behind a value: `host = a` makes the service fail, and `host=a # b` names the host `a # b`. `ssl=true` and `requiressl=1` are for addresses only. The first section of a name wins, even if it is empty. (tested, all)
- If `PGSERVICEFILE` names a file that does not exist, that is an error, and the system-wide file is not tried. (source, all)
- In `.pgpass` the first line that fits ends the search, even if its password is empty. A colon in the password that is not escaped ends it. Hosts are compared as text, with upper and lower case. A byte order mark spoils the first line. (tested, all)
- `localhost` in `.pgpass` stands for one socket folder, the one that libpq was built with (`/tmp` here), and a line that names this folder is then never used. Other socket folders do not get the password of `localhost`. (tested, all)
- `sslmode=require` checks the authority if `sslrootcert` or `~/.postgresql/root.crt` exists, and nothing otherwise. With a certificate that does not fit, `prefer`, which is the default, logs in **without encryption**. `allow` starts without it. `verify-ca` and `verify-full` refuse if there is no certificate file. (tested on 15, 19)
- `tokio-postgres` takes a host that starts with `@` for a name, libpq for a socket without a file. (source, 0.7.19, `config.rs`)

## Reading SQL text without a server

`pg_query` 18.1.0 contains the grammar of 18.6. Limits were found with a probe in debug and release builds on Linux.

- Every thread that calls `pg_query` takes one of the process's 1,024 pthread keys and never gives it back. After 1,100 short threads none was left. So everything that parses or scans runs on one thread, `language/parser.rs`: 3,000 threads that ask it use one key together, and 1,023 if they call `pg_query` themselves. (tested on Linux; macOS has fewer keys, unverified)
- With a stack of 64 KB it overflowed and ended the process. From 128 KB on, 3,000 levels of nesting gave an error and no crash, and so did 200,000 levels with 8 MB. It limits itself to the stack that is left, at most 2 MB. (tested, source)
- **Runs of operator characters take quadratic time**: 10,000 comments inside each other without a blank between them, 40 KB, took 1.7 s in a release build. 200,000 did not end within two minutes in a debug build. PostgreSQL's scanner reads the whole run again at each `/*`. (tested, source)
- A release build parses 1 MB of `VALUES` in 0.3 s and 10 MB in 3.5 s. One string of 10 MB takes 60 ms. (tested)
- **The worst of 16 shapes of 1 MB, `SELECT -a,-a,…`, takes 1.5 to 2.1 s to parse**, and 1 MB of operators 0.7 s to scan. With 100 KB it is 0.14 s and 0.06 s. (tested, release build, time of the processor)
- So a question to the parser thread waits up to two seconds for each text of 1 MB that is in front of it, and everybody who asks has at most one there. `facts::judge` asks twice, first to scan and then to parse. Until it returns, there are no facts. (source, ours; a test keeps the thread busy meanwhile)
- A NUL byte gives an error. Broken text gives an error too, and then there is **no token at all**, not even those before the fault. So the scanner of `pg_query` cannot split a text somebody is typing. (tested)
- **A word is a name where the statement gives the same tree with the word in quotes.** That tells for every place what a word is that is not reserved. We read the SQL files that come with PostgreSQL's source that way and kept only how often a word stands behind which other one; the table in `language/words.rs` is written by hand from the grammar and checked with our own statements. (tested)
- In `B'…'` and `X'…'` two quotes are the end and a new string, not one quote. Every server refuses `$1a`, and the scanner of `pg_query` reads it as two tokens. (tested, all)
- **`pg_query::scan_tokens` on a text without tokens, such as `""`, ends a debug build**: it makes a slice from a null pointer, which is undefined in a release build. `scan` does not. (tested, source)
- Its Rust side reads at most 100 nested messages. 47 operators in a chain, 47 joins or 16 subqueries inside each other fail with "recursion limit reached". A list of `AND` is flat and not affected. (tested)
- Positions are bytes of UTF-8, also behind composed, decomposed and emoji characters. `stmt_len` 0 means to the end. (tested)
- A semicolon inside a statement exists in two places of the grammars of 15 to 19: between the statements of a `BEGIN ATOMIC` body, and in the parentheses of `CREATE RULE`. (source, `gram.y`)
- Where a string, quoted name, comment, dollar quote or number ends is the same in the scanners of 15 to 19. (source; 81,000 random texts on `psql` 15 and 19, 2,200 on all five)
- `psql` holds a semicolon while **any** parenthesis is open. In a function body it also counts columns called `begin`, `case` and `end`. It forgets that `E'a'` goes on with its escapes in the next line, which the server does not. (tested, all; `begin` and `case` only in the source, the server on 18)
- `psql -f` leaves out empty lines inside a statement and comments in front with `--`, but sends comments in front with `/* */`, and the semicolon. (tested, all)

## Reading the catalog

Checked with `connector-postgres/src/catalog/tests/`, and by hand with `psql` on all five versions. What we read of `pg_catalog` and of a schema of difficult objects is the same as in `\d+` (`described.rs`).

- **`pg_get_expr(…, table)` and `pg_get_indexdef` take a lock on the table for a moment**, also `pg_get_indexdef` for a plain column. So they wait as long as somebody has the table to himself (`ACCESS EXCLUSIVE`), and also behind somebody who only waits for that. `pg_partition_tree` too. With 0 in place of the table `pg_get_expr` takes none; that is enough for ordinary defaults and for the bounds of partitions, and fails for what names a column, such as a generated one. `format_type`, `pg_get_constraintdef` of a primary key, `has_table_privilege` and `pg_partition_root` do not wait. (tested, all)
- **These functions look at the present, and not at the moment that the transaction sees.** Behind a dropped function or type, `pg_get_expr` ends the transaction with `XX000 cache lookup failed`. A dropped table or index gives NULL, a dropped type `???` from `format_type` and `oidvectortypes`, a dropped function NULL from `pg_get_function_result`, which then looks like a procedure, and a dropped column `"?dropped?column?"`. (tested, all)
- `reltuples` is -1 until `VACUUM`, `ANALYZE` or the making of an index has counted, and 0 for an empty table that was counted. (tested, all)
- `atttypid` of a column can be a domain that takes no NULL, while `attnotnull` is false. `\d+` does not show it. From 18 on, `NOT NULL … NOT VALID` sets `attnotnull` although old rows can hold NULL. (tested, all; 18 and 19)
- `COMMENT ON COLUMN t.ctid` works, so `pg_description.objsubid` can be below 0. No index can have such a column. (tested, all; the index on 15, 18 and 19)
- **What an extension brought** stands in `pg_depend` with `deptype = 'e'`. One thing belongs to one extension at most, and tables, functions and types count their numbers apart. 17 began to list the types that are made with something, also those of tables and arrays. So the multirange of an extension's range is not listed in 15 and 16. What we read is the same as in `\dx+` for every extension that comes with the server. (tested, all)
- A type is the list type of another one exactly if that one's `typarray` names it. Without those and the types of tables, what is left of `typtype = 'b'` are the types with code of their own. Find that one by its number, which stands in `typelem`. With `NOT EXISTS` on `typarray`, which has no index, the server looked at all types for each type: 4 s for 5,000 tables instead of a few ms. (tested, all)
- A foreign key to a partitioned table has one more row in `pg_constraint` for each partition, with `conparentid`. (tested, all)
- The server writes `CASE` over several lines if `pg_get_expr` is asked to write nicely, as `\d+` does. (tested, all)
- `pg_get_expr` gives all expressions of a partition key as one text with commas between them, and no function gives one of them. (tested, all)
- 19 has the same columns in `pg_class`, `pg_attribute`, `pg_index`, `pg_constraint`, `pg_proc`, `pg_type`, `pg_partitioned_table`, `pg_inherits` and `pg_attrdef` as 18. 18 added `conenforced` and `conperiod`, and took `attcacheoff` away. (tested)
- **19 refuses `SET standard_conforming_strings = off`** with `0A000`. (tested)
- The words that are no name without quotes are the same in 16 to 19, and 15 lacks only `system_user` (`pg_get_keywords()`, codes R and T). Behind a dot every word can stand: `public.user` works. But `FROM user` is the name of the role, without an error. (tested, all)
- Every character behind ASCII can begin a name without quotes, also a space that only looks like one. In UTF-8 the server makes small letters only of A to Z. (tested, all)
- A new keyword can change what `quote_ident` and `\d+` write: `json` is quoted from 17 on. It is a name all the same. (tested, all)
- `id = 'a'::text` for a number has the code `42883` of a function that does not exist. Only the place that the position shows tells them apart. (tested, all)
- The server reads a whole text with the `client_encoding` from before it, so a `SET` in front does not count for a name in the same text. (tested, all)
- With `client_encoding = UTF8` the names of a `LATIN1` database arrive right, and a name that it cannot write is one that does not exist. In a `SQL_ASCII` database a single name that is not UTF-8 ends every question that returns it, with `22021`. (tested, all; `SQL_ASCII` by hand on 18)
- On a replica the whole reading works as on its primary. (by hand, 18)
- **What the server itself has:** `pg_catalog` holds 139 tables and views on 15 and 150 on 19, and 3,234 and 3,420 functions. `information_schema` holds 69 and 11. Reading the first takes 26 to 171 ms, the second 6 to 73 ms, in a debug build on a busy machine with four cores. (tested, all)
- All of these open with `SELECT * FROM schema.name`, for a superuser. Only `pg_shmem_allocations_numa`, which is there since 18, ends with `XX000` where the machine has no NUMA. (tested, all; 18 and 19)
- An ordinary role may look into `pg_catalog` and `information_schema`, but not into `pg_toast`. In the first two it may not read about 20 tables and views, such as `pg_authid` and `pg_statistic`. `pg_stat_activity` shows it all sessions, with `<insufficient privilege>` for the text of the others. (by hand, all)
- Somebody who may not read `pg_type` or `pg_proc`, because the right was taken from `PUBLIC`, still gets everything about tables. But `run` asks `pg_type` for the names of domains, so no statement works for him without `pg_type`. (tested, all)
- **5,000 tables with 20 columns, one of them with 402 partitions, and 1,000 functions:** the first 100 tables are there after 40 to 90 ms and all after 0.6 to 1.0 s, with 21 texts, or 0.7 to 1.8 s while four others were building on the same machine. The server works 0.5 to 0.8 s for that. 50 ms away it is 140 to 160 ms and 0.8 to 1.1 s. Measured by `how_long_5_000_tables_take` in a debug build, on a machine with four cores and other work on it; the work of the server is from `/proc/<pid>/schedstat`. (tested, all)

## Servers for testing

`scripts/dev-env.sh pg` installs and starts PostgreSQL 15 to 19 on `127.0.0.1:5515` to `5519`, user `postgres`, no password. `scripts/dev-pg.sh up` and `down` start and stop them. Each test creates its own database and drops it. (tested)
