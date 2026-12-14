#!/usr/bin/env python3
"""Measure the actual, uncompressed issue-bundle HTTP bodies on synthetic data."""

import json
import os
import sqlite3
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import urlopen

import tiktoken

ROOT = Path(__file__).resolve().parents[1]
ISSUE_COUNT = 20
COMMENT_COUNT = 24
PAGE_SIZE = 20
TOPICS = ("CSV import", "audit history", "delivery notifications", "search indexing",
          "report export", "dashboard refresh", "attachment upload", "timezone conversion",
          "assigned-task filters", "account migration")
CHECKS = (
    "Record the initial state and note which version of the fixture was loaded.",
    "Replay the same input twice, then compare the final state before judging the result.",
    "Check the empty and partial responses independently of the successful request.",
    "Confirm that a retry does not alter the original timestamp or the result identifier.",
    "Compare the result with the previous baseline before changing the expected output.",
    "Capture the expected and observed values in the log, including the run identifier.",
    "Review the failure in an isolated environment rather than reusing a stale snapshot.",
    "Repeat with a second operator and record any variation in the observed result.",
    "Verify that the summary points to the evidence and does not omit the last update.",
    "Ask the owner to verify the final checklist and move unresolved items to follow-up.",
    "Note what was not tested, including upstream behavior and any manual steps.",
    "Publish the reproducible scenario and close the task only after review.",
)
FORMATS = {
    "json": "application/json",
    "markdown": "text/markdown",
    "toon": "text/toon",
}


def seed(path):
    with sqlite3.connect(path) as db:
        db.executescript((ROOT / "fixtures/seed.sql").read_text(encoding="utf-8"))
        for n in range(1, ISSUE_COUNT + 1):
            key = f"TOON-{n:02d}"
            topic = TOPICS[(n - 1) % len(TOPICS)]
            shape = "normal traffic" if n <= 10 else "recovery after interruption"
            description = "\n\n".join(
                f"### {step + 1}. {topic}: {shape}\n{check} "
                f"Use synthetic run {n:02d}-{step + 1:02d}; keep the original input, "
                "include the reason for the decision, and distinguish observations from a guess."
                for step, check in enumerate(CHECKS)
            )
            db.execute("INSERT INTO issues VALUES (?, ?, ?, ?, ?, ?)", (
                key, f"Validate {topic}: {shape}", description,
                ("Open", "In Progress", "Done")[n % 3],
                "Morgan" if n % 4 else None, "2026-12-14T12:00:00Z",
            ))
            for j in range(1, COMMENT_COUNT + 1):
                check = CHECKS[(n + j) % len(CHECKS)]
                body = (
                    f"Run {n:02d}-{j:02d}: {topic}, {shape}.\n"
                    f'{check} Note: the field named "status" can be empty on older fixtures. '
                    "Record the exact evidence before deciding whether the change is ready."
                )
                db.execute("INSERT INTO comments VALUES (?, ?, ?, ?, ?)", (
                    n * 100 + j, key, ("Avery", "Jordan", "Morgan")[j % 3],
                    body, f"2026-12-14T{j - 1:02d}:00:00Z",
                ))


def measure(base):
    encodings = {name: tiktoken.get_encoding(name) for name in ("o200k_base", "cl100k_base")}
    total = {fmt: dict.fromkeys(("bytes", *encodings), 0) for fmt in FORMATS}
    deltas = {fmt: {name: [] for name in encodings} for fmt in ("markdown", "toon")}
    for n in range(1, ISSUE_COUNT + 1):
        issue_tokens = {fmt: dict.fromkeys(encodings, 0) for fmt in FORMATS}
        offset = 0
        while True:
            next_offset = None
            for fmt, mime in FORMATS.items():
                qs = urlencode(dict(include_comments="true", limit=PAGE_SIZE, offset=offset, format=fmt))
                with urlopen(f"{base}/issues/TOON-{n:02d}/bundle?{qs}", timeout=10) as response:
                    if response.headers.get_content_type() != mime:
                        raise ValueError(f"Unexpected Content-Type for {fmt}: {response.headers}")
                    raw = response.read()
                if fmt == "json":
                    page = json.loads(raw)["comments"]
                    expected = min(PAGE_SIZE, COMMENT_COUNT - offset)
                    if len(page["items"]) != expected:
                        raise ValueError("Unexpected fixture comment count")
                    next_offset = page["next_offset"]
                    if next_offset != (offset + expected if offset + expected < COMMENT_COUNT else None):
                        raise ValueError("Unexpected continuation offset")
                total[fmt]["bytes"] += len(raw)
                for name, enc in encodings.items():
                    count = len(enc.encode_ordinary(raw.decode("utf-8")))
                    total[fmt][name] += count
                    issue_tokens[fmt][name] += count
            if next_offset is None:
                break
            offset = next_offset
        for fmt, by_encoding in deltas.items():
            for name, diffs in by_encoding.items():
                diffs.append(issue_tokens[fmt][name] - issue_tokens["json"][name])
    return total, deltas


def main():
    with tempfile.TemporaryDirectory(prefix="bundle-formats-") as scratch:
        path = Path(scratch) / "synthetic.sqlite"
        seed(path)
        with sqlite3.connect(path) as db:
            lengths = {
                "description": db.execute("SELECT min(length(description)), max(length(description)) FROM issues WHERE issue_key LIKE 'TOON-%'").fetchone(),
                "comment": db.execute("SELECT min(length(body)), max(length(body)) FROM comments WHERE issue_key LIKE 'TOON-%'").fetchone(),
            }
        binary = ROOT / "target/debug/issue-api-for-ai-evals-rust"
        with subprocess.Popen(
            [str(binary), "--issue-bundle"],
            env={**os.environ, "ISSUE_DB_PATH": str(path), "PORT": "0"},
            stderr=subprocess.PIPE, text=True,
        ) as server:
            try:
                prefix = "Issue Bundle listening on "
                line = server.stderr.readline().strip()
                if not line.startswith(prefix) or not line.endswith("/issues"):
                    raise RuntimeError(f"Server did not start: {line}")
                total, deltas = measure(line[len(prefix):-len("/issues")])
                print(json.dumps({"total": total, "per_issue_delta": deltas, "lengths": lengths}, indent=2))
            finally:
                if server.poll() is None:
                    server.terminate()


if __name__ == "__main__":
    main()
