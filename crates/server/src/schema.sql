CREATE TABLE reports (
    id         TEXT PRIMARY KEY,
    kind       TEXT NOT NULL,
    title      TEXT NOT NULL,
    created_at TEXT NOT NULL
) STRICT;

CREATE TABLE sources (
    report_id   TEXT NOT NULL REFERENCES reports (id),
    id          TEXT NOT NULL,
    title       TEXT NOT NULL,
    authors     TEXT NOT NULL,             -- JSON list
    year        INTEGER,
    doi         TEXT,
    url         TEXT,
    notice      TEXT NOT NULL,
    notice_date TEXT,
    includes    TEXT NOT NULL,             -- JSON list of source ids
    crossed_out INTEGER NOT NULL,
    UNIQUE (report_id, id)
) STRICT;
CREATE INDEX sources_by_doi ON sources (doi);

CREATE TABLE claims (
    report_id TEXT NOT NULL,
    id        TEXT NOT NULL,
    source_id TEXT NOT NULL,
    text      TEXT NOT NULL,
    quote     TEXT NOT NULL,
    found_at  TEXT NOT NULL,
    review    TEXT,                        -- JSON, NULL until checked
    UNIQUE (report_id, id),
    FOREIGN KEY (report_id, source_id) REFERENCES sources (report_id, id)
) STRICT;

CREATE TABLE lines (
    report_id  TEXT NOT NULL REFERENCES reports (id),
    id         TEXT NOT NULL,
    text       TEXT NOT NULL,
    linked_by  TEXT NOT NULL,
    suggestion TEXT,                       -- JSON
    UNIQUE (report_id, id)
) STRICT;

CREATE TABLE line_claims (
    report_id TEXT NOT NULL,
    line_id   TEXT NOT NULL,
    claim_id  TEXT NOT NULL,
    UNIQUE (report_id, line_id, claim_id),
    FOREIGN KEY (report_id, line_id) REFERENCES lines (report_id, id),
    FOREIGN KEY (report_id, claim_id) REFERENCES claims (report_id, id)
) STRICT;

CREATE TABLE line_rests_on (
    report_id TEXT NOT NULL,
    line_id   TEXT NOT NULL,
    other_id  TEXT NOT NULL,
    UNIQUE (report_id, line_id, other_id),
    FOREIGN KEY (report_id, line_id) REFERENCES lines (report_id, id),
    FOREIGN KEY (report_id, other_id) REFERENCES lines (report_id, id)
) STRICT;

-- Every change, in order. Rows are only ever added.
CREATE TABLE log (
    n         INTEGER PRIMARY KEY AUTOINCREMENT,
    report_id TEXT NOT NULL REFERENCES reports (id),
    at        TEXT NOT NULL,
    who       TEXT NOT NULL,               -- "user", or the name of an agent
    action    TEXT NOT NULL,
    target    TEXT NOT NULL,
    detail    TEXT NOT NULL                -- JSON: the item after the change
) STRICT;
CREATE INDEX log_by_report ON log (report_id, n);
CREATE TRIGGER log_no_edits BEFORE UPDATE ON log
    BEGIN SELECT RAISE (ABORT, 'the log cannot be edited'); END;
CREATE TRIGGER log_no_deletes BEFORE DELETE ON log
    BEGIN SELECT RAISE (ABORT, 'the log cannot be deleted'); END;
