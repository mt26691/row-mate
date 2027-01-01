# 5. Humans read rows directly, agents read through a cursor, both as text

Proposed, 2027-01-01. Replaces the first version, which used a cursor for everyone.

**Situation.** Results must stream, stop at a limit, offer "Load more", and show every PostgreSQL type. `tokio-postgres` asks for binary in the extended protocol, which needs a decoder per type; its simple protocol returns text. A cursor disables parallel query.

**Measured** on PostgreSQL 15 to 19, an aggregate over 4,000,000 rows, medians of 5:

| | 15 | 16 | 17 | 18 | 19 |
| --- | --- | --- | --- | --- | --- |
| Direct | 211 ms | 195 ms | 197 ms | 220 ms | 166 ms |
| `PREPARE` and `EXECUTE`, with a parameter | 213 ms | 206 ms | 212 ms | 223 ms | 178 ms |
| Cursor | 557 ms | 545 ms | 531 ms | 461 ms | 442 ms |

When we stop reading a direct result, the driver stops taking data from the network and the server waits (`ClientWrite`). Our memory did not grow, reading went on afterwards without a gap, and a cancel took less than 20 ms.

**Decision.**
- *Human reads* run directly as a simple query and pause at the limit. "Load more" goes on reading. After 60 seconds the query is cancelled and the result is marked partial.
- *Inside an open transaction* of the human, a savepoint comes before each read. After a cancel or an error we go back to it; without one, the transaction would be aborted and the human's uncommitted rows lost (tested, all versions). After a read that ended normally it is **released**: going back would also undo what the statement did, such as the locks of `SELECT … FOR UPDATE` or the work of a function (tested, all versions). `FOR UPDATE` and `FOR SHARE` are therefore not reads here and run to their end.
- *With parameters,* a prepared statement at SQL level (`PREPARE`, then `EXECUTE`) keeps the text format. Values are written as `E'…'` with quote and backslash doubled, which is safe under every server setting. `CALL` and `EXPLAIN` cannot be prepared this way and get their values through the extended protocol.
- *Agent reads* use a cursor, whose text goes through the extended protocol. The server then refuses a second statement and data-modifying CTEs on its own. Agent limits are small, and here safety is worth more than speed. Rows from an agent's `RETURNING` come as text through `PREPARE`, itself sent by the extended protocol.
- *Anything that is not a read* runs to its end. Rows beyond the limit are counted and not kept, because stopping would undo part of the work.
- Types come from preparing the statement first. A value becomes a native Arrow value only if its exact text can be rebuilt from it: integers, booleans, finite dates and timestamps without a time zone. Everything else keeps the server's text, numbers such as `1.50` included, and is parsed only for sorting and sums.

**Rejected.**
- *A cursor for everyone.* Two to three times slower on large aggregates, and a human does not need the protection.
- *Binary rows.* Ranges, composites and extension types would show nothing until someone writes a decoder.
- *Adding `LIMIT`.* Changes what the human wrote, and "Load more" would run it again.

**Cost.** Two reading paths. A paused query occupies its tab's session, so another run in that tab cancels it.

**Changes our mind.** A proxy between us and the server that buffers the whole result would break pausing. The cursor path then serves humans too, as a setting of the source.
