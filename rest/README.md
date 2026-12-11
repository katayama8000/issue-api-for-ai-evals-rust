# AI Issue API

A plain, read-only REST baseline for experimenting with how an AI retrieves issue
information. It uses Rust, Axum, and a local SQLite database. It does not call
Backlog, run an AI model, or require Docker, credentials, or external services.

## Run locally

Run from the workspace root.

```sh
cargo run -- --rest
```

The server listens on `http://127.0.0.1:3000` and creates and seeds
`issues.sqlite` in the current directory. The fixtures are synthetic. To use a
different file or port, set `ISSUE_DB_PATH` or `PORT` before running.

## Endpoints

| Method | Path | Response |
| --- | --- | --- |
| GET | `/issues` | Issue summaries, newest update first. No descriptions or comments. |
| GET | `/issues/{key}` | One issue, including its full description. No comments. |
| GET | `/issues/{key}/comments` | Comments for one issue, newest first. |

List responses contain `items` and `next_offset`. Both list endpoints accept
`limit` (default 20, maximum 100) and `offset` (default 0). Follow
`next_offset` until it is `null`. An unknown issue key returns HTTP 404.

```sh
curl -fsS 'http://127.0.0.1:3000/issues?limit=2'
curl -fsS 'http://127.0.0.1:3000/issues/DEMO-4'
curl -fsS 'http://127.0.0.1:3000/issues/DEMO-2/comments'
```

The fixtures cover a blocker resolved in a later comment, a decision with
an unknown owner, and an update that appears late in an issue description.
The same fixtures can be reused for future endpoint comparisons.

## Test

```sh
cargo test -p issue-api-rest
```
