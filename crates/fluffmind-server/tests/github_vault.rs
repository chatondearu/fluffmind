//! GitHub vaults (`github.rs`) over a fake GitHub: an `ssh` program that serves bare
//! repositories of a temp folder, so no test reaches the network. It refuses a call without
//! the deploy key alone and pinned host keys, and a push when `<root>/read-only` exists (as
//! GitHub does for a read-only deploy key).
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::load_entries;
use fluffmind_server::server::{router, Config};
use fluffmind_server::snapshot::find_git;
use fluffmind_server::writer::Marker;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const URL: &str = "git@github.com:o/notes.git";

struct Fixture {
    /// Shared with `peer` instances: one fake GitHub.
    root: std::sync::Arc<tempfile::TempDir>,
    data: PathBuf,
    app: Router,
    /// Every answer's body, to prove the private key never leaves the server.
    answers: std::sync::Mutex<Vec<String>>,
}

impl Fixture {
    fn path(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }

    fn data(&self) -> PathBuf {
        self.data.clone()
    }

    /// Another instance (its own data dir, so its own instance id) on the same fake GitHub.
    fn peer(&self, name: &str) -> Fixture {
        let data = self.path(name);
        std::fs::create_dir_all(&data).unwrap();
        Fixture {
            root: self.root.clone(),
            app: app(&data, &self.path("bin/ssh"), Duration::ZERO, None),
            data,
            answers: Default::default(),
        }
    }

    fn bare(&self) -> PathBuf {
        self.path("github/o/notes.git")
    }

    async fn send(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        self.answers.lock().unwrap().push(text.clone());
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    async fn ok(&self, method: Method, uri: &str, body: Option<Value>) -> Value {
        let (status, body) = self.send(method, uri, body).await;
        assert!(status.is_success(), "{uri}: {status} {body}");
        body
    }

    /// Deploy key, then a clone of `o/notes` into `vaults/<id>`.
    async fn clone(&self, id: &str, update: &str) -> Value {
        self.ok(Method::POST, &format!("/api/admin/vaults/{id}/key"), None)
            .await;
        let path = self.path(&format!("vaults/{id}"));
        let body = json!({ "url": URL, "branch": "main", "path": path, "update": update });
        let (status, answer) = self
            .send(
                Method::POST,
                &format!("/api/admin/vaults/{id}/clone"),
                Some(body),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer
    }

    async fn git_status(&self, id: &str, action: &str) -> Value {
        match action {
            "" => {
                self.ok(Method::GET, &format!("/api/vaults/{id}/git"), None)
                    .await
            }
            action => {
                self.ok(
                    Method::POST,
                    &format!("/api/vaults/{id}/git/{action}"),
                    None,
                )
                .await
            }
        }
    }

    /// A commit on the fake GitHub's `main`, made from another clone.
    fn remote_commit(&self, file: &str, content: &str) {
        let work = self.path("work");
        if !work.exists() {
            git(
                self.root.path(),
                &["clone", "-q", &self.bare().to_string_lossy(), "work"],
            );
        }
        git(&work, &["pull", "-q", "origin", "main"]);
        write(&work.join(file), content);
        git(&work, &["add", "-A"]);
        git(&work, &["commit", "-q", "-m", file]);
        git(&work, &["push", "-q", "origin", "HEAD:main"]);
    }
}

/// Test-side git with a fixed identity; panics on failure.
fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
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

fn fake_ssh(root: &Path) -> PathBuf {
    let github = root.join("github");
    let script = format!(
        r#"#!/bin/sh
# Fake GitHub over ssh (tests): serves bare repositories of {github}.
case " $* " in *" -o StrictHostKeyChecking=yes "*) ;; *) echo "fake ssh: host keys not checked" >&2; exit 255;; esac
case " $* " in *" -o IdentitiesOnly=yes "*) ;; *) echo "fake ssh: not the deploy key alone" >&2; exit 255;; esac
key=""; prev=""
for a in "$@"; do [ "$prev" = "-i" ] && key="$a"; prev="$a"; last="$a"; done
[ -f "$key" ] || {{ echo "git@github.com: Permission denied (publickey)." >&2; exit 255; }}
case "$last" in git-receive-pack*)
  if [ -e '{github}/read-only' ]; then echo "ERROR: The key you are authenticating with has been marked as read only." >&2; exit 1; fi;;
esac
repo=$(echo "$last" | sed "s/^[a-z-]* '\(.*\)'$/\1/")
[ -d '{github}'/"$repo" ] || {{ echo "ERROR: Repository not found." >&2; exit 1; }}
cd '{github}' && exec sh -c "$last"
"#,
        github = github.display()
    );
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let ssh = bin.join("ssh");
    std::fs::write(&ssh, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    ssh
}

/// A solo instance (no vault yet) and a fake GitHub with `o/notes` (`main` with `index.md`,
/// and `dev`); manual checks never wait.
fn fixture() -> Fixture {
    fixture_with(Duration::ZERO, None)
}

