# Issue Bundle API

A read-only HTTP variant with a fixed response shape for AI issue retrieval.
Run from the workspace root:

```sh
cargo run -- --issue-bundle
curl -fsS 'http://127.0.0.1:3002/issues/DEMO-2/bundle?include_comments=true&limit=2'
```

Use `GET /issues` for the same paginated issue summaries as the REST baseline.
`GET /issues/{key}/bundle` always returns issue metadata and its full description.
With `include_comments=true`, it also returns a newest-first comment page in
`comments.items`. The optional `limit` (1–100, default 20) and `offset` (default 0)
apply only to that comment page. Use `comments.next_offset` to fetch more.
Without the flag, no comments are read from SQLite or included in the response.
Unknown issue keys return HTTP 404. All variants use the same SQLite fixtures.

## JSON, Markdown, and TOON

JSON remains the default (`format=json`). Use `format=markdown` for
`text/markdown` or `format=toon` for `text/toon`. All formats return the same issue
fields, original description, comments, and pagination metadata without
summarizing or truncating the text.

```sh
curl -fsS 'http://127.0.0.1:3002/issues/DEMO-2/bundle?include_comments=true&limit=2&format=markdown'
curl -fsS 'http://127.0.0.1:3002/issues/DEMO-2/bundle?include_comments=true&limit=2&format=toon'
```
