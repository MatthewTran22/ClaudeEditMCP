-- Times are seconds since 1970.
CREATE TABLE IF NOT EXISTS people (
    id TEXT PRIMARY KEY,
    made_at INTEGER NOT NULL,
    -- Only hashes, so a stolen database opens nothing.
    helper_hash TEXT NOT NULL UNIQUE,
    link_hash TEXT NOT NULL UNIQUE,
    -- The saved copy of what the two tools say
    search_text TEXT,
    execute_text TEXT,
    -- never, connected, closed, sleep or lost
    presence TEXT NOT NULL DEFAULT 'never',
    presence_at INTEGER NOT NULL DEFAULT 0,
    -- Access lasts until this time. Empty: none. Only the command on the bridge machine sets it.
    access_until INTEGER
) STRICT;

-- One row per video that a computer was allowed to make. A permit for the same edit again changes nothing,
-- so what counts is the number of different edits, never the number of jobs.
CREATE TABLE IF NOT EXISTS videos (
    person TEXT NOT NULL REFERENCES people(id),
    job TEXT NOT NULL,
    edit TEXT NOT NULL,
    -- held, finished, given_back or expired
    state TEXT NOT NULL CHECK (state IN ('held', 'finished', 'given_back', 'expired')),
    made_at INTEGER NOT NULL,
    PRIMARY KEY (person, job)
) STRICT;
CREATE INDEX IF NOT EXISTS videos_edit ON videos(person, edit);

-- One row per call. Never words, pictures or secrets.
CREATE TABLE IF NOT EXISTS calls (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    person TEXT NOT NULL REFERENCES people(id),
    tool TEXT NOT NULL,
    at INTEGER NOT NULL,
    bytes_in INTEGER NOT NULL,
    -- Empty until the call is over
    bytes_out INTEGER,
    ms INTEGER,
    outcome TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS calls_person ON calls(person);
