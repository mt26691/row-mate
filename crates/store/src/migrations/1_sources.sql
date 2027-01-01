-- Names the entries of this database in the keychain. A new database gets a new name, so it never finds the passwords
-- of another one under the same source number.
CREATE TABLE keychain (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    name TEXT NOT NULL
) STRICT;
INSERT INTO keychain VALUES (1, lower(hex(randomblob(16))));

CREATE TABLE source (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    environment TEXT NOT NULL,
    -- JSON, {"Postgres": {…}}, so that a new kind of source or a new field needs no migration.
    config TEXT NOT NULL,
    password_state TEXT NOT NULL
) STRICT;