fn fixture_with(gap: Duration, tree_caps: Option<(u64, u64)>) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let bare = root.path().join("github/o/notes.git");
    std::fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "-q", "--bare", "-b", "main"]);
    let seed = root.path().join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    write(&seed.join("index.md"), "# Index\n\nFrom GitHub.\n");
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-q", "-m", "seed"]);
    git(
        &seed,
        &["push", "-q", &bare.to_string_lossy(), "main", "main:dev"],
    );
    let ssh = fake_ssh(root.path());
    Fixture {
        app: app(&data, &ssh, gap, tree_caps),
        data,
        root: std::sync::Arc::new(root),
        answers: Default::default(),
    }
}

fn app(data: &Path, ssh: &Path, gap: Duration, tree_caps: Option<(u64, u64)>) -> Router {
    router(Config {
        vaults: load_entries(data).unwrap(),
        data_dir: Some(data.to_path_buf()),
        editable_vaults: true,
        git: Some(find_git().expect("these tests need git on PATH")),
        ssh: Some(ssh.to_path_buf()),
        // The flows below check and apply back to back; `manual_checks_are_rate_limited`
        // keeps the default.
        manual_gap: Some(gap),
        tree_caps,
        // The tree cap test commits only on "Check now": no snapshot right after a change.
        snapshot_idle: match tree_caps {
            Some(_) => Duration::from_secs(3600),
            None => Duration::ZERO,
        },
        ..Default::default()
    })
    .unwrap()
}

