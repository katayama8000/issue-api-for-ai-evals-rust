use std::{path::PathBuf, sync::Arc};

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

#[cfg(test)]
const SEED: &str = include_str!("../../fixtures/seed.sql");

#[derive(Serialize)]
struct IssueSummary {
    key: String,
    title: String,
    status: String,
    assignee: Option<String>,
    updated_at: String,
}

#[derive(Serialize)]
struct Issue {
    #[serde(flatten)]
    summary: IssueSummary,
    description: String,
}

#[derive(Serialize)]
struct Comment {
    id: i64,
    author: String,
    body: String,
    created_at: String,
}

#[derive(Deserialize)]
struct PageQuery {
    #[serde(default = "default_limit")]
    limit: u32,
    #[serde(default)]
    offset: u32,
}

fn default_limit() -> u32 {
    20
}

impl PageQuery {
    fn validate(&self) -> Result<(), ApiError> {
        if (1..=100).contains(&self.limit) {
            Ok(())
        } else {
            Err(ApiError::BadLimit)
        }
    }

    fn finish<T>(&self, mut items: Vec<T>) -> Page<T> {
        let has_more = items.len() > self.limit as usize;
        items.truncate(self.limit as usize);
        Page {
            items,
            next_offset: has_more.then(|| u64::from(self.offset) + u64::from(self.limit)),
        }
    }
}

#[derive(Serialize)]
struct Page<T> {
    items: Vec<T>,
    next_offset: Option<u64>,
}

#[derive(Debug)]
enum ApiError {
    BadLimit,
    NotFound,
    Database,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::BadLimit => (StatusCode::BAD_REQUEST, "limit must be between 1 and 100"),
            Self::NotFound => (StatusCode::NOT_FOUND, "issue not found"),
            Self::Database => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "database operation failed",
            ),
        };

        (status, Json(ErrorBody { error })).into_response()
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
}

type DatabasePath = Arc<PathBuf>;

async fn read_db<T, F>(path: DatabasePath, query: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let db = Connection::open_with_flags(path.as_path(), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        query(&db)
    })
    .await
    .map_err(|error| {
        eprintln!("database worker failed: {error}");
        ApiError::Database
    })?
    .map_err(|error| {
        eprintln!("database query failed: {error}");
        ApiError::Database
    })
}

fn issue_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<IssueSummary> {
    Ok(IssueSummary {
        key: row.get(0)?,
        title: row.get(1)?,
        status: row.get(2)?,
        assignee: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

async fn list_issues(
    State(db): State<DatabasePath>,
    Query(page): Query<PageQuery>,
) -> Result<Json<Page<IssueSummary>>, ApiError> {
    page.validate()?;
    read_db(db, move |db| {
        let mut stmt = db.prepare(
            "SELECT issue_key, title, status, assignee, updated_at FROM issues
             ORDER BY updated_at DESC, issue_key ASC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt
            .query_map(params![page.limit + 1, page.offset], issue_summary)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Json(page.finish(rows)))
    })
    .await
}

async fn get_issue(
    State(db): State<DatabasePath>,
    Path(key): Path<String>,
) -> Result<Json<Issue>, ApiError> {
    read_db(db, move |db| {
        db.query_row(
            "SELECT issue_key, title, status, assignee, updated_at, description
             FROM issues WHERE issue_key = ?1",
            [key],
            |row| {
                Ok(Issue {
                    summary: issue_summary(row)?,
                    description: row.get(5)?,
                })
            },
        )
        .optional()
    })
    .await?
    .map(Json)
    .ok_or(ApiError::NotFound)
}

async fn list_comments(
    State(db): State<DatabasePath>,
    Path(key): Path<String>,
    Query(page): Query<PageQuery>,
) -> Result<Json<Page<Comment>>, ApiError> {
    page.validate()?;
    read_db(db, move |db| {
        let exists = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM issues WHERE issue_key = ?1)",
            [&key],
            |row| row.get::<_, bool>(0),
        )?;
        if !exists {
            return Ok(None);
        }
        let mut stmt = db.prepare(
            "SELECT id, author, body, created_at FROM comments WHERE issue_key = ?1
             ORDER BY created_at DESC, id DESC LIMIT ?2 OFFSET ?3",
        )?;
        let rows = stmt
            .query_map(params![key, page.limit + 1, page.offset], |row| {
                Ok(Comment {
                    id: row.get(0)?,
                    author: row.get(1)?,
                    body: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Some(Json(page.finish(rows))))
    })
    .await?
    .ok_or(ApiError::NotFound)
}

pub fn list_router(database_path: PathBuf) -> Router {
    Router::new()
        .route("/issues", get(list_issues))
        .with_state(Arc::new(database_path))
}

pub fn app(database_path: PathBuf) -> Router {
    list_router(database_path.clone()).merge(
        Router::new()
            .route("/issues/{key}", get(get_issue))
            .route("/issues/{key}/comments", get(list_comments))
            .with_state(Arc::new(database_path)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{to_bytes, Body},
        http::Request,
    };
    use serde_json::Value;
    use tower::ServiceExt;

    fn fixture() -> (tempfile::TempDir, Router) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("fixture.sqlite");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(SEED).unwrap();
        db.execute_batch(SEED).unwrap();
        (directory, app(path))
    }

    async fn get_json(app: Router, uri: &str) -> (StatusCode, Value) {
        let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        let response = app.oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, 100_000).await.unwrap();
        (parts.status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn lists_only_summaries_with_stable_pagination() {
        let (_directory, app) = fixture();
        let (status, first) = get_json(app.clone(), "/issues?limit=2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(first["items"][0]["key"], "DEMO-1");
        assert!(first["items"][0].get("description").is_none());
        assert_eq!(first["next_offset"], 2);
        let (_, second) = get_json(app, "/issues?limit=2&offset=2").await;
        assert_eq!(second["items"][0]["key"], "DEMO-3");
        assert_eq!(second["items"].as_array().unwrap().len(), 2);
        assert!(second["next_offset"].is_null());
    }

    #[tokio::test]
    async fn returns_the_full_issue_description() {
        let (_directory, app) = fixture();
        let (status, issue) = get_json(app, "/issues/DEMO-4").await;
        assert_eq!(status, StatusCode::OK);
        let body = issue["description"].as_str().unwrap();
        assert!(body.find("Final update").unwrap() > 1_000);
    }

    #[tokio::test]
    async fn returns_latest_comments_first_and_supports_an_empty_list() {
        let (_directory, app) = fixture();
        let (status, latest) = get_json(app.clone(), "/issues/DEMO-2/comments?limit=1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(latest["items"][0]["id"], 4);
        assert_eq!(latest["next_offset"], 1);
        let (_, empty) = get_json(app, "/issues/DEMO-3/comments").await;
        assert!(empty["items"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn rejects_missing_issues_and_invalid_page_sizes() {
        let (_directory, app) = fixture();
        for path in ["/issues/DEMO-99", "/issues/DEMO-99/comments"] {
            assert_eq!(get_json(app.clone(), path).await.0, StatusCode::NOT_FOUND);
        }
        for path in ["/issues?limit=0", "/issues/DEMO-1/comments?limit=101"] {
            assert_eq!(get_json(app.clone(), path).await.0, StatusCode::BAD_REQUEST);
        }
    }
}
