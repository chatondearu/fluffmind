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
                "INSERT OR IGNORE INTO user (id, email, name, admin, created_at) VALUES (?1, ?2, 'n', 0, 0)",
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

fn folder(path: &str, from: Option<&str>) -> Change {
    Change {
        path: path.into(),
        from: from.map(Into::into),
        folder: true,
    }
}

/// A repository with `files` committed, and its snapshotter.
fn committed(files: &[&str]) -> (tempfile::TempDir, tempfile::TempDir, Arc<Snapshotter>) {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    for path in files {
        write(dir.path(), path, &format!("{path} stays\n"));
    }
    git(dir.path(), &["add", "-A"]);
    git(
        dir.path(),
        &["commit", "-q", "--allow-empty", "-m", "first"],
    );
    let minute = Duration::from_secs(60);
    let s = snapshotter(dir.path(), data.path(), GitMode::Commit, minute);
    (dir, data, s)
}

fn profile(data: &Path, user: i64, name: &str) {
    Store::open(data)
        .unwrap()
        .conn()
        .execute(
            "INSERT INTO git_identity (user_id, name, email, pseudonym, pseudonym_email)
             VALUES (?1, ?2, ?2 || '@x', 'p', 'p@x')",
            rusqlite::params![user, name],
        )
        .unwrap();
}

#[tokio::test]
async fn a_folder_delete_or_move_belongs_to_who_made_it() {
    let (dir, data, s) = committed(&["docs/x.md", "old/y.md"]);
    let vault = dir.path();
    profile(data.path(), 1, "bob");
    profile(data.path(), 2, "alice");
    // Alice's uncommitted edits, then Bob moves one folder and deletes the other.
    for path in ["docs/x.md", "old/y.md"] {
        write(vault, path, &format!("{path} stays\nedited\n"));
        s.touched(&web(Author::User(2)), &[file(path)]);
    }
    std::fs::rename(vault.join("docs"), vault.join("arch")).unwrap();
    let moved = [folder("arch", Some("docs")), folder("docs", None)];
    s.touched(&web(Author::User(1)), &moved);
    std::fs::remove_dir_all(vault.join("old")).unwrap();
    s.touched(&web(Author::User(1)), &[folder("old", None)]);
    assert_eq!(s.run().await.status, "clean");
    assert_eq!(git(vault, &["rev-list", "--count", "HEAD"]), "2");
    let last = git(vault, &["log", "-1", "--format=%an%n%B"]);
    assert!(last.starts_with("bob\n"), "{last}");
    assert!(last.contains("Move docs → arch"), "{last}");
    assert!(last.contains("Co-authored-by: alice <alice@x>"), "{last}");
}

#[tokio::test]
async fn an_ignored_path_and_a_glob_name_take_nothing_else() {
    let (dir, _data, s) = committed(&[]);
    let vault = dir.path();
    write(vault, ".git/info/exclude", "ignored.md\n");
    write(vault, "ignored.md", "i");
    write(vault, "a*.md", "1");
    write(vault, "ab.md", "2");
    s.touched(&web(Author::User(1)), &[file("ignored.md"), file("a*.md")]);
    s.touched(&web(Author::User(2)), &[file("ab.md")]);
    assert_eq!(s.run().await.status, "clean");
    assert_eq!(git(vault, &["ls-files"]), "a*.md\nab.md");
    assert_eq!(git(vault, &["rev-list", "--count", "HEAD"]), "3");
}

#[tokio::test]
async fn a_sync_pull_is_the_instance_and_a_solo_owner_uses_the_repository_identity() {
    let (dir, _data, s) = committed(&[]);
    let vault = dir.path();
    git(vault, &["config", "user.name", "Repo Owner"]);
    git(vault, &["config", "user.email", "repo@owner.test"]);
    write(vault, "pulled.md", "p");
    s.touched(&Actor::INSTANCE, &[file("pulled.md")]);
    write(vault, "mine.md", "m");
    s.touched(&web(Author::Owner), &[file("mine.md")]);
    assert_eq!(s.run().await.status, "clean");
    let author = |path: &str| git(vault, &["log", "--format=%ae", "--", path]);
    assert_eq!(author("pulled.md"), "test-instance@fluffmind.invalid");
    assert_eq!(author("mine.md"), "repo@owner.test");
}

