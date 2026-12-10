//! A move or rename rewrites the links that pointed to it (ADR-028 § 2–5, card M1b), against
//! the binary's routes: every link form, bare names and the collateral case, a folder with its
//! attachments, the lossless corpus byte for byte, notes left as they were (`skipped`), one
//! snapshot commit, a failed swap rolled back, a move cut short finished at the next open, old
//! temp files swept, and the plan budget.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use fluffmind_server::snapshot::{find_git, GitMode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

fn write(root: &Path, rel: &str, content: impl AsRef<[u8]>) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn config(vault: &Path) -> Config {
    Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.to_path_buf(),
            ..Default::default()
        }],
        folds_case: Some(false),
        ..Default::default()
    }
}

fn app(vault: &Path) -> Router {
    router(config(vault)).unwrap()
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

async fn move_note(app: &Router, from: &str, to: &str) -> (StatusCode, Value) {
    let uri = format!("/api/notes/{from}");
    send(app, Method::PATCH, &uri, Some(json!({ "newId": to }))).await
}

async fn move_folder(app: &Router, from: &str, to: &str) -> (StatusCode, Value) {
    let uri = format!("/api/folders/{from}");
    send(app, Method::PATCH, &uri, Some(json!({ "newPath": to }))).await
}

/// Every file under `root` (but `.git`) with its bytes, sorted by path.
fn files(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                if entry.file_name() != ".git" {
                    stack.push(path);
                }
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, std::fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

struct Events(Body, String);

impl Events {
    async fn open(app: &Router) -> Self {
        let request = Request::get("/api/events").body(Body::empty()).unwrap();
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
            let frame = tokio::time::timeout(Duration::from_secs(5), self.0.frame())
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
async fn a_note_move_rewrites_every_form_of_link_to_it_and_inside_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "old/n.md",
        "# N\n\nSee [a](../a.md), ![i](../img.png) and [[a]].\n",
    );
    write(
        root,
        "a.md",
        "# A\n\n[[old/n]] [[old/n|alias]] [[old/n#H]] [[old/n#^id]] ![[old/n]] [x](old/n.md) [r]\n\n[r]: old/n.md\n",
    );
    write(root, "sub/b.md", "[y](../old/n.md \"T\")\n");
    write(root, "img.png", b"\x89PNG\r\n\x1a\n");
    write(root, "plain.md", "# Plain\n\nNo link.\n");
    let app = app(root);
    let mut events = Events::open(&app).await;

    let (status, body) = move_note(&app, "old/n", "archive/2024/n").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], "archive/2024/n");
    assert_eq!(
        body["links"],
        json!({ "notes": 3, "links": 10, "skipped": [] })
    );
    // `[[old/n]]` too, although the index would still find `n` by its basename.
    assert_eq!(
        read(root, "a.md"),
        "# A\n\n[[archive/2024/n]] [[archive/2024/n|alias]] [[archive/2024/n#H]] \
         [[archive/2024/n#^id]] ![[archive/2024/n]] [x](archive/2024/n.md) [r]\n\n[r]: archive/2024/n.md\n"
    );
    assert_eq!(read(root, "sub/b.md"), "[y](../archive/2024/n.md \"T\")\n");
    // Its own relative links follow its new folder; the bare `[[a]]` still resolves.
    assert_eq!(
        read(root, "archive/2024/n.md"),
        "# N\n\nSee [a](../../a.md), ![i](../../img.png) and [[a]].\n"
    );
    assert_eq!(read(root, "plain.md"), "# Plain\n\nNo link.\n");

    // `moved`, the events today's listeners know, then one write per rewritten note.
    let reasons: Vec<Value> = [
        events.next().await,
        events.next().await,
        events.next().await,
        events.next().await,
        events.next().await,
        events.next().await,
    ]
    .iter()
    .map(|e| json!([e["reason"], e["path"].as_str().or(e["noteId"].as_str())]))
    .collect();
    assert_eq!(reasons[0], json!(["moved", "old/n"]));
    let mut writes: Vec<_> = reasons[3..].iter().map(|r| r[1].clone()).collect();
    writes.sort_by_key(|v| v.to_string());
    assert_eq!(
        writes,
        [json!("a"), json!("archive/2024/n"), json!("sub/b")]
    );
    // The index reads the rewritten links: a backlink again.
    let (_, read_back) = send(&app, Method::GET, "/api/notes/archive/2024/n", None).await;
    let backlinks: Vec<_> = read_back["backlinks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].as_str().unwrap().to_string())
        .collect();
    assert!(backlinks.contains(&"a".to_string()), "{read_back}");
}

#[tokio::test]
async fn bare_names_stay_while_unique_and_become_paths_with_the_collateral() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a/n.md", "# N\n");
    write(root, "b/m.md", "# M\n");
    write(root, "x.md", "[[n]] and [[m]]\n");
    let app = app(root);

    // Still the only `n`: untouched.
    let (status, body) = move_note(&app, "a/n", "c/n").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["links"],
        json!({ "notes": 0, "links": 0, "skipped": [] })
    );
    assert_eq!(read(root, "x.md"), "[[n]] and [[m]]\n");

    // Renamed to `m`, a basename `b/m` has: both bare links become paths.
    let (status, body) = move_note(&app, "c/n", "c/m").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["links"],
        json!({ "notes": 1, "links": 2, "skipped": [] })
    );
    assert_eq!(read(root, "x.md"), "[[c/m]] and [[b/m]]\n");
}

