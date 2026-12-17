//! Per-author commits and the in-memory replay over temp repositories and the host `git`.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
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

fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn web(author: Author) -> Actor {
    Actor {
        author,
        via: Some(Via::Web),
    }
}

fn file(path: &str) -> Change {
    Change::file(path.into())
}

/// Accounts 1 and 2 in `data`'s `fluffmind.db`.
fn accounts(data: &Path) -> Arc<Store> {
    let store = Store::open(data).unwrap();
    for (id, email) in [(1, "bob@secret.test"), (2, "alice@secret.test")] {
        store
            .conn()
            .execute(
                "INSERT INTO user (id, email, name, admin, created_at) VALUES (?1, ?2, 'n', 0, 0)",
                rusqlite::params![id, email],
            )
            .unwrap();
    }
    Arc::new(store)
}

fn snapshotter(vault: &Path, data: &Path, mode: GitMode, idle: Duration) -> Arc<Snapshotter> {
    Arc::new(
        Snapshotter::new(mode, find_git(), false, vault.into(), idle, Arc::default())
            .with_instance(Some("test-instance".into()))
            .with_authors("notes", Some(accounts(data))),
    )
}

/// `subject|author email` of each commit, newest first.
fn log(dir: &Path) -> Vec<String> {
    git(dir, &["log", "--format=%s|%ae"])
        .lines()
        .map(str::to_string)
        .collect()
}

#[tokio::test]
async fn each_author_gets_a_commit_and_a_shared_note_names_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let vault = dir.path();
    git(vault, &["init", "-q", "-b", "main"]);
    let s = snapshotter(vault, data.path(), GitMode::Commit, Duration::from_secs(60));

    write(vault, "a.md", "a");
    s.touched(&web(Author::User(1)), &[file("a.md")]);
    write(vault, "shared.md", "1");
    s.touched(&web(Author::User(1)), &[file("shared.md")]);
    write(vault, "shared.md", "2");
    s.touched(&web(Author::User(2)), &[file("shared.md")]);
    write(vault, "we[i]rd *.md", "w");
    s.touched(&web(Author::User(2)), &[file("we[i]rd *.md")]);
    // Created then deleted before the commit: nothing to add, nothing fails.
    s.touched(&web(Author::User(2)), &[file("gone.md")]);
    // Written outside the app.
    write(vault, "outside.md", "o");
    assert_eq!(s.status().status, "pending");
    assert_eq!(s.run().await.status, "clean");

    let all = git(vault, &["log", "--format=%ae %ce%n%B"]);
    assert!(!all.contains("secret.test"), "{all}");
    assert!(all.contains("test-instance@fluffmind.invalid"), "{all}");
    assert!(all.contains("Co-authored-by: "), "{all}");
    assert!(all.contains("Fluffmind-Via: web"), "{all}");
    assert_eq!(log(vault).len(), 3, "{all}");
    let shared = git(vault, &["log", "--format=%B", "--", "shared.md"]);
    assert!(shared.contains("Co-authored-by: "), "{shared}");
    assert!(git(vault, &["log", "--format=%ae", "--", "outside.md"]).starts_with("test-instance@"));
}

#[tokio::test]
async fn an_author_still_writing_waits_and_a_folder_never_takes_their_note() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let vault = dir.path();
    git(vault, &["init", "-q", "-b", "main"]);
    let s = snapshotter(vault, data.path(), GitMode::Commit, Duration::from_secs(1));

    write(vault, "x/b.md", "b");
    let folder = Change {
        path: "x".into(),
        from: None,
        folder: true,
    };
    s.touched(&web(Author::User(1)), &[folder]);
    tokio::time::sleep(Duration::from_millis(600)).await;
    write(vault, "x/a.md", "a");
    s.touched(&web(Author::User(2)), &[file("x/a.md")]);
    // Author 1 is idle, author 2 is not.
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(git(vault, &["ls-files"]), "x/b.md");
    assert_eq!(s.status().status, "pending");
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(git(vault, &["ls-files"]), "x/a.md\nx/b.md");
    assert_eq!(s.status().status, "clean");
}

