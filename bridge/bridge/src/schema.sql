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
    presence_at INTEGER NOT NULL DEFAULT 0
) STRICT;

-- One permit is one video and one credit.
CREATE TABLE IF NOT EXISTS permits (
    person TEXT NOT NULL REFERENCES people(id),
    job TEXT NOT NULL,
    state TEXT NOT NULL,
    made_at INTEGER NOT NULL,
    PRIMARY KEY (person, job)
) STRICT;

-- Credits only ever move from one pot to another, so they always add up. Rows are never changed or deleted.
-- Pots: outside (not given yet), free (can be used), held (put aside for a video), spent.
CREATE TABLE IF NOT EXISTS ledger (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    person TEXT NOT NULL REFERENCES people(id),
    amount INTEGER NOT NULL CHECK (amount > 0),
    from_pot TEXT NOT NULL,
    to_pot TEXT NOT NULL,
    job TEXT,
    note TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS ledger_person ON ledger(person);
-- The database itself refuses to charge a job twice, whatever the code does.
CREATE UNIQUE INDEX IF NOT EXISTS one_charge_per_job ON ledger(person, job) WHERE to_pot = 'spent';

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