#[tokio::test]
async fn a_rename_rewrites_bare_names_and_links_only_the_spa_found() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "n.md", "No title, so its file name.\n");
    write(root, "t.md", "# Title Of Note\n");
    write(root, "x.md", "[[n]] [[N]] [[Title Of Note]] [[n.md]]\n");
    let app = app(root);

    assert_eq!(move_note(&app, "n", "m").await.0, StatusCode::OK);
    // `[[N]]` resolved in the SPA only (another case): the full path.
    assert_eq!(
        read(root, "x.md"),
        "[[m]] [[m]] [[Title Of Note]] [[m.md]]\n"
    );
    // The title still names `t` after its move: a title link stays.
    assert_eq!(move_note(&app, "t", "f/t").await.0, StatusCode::OK);
    assert_eq!(
        read(root, "x.md"),
        "[[m]] [[m]] [[Title Of Note]] [[m.md]]\n"
    );
}

#[tokio::test]
async fn a_folder_move_rewrites_links_to_its_notes_and_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "p/a.md",
        "[up](../x.md) [b](sub/b.md) ![i](img.png)\n",
    );
    write(root, "p/sub/b.md", "# B\n");
    write(root, "p/img.png", b"\x89PNG\r\n\x1a\n");
    write(root, "p/doc one.pdf", b"%PDF-1.4\n");
    write(
        root,
        "x.md",
        "[[p/a]] ![[p/img.png]] ![alt](p/img.png \"T\") [d](<p/doc one.pdf>) \
         [e](p/doc%20one.pdf?x=1#page=2) [f](./p/sub/b.md#h) [[img.png]]\n",
    );
    let app = app(root);

    let (status, body) = move_folder(&app, "p", "q/p2").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["path"], "q/p2");
    assert_eq!(
        body["links"],
        json!({ "notes": 2, "links": 7, "skipped": [] })
    );
    // `<angle>` and percent-encoded forms kept, `#fragment`, `?query` and titles too; the bare
    // `[[img.png]]` still finds the only file of that name.
    assert_eq!(
        read(root, "x.md"),
        "[[q/p2/a]] ![[q/p2/img.png]] ![alt](q/p2/img.png \"T\") [d](<q/p2/doc one.pdf>) \
         [e](q/p2/doc%20one.pdf?x=1#page=2) [f](./q/p2/sub/b.md#h) [[img.png]]\n"
    );
    assert_eq!(
        read(root, "q/p2/a.md"),
        "[up](../../x.md) [b](sub/b.md) ![i](img.png)\n"
    );
    assert!(root.join("q/p2/img.png").is_file());
    assert!(!root.join("p").exists());
}

/// The JS single-quoted strings of each `['label', 'markdown']` line of the editor's
/// `lossless-corpus.ts` (the template-literal entry aside).
fn lossless_corpus() -> Vec<(String, String)> {
    let source = include_str!("../../../packages/editor-blocks/src/fixtures/lossless-corpus.ts");
    let mut corpus = Vec::new();
    for line in source.lines() {
        if !line.trim_start().starts_with("['") || line.contains('`') {
            continue;
        }
        let mut strings = Vec::new();
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            if c != '\'' {
                continue;
            }
            let mut text = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\'' => break,
                    '\\' => match chars.next().unwrap() {
                        'n' => text.push('\n'),
                        'r' => text.push('\r'),
                        't' => text.push('\t'),
                        other => text.push(other),
                    },
                    c => text.push(c),
                }
            }
            strings.push(text);
        }
        if let [label, markdown] = strings.as_slice() {
            corpus.push((label.clone(), markdown.clone()));
        }
    }
    assert!(corpus.len() >= 22, "{}", corpus.len());
    corpus
}

