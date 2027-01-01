# 6. One session per human tab, separate sessions for the agent

Proposed, 2027-01-01.

**Situation.** The brief asks for separate connections for human, agent and catalog. One connection for all human tabs means that a slow query, an open cursor or an uncommitted write in one tab blocks the others.

**Decision.** Each human SQL tab gets its own session on first run. It closes after 10 idle minutes unless a transaction is open or the session holds settings or temporary tables. The agent has up to two read sessions and one write session. A new agent run closes the oldest idle cursor if both are taken. A second approved write waits until the first is committed or rolled back, and says so. The catalog has one session. At most 10 per source, adjustable.

**Rejected.**
- *Three connections, as in the brief.* An agent write waiting 120 seconds for commit blocks the agent's reads.
- *A pool shared by all tabs.* `SET`, temporary tables and manual commit would land on a random session.

**Cost.** More connections. On a server with few slots this matters, so the limit is visible in the source's settings and a refused connection names it.

**Changes our mind.** PgBouncer in transaction mode does not keep a session between transactions. If the user's production sits behind one, `SET` and temporary tables cannot work there and the source needs a setting for it.
