//! Move, rename and delete guards (ADR-028 § 6–7, card M1a): hidden segments, symlinks,
//! into-itself, collisions and case-only renames (through the `folds_case` override, so Linux
//! CI runs the case-insensitive cases), the entry cap, `PUT` on a moved note, the recursive
//! delete of a folder holding files the app does not show, and the `moved` event.

use std::path::Path;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// An open instance on `vault`, its file system folding case or not, folders capped at `cap`
/// entries; `data` keeps the pins.
fn app(vault: &Path, folds_case: bool, cap: Option<usize>, data: Option<&Path>) -> Router {
    router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.to_path_buf(),
            ..Default::default()
        }],
        folds_case: Some(folds_case),
        move_cap: cap,
        data_dir: data.map(Path::to_path_buf),
        ..Default::default()
    })
    .unwrap()
}

async fn send(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn move_folder(app: &Router, from: &str, to: &str) -> (StatusCode, Value) {
    let uri = format!("/api/folders/{from}");
    send(app, Method::PATCH, &uri, Some(json!({ "newPath": to }))).await
}

async fn move_note(app: &Router, from: &str, to: &str) -> (StatusCode, Value) {
    let uri = format!("/api/notes/{from}");
    send(app, Method::PATCH, &uri, Some(json!({ "newId": to }))).await
}

/// The refusal's status and `reason`.
fn refusal(answer: (StatusCode, Value)) -> (StatusCode, String) {
    let reason = answer.1["reason"].as_str().unwrap_or_default().to_string();
    assert!(answer.1["error"].is_string(), "{}", answer.1);
    (answer.0, reason)
}

fn refused(status: StatusCode, reason: &str) -> (StatusCode, String) {
    (status, reason.to_string())
}

/// The names in `dir`, as the file system spells them.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn hidden_segments_are_never_moved_from_or_into() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a/n.md", "# N\n");
    write(root, ".foam/x/t.md", "# T\n");
    let app = app(root, false, None, None);
    let hidden = refused(StatusCode::BAD_REQUEST, "hidden");
    for to in [".git/x", "a/.hidden", "b/.obsidian"] {
        assert_eq!(refusal(move_folder(&app, "a", to).await), hidden, "{to}");
    }
    assert_eq!(refusal(move_folder(&app, ".foam/x", "x").await), hidden);
    assert_eq!(refusal(move_note(&app, "a/n", ".git/n").await), hidden);
    assert_eq!(refusal(move_note(&app, ".foam/x/t", "t").await), hidden);
    // The same refusal on the script API.
    let core = send(
        &app,
        Method::PATCH,
        "/core/v1/vaults/default/folders/a",
        Some(json!({ "newPath": ".git/x" })),
    )
    .await;
    assert_eq!(refusal(core), hidden);
    assert_eq!(names(root), [".foam", "a"]);
    assert_eq!(names(&root.join("a")), ["n.md"]);
    assert_eq!(names(&root.join(".foam/x")), ["t.md"]);
}

#[cfg(unix)]
#[tokio::test]
async fn symlinked_sources_and_target_folders_are_refused() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "real/sub/n.md", "# N\n");
    write(root, "a/m.md", "# M\n");
    symlink(root.join("real"), root.join("link")).unwrap();
    let app = app(root, false, None, None);
    let symlink = refused(StatusCode::CONFLICT, "symlink");
    // The symlink itself, a folder under it, a note under it.
    assert_eq!(refusal(move_folder(&app, "link", "moved").await), symlink);
    assert_eq!(
        refusal(move_folder(&app, "link/sub", "moved").await),
        symlink
    );
    assert_eq!(refusal(move_note(&app, "link/sub/n", "n").await), symlink);
    // A target folder reached through the symlink.
    assert_eq!(refusal(move_folder(&app, "a", "link/a").await), symlink);
    assert_eq!(refusal(move_note(&app, "a/m", "link/m").await), symlink);
    assert_eq!(refusal(move_note(&app, "a/m", "link/new/m").await), symlink);
    assert_eq!(names(root), ["a", "link", "real"]);
    assert_eq!(names(&root.join("real")), ["sub"]);
    assert_eq!(names(&root.join("real/sub")), ["n.md"]);
    assert_eq!(names(&root.join("a")), ["m.md"]);
}

