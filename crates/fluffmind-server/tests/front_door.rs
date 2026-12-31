//! The front door of a solo instance (PLAN-043 R4a): the UI's `/api/*` with Node's shapes,
//! its guards, the 404 for unknown `/api/*` routes and the SPA fallback.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

fn entry(id: &str, path: &Path, roots: &[&str]) -> VaultEntry {
    VaultEntry {
        id: id.into(),
        path: path.to_path_buf(),
        content_roots: roots.iter().map(|r| r.to_string()).collect(),
        ..Default::default()
    }
}

fn app(vault: &Path) -> Router {
    router(Config {
        vaults: vec![entry("default", vault, &[])],
        ..Default::default()
    })
    .unwrap()
}

struct Answer {
    status: StatusCode,
    content_type: String,
    text: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }
}

async fn call(app: &Router, request: Request<Body>) -> Answer {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map_or(String::new(), |v| v.to_str().unwrap().to_string());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        content_type,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

/// A browser-like JSON request (a write without a body still says JSON, as the UI does).
async fn send(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET {
        request = request.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let answer = call(app, request.body(body).unwrap()).await;
    (answer.status, answer.json())
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn sha256(text: &str) -> String {
    fluffmind_server::vault::content_hash(text)
}

#[tokio::test]
async fn notes_and_folders_work_like_the_node_api() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let app = app(root);

    // Create: the UI sends the body and the frontmatter apart.
    let note = json!({ "id": "ideas", "content": "# Ideas\n", "frontmatter": { "tags": ["a"] } });
    let (status, body) = send(&app, Method::POST, "/api/notes", Some(note.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let file = read(&root.join("ideas.md"));
    assert_eq!(file, "---\ntags:\n  - a\n---\n# Ideas\n");
    assert_eq!(
        body,
        json!({ "committed": false, "pushed": false, "contentHash": sha256(&file), "frontmatterText": "---\ntags:\n  - a\n---\n" })
    );
    let (status, _) = send(&app, Method::POST, "/api/notes", Some(note)).await;
    assert_eq!(status, StatusCode::CONFLICT, "POST never overwrites");

    // Read: Node's shape without `html` (the browser renders the note), plus the file's hash
    // the editor names on its first save.
    let (status, body) = send(&app, Method::GET, "/api/notes/ideas", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["note"],
        json!({ "id": "ideas", "title": "Ideas", "frontmatter": { "tags": ["a"] }, "content": "# Ideas\n", "contentHash": sha256(&file), "frontmatterText": "---\ntags:\n  - a\n---\n" })
    );
    assert_eq!(body["backlinks"], json!([]));

    // A body-only save (the board page) keeps the frontmatter on disk.
    let (status, _) = send(
        &app,
        Method::PUT,
        "/api/notes/ideas",
        Some(json!({ "content": "# Ideas v2\n" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let file = read(&root.join("ideas.md"));
    assert_eq!(file, "---\ntags:\n  - a\n---\n# Ideas v2\n");

    // Optimistic concurrency: a stale hash is a 409 and leaves the file alone.
    let stale = json!({ "content": "lost", "expectedContentHash": sha256("other") });
    let (status, _) = send(&app, Method::PUT, "/api/notes/ideas", Some(stale)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(read(&root.join("ideas.md")), file);
    let fresh = json!({ "content": "# Ideas v3\n", "frontmatter": {}, "expectedContentHash": sha256(&file) });
    let (status, body) = send(&app, Method::PUT, "/api/notes/ideas", Some(fresh)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["contentHash"], sha256("# Ideas v3\n"));
    assert_eq!(read(&root.join("ideas.md")), "# Ideas v3\n");

    for bad in [
        json!({}),
        json!({ "content": "x", "frontmatter": ["a"] }),
        json!({ "content": "x", "expectedContentHash": "abc" }),
        json!({ "content": "x", "frontmatterText": 1 }),
        json!({ "content": "x", "frontmatter": {}, "frontmatterText": "" }),
    ] {
        let (status, _) = send(&app, Method::PUT, "/api/notes/ideas", Some(bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }

    // Folders, and a move into one by `{ folder }`.
    let (status, body) = send(
        &app,
        Method::POST,
        "/api/folders",
        Some(json!({ "path": "/projects/" })),
    )
    .await;
    assert_eq!(
        (status, body),
        (StatusCode::OK, json!({ "path": "projects" }))
    );
    let (status, body) = send(
        &app,
        Method::PATCH,
        "/api/notes/ideas",
        Some(json!({ "folder": "projects" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"], "projects/ideas");
    let (status, body) = send(
        &app,
        Method::PATCH,
        "/api/folders/projects",
        Some(json!({ "newPath": "work" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["path"], "work");
    let (_, body) = send(&app, Method::GET, "/api/notes", None).await;
    assert_eq!(body["notes"][0]["id"], "work/ideas");
    assert_eq!(body["folders"], json!(["work"]));
    // The UI list adds the body's `#tags` (PRD-044 decision 9); none in this body.
    assert_eq!(body["notes"][0]["tags"], json!([]));
    let tagged = json!({ "content": "Body #home and `#code`\n", "expectedContentHash": sha256("# Ideas v3\n") });
    let (status, _) = send(&app, Method::PUT, "/api/notes/work/ideas", Some(tagged)).await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = send(&app, Method::GET, "/api/notes", None).await;
    assert_eq!(body["notes"][0]["tags"], json!(["home"]));
    let (status, _) = send(&app, Method::GET, "/api/graph", None).await;
    assert_eq!(status, StatusCode::OK);
    // The command palette searches bodies too (UI-4); `snippet` only for a body match.
    let (status, body) = send(&app, Method::GET, "/api/search?q=WORK", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body[0]["id"], "work/ideas");
    assert!(body[0].get("snippet").is_none());
    let (_, body) = send(&app, Method::GET, "/api/search?q=", None).await;
    assert_eq!(body, json!([]));

    let (status, _) = send(&app, Method::DELETE, "/api/folders/work", None).await;
    assert_eq!(status, StatusCode::CONFLICT, "not empty without recursive");
    let (status, _) = send(&app, Method::DELETE, "/api/notes/work/ideas", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&app, Method::DELETE, "/api/folders/work?recursive=1", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!root.join("work").exists());

    let (status, body) = send(&app, Method::GET, "/api/sync-status", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["snapshot"]["mode"], "off");
}

#[tokio::test]
async fn heading_and_block_links_count_as_links_to_the_note() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("b.md"), "# B\n").unwrap();
    std::fs::write(
        dir.path().join("a.md"),
        "# A\n\n[[b#Heading]] and [[b#^block|the block]]\n",
    )
    .unwrap();
    let app = app(dir.path());

    let (_, body) = send(&app, Method::GET, "/api/notes/a", None).await;
    let links: Vec<_> = body["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["target"].clone(),
                l["alias"].clone(),
                l["resolvedId"].clone(),
            )
        })
        .collect();
    // The parse keeps the full target and the alias; only the resolution cuts at `#`.
    assert_eq!(
        links,
        [
            (json!("b#Heading"), Value::Null, json!("b")),
            (json!("b#^block"), json!("the block"), json!("b")),
        ]
    );
    let (_, body) = send(&app, Method::GET, "/api/notes/b", None).await;
    assert_eq!(body["backlinks"][0]["id"], "a");
    assert_eq!(body["backlinks"].as_array().unwrap().len(), 2);
    let (_, body) = send(&app, Method::GET, "/api/graph", None).await;
    assert_eq!(
        body["edges"],
        json!([{ "source": "a", "target": "b" }, { "source": "a", "target": "b" }])
    );
}

#[tokio::test]
async fn a_search_query_is_cut_to_200_characters() {
    let dir = tempfile::tempdir().unwrap();
    let phrase = "a".repeat(200);
    std::fs::write(dir.path().join("long.md"), format!("# Long\n\n{phrase}\n")).unwrap();
    let app = app(dir.path());
    // Past 200 characters the query is cut, so the tail never reaches the body scan.
    let uri = format!("/api/search?q={phrase}{}", "z".repeat(5000));
    let (status, body) = send(&app, Method::GET, &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body[0]["id"], "long");
}

#[tokio::test]
async fn the_daily_template_is_the_foam_one_or_null() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let app = app(root);
    let (status, body) = send(&app, Method::GET, "/api/daily-template", None).await;
    assert_eq!(
        (status, body),
        (StatusCode::OK, json!({ "template": null }))
    );

    let template =
        "---\nfoam_template:\n  filepath: daily/$FOAM_DATE_YEAR.md\n---\n# $FOAM_TITLE\n";
    std::fs::create_dir_all(root.join(".foam/templates")).unwrap();
    std::fs::write(root.join(".foam/templates/daily-note.md"), template).unwrap();
    let (status, body) = send(&app, Method::GET, "/api/daily-template", None).await;
    assert_eq!(
        (status, body),
        (StatusCode::OK, json!({ "template": template }))
    );
    // `.foam` stays out of the notes.
    let (_, body) = send(&app, Method::GET, "/api/notes", None).await;
    assert_eq!(body["notes"], json!([]));
}

#[cfg(unix)]
#[tokio::test]
async fn a_daily_template_symlinked_out_of_the_vault_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir_all(vault.join(".foam")).unwrap();
    std::fs::write(dir.path().join("secret.txt"), "outside").unwrap();
    std::os::unix::fs::symlink(dir.path(), vault.join(".foam/templates")).unwrap();
    std::fs::rename(
        dir.path().join("secret.txt"),
        dir.path().join("daily-note.md"),
    )
    .unwrap();
    let app = app(&vault);
    let (status, body) = send(&app, Method::GET, "/api/daily-template", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(!body.to_string().contains("outside"));
}

#[tokio::test]
async fn a_body_only_save_never_drops_a_frontmatter_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.md");
    std::fs::write(&path, "---\na: [\n---\n# Bad\n").unwrap();
    let app = app(dir.path());
    let (status, _) = send(
        &app,
        Method::PUT,
        "/api/notes/bad",
        Some(json!({ "content": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(read(&path), "---\na: [\n---\n# Bad\n");
}

#[tokio::test]
async fn a_save_sending_back_the_read_frontmatter_keeps_it_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.md");
    let written =
        "---\n# props\ntitle: 1e3\ndate: 2024-01-02 # day\ntags: [a]\n---\n\nBody <!-- c -->\n";
    std::fs::write(&path, written).unwrap();
    let app = app(dir.path());
    // The UI sends the JSON it read (`1000`, an ISO date) with every save.
    let (_, body) = send(&app, Method::GET, "/api/notes/n", None).await;
    let frontmatter = body["note"]["frontmatter"].clone();
    assert_eq!(frontmatter["title"], json!(1000));
    let save = |content: &str, frontmatter: &Value| {
        Some(json!({ "content": content, "frontmatter": frontmatter }))
    };
    let (status, _) = send(
        &app,
        Method::PUT,
        "/api/notes/n",
        save("\nBody <!-- c -->\n", &frontmatter),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read(&path), written);
    // A property edit rewrites its line only.
    let mut edited = frontmatter.clone();
    edited["tags"] = json!(["a", "b"]);
    send(&app, Method::PUT, "/api/notes/n", save("\nBody\n", &edited)).await;
    assert_eq!(
        read(&path),
        written
            .replace("tags: [a]\n", "tags: [a, b]\n")
            .replace(" <!-- c -->", "")
    );
}

#[tokio::test]
async fn markdown_mode_reads_and_writes_the_frontmatter_as_typed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.md");
    let block = "---\n# props\ntitle: 'Quoted' # c\ntags: [a, b]\nlist:\n  - x\n---\n";
    std::fs::write(&path, format!("\u{feff}{block}Body\n")).unwrap();
    let app = app(dir.path());
    let (_, body) = send(&app, Method::GET, "/api/notes/n", None).await;
    assert_eq!(
        body["note"]["frontmatterText"], block,
        "byte for byte, no BOM"
    );
    let hash = body["note"]["contentHash"].clone();

    // An edit typed there is written as typed: comments, quotes and list styles kept.
    let typed = block.replace("list:", "# new\nlist:");
    let save =
        json!({ "content": "Body\n", "frontmatterText": typed, "expectedContentHash": hash });
    let (status, answer) = send(&app, Method::PUT, "/api/notes/n", Some(save)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let file = format!("\u{feff}{typed}Body\n");
    assert_eq!(read(&path), file, "the file's BOM kept");
    assert_eq!(answer["contentHash"], sha256(&file));
    assert_eq!(answer["frontmatterText"], typed);

    // A block the index would not read is refused with its reason; nothing written.
    for bad in [
        "---\na: [\n---\n",
        "---\na: 1\na: 2\n---\n",
        "---\n- a\n---\n",
        "---js\n({ a: 1 })\n---\n",
        "---\na: 1\n",
        "---\na: 1\n---\nmore\n",
    ] {
        let save = json!({ "content": "Body\n", "frontmatterText": bad, "expectedContentHash": sha256(&file) });
        let (status, answer) = send(&app, Method::PUT, "/api/notes/n", Some(save)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad:?}");
        assert_eq!(answer["reason"], "bad-frontmatter", "{answer}");
        assert_eq!(read(&path), file, "{bad:?}");
    }

    // The conflict rule is the same: a stale hash is a 409.
    let stale =
        json!({ "content": "x", "frontmatterText": "", "expectedContentHash": sha256("old") });
    let (status, _) = send(&app, Method::PUT, "/api/notes/n", Some(stale)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(read(&path), file);

    // An empty text removes the block; the read then answers "".
    let none =
        json!({ "content": "Body\n", "frontmatterText": "", "expectedContentHash": sha256(&file) });
    let (status, answer) = send(&app, Method::PUT, "/api/notes/n", Some(none)).await;
    assert_eq!(
        (status, &answer["frontmatterText"]),
        (StatusCode::OK, &json!(""))
    );
    assert_eq!(read(&path), "\u{feff}Body\n");
    let (_, body) = send(&app, Method::GET, "/api/notes/n", None).await;
    assert_eq!(body["note"]["frontmatterText"], "");
}

#[tokio::test]
async fn every_save_keeps_the_files_bom_and_never_adds_one() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let bom = "\u{feff}";
    let typed = "---\r\na: 1\r\n---\r\n";
    // (file on disk, save, file after): a typed frontmatter (CRLF), a property edit, a body
    // save with and without a frontmatter, a body that starts with a BOM.
    let cases = [
        (
            format!("{bom}{typed}Old\r\n"),
            json!({ "content": "New\r\n", "frontmatterText": typed }),
            format!("{bom}{typed}New\r\n"),
        ),
        (
            format!("{typed}Old\r\n"),
            json!({ "content": "New\r\n", "frontmatterText": typed }),
            format!("{typed}New\r\n"),
        ),
        (
            format!("{bom}---\na: 1\n---\nOld\n"),
            json!({ "content": "New\n", "frontmatter": { "a": 2 } }),
            format!("{bom}---\na: 2\n---\nNew\n"),
        ),
        (
            format!("{bom}---\na: 1\n---\nOld\n"),
            json!({ "content": "New\n", "frontmatter": {} }),
            format!("{bom}New\n"),
        ),
        (
            format!("{bom}Old\n"),
            json!({ "content": "New\n" }),
            format!("{bom}New\n"),
        ),
        (
            "Old\n".to_string(),
            json!({ "content": format!("{bom}New\n") }),
            "New\n".to_string(),
        ),
    ];
    for (i, (before, save, after)) in cases.into_iter().enumerate() {
        let path = dir.path().join(format!("n{i}.md"));
        std::fs::write(&path, &before).unwrap();
        let url = format!("/api/notes/n{i}");
        let (status, answer) = send(&app, Method::PUT, &url, Some(save)).await;
        assert_eq!(status, StatusCode::OK, "case {i}: {answer}");
        assert_eq!(read(&path), after, "case {i}");
        assert_eq!(answer["contentHash"], sha256(&after), "case {i}");
    }
}

#[tokio::test]
async fn a_first_save_naming_the_read_hash_never_overwrites_a_change_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.md");
    std::fs::write(&path, "Read\n").unwrap();
    let app = app(dir.path());
    let (_, body) = send(&app, Method::GET, "/api/notes/n", None).await;
    let hash = body["note"]["contentHash"].clone();
    assert_eq!(hash, json!(sha256("Read\n")));
    // A sync or another window changes the file before the editor's first save.
    std::fs::write(&path, "Changed elsewhere\n").unwrap();
    let edit = json!({ "content": "Mine\n", "frontmatter": {}, "expectedContentHash": hash });
    let (status, _) = send(&app, Method::PUT, "/api/notes/n", Some(edit)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(read(&path), "Changed elsewhere\n");
}

#[tokio::test]
async fn writes_stay_inside_the_content_roots() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("foam")).unwrap();
    std::fs::write(root.join("outside.md"), "# Out\n").unwrap();
    let app = router(Config {
        vaults: vec![entry("default", root, &["foam"])],
        ..Default::default()
    })
    .unwrap();

    let put = Some(json!({ "content": "x" }));
    assert_eq!(
        send(&app, Method::PUT, "/api/notes/foam/in", put.clone())
            .await
            .0,
        StatusCode::OK
    );
    for (method, uri, body) in [
        (Method::PUT, "/api/notes/foam-old/x", put.clone()),
        (Method::DELETE, "/api/notes/outside", None),
        (
            Method::PATCH,
            "/api/notes/foam/in",
            Some(json!({ "newId": "moved" })),
        ),
        (Method::POST, "/api/folders", Some(json!({ "path": "src" }))),
    ] {
        let (status, _) = send(&app, method.clone(), uri, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
    }
    assert!(root.join("outside.md").exists());
    assert!(root.join("foam/in.md").exists());
    assert!(!root.join("foam-old").exists() && !root.join("src").exists());
}

/// The app moves items within the content roots; its "Vault root" is the first (PRD-047 Q4).
#[tokio::test]
async fn the_vault_list_names_the_content_roots() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    std::fs::create_dir_all(a.join("docs")).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let app = router(Config {
        vaults: vec![entry("a", &a, &["docs", "notes"]), entry("b", &b, &[])],
        ..Default::default()
    })
    .unwrap();
    let (status, vaults) = send(&app, Method::GET, "/api/vaults", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        vaults,
        json!([
            // Its templates folder (PRD-049 § 6) sits in the first root by default.
            { "id": "a", "name": "a", "role": "owner", "templates": "docs/templates", "roots": ["docs", "notes"] },
            { "id": "b", "name": "b", "role": "owner", "templates": "templates" },
        ])
    );
}

/// The SPA hides what cannot work on a phone from this one flag (PRD-055 O11).
#[tokio::test]
async fn the_session_says_it_runs_in_the_android_app_only_there() {
    let dir = tempfile::tempdir().unwrap();
    for android in [false, true] {
        let app = router(Config {
            vaults: vec![entry("default", dir.path(), &[])],
            android,
            ..Default::default()
        })
        .unwrap();
        let (status, session) = send(&app, Method::GET, "/api/session", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            session.get("android"),
            android.then_some(&json!(true)),
            "{session}"
        );
    }
}

#[tokio::test]
async fn the_ui_api_keeps_the_csrf_and_rebinding_guards() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());

    // A form post from another site (no CORS preflight) is refused.
    let form = Request::post("/api/notes")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(r#"{"id":"x","content":"x"}"#))
        .unwrap();
    assert_eq!(
        call(&app, form).await.status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    assert!(!dir.path().join("x.md").exists());
    // A rebound DNS name never reaches the vault, nor the UI.
    for uri in ["/api/notes", "/"] {
        let rebound = Request::get(uri)
            .header(header::HOST, "evil.example:8788")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            call(&app, rebound).await.status,
            StatusCode::FORBIDDEN,
            "{uri}"
        );
    }

    // FLUFFMIND_ALLOW_OPEN=1: other hosts are let in on purpose; writes still need JSON.
    let open = router(Config {
        vaults: vec![entry("default", dir.path(), &[])],
        allow_open: true,
        ..Default::default()
    })
    .unwrap();
    let lan = Request::get("/api/notes")
        .header(header::HOST, "notes.lan:8788")
        .body(Body::empty())
        .unwrap();
    assert_eq!(call(&open, lan).await.status, StatusCode::OK);
    let form = Request::post("/api/notes")
        .header(header::HOST, "notes.lan:8788")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(r#"{"id":"x","content":"x"}"#))
        .unwrap();
    assert_eq!(
        call(&open, form).await.status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
}

#[tokio::test]
async fn the_ui_api_and_the_spa_need_the_bearer_token_when_one_is_set() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(Config {
        vaults: vec![entry("default", dir.path(), &[])],
        token: Some("core-token".into()),
        ..Default::default()
    })
    .unwrap();
    for uri in [
        "/api/notes",
        "/api/graph",
        "/api/events",
        "/api/unported",
        "/",
    ] {
        assert_eq!(
            call(&app, get(uri)).await.status,
            StatusCode::UNAUTHORIZED,
            "{uri}"
        );
    }
    let write = Request::put("/api/notes/x")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"content":"x"}"#))
        .unwrap();
    assert_eq!(call(&app, write).await.status, StatusCode::UNAUTHORIZED);
    assert!(!dir.path().join("x.md").exists());
    let with_token = Request::get("/api/notes")
        .header(header::AUTHORIZATION, "Bearer core-token")
        .body(Body::empty())
        .unwrap();
    assert_eq!(call(&app, with_token).await.status, StatusCode::OK);
}

#[tokio::test]
async fn unknown_api_routes_are_404_and_never_the_spa() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    for (method, path) in [
        (Method::GET, "/api/deployment-info"),
        (Method::GET, "/api"),
        (Method::POST, "/api/sync/pull"),
        (Method::POST, "/api/notes/publish"),
    ] {
        let (status, body) = send(&app, method, path, Some(json!({}))).await;
        assert_eq!(
            (status, body),
            (StatusCode::NOT_FOUND, json!({ "error": "Not found" })),
            "{path}"
        );
    }
}

fn spa_app(vault: &Path, spa: Option<PathBuf>) -> Router {
    router(Config {
        vaults: vec![entry("default", vault, &[])],
        spa_dir: spa,
        ..Default::default()
    })
    .unwrap()
}

#[tokio::test]
async fn the_spa_is_served_with_a_shell_fallback() {
    let vault = tempfile::tempdir().unwrap();
    let spa = tempfile::tempdir().unwrap();
    std::fs::write(spa.path().join("index.html"), "<div id=__nuxt>index</div>").unwrap();
    std::fs::write(spa.path().join("200.html"), "<div id=__nuxt>shell</div>").unwrap();
    std::fs::create_dir(spa.path().join("_nuxt")).unwrap();
    std::fs::write(spa.path().join("_nuxt/app.js"), "console.log(1)").unwrap();
    std::fs::write(vault.path().join("secret.md"), "# Secret").unwrap();
    let app = spa_app(vault.path(), Some(spa.path().to_path_buf()));

    let index = call(&app, get("/")).await;
    assert_eq!(
        (index.status, index.text.as_str()),
        (StatusCode::OK, "<div id=__nuxt>shell</div>")
    );
    assert!(index.content_type.starts_with("text/html"));
    // Card A2: a note's address never goes to a remote image's host.
    let shell = app.clone().oneshot(get("/notes/x")).await.unwrap();
    assert_eq!(shell.headers()[header::REFERRER_POLICY], "same-origin");
    // Card android-12: cookies ignore the port, so what the page loads from another origin
    // carries none, and it frames nothing but its own.
    for uri in ["/notes/x", "/index.html", "/_nuxt/app.js"] {
        let answer = app.clone().oneshot(get(uri)).await.unwrap();
        assert_eq!(
            answer.headers()["cross-origin-embedder-policy"],
            "credentialless",
            "{uri}"
        );
    }
    for uri in ["/notes/x", "/index.html"] {
        let answer = app.clone().oneshot(get(uri)).await.unwrap();
        assert_eq!(
            answer.headers()[header::CONTENT_SECURITY_POLICY],
            "frame-src 'self'; object-src 'none'",
            "{uri}"
        );
    }
    let page = call(&app, get("/index.html")).await;
    assert_eq!(page.text, "<div id=__nuxt>index</div>");
    let route = call(&app, get("/notes/projects/v1.2")).await;
    assert_eq!(
        (route.status, route.text.as_str()),
        (StatusCode::OK, "<div id=__nuxt>shell</div>")
    );
    let script = call(&app, get("/_nuxt/app.js")).await;
    assert_eq!(script.status, StatusCode::OK);
    assert!(script.content_type.starts_with("text/javascript"));
    assert_eq!(
        call(&app, get("/_nuxt/missing.js")).await.status,
        StatusCode::NOT_FOUND
    );
    // Source maps never leave the build, even when one is there.
    std::fs::write(spa.path().join("_nuxt/app.js.map"), "{}").unwrap();
    assert_eq!(
        call(&app, get("/_nuxt/app.js.map")).await.status,
        StatusCode::NOT_FOUND
    );
    // Nothing outside the build: the shell answers instead.
    for uri in ["/../secret.md", "/%2e%2e/secret.md", "/_nuxt/..%2Fapp.js"] {
        let answer = call(&app, get(uri)).await;
        assert!(!answer.text.contains("Secret"), "{uri}");
    }
    // The core's own paths stay JSON 404s.
    let core = call(&app, get("/core/v1/nope")).await;
    assert_eq!(
        (core.status, core.json()),
        (StatusCode::NOT_FOUND, json!({ "error": "Not found" }))
    );

    let unbuilt = spa_app(vault.path(), Some(vault.path().join("missing")));
    let answer = call(&unbuilt, get("/")).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert!(answer.text.contains("generate"), "{}", answer.text);
}

/// Reads SSE `data:` lines until `count` arrived or `wait` ran out.
async fn next_events(body: &mut Body, count: usize, wait: std::time::Duration) -> Vec<Value> {
    let mut events = Vec::new();
    let deadline = tokio::time::Instant::now() + wait;
    while events.len() < count {
        let Ok(Some(Ok(frame))) = tokio::time::timeout_at(deadline, body.frame()).await else {
            break;
        };
        let Ok(bytes) = frame.into_data() else {
            continue;
        };
        for line in String::from_utf8_lossy(&bytes).lines() {
            if let Some(data) = line.strip_prefix("data:") {
                events.push(serde_json::from_str(data.trim()).unwrap());
            }
        }
    }
    events
}

#[tokio::test]
async fn events_replace_the_websocket_for_the_ui_vault_only() {
    let ui = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let app = router(Config {
        vaults: vec![
            entry("notes", ui.path(), &[]),
            entry("work", other.path(), &[]),
        ],
        ..Default::default()
    })
    .unwrap();
    let response = app.clone().oneshot(get("/api/events")).await.unwrap();
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    let mut stream = response.into_body();

    let put = Some(json!({ "content": "x" }));
    send(
        &app,
        Method::PUT,
        "/core/v1/vaults/work/notes/w",
        put.clone(),
    )
    .await;
    send(&app, Method::PUT, "/api/notes/a", put).await;
    send(
        &app,
        Method::POST,
        "/api/folders",
        Some(json!({ "path": "f" })),
    )
    .await;
    let wait = std::time::Duration::from_millis(500);
    assert_eq!(
        next_events(&mut stream, 3, wait).await,
        [
            json!({ "type": "vault-invalidate", "workspaceId": "notes", "reason": "note-write", "noteId": "a" }),
            json!({ "type": "vault-invalidate", "workspaceId": "notes", "reason": "index" }),
        ]
    );
}

/// PRD-044 UI-3: `?vault=<id>` picks the vault of a UI call (the page's `/v/<vault>/…`),
/// events included; without it, the first vault; an unknown or encoded id is a 404.
#[tokio::test]
async fn the_ui_api_works_on_the_vault_the_call_names() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    std::fs::write(first.path().join("one.md"), "# One\n").unwrap();
    std::fs::write(second.path().join("two.md"), "# Two\n").unwrap();
    let app = router(Config {
        vaults: vec![
            entry("notes", first.path(), &[]),
            entry("work", second.path(), &[]),
        ],
        ..Default::default()
    })
    .unwrap();
    let ids = |body: Value| -> Vec<String> {
        body["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_string())
            .collect()
    };
    let (status, body) = send(&app, Method::GET, "/api/notes", None).await;
    assert_eq!(
        (status, ids(body)),
        (StatusCode::OK, vec!["one".to_string()])
    );
    let (status, body) = send(&app, Method::GET, "/api/notes?vault=work", None).await;
    assert_eq!(
        (status, ids(body)),
        (StatusCode::OK, vec!["two".to_string()])
    );
    let (status, body) = send(&app, Method::GET, "/api/notes/two?vault=work", None).await;
    assert_eq!(
        (status, body["note"]["title"].clone()),
        (StatusCode::OK, json!("Two"))
    );

    let response = app
        .clone()
        .oneshot(get("/api/events?vault=work"))
        .await
        .unwrap();
    let mut stream = response.into_body();
    let created = Some(json!({ "id": "new", "content": "x" }));
    let (status, _) = send(&app, Method::POST, "/api/notes?vault=work", created).await;
    assert_eq!(status, StatusCode::OK);
    assert!(second.path().join("new.md").exists());
    assert!(!first.path().join("new.md").exists());
    let gone = Some(json!({}));
    let (status, _) = send(&app, Method::DELETE, "/api/notes/one?vault=work", gone).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        first.path().join("one.md").exists(),
        "a delete stays in the vault it names"
    );
    let wait = std::time::Duration::from_millis(500);
    assert_eq!(
        next_events(&mut stream, 1, wait).await,
        [
            json!({ "type": "vault-invalidate", "workspaceId": "work", "reason": "note-write", "noteId": "new" })
        ]
    );

    for uri in ["/api/notes?vault=nope", "/api/notes?vault=%77ork"] {
        let (status, _) = send(&app, Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
}
