# 4. Mask by where a column comes from, and mask when unsure

Proposed, 2027-01-01.

**Situation.** PostgreSQL reports the origin of a result column through aliases, subqueries and CTEs. For a view it reports the view. For `UNION`, aggregates and expressions it reports nothing.

**Decision.** Use the reported origin where there is one. Follow views through their definition. For set operations check every branch. For expressions look at every column the statement uses: show the value if none is masked, ask the human if one is. What cannot be resolved is masked.

**Rejected.**
- *Match output names.* `SELECT email AS x` defeats it.
- *Look only at values.* Catches emails and tokens, not names or salaries.
- *Mask every column without an origin.* Hides `count(*)` and makes the agent useless.
- *Parse only, without the server's answer.* We would have to rebuild name resolution and get it wrong somewhere.

**Cost.** View definitions must be parsed and kept current. Two sources of truth must agree, and when they do not, we mask.

**Changes our mind.** If users must approve masked reads all day, the rule for equality (question 3 in `../README.md`) changes first.