#[tokio::test]
async fn the_lossless_corpus_and_link_cases_change_in_their_planned_bytes_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "old/n.md", "# N\n");
    // `(file, before, after)`: the corpus notes, every other one with links appended.
    let mut cases: Vec<(String, String, String)> = Vec::new();
    for (i, (_, markdown)) in lossless_corpus().into_iter().enumerate() {
        let (before, after) = match i % 2 {
            0 => (markdown.clone(), markdown),
            _ => (
                format!("{markdown}\n\nSee [[old/n]] and [l](../old/n.md).\n"),
                format!("{markdown}\n\nSee [[new/n]] and [l](../new/n.md).\n"),
            ),
        };
        cases.push((format!("corpus/c{i}.md"), before, after));
    }
    let link_cases = [
        ("crlf", "# T\r\n\r\n[[old/n]]\r\nnext [x](old/n.md)\r\n", "# T\r\n\r\n[[new/n]]\r\nnext [x](new/n.md)\r\n"),
        ("bom", "\u{feff}[[old/n]]\n", "\u{feff}[[new/n]]\n"),
        ("escaped", "\\[[old/n]] and \\[x](old/n.md)\n", "\\[[new/n]] and \\[x](old/n.md)\n"),
        ("code", "`[[old/n]]`\n\n```\n[[old/n]] [x](old/n.md)\n```\n\n    [[old/n]]\n", "`[[old/n]]`\n\n```\n[[old/n]] [x](old/n.md)\n```\n\n    [[old/n]]\n"),
        ("callout", "> [!note] [[old/n]]\n> body [[old/n|n]]\n", "> [!note] [[new/n]]\n> body [[new/n|n]]\n"),
        ("board", "---\nkanban-plugin: basic\n---\n\n## Todo\n\n- [ ] [[old/n]] card\n\n%% kanban:settings\n```\n{}\n```\n%%\n", "---\nkanban-plugin: basic\n---\n\n## Todo\n\n- [ ] [[new/n]] card\n\n%% kanban:settings\n```\n{}\n```\n%%\n"),
        ("html and urls", "<a href=\"old/n.md\">x</a> [w](https://e.x/old/n.md) [[old/n]]\n", "<a href=\"old/n.md\">x</a> [w](https://e.x/old/n.md) [[new/n]]\n"),
    ];
    for (name, before, after) in link_cases {
        cases.push((format!("{name}.md"), before.into(), after.into()));
    }
    for (file, before, _) in &cases {
        write(root, file, before);
    }
    let stamp = |file: &str| {
        std::fs::metadata(root.join(file))
            .unwrap()
            .modified()
            .unwrap()
    };
    let stamps: Vec<SystemTime> = cases.iter().map(|(file, ..)| stamp(file)).collect();
    // A later write would get a later mtime.
    std::thread::sleep(Duration::from_millis(20));
    let app = app(root);

    let (status, body) = move_note(&app, "old/n", "new/n").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["links"]["skipped"], json!([]));
    for ((file, before, after), stamp_before) in cases.iter().zip(stamps) {
        assert_eq!(&read(root, file), after, "{file}");
        if before == after {
            assert_eq!(stamp(file), stamp_before, "{file} was written");
        }
    }
}

#[tokio::test]
async fn notes_it_cannot_rewrite_are_listed_and_left_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "old/n.md", "# N\n");
    write(root, "latin1.md", b"caf\xe9 [[old/n]]\n".as_slice());
    write(root, "refused.md", "---\na: [\n---\n[[old/n]]\n");
    // A folded block cannot be patched in place: its body link is not rewritten either.
    write(
        root,
        "folded.md",
        "---\nup: >\n  [[old/n]]\n---\nBody [[old/n]]\n",
    );
    write(root, "fine.md", "[[old/n]]\n");
    let before = files(root);
    let app = app(root);

    let (status, body) = move_note(&app, "old/n", "new/n").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut skipped: Vec<_> = body["links"]["skipped"].as_array().unwrap().clone();
    skipped.sort_by_key(|v| v.to_string());
    assert_eq!(
        skipped,
        [
            json!({ "id": "folded", "reason": "frontmatter-style" }),
            json!({ "id": "latin1", "reason": "not-utf8" }),
            json!({ "id": "refused", "reason": "bad-frontmatter" }),
        ]
    );
    assert_eq!(body["links"]["notes"], 1);
    for (file, bytes) in before {
        match file.as_str() {
            "fine.md" => assert_eq!(read(root, "fine.md"), "[[new/n]]\n"),
            "old/n.md" => assert!(root.join("new/n.md").is_file()),
            _ => assert_eq!(std::fs::read(root.join(&file)).unwrap(), bytes, "{file}"),
        }
    }
}

