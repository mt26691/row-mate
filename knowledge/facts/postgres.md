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
| `pg_terminate_backend(…)` | not tested | call allowed; only some sessions can be ended |

The last column was run as an ordinary role outside a read-only transaction, on 16.16.

## Functions

Declared volatility is a hint, not a guarantee. It is not used to decide what an agent may run (ADR 3).

- Volatile: `pg_terminate_backend`, `pg_read_file`, `pg_ls_dir`, `lo_export`, `set_config`, `pg_notify`, `pg_advisory_lock`, `pg_sleep`, `query_to_xml`, `nextval`, `setval`. Also volatile but harmless: `random`, `clock_timestamp`, `pg_relation_size`, `pg_total_relation_size`, `pg_database_size`, `pg_blocking_pids`. (tested, all)
- Stable, but reads any table by name or shows other sessions' statements: `table_to_xml` and its family, `pg_stat_get_activity`, `pg_stat_get_backend_activity`. (tested, all)
- Extensions declare functions that run SQL text as stable: `crosstab`, `connectby`, `xpath_table`. (tested)
- `(999999).pg_terminate_backend` and `u.wipe` call functions, and `pg_query` lists no function for them. (tested, all)
- Aggregates and operators are not marked volatile when the function behind them is. (tested)
- Names in `pg_catalog` by declared volatility:

| | 15 | 16 | 17 | 18 | 19 |
| --- | --- | --- | --- | --- | --- |
| Immutable | 1,954 | 1,975 | 1,988 | 2,030 | 2,026 |
| Stable | 499 | 522 | 528 | 540 | 548 |
| Volatile | 223 | 229 | 235 | 249 | 255 |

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
- Errors can contain the whole row: `Failing row contains (…)`. (tested)
- `COPY … TO PROGRAM` is not undone by a rollback. A delete that cascades reports only its own rows. (tested)
- `RETURNING old.*, new.*` exists from PostgreSQL 18 only. (tested, all)

## Servers for testing

`/opt/tandem-dev/pg.sh up` starts PostgreSQL 15 to 19 on `127.0.0.1:5515` to `5519`, user `postgres`, no password. In a new container, install them with `micromamba create -n pg18 -c conda-forge postgresql=18` for each version. Run `initdb` and `pg_ctl` as a user other than root. (tested)