#[tokio::test]
async fn only_github_urls_and_a_deploy_key_reach_a_repository() {
    let f = fixture();
    for url in [
        "file:///srv/notes.git",
        "/srv/notes.git",
        "ext::sh -c touch% /tmp/pwned",
        "https://user:token@github.com/o/notes",
        "http://github.com/o/notes",
        "https://gitlab.com/o/notes",
        "git@github.com.evil.example:o/notes.git",
    ] {
        let (status, body) = f
            .send(
                Method::POST,
                "/api/admin/vaults/gh/branches",
                Some(json!({ "url": url })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{url}: {body}");
        assert!(
            body["error"].as_str().unwrap().contains("Only GitHub"),
            "{url}: {body}"
        );
    }
    // SSH needs the vault's deploy key first.
    let (status, body) = f
        .send(
            Method::POST,
            "/api/admin/vaults/gh/branches",
            Some(json!({ "url": URL })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"].as_str().unwrap().contains("deploy key"),
        "{body}"
    );
    assert_eq!(
        f.send(Method::POST, "/api/admin/vaults/..%2Fx/key", None)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn deploy_keys_are_created_rotated_and_deleted_and_never_answered() {
    let f = fixture();
    let (status, first) = f.send(Method::POST, "/api/admin/vaults/gh/key", None).await;
    assert_eq!(status, StatusCode::CREATED);
    let public = first["publicKey"].as_str().unwrap().to_string();
    assert!(public.starts_with("ssh-ed25519 "), "{public}");
    // Asking again answers the same key; rotating answers the old one to remove from GitHub.
    let again = f
        .ok(Method::POST, "/api/admin/vaults/gh/key", Some(json!({})))
        .await;
    assert_eq!(again["publicKey"], public);
    let rotated = f
        .ok(
            Method::POST,
            "/api/admin/vaults/gh/key",
            Some(json!({ "rotate": true })),
        )
        .await;
    assert_eq!(rotated["previousKey"], public);
    assert_ne!(rotated["publicKey"], public);
    let got = f.ok(Method::GET, "/api/admin/vaults/gh/key", None).await;
    assert_eq!(got["publicKey"], rotated["publicKey"]);

    let private = std::fs::read_to_string(f.data().join("keys/gh/id_ed25519")).unwrap();
    assert!(private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(f.data().join("keys/gh/id_ed25519"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    no_private_key_answered(&f, &private);

    assert_eq!(
        f.ok(Method::DELETE, "/api/admin/vaults/gh/key", None).await["deleted"],
        true
    );
    assert_eq!(
        f.send(Method::GET, "/api/admin/vaults/gh/key", None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert!(!f.data().join("keys/gh").exists());
}

/// Review of #199: ids `x` and `x.pub` (and one named like the known_hosts file) used to share
/// files, so one vault's key route answered another vault's private key.
#[tokio::test]
async fn no_vault_id_reaches_another_vaults_key_or_the_known_hosts() {
    let f = fixture();
    for id in ["x", "x.pub", "github_known_hosts", "id_ed25519"] {
        f.ok(Method::POST, &format!("/api/admin/vaults/{id}/key"), None)
            .await;
    }
    // A known_hosts write (any SSH call) and every key route still answer public keys only.
    f.send(
        Method::POST,
        "/api/admin/vaults/x/branches",
        Some(json!({ "url": URL })),
    )
    .await;
    let mut publics = Vec::new();
    for id in ["x", "x.pub", "github_known_hosts", "id_ed25519"] {
        let key = f
            .ok(Method::GET, &format!("/api/admin/vaults/{id}/key"), None)
            .await;
        let key = key["publicKey"].as_str().unwrap().to_string();
        assert!(
            key.starts_with("ssh-ed25519 ") && key.ends_with(&format!("fluffmind-{id}")),
            "{id}: {key}"
        );
        publics.push(key);
        let private =
            std::fs::read_to_string(f.data().join(format!("keys/{id}/id_ed25519"))).unwrap();
        assert!(
            private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"),
            "{id}"
        );
    }
    publics.sort();
    publics.dedup();
    assert_eq!(publics.len(), 4);
    let known = std::fs::read_to_string(f.data().join("github_known_hosts")).unwrap();
    assert!(known.starts_with("github.com ssh-ed25519 "));
    for id in ["x", "x.pub", "github_known_hosts", "id_ed25519"] {
        no_private_key_answered(
            &f,
            &std::fs::read_to_string(f.data().join(format!("keys/{id}/id_ed25519"))).unwrap(),
        );
    }
    // Deleting one vault's key leaves the others.
    f.ok(Method::DELETE, "/api/admin/vaults/x/key", None).await;
    assert!(f.data().join("keys/x.pub/id_ed25519").is_file());
}

/// "Check now" and "Apply" each reach GitHub at most once per 10 s per vault.
#[tokio::test]
async fn manual_checks_are_rate_limited() {
    let f = fixture_with(fluffmind_server::snapshot::DEFAULT_MANUAL_GAP, None);
    f.clone("notes", "notify").await;
    f.git_status("notes", "check").await;
    let (status, body) = f
        .send(Method::POST, "/api/vaults/notes/git/check", Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert!(body["retryAfter"].as_u64().unwrap() >= 1);
    // Apply has its own slot.
    f.git_status("notes", "apply").await;
    let (status, _) = f
        .send(Method::POST, "/api/vaults/notes/git/apply", Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

/// Review of #199: a repository of a few KB whose tree repeats one blob would check out to
/// gigabytes; the tree is counted before the clone checks it out, and before an update writes it.
#[tokio::test]
async fn a_tree_that_would_check_out_too_big_is_refused() {
    let f = fixture();
    f.clone("notes", "auto").await;
    // An update whose tree lists one blob under more paths than the file cap allows.
    let work = f.path("work");
    git(
        f.root.path(),
        &["clone", "-q", &f.bare().to_string_lossy(), "work"],
    );
    let blob = git(&work, &["hash-object", "-w", "index.md"]);
    let entries: String = (0..200_001)
        .map(|i| format!("100644 blob {blob}\tf{i}.md\n"))
        .collect();
    let list = f.path("tree.txt");
    std::fs::write(&list, entries).unwrap();
    let tree = Command::new("git")
        .args(["mktree"])
        .current_dir(&work)
        .stdin(std::fs::File::open(&list).unwrap())
        .output()
        .unwrap();
    assert!(tree.status.success());
    let tree = String::from_utf8_lossy(&tree.stdout).trim().to_string();
    let commit = git(&work, &["commit-tree", &tree, "-p", "HEAD", "-m", "bomb"]);
    git(
        &work,
        &["push", "-q", "origin", &format!("{commit}:refs/heads/main")],
    );
    let checked = f.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["status"], "error", "{checked}");
    assert!(
        checked["snapshot"]["message"]
            .as_str()
            .unwrap()
            .contains("once checked out"),
        "{checked}"
    );
    assert!(!f.path("vaults/notes/f0.md").exists());

    // The same branch as a new vault: refused before any checkout, folder removed.
    f.ok(Method::POST, "/api/admin/vaults/big/key", None).await;
    let (status, body) = f
        .send(
            Method::POST,
            "/api/admin/vaults/big/clone",
            Some(json!({ "url": URL, "branch": "main", "path": f.path("vaults/big") })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"].as_str().unwrap().contains("once checked out"),
        "{body}"
    );
    assert!(!f.path("vaults/big").exists());
}

/// `POST /api/attachments` of a PNG of `len` bytes to `vault`, with or without its
/// `Content-Length` (checked before reading, and again once streamed).
async fn upload(f: &Fixture, vault: &str, name: &str, len: usize, announced: bool) -> StatusCode {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(len, 0);
    let mut request = Request::post(format!("/api/attachments?vault={vault}&name={name}"))
        .header(header::CONTENT_TYPE, "application/octet-stream");
    if announced {
        request = request.header(header::CONTENT_LENGTH, len.to_string());
    }
    let response = f
        .app
        .clone()
        .oneshot(request.body(Body::from(bytes)).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    if status == StatusCode::INSUFFICIENT_STORAGE {
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["reason"], "tree-limit", "{body}");
    }
    status
}

/// PRD-051 edit: a page save that grows the file stays within the tree caps too.
#[tokio::test]
async fn a_page_save_keeps_a_github_vault_within_its_tree_caps() {
    let f = fixture_with(Duration::ZERO, Some((22 + 1024, 3)));
    f.clone("notes", "auto").await;
    tokio::task::yield_now().await;
    f.git_status("notes", "check").await;
    let page = f.path("vaults/notes/a.html");
    write(&page, "one");
    let hash = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest("one"));
    let uri = "/api/pages/a.html?vault=notes";
    let save = |text: String| {
        let body = json!({ "text": text, "expectedContentHash": hash });
        f.send(Method::PUT, uri, Some(body))
    };
    // The watcher may not have seen the new file yet.
    let mut answer = save("x".repeat(2048)).await;
    for _ in 0..100 {
        if answer.0 != StatusCode::NOT_FOUND {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        answer = save("x".repeat(2048)).await;
    }
    assert_eq!(answer.0, StatusCode::INSUFFICIENT_STORAGE, "{}", answer.1);
    assert_eq!(answer.1["reason"], "tree-limit");
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "one");
    let (status, body) = save("two words".into()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// ADR-026 § 7: an upload never takes a GitHub vault's tracked tree over its caps (lowered
/// here): `HEAD` plus the uploads since the last commit; a commit refreshes the count.
#[tokio::test]
async fn uploads_keep_a_github_vault_within_its_tree_caps() {
    // The seed's `index.md` is 22 bytes: 1 KiB and 2 files of room.
    let f = fixture_with(Duration::ZERO, Some((22 + 1024, 3)));
    f.clone("notes", "auto").await;
    // Waits out the run that opening the vault starts: finishing late, it would commit the files
    // written below. The yield lets it take the run lock before "Check now" queues on it.
    tokio::task::yield_now().await;
    f.git_status("notes", "check").await;
    let folder = f.path("vaults/notes/attachments");
    for announced in [true, false] {
        assert_eq!(
            upload(&f, "notes", "big.png", 2048, announced).await,
            StatusCode::INSUFFICIENT_STORAGE
        );
    }
    assert!(!folder.join("big.png").exists());
    assert!(!folder.exists() || std::fs::read_dir(&folder).unwrap().next().is_none());

    assert_eq!(
        upload(&f, "notes", "a.png", 512, false).await,
        StatusCode::CREATED
    );
    // 22 + 512 + 600 > 22 + 1024: the upload not committed yet counts.
    assert_eq!(
        upload(&f, "notes", "b.png", 600, false).await,
        StatusCode::INSUFFICIENT_STORAGE
    );
    // Deleting an upload not committed yet frees its room at once.
    let fixture = &f;
    let delete = |path: &'static str| async move {
        let uri = format!("/api/attachments/attachments/{path}?vault=notes");
        let (status, _) = fixture.send(Method::DELETE, &uri, Some(json!({}))).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    };
    delete("a.png").await;
    assert_eq!(
        upload(&f, "notes", "b.png", 600, false).await,
        StatusCode::CREATED
    );
    // A refused upload (every name taken: 409) counts nothing.
    for n in 0..1000 {
        let name = match n {
            0 => "full.png".to_string(),
            n => format!("full-{n}.png"),
        };
        std::fs::write(folder.join(name), b"x").unwrap();
    }
    assert_eq!(
        upload(&f, "notes", "full.png", 8, false).await,
        StatusCode::CONFLICT
    );
    for entry in std::fs::read_dir(&folder).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with("full") {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }
    // The file cap: `index.md`, `b.png`, then one more.
    assert_eq!(
        upload(&f, "notes", "c.png", 8, false).await,
        StatusCode::CREATED
    );
    assert_eq!(
        upload(&f, "notes", "d.png", 8, true).await,
        StatusCode::INSUFFICIENT_STORAGE
    );
    assert!(!folder.join("d.png").exists());
    // Committed, then a committed file removed and committed again: `HEAD` is counted anew
    // (`index.md` + `c.png`: room for 600 bytes again).
    assert_eq!(
        f.git_status("notes", "check").await["snapshot"]["status"],
        "clean"
    );
    delete("b.png").await;
    assert_eq!(
        upload(&f, "notes", "e.png", 600, false).await,
        StatusCode::INSUFFICIENT_STORAGE,
        "a committed file still counts until the next commit"
    );
    assert_eq!(
        f.git_status("notes", "check").await["snapshot"]["status"],
        "clean"
    );
    assert_eq!(
        upload(&f, "notes", "e.png", 600, false).await,
        StatusCode::CREATED
    );

    // Another vault is never counted.
    let plain = f.path("vaults/plain");
    std::fs::create_dir_all(&plain).unwrap();
    f.ok(
        Method::PUT,
        "/api/admin/vaults/plain",
        Some(json!({ "path": plain })),
    )
    .await;
    assert_eq!(
        upload(&f, "plain", "big.png", 4096, true).await,
        StatusCode::CREATED
    );
}

/// Card android-3: an import never takes the tree over its caps, whatever its entries are
/// named (here in the zip format's old code page: 0x82 is `é`).
#[tokio::test]
async fn an_import_keeps_a_github_vault_within_its_tree_caps() {
    let f = fixture_with(Duration::ZERO, Some((22 + 1024, 3)));
    f.clone("notes", "auto").await;
    tokio::task::yield_now().await;
    f.git_status("notes", "check").await;
    let import = |len: usize| {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("cafX.md", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, &vec![b'x'; len]).unwrap();
        let mut zip = zip.finish().unwrap().into_inner();
        for i in 0..zip.len() - 4 {
            if &zip[i..i + 4] == b"cafX" {
                zip[i + 3] = 0x82;
            }
        }
        let request = Request::post("/api/vaults/notes/import")
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .body(Body::from(zip))
            .unwrap();
        f.app.clone().oneshot(request)
    };
    let refused = import(2048).await.unwrap();
    assert_eq!(refused.status(), StatusCode::INSUFFICIENT_STORAGE);
    assert!(!f.path("vaults/notes/café.md").exists());
    assert_eq!(import(8).await.unwrap().status(), StatusCode::OK);
    assert!(f.path("vaults/notes/café.md").exists());
}

fn no_private_key_answered(f: &Fixture, private: &str) {
    let body: Vec<&str> = private
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .collect();
    for answer in f.answers.lock().unwrap().iter() {
        assert!(!answer.contains("PRIVATE KEY"), "{answer}");
        assert!(body.iter().all(|line| !answer.contains(line)), "{answer}");
    }
}

#[tokio::test]
async fn a_cloned_repository_becomes_a_synced_vault() {
    let f = fixture();
    f.ok(Method::POST, "/api/admin/vaults/notes/key", None)
        .await;
    let listed = f
        .ok(
            Method::POST,
            "/api/admin/vaults/notes/branches",
            Some(json!({ "url": URL })),
        )
        .await;
    assert_eq!(
        listed,
        json!({ "branches": ["dev", "main"], "default": "main" })
    );

    let created = f.clone("notes", "auto").await;
    assert_eq!(created["remote"], URL);
    assert_eq!(created["git"], "sync");
    let vault = f.path("vaults/notes");
    assert!(vault.join("index.md").is_file());
    assert_eq!(git(&vault, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    let toml = std::fs::read_to_string(f.data().join("fluffmind.toml")).unwrap();
    assert!(toml.contains(&format!("remote = \"{URL}\"")), "{toml}");
    assert!(toml.contains("branch = \"main\""), "{toml}");
    assert!(f.data().join("github_known_hosts").is_file());

    let note = f
        .ok(Method::GET, "/core/v1/vaults/notes/notes/index", None)
        .await;
    assert!(
        note["note"]["content"]
            .as_str()
            .unwrap()
            .contains("From GitHub"),
        "{note}"
    );
    let status = f.git_status("notes", "").await;
    assert_eq!(status["remote"], URL);
    assert_eq!(status["snapshot"]["mode"], "sync");
    assert_eq!(status["snapshot"]["remote"]["branch"], "main");
    assert_eq!(status["snapshot"]["remote"]["update"], "auto");
    assert!(status["publicKey"]
        .as_str()
        .unwrap()
        .starts_with("ssh-ed25519 "));

    // A save is committed and pushed to the branch.
    f.ok(
        Method::PUT,
        "/core/v1/vaults/notes/notes/local",
        Some(json!({ "content": "# Local\n" })),
    )
    .await;
    let checked = f.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["status"], "clean", "{checked}");
    assert!(checked["snapshot"]["remote"]["lastFetch"].is_u64());
    assert_eq!(
        git(&f.bare(), &["log", "-1", "--format=%s", "main"]),
        "Create local.md"
    );

    // A folder that exists already is never cloned into, nor the same id twice.
    let (status, body) = f
        .send(
            Method::POST,
            "/api/admin/vaults/other/clone",
            Some(json!({ "url": URL, "branch": "main", "path": vault })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    // The refused clone never touched the folder that was there.
    assert!(vault.join("index.md").is_file());
    let (status, _) = f
        .send(
            Method::POST,
            "/api/admin/vaults/notes/clone",
            Some(json!({ "url": URL, "branch": "main", "path": f.path("vaults/again") })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(!f.path("vaults/again").exists());
    // Nor an id that differs only by case: on macOS it would share `keys/notes/`.
    let before = std::fs::read_to_string(f.data().join("keys/notes/id_ed25519")).unwrap();
    for uri in [
        "/api/admin/vaults/Notes/key",
        "/api/admin/vaults/NOTES/clone",
    ] {
        let (status, body) = f
            .send(
                Method::POST,
                uri,
                Some(json!({ "rotate": true, "url": URL, "branch": "main", "path": f.path("vaults/again") })),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri}: {body}");
        assert!(body["error"].as_str().unwrap().contains("only by case"));
    }
    assert!(!f.path("vaults/again").exists());
    assert_eq!(
        std::fs::read_to_string(f.data().join("keys/notes/id_ed25519")).unwrap(),
        before
    );
    no_private_key_answered(
        &f,
        &std::fs::read_to_string(f.data().join("keys/notes/id_ed25519")).unwrap(),
    );
}

/// PRD-049 "New note from template" on a GitHub vault: the UI's create writes, lists and
/// pushes the note; a file of the repository the index cannot read still holds its name (409,
/// and no note to open: the SPA then takes the next name).
#[tokio::test]
async fn a_note_from_a_template_is_created_and_pushed_and_an_unreadable_name_stays_taken() {
    let f = fixture();
    f.remote_commit("broken.md", "---\ndate: {{date}}\n---\n# Broken\n");
    f.clone("notes", "auto").await;
    let content =
        "---\ndate: 2026-12-12\ntags: []\n---\n# Untitled\n\n## Idée principale\n\n[[index]]\n";
    f.ok(
        Method::POST,
        "/api/notes?vault=notes",
        Some(json!({ "id": "untitled", "content": content })),
    )
    .await;
    let note = f
        .ok(Method::GET, "/api/notes/untitled?vault=notes", None)
        .await;
    assert_eq!(note["note"]["title"], "Untitled", "{note}");
    let checked = f.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["status"], "clean", "{checked}");
    assert!(git(&f.bare(), &["ls-tree", "--name-only", "main"]).contains("untitled.md"));
    assert_eq!(
        std::fs::read_to_string(f.path("vaults/notes/untitled.md")).unwrap(),
        content
    );

    let (status, _) = f
        .send(
            Method::POST,
            "/api/notes?vault=notes",
            Some(json!({ "id": "broken", "content": content })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = f
        .send(Method::GET, "/api/notes/broken?vault=notes", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn auto_mode_fast_forwards_new_remote_commits() {
    let f = fixture();
    f.clone("notes", "auto").await;
    f.remote_commit("added.md", "# Added on GitHub\n");
    let checked = f.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["status"], "clean", "{checked}");
    assert_eq!(checked["snapshot"]["remote"]["behind"], 0);
    assert!(f.path("vaults/notes/added.md").is_file());
    // The index sees it at once (rescanned), not only once the watcher fires.
    let note = f
        .ok(Method::GET, "/core/v1/vaults/notes/notes/added", None)
        .await;
    assert_eq!(note["note"]["title"], "Added on GitHub");
}

#[tokio::test]
async fn conflicting_changes_diverge_and_keep_the_local_file() {
    let f = fixture();
    f.clone("notes", "auto").await;
    f.ok(
        Method::PUT,
        "/core/v1/vaults/notes/notes/index",
        Some(json!({ "content": "# Index\n\nLocal edit.\n" })),
    )
    .await;
    f.remote_commit("index.md", "# Index\n\nRemote edit.\n");
    let checked = f.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["status"], "diverged", "{checked}");
    let local = std::fs::read_to_string(f.path("vaults/notes/index.md")).unwrap();
    assert!(local.contains("Local edit."), "{local}");
}

#[tokio::test]
async fn notify_mode_waits_for_apply() {
    let f = fixture();
    f.clone("notes", "notify").await;
    f.remote_commit("later.md", "# Later\n");
    let checked = f.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["remote"]["update"], "notify");
    assert_eq!(checked["snapshot"]["remote"]["behind"], 1, "{checked}");
    assert!(!f.path("vaults/notes/later.md").exists());
    let applied = f.git_status("notes", "apply").await;
    assert_eq!(applied["snapshot"]["remote"]["behind"], 0, "{applied}");
    assert_eq!(applied["snapshot"]["status"], "clean");
    assert!(f.path("vaults/notes/later.md").is_file());

    // Switching to auto applies the next commits by itself.
    let patched = f
        .ok(
            Method::PATCH,
            "/api/admin/vaults/notes/git",
            Some(json!({ "update": "auto", "intervalMinutes": 30 })),
        )
        .await;
    assert_eq!(patched, json!({ "update": "auto", "intervalMinutes": 30 }));
    let status = f.git_status("notes", "").await;
    assert_eq!(status["snapshot"]["remote"]["intervalMinutes"], 30);
    for bad in [json!({ "update": "live" }), json!({ "intervalMinutes": 0 })] {
        let (status, _) = f
            .send(Method::PATCH, "/api/admin/vaults/notes/git", Some(bad))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_read_only_key_falls_back_to_commit_until_write_access() {
    let f = fixture();
    f.clone("notes", "auto").await;
    let before = git(&f.bare(), &["rev-parse", "main"]);
    std::fs::write(f.path("github/read-only"), "").unwrap();
    f.ok(
        Method::PUT,
        "/core/v1/vaults/notes/notes/mine",
        Some(json!({ "content": "# Mine\n" })),
    )
    .await;
    let checked = f.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["status"], "clean", "{checked}");
    assert_eq!(checked["snapshot"]["mode"], "commit");
    assert_eq!(checked["snapshot"]["remote"]["pushRefused"], true);
    assert_eq!(git(&f.bare(), &["rev-parse", "main"]), before);
    let vault = f.path("vaults/notes");
    assert_eq!(git(&vault, &["log", "-1", "--format=%s"]), "Create mine.md");

    // Write access granted: "Check now" pushes again.
    std::fs::remove_file(f.path("github/read-only")).unwrap();
    let checked = f.git_status("notes", "check").await;
    assert_eq!(
        checked["snapshot"]["remote"]["pushRefused"], false,
        "{checked}"
    );
    assert_eq!(checked["snapshot"]["mode"], "sync");
    assert_eq!(
        git(&f.bare(), &["rev-parse", "main"]),
        git(&vault, &["rev-parse", "HEAD"])
    );
}

/// The writer marker on the fake GitHub's `main`, if any.
fn branch_writer(f: &Fixture) -> Option<Marker> {
    let listed = git(
        &f.bare(),
        &[
            "ls-tree",
            "--name-only",
            "main",
            "--",
            ".fluffmind/writer.toml",
        ],
    );
    (!listed.is_empty())
        .then(|| Marker::parse(&git(&f.bare(), &["show", "main:.fluffmind/writer.toml"])).unwrap())
}

fn on_branch(f: &Fixture, file: &str) -> bool {
    git(&f.bare(), &["ls-tree", "--name-only", "main"])
        .lines()
        .any(|l| l == file)
}

async fn save(f: &Fixture, vault: &str, id: &str) {
    f.ok(
        Method::PUT,
        &format!("/core/v1/vaults/{vault}/notes/{id}"),
        Some(json!({ "content": format!("# {id}\n") })),
    )
    .await;
}

/// ADR-034 § 5: without a marker both instances push; once A claims, B's fetch stops B's
/// pushes (`foreign-writer`, its commit kept); B claims, and A stops.
#[tokio::test]
async fn a_claimed_writer_stops_the_other_instances_pushes() {
    let a = fixture();
    let b = a.peer("data-b");
    a.clone("notes", "auto").await;
    b.clone("peer", "auto").await;

    // No marker: today's behaviour.
    save(&b, "peer", "b1").await;
    assert_eq!(
        b.git_status("peer", "check").await["snapshot"]["status"],
        "clean"
    );
    save(&a, "notes", "a1").await;
    let checked = a.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["status"], "clean", "{checked}");
    assert!(checked["snapshot"].get("writer").is_none(), "{checked}");
    assert!(on_branch(&a, "a1.md") && on_branch(&a, "b1.md"));

    let claimed = a.git_status("notes", "claim").await;
    assert_eq!(claimed["snapshot"]["status"], "clean", "{claimed}");
    assert_eq!(claimed["snapshot"]["writer"]["ours"], true, "{claimed}");
    let a_id = claimed["snapshot"]["writer"]["instance"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(branch_writer(&a).unwrap().instance, a_id);

    save(&b, "peer", "b2").await;
    let stopped = b.git_status("peer", "check").await;
    assert_eq!(stopped["snapshot"]["status"], "foreign-writer", "{stopped}");
    assert_eq!(stopped["snapshot"]["writer"]["ours"], false);
    assert_eq!(stopped["snapshot"]["writer"]["instance"], a_id.as_str());
    assert!(stopped["snapshot"]["message"]
        .as_str()
        .unwrap()
        .contains("Claim writer"));
    assert!(!on_branch(&a, "b2.md"), "B no longer pushes");
    let peer = b.path("vaults/peer");
    assert_eq!(
        git(&peer, &["ls-files", "b2.md"]),
        "b2.md",
        "B's commit is kept"
    );
    // A, the writer, still pushes.
    save(&a, "notes", "a2").await;
    assert_eq!(
        a.git_status("notes", "check").await["snapshot"]["status"],
        "clean"
    );
    assert!(on_branch(&a, "a2.md"));

    // B takes over: its marker replaces A's, its commits go out, and A stops.
    let taken = b.git_status("peer", "claim").await;
    assert_eq!(taken["snapshot"]["status"], "clean", "{taken}");
    let b_id = taken["snapshot"]["writer"]["instance"].as_str().unwrap();
    assert_ne!(b_id, a_id);
    assert_eq!(branch_writer(&a).unwrap().instance, b_id);
    assert!(on_branch(&a, "b2.md"));
    save(&a, "notes", "a3").await;
    let stopped = a.git_status("notes", "check").await;
    assert_eq!(stopped["snapshot"]["status"], "foreign-writer", "{stopped}");
    assert!(!on_branch(&a, "a3.md"));
    assert_eq!(
        a.git_status("notes", "").await["snapshot"]["status"],
        "foreign-writer"
    );
}

/// Two first claims at once: the second meets the first's marker in its rebase (add/add):
/// `diverged`, one marker on the branch, the loser's own file left as it wrote it.
#[tokio::test]
async fn two_first_claims_leave_one_marker_and_the_other_diverged() {
    let a = fixture();
    let b = a.peer("data-b");
    a.clone("notes", "auto").await;
    b.clone("peer", "auto").await;
    let first = a.git_status("notes", "claim").await;
    assert_eq!(first["snapshot"]["status"], "clean", "{first}");
    let a_id = first["snapshot"]["writer"]["instance"].as_str().unwrap();
    let second = b.git_status("peer", "claim").await;
    assert_eq!(second["snapshot"]["status"], "diverged", "{second}");
    assert_eq!(branch_writer(&a).unwrap().instance, a_id);
    let local = std::fs::read_to_string(b.path("vaults/peer/.fluffmind/writer.toml")).unwrap();
    assert_ne!(Marker::parse(&local).unwrap().instance, a_id);
}

/// A vault whose snapshots do not push has no writer to claim.
#[tokio::test]
async fn a_vault_that_does_not_push_cannot_claim() {
    let f = fixture();
    let plain = f.path("vaults/plain");
    std::fs::create_dir_all(&plain).unwrap();
    f.ok(
        Method::PUT,
        "/api/admin/vaults/plain",
        Some(json!({ "path": plain, "git": "commit", "gitInit": true })),
    )
    .await;
    let (status, body) = f
        .send(Method::POST, "/api/vaults/plain/git/claim", Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(!plain.join(".fluffmind").exists());
    // No GitHub, no push: nothing for the UI either.
    assert_eq!(f.git_status("plain", "").await, json!({ "remote": null }));
}

/// A Git `sync` vault without GitHub has a branch writer too: its owners see it and claim.
#[tokio::test]
async fn a_git_sync_vault_without_github_shows_and_claims_its_writer() {
    let f = fixture();
    let bare = f.path("origin.git");
    std::fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "-q", "--bare", "-b", "main"]);
    git(
        f.root.path(),
        &["clone", "-q", &bare.to_string_lossy(), "vaults/plain"],
    );
    let plain = f.path("vaults/plain");
    f.ok(
        Method::PUT,
        "/api/admin/vaults/plain",
        Some(json!({ "path": plain, "git": "sync" })),
    )
    .await;
    let status = f.git_status("plain", "").await;
    assert_eq!(status["remote"], Value::Null, "{status}");
    assert_eq!(status["snapshot"]["mode"], "sync", "{status}");
    let claimed = f.git_status("plain", "claim").await;
    assert_eq!(claimed["snapshot"]["status"], "clean", "{claimed}");
    assert_eq!(claimed["snapshot"]["writer"]["ours"], true, "{claimed}");
    let marker = git(&bare, &["show", "main:.fluffmind/writer.toml"]);
    assert!(marker.contains("instance = "), "{marker}");
}

/// The claim commit holds the marker alone: edits waiting for their snapshot go first.
#[tokio::test]
async fn a_claim_commits_the_marker_alone() {
    // A long snapshot idle: nothing commits the edit before the claim does.
    let f = fixture_with(Duration::ZERO, Some((u64::MAX, u64::MAX)));
    f.clone("notes", "auto").await;
    save(&f, "notes", "pending").await;
    let claimed = f.git_status("notes", "claim").await;
    assert_eq!(claimed["snapshot"]["status"], "clean", "{claimed}");
    let commit = |rev: &str| -> Vec<String> {
        git(&f.bare(), &["show", "--name-only", "--format=%s", rev])
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect()
    };
    assert_eq!(
        commit("main"),
        ["fluffmind: claim writer", ".fluffmind/writer.toml"]
    );
    assert_eq!(commit("main~1"), ["Create pending.md", "pending.md"]);
}

/// A marker over 4 KiB is never read: even one naming this instance stops its pushes.
#[tokio::test]
async fn an_oversized_marker_stops_pushes() {
    let f = fixture();
    f.clone("notes", "auto").await;
    let claimed = f.git_status("notes", "claim").await;
    let ours = claimed["snapshot"]["writer"]["instance"].as_str().unwrap();
    let padding = format!("# {}\n", "x".repeat(5000));
    f.remote_commit(
        ".fluffmind/writer.toml",
        &format!("{padding}instance = \"{ours}\"\n"),
    );
    let checked = f.git_status("notes", "check").await;
    assert_eq!(checked["snapshot"]["status"], "foreign-writer", "{checked}");
    assert_eq!(checked["snapshot"]["writer"]["instance"], "", "{checked}");
}

#[tokio::test]
async fn a_repository_with_a_filter_driver_is_refused() {
    let f = fixture();
    f.remote_commit(
        ".gitattributes",
        "*.bin filter=lfs diff=lfs merge=lfs -text\n",
    );
    f.ok(Method::POST, "/api/admin/vaults/notes/key", None)
        .await;
    let path = f.path("vaults/notes");
    let (status, body) = f
        .send(
            Method::POST,
            "/api/admin/vaults/notes/clone",
            Some(json!({ "url": URL, "branch": "main", "path": path })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("filter"), "{body}");
    assert!(!path.exists());
    let toml = std::fs::read_to_string(f.data().join("fluffmind.toml")).unwrap_or_default();
    assert!(!toml.contains("notes"), "{toml}");
}

#[tokio::test]
async fn an_unknown_branch_or_key_leaves_nothing_behind() {
    let f = fixture();
    f.ok(Method::POST, "/api/admin/vaults/notes/key", None)
        .await;
    let path = f.path("vaults/notes");
    let (status, _) = f
        .send(
            Method::POST,
            "/api/admin/vaults/notes/clone",
            Some(json!({ "url": URL, "branch": "nope", "path": path })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!path.exists());
    let (status, body) = f
        .send(
            Method::POST,
            "/api/admin/vaults/notes/branches",
            Some(json!({ "url": "git@github.com:o/missing.git" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"].as_str().unwrap().contains("not found"),
        "{body}"
    );
}