/// `tests/fixtures/frontmatter-links/` (ADR-028 § 3, card M1c): each `<note>.md` sits in
/// `notes/` next to folder `old` (note `n`, `a.png`), which moves to the case's `to`. After it,
/// the note holds the bytes of `<note>.after.md` (body and frontmatter links in one write), or it
/// is left as it was and listed in `skipped` with the case's reason.
#[tokio::test]
async fn frontmatter_links_are_patched_in_place_as_the_fixtures_say() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontmatter-links");
    let cases: Vec<Value> = serde_json::from_str(&read(&fixtures, "cases.json")).unwrap();
    for case in cases {
        let note = case["note"].as_str().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "old/n.md", "# N\n");
        write(root, "old/a.png", b"\x89PNG\r\n\x1a\n");
        let before = read(&fixtures, &format!("{note}.md"));
        let file = format!("notes/{note}.md");
        write(root, &file, &before);

        let to = case["to"].as_str().unwrap();
        let (status, body) = move_folder(&app(root), "old", to).await;
        assert_eq!(status, StatusCode::OK, "{note}: {body}");
        let links = &body["links"];
        match case["skipped"].as_str() {
            Some(reason) => {
                let id = format!("notes/{note}");
                let skipped = json!([{ "id": id, "reason": reason }]);
                assert_eq!(links["skipped"], skipped, "{note}");
                assert_eq!(read(root, &file), before, "{note}");
            }
            None => {
                assert_eq!(links["skipped"], json!([]), "{note}");
                let expected = read(&fixtures, &format!("{note}.after.md"));
                assert_eq!(read(root, &file), expected, "{note}");
                assert_eq!(links["notes"], 1, "{note}");
                assert_eq!(links["links"], case["links"], "{note}");
            }
        }
    }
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

#[tokio::test]
async fn one_snapshot_commit_holds_the_move_and_the_rewrites() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let body = "# Plan\n\nA note long enough for git to see the rename as one.\n".repeat(4);
    write(root, "old/n.md", &body);
    write(root, "a.md", "See [[old/n]].\n");
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "base"]);
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: root.to_path_buf(),
            git: GitMode::Commit,
            ..Default::default()
        }],
        git: Some(find_git().expect("this test needs git on PATH")),
        snapshot_idle: Duration::from_secs(60),
        folds_case: Some(false),
        ..Default::default()
    })
    .unwrap();

    assert_eq!(move_note(&app, "old/n", "new/n").await.0, StatusCode::OK);
    let snapshot = "/core/v1/vaults/default/snapshot";
    let (status, answer) = send(&app, Method::POST, snapshot, Some(json!({}))).await;
    assert_eq!(
        (status, &answer["status"]),
        (StatusCode::OK, &json!("clean")),
        "{answer}"
    );
    assert_eq!(git(root, &["rev-list", "--count", "HEAD"]), "2");
    let changed = git(root, &["show", "--name-status", "-M", "--format=", "HEAD"]);
    let mut lines: Vec<&str> = changed.lines().collect();
    lines.sort();
    assert_eq!(lines, ["M\ta.md", "R100\told/n.md\tnew/n.md"]);
    assert_eq!(git(root, &["show", "HEAD:a.md"]), "See [[new/n]].");
    let history = git(root, &["log", "--follow", "--format=%s", "--", "new/n.md"]);
    assert_eq!(history.lines().count(), 2, "{history}");
}

/// Every `.fluffmind-*` file left under `root`.
fn leftovers(root: &Path) -> Vec<String> {
    files(root)
        .into_iter()
        .map(|(path, _)| path)
        .filter(|path| path.rsplit('/').next().unwrap().starts_with(".fluffmind-"))
        .collect()
}

