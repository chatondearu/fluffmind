//! Snapshot commits are never signed, whatever the user's global Git config says. Its own test
//! binary with one test: it points `HOME` elsewhere.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use fluffmind_server::snapshot::{find_git, GitMode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "commit.gpgsign=false"])
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

async fn send(app: &Router, method: Method, uri: &str, body: Value) -> Value {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    assert!(
        status == StatusCode::OK || status == StatusCode::CREATED,
        "{status} {body}"
    );
    body
}

#[test]
fn commits_and_claims_ignore_commit_gpgsign() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    // A signer that always fails.
    std::fs::write(
        home.join(".gitconfig"),
        "[commit]\n\tgpgsign = true\n[gpg]\n\tprogram = false\n",
    )
    .unwrap();
    // Before any thread of the runtime exists.
    std::env::set_var("HOME", &home);
    std::env::remove_var("XDG_CONFIG_HOME");

    git(
        dir.path(),
        &["init", "-q", "--bare", "-b", "main", "remote.git"],
    );
    git(dir.path(), &["clone", "-q", "remote.git", "vault"]);
    let vault = dir.path().join("vault");
    git(&vault, &["checkout", "-q", "-B", "main"]);
    let data = dir.path().join("data");
    std::fs::create_dir(&data).unwrap();

    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let app = router(Config {
            vaults: vec![VaultEntry {
                id: "default".into(),
                path: vault.clone(),
                git: GitMode::Sync,
                ..Default::default()
            }],
            git: find_git(),
            data_dir: Some(data),
            ..Default::default()
        })
        .unwrap();
        let note = json!({ "content": "# N\n" });
        send(&app, Method::PUT, "/core/v1/vaults/default/notes/n", note).await;
        let body = send(
            &app,
            Method::POST,
            "/core/v1/vaults/default/snapshot",
            json!({}),
        )
        .await;
        assert_eq!(body["status"], "clean", "{body}");
        let body = send(
            &app,
            Method::POST,
            "/api/vaults/default/git/claim",
            json!({}),
        )
        .await;
        assert_eq!(body["snapshot"]["status"], "clean", "{body}");
    });
    assert_eq!(
        git(&vault, &["log", "--format=%s"]),
        "fluffmind: claim writer\nCreate n.md"
    );
}