#[tokio::test]
async fn a_folder_never_moves_into_itself() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a/n.md", "# N\n");
    let plain = app(dir.path(), false, None, None);
    let into = refused(StatusCode::BAD_REQUEST, "into-itself");
    assert_eq!(refusal(move_folder(&plain, "a", "a/b").await), into);
    assert_eq!(refusal(move_folder(&plain, "a", "a/b/c").await), into);
    // Segments, not strings: `ab` is not inside `a`.
    assert_eq!(move_folder(&plain, "a", "ab").await.0, StatusCode::OK);

    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "A/n.md", "# N\n");
    let folding = app(dir.path(), true, None, None);
    assert_eq!(refusal(move_folder(&folding, "A", "a/b").await), into);
    assert_eq!(names(dir.path()), ["A"]);
}

#[tokio::test]
async fn a_taken_name_is_refused_and_nothing_is_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "one.md", "# One\n");
    write(root, "two.md", "# Two\n");
    write(root, "a/n.md", "# N\n");
    write(root, "b/n.md", "# Other N\n");
    let app = app(root, false, None, None);
    let exists = refused(StatusCode::CONFLICT, "exists");
    assert_eq!(refusal(move_note(&app, "one", "two").await), exists);
    assert_eq!(refusal(move_note(&app, "a/n", "b/n").await), exists);
    assert_eq!(refusal(move_folder(&app, "a", "b").await), exists);
    let folder = send(
        &app,
        Method::PATCH,
        "/api/notes/one",
        Some(json!({ "folder": "a" })),
    );
    assert_eq!(folder.await.0, StatusCode::OK);
    assert_eq!(refusal(move_note(&app, "a/one", "a/n").await), exists);
    assert_eq!(
        std::fs::read_to_string(root.join("two.md")).unwrap(),
        "# Two\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("b/n.md")).unwrap(),
        "# Other N\n"
    );
    assert_eq!(names(&root.join("a")), ["n.md", "one.md"]);
}

/// Where the file system folds case: a case variant is taken, a case-only rename of the same
/// item goes through. (The real APFS rename is checked by hand on macOS: see the PR.)
#[tokio::test]
async fn case_variants_collide_and_case_only_renames_pass_where_case_folds() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Note.md", "# Note\n");
    write(root, "other.md", "# Other\n");
    write(root, "Docs/d.md", "# D\n");
    write(root, "docs2/e.md", "# E\n");
    let app = app(root, true, None, None);
    let exists = refused(StatusCode::CONFLICT, "exists");
    assert_eq!(refusal(move_note(&app, "other", "note").await), exists);
    assert_eq!(refusal(move_note(&app, "other", "NOTE").await), exists);
    assert_eq!(refusal(move_folder(&app, "docs2", "docs").await), exists);

    assert_eq!(move_note(&app, "Note", "note").await.0, StatusCode::OK);
    assert_eq!(move_folder(&app, "Docs", "docs").await.0, StatusCode::OK);
    assert_eq!(names(root), ["docs", "docs2", "note.md", "other.md"]);
    assert_eq!(
        std::fs::read_to_string(root.join("note.md")).unwrap(),
        "# Note\n"
    );
    assert_eq!(names(&root.join("docs")), ["d.md"]);
}

/// APFS takes `café` in NFC and in NFD for one name: a move onto the other form of another
/// note's name is a collision, never a silent replacement.
#[tokio::test]
async fn a_unicode_variant_of_another_name_is_taken() {
    let (nfd, nfc) = ("cafe\u{301}", "caf\u{e9}");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, &format!("{nfd}.md"), "# Mine\n");
    write(root, "other.md", "# Other\n");
    let app = app(root, true, None, None);
    let exists = refused(StatusCode::CONFLICT, "exists");
    assert_eq!(refusal(move_note(&app, "other", nfc).await), exists);
    assert_eq!(
        refusal(move_note(&app, "other", "CAFE\u{301}").await),
        exists
    );
    let mine = std::fs::read_to_string(root.join(format!("{nfd}.md"))).unwrap();
    assert_eq!(mine, "# Mine\n");
    assert_eq!(
        std::fs::read_to_string(root.join("other.md")).unwrap(),
        "# Other\n"
    );
}

