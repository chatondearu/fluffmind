//! Export and import of a vault (card android-3, PRD-055 O6–O8) on an open instance: the
//! round trip, nothing overwritten, the refused entries and the caps. Access in the other
//! modes: `solo_lock.rs`, `team_mode.rs`.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use fluffmind_server::transfer::Limits;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

fn entry(id: &str, path: &Path, roots: &[&str]) -> VaultEntry {
    VaultEntry {
        id: id.into(),
        path: path.to_path_buf(),
        content_roots: roots.iter().map(|r| r.to_string()).collect(),
        ..Default::default()
    }
}

fn app_with(vaults: Vec<VaultEntry>, limits: Option<Limits>) -> Router {
    router(Config {
        vaults,
        transfer_limits: limits,
        ..Default::default()
    })
    .unwrap()
}

fn app(vault: &Path) -> Router {
    app_with(vec![entry("default", vault, &[])], None)
}

async fn call(app: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, bytes.to_vec())
}

fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

async fn export(app: &Router, vault: &str) -> Vec<u8> {
    let (status, _, bytes) = call(app, get(&format!("/api/vaults/{vault}/export"))).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    bytes
}

async fn import(app: &Router, vault: &str, zip: Vec<u8>) -> (StatusCode, Value) {
    let request = Request::post(format!("/api/vaults/{vault}/import"))
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(zip))
        .unwrap();
    let (status, _, bytes) = call(app, request).await;
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Each entry's name and bytes (a folder's end with `/`).
fn entries(zip: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(zip)).unwrap();
    (0..archive.len())
        .map(|i| {
            let mut entry = archive.by_index(i).unwrap();
            let name = entry.name().unwrap().into_owned();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (name, bytes)
        })
        .collect()
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, bytes) in files {
        if name.ends_with('/') {
            zip.add_directory(*name, options).unwrap();
        } else {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
    }
    zip.finish().unwrap().into_inner()
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// Every regular file under `dir` with its bytes, dot files included.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap();
                out.insert(
                    rel.to_string_lossy().replace('\\', "/"),
                    std::fs::read(&path).unwrap_or_default(),
                );
            }
        }
    }
    out
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\xff\x01";

#[tokio::test]
async fn a_vault_goes_out_and_comes_back_byte_for_byte() {
    let from = tempfile::tempdir().unwrap();
    let kept: [(&str, &[u8]); 6] = [
        (
            "index.md",
            b"\xef\xbb\xbf---\r\ntitle: A\r\n---\r\nbody\r\n",
        ),
        ("notes/été 🌱.md", "accents\n".as_bytes()),
        ("notes/latin1.md", b"caf\xe9\n"),
        ("attachments/pic.png", PNG),
        ("page.html", b"<p>hi</p>"),
        ("data/table.csv", b"a,b\n"),
    ];
    for (rel, bytes) in kept {
        put(from.path(), rel, bytes);
    }
    std::fs::create_dir(from.path().join("empty")).unwrap();
    put(from.path(), "explicit/.fluffmind-folder", b"");
    // Left out: dot entries, temp files, file-manager junk.
    for rel in [
        ".git/config",
        ".foam/templates/daily-note.md",
        ".fluffmind-1-1.tmp",
        "notes/.hidden.md",
        "Thumbs.db",
    ] {
        put(from.path(), rel, b"left out");
    }
    let outside = tempfile::tempdir().unwrap();
    put(outside.path(), "secret.md", b"secret");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.path(), from.path().join("linked")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("secret.md"),
            from.path().join("link.md"),
        )
        .unwrap();
    }
    let source = app_with(
        vec![VaultEntry {
            name: Some("Mes notes".into()),
            ..entry("default", from.path(), &[])
        }],
        None,
    );
    let (status, headers, zip) = call(&source, get("/api/vaults/default/export")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/zip");
    assert_eq!(
        headers[header::CONTENT_DISPOSITION],
        "attachment; filename=\"Mes-notes.zip\"; filename*=UTF-8''Mes-notes.zip"
    );
    assert_eq!(
        headers[header::CONTENT_LENGTH],
        zip.len().to_string().as_str()
    );
    let mut expected: Vec<String> = kept.iter().map(|(rel, _)| rel.to_string()).collect();
    expected.extend(["empty/".into(), "explicit/".into()]);
    expected.sort();
    assert_eq!(entries(&zip).into_keys().collect::<Vec<_>>(), expected);

    let to = tempfile::tempdir().unwrap();
    let target = app(to.path());
    let (status, report) = import(&target, "default", zip).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["added"].as_array().unwrap().len(), kept.len());
    assert_eq!(report["identical"], json!([]));
    assert_eq!(report["renamed"], json!([]));
    assert_eq!(report["refused"], json!([]));
    let mut back: BTreeMap<String, Vec<u8>> = kept
        .iter()
        .map(|(rel, bytes)| (rel.to_string(), bytes.to_vec()))
        .collect();
    // The empty folders, with the marker that keeps them listed.
    back.insert("empty/.fluffmind-folder".into(), Vec::new());
    back.insert("explicit/.fluffmind-folder".into(), Vec::new());
    assert_eq!(files(to.path()), back);
    // The app lists them at once.
    let (_, _, listed) = call(&target, get("/api/notes")).await;
    let listed: Value = serde_json::from_slice(&listed).unwrap();
    assert_eq!(listed["notes"].as_array().unwrap().len(), 3);
    assert_eq!(listed["folders"], json!(["empty", "explicit"]));
}

