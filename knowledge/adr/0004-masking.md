# 4. A masked column may only be a plain output column

Proposed, 2027-01-01. The rule stands since the second version; how we know where a value comes from changed with ADR 3.

**Situation.** Values leak without being shown: through a row count, a join, a sort order or removed duplicates. PostgreSQL's own report of a column's origin names a view instead of the table, and says nothing for expressions, `UNION` and aggregates.

**Decision.** One rule instead of a list: a masked column may pass through to the output unchanged, and is then replaced. Every other use asks the human. Both are read from the server's statement tree, by following each column through joins, subqueries, CTEs and `UNION ALL`.

Computing something from a masked value is a use even if the result is thrown away, because it can fail or change the number of rows.

**JSON** has masked keys inside one column. What may be done with it freely is a short list, and everything else asks. Two versions that listed the dangerous functions instead were broken.

The third had the list, and let the text behind a harmless key be compared and grouped. A review found a phone number with one statement: the key was computed, the text was cut, or a guess stood on the other side. So a value of JSON may meet only what is stored, or what can be read in the statement and has no masked key. Every order asks. `SECURITY.md` has the whole list.

Two stored texts may be compared with each other, decided on 2027-01-02, because everybody joins tables by them and groups show the same. This goes by the form of the statement and not by what sticks to a value: both are read straight from a column of a table, and everything else asks. So nobody has to think about what a function could do to one of them.

A **view** counts as a table: what it shows of a masked column is masked, whatever the view does with it. Its own conditions do not count as a use, because the agent cannot change them. A **row-level policy** belongs to the table in the same way.

**Rejected.**
- *Match output names.* `SELECT email AS x` defeats it.
- *List the dangerous uses.* The review found four we had missed, within an hour.
- *Look only at values.* Catches emails and tokens, not names or salaries.
- *Trust the server's reported origin.* See above.
- *Let JSON texts be compared with anything, because a guess of the whole object is unlikely.* One `UNION` with a generated list tries ten thousand at a time.
- *Follow a stored text through CTEs, subqueries and views before it is compared with another.* Harmless as far as we know, and the plain form is enough for most joins. It can be added if people get asked too often.
- *Ask for every comparison with JSON.* `meta->>'src' = 'web'` is what people write all day.
- *Ask for every statement on a table with masked columns.* `SELECT status, count(*) FROM users GROUP BY 1` is harmless and common.

**Cost.** A copy of a value is only masked when we can see the copy being made. `SECURITY.md` lists which copies we follow and which we do not.

**Changes our mind.** If people approve masked reads all day, one comparison with one literal can be allowed (question 3 in `../README.md`).