/// Where the real file system folds case (macOS, Windows), a path given in another case than
/// on disk names the same item: it moves or is deleted, never refused as a symlink.
#[tokio::test]
async fn a_path_in_another_case_names_the_item_where_case_folds() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Probe", "");
    let folds = root.join("PROBE").exists();
    std::fs::remove_file(root.join("Probe")).unwrap();
    if !folds {
        // A case-sensitive file system (Linux CI): there is no such path.
        return;
    }
    write(root, "Docs/Sub/n.md", "# N\n");
    write(root, "Old/x.md", "# X\n");
    write(root, "Trash/t.md", "# T\n");
    let app = app(root, true, None, None);
    assert_eq!(
        move_folder(&app, "docs/sub", "moved").await.0,
        StatusCode::OK
    );
    // The answer names the note as the index does: `Docs`, its case on disk.
    let (status, body) = move_note(&app, "old/X", "DOCS/y").await;
    assert_eq!((status, &body["id"]), (StatusCode::OK, &json!("Docs/y")));
    let deleted = send(
        &app,
        Method::DELETE,
        "/api/folders/trash?recursive=1",
        Some(json!({})),
    );
    assert_eq!(deleted.await.0, StatusCode::OK);
    assert_eq!(names(root), ["Docs", "Old", "moved"]);
    assert_eq!(names(&root.join("Docs")), ["y.md"]);
}

/// A rename through a temp name cut short (a crash between its two steps) is finished when the
/// vault opens again; an item whose name was taken meanwhile stays put, with its journal.
#[tokio::test]
async fn a_rename_cut_short_is_finished_at_the_next_open() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let journal = |name: &str, temp: &str, to: &str| {
        let entry = json!({ "temp": temp, "to": to }).to_string();
        write(root, &format!(".fluffmind-rename-{name}.tmp"), &entry);
    };
    // Cut between the steps: the note waits under its temp name.
    write(root, "a/.fluffmind-9-0.tmp", "# Note\n");
    journal("9", "a/.fluffmind-9-0.tmp", "a/Note.md");
    // Cut between the steps, a folder this time.
    write(root, ".fluffmind-9-1.tmp/d.md", "# D\n");
    journal("8", ".fluffmind-9-1.tmp", "Docs");
    // The target was taken meanwhile: nothing replaced.
    write(root, "b/.fluffmind-9-2.tmp", "# Waiting\n");
    write(root, "b/x.md", "# Taken\n");
    journal("7", "b/.fluffmind-9-2.tmp", "b/x.md");
    // Done (or never started): only the journal is left.
    journal("6", "c/.fluffmind-9-3.tmp", "c/y.md");
    write(root, ".fluffmind-rename-5.tmp", "not json");

    let app = app(root, false, None, None);
    assert_eq!(names(&root.join("a")), ["Note.md"]);
    assert_eq!(
        std::fs::read_to_string(root.join("a/Note.md")).unwrap(),
        "# Note\n"
    );
    assert_eq!(names(&root.join("Docs")), ["d.md"]);
    assert_eq!(names(&root.join("b")), [".fluffmind-9-2.tmp", "x.md"]);
    assert_eq!(
        std::fs::read_to_string(root.join("b/x.md")).unwrap(),
        "# Taken\n"
    );
    assert_eq!(
        names(root),
        [
            ".fluffmind-rename-5.tmp",
            ".fluffmind-rename-7.tmp",
            "Docs",
            "a",
            "b"
        ]
    );
    let (_, list) = send(&app, Method::GET, "/api/notes", None).await;
    let ids: Vec<&str> = list["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["Docs/d", "a/Note", "b/x"]);
}

