PRAGMA foreign_keys = ON;

BEGIN;

CREATE TABLE IF NOT EXISTS issues (
    issue_key TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL,
    assignee TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS comments (
    id INTEGER PRIMARY KEY,
    issue_key TEXT NOT NULL REFERENCES issues(issue_key),
    author TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS comments_issue_order
    ON comments (issue_key, created_at DESC, id DESC);

INSERT OR IGNORE INTO issues VALUES
    ('DEMO-1', 'Verify the staging connection',
     'Run the synthetic connection check. The latest result is in the comments.',
     'Done', 'Avery', '2026-12-10T09:30:00Z'),
    ('DEMO-2', 'Wait for the fixture export',
     'Start validation after the fixture export is available. An earlier note says the export is blocked.',
     'In Progress', 'Jordan', '2026-12-09T10:15:00Z'),
    ('DEMO-3', 'Review the reporting date',
     'The date was changed. The record does not say who made that decision or why.',
     'Open', NULL, '2026-12-08T08:00:00Z'),
    ('DEMO-4', 'Confirm the final integration result',
     (WITH RECURSIVE notes(n) AS (
        SELECT 1 UNION ALL SELECT n + 1 FROM notes WHERE n < 20
      )
      SELECT group_concat('Earlier note ' || n ||
        ': The team was still waiting for the final integration check.', char(10))
      FROM notes) || char(10) ||
      'Final update: the integration passed and no further work is required.',
     'Done', 'Morgan', '2026-12-07T15:00:00Z');

INSERT OR IGNORE INTO comments VALUES
    (1, 'DEMO-1', 'Avery', 'The staging check is scheduled for tomorrow.', '2026-12-09T09:30:00Z'),
    (2, 'DEMO-1', 'Avery', 'The staging connection passed. No further action is needed.', '2026-12-10T09:30:00Z'),
    (3, 'DEMO-2', 'Jordan', 'Validation is blocked until the fixture export is available.', '2026-12-08T10:15:00Z'),
    (4, 'DEMO-2', 'Jordan', 'The fixture arrived and the blocker is resolved. Validation is in progress.', '2026-12-09T10:15:00Z');

COMMIT;