#[tokio::test]
async fn a_failed_swap_restores_every_file_and_the_item() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "p/n.md", "[up](../a.md)\n");
    write(root, "a.md", "[[p/n]]\n");
    write(root, "b.md", "[[p/n]] again\n");
    let before = files(root);
    let app = router(Config {
        move_fail_swap_at: Some(2),
        ..config(root)
    })
    .unwrap();

    let (status, body) = move_folder(&app, "p", "q/p").await;
    assert_eq!(
        (status, &body["reason"]),
        (StatusCode::INTERNAL_SERVER_ERROR, &json!("move-failed")),
        "{body}"
    );
    assert!(body["error"].as_str().unwrap().contains("undone"), "{body}");
    assert_eq!(files(root), before);
    assert!(leftovers(root).is_empty(), "{:?}", leftovers(root));
    // Nothing half done: the same move then succeeds.
    let again = self::app(root);
    assert_eq!(move_folder(&again, "p", "q/p").await.0, StatusCode::OK);
    assert_eq!(read(root, "a.md"), "[[q/p/n]]\n");
}

#[tokio::test]
async fn a_new_path_holding_link_syntax_is_encoded_or_reported() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "p/n.md", "# N\n");
    write(root, "p/a b.pdf", b"%PDF-1.4\n");
    write(root, "wiki.md", "[[p/n#H]]\n");
    write(root, "md.md", "[x](p/n.md) [d](<p/a b.pdf>)\n");
    let app = app(root);
    let (status, body) = move_folder(&app, "p", "q#1").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // `[[q#1/n#H]]` would name note `q`: left and reported.
    assert_eq!(
        body["links"]["skipped"],
        json!([{ "id": "wiki", "reason": "wikilink-chars" }])
    );
    assert_eq!(read(root, "wiki.md"), "[[p/n#H]]\n");
    assert_eq!(
        read(root, "md.md"),
        "[x](q%231/n.md) [d](<q%231/a b.pdf>)\n"
    );
}

#[tokio::test]
async fn notes_over_16_mb_are_reported_not_assumed_link_free() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "old/n.md", "# N\n");
    let mut big = b"[[old/n]]\n".to_vec();
    big.resize(16 * 1024 * 1024 + 1, b'x');
    write(root, "big.md", &big);
    let app = app(root);
    let (status, body) = move_note(&app, "old/n", "new/n").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["links"]["skipped"],
        json!([{ "id": "big", "reason": "too-large" }])
    );
    assert_eq!(std::fs::read(root.join("big.md")).unwrap(), big);
}

/// ADR-028 § 5: the caller going away (a closed tab, the relay's deadline) never cuts a move
/// between its swaps and its events.
#[tokio::test]
async fn a_move_whose_caller_goes_away_still_ends_with_its_events() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "old/n.md", "# N\n");
    // Fewer than the 256 events a subscriber buffers.
    for i in 0..200 {
        write(
            root,
            &format!("l/n{i}.md"),
            format!("# L{i}\n\n[[old/n]]\n"),
        );
    }
    let app = app(root);
    send(&app, Method::GET, "/api/notes", None).await;
    let mut events = Events::open(&app).await;
    let request = Request::builder()
        .method(Method::PATCH)
        .uri("/api/notes/old/n")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "newId": "new/n" }).to_string()))
        .unwrap();
    let cut = tokio::time::timeout(Duration::from_millis(1), app.clone().oneshot(request)).await;
    assert!(
        cut.is_err(),
        "the move answered within 1 ms: nothing was cut"
    );
    assert_eq!(events.next().await["reason"], "moved");
    // `deleted`, `created`, then one write per rewritten note.
    for _ in 0..202 {
        events.next().await;
    }
    for i in 0..200 {
        assert_eq!(
            read(root, &format!("l/n{i}.md")),
            format!("# L{i}\n\n[[new/n]]\n")
        );
    }
    assert!(leftovers(root).is_empty(), "{:?}", leftovers(root));
}

#[tokio::test]
async fn a_lowered_budget_moves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "old/n.md", "# N\n");
    write(root, "a.md", "[[old/n]]\n");
    let before = files(root);
    let app = router(Config {
        move_budget: Some(Duration::ZERO),
        ..config(root)
    })
    .unwrap();
    let (status, body) = move_note(&app, "old/n", "new/n").await;
    assert_eq!(
        (status, &body["reason"]),
        (StatusCode::SERVICE_UNAVAILABLE, &json!("too-slow")),
        "{body}"
    );
    assert_eq!(files(root), before);
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

