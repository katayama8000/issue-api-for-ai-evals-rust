use std::{fmt::Write, path::PathBuf, sync::Arc};

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Options {
    #[serde(default)]
    include_comments: bool,
    limit: Option<u32>,
    #[serde(default)]
    offset: u32,
    #[serde(default)]
    format: Format,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    #[default]
    Json,
    Markdown,
    Toon,
}

#[derive(Serialize)]
struct IssueBundle {
    key: String,
    title: String,
    status: String,
    assignee: Option<String>,
    updated_at: String,
    description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    comments: Option<Comments>,
}

#[derive(Serialize)]
struct Comments {
    items: Vec<Comment>,
    next_offset: Option<u64>,
}

#[derive(Serialize)]
struct Comment {
    id: i64,
    author: String,
    body: String,
    created_at: String,
}

impl IssueBundle {
    fn markdown(&self) -> String {
        let mut out = String::new();
        writeln!(out, "# {}: {}", self.key, self.title).unwrap();
        writeln!(out, "- Status: {}", self.status).unwrap();
        writeln!(
            out,
            "- Assignee: {}",
            self.assignee.as_deref().unwrap_or("null")
        )
        .unwrap();
        writeln!(out, "- Updated at: {}", self.updated_at).unwrap();
        out.push_str("\n## Description\n");
        write_block(&mut out, &self.description);

        if let Some(comments) = &self.comments {
            out.push_str("\n## Comments\n");
            if comments.items.is_empty() {
                out.push_str("No comments.\n");
            }
            for comment in &comments.items {
                writeln!(
                    out,
                    "\n### Comment #{}\n- Author: {}\n- Created at: {}",
                    comment.id, comment.author, comment.created_at
                )
                .unwrap();
                write_block(&mut out, &comment.body);
            }
            match comments.next_offset {
                Some(offset) => writeln!(out, "\nNext comment offset: {offset}").unwrap(),
                None => out.push_str("\nNext comment offset: null\n"),
            }
        }
        out
    }
}

fn write_block(out: &mut String, text: &str) {
    let longest_run = text.split(|c| c != '~').map(str::len).max().unwrap_or(0);
    let fence = "~".repeat((longest_run + 1).max(3));
    writeln!(out, "{fence}").unwrap();
    out.push_str(text);
    if !text.ends_with('\n') {
        out.push('\n');
    }
    writeln!(out, "{fence}").unwrap();
}

#[derive(Serialize)]
struct ApiError {
    error: &'static str,
}

fn error(status: StatusCode, message: &'static str) -> Response {
    (status, Json(ApiError { error: message })).into_response()
}

