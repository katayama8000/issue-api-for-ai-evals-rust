use std::path::PathBuf;

use async_graphql::{
    ComplexObject, Context, EmptyMutation, EmptySubscription, Error, Request, Response, Result,
    Schema, SimpleObject, ID,
};
use axum::{extract::State, routing::post, Json, Router};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row};

#[cfg(test)]
const SEED: &str = include_str!("../../fixtures/seed.sql");
type IssueSchema = Schema<Query, EmptyMutation, EmptySubscription>;

#[derive(SimpleObject)]
#[graphql(complex)]
struct Issue {
    key: String,
    title: String,
    status: String,
    assignee: Option<String>,
    updated_at: String,
}

#[derive(SimpleObject)]
struct Comment {
    id: ID,
    author: String,
    body: String,
    created_at: String,
}

#[derive(SimpleObject)]
struct IssuePage {
    items: Vec<Issue>,
    next_offset: Option<i32>,
}

#[derive(SimpleObject)]
struct CommentPage {
    items: Vec<Comment>,
    next_offset: Option<i32>,
}

struct Page {
    limit: i32,
    offset: i32,
}

impl Page {
    fn new(limit: i32, offset: i32) -> Result<Self> {
        if !(1..=100).contains(&limit) {
            return Err(Error::new("limit must be between 1 and 100"));
        }
        if offset < 0 {
            return Err(Error::new("offset must be non-negative"));
        }
        Ok(Self { limit, offset })
    }

    fn finish<T>(&self, mut items: Vec<T>) -> Result<(Vec<T>, Option<i32>)> {
        let next = if items.len() > self.limit as usize {
            self.offset
                .checked_add(self.limit)
                .ok_or_else(|| Error::new("next offset exceeds the GraphQL Int range"))?
                .into()
        } else {
            None
        };
        items.truncate(self.limit as usize);
        Ok((items, next))
    }
}

