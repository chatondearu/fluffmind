//! Git snapshot (PLAN-043 R3) over temp repositories and the host `git`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use fluffmind_server::snapshot::{find_git, GitMode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const SNAPSHOT: &str = "/core/v1/vaults/default/snapshot";
const NOTES: &str = "/core/v1/vaults/default/notes";
const IDLE: Duration = Duration::from_millis(300);

fn app(vault: &Path, git: GitMode, git_init: bool, binary: Option<PathBuf>) -> Router {
    router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.to_path_buf(),
            git,
            git_init,
            ..Default::default()
        }],
        git: binary,
        snapshot_idle: IDLE,
        ..Default::default()
    })
    .unwrap()
}

fn host_git() -> Option<PathBuf> {
    Some(find_git().expect("these tests need git on PATH"))
}

async fn send(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn save(app: &Router, id: &str, content: &str) {
    let (status, body) = send(
        app,
        Method::PUT,
        &format!("{NOTES}/{id}"),
        Some(json!({ "content": content })),
    )
    .await;
    assert!(status.is_success(), "{status} {body}");
}

async fn status(app: &Router) -> Value {
    send(app, Method::GET, SNAPSHOT, None).await.1
}

async fn snapshot_now(app: &Router) -> Value {
    let (status, body) = send(app, Method::POST, SNAPSHOT, Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// Test-side git with a fixed identity; panics on failure.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

#[tokio::test]
async fn n_saves_make_one_commit_after_the_debounce() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path();
    git(vault, &["init", "-q", "-b", "main"]);
    let app = app(vault, GitMode::Commit, false, host_git());

    save(&app, "a", "# A\n").await;
    save(&app, "b", "# B\n").await;
    save(&app, "a", "# A2\n").await;
    assert_eq!(status(&app).await["status"], "pending");
    assert_eq!(git(vault, &["rev-list", "--all", "--count"]), "0");

    let start = Instant::now();
    while status(&app).await["status"] != "clean" {
        assert!(start.elapsed() < Duration::from_secs(10), "no snapshot");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(git(vault, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(
        git(vault, &["log", "-1", "--format=%s"]),
        "fluffmind snapshot"
    );
    assert_eq!(git(vault, &["show", "HEAD:a.md"]), "# A2");
    assert_eq!(git(vault, &["status", "--porcelain"]), "");

    // A delete is snapshotted too.
    let (code, _) = send(&app, Method::DELETE, &format!("{NOTES}/b"), None).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(snapshot_now(&app).await["status"], "clean");
    assert_eq!(git(vault, &["ls-files"]), "a.md");
    assert_eq!(git(vault, &["rev-list", "--count", "HEAD"]), "2");
}

/// A bare `remote.git` with `note.md` on `main`, and clones `vault` and `other`.
fn remote_with_clones(root: &Path) -> (PathBuf, PathBuf) {
    git(root, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
    git(root, &["clone", "-q", "remote.git", "seed"]);
    let seed = root.join("seed");
    write(&seed.join("note.md"), "# Base\n");
    git(&seed, &["add", "."]);
    git(&seed, &["commit", "-q", "-m", "base"]);
    git(&seed, &["push", "-q", "origin", "HEAD:main"]);
    git(root, &["clone", "-q", "remote.git", "vault"]);
    git(root, &["clone", "-q", "remote.git", "other"]);
    (root.join("vault"), root.join("other"))
}

#[tokio::test]
async fn sync_rebases_on_the_remote_and_pushes() {
    let dir = tempfile::tempdir().unwrap();
    let (vault, other) = remote_with_clones(dir.path());
    write(&other.join("theirs.md"), "# Theirs\n");
    git(&other, &["add", "."]);
    git(&other, &["commit", "-q", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "HEAD:main"]);

    let app = app(&vault, GitMode::Sync, false, host_git());
    save(&app, "mine", "# Mine\n").await;
    assert_eq!(snapshot_now(&app).await["status"], "clean");
    assert_eq!(
        std::fs::read_to_string(vault.join("theirs.md")).unwrap(),
        "# Theirs\n"
    );
    let remote = dir.path().join("remote.git");
    assert_eq!(
        git(&remote, &["log", "-1", "--format=%s", "main"]),
        "fluffmind snapshot"
    );
    assert_eq!(git(&remote, &["show", "main:mine.md"]), "# Mine");
}

#[tokio::test]
async fn a_rejected_push_keeps_the_local_commit_as_diverged() {
    let dir = tempfile::tempdir().unwrap();
    let (vault, other) = remote_with_clones(dir.path());
    // The vault's fetch no longer sees `main`: nothing to rebase on, so the push is the
    // first to learn that the remote moved on (as in a race with another device).
    git(
        &vault,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/none/*:refs/remotes/origin/none/*",
        ],
    );
    git(&vault, &["update-ref", "-d", "refs/remotes/origin/main"]);
    write(&other.join("theirs.md"), "# Theirs\n");
    git(&other, &["add", "."]);
    git(&other, &["commit", "-q", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "HEAD:main"]);

    let app = app(&vault, GitMode::Sync, false, host_git());
    save(&app, "mine", "# Mine\n").await;
    let body = snapshot_now(&app).await;
    assert_eq!(body["status"], "diverged", "{body}");
    assert!(body["message"].as_str().unwrap().contains("Push rejected"));
    assert_eq!(
        git(&vault, &["log", "-1", "--format=%s"]),
        "fluffmind snapshot"
    );
    assert_eq!(
        std::fs::read_to_string(vault.join("mine.md")).unwrap(),
        "# Mine\n"
    );
    assert!(!vault.join("theirs.md").exists());
}

#[tokio::test]
async fn a_conflicting_remote_keeps_the_local_commit_as_diverged() {
    let dir = tempfile::tempdir().unwrap();
    let (vault, other) = remote_with_clones(dir.path());
    write(&other.join("note.md"), "# Theirs\n");
    git(&other, &["commit", "-q", "-am", "theirs"]);
    git(&other, &["push", "-q", "origin", "HEAD:main"]);
    let remote = dir.path().join("remote.git");
    let remote_head = git(&remote, &["rev-parse", "main"]);

    let app = app(&vault, GitMode::Sync, false, host_git());
    save(&app, "note", "# Ours\n").await;
    let body = snapshot_now(&app).await;
    assert_eq!(body["status"], "diverged", "{body}");
    assert_eq!(status(&app).await["status"], "diverged");

    // Local commit kept, file untouched, no rebase left behind, remote unchanged.
    assert_eq!(
        std::fs::read_to_string(vault.join("note.md")).unwrap(),
        "# Ours\n"
    );
    assert_eq!(
        git(&vault, &["log", "-1", "--format=%s"]),
        "fluffmind snapshot"
    );
    assert_eq!(git(&vault, &["status", "--porcelain"]), "");
    assert!(!vault.join(".git/rebase-merge").exists());
    assert!(!vault.join(".git/rebase-apply").exists());
    assert_eq!(git(&remote, &["rev-parse", "main"]), remote_head);
}

#[tokio::test]
async fn a_vault_inside_another_repo_commits_only_its_subtree_and_never_nests() {
    let dir = tempfile::tempdir().unwrap();
    let outer = dir.path();
    git(outer, &["init", "-q", "-b", "main"]);
    write(&outer.join("README.md"), "outer\n");
    git(outer, &["add", "."]);
    git(outer, &["commit", "-q", "-m", "outer"]);
    write(&outer.join("staged.txt"), "not mine\n");
    git(outer, &["add", "staged.txt"]);
    std::fs::create_dir(outer.join("foam")).unwrap();

    // git_init = false: the enclosing repo is used as is.
    let app = app(&outer.join("foam"), GitMode::Commit, false, host_git());
    save(&app, "n", "# N\n").await;
    assert_eq!(snapshot_now(&app).await["status"], "clean");

    assert!(!outer.join("foam/.git").exists());
    assert_eq!(
        git(outer, &["show", "--name-only", "--format=", "HEAD"]),
        "foam/n.md"
    );
    assert_eq!(
        git(outer, &["diff", "--cached", "--name-only"]),
        "staged.txt"
    );
}

#[tokio::test]
async fn sync_never_rebases_or_pushes_an_enclosing_repo() {
    let dir = tempfile::tempdir().unwrap();
    let (project, other) = remote_with_clones(dir.path());
    write(&other.join("theirs.md"), "# Theirs\n");
    git(&other, &["add", "."]);
    git(&other, &["commit", "-q", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "HEAD:main"]);
    let remote = dir.path().join("remote.git");
    let remote_head = git(&remote, &["rev-parse", "main"]);
    let project_head = git(&project, &["rev-parse", "HEAD"]);
    std::fs::create_dir(project.join("foam")).unwrap();

    let app = app(&project.join("foam"), GitMode::Sync, false, host_git());
    save(&app, "n", "# N\n").await;
    let body = snapshot_now(&app).await;
    assert_eq!(body["status"], "error", "{body}");
    assert!(
        body["message"].as_str().unwrap().contains("top level"),
        "{body}"
    );

    // The subtree commit ran on top of the old head; nothing was rebased or pushed.
    assert_eq!(git(&project, &["rev-parse", "HEAD~1"]), project_head);
    assert_eq!(
        git(&project, &["show", "--name-only", "--format=", "HEAD"]),
        "foam/n.md"
    );
    assert!(!project.join("theirs.md").exists());
    assert_eq!(git(&remote, &["rev-parse", "main"]), remote_head);
}

/// A `pre-commit` hook and an fsmonitor hook that leave a marker when they run.
#[cfg(unix)]
#[tokio::test]
async fn repository_hooks_never_run() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    git(&vault, &["init", "-q", "-b", "main"]);
    let marker = dir.path().join("hook-ran");
    let hook = vault.join(".git/hooks/pre-commit");
    write(&hook, &format!("#!/bin/sh\ntouch '{}'\n", marker.display()));
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    // An allowlisted key does not block the snapshot.
    git(&vault, &["config", "core.autocrlf", "false"]);

    let app = app(&vault, GitMode::Commit, false, host_git());
    save(&app, "n", "# N\n").await;
    assert_eq!(snapshot_now(&app).await["status"], "clean");
    assert_eq!(
        git(&vault, &["log", "-1", "--format=%s"]),
        "fluffmind snapshot"
    );
    assert!(!marker.exists(), "a repository hook ran");
}

/// An executable script that leaves `<dir>/<name>.ran` when run; returns (script, marker).
#[cfg(unix)]
fn marker_script(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join(name);
    let marker = dir.join(format!("{name}.ran"));
    write(
        &script,
        &format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    );
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    (script, marker)
}

#[cfg(unix)]
#[tokio::test]
async fn repo_config_that_could_run_a_command_refuses_the_snapshot() {
    let cases: &[&[&str]] = &[&["commit.gpgsign", "gpg.program"], &["core.fsmonitor"]];
    for keys in cases {
        let dir = tempfile::tempdir().unwrap();
        let vault = dir.path().join("vault");
        std::fs::create_dir(&vault).unwrap();
        git(&vault, &["init", "-q", "-b", "main"]);
        let (script, marker) = marker_script(dir.path(), "cmd");
        for key in *keys {
            let value = if *key == "commit.gpgsign" {
                "true"
            } else {
                script.to_str().unwrap()
            };
            git(&vault, &["config", key, value]);
        }

        let app = app(&vault, GitMode::Commit, false, host_git());
        save(&app, "n", "# N\n").await;
        let body = snapshot_now(&app).await;
        assert_eq!(body["status"], "error", "{keys:?} {body}");
        let message = body["message"].as_str().unwrap();
        assert!(message.contains("Snapshot refused"), "{message}");
        assert!(keys.iter().any(|k| message.contains(k)), "{message}");
        // No command ran (checked first: the test's own `git` below honours the config),
        // nothing added, nothing committed.
        assert!(!marker.exists(), "{keys:?} ran a command");
        assert_eq!(git(&vault, &["rev-list", "--all", "--count"]), "0");
        assert_eq!(git(&vault, &["ls-files"]), "");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_credential_helper_refuses_a_sync_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let (vault, _) = remote_with_clones(dir.path());
    let (script, marker) = marker_script(dir.path(), "helper");
    git(
        &vault,
        &["config", "credential.helper", script.to_str().unwrap()],
    );
    let head = git(&vault, &["rev-parse", "HEAD"]);
    let remote = dir.path().join("remote.git");
    let remote_head = git(&remote, &["rev-parse", "main"]);

    let app = app(&vault, GitMode::Sync, false, host_git());
    save(&app, "n", "# N\n").await;
    let body = snapshot_now(&app).await;
    assert_eq!(body["status"], "error", "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .contains("credential.helper"),
        "{body}"
    );
    assert_eq!(git(&vault, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&remote, &["rev-parse", "main"]), remote_head);
    assert!(!marker.exists());
}

#[tokio::test]
async fn a_plain_folder_is_initialized_only_with_git_init() {
    let dir = tempfile::tempdir().unwrap();
    let app_without = app(dir.path(), GitMode::Commit, false, host_git());
    save(&app_without, "n", "# N\n").await;
    let body = snapshot_now(&app_without).await;
    assert_eq!(body["status"], "error");
    assert!(
        body["message"].as_str().unwrap().contains("git_init"),
        "{body}"
    );
    assert!(!dir.path().join(".git").exists());

    let app_with = app(dir.path(), GitMode::Commit, true, host_git());
    assert_eq!(snapshot_now(&app_with).await["status"], "clean");
    assert!(dir.path().join(".git").exists());
    assert_eq!(git(dir.path(), &["ls-files"]), "n.md");
}

#[tokio::test]
async fn no_git_on_path_reports_unavailable_and_saves_still_work() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), GitMode::Commit, false, None);
    save(&app, "n", "# N\n").await;
    assert_eq!(
        std::fs::read_to_string(dir.path().join("n.md")).unwrap(),
        "# N\n"
    );
    assert_eq!(status(&app).await["status"], "unavailable");
    assert_eq!(snapshot_now(&app).await["status"], "unavailable");
}

/// A fake `git` that logs its arguments to `calls.log`, then fails like a probe error.
#[cfg(unix)]
fn fake_git(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("git");
    let log = dir.join("calls.log");
    write(
        &script,
        &format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\necho 'fatal: detected dubious ownership in repository' >&2\nexit 128\n",
            log.display()
        ),
    );
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[cfg(unix)]
#[tokio::test]
async fn git_off_spawns_no_git() {
    let bin = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    let app = app(vault.path(), GitMode::Off, true, Some(fake_git(bin.path())));
    save(&app, "n", "# N\n").await;
    assert_eq!(snapshot_now(&app).await["status"], "off");
    assert_eq!(status(&app).await["mode"], "off");
    tokio::time::sleep(IDLE * 2).await;
    assert!(!bin.path().join("calls.log").exists(), "git was spawned");
}

#[cfg(unix)]
#[tokio::test]
async fn a_failing_probe_counts_as_inside_and_never_inits() {
    let bin = tempfile::tempdir().unwrap();
    let vault = tempfile::tempdir().unwrap();
    // git_init = true: even the opt-in must not init after a probe error.
    let app = app(
        vault.path(),
        GitMode::Commit,
        true,
        Some(fake_git(bin.path())),
    );
    save(&app, "n", "# N\n").await;
    let body = snapshot_now(&app).await;
    assert_eq!(body["status"], "error");
    assert!(
        body["message"].as_str().unwrap().contains("probe failed"),
        "{body}"
    );
    let calls = std::fs::read_to_string(bin.path().join("calls.log")).unwrap();
    assert!(!calls.contains("init"), "{calls}");
    assert!(!vault.path().join(".git").exists());
}

/// ADR-026 § 7: an upload is committed by the next snapshot; a temp file being streamed never
/// makes the vault look dirty (an empty commit would fail) nor gets committed.
#[tokio::test]
async fn an_upload_is_committed_and_a_streaming_temp_file_never_is() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path();
    git(vault, &["init", "-q", "-b", "main"]);
    write(&vault.join("index.md"), "# Index\n");
    git(vault, &["add", "-A"]);
    git(vault, &["commit", "-q", "-m", "first"]);
    let app = app(vault, GitMode::Commit, false, host_git());

    // Uploads in flight, as `fsio::temp_path` names them.
    write(&vault.join(".fluffmind-1-1.tmp"), "half");
    write(&vault.join("attachments/.fluffmind-1-2.tmp"), "half");
    let body = snapshot_now(&app).await;
    assert_eq!(body["status"], "clean", "{body}");
    assert_eq!(git(vault, &["rev-list", "--count", "HEAD"]), "1");

    let request = Request::post("/api/attachments?name=photo.png")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(&b"\x89PNG\r\n\x1a\n-bytes"[..]))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = snapshot_now(&app).await;
    assert_eq!(body["status"], "clean", "{body}");
    assert_eq!(git(vault, &["rev-list", "--count", "HEAD"]), "2");
    let tracked = git(vault, &["ls-files"]);
    assert!(
        tracked.lines().any(|f| f == "attachments/photo.png"),
        "{tracked}"
    );
    assert!(!tracked.contains(".tmp"), "{tracked}");
}
