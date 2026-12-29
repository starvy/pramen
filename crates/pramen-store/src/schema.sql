-- Entities are stored as JSON documents, validated by pramen-core on every write and read.
-- Their history is kept separately, so current state stays small and simple to read.

CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

-- An id such as P12 is unique in one project and never reused. With this it is unique everywhere.
INSERT INTO meta VALUES ('uid', lower(hex(randomblob(16))));

CREATE TABLE entity (
    kind    TEXT    NOT NULL,
    number  INTEGER NOT NULL CHECK (number > 0),
    rev     INTEGER NOT NULL CHECK (rev > 0),
    changed INTEGER NOT NULL REFERENCES change_set (number),
    -- Names of the fields a person wrote or corrected.
    fixed   TEXT    NOT NULL CHECK (json_valid(fixed)),
    body    TEXT    NOT NULL CHECK (json_valid(body)),
    PRIMARY KEY (kind, number)
) STRICT, WITHOUT ROWID;

-- Highest number ever handed out per kind. Numbers are not reused, even after a delete.
CREATE TABLE counter (
    kind TEXT    PRIMARY KEY,
    last INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE change_set (
    number      INTEGER PRIMARY KEY,
    at          TEXT NOT NULL,
    actor_kind  TEXT NOT NULL,
    actor_name  TEXT NOT NULL,
    reason      TEXT NOT NULL,
    undoes      INTEGER REFERENCES change_set (number),
    -- When a person did it or agreed to it. Agents cannot undo it then.
    reviewed_at TEXT,
    -- Part of it was erased for good, so it can no longer be undone.
    erased      INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE change (
    set_number INTEGER NOT NULL REFERENCES change_set (number),
    position   INTEGER NOT NULL,
    entity     TEXT    NOT NULL,
    before     TEXT CHECK (before IS NULL OR json_valid(before)),
    after      TEXT CHECK (after IS NULL OR json_valid(after)),
    -- For a merged entity the one that took its place, so that erasing that one finds this one too.
    merged_into TEXT,
    PRIMARY KEY (set_number, position)
) STRICT, WITHOUT ROWID;

CREATE INDEX change_by_entity ON change (entity, set_number);

CREATE TABLE suggestion (
    number     INTEGER PRIMARY KEY AUTOINCREMENT,
    at         TEXT NOT NULL,
    actor_kind TEXT NOT NULL,
    actor_name TEXT NOT NULL,
    reason     TEXT NOT NULL,
    ops        TEXT NOT NULL CHECK (json_valid(ops)),
    state      TEXT NOT NULL
) STRICT;

-- Programs that may use the project over HTTP. Only a hash of the secret is kept.
CREATE TABLE token (
    number  INTEGER PRIMARY KEY AUTOINCREMENT,
    name    TEXT NOT NULL,
    scope   TEXT NOT NULL,
    hash    TEXT NOT NULL UNIQUE,
    created TEXT NOT NULL,
    expires TEXT
) STRICT;

-- Pages somebody is reading. Seconds since 1970; no part of the history.
CREATE TABLE reservation (
    about  TEXT    NOT NULL,
    scan   INTEGER NOT NULL,
    reader TEXT    NOT NULL,
    until  INTEGER NOT NULL,
    PRIMARY KEY (about, scan)
) STRICT, WITHOUT ROWID;
