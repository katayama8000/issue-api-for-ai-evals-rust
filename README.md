# Issue API for AI Evals (Rust)

This project compares how AI clients retrieve issue data through different API styles.

| Directory | Purpose |
| --- | --- |
| [rest/](rest/) | Read-only REST baseline (implemented) |
| [graphql/](graphql/) | Read-only GraphQL variant |
| [issue-bundle/](issue-bundle/) | Issue bundle with optional comments |
| [fixtures/](fixtures/) | Shared synthetic SQLite fixtures |

From the workspace root, choose which API to start:

```sh
cargo run -- --rest       # REST on port 3000 (also the default)
cargo run -- --graphql    # GraphQL on port 3001
cargo run -- --issue-bundle    # Issue bundle on port 3002
cargo run -- --help
cargo test --workspace
```

To run the variants side by side, run one command in each terminal.
See each variant's README for examples and [evals/](evals/) for starter comparison cases.

## Issue bundle formats

After starting `cargo run -- --issue-bundle`, try all three formats:

```sh
curl -fsS 'http://127.0.0.1:3002/issues/DEMO-2/bundle?include_comments=true&limit=2'
curl -fsS 'http://127.0.0.1:3002/issues/DEMO-2/bundle?include_comments=true&limit=2&format=markdown'
curl -fsS 'http://127.0.0.1:3002/issues/DEMO-2/bundle?include_comments=true&limit=2&format=toon'
```

JSON is the default. Markdown and [TOON](https://toonformat.dev/) return the
same issue data, comments, IDs, and pagination information without summarizing
or truncating the text. See the [format comparison](evals/bundle-format-comparison.ja.md).

## Load or remove generated fixtures

From the workspace root (requires Make and Python 3):

```sh
make seed             # Add 1,000 synthetic issues, without duplicates on reruns
make clean-fixtures   # Remove only the generated batch
```

The batch includes issues with 0, 1, 3, 6, 12, or 24 comments, varying body
lengths, statuses, assignees, and dates. The four baseline issues are kept.
Both commands use `issues.sqlite` by default. Set `ISSUE_DB_PATH` to use the
same custom database as the API. Cleanup leaves the database file intact and
refuses to remove a generated issue if it has a separately added comment.
