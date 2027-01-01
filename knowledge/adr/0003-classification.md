# 3. Decide reads by grammar and function volatility

Proposed, 2027-01-01.

**Situation.** The brief asks for PostgreSQL's own parser and a list of dangerous functions. A list misses extensions and the user's own functions.

**Decision.** Parse with `pg_query`. A statement is a read only if its form allows it and every function it calls is stable or immutable in `pg_proc`, or on a short list of harmless volatile ones. Functions that read a table or run SQL given as text are never reads. Unknown means not a read. Connectors report facts and `policy` decides, so `classify` receives the catalog.

**Rejected.**
- *A list of dangerous functions.* Fails open.
- *Only the read-only transaction.* It allowed `COPY … TO PROGRAM` for a superuser, and `pg_notify` and switching off the timeout.
- *Asking the server with `EXPLAIN` first.* Costs a round trip and does not show what a function does.

**Cost.** Some harmless queries ask for approval until their function is on the list. The first query on a new source waits for the catalog.

**Changes our mind.** Nothing found so far. The role's privileges stay the real barrier in any case.
