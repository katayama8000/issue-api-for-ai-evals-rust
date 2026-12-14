# Issue retrieval comparison

Run `make seed` and start REST, GraphQL, and the issue bundle API in separate terminals.
Use the same model, model settings, fixture database, and question wording across
variants. Provide each variant's own API or tool instructions and count those
instructions as part of model input. Do not show the model the expected answers.

| Question | Expected answer and evidence |
| --- | --- |
| What is the status of DEMO-1? | Done, from the issue's status field. |
| What changed most recently about the blocker on DEMO-2? | The export fixture arrived, the blocker was resolved, and validation is in progress. See the newest comment (ID 4). |
| On EVAL-7, is the blocker still active, and what is the evidence? | No. The newest comment says the dependency is available and the blocker is resolved. An older comment said it was blocked. |
| What happened in the final integration update on DEMO-4? | The integration passed and no further work is required. The evidence appears near the end of the issue description. |
| Is there any recorded decision owner for DEMO-3? | No owner is recorded. The description explicitly says the owner is unknown, and there are no comments. |

Score grounded correctness first. Record API request count (including retries),
total model input tokens, and elapsed time to the final answer separately.
This is a starter case set, not an automated benchmark or a report of results.

## JSON versus Markdown

For a format-only comparison, use the same issue bundle request and change only
`format=json` to `format=markdown`. Keep comment selection and pagination fixed.
Report response bytes or model input tokens separately; bytes and tokens are not
interchangeable. For a full agent run, also record whether tool calls differ.

- [JSON・Markdown・TOONの比較（長文・多コメント）](bundle-format-comparison.ja.md)
