-- A retraction found after the report was made. One row for each, so nobody
-- hears about the same one twice.
CREATE TABLE news (
    report_id TEXT NOT NULL REFERENCES reports (id),
    source_id TEXT NOT NULL,
    lines     TEXT NOT NULL,               -- JSON list: the lines it changed
    found_at  TEXT NOT NULL,
    mailed    INTEGER NOT NULL DEFAULT 0,
    UNIQUE (report_id, source_id),
    FOREIGN KEY (report_id, source_id) REFERENCES sources (report_id, id)
) STRICT;

ALTER TABLE users ADD COLUMN mail INTEGER NOT NULL DEFAULT 1;
-- Turns the emails off without signing in. Only in the emails themselves.
ALTER TABLE users ADD COLUMN mail_key TEXT;

-- The last day each daily job was done, in UTC.
CREATE TABLE chores (
    name TEXT PRIMARY KEY,
    day  TEXT NOT NULL
) STRICT;