#[tokio::test]
async fn a_move_is_one_commit_with_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let vault = dir.path();
    git(vault, &["init", "-q", "-b", "main"]);
    write(vault, "a.md", "some text that stays\n");
    write(vault, "link.md", "[[a]]\n");
    git(vault, &["add", "-A"]);
    git(vault, &["commit", "-q", "-m", "first"]);
    let s = snapshotter(vault, data.path(), GitMode::Commit, Duration::from_secs(60));

    std::fs::rename(vault.join("a.md"), vault.join("b.md")).unwrap();
    write(vault, "link.md", "[[b]]\n");
    let moved = Change {
        path: "b.md".into(),
        from: Some("a.md".into()),
        folder: false,
    };
    s.touched(&web(Author::Owner), &[moved, file("a.md")]);
    s.touched(&web(Author::Owner), &[file("link.md")]);
    assert_eq!(s.run().await.status, "clean");
    assert_eq!(
        git(vault, &["log", "-1", "--format=%s"]),
        "Move a.md → b.md, update link.md"
    );
    assert_eq!(git(vault, &["rev-list", "--count", "HEAD"]), "2");
}

/// A vault and another clone of one bare remote holding `note.md`.
fn cloned(root: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    git(root, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
    git(root, &["clone", "-q", "remote.git", "other"]);
    let other = root.join("other");
    write(&other, "note.md", "base\n");
    git(&other, &["add", "-A"]);
    git(&other, &["commit", "-q", "-m", "base"]);
    git(&other, &["push", "-q", "origin", "HEAD:main"]);
    git(root, &["clone", "-q", "remote.git", "vault"]);
    (root.join("vault"), other)
}

fn push_theirs(other: &Path, path: &str, text: &str) {
    write(other, path, text);
    git(other, &["add", "-A"]);
    git(other, &["commit", "-q", "-m", "theirs"]);
    git(other, &["push", "-q", "origin", "HEAD:main"]);
}

#[tokio::test]
async fn a_conflict_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (vault, other) = cloned(dir.path());
    push_theirs(&other, "note.md", "theirs\n");
    let s = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));
    write(&vault, "note.md", "ours\n");
    s.touched(&web(Author::Owner), &[file("note.md")]);
    assert_eq!(s.run().await.status, "diverged");
    let head = git(&vault, &["rev-parse", "HEAD"]);
    assert_eq!(s.run().await.status, "diverged");
    assert_eq!(git(&vault, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&vault, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(vault.join("note.md")).unwrap(),
        "ours\n"
    );
    assert!(!vault.join(".git/fluffmind-replay").exists());
}

#[tokio::test]
async fn a_cut_checkout_is_finished_before_any_commit() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (vault, other) = cloned(dir.path());
    push_theirs(&other, "theirs.md", "theirs\n");
    git(&vault, &["fetch", "-q", "origin"]);
    let old = git(&vault, &["rev-parse", "HEAD"]);
    let onto = git(&vault, &["rev-parse", "origin/main"]);
    // As a crash left it: journaled, nothing checked out yet.
    std::fs::write(
        vault.join(".git/fluffmind-replay"),
        format!("{old} {onto}\n"),
    )
    .unwrap();
    let s = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));

    // A third content at a path the update writes: kept, and no commit.
    write(&vault, "theirs.md", "mine\n");
    s.recover_at_open();
    assert_eq!(s.status().status, "error");
    assert_eq!(s.run().await.status, "error");
    assert_eq!(git(&vault, &["rev-parse", "HEAD"]), old);

    std::fs::remove_file(vault.join("theirs.md")).unwrap();
    assert_eq!(s.run().await.status, "clean");
    assert_eq!(git(&vault, &["rev-parse", "HEAD"]), onto);
    assert_eq!(git(&vault, &["status", "--porcelain"]), "");
    assert!(!vault.join(".git/fluffmind-replay").exists());
}