fn read_bundle(
    db: &Connection,
    key: &str,
    options: Options,
    limit: u32,
) -> rusqlite::Result<Option<IssueBundle>> {
    let issue = db
        .query_row(
            "SELECT issue_key, title, status, assignee, updated_at, description
             FROM issues WHERE issue_key = ?1",
            [key],
            |row| {
                Ok(IssueBundle {
                    key: row.get(0)?,
                    title: row.get(1)?,
                    status: row.get(2)?,
                    assignee: row.get(3)?,
                    updated_at: row.get(4)?,
                    description: row.get(5)?,
                    comments: None,
                })
            },
        )
        .optional()?;
    let Some(mut issue) = issue else {
        return Ok(None);
    };
    if options.include_comments {
        let mut stmt = db.prepare(
            "SELECT id, author, body, created_at FROM comments WHERE issue_key = ?1
             ORDER BY created_at DESC, id DESC LIMIT ?2 OFFSET ?3",
        )?;
        let mut items = stmt
            .query_map(params![key, limit + 1, options.offset], |row| {
                Ok(Comment {
                    id: row.get(0)?,
                    author: row.get(1)?,
                    body: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next_offset =
            (items.len() > limit as usize).then(|| u64::from(options.offset) + u64::from(limit));
        items.truncate(limit as usize);
        issue.comments = Some(Comments { items, next_offset });
    }
    Ok(Some(issue))
}

async fn get_issue_bundle(
    State(path): State<Arc<PathBuf>>,
    Path(key): Path<String>,
    Query(options): Query<Options>,
) -> Response {
    let limit = options.limit.unwrap_or(20);
    if !(1..=100).contains(&limit) {
        return error(StatusCode::BAD_REQUEST, "limit must be between 1 and 100");
    }
    if !options.include_comments && (options.limit.is_some() || options.offset != 0) {
        return error(
            StatusCode::BAD_REQUEST,
            "comment pagination requires include_comments=true",
        );
    }

    let format = options.format;
    let result = tokio::task::spawn_blocking(move || {
        let mut db = Connection::open_with_flags(path.as_path(), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let tx = db.transaction()?;
        let issue = read_bundle(&tx, &key, options, limit)?;
        tx.commit()?;
        Ok::<_, rusqlite::Error>(issue)
    })
    .await;

    match result {
        Ok(Ok(Some(issue))) => match format {
            Format::Json => Json(issue).into_response(),
            Format::Markdown => (
                [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
                issue.markdown(),
            )
                .into_response(),
            Format::Toon => match toon_format::encode_default(&issue) {
                Ok(body) => {
                    ([(header::CONTENT_TYPE, "text/toon; charset=utf-8")], body).into_response()
                }
                Err(err) => {
                    eprintln!("TOON response encoding failed: {err}");
                    error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "response encoding failed",
                    )
                }
            },
        },
        Ok(Ok(None)) => error(StatusCode::NOT_FOUND, "issue not found"),
        result => {
            match result {
                Ok(Err(error)) => eprintln!("database query failed: {error}"),
                Err(error) => eprintln!("database worker failed: {error}"),
                _ => unreachable!(),
            }
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "database operation failed",
            )
        }
    }
}

pub fn app(path: PathBuf) -> Router {
    issue_api_rest::list_router(path.clone()).merge(
        Router::new()
            .route("/issues/{key}/bundle", get(get_issue_bundle))
            .with_state(Arc::new(path)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{to_bytes, Body},
        http::Request,
    };
    use serde_json::{json, Value};
    use tower::ServiceExt;

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("fixtures.sqlite");
        Connection::open(&db)
            .unwrap()
            .execute_batch(include_str!("../../fixtures/seed.sql"))
            .unwrap();
        (dir, db)
    }

    async fn get(app: Router, uri: &str) -> (StatusCode, Value) {
        let req = Request::builder().uri(uri).body(Body::empty()).unwrap();
        let response = app.oneshot(req).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 100_000).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn returns_full_description_without_reading_unrequested_comments() {
        let (_dir, path) = fixture();
        Connection::open(&path)
            .unwrap()
            .execute("DROP TABLE comments", [])
            .unwrap();
        let (status, body) = get(app(path), "/issues/DEMO-4/bundle").await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            body["description"]
                .as_str()
                .unwrap()
                .find("Final update")
                .unwrap()
                > 1000
        );
        assert!(body.get("comments").is_none());
    }

    #[tokio::test]
    async fn returns_latest_comments_and_supports_pagination_and_empty_comments() {
        let (_dir, path) = fixture();
        let app = app(path);
        let (status, first) = get(
            app.clone(),
            "/issues/DEMO-2/bundle?include_comments=true&limit=1",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(first["comments"]["items"][0]["id"], 4);
        assert_eq!(first["comments"]["next_offset"], 1);
        let (_, second) = get(
            app.clone(),
            "/issues/DEMO-2/bundle?include_comments=true&limit=1&offset=1",
        )
        .await;
        assert_eq!(second["comments"]["items"][0]["id"], 3);
        assert!(second["comments"]["next_offset"].is_null());
        let (_, empty) = get(app, "/issues/DEMO-3/bundle?include_comments=true").await;
        assert_eq!(empty["comments"]["items"], json!([]));
    }

    #[tokio::test]
    async fn keeps_discovery_and_rejects_missing_issues_and_invalid_pagination() {
        let (_dir, path) = fixture();
        let app = app(path);
        let (_, list) = get(app.clone(), "/issues?limit=1").await;
        assert_eq!(list["items"][0]["key"], "DEMO-1");
        assert_eq!(
            get(app.clone(), "/issues/MISSING/bundle").await.0,
            StatusCode::NOT_FOUND
        );
        for uri in [
            "/issues/DEMO-1/bundle?include_comments=true&limit=101",
            "/issues/DEMO-1/bundle?limit=1",
        ] {
            assert_eq!(get(app.clone(), uri).await.0, StatusCode::BAD_REQUEST);
        }
    }
    async fn get_markdown(app: Router, uri: &str) -> String {
        let req = Request::builder().uri(uri).body(Body::empty()).unwrap();
        let response = app.oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/markdown; charset=utf-8"
        );
        let bytes = to_bytes(response.into_body(), 100_000).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn returns_the_same_issue_and_comment_page_as_json() {
        let (_dir, path) = fixture();
        Connection::open(&path)
            .unwrap()
            .execute(
                "UPDATE comments SET body = ?1 WHERE id = 4",
                ["First line\n~~~~\nLast line"],
            )
            .unwrap();
        let app = app(path);
        let uri = "/issues/DEMO-2/bundle?include_comments=true&limit=1";
        let (_, json) = get(app.clone(), &format!("{uri}&format=json")).await;
        let markdown = get_markdown(app, &format!("{uri}&format=markdown")).await;
        assert!(markdown.contains(&format!(
            "# {}: {}",
            json["key"].as_str().unwrap(),
            json["title"].as_str().unwrap()
        )));
        for (name, label) in [
            ("status", "Status"),
            ("assignee", "Assignee"),
            ("updated_at", "Updated at"),
        ] {
            assert!(markdown.contains(&format!("- {label}: {}", json[name].as_str().unwrap())));
        }
        assert!(markdown.contains(json["description"].as_str().unwrap()));
        let comment = &json["comments"]["items"][0];
        assert!(markdown.contains(&format!("### Comment #{}", comment["id"])));
        assert!(markdown.contains(comment["author"].as_str().unwrap()));
        assert!(markdown.contains(comment["created_at"].as_str().unwrap()));
        assert!(markdown.contains(&format!(
            "~~~~~\n{}\n~~~~~",
            comment["body"].as_str().unwrap()
        )));
        assert!(markdown.contains(&format!(
            "Next comment offset: {}",
            json["comments"]["next_offset"]
        )));
    }

    #[tokio::test]
    async fn toon_round_trips_to_the_same_json() {
        let (_dir, path) = fixture();
        Connection::open(&path)
            .unwrap()
            .execute(
                "UPDATE comments SET body = ?1 WHERE id = 4",
                [r#"日本語, "引用""#.to_string() + "\n  key: null\n項目[2]{a,b}:\n"],
            )
            .unwrap();
        let app = app(path);
        for uri in [
            "/issues/DEMO-2/bundle?include_comments=true&limit=1",
            "/issues/DEMO-2/bundle?include_comments=true&limit=1&offset=1",
            "/issues/DEMO-3/bundle?include_comments=true",
            "/issues/DEMO-3/bundle?include_comments=false",
        ] {
            let (status, json) = get(app.clone(), uri).await;
            assert_eq!(status, StatusCode::OK);
            let request = Request::builder()
                .uri(format!("{uri}&format=toon"))
                .body(Body::empty())
                .unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                response.headers()[header::CONTENT_TYPE],
                "text/toon; charset=utf-8"
            );
            let bytes = to_bytes(response.into_body(), 100_000).await.unwrap();
            let decoded: Value =
                toon_format::decode_default(std::str::from_utf8(&bytes).unwrap()).unwrap();
            assert_eq!(decoded, json, "{uri}");
        }
    }

    #[tokio::test]
    async fn distinguishes_unrequested_and_empty_comment_pages_in_markdown() {
        let (_dir, path) = fixture();
        let app = app(path);
        let uri = "/issues/DEMO-3/bundle?format=markdown";
        let omitted = get_markdown(app.clone(), uri).await;
        assert!(omitted.contains("- Assignee: null"));
        assert!(!omitted.contains("## Comments"));
        let empty = get_markdown(app.clone(), &format!("{uri}&include_comments=true")).await;
        assert!(empty.contains("No comments."));
        assert!(empty.contains("Next comment offset: null"));
        let req = Request::builder()
            .uri("/issues/DEMO-3/bundle?format=csv")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.oneshot(req).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }
}