#[tokio::test]
async fn an_import_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "same.md", b"same");
    put(dir.path(), "changed.md", b"mine");
    put(dir.path(), "changed (imported).md", b"also mine");
    put(dir.path(), "folder.md/inside.md", b"x");
    let app = app(dir.path());
    let zip = zip_of(&[
        ("same.md", b"same"),
        ("changed.md", b"theirs"),
        ("folder.md", b"a file where a folder is"),
        ("new.md", b"new"),
    ]);
    let (status, report) = import(&app, "default", zip.clone()).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(
        report,
        json!({
            "added": ["new.md"],
            "identical": ["same.md"],
            "renamed": [
                { "path": "changed.md", "savedAs": "changed (imported 2).md" },
                { "path": "folder.md", "savedAs": "folder (imported).md" },
            ],
            "refused": [],
        })
    );
    let after = files(dir.path());
    assert_eq!(after["changed.md"], b"mine");
    assert_eq!(after["changed (imported).md"], b"also mine");
    assert_eq!(after["changed (imported 2).md"], b"theirs");
    assert_eq!(after["folder.md/inside.md"], b"x");
    // The same zip again adds nothing: what it holds is there.
    let (_, report) = import(&app, "default", zip).await;
    assert_eq!(report["added"], json!([]));
    assert_eq!(report["renamed"], json!([]));
    assert_eq!(report["identical"].as_array().unwrap().len(), 4);
    assert_eq!(files(dir.path()), after);
}

#[tokio::test]
async fn entries_that_leave_the_vault_or_hide_are_refused_one_by_one() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), vault.join("linked")).unwrap();
    put(&vault, "file", b"a file");
    let app = app(&vault);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for name in [
        "../up.md",
        "a/../../up.md",
        "/absolute.md",
        "a\\..\\..\\up.md",
        "C:/drive.md",
        "a//b.md",
        ".git/hooks/pre-commit",
        "a/.hidden.md",
        "file/below.md",
        "good.md",
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(b"evil").unwrap();
    }
    zip.add_symlink("link.md", "/etc/passwd", options).unwrap();
    #[cfg(unix)]
    {
        zip.start_file("linked/through.md", options).unwrap();
        zip.write_all(b"evil").unwrap();
    }
    let (status, report) = import(&app, "default", zip.finish().unwrap().into_inner()).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["added"], json!(["good.md"]));
    let refused: BTreeMap<&str, &str> = report["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["path"].as_str().unwrap(), r["reason"].as_str().unwrap()))
        .collect();
    let mut expected = BTreeMap::from([
        ("../up.md", "unsafe-path"),
        ("a/../../up.md", "unsafe-path"),
        ("/absolute.md", "unsafe-path"),
        ("a\\..\\..\\up.md", "unsafe-path"),
        ("C:/drive.md", "unsafe-path"),
        ("a//b.md", "unsafe-path"),
        (".git/hooks/pre-commit", "hidden"),
        ("a/.hidden.md", "hidden"),
        ("file/below.md", "not-a-folder"),
        ("link.md", "symlink"),
    ]);
    if cfg!(unix) {
        expected.insert("linked/through.md", "symlinked-folder");
    }
    assert_eq!(refused, expected);
    assert!(files(outside.path()).is_empty());
    let left: Vec<String> = files(dir.path())
        .into_keys()
        .filter(|f| f != "vault/linked")
        .collect();
    assert_eq!(left, ["vault/file", "vault/good.md"]);
}

