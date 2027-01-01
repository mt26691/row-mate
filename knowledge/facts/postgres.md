# PostgreSQL facts

Tested on PostgreSQL 16.16 on 2027-01-01 unless marked. Supported versions are 15 to 19; version 14 ended on 2026-11-12 and 19 came out on 2026-11-19. `tokio-postgres` 0.7.19, `pg_query` 18.1.0.

## Reading rows

- A server-side cursor turns off parallel query. `GROUP BY` over 4,000,000 rows took 194 ms directly and 513 ms through a cursor (medians of 5). (tested)
- `DECLARE … CURSOR` accepts bound parameters through the extended protocol, and a `FETCH` sent as a simple query returns every type as text. (tested)
- `tokio-postgres` always asks for binary results in the extended protocol. Text results are available only through `simple_query`. (source)
- `simple_query` returns column names only. Prepare the statement first to get types, origin table and origin column. (source)
- Parameters can be sent as text: implement `ToSql::encode_format`. (source)
- `statement_timeout` applies to each `FETCH` separately, so it does not limit a whole run. (unverified)

## Read-only transactions are not a sandbox

Inside `READ ONLY`, after one query has run:

| Statement | Superuser | Ordinary role |
| --- | --- | --- |
| `set_config('transaction_read_only','off',…)` | blocked, 25001 | not tested |
| `DELETE` | blocked, 25006 | not tested |
| `COPY … TO PROGRAM` | **allowed** | denied |
| `pg_read_file(…)` | not tested | denied |
| `set_config('statement_timeout','0',…)` | **allowed** | **allowed** |
| `pg_notify`, advisory locks | **allowed** | not tested |
| `pg_terminate_backend(…)` | not tested | call allowed; only some sessions can be ended |

The last column was run as an ordinary role outside a read-only transaction.

## Function volatility

`pg_proc.provolatile` separates most dangerous functions from harmless ones without a hand-written list. (tested)

- Volatile: `pg_terminate_backend`, `pg_read_file`, `pg_ls_dir`, `lo_export`, `lo_import`, `set_config`, `pg_notify`, `pg_advisory_lock`, `pg_sleep`, `query_to_xml`, `nextval`, `setval`, `pg_reload_conf`, `pg_switch_wal`. 229 names in `pg_catalog` in total.
- Volatile but harmless, so they need an allow list: `random`, `clock_timestamp`, `gen_random_uuid`, `pg_relation_size`, `pg_table_size`, `pg_total_relation_size`, `pg_database_size`, `pg_blocking_pids`.
- Stable but able to read any table by name: `table_to_xml`. Treat its family as not a read.

## Where a column comes from

- Origin table and column survive aliases, subqueries and CTEs, and they survive a cursor. (tested)
- A view's column reports **the view** as its origin, not the table underneath. (tested)
- `UNION`, aggregates and scalar subqueries report no origin. A whole-row value reports the table with column 0. (tested)
- `pg_depend` records which columns a view uses, one level at a time. It does not say which output column uses which. (tested)
- Column privileges stop `SELECT email`, `SELECT *` and `WHERE email = …` on the table. They do **not** stop reading the same value through a view the role may read. (tested)

## Writes

- Plain `EXPLAIN UPDATE` works in a read-only transaction. The top node says `rows=0`; the estimate is on the node below it. (tested)
- `RETURNING old.*, new.*` exists from PostgreSQL 18 only. (unverified)
