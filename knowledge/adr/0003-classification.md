# 3. PostgreSQL itself tells us what a statement touches

Proposed, 2027-01-01. Third version. The first trusted declared volatility, the second resolved names itself. Both were broken in review. The third, fourth and fifth review broke the walker in several places but not the decision; their attacks are cases in `../proof/` now.

**Situation.** Before an agent's statement runs we must know every table, function and operator in it, and where each result column comes from. Names hide that: `u.wipe` calls a function, `=` belongs to `citext` in some databases, a view or a row-level policy runs code nobody sees in the text. Resolving names ourselves means rebuilding the most intricate part of PostgreSQL. Our attempt let an agent delete a row through `u.wipe` and refused 20 of 28 ordinary queries once `citext` was installed.

**Decision.** We ask the server. Inside a read-only transaction we switch on `debug_print_rewritten` and send the statement with `Parse`, which neither plans nor runs it. The server answers with its own statement tree: names resolved to object ids, operators chosen by type, views and row-level policies expanded. We walk that tree with an allow list for node types, functions, types and relations. **What is not on a list is not a read.** Connectors report facts, `policy` decides.

- *Agent reads* are checked in the same transaction that runs them. `Parse` keeps its locks until the transaction ends, so nothing can change in between. That holds only without a savepoint around it: going back to one gives the locks away. Everything our lists are made of is compared with the catalog in that transaction as well.
- *Approved statements* are checked again when they start. Other facts than the approved ones cancel the run.
- *`pg_query`* stays for what needs no catalog: splitting, parameters, completion, a missing `WHERE`, and the human's commit mode.

**Proof.** `../proof/` holds a small version of the walker, and hundreds of hostile and everyday statements; its `README.md` has the numbers. All give the expected answer on PostgreSQL 15 to 19, with `citext` and `pg_trgm` installed, as an ordinary role. In some 20,000 statements with random names, none looked safer than with plain names. It also works on a read replica, and the Rust driver receives the tree.

**Rejected.**
- *A list of dangerous functions.* Fails open.
- *Volatility as declared.* Only as good as whoever declared it: `crosstab` runs any SQL and is "stable".
- *Resolving names ourselves.* See above.
- *A temporary view and `pg_depend`.* Exact, but needs a write, which a replica refuses.
- *Only the read-only transaction.* It allowed `COPY … TO PROGRAM` for a superuser, advisory locks, and switching off the timeout.

**Cost.**
- The tree is a debugging output without a promise of stability, and it writes names without quotes. The reader is strict: an unknown node, label or shape means "not known", and so does a line that PostgreSQL may have cut inside a name. Each new major version needs a run of the proof before we support it.
- Two more round trips: 0.3 ms for the tree, and 25 ms for 40,000 columns to see that the catalog is unchanged.
- The server also writes the tree to its own log, 1 to 3 KB per statement, unless the role may set `log_min_messages`. Our role script grants that from version 15 on. Otherwise the setup screen says so.
- About 550 stable built-in functions, the system catalogs and the common extensions must be reviewed once, as lists of what is allowed.
- Databases with types that carry their own code get fewer reads: such values can be shown, not compared.
- `Parse` can run a domain's check while it reads an array literal. That happens inside the read-only transaction, like planning.

**Changes our mind.** If a provider blocks the setting, agents are refused on that source and the human's work is unaffected. If that turns out to be common, the fallback is a resolver of our own that only accepts simple statements.
