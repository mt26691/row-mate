# 3. An agent statement is a read only if everything in it is known

Proposed, 2027-01-01. Replaces the first version, which relied on function volatility and was broken in review.

**Situation.** The brief asks for PostgreSQL's own parser and a list of dangerous functions. Such a list misses extensions and the user's own functions. Our first answer, "stable or immutable means harmless", failed on real servers: `crosstab` and `xpath_table` are declared stable and run any SQL they are given, aggregates and operators hide volatile functions, and `SELECT (123).pg_terminate_backend` calls a function without looking like a call.

**Decision.** An allow list at every level: kinds of syntax, built-in functions, system catalogs. Names are resolved against the catalog, and a name that is no column is a function call. What is not known is not a read. Connectors report facts and `policy` decides.

**Rejected.**
- *A list of dangerous functions.* Fails open.
- *Volatility as declared.* Only as good as whoever declared it.
- *Only the read-only transaction.* It allowed `COPY … TO PROGRAM` for a superuser, advisory locks, `pg_notify`, and switching off the timeout.
- *Letting the server tell us, through a temporary view and `pg_depend`.* Exact, but it needs a write, which a read replica refuses.

**Cost.** About 540 stable built-in functions must be reviewed once, and the few new ones in each PostgreSQL version. Queries with extension functions are refused until the human allows the function on that source. The check needs the catalog, so it is asynchronous.

**Changes our mind.** If daily work is refused too often, widen the lists. Never the rule.
