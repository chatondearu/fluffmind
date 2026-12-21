//! The version store through the API (ADR-036 § 1–5, 8): one version per author session,
//! outside edits, moves, retention.

use std::path::Path;
use std::time::Duration;

use axum::body::Body;
use axum::http::Request;
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router_with_handle, Config, Handle};
use fluffmind_server::snapshot::{find_git, GitMode};
use rusqlite::Connection;
use serde_json::{json, Value};
use tower::ServiceExt;

mod history_trash;

const IDLE: Duration = Duration::from_millis(400);

struct Instance {
    app: Router,
    handle: Handle,
    data: tempfile::TempDir,
    vault: tempfile::TempDir,
}

fn entry(path: &Path, git: GitMode, history_days: Option<u32>) -> VaultEntry {
    VaultEntry {
        id: "default".into(),
        path: path.to_path_buf(),
        git,
        history_days,
        ..Default::default()
    }
}

fn start(data: &Path, entry: VaultEntry) -> (Router, Handle) {
    router_with_handle(Config {
        vaults: vec![entry],
        data_dir: Some(data.to_path_buf()),
        git: find_git(),
        snapshot_idle: IDLE,
        ..Default::default()
    })
    .unwrap()
}

fn instance() -> Instance {
    let data = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    let (app, handle) = start(data.path(), entry(vault.path(), GitMode::Off, None));
    Instance {
        app,
        handle,
        data,
        vault,
    }
}

impl Instance {
    async fn call(&self, method: &str, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("host", "127.0.0.1")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn save(&self, id: &str, content: &str) {
        let uri = format!("/core/v1/vaults/default/notes/{id}");
        let (status, body) = self.call("PUT", &uri, json!({ "content": content })).await;
        assert!(status == 200 || status == 201, "{status} {body}");
    }

    /// Ends every session and waits for the store.
    async fn end_sessions(&self) {
        self.handle.commit_pending().await;
    }

    /// `(path, via, author_name, text)` of each version, oldest first.
    fn versions(&self) -> Vec<(String, String, Option<String>, String)> {
        versions(self.data.path())
    }
}

fn versions(data: &Path) -> Vec<(String, String, Option<String>, String)> {
    let conn = Connection::open(data.join("history.db")).unwrap();
    let mut statement = conn
        .prepare(
            "SELECT n.path, v.via, v.author_name, b.data FROM version v JOIN note n ON n.id = v.note JOIN blob b ON b.hash = v.hash ORDER BY v.id",
        )
        .unwrap();
    let rows = statement
        .query_map([], |r| {
            let data: Vec<u8> = r.get(3)?;
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                String::from_utf8_lossy(&data).into_owned(),
            ))
        })
        .unwrap();
    rows.map(Result::unwrap).collect()
}

fn texts(rows: &[(String, String, Option<String>, String)]) -> Vec<&str> {
    rows.iter().map(|r| r.3.as_str()).collect()
}