#[tokio::test]
async fn a_folder_over_the_cap_is_not_moved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for n in ["1", "2", "3"] {
        write(root, &format!("small/{n}.md"), "# n\n");
    }
    for n in ["1", "2"] {
        write(root, &format!("big/sub/{n}.md"), "# n\n");
    }
    write(root, "big/x.md", "# x\n");
    // `big` holds 4 entries: `sub`, its 2 notes and `x.md`.
    let app = app(root, false, Some(3), None);
    let too_large = refused(StatusCode::PAYLOAD_TOO_LARGE, "too-large");
    assert_eq!(refusal(move_folder(&app, "big", "moved").await), too_large);
    assert_eq!(names(root), ["big", "small"]);
    assert_eq!(move_folder(&app, "small", "moved").await.0, StatusCode::OK);
}

fn sha256(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

#[tokio::test]
async fn a_save_with_a_hash_never_recreates_a_moved_note() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "n.md", "# N\n");
    let app = app(root, false, None, None);
    assert_eq!(move_note(&app, "n", "m").await.0, StatusCode::OK);
    let stale = json!({ "content": "# Mine\n", "expectedContentHash": sha256("# N\n") });
    let gone = send(&app, Method::PUT, "/api/notes/n", Some(stale)).await;
    assert_eq!(refusal(gone), refused(StatusCode::CONFLICT, "gone"));
    assert!(!root.join("n.md").exists());
    // A script's save (no hash) still creates.
    let script = json!({ "content": "# New\n" });
    let created = send(&app, Method::PUT, "/api/notes/n", Some(script)).await;
    assert_eq!(created.0, StatusCode::OK);
    assert_eq!(
        std::fs::read_to_string(root.join("n.md")).unwrap(),
        "# New\n"
    );
}

#[tokio::test]
async fn a_recursive_delete_refuses_files_the_app_does_not_show() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "txt/n.md", "# N\n");
    write(root, "txt/deep/readme.txt", "plain\n");
    write(root, "git/n.md", "# N\n");
    write(root, "git/.git/HEAD", "ref: refs/heads/main\n");
    write(root, "dot/.env", "SECRET=1\n");
    write(root, "shown/n.md", "# N\n");
    write(root, "shown/.fluffmind-folder", "{}\n");
    write(root, "shown/attachments/pic.png", "png\n");
    write(root, "shown/sub/doc.pdf", "pdf\n");
    // HTML pages (ADR-033) are shown, so they go with the folder.
    write(root, "shown/demo.html", "<p>demo</p>\n");
    write(root, "shown/sub/OLD.HTM", "<p>old</p>\n");
    // What Finder and Explorer leave behind goes with the folder (`OS_JUNK`), an AppleDouble
    // file (its magic number) only next to the file it describes.
    let apple_double = "\u{0}\u{5}\u{16}\u{7}\u{0}\u{2}\u{0}\u{0}Mac OS X";
    for junk in [".DS_Store", "Thumbs.db", "desktop.ini"] {
        write(root, &format!("shown/{junk}"), "junk\n");
    }
    for junk in ["._n.md", "sub/._doc.pdf"] {
        write(root, &format!("shown/{junk}"), apple_double);
    }
    write(root, "orphan/n.md", "# N\n");
    write(root, "orphan/._gone.md", apple_double);
    // A user's own `._n.md` (not AppleDouble) is a note the app does not show.
    write(root, "mine/n.md", "# N\n");
    write(root, "mine/._n.md", "# My scratch notes\n");
    write(root, "real/x.md", "# X\n");
    let mut refused_folders = vec!["txt", "git", "dot", "orphan", "mine"];
    #[cfg(unix)]
    {
        write(root, "linked/n.md", "# N\n");
        std::os::unix::fs::symlink(root.join("real"), root.join("linked/to-real")).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("alias")).unwrap();
        refused_folders.extend(["linked", "alias"]);
    }
    let app = app(root, false, None, None);
    for folder in &refused_folders {
        let uri = format!("/api/folders/{folder}?recursive=1");
        let answer = send(&app, Method::DELETE, &uri, Some(json!({}))).await;
        assert_eq!(
            refusal(answer),
            refused(StatusCode::CONFLICT, "unknown-files"),
            "{folder}"
        );
        assert!(root.join(folder).exists(), "{folder}");
    }
    assert_eq!(names(&root.join("real")), ["x.md"]);
    let shown = send(
        &app,
        Method::DELETE,
        "/api/folders/shown?recursive=1",
        Some(json!({})),
    );
    assert_eq!(shown.await.0, StatusCode::OK);
    assert!(!root.join("shown").exists());
}