async fn move_file(app: &Router, from: &str, to: &str) -> (StatusCode, Value) {
    let uri = format!("/api/attachments/{from}");
    send(app, Method::PATCH, &uri, Some(json!({ "newPath": to }))).await
}

/// ADR-029 § 3: one attachment moved alone, every link to it rewritten, its events.
#[tokio::test]
async fn an_attachment_move_rewrites_the_links_to_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "projects/attachments/a.png", PNG);
    write(root, "other/b.png", PNG);
    write(
        root,
        "projects/plan.md",
        "---\ncover: attachments/a.png\n---\n![](attachments/a.png) [[a.png]] \
         ![[projects/attachments/a.png]] [[b.png]]\n",
    );
    write(root, "x.md", "No link.\n");
    let app = app(root);
    let mut events = Events::open(&app).await;

    // `archive/` does not exist: created (owner decision 2).
    let (status, body) = move_file(
        &app,
        "projects/attachments/a.png",
        "archive/attachments/a.png",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "path": "archive/attachments/a.png",
                "links": { "notes": 1, "links": 3, "skipped": [] } })
    );
    assert_eq!(
        std::fs::read(root.join("archive/attachments/a.png")).unwrap(),
        PNG
    );
    assert!(!root.join("projects/attachments/a.png").exists());
    // `[[a.png]]` stays: the bare name is still unique.
    assert_eq!(
        read(root, "projects/plan.md"),
        "---\ncover: ../archive/attachments/a.png\n---\n![](../archive/attachments/a.png) \
         [[a.png]] ![[archive/attachments/a.png]] [[b.png]]\n"
    );
    let moved = events.next().await;
    assert_eq!(
        (
            &moved["reason"],
            &moved["path"],
            &moved["to"],
            &moved["folder"]
        ),
        (
            &json!("moved"),
            &json!("projects/attachments/a.png"),
            &json!("archive/attachments/a.png"),
            &json!(false)
        )
    );
    let listed = events.next().await;
    assert_eq!(
        (&listed["reason"], &listed["path"]),
        (&json!("attachment"), &json!("archive/attachments/a.png"))
    );
    let written = events.next().await;
    assert_eq!(
        (&written["reason"], &written["noteId"]),
        (&json!("note-write"), &json!("projects/plan"))
    );
    let (_, list) = send(&app, Method::GET, "/api/attachments", None).await;
    assert_eq!(
        list["attachments"],
        json!([{ "path": "archive/attachments/a.png", "size": PNG.len() },
               { "path": "other/b.png", "size": PNG.len() }])
    );

    // A rename onto a name another file has: both bare names become paths.
    let (status, body) = move_file(
        &app,
        "archive/attachments/a.png",
        "archive/attachments/b.png",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        read(root, "projects/plan.md"),
        "---\ncover: ../archive/attachments/b.png\n---\n![](../archive/attachments/b.png) \
         [[archive/attachments/b.png]] ![[archive/attachments/b.png]] [[other/b.png]]\n"
    );
    assert_eq!(read(root, "x.md"), "No link.\n");
    assert!(leftovers(root).is_empty(), "{:?}", leftovers(root));
}

#[tokio::test]
async fn an_attachment_move_keeps_its_extension_and_takes_no_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "p/a.PNG", PNG);
    write(root, "p/b.png", PNG);
    write(root, "p/n.md", "![](a.PNG)\n");
    write(root, ".hidden/c.png", PNG);
    let before = files(root);
    let app = app(root);
    for (to, reason) in [
        ("p/b.jpg", "extension"),
        ("p/b", "extension"),
        ("p/b.png", "exists"),
        (".hidden/a.png", "hidden"),
    ] {
        let (status, body) = move_file(&app, "p/a.PNG", to).await;
        assert_eq!(body["reason"], reason, "{to}: {status} {body}");
    }
    assert_eq!(
        move_file(&app, "p/a.PNG", "p/b.png").await.0,
        StatusCode::CONFLICT
    );
    for (from, status) in [
        ("p/missing.png", StatusCode::NOT_FOUND),
        ("p/n.md", StatusCode::NOT_FOUND),
        (".hidden/c.png", StatusCode::BAD_REQUEST),
    ] {
        assert_eq!(move_file(&app, from, "p/z.png").await.0, status, "{from}");
    }
    let (status, _) = send(
        &app,
        Method::PATCH,
        "/api/attachments/p/a.PNG",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(files(root), before);

    // The new name is stored as an upload would store it (owner decision 3), and the
    // extension compares without case.
    let (status, body) = move_file(&app, "p/a.PNG", "q/My Photo (1).png").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["path"], "q/My-Photo-1.png");
    assert!(root.join("q/My-Photo-1.png").is_file());
    assert_eq!(read(root, "p/n.md"), "![](../q/My-Photo-1.png)\n");
}

