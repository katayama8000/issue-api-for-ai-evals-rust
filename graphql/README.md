# GraphQL Variant

Read-only issue retrieval through GraphQL using Rust, Axum, and
[async-graphql](https://async-graphql.github.io/async-graphql/en/index.html).
Run from the workspace root:

```sh
make seed
cargo run -- --graphql
```

The endpoint is `POST http://127.0.0.1:3001/graphql`. Run the REST baseline
separately on port 3000. Both variants use the same `issues.sqlite` by default;
set `ISSUE_DB_PATH` or `PORT` to override these values.

```sh
curl -fsS http://127.0.0.1:3001/graphql \
  -H 'Content-Type: application/json' \
  --data '{"query":"query Issue($key: String!) { issue(key: $key) { key title description comments(limit: 2) { items { author body } nextOffset } } }","variables":{"key":"DEMO-2"}}'
```

List summaries with `{ issues(limit: 2) { items { key title status } nextOffset } }`.
Both lists accept `limit` (1 to 100, default 20) and `offset` (default 0).
Use `nextOffset` to fetch the next page. A missing issue returns `null`;
an issue without comments returns an empty list. Descriptions and comments
are read from SQLite only when selected in the query.

```sh
cargo test --locked --workspace
```
