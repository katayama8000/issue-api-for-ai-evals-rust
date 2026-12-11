import argparse
import os
import random
import sqlite3
from datetime import datetime, timedelta, timezone
from pathlib import Path

BASELINE = Path(__file__).with_name("seed.sql")
COUNT = 1000
PEOPLE = ("Avery", "Jordan", "Morgan", "Casey", "Riley", "Sam")
SCENARIOS = (
    ("Login", "fix the password reset flow", "a test account"),
    ("Search", "check that archived results are excluded", "the search index"),
    ("Billing", "reconcile the monthly invoice", "an updated export"),
    ("Reports", "confirm the reporting date", "the operations review"),
    ("Import", "verify handling for duplicate rows", "a sample CSV"),
    ("Notifications", "check that retries do not send duplicates", "the staging queue"),
    ("Mobile", "verify the layout on small screens", "a device screenshot"),
    ("Docs", "review the updated getting-started guide", "the example project"),
)


def timestamp(value):
    return value.isoformat(timespec="seconds").replace("+00:00", "Z")


def seed(db):
    rng = random.Random(42)
    added = comments = 0
    db.execute("CREATE TABLE IF NOT EXISTS generated_issues (issue_key TEXT PRIMARY KEY)")
    db.execute("CREATE TABLE IF NOT EXISTS generated_comments (id INTEGER PRIMARY KEY, issue_key TEXT NOT NULL)")
    for n in range(1, COUNT + 1):
        key = f"EVAL-{n}"
        if db.execute("SELECT 1 FROM generated_issues WHERE issue_key = ?", (key,)).fetchone():
            if db.execute("SELECT 1 FROM issues WHERE issue_key = ?", (key,)).fetchone():
                continue
            raise ValueError(f"Missing tracked fixture {key}; run clean-fixtures before reseeding")
        if db.execute("SELECT 1 FROM issues WHERE issue_key = ?", (key,)).fetchone():
            raise ValueError(f"Refusing to overwrite an existing issue: {key}")
        area, task, dependency = rng.choice(SCENARIOS)
        updated = datetime(2026, 6, 1, tzinfo=timezone.utc) + timedelta(
            days=rng.randrange(175), minutes=rng.randrange(1440)
        )
        status = rng.choice(("Open", "In Progress", "Resolved", "Done"))
        assignee = rng.choice(PEOPLE) if n % 5 else None
        mode = n % 8
        description = f"Please {task}. The team is waiting on {dependency}."
        if mode == 2:
            description = f"Please {task}."
        elif mode == 3:
            notes = [
                f"Note {i}: Still waiting on {dependency}; no decision was recorded."
                for i in range(1, 25)
            ]
            description += "\n\n" + "\n".join(notes) + "\n\nFinal decision: use the revised estimate."
        elif mode == 4:
            description += "\n\nThe target date changed, but no decision owner was recorded."
        elif mode == 5:
            description += "\n\n- Capture the current behavior\n- Compare it with the acceptance criteria"
        title = f"{area}: {task}"
        db.execute(
            "INSERT INTO issues VALUES (?, ?, ?, ?, ?, ?)",
            (key, title, description, status, assignee, timestamp(updated)),
        )
        db.execute("INSERT INTO generated_issues VALUES (?)", (key,))
        added += 1
        count = (0, 1, 0, 0, 3, 6, 12, 24)[mode]
        for i in range(count):
            if count > 1 and i == count - 1:
                body = f"Update: {dependency} is available; the blocker is resolved."
            elif count > 1 and i == 0:
                body = f"Blocked: {dependency} is not ready yet."
            else:
                body = rng.choice((
                    f"Added another example to help {task}.",
                    f"Still waiting on {dependency}. No decision yet.",
                    "Please record who owns the next step.",
                    "Rechecked the earlier example; the result is unchanged.",
                ))
            cursor = db.execute(
                "INSERT INTO comments (issue_key, author, body, created_at) VALUES (?, ?, ?, ?)",
                (key, rng.choice(PEOPLE), body, timestamp(updated - timedelta(hours=count - i - 1))),
            )
            db.execute("INSERT INTO generated_comments VALUES (?, ?)", (cursor.lastrowid, key))
            comments += 1
    total = db.execute("SELECT count(*) FROM generated_issues").fetchone()[0]
    return f"Added {added} issues and {comments} comments ({total} generated issues total)."


def clean(db):
    tracked = db.execute(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'generated_issues'"
    ).fetchone()
    if not tracked:
        return "No generated fixtures found."
    comments = db.execute(
        "DELETE FROM comments WHERE (id, issue_key) IN (SELECT id, issue_key FROM generated_comments)"
    ).rowcount
    issues = db.execute(
        "DELETE FROM issues WHERE issue_key IN (SELECT issue_key FROM generated_issues)"
    ).rowcount
    db.execute("DELETE FROM generated_comments")
    db.execute("DELETE FROM generated_issues")
    return f"Removed {issues} generated issues and {comments} generated comments."


def main():
    parser = argparse.ArgumentParser(description="Manage synthetic issue fixtures.")
    parser.add_argument("action", choices=("seed", "clean"))
    args = parser.parse_args()
    path = Path(os.environ.get("ISSUE_DB_PATH") or "issues.sqlite")
    if args.action == "clean" and not path.is_file():
        print(f"No database found at {path}.")
        return
    with sqlite3.connect(path) as db:
        db.execute("PRAGMA foreign_keys = ON")
        if args.action == "seed" and not db.execute(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'issues'"
        ).fetchone():
            db.executescript(BASELINE.read_text())
        db.execute("BEGIN IMMEDIATE")
        result = seed(db) if args.action == "seed" else clean(db)
    print(f"{result} Database: {path}")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, sqlite3.Error) as error:
        raise SystemExit(f"Fixtures unchanged: {error}") from error
