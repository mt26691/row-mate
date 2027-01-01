# 5. Read through a cursor, as text

Proposed, 2027-01-01. The user has to accept the cost at the gate.

**Situation.** Results must stream, stop at a limit, offer "Load more", and show every PostgreSQL type. `tokio-postgres` always asks for binary in the extended protocol and would need a decoder per type.

**Decision.** Prepare the statement for types and origins, open a cursor with parameters, and fetch with simple queries, which return text. Turn common types into Arrow columns and keep the rest as text.

**Rejected.**
- *Binary rows.* Fast, but ranges, composites, extensions and future types show nothing until someone writes a decoder.
- *A portal instead of a cursor.* Same rows in steps, but still binary with this driver.
- *`LIMIT` added to the query.* Changes what the human wrote, and every "Load more" runs it again.
- *Another driver or a fork.* Text results are a small change in the driver. Worth proposing upstream, not worth owning.

**Cost.** A cursor disables parallel query. In our test a large aggregate took 513 ms instead of 194 ms. Text is larger on the wire.

**Changes our mind.** If the user's own queries suffer, human runs switch to direct reading without "Load more", and only agent runs keep the cursor. The connector hides the difference.
