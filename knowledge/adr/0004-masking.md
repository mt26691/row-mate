# 4. A masked column may only be a plain output column

Proposed, 2027-01-01. Replaces the first version, which listed the risky uses and missed several.

**Situation.** PostgreSQL reports the origin of a result column through aliases, subqueries and CTEs. For a view it reports the view, and for expressions, `UNION` and aggregates it reports nothing. Values also leak without being shown: through a row count, a join, a sort order or removed duplicates.

**Decision.** One rule instead of a list: a masked column may pass through to the output unchanged, and is then replaced. Every other use asks the human. We resolve names and views ourselves and compare the result with what the server reports. Where the two differ, or nothing is known, the value is masked.

**Rejected.**
- *Match output names.* `SELECT email AS x` defeats it.
- *List the dangerous uses.* The review found four we had missed, within an hour.
- *Look only at values.* Catches emails and tokens, not names or salaries.
- *Trust the server's origin alone.* `users AS u(id, foo, status)` shows a clean name, and expressions show nothing.
- *Ask for every statement on a table with masked columns.* `SELECT status, count(*) FROM users GROUP BY 1` is harmless and common.

**Cost.** We need our own name resolution for `SELECT`, including `*`, aliases and views. It is the most delicate code in the project, so the two witnesses and the hostile cases guard it.

**Changes our mind.** If people approve masked reads all day, one comparison with one literal can be allowed (question 3 in `../README.md`).