/// An open `/api/events` stream: its events' JSON, one at a time.
struct Events(Body, String);

impl Events {
    async fn open(app: &Router, uri: &str) -> Self {
        let request = Request::get(uri).body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        Self(response.into_body(), String::new())
    }

    async fn next(&mut self) -> Value {
        loop {
            if let Some(end) = self.1.find("\n\n") {
                let block: String = self.1.drain(..end + 2).collect();
                if let Some(data) = block.lines().find_map(|l| l.strip_prefix("data: ")) {
                    return serde_json::from_str(data).unwrap();
                }
                continue;
            }
            let frame = tokio::time::timeout(std::time::Duration::from_secs(5), self.0.frame())
                .await
                .expect("no event in 5 s")
                .expect("the stream ended")
                .unwrap();
            if let Ok(data) = frame.into_data() {
                self.1.push_str(&String::from_utf8_lossy(&data));
            }
        }
    }
}

#[tokio::test]
async fn a_move_sends_moved_then_the_events_listeners_know() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a/n.md", "# N\n");
    let app = app(root, false, None, None);
    let mut ui = Events::open(&app, "/api/events").await;
    let mut core = Events::open(&app, "/core/v1/events").await;

    assert_eq!(move_note(&app, "a/n", "a/m").await.0, StatusCode::OK);
    let base = json!({ "type": "vault-invalidate", "workspaceId": "default" });
    let with = |extra: Value| {
        let mut event = base.clone();
        event
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        event
    };
    assert_eq!(
        ui.next().await,
        with(json!({ "reason": "moved", "path": "a/n", "to": "a/m", "folder": false }))
    );
    assert_eq!(
        ui.next().await,
        with(json!({ "reason": "note-write", "noteId": "a/n" }))
    );
    assert_eq!(
        ui.next().await,
        with(json!({ "reason": "note-write", "noteId": "a/m" }))
    );
    assert_eq!(
        core.next().await,
        json!({ "vault": "default", "change": "moved", "id": "a/n", "to": "a/m", "folder": false })
    );

    assert_eq!(move_folder(&app, "a", "b").await.0, StatusCode::OK);
    assert_eq!(
        ui.next().await,
        with(json!({ "reason": "moved", "path": "a", "to": "b", "folder": true }))
    );
    assert_eq!(ui.next().await, with(json!({ "reason": "index" })));
    // A refused move sends nothing: the next event is the next real change.
    assert_eq!(
        refusal(move_folder(&app, "b", ".git").await).0,
        StatusCode::BAD_REQUEST
    );
    let saved = send(
        &app,
        Method::PUT,
        "/api/notes/c",
        Some(json!({ "content": "# C\n" })),
    );
    assert_eq!(saved.await.0, StatusCode::OK);
    assert_eq!(
        ui.next().await,
        with(json!({ "reason": "note-write", "noteId": "c" }))
    );
}

#[tokio::test]
async fn pins_follow_a_successful_move_only() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a/n.md", "# N\n");
    write(root, "b/n.md", "# Other\n");
    write(root, "one.md", "# One\n");
    let app = app(root, false, None, Some(data.path()));
    let pins = "/api/vaults/default/prefs/pins";
    let set = json!({ "pins": ["a/n", "one"] });
    assert_eq!(
        send(&app, Method::PUT, pins, Some(set)).await.0,
        StatusCode::OK
    );

    assert_eq!(move_folder(&app, "a", "b").await.0, StatusCode::CONFLICT);
    assert_eq!(
        move_note(&app, "one", ".hidden").await.0,
        StatusCode::BAD_REQUEST
    );
    let (_, kept) = send(&app, Method::GET, pins, None).await;
    assert_eq!(kept, json!({ "pins": ["a/n", "one"] }));

    assert_eq!(move_folder(&app, "a", "c").await.0, StatusCode::OK);
    assert_eq!(move_note(&app, "one", "uno").await.0, StatusCode::OK);
    let (_, moved) = send(&app, Method::GET, pins, None).await;
    assert_eq!(moved, json!({ "pins": ["c/n", "uno"] }));
}