#[tokio::test]
async fn the_caps_hold_for_an_export_and_an_import() {
    let dir = tempfile::tempdir().unwrap();
    let limits = Limits {
        file: 10,
        total: 25,
        entries: 3,
        archive: 10_000,
    };
    let app = app_with(vec![entry("default", dir.path(), &[])], Some(limits));
    // One file too large: refused, the others come in.
    let zip = zip_of(&[("big.md", b"12345678901"), ("ok.md", b"ok")]);
    let (status, report) = import(&app, "default", zip).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(
        report["refused"],
        json!([{ "path": "big.md", "reason": "too-large" }])
    );
    assert_eq!(report["added"], json!(["ok.md"]));
    // Too much in all, or too many entries: nothing comes in.
    let total = zip_of(&[
        ("a.md", b"1234567890"),
        ("b.md", b"1234567890"),
        ("c.md", b"123456"),
    ]);
    let many = zip_of(&[("a.md", b""), ("b.md", b""), ("c.md", b""), ("d.md", b"")]);
    for (zip, reason) in [(total, "too-large"), (many, "too-many")] {
        let (status, body) = import(&app, "default", zip).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(body["reason"], reason, "{body}");
    }
    assert_eq!(files(dir.path()).into_keys().collect::<Vec<_>>(), ["ok.md"]);
    // The export refuses what an import would.
    put(dir.path(), "big.md", b"12345678901");
    for uri in [
        "/api/vaults/default/export",
        "/api/vaults/default/export?check=1",
    ] {
        let (status, _, body) = call(&app, get(uri)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["reason"], "file-too-large", "{body}");
    }
    std::fs::remove_file(dir.path().join("big.md")).unwrap();
    let (status, _, body) = call(&app, get("/api/vaults/default/export?check=1")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, br#"{"files":1}"#);

    // The zip has its own cap, both ways: files within theirs may not fit in it.
    let limits = Limits {
        archive: 100,
        ..limits
    };
    let app = app_with(vec![entry("default", dir.path(), &[])], Some(limits));
    for uri in [
        "/api/vaults/default/export",
        "/api/vaults/default/export?check=1",
    ] {
        let (status, _, body) = call(&app, get(uri)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{uri}");
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["reason"], "too-large", "{body}");
    }
    let (status, body) = import(&app, "default", zip_of(&[("new.md", b"new")])).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    assert_eq!(body["reason"], "too-large", "{body}");
}

#[tokio::test]
async fn an_import_takes_only_a_zip_sent_by_the_app() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let (status, _) = import(&app, "default", b"not a zip".to_vec()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let zip = zip_of(&[("a.md", b"a")]);
    for (content_type, site, expected) in [
        ("text/plain", None, StatusCode::UNSUPPORTED_MEDIA_TYPE),
        ("application/json", None, StatusCode::UNSUPPORTED_MEDIA_TYPE),
        (
            "application/octet-stream",
            Some("cross-site"),
            StatusCode::FORBIDDEN,
        ),
    ] {
        let mut request =
            Request::post("/api/vaults/default/import").header(header::CONTENT_TYPE, content_type);
        if let Some(site) = site {
            request = request.header("sec-fetch-site", site);
        }
        let (status, _, _) = call(&app, request.body(Body::from(zip.clone())).unwrap()).await;
        assert_eq!(status, expected, "{content_type} {site:?}");
    }
    assert!(files(dir.path()).is_empty());
    let (status, _) = import(&app, "nope", zip).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn each_vault_exports_its_own_files_and_content_roots_bound_both_ways() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("one"), dir.path().join("two"));
    put(&one, "one.md", b"one");
    put(&two, "docs/two.md", b"two");
    put(&two, "outside.md", b"not the vault's");
    put(&two, "src/.env", b"SECRET=1");
    let app = app_with(
        vec![entry("one", &one, &[]), entry("two", &two, &["docs"])],
        None,
    );
    let names = |zip: Vec<u8>| entries(&zip).into_keys().collect::<Vec<_>>();
    assert_eq!(names(export(&app, "one").await), ["one.md"]);
    assert_eq!(names(export(&app, "two").await), ["docs/two.md"]);
    let zip = zip_of(&[("docs/new.md", b"in"), ("new.md", b"out")]);
    let (_, report) = import(&app, "two", zip).await;
    assert_eq!(report["added"], json!(["docs/new.md"]));
    assert_eq!(
        report["refused"],
        json!([{ "path": "new.md", "reason": "outside-roots" }])
    );
    assert!(!two.join("new.md").exists());

    // A name is judged as it is written: a space is part of it, never trimmed away.
    put(&two, " docs/secret.md", b"not the vault's");
    put(&two, "docs ", b"not the vault's");
    assert_eq!(
        names(export(&app, "two").await),
        ["docs/new.md", "docs/two.md"]
    );
    let zip = zip_of(&[(" docs/x.md", b"out"), ("docs /x.md", b"out")]);
    let (_, report) = import(&app, "two", zip).await;
    assert_eq!(
        report["refused"],
        json!([
            { "path": " docs/x.md", "reason": "outside-roots" },
            { "path": "docs /x.md", "reason": "outside-roots" },
        ])
    );
    assert!(!two.join(" docs/x.md").exists() && !two.join("docs /x.md").exists());
}

/// A name in the zip format's old code page (0x82 is `é`), as old Windows zips write it.
#[tokio::test]
async fn a_name_in_the_old_code_page_is_written_as_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut zip = zip_of(&[("cafX.md", b"x")]);
    // The local header and the central one.
    let found: Vec<usize> = (0..zip.len() - 4)
        .filter(|&i| &zip[i..i + 4] == b"cafX")
        .collect();
    assert_eq!(found.len(), 2);
    for i in found {
        zip[i + 3] = 0x82;
    }
    let (status, report) = import(&app(dir.path()), "default", zip).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["added"], json!(["café.md"]));
}