async fn read_db<T, F>(ctx: &Context<'_>, query: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
{
    let path = ctx.data::<PathBuf>()?.clone();
    tokio::task::spawn_blocking(move || {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        query(&db)
    })
    .await
    .map_err(|error| {
        eprintln!("database worker failed: {error}");
        Error::new("database operation failed")
    })?
    .map_err(|error| {
        eprintln!("database query failed: {error}");
        Error::new("database operation failed")
    })
}

fn issue_row(row: &Row<'_>) -> rusqlite::Result<Issue> {
    Ok(Issue {
        key: row.get(0)?,
        title: row.get(1)?,
        status: row.get(2)?,
        assignee: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

#[ComplexObject]
impl Issue {
    async fn description(&self, ctx: &Context<'_>) -> Result<String> {
        let key = self.key.clone();
        read_db(ctx, move |db| {
            db.query_row(
                "SELECT description FROM issues WHERE issue_key = ?1",
                [key],
                |row| row.get(0),
            )
        })
        .await
    }

    async fn comments(
        &self,
        ctx: &Context<'_>,
        #[graphql(default = 20)] limit: i32,
        #[graphql(default)] offset: i32,
    ) -> Result<CommentPage> {
        let page = Page::new(limit, offset)?;
        let key = self.key.clone();
        let rows = read_db(ctx, move |db| {
            let mut stmt = db.prepare(
                "SELECT id, author, body, created_at FROM comments WHERE issue_key = ?1
                 ORDER BY created_at DESC, id DESC LIMIT ?2 OFFSET ?3",
            )?;
            let rows = stmt.query_map(params![key, limit + 1, offset], |row| {
                Ok(Comment {
                    id: ID::from(row.get::<_, i64>(0)?.to_string()),
                    author: row.get(1)?,
                    body: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })?;
            rows.collect()
        })
        .await?;
        let (items, next_offset) = page.finish(rows)?;
        Ok(CommentPage { items, next_offset })
    }
}

struct Query;

#[async_graphql::Object]
impl Query {
    async fn issue(&self, ctx: &Context<'_>, key: String) -> Result<Option<Issue>> {
        read_db(ctx, move |db| {
            db.query_row(
                "SELECT issue_key, title, status, assignee, updated_at FROM issues WHERE issue_key = ?1",
                [key],
                issue_row,
            )
            .optional()
        })
        .await
    }

    async fn issues(
        &self,
        ctx: &Context<'_>,
        #[graphql(default = 20)] limit: i32,
        #[graphql(default)] offset: i32,
    ) -> Result<IssuePage> {
        let page = Page::new(limit, offset)?;
        let rows = read_db(ctx, move |db| {
            let mut stmt = db.prepare(
                "SELECT issue_key, title, status, assignee, updated_at FROM issues
                 ORDER BY updated_at DESC, issue_key ASC LIMIT ?1 OFFSET ?2",
            )?;
            let rows = stmt.query_map(params![limit + 1, offset], issue_row)?;
            rows.collect()
        })
        .await?;
        let (items, next_offset) = page.finish(rows)?;
        Ok(IssuePage { items, next_offset })
    }
}

pub fn app(path: PathBuf) -> Router {
    let schema = Schema::build(Query, EmptyMutation, EmptySubscription)
        .limit_depth(12)
        .limit_complexity(500)
        .data(path)
        .finish();
    Router::new()
        .route("/graphql", post(execute))
        .with_state(schema)
}

async fn execute(
    State(schema): State<IssueSchema>,
    Json(request): Json<Request>,
) -> Json<Response> {
    Json(schema.execute(request).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{to_bytes, Body},
        http::{Request as HttpRequest, StatusCode},
    };
    use serde_json::{json, Value};
    use tower::ServiceExt;

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite");
        Connection::open(&path)
            .unwrap()
            .execute_batch(SEED)
            .unwrap();
        (dir, path)
    }

    async fn query(app: Router, payload: Value) -> Value {
        let request = HttpRequest::post("/graphql")
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string()))
            .unwrap();
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 100_000).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn reads_one_issue_with_paginated_comments_in_one_request() {
        let (_dir, path) = fixture();
        let body = query(app(path), json!({
            "query": "query Issue($key: String!) { issue(key: $key) { title description comments(limit: 1) { items { id body } nextOffset } } }",
            "operationName": "Issue",
            "variables": {"key": "DEMO-2"},
        })).await;
        assert!(body.get("errors").is_none(), "{body}");
        let issue = &body["data"]["issue"];
        assert!(issue["description"].as_str().unwrap().contains("blocked"));
        assert_eq!(issue["comments"]["items"][0]["id"], "4");
        assert_eq!(issue["comments"]["nextOffset"], 1);
        assert!(issue.get("assignee").is_none());
    }

    #[tokio::test]
    async fn lists_issues_and_distinguishes_missing_issues_from_empty_comments() {
        let (_dir, path) = fixture();
        let body = query(app(path), json!({
            "query": "{ issues(limit: 2, offset: 2) { items { key } nextOffset } missing: issue(key: \"MISSING\") { key } empty: issue(key: \"DEMO-3\") { comments { items { id } } } }"
        })).await;
        assert!(body.get("errors").is_none(), "{body}");
        assert_eq!(
            body["data"]["issues"]["items"],
            json!([{"key": "DEMO-3"}, {"key": "DEMO-4"}])
        );
        assert_eq!(body["data"]["issues"]["nextOffset"], Value::Null);
        assert_eq!(body["data"]["missing"], Value::Null);
        assert_eq!(body["data"]["empty"]["comments"]["items"], json!([]));
    }

    #[tokio::test]
    async fn skips_database_reads_for_unselected_descriptions_and_comments() {
        let (_dir, path) = fixture();
        Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE comments; ALTER TABLE issues DROP COLUMN description")
            .unwrap();
        let body = query(
            app(path),
            json!({
                "query": "{ issues(limit: 1) { items { key } } issue(key: \"DEMO-2\") { title } }"
            }),
        )
        .await;
        assert!(body.get("errors").is_none(), "{body}");
        assert_eq!(body["data"]["issues"]["items"][0]["key"], "DEMO-1");
        assert_eq!(
            body["data"]["issue"]["title"],
            "Wait for the fixture export"
        );
    }

    #[tokio::test]
    async fn rejects_invalid_pagination() {
        let (_dir, path) = fixture();
        let app = app(path);
        for payload in [
            json!({"query": "{ issues(limit: 101) { nextOffset } }"}),
            json!({"query": "{ issue(key: \"DEMO-2\") { comments(offset: -1) { nextOffset } } }"}),
        ] {
            let body = query(app.clone(), payload).await;
            assert!(body["errors"].as_array().is_some(), "{body}");
        }
    }
}
