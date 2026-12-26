CREATE TABLE users (
    id         TEXT PRIMARY KEY,
    email      TEXT NOT NULL UNIQUE,       -- in lower case
    password   TEXT NOT NULL,              -- Argon2id hash
    created_at TEXT NOT NULL
) STRICT;

CREATE TABLE sessions (
    secret     TEXT PRIMARY KEY,           -- SHA-256 of what is in the cookie
    user_id    TEXT NOT NULL REFERENCES users (id),
    expires_at INTEGER NOT NULL            -- Unix time
) STRICT;

-- NULL for a report made before accounts, or by an agent on its own. Nobody
-- can open those over HTTP.
ALTER TABLE reports ADD COLUMN owner TEXT REFERENCES users (id);
CREATE INDEX reports_by_owner ON reports (owner);

-- The log still can't be shortened. It can only go together with its report.
DROP TRIGGER log_no_deletes;
CREATE TRIGGER log_no_deletes BEFORE DELETE ON log
    WHEN EXISTS (SELECT 1 FROM reports WHERE id = OLD.report_id)
    BEGIN SELECT RAISE (ABORT, 'the log cannot be deleted'); END;