/// ADR-036 § 9: list newest first with pages, read, restore as a labelled new version, 404s.
#[tokio::test(flavor = "multi_thread")]
async fn versions_are_listed_read_and_restored() {
    let t = instance();
    for text in ["one\n", "two\n", "three\n"] {
        t.save("a", text).await;
        t.end_sessions().await;
    }
    let (status, page) = t.call("GET", "/api/history?id=a&limit=2", json!({})).await;
    assert_eq!(status, 200, "{page}");
    let ids: Vec<i64> = page["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, [3, 2]);
    assert_eq!(page["versions"][0]["via"], "web");
    assert_eq!(page["next"], 2);
    let (_, rest) = t
        .call("GET", "/api/history?id=a&before=2&limit=2", json!({}))
        .await;
    assert_eq!(rest["versions"].as_array().unwrap().len(), 1);
    assert_eq!(rest["next"], Value::Null);

    let (_, one) = t.call("GET", "/api/history/1", json!({})).await;
    assert_eq!(
        (one["text"].as_str(), one["note"].as_str()),
        (Some("one\n"), Some("a"))
    );
    // A note that exists and was never versioned is empty; an unknown one or version is a 404.
    std::fs::write(t.vault.path().join("b.md"), "x").unwrap();
    let (status, empty) = t.call("GET", "/api/history?id=b", json!({})).await;
    assert_eq!((status, &empty["versions"]), (200, &json!([])));
    for uri in ["/api/history?id=nope", "/api/history/99", "/api/history/x"] {
        assert_eq!(t.call("GET", uri, json!({})).await.0, 404, "{uri}");
    }
    let (status, _) = t.call("GET", "/api/history", json!({})).await;
    assert_eq!(status, 400);

    // A restore writes the text, answers a new version labelled with its source, and runs no Git.
    let (_, now) = t
        .call("GET", "/core/v1/vaults/default/notes/a", json!({}))
        .await;
    let hash = now["contentHash"].as_str().map(str::to_string);
    let hash = hash.unwrap_or_else(|| {
        let text = std::fs::read(t.vault.path().join("a.md")).unwrap();
        format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(text))
    });
    let (status, done) = t
        .call(
            "POST",
            "/api/history/1/restore",
            json!({ "expectedContentHash": "0".repeat(64) }),
        )
        .await;
    assert_eq!((status, &done["reason"]), (409, &json!("conflict")));
    assert_eq!(done["contentHash"], hash);
    let (status, done) = t
        .call(
            "POST",
            "/api/history/1/restore",
            json!({ "expectedContentHash": hash }),
        )
        .await;
    assert_eq!(status, 200, "{done}");
    assert_eq!(done["version"], 4);
    assert_eq!(
        std::fs::read_to_string(t.vault.path().join("a.md")).unwrap(),
        "one\n"
    );
    assert!(!t.vault.path().join(".git").exists());
    let (_, list) = t.call("GET", "/api/history?id=a&limit=1", json!({})).await;
    assert_eq!(list["versions"][0]["label"], "restored 1");
    assert_eq!(list["versions"][0]["id"], 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn restoring_onto_a_deleted_note_is_gone() {
    let t = instance();
    t.save("a", "one\n").await;
    t.end_sessions().await;
    let (status, _) = t.call("DELETE", "/api/notes/a", json!({})).await;
    assert_eq!(status, 200);
    let (status, body) = t
        .call(
            "POST",
            "/api/history/1/restore",
            json!({ "expectedContentHash": "0".repeat(64) }),
        )
        .await;
    assert_eq!((status, &body["reason"]), (409, &json!("gone")));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_deletes_one_version_or_clears_a_note() {
    let t = instance();
    for text in ["one\n", "two\n"] {
        t.save("a", text).await;
        t.end_sessions().await;
    }
    let blobs = || {
        let conn = Connection::open(t.data.path().join("history.db")).unwrap();
        conn.query_row("SELECT COUNT(*) FROM blob", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    assert_eq!(blobs(), 2);
    assert_eq!(t.call("DELETE", "/api/history/1", json!({})).await.0, 200);
    assert_eq!(t.call("DELETE", "/api/history/1", json!({})).await.0, 404);
    assert_eq!(blobs(), 1);
    let (status, body) = t.call("DELETE", "/api/history?id=a", json!({})).await;
    assert_eq!((status, &body["removed"]), (200, &json!(1)));
    assert_eq!(blobs(), 0);
    // The file stays.
    assert_eq!(
        std::fs::read_to_string(t.vault.path().join("a.md")).unwrap(),
        "two\n"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn one_version_per_session_of_an_author() {
    let t = instance();
    for i in 0..10 {
        t.save("a", &format!("draft {i}\n")).await;
    }
    // The session ends by itself.
    tokio::time::sleep(IDLE * 3).await;
    let first = t.versions();
    assert_eq!(texts(&first), ["draft 9\n"]);
    assert_eq!(first[0].1, "web");
    assert!(first[0].2.as_deref().is_some_and(|name| !name.is_empty()));

    t.save("a", "second\n").await;
    t.end_sessions().await;
    assert_eq!(texts(&t.versions()), ["draft 9\n", "second\n"]);

    // A session that leaves the text as it was stores nothing.
    t.save("a", "other\n").await;
    t.save("a", "second\n").await;
    t.end_sessions().await;
    assert_eq!(texts(&t.versions()), ["draft 9\n", "second\n"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_outside_edit_is_kept_before_the_app_writes_over_it() {
    let t = instance();
    std::fs::write(t.vault.path().join("a.md"), "by hand\n").unwrap();
    t.save("a", "by the app\n").await;
    t.end_sessions().await;
    let rows = t.versions();
    assert_eq!(texts(&rows), ["by hand\n", "by the app\n"]);
    assert_eq!((rows[0].1.as_str(), &rows[0].2), ("outside", &None));
}

#[tokio::test(flavor = "multi_thread")]
async fn versions_follow_a_move() {
    let t = instance();
    t.save("old/a", "before\n").await;
    t.end_sessions().await;
    // Written, then moved with its folder, in one session.
    t.save("old/a", "after\n").await;
    let (status, body) = t
        .call(
            "PATCH",
            "/core/v1/vaults/default/folders/old",
            json!({ "newPath": "new" }),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    t.end_sessions().await;
    let rows = t.versions();
    assert_eq!(texts(&rows), ["before\n", "after\n"]);
    assert!(rows.iter().all(|r| r.0 == "new/a.md"), "{rows:?}");

    let (status, body) = t
        .call(
            "PATCH",
            "/core/v1/vaults/default/notes/new/a",
            json!({ "newId": "b" }),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    t.end_sessions().await;
    assert!(t.versions().iter().all(|r| r.0 == "b.md"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_vault_id_on_another_folder_starts_a_new_history() {
    let t = instance();
    t.save("a", "one\n").await;
    t.end_sessions().await;
    let other = tempfile::tempdir().unwrap();
    let (app, handle) = start(t.data.path(), entry(other.path(), GitMode::Off, None));
    let second = Instance {
        app,
        handle,
        data: t.data,
        vault: other,
    };
    second.save("a", "two\n").await;
    second.end_sessions().await;
    let conn = Connection::open(second.data.path().join("history.db")).unwrap();
    let notes: i64 = conn
        .query_row("SELECT COUNT(*) FROM note", [], |r| r.get(0))
        .unwrap();
    assert_eq!(notes, 2);
    assert!(second.vault.path().join("a.md").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_answers_when_the_store_cannot_open() {
    let data = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    std::fs::create_dir(data.path().join("history.db")).unwrap();
    let (app, handle) = start(data.path(), entry(vault.path(), GitMode::Off, None));
    let t = Instance {
        app,
        handle,
        data,
        vault,
    };
    t.save("a", "kept\n").await;
    t.end_sessions().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn retention_prunes_old_versions_but_never_the_latest() {
    let t = instance();
    for text in ["one\n", "two\n"] {
        t.save("a", text).await;
        t.end_sessions().await;
    }
    Connection::open(t.data.path().join("history.db"))
        .unwrap()
        .execute("UPDATE version SET at = 0", [])
        .unwrap();
    // Without Git: all kept. With Git the default is 30 days; an owner's value wins.
    for (git, days, left) in [
        (GitMode::Off, None, 2),
        (GitMode::Commit, Some(0), 2),
        (GitMode::Commit, None, 1),
    ] {
        let (_, handle) = start(t.data.path(), entry(t.vault.path(), git, days));
        handle.commit_pending().await;
        assert_eq!(versions(t.data.path()).len(), left, "{git:?} {days:?}");
    }
    assert_eq!(texts(&versions(t.data.path())), ["two\n"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_sets_the_retention() {
    let data = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    let text = format!(
        "[[vaults]]\nid = \"default\"\npath = {:?}\n",
        vault.path().to_string_lossy()
    );
    std::fs::write(data.path().join("fluffmind.toml"), text).unwrap();
    let (app, handle) = router_with_handle(Config {
        vaults: vec![entry(vault.path(), GitMode::Off, None)],
        data_dir: Some(data.path().to_path_buf()),
        editable_vaults: true,
        snapshot_idle: IDLE,
        ..Default::default()
    })
    .unwrap();
    let t = Instance {
        app,
        handle,
        data,
        vault,
    };
    let uri = "/api/vaults/default/history/settings";
    assert_eq!(
        t.call("GET", uri, json!({})).await,
        (200, json!({ "days": 0 }))
    );
    assert_eq!(
        t.call("PUT", uri, json!({ "days": 90 })).await,
        (200, json!({ "days": 90 }))
    );
    let saved = std::fs::read_to_string(t.data.path().join("fluffmind.toml")).unwrap();
    assert!(saved.contains("history_days = 90"), "{saved}");
    assert_eq!(t.call("PUT", uri, json!({ "days": -1 })).await.0, 400);
}