#[tokio::test]
async fn after_long_writes_a_short_pause_commits() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let vault = dir.path();
    git(vault, &["init", "-q", "-b", "main"]);
    let s = Snapshotter::new(
        GitMode::Commit,
        find_git(),
        false,
        vault.into(),
        Duration::from_secs(60),
        Arc::default(),
    )
    .with_authors("notes", Some(accounts(data.path())))
    .with_long_writes(Duration::from_millis(300), Duration::from_millis(200));
    let s = Arc::new(s);
    write(vault, "a.md", "1");
    s.touched(&web(Author::Owner), &[file("a.md")]);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(s.status().status, "pending");
    s.touched(&web(Author::Owner), &[file("a.md")]);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(s.status().status, "clean");
    assert_eq!(git(vault, &["ls-files"]), "a.md");
}

#[tokio::test]
async fn a_due_run_skips_a_writer_and_explicit_actions_do_not() {
    let (dir, _data, s) = committed(&[]);
    let vault = dir.path();
    for (n, path) in ["a.md", "b.md"].iter().enumerate() {
        write(vault, path, "x");
        s.touched(&web(Author::Owner), &[file(path)]);
        // The periodic check, while they still write.
        assert_eq!(s.run_due().await.status, "pending");
        let commits = git(vault, &["rev-list", "--count", "HEAD"]);
        assert_eq!(commits, (n + 1).to_string());
        let status = match n {
            0 => s.check_now().await,
            _ => s.apply().await,
        };
        assert_eq!(status.status, "clean");
    }
    assert_eq!(git(vault, &["ls-files"]), "a.md\nb.md");
}

#[tokio::test]
async fn a_shutdown_commits_without_the_network() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (vault, _other) = cloned(dir.path());
    // The remote is out of reach.
    let (remote, away) = (dir.path().join("remote.git"), dir.path().join("away"));
    std::fs::rename(&remote, &away).unwrap();
    let s = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));
    write(&vault, "a.md", "a");
    s.touched(&web(Author::Owner), &[file("a.md")]);
    s.shutdown().await;
    // A fetch would have left an error.
    assert_ne!(s.status().status, "error");
    let ahead = ["rev-list", "--count", "origin/main..HEAD"];
    assert_eq!(git(&vault, &ahead), "1");
    // A vault edit only reports it: the unpushed commit shows, nothing runs.
    let edited = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));
    edited.check_waiting(false);
    until(&edited, "pending").await;
    // Next start, the remote back: pushed, and what was never committed goes out too.
    std::fs::rename(&away, &remote).unwrap();
    write(&vault, "b.md", "b");
    let again = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));
    again.check_waiting(true);
    for _ in 0..200 {
        if git(&remote, &["log", "-1", "--format=%s", "main"]) == "Create b.md" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    until(&again, "clean").await;
    assert_eq!(git(&vault, &ahead), "0");
    assert_eq!(git(&vault, &["status", "--porcelain"]), "");
    assert_eq!(
        log(&vault)[0],
        "Create b.md|test-instance@fluffmind.invalid"
    );
}

#[tokio::test]
async fn a_shutdown_with_nothing_pending_waits_for_a_commit_in_progress() {
    let dir = tempfile::tempdir().unwrap();
    let writes: Arc<Mutex<()>> = Arc::default();
    let s = Snapshotter::new(
        GitMode::Commit,
        find_git(),
        false,
        dir.path().into(),
        Duration::from_secs(60),
        writes.clone(),
    );
    // As the run at vault open holds it during its `add` and `commit`.
    let committing = writes.lock().await;
    let wait = Duration::from_millis(200);
    assert!(tokio::time::timeout(wait, s.shutdown()).await.is_err());
    drop(committing);
    s.shutdown().await;
}

async fn until(s: &Snapshotter, status: &str) {
    for _ in 0..200 {
        if s.status().status == status {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("expected {status}, got {:?}", s.status());
}

#[tokio::test]
async fn remote_commits_wait_for_the_last_writer() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (vault, other) = cloned(dir.path());
    push_theirs(&other, "theirs.md", "theirs\n");
    let s = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));
    write(&vault, "a.md", "a");
    s.touched(&web(Author::User(1)), &[file("a.md")]);
    write(&vault, "b.md", "b");
    s.touched(&web(Author::User(2)), &[file("b.md")]);
    // Only author 1 is idle: committed, nothing brought in.
    let idle = Author::User(1);
    s.state
        .lock()
        .unwrap()
        .authors
        .get_mut(&idle)
        .unwrap()
        .expire();
    let ahead = ["rev-list", "--count", "origin/main..HEAD"];
    assert_eq!(s.run_due().await.status, "pending");
    assert!(!vault.join("theirs.md").exists());
    assert_eq!(git(&vault, &ahead), "1");
    assert_eq!(s.run().await.status, "clean");
    assert!(vault.join("theirs.md").exists());
    assert_eq!(git(&vault, &ahead), "0");
}