#[tokio::test]
async fn one_snapshot_commit_holds_an_attachment_move_and_the_rewrites() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "projects/attachments/a.png", PNG);
    write(root, "projects/plan.md", "![](attachments/a.png)\n");
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "base"]);
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: root.to_path_buf(),
            git: GitMode::Commit,
            ..Default::default()
        }],
        git: Some(find_git().expect("this test needs git on PATH")),
        snapshot_idle: Duration::from_secs(60),
        folds_case: Some(false),
        ..Default::default()
    })
    .unwrap();

    let (status, body) = move_file(
        &app,
        "projects/attachments/a.png",
        "archive/attachments/a.png",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let snapshot = "/core/v1/vaults/default/snapshot";
    let (status, answer) = send(&app, Method::POST, snapshot, Some(json!({}))).await;
    assert_eq!(
        (status, &answer["status"]),
        (StatusCode::OK, &json!("clean")),
        "{answer}"
    );
    assert_eq!(git(root, &["rev-list", "--count", "HEAD"]), "2");
    let changed = git(root, &["show", "--name-status", "-M", "--format=", "HEAD"]);
    let mut lines: Vec<&str> = changed.lines().collect();
    lines.sort();
    assert_eq!(
        lines,
        [
            "M\tprojects/plan.md",
            "R100\tprojects/attachments/a.png\tarchive/attachments/a.png"
        ]
    );
}

#[tokio::test]
async fn an_attachment_move_cut_short_is_rolled_forward_at_the_next_open() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // Renamed on disk, the crash came before the journal's `moved`: only a journal that says
    // it moved a file finds the paths (not `<path>.md`).
    write(root, "archive/a.png", PNG);
    write(root, "n.md", "![](p/a.png)\n");
    write(root, ".fluffmind-1-1.tmp", "![](archive/a.png)\n");
    let file = json!({ "path": "n.md", "staged": ".fluffmind-1-1.tmp", "temp": ".fluffmind-1-1.tmp",
                       "old": sha256(b"![](p/a.png)\n"), "new": sha256(b"![](archive/a.png)\n") });
    write(
        root,
        JOURNAL,
        json!({ "from": "p/a.png", "to": "archive/a.png", "folder": false, "file": true,
                "moved": false, "files": [file] })
        .to_string(),
    );
    let _app = app(root);
    assert_eq!(read(root, "n.md"), "![](archive/a.png)\n");
    assert!(leftovers(root).is_empty(), "{:?}", leftovers(root));
}

const JOURNAL: &str = ".fluffmind-move.journal.tmp";

/// A journal of a note move `old/n` → `new/n` that rewrites `rel` from `old` to `new`.
fn journal(moved: bool, files: &[(&str, &str, &str, &str)]) -> String {
    let files: Vec<Value> = files
        .iter()
        .map(|(path, temp, old, new)| {
            json!({ "path": path, "staged": temp, "temp": temp,
                    "old": sha256(old.as_bytes()), "new": sha256(new.as_bytes()) })
        })
        .collect();
    json!({ "from": "old/n", "to": "new/n", "folder": false, "moved": moved, "files": files })
        .to_string()
}

#[tokio::test]
async fn a_move_cut_after_its_rename_is_rolled_forward_at_the_next_open() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "new/n.md", "# N\n");
    // Still at its old text, its new one staged: swapped in.
    write(root, "a.md", "[[old/n]]\n");
    write(root, ".fluffmind-1-1.tmp", "[[new/n]]\n");
    // Already swapped before the crash: done.
    write(root, "b.md", "[[new/n]] b\n");
    // Edited since: left as it is.
    write(root, "c.md", "edited by hand\n");
    write(root, ".fluffmind-1-3.tmp", "[[new/n]] c\n");
    write(
        root,
        JOURNAL,
        journal(
            true,
            &[
                ("a.md", ".fluffmind-1-1.tmp", "[[old/n]]\n", "[[new/n]]\n"),
                (
                    "b.md",
                    ".fluffmind-1-2.tmp",
                    "[[old/n]] b\n",
                    "[[new/n]] b\n",
                ),
                (
                    "c.md",
                    ".fluffmind-1-3.tmp",
                    "[[old/n]] c\n",
                    "[[new/n]] c\n",
                ),
            ],
        ),
    );
    let _app = app(root);
    assert_eq!(read(root, "a.md"), "[[new/n]]\n");
    assert_eq!(read(root, "b.md"), "[[new/n]] b\n");
    assert_eq!(read(root, "c.md"), "edited by hand\n");
    assert!(leftovers(root).is_empty(), "{:?}", leftovers(root));
}

