# Design

## Goal

Evaluate which API design lets an AI retrieve the issue information it needs
most efficiently. Use a conventional REST API as the baseline and compare
other API styles against it.

## Decisions

- Keep the project local under `~/priv/issue-api-for-ai-evals-rust`.
- Use Rust and local SQLite. Run with the installed Rust toolchain; no Docker.
- Keep code, README files, and design notes in English. Keep code comments brief
  and ask before making a material design decision that has not been settled.
- Keep each API variant in its own directory. Reuse the same synthetic issue
  and comment fixtures so the variants can be compared on the same data.

## Variants

| Directory | Status | Scope |
| --- | --- | --- |
| `rest/` | Implemented | Conventional read-only REST baseline: issue list, issue detail, and comments as separate endpoints. |
| `graphql/` | Implemented | Read-only GraphQL for the same issue retrieval use cases. |
| `issue-bundle/` | Implemented | Fixed issue detail with optional paginated comments. |
| `fixtures/` | Shared | SQLite schema and synthetic data for the comparison. |

## Generated fixtures

- Provide one command to load 1,000 varied synthetic issues, including both
  issues with comments and issues without any. Include long descriptions,
  unassigned issues, and later comments that supersede earlier updates.
- Provide a separate cleanup command that removes only the generated fixtures
  without dropping the database or deleting baseline issues.
- Generate reproducible data so REST and GraphQL can be compared on the same
  issues. Run `make seed` to load the batch and `make clean-fixtures` to remove it.

## GraphQL comparison

- Expose a single endpoint at `POST /graphql` with `issue(key)` and paginated
  `issues`. Issue descriptions and paginated comments are optional selections.
- Read descriptions and comments only when selected. Keep the REST baseline
  unchanged and use the same SQLite database for both variants.
- Use separate localhost ports so the REST and GraphQL variants can run side
  by side. No AI benchmark runner is included yet.

## Startup

- Start any variant from the workspace root with `cargo run -- --rest`,
  `cargo run -- --graphql`, or `cargo run -- --issue-bundle`. With no flag, start only REST.
- To run variants side by side, start them in separate terminals. All retain
  their own default ports and the same database override.

## Issue bundle comparison

- Keep the three API variants in sibling directories.
- Reuse REST issue listing for discovery. Return issue metadata and the full
  description together. Only read and include comments when requested, with
  the same ordering and pagination as the REST baseline.
- Compare grounded accuracy before API request count, model input tokens, or
  elapsed time. Use the same model and fixtures for every variant. Starter
  questions and expected evidence live in `evals/README.md`.

## Issue bundle response formats

- Keep JSON as the default. Offer `format=markdown` and `format=toon` on the same endpoint.
- Keep selection, ordering, pagination, issue keys, comment IDs, and original
  text identical. Change only the representation, not the retrieval logic.
- Compare the same questions across the formats to measure the effect on grounded
  correctness and model input tokens without changing API call count.

## GitHub language statistics

- Include Markdown and SQL source files in GitHub's language breakdown using
  `.gitattributes`. Leave Rust detection unchanged.
- Keep the generated SQLite database out of Git; its schema and fixtures are
  represented by the SQL source.
