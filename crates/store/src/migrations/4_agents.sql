-- What holds for all agents together. One row.
CREATE TABLE agents (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    paused INTEGER NOT NULL
) STRICT;
INSERT INTO agents VALUES (1, 0);

CREATE TABLE client (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    -- The SHA-256 of its token. The token itself is stored nowhere. Never look for one in SQL: SQLite stops at the first
    -- byte that differs, and the time it takes would tell how much was right.
    token BLOB NOT NULL CHECK (length(token) = 32),
    -- In microseconds since 1970, as every time in here.
    token_since INTEGER NOT NULL
) STRICT;

-- What agents may do with a source. Without a row, they may do nothing.
CREATE TABLE policy (
    -- The number of the source. Another source that gets the same number later must not get its policy.
    id INTEGER PRIMARY KEY REFERENCES source ON DELETE CASCADE,
    -- JSON: the source as the human saw it then.
    given_for TEXT,
    mode TEXT NOT NULL,
    for_production INTEGER NOT NULL,
    shares_work INTEGER NOT NULL,
    -- JSON: a list with one rule for each column.
    masks TEXT NOT NULL,
    -- JSON: the numbers of the tables. NULL until they were read for the first time.
    tables TEXT
) STRICT;

-- One row for each call of an agent, written before anything is done for it. Names and numbers, and no value of a row.
CREATE TABLE agent_call (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    -- May be revoked by now, so this points nowhere. The name is the one that it had then.
    client INTEGER NOT NULL,
    name TEXT NOT NULL,
    -- JSON: the tool, and what the agent passed to it.
    asked TEXT NOT NULL,
    -- May be gone by now.
    source INTEGER,
    -- JSON. There is no place for the statement itself, because it can have values in it. See `audit.rs`.
    class TEXT,
    -- JSON: that there is no answer yet, or who allowed it and what was sent, in numbers and names of columns, or why it was
    -- refused. This one and the next one hold as long as the call has no row in `agent_answer`.
    decision TEXT NOT NULL,
    -- In microseconds.
    took INTEGER NOT NULL
) STRICT;
CREATE INDEX agent_call_of_client ON agent_call (client, at);

-- What became of a call, written before the answer leaves. If it has several, the last one holds.
CREATE TABLE agent_answer (
    id INTEGER PRIMARY KEY,
    call INTEGER NOT NULL REFERENCES agent_call,
    class TEXT,
    decision TEXT NOT NULL,
    took INTEGER NOT NULL
) STRICT;
CREATE INDEX agent_answer_of_call ON agent_answer (call);

-- So that no fault of ours changes what an agent did.
CREATE TRIGGER agent_call_is_not_changed BEFORE UPDATE ON agent_call
BEGIN SELECT RAISE(ABORT, 'what agents did is never changed'); END;
CREATE TRIGGER agent_call_is_not_deleted BEFORE DELETE ON agent_call
BEGIN SELECT RAISE(ABORT, 'what agents did is never deleted'); END;
CREATE TRIGGER agent_answer_is_not_changed BEFORE UPDATE ON agent_answer
BEGIN SELECT RAISE(ABORT, 'what agents did is never changed'); END;
CREATE TRIGGER agent_answer_is_not_deleted BEFORE DELETE ON agent_answer
BEGIN SELECT RAISE(ABORT, 'what agents did is never deleted'); END;
