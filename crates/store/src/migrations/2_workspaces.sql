-- What a human calls the group of this source. NULL is no group, and so is what cannot be a name.
ALTER TABLE source ADD COLUMN group_name TEXT;

CREATE TABLE workspace (
    id INTEGER PRIMARY KEY,
    -- JSON with one entry for each field. One that this version cannot read counts as never chosen, and stays.
    layout TEXT NOT NULL
) STRICT;

CREATE TABLE tab (
    id INTEGER PRIMARY KEY,
    workspace INTEGER NOT NULL REFERENCES workspace ON DELETE CASCADE,
    -- Counts from 0, for those that are open and for those that are closed.
    place INTEGER NOT NULL,
    -- May name a source that is gone.
    source INTEGER NOT NULL,
    title TEXT,
    from_text TEXT,
    side TEXT NOT NULL,
    revision INTEGER NOT NULL,
    -- Only that something had run. What it found is not stored anywhere.
    run INTEGER,
    no_run TEXT NOT NULL,
    -- In microseconds since 1970. NULL while the tab is open.
    closed_at INTEGER,
    closed_index INTEGER
) STRICT;

-- Beside the tab, so that one which only moves does not write its text again.
CREATE TABLE tab_text (
    id INTEGER PRIMARY KEY REFERENCES tab ON DELETE CASCADE,
    text TEXT NOT NULL
) STRICT;
