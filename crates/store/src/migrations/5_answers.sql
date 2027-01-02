-- What became of a call of an agent, written before the answer leaves. The row in `agent_call` is written before anything is
-- done, so that nothing that was done is missing, and holds as long as there is none here. If there are several, the last one
-- holds.
CREATE TABLE agent_answer (
    id INTEGER PRIMARY KEY,
    call INTEGER NOT NULL REFERENCES agent_call,
    -- As in `agent_call`.
    class TEXT,
    decision TEXT NOT NULL,
    took INTEGER NOT NULL
) STRICT;
CREATE INDEX agent_answer_of_call ON agent_answer (call);

-- So that no fault of ours changes what an agent did.
CREATE TRIGGER agent_answer_is_not_changed BEFORE UPDATE ON agent_answer
BEGIN SELECT RAISE(ABORT, 'what agents did is never changed'); END;
CREATE TRIGGER agent_answer_is_not_deleted BEFORE DELETE ON agent_answer
BEGIN SELECT RAISE(ABORT, 'what agents did is never deleted'); END;