#[tokio::test]
async fn a_failed_ref_update_is_rolled_forward_without_a_commit() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (vault, other) = cloned(dir.path());
    push_theirs(&other, "theirs.md", "theirs\n");
    let old = git(&vault, &["rev-parse", "HEAD"]);
    let s = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));
    // The ref lock is held: `update-ref` fails after the files were written.
    write(&vault, ".git/refs/heads/main.lock", "");
    assert_eq!(s.run().await.status, "error");
    assert!(vault.join(".git/fluffmind-replay").exists());
    assert_eq!(git(&vault, &["rev-parse", "HEAD"]), old);
    std::fs::remove_file(vault.join(".git/refs/heads/main.lock")).unwrap();
    assert_eq!(s.run().await.status, "clean");
    let head = git(&vault, &["rev-parse", "HEAD"]);
    assert_eq!(head, git(&vault, &["rev-parse", "origin/main"]));
    assert!(!vault.join(".git/fluffmind-replay").exists());
}

#[tokio::test]
async fn a_folder_of_new_files_is_never_replaced_by_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (vault, other) = cloned(dir.path());
    push_theirs(&other, "x", "theirs\n");
    git(&vault, &["fetch", "-q", "origin"]);
    let old = git(&vault, &["rev-parse", "HEAD"]);
    let onto = git(&vault, &["rev-parse", "origin/main"]);
    write(&vault, ".git/fluffmind-replay", &format!("{old} {onto}\n"));
    write(&vault, "x/mine.md", "mine\n");
    let s = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));
    assert_eq!(s.run().await.status, "error");
    assert!(vault.join("x/mine.md").exists());
    assert_eq!(git(&vault, &["rev-parse", "HEAD"]), old);
}

#[tokio::test]
async fn a_commit_already_upstream_is_dropped_and_a_root_commit_diverges() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    // Cloned while the remote is empty: its first commit has no parent.
    git(
        dir.path(),
        &["init", "-q", "--bare", "-b", "main", "empty.git"],
    );
    git(dir.path(), &["clone", "-q", "empty.git", "lone"]);
    let lone = dir.path().join("lone");
    let (vault, other) = cloned(dir.path());
    push_theirs(&other, "same.md", "same\n");
    let s = snapshotter(&vault, data.path(), GitMode::Sync, Duration::from_secs(60));
    write(&vault, "same.md", "same\n");
    s.touched(&web(Author::Owner), &[file("same.md")]);
    assert_eq!(s.run().await.status, "clean");
    let head = git(&vault, &["rev-parse", "HEAD"]);
    assert_eq!(head, git(&vault, &["rev-parse", "origin/main"]));

    let first = dir.path().join("first");
    git(dir.path(), &["clone", "-q", "empty.git", "first"]);
    push_theirs(&first, "theirs.md", "theirs\n");
    let s = snapshotter(&lone, data.path(), GitMode::Sync, Duration::from_secs(60));
    write(&lone, "a.md", "a");
    s.touched(&web(Author::Owner), &[file("a.md")]);
    let status = s.run().await;
    assert_eq!(status.status, "diverged", "{:?}", status.message);
    assert!(status.message.unwrap().contains("unrelated histories"));
}

#[cfg(unix)]
#[tokio::test]
async fn an_old_git_never_brings_commits_in() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (vault, other) = cloned(dir.path());
    push_theirs(&other, "theirs.md", "theirs\n");
    let fake = dir.path().join("old-git");
    let script = format!(
        "#!/bin/sh\nfor a; do [ \"$a\" = --version ] && echo 'git version 2.39.0' && exit 0; done\nexec {} \"$@\"\n",
        find_git().unwrap().display()
    );
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let s = Snapshotter::new(
        GitMode::Sync,
        Some(fake),
        false,
        vault.clone(),
        Duration::from_secs(60),
        Arc::default(),
    )
    .with_authors("notes", Some(accounts(data.path())));
    let status = Arc::new(s).run().await;
    assert_eq!(status.status, "diverged");
    assert!(status.message.unwrap().contains("Update Git"));
    assert!(!vault.join("theirs.md").exists());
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
