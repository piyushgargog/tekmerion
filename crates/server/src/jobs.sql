-- Work the agents do for a user: writing a report, or finding new proof.
CREATE TABLE jobs (
    id         TEXT PRIMARY KEY,
    owner      TEXT NOT NULL REFERENCES users (id),
    kind       TEXT NOT NULL,
    state      TEXT NOT NULL,
    title      TEXT NOT NULL,              -- the question
    message    TEXT,                       -- for the user
    report_id  TEXT REFERENCES reports (id),
    tokens     INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
) STRICT;
CREATE INDEX jobs_by_owner ON jobs (owner);
CREATE INDEX jobs_by_report ON jobs (report_id);

-- Written by the agents after every step. It goes when its job goes, and a job
-- that was deleted can't write it again.
CREATE TABLE runs (
    id   TEXT PRIMARY KEY REFERENCES jobs (id) ON DELETE CASCADE,
    data TEXT NOT NULL
) STRICT;

-- AI tokens used by everyone. Kept when a report is deleted.
CREATE TABLE spending (
    day    TEXT PRIMARY KEY,               -- UTC
    tokens INTEGER NOT NULL
) STRICT;
