-- IronFormat schema v1
CREATE TABLE IF NOT EXISTS jobs (
    id            TEXT PRIMARY KEY,
    batch_id      TEXT,
    position      INTEGER NOT NULL,
    status        TEXT NOT NULL,
    label         TEXT NOT NULL,
    kind          TEXT NOT NULL,
    spec_version  INTEGER NOT NULL,
    operation     TEXT NOT NULL,
    inputs        TEXT NOT NULL,
    output        TEXT NOT NULL,
    progress      REAL,
    stage         TEXT,
    message       TEXT,
    error         TEXT,
    artifacts     TEXT NOT NULL DEFAULT '[]',
    notes         TEXT NOT NULL DEFAULT '[]',
    created_at    TEXT NOT NULL,
    started_at    TEXT,
    finished_at   TEXT,
    bytes_in      INTEGER,
    bytes_out     INTEGER,
    uses_network  INTEGER NOT NULL DEFAULT 0,
    needs_secret  INTEGER NOT NULL DEFAULT 0,
    log           TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS jobs_status ON jobs(status);
CREATE INDEX IF NOT EXISTS jobs_created ON jobs(created_at);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS presets (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    category   TEXT NOT NULL,
    operation  TEXT NOT NULL,
    favorite   INTEGER NOT NULL DEFAULT 0,
    builtin    INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);