#[tokio::test]
async fn a_move_cut_before_its_journal_said_moved_is_rolled_forward_from_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // Renamed on disk, the crash came before the journal's `moved`.
    write(root, "new/n.md", "# N\n");
    write(root, "a.md", "[[old/n]]\n");
    write(root, ".fluffmind-1-1.tmp", "[[new/n]]\n");
    write(
        root,
        JOURNAL,
        journal(
            false,
            &[("a.md", ".fluffmind-1-1.tmp", "[[old/n]]\n", "[[new/n]]\n")],
        ),
    );
    let _app = app(root);
    assert_eq!(read(root, "a.md"), "[[new/n]]\n");
    assert!(leftovers(root).is_empty(), "{:?}", leftovers(root));
}

#[tokio::test]
async fn a_move_cut_before_its_rename_is_discarded_and_a_broken_journal_kept_aside() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "old/n.md", "# N\n");
    write(root, "a.md", "[[old/n]]\n");
    write(root, ".fluffmind-1-1.tmp", "[[new/n]]\n");
    write(
        root,
        JOURNAL,
        journal(
            false,
            &[("a.md", ".fluffmind-1-1.tmp", "[[old/n]]\n", "[[new/n]]\n")],
        ),
    );
    let _app = app(root);
    assert_eq!(read(root, "a.md"), "[[old/n]]\n");
    assert!(root.join("old/n.md").is_file());
    assert!(leftovers(root).is_empty(), "{:?}", leftovers(root));

    write(root, JOURNAL, "{ not a journal");
    let _app = app(root);
    assert_eq!(read(root, "a.md"), "[[old/n]]\n");
    assert_eq!(leftovers(root), [".fluffmind-move.journal.broken.tmp"]);
}

#[tokio::test]
async fn old_temp_files_are_swept_and_fresh_ones_kept() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "deep/.fluffmind-x.tmp", "cut short");
    write(root, ".fluffmind-y.tmp", "being written");
    write(root, "deep/.fluffmind-folder", "{}\n");
    let two_hours_ago = SystemTime::now() - Duration::from_secs(2 * 3600);
    std::fs::File::options()
        .write(true)
        .open(root.join("deep/.fluffmind-x.tmp"))
        .unwrap()
        .set_modified(two_hours_ago)
        .unwrap();
    let _app = app(root);
    assert_eq!(
        leftovers(root),
        [".fluffmind-y.tmp", "deep/.fluffmind-folder"]
    );
}

/// PRD-047 § 6: a move in a 5 000-note vault answers in under 3 s. A measurement, not a gate:
/// `cargo test --release -p fluffmind-server --test move_links -- --ignored --nocapture`.
#[tokio::test]
#[ignore]
async fn a_move_in_a_5000_note_vault_takes_under_3_s() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let body = "Some words about the project, its people and its process. ".repeat(40);
    for i in 0..5000 {
        let text = format!(
            "---\ntags: [t{}]\n---\n# Note {i}\n\n{body}[[f{}/n{}]] [x](../f{}/n{}.md)\n",
            i % 30,
            (i + 1) % 50,
            i + 1,
            (i + 7) % 50,
            i + 7
        );
        write(root, &format!("f{}/n{i}.md", i % 50), text);
    }
    let app = app(root);
    send(&app, Method::GET, "/api/notes", None).await;
    let start = Instant::now();
    let (status, body) = move_folder(&app, "f0", "archive/f0").await;
    let took = start.elapsed();
    assert_eq!(status, StatusCode::OK);
    eprintln!(
        "folder move (100 notes, links in {} notes): {took:?}",
        body["links"]["notes"]
    );
    assert!(took < Duration::from_secs(3), "{took:?}");
}
