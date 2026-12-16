//! The `s3` sync module through the routes (card sync-3): the engine's scenarios against an
//! in-process fake S3 store (path-style, on 127.0.0.1), and against a real S3-compatible store
//! when `FLUFFMIND_TEST_S3_ENDPOINT` is set (with `FLUFFMIND_TEST_S3_BUCKET`, `…_KEY`,
//! `…_SECRET`; no CI job sets them yet: MinIO's community image is gone, a pinned Garage or
//! SeaweedFS image is the follow-up).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{header, HeaderMap, Method, Request, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;
use fluffmind_server::config::load_entries;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const BUCKET: &str = "notes-bucket";
const KEY_ID: &str = "AKIDFLUFF";
const SECRET: &str = "s3cr3t-Value/never-shown";
const TARGETS: &str = "/api/vaults/notes/sync/targets";

/// The fake store's objects and knobs.
#[derive(Default)]
struct Store {
    objects: BTreeMap<String, (Vec<u8>, String)>,
    uploads: HashMap<String, BTreeMap<u32, Vec<u8>>>,
    next_upload: u32,
    /// Honours `If-None-Match` / `If-Match` on `PutObject` (else ignores them).
    conditional: bool,
    /// Honours `If-None-Match: *` on `CopyObject`.
    conditional_copy: bool,
    /// Keys a listing page holds.
    page: usize,
    /// The listing page (0-based) answered with a 500.
    fail_page: Option<usize>,
    /// Another device writes each of these keys just before our first request to it.
    race: HashSet<String>,
    completed: usize,
}

type Fake = Arc<Mutex<Store>>;

fn etag(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))[..32].to_string()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn xml_error(status: StatusCode, code: &str) -> Response {
    (
        status,
        format!("<?xml version=\"1.0\"?><Error><Code>{code}</Code></Error>"),
    )
        .into_response()
}

fn header_of<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// Whether a conditional write may land on `key` (only when the store honours it).
fn allowed(store: &Store, headers: &HeaderMap, key: &str, honours: bool) -> bool {
    if !honours {
        return true;
    }
    let now = store.objects.get(key).map(|(_, e)| e.as_str());
    if header_of(headers, "if-none-match") == Some("*") && now.is_some() {
        return false;
    }
    match header_of(headers, "if-match") {
        Some(want) => now.is_some_and(|e| format!("\"{e}\"") == want),
        None => true,
    }
}

async fn handle(
    State(fake): State<Fake>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let auth = header_of(&headers, "authorization").unwrap_or_default();
    if !auth.contains(&format!("Credential={KEY_ID}/")) {
        return xml_error(StatusCode::FORBIDDEN, "InvalidAccessKeyId");
    }
    let query: HashMap<String, String> = uri
        .query()
        .unwrap_or_default()
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k), decode(v))
        })
        .collect();
    let path = uri.path().trim_start_matches('/');
    let (bucket, key) = path.split_once('/').unwrap_or((path, ""));
    if bucket != BUCKET {
        return xml_error(StatusCode::NOT_FOUND, "NoSuchBucket");
    }
    let key = decode(key);
    let mut store = fake.lock().unwrap();
    if !key.is_empty() && store.race.remove(&key) {
        let theirs = b"from another device\n".to_vec();
        let tag = etag(&theirs);
        store.objects.insert(key.clone(), (theirs, tag));
    }
    match (method.as_str(), key.is_empty()) {
        ("GET", true) => {
            let prefix = query.get("prefix").cloned().unwrap_or_default();
            let keys: Vec<&String> = store
                .objects
                .keys()
                .filter(|k| k.starts_with(&prefix))
                .collect();
            let page = query
                .get("max-keys")
                .and_then(|m| m.parse().ok())
                .unwrap_or(store.page);
            let start: usize = query
                .get("continuation-token")
                .and_then(|t| t.parse().ok())
                .unwrap_or(0);
            if store.fail_page == Some(start / page.max(1)) {
                return xml_error(StatusCode::INTERNAL_SERVER_ERROR, "InternalError");
            }
            let end = (start + page).min(keys.len());
            let mut xml = String::from("<?xml version=\"1.0\"?><ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">");
            let encoded = query.get("encoding-type").map(String::as_str) == Some("url");
            if encoded {
                xml.push_str("<EncodingType>url</EncodingType>");
            }
            for k in &keys[start..end] {
                let (bytes, tag) = &store.objects[*k];
                let key = match encoded {
                    true => encode(k),
                    false => k.replace('&', "&amp;"),
                };
                xml.push_str(&format!(
                    "<Contents><Key>{key}</Key><Size>{}</Size><ETag>&quot;{tag}&quot;</ETag></Contents>",
                    bytes.len()
                ));
            }
            let truncated = end < keys.len();
            xml.push_str(&format!("<IsTruncated>{truncated}</IsTruncated>"));
            if truncated {
                xml.push_str(&format!(
                    "<NextContinuationToken>{end}</NextContinuationToken>"
                ));
            }
            xml.push_str("</ListBucketResult>");
            xml.into_response()
        }
        ("HEAD", false) | ("GET", false) => match store.objects.get(&key) {
            Some((bytes, tag)) => {
                let body = match method == Method::GET {
                    true => bytes.clone(),
                    false => Vec::new(),
                };
                (StatusCode::OK, [(header::ETAG, format!("\"{tag}\""))], body).into_response()
            }
            None => xml_error(StatusCode::NOT_FOUND, "NoSuchKey"),
        },
        ("PUT", false) if headers.contains_key("x-amz-copy-source") => {
            let source = header_of(&headers, "x-amz-copy-source").unwrap();
            let source = decode(
                source
                    .trim_start_matches('/')
                    .strip_prefix(&format!("{BUCKET}/"))
                    .unwrap(),
            );
            let honours = store.conditional_copy;
            if !allowed(&store, &headers, &key, honours) {
                return xml_error(StatusCode::PRECONDITION_FAILED, "PreconditionFailed");
            }
            let Some(object) = store.objects.get(&source).cloned() else {
                return xml_error(StatusCode::NOT_FOUND, "NoSuchKey");
            };
            let tag = object.1.clone();
            store.objects.insert(key, object);
            format!("<CopyObjectResult><ETag>&quot;{tag}&quot;</ETag></CopyObjectResult>")
                .into_response()
        }
        ("PUT", false) if query.contains_key("partNumber") => {
            let Some(parts) = store.uploads.get_mut(&query["uploadId"]) else {
                return xml_error(StatusCode::NOT_FOUND, "NoSuchUpload");
            };
            let number: u32 = query["partNumber"].parse().unwrap();
            let tag = etag(&body);
            parts.insert(number, body.to_vec());
            (StatusCode::OK, [(header::ETAG, format!("\"{tag}\""))]).into_response()
        }
        ("PUT", false) => {
            let honours = store.conditional;
            if !allowed(&store, &headers, &key, honours) {
                return xml_error(StatusCode::PRECONDITION_FAILED, "PreconditionFailed");
            }
            let tag = etag(&body);
            store.objects.insert(key, (body.to_vec(), tag.clone()));
            (StatusCode::OK, [(header::ETAG, format!("\"{tag}\""))]).into_response()
        }
        ("POST", false) if query.contains_key("uploads") => {
            store.next_upload += 1;
            let id = format!("up{}", store.next_upload);
            store.uploads.insert(id.clone(), BTreeMap::new());
            format!("<InitiateMultipartUploadResult><UploadId>{id}</UploadId></InitiateMultipartUploadResult>")
                .into_response()
        }
        ("POST", false) if query.contains_key("uploadId") => {
            let honours = store.conditional;
            if !allowed(&store, &headers, &key, honours) {
                return xml_error(StatusCode::PRECONDITION_FAILED, "PreconditionFailed");
            }
            let Some(parts) = store.uploads.remove(&query["uploadId"]) else {
                return xml_error(StatusCode::NOT_FOUND, "NoSuchUpload");
            };
            let count = parts.len();
            let bytes: Vec<u8> = parts.into_values().flatten().collect();
            let tag = format!("{}-{count}", etag(&bytes));
            store.objects.insert(key, (bytes, tag.clone()));
            store.completed += 1;
            format!("<CompleteMultipartUploadResult><ETag>&quot;{tag}&quot;</ETag></CompleteMultipartUploadResult>")
                .into_response()
        }
        ("DELETE", false) => {
            if let Some(upload) = query.get("uploadId") {
                store.uploads.remove(upload);
            } else {
                store.objects.remove(&key);
            }
            StatusCode::NO_CONTENT.into_response()
        }
        _ => xml_error(StatusCode::NOT_IMPLEMENTED, "NotImplemented"),
    }
}

/// A fake store on 127.0.0.1 that honours conditional writes; answers its endpoint.
async fn fake_store() -> (Fake, String) {
    let fake: Fake = Arc::new(Mutex::new(Store {
        conditional: true,
        conditional_copy: true,
        page: 1000,
        ..Default::default()
    }));
    let app = Router::new()
        .fallback(handle)
        .layer(axum::extract::DefaultBodyLimit::disable())
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (fake, endpoint)
}

struct Env {
    _root: tempfile::TempDir,
    base: PathBuf,
    app: Router,
}

impl Env {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        for dir in ["data", "notes"] {
            std::fs::create_dir_all(base.join(dir)).unwrap();
        }
        std::fs::write(
            base.join("data/fluffmind.toml"),
            "[modules]\nenabled = [\"s3\"]\n\n[[vaults]]\nid = \"notes\"\npath = \"../notes\"\nmodules = [\"s3\"]\n",
        )
        .unwrap();
        let app = router(Config {
            vaults: load_entries(&base.join("data")).unwrap(),
            data_dir: Some(base.join("data")),
            editable_vaults: true,
            sync_manual_gap: Some(Duration::ZERO),
            ..Default::default()
        })
        .unwrap();
        Self {
            _root: root,
            base,
            app,
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.join("notes").join(rel)
    }

    fn write(&self, rel: &str, bytes: impl AsRef<[u8]>) {
        let path = self.path(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn read(&self, rel: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(rel)).ok()
    }

    async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        let response = self
            .app
            .clone()
            .oneshot(builder.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains(SECRET), "a secret in an answer: {text}");
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn target(&self, mode: &str, settings: Value, secret: &str) -> (StatusCode, Value) {
        let body = json!({
            "id": "s3", "kind": "s3", "mode": mode, "settings": settings,
            "secrets": { "secret_access_key": secret },
        });
        self.call(Method::POST, TARGETS, Some(body)).await
    }

    async fn fake_target(&self, mode: &str, endpoint: &str) {
        let settings = json!({
            "endpoint": endpoint, "bucket": BUCKET, "prefix": "vaults/notes",
            "access_key_id": KEY_ID, "path_style": true,
        });
        let (status, target) = self.target(mode, settings, SECRET).await;
        assert_eq!(status, StatusCode::CREATED, "{target}");
        assert_eq!(target["secrets"]["secret_access_key"]["set"], true);
    }

    async fn run(&self) -> Value {
        let (status, outcome) = self
            .call(Method::POST, &format!("{TARGETS}/s3/run"), Some(json!({})))
            .await;
        assert_eq!(status, StatusCode::OK, "{outcome}");
        outcome
    }

    /// Runs, confirming a first-run dry run or a paused plan (the owner's OK).
    async fn run_confirmed(&self) -> Value {
        let outcome = self.run().await;
        if outcome["status"] != "dry-run" && outcome["status"] != "paused" {
            return outcome;
        }
        let plan = outcome["summary"]["planId"].as_str().unwrap().to_string();
        let (status, outcome) = self
            .call(
                Method::POST,
                &format!("{TARGETS}/s3/confirm"),
                Some(json!({ "plan": plan })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{outcome}");
        outcome
    }

    fn files(&self) -> Vec<String> {
        let root = self.base.join("notes");
        let mut out = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = path
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if rel.starts_with('.') || rel.contains("/.") {
                    continue;
                }
                match path.is_dir() {
                    true => stack.push(path),
                    false => out.push(rel),
                }
            }
        }
        out.sort();
        out
    }
}

const PREFIX: &str = "vaults/notes/";

fn remote(fake: &Fake, rel: &str) -> Option<Vec<u8>> {
    let store = fake.lock().unwrap();
    store
        .objects
        .get(&format!("{PREFIX}{rel}"))
        .map(|(b, _)| b.clone())
}

fn remote_write(fake: &Fake, rel: &str, bytes: &[u8]) {
    let tag = etag(bytes);
    fake.lock()
        .unwrap()
        .objects
        .insert(format!("{PREFIX}{rel}"), (bytes.to_vec(), tag));
}

fn remote_keys(fake: &Fake) -> Vec<String> {
    let store = fake.lock().unwrap();
    store
        .objects
        .keys()
        .filter_map(|k| k.strip_prefix(PREFIX))
        .filter(|k| !k.starts_with('.'))
        .map(str::to_string)
        .collect()
}

/// A note of at least 1 KiB (a move is only paired from that size, ADR-031 § 2.4).
fn long(text: &str) -> String {
    format!("{text}\n{}\n", "lorem ipsum ".repeat(100))
}

#[tokio::test]
async fn two_way_sync_with_an_s3_store() {
    let (fake, endpoint) = fake_store().await;
    fake.lock().unwrap().page = 2;
    let env = Env::new();
    env.write("a.md", "# A\n");
    env.write("dir/été & co.md", "accents\n");
    env.write("moving.md", long("moving"));
    remote_write(&fake, "b.md", b"# B\n");
    remote_write(&fake, "sub/c.md", b"# C\n");
    // A key outside the prefix is not the target's; a folder marker is no file.
    fake.lock()
        .unwrap()
        .objects
        .insert("elsewhere.md".into(), (b"x".to_vec(), "x".into()));
    remote_write(&fake, "empty-folder/", b"");
    env.fake_target("sync", &endpoint).await;

    // First run into a non-empty vault: a dry run, then both sides meet (pages of 2 keys).
    assert_eq!(env.run().await["status"], "dry-run");
    let outcome = env.run_confirmed().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(env.read("b.md").unwrap(), b"# B\n");
    assert_eq!(env.read("sub/c.md").unwrap(), b"# C\n");
    assert_eq!(remote(&fake, "dir/été & co.md").unwrap(), b"accents\n");
    assert!(remote(&fake, "elsewhere.md").is_none());
    assert!(!env.files().iter().any(|f| f.contains("elsewhere")));

    // Edits on both sides.
    env.write("a.md", "# A edited here\n");
    remote_write(&fake, "b.md", b"# B edited there\n");
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(remote(&fake, "a.md").unwrap(), b"# A edited here\n");
    assert_eq!(env.read("b.md").unwrap(), b"# B edited there\n");

    // Both sides changed: ours stays, theirs is a conflict copy on both sides.
    env.write("a.md", "# A ours\n");
    remote_write(&fake, "a.md", b"# A theirs\n");
    let outcome = env.run().await;
    assert_eq!(outcome["summary"]["conflicts"], 1, "{outcome}");
    assert_eq!(env.read("a.md").unwrap(), b"# A ours\n");
    assert_eq!(remote(&fake, "a.md").unwrap(), b"# A ours\n");
    let copy = env
        .files()
        .into_iter()
        .find(|f| f.starts_with("a.conflict-s3-"))
        .unwrap();
    assert_eq!(env.read(&copy).unwrap(), b"# A theirs\n");
    assert_eq!(remote(&fake, &copy).unwrap(), b"# A theirs\n");

    // A delete, and a move sent as one server-side copy.
    std::fs::remove_file(env.path("sub/c.md")).unwrap();
    std::fs::create_dir_all(env.path("moved")).unwrap();
    std::fs::rename(env.path("moving.md"), env.path("moved/here.md")).unwrap();
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["deletedRemote"], 1, "{outcome}");
    assert_eq!(outcome["summary"]["renamed"], 1, "{outcome}");
    assert!(remote(&fake, "sub/c.md").is_none());
    assert!(remote(&fake, "moving.md").is_none());
    assert_eq!(
        remote(&fake, "moved/here.md").unwrap(),
        long("moving").as_bytes()
    );

    // Over 16 MiB: a multipart upload, the same bytes there.
    let big: Vec<u8> = (0..17 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
    env.write("big.pdf", &big);
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(fake.lock().unwrap().completed, 1);
    assert!(remote(&fake, "big.pdf").unwrap() == big);
    // And it reads back as synced: nothing more to do.
    let outcome = env.run().await;
    assert_eq!(outcome["summary"]["pushed"], 0, "{outcome}");
    assert_eq!(outcome["summary"]["pulled"], 0, "{outcome}");
    // The probe objects never stay.
    assert!(fake
        .lock()
        .unwrap()
        .objects
        .keys()
        .all(|k| !k.contains(".fluffmind-probe")));
}

#[tokio::test]
async fn a_listing_page_that_fails_aborts_the_run() {
    let (fake, endpoint) = fake_store().await;
    fake.lock().unwrap().page = 2;
    let env = Env::new();
    for n in 0..6 {
        env.write(&format!("n{n}.md"), format!("{n}\n"));
    }
    env.fake_target("sync", &endpoint).await;
    assert_eq!(env.run().await["status"], "ok");
    assert_eq!(remote_keys(&fake).len(), 6);

    // The second page fails: what it would have listed must not read as remote deletes.
    fake.lock().unwrap().fail_page = Some(1);
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert!(outcome["error"]
        .as_str()
        .unwrap()
        .contains("listing failed"));
    assert_eq!(env.files().len(), 6);
    assert_eq!(remote_keys(&fake).len(), 6);
}

#[tokio::test]
async fn without_conditional_writes_a_race_becomes_a_conflict_copy() {
    let (fake, endpoint) = fake_store().await;
    {
        let mut store = fake.lock().unwrap();
        store.conditional = false;
        store.conditional_copy = false;
        store.race.insert(format!("{PREFIX}new.md"));
    }
    let env = Env::new();
    env.write("new.md", "ours\n");
    env.fake_target("sync", &endpoint).await;

    // Another device creates the key after our listing: our upload stands back.
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(
        outcome["summary"]["skipped"][0]["reason"], "changed-remotely",
        "{outcome}"
    );
    assert_eq!(remote(&fake, "new.md").unwrap(), b"from another device\n");

    // The next run sees both (still a first run: confirmed): a conflict copy, no byte lost.
    let outcome = env.run_confirmed().await;
    assert_eq!(outcome["summary"]["conflicts"], 1, "{outcome}");
    assert_eq!(env.read("new.md").unwrap(), b"ours\n");
    let copy = env
        .files()
        .into_iter()
        .find(|f| f.starts_with("new.conflict-s3-"))
        .unwrap();
    assert_eq!(env.read(&copy).unwrap(), b"from another device\n");
    assert_eq!(remote(&fake, &copy).unwrap(), b"from another device\n");
}

#[tokio::test]
async fn a_move_onto_a_key_that_appeared_never_overwrites_it() {
    for conditional_copy in [true, false] {
        let (fake, endpoint) = fake_store().await;
        fake.lock().unwrap().conditional_copy = conditional_copy;
        let env = Env::new();
        env.write("from.md", long("from"));
        env.fake_target("sync", &endpoint).await;
        assert_eq!(env.run().await["status"], "ok");

        // Moved here; another device writes the destination after our listing.
        std::fs::rename(env.path("from.md"), env.path("to.md")).unwrap();
        fake.lock().unwrap().race.insert(format!("{PREFIX}to.md"));
        // (A copy that may fail is a delete plus a create: the guard asks first.)
        let outcome = env.run_confirmed().await;
        assert_ne!(outcome["status"], "signed-out", "{outcome}");
        assert_eq!(
            remote(&fake, "to.md").unwrap(),
            b"from another device\n",
            "conditional copy {conditional_copy}: {outcome}"
        );

        // The next run keeps both versions (its delete of the old key is confirmed).
        let outcome = env.run_confirmed().await;
        assert_eq!(outcome["summary"]["conflicts"], 1, "{outcome}");
        assert_eq!(env.read("to.md").unwrap(), long("from").as_bytes());
        let copy = env
            .files()
            .into_iter()
            .find(|f| f.starts_with("to.conflict-s3-"))
            .unwrap();
        assert_eq!(env.read(&copy).unwrap(), b"from another device\n");
    }
}

#[tokio::test]
async fn a_403_stops_the_target_and_the_secret_never_shows() {
    let (fake, endpoint) = fake_store().await;
    let env = Env::new();
    env.write("a.md", "a\n");
    let settings = json!({
        "endpoint": endpoint, "bucket": BUCKET, "access_key_id": "AKIDWRONG", "path_style": true,
    });
    let (status, _) = env.target("backup", settings, SECRET).await;
    assert_eq!(status, StatusCode::CREATED);
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "forbidden", "{outcome}");
    let (_, probe) = env
        .call(
            Method::POST,
            &format!("{TARGETS}/s3/probe"),
            Some(json!({})),
        )
        .await;
    assert_eq!(probe["status"], "forbidden", "{probe}");
    let (_, list) = env.call(Method::GET, TARGETS, None).await;
    assert_eq!(list["targets"][0]["status"]["status"], "forbidden");
    assert!(remote_keys(&fake).is_empty());

    // The right key: Test connection passes.
    let (status, _) = env
        .call(
            Method::PATCH,
            &format!("{TARGETS}/s3"),
            Some(json!({ "settings": { "access_key_id": KEY_ID } })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, probe) = env
        .call(
            Method::POST,
            &format!("{TARGETS}/s3/probe"),
            Some(json!({})),
        )
        .await;
    assert_eq!(probe["ok"], true, "{probe}");
}

#[tokio::test]
async fn a_changed_origin_needs_the_secret_key_again() {
    let (_fake, endpoint) = fake_store().await;
    let env = Env::new();
    env.fake_target("backup", &endpoint).await;
    let other = endpoint.replace("127.0.0.1", "127.0.0.2");
    let (status, target) = env
        .call(
            Method::PATCH,
            &format!("{TARGETS}/s3"),
            Some(json!({ "settings": { "endpoint": other } })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{target}");
    assert_eq!(target["secrets"]["secret_access_key"]["set"], false);
    // A run without it stops as signed out, nothing sent.
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "signed-out", "{outcome}");
}

/// Against a real S3-compatible store: the scenarios above, with a listing over 1 000 keys.
#[tokio::test]
async fn against_a_real_s3_store() {
    let Ok(endpoint) = std::env::var("FLUFFMIND_TEST_S3_ENDPOINT") else {
        return;
    };
    let var = |name: &str| std::env::var(name).unwrap();
    let prefix = format!(
        "fluffmind-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let env = Env::new();
    let settings = json!({
        "endpoint": endpoint, "bucket": var("FLUFFMIND_TEST_S3_BUCKET"), "prefix": prefix,
        "access_key_id": var("FLUFFMIND_TEST_S3_KEY"), "path_style": true,
    });
    let secret = var("FLUFFMIND_TEST_S3_SECRET");
    let body = json!({
        "id": "s3", "kind": "s3", "mode": "sync", "settings": settings,
        "secrets": { "secret_access_key": secret },
    });
    let (status, target) = env.call(Method::POST, TARGETS, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{target}");
    let (_, probe) = env
        .call(
            Method::POST,
            &format!("{TARGETS}/s3/probe"),
            Some(json!({})),
        )
        .await;
    assert_eq!(probe["ok"], true, "{probe}");

    // First sync: over 1 000 keys (two listing pages) and a multipart upload.
    for n in 0..1001 {
        env.write(&format!("many/n{n:04}.md"), format!("{n}\n"));
    }
    env.write("a.md", "# A\n");
    env.write("moving.md", long("moving"));
    let big: Vec<u8> = (0..17 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
    env.write("big.pdf", &big);
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["pushed"], 1004, "{outcome}");
    let outcome = env.run().await;
    assert_eq!(outcome["summary"]["pushed"], 0, "{outcome}");
    assert_eq!(outcome["summary"]["pulled"], 0, "{outcome}");

    // Edits, a conflict, a delete and a move.
    env.write("a.md", "# A ours\n");
    std::fs::remove_file(env.path("many/n0000.md")).unwrap();
    std::fs::rename(env.path("moving.md"), env.path("moved.md")).unwrap();
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["deletedRemote"], 1, "{outcome}");
    assert!(env.read("many/n0000.md").is_none());

    // A fresh vault on the same prefix pulls everything back, the big file included.
    let env2 = Env::new();
    let body = json!({
        "id": "s3", "kind": "s3", "mode": "sync", "settings": settings,
        "secrets": { "secret_access_key": secret },
    });
    let (status, _) = env2.call(Method::POST, TARGETS, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
    let outcome = env2.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(env2.read("a.md").unwrap(), b"# A ours\n");
    assert_eq!(env2.read("moved.md").unwrap(), long("moving").as_bytes());
    assert!(env2.read("big.pdf").unwrap() == big);
    assert!(env2.read("moving.md").is_none());
    assert_eq!(
        env2.files()
            .iter()
            .filter(|f| f.starts_with("many/"))
            .count(),
        1000
    );

    // Edits on both sides of the same file: a conflict copy.
    env.write("a.md", "# A from one\n");
    env2.write("a.md", "# A from two\n");
    assert_eq!(env.run().await["status"], "ok");
    let outcome = env2.run().await;
    assert_eq!(outcome["summary"]["conflicts"], 1, "{outcome}");
    assert_eq!(env2.read("a.md").unwrap(), b"# A from two\n");
}

/// Card sync-5, review of #336: a 25 MiB file pushed encrypted by one device (its ciphertext
/// over 25 MiB) is pulled whole by a second device holding the key, never cut and read as the
/// wrong key.
#[tokio::test]
async fn an_encrypted_file_at_the_cap_is_pulled_whole() {
    let (_fake, endpoint) = fake_store().await;
    let key = "/api/vaults/notes/sync/key";
    let body = json!({
        "id": "s3", "kind": "s3", "mode": "sync", "encrypt": true,
        "settings": {
            "endpoint": endpoint, "bucket": BUCKET, "prefix": "vaults/notes",
            "access_key_id": KEY_ID, "path_style": true,
        },
        "secrets": { "secret_access_key": SECRET },
    });
    let big = vec![b'x'; 25 * 1024 * 1024];

    let a = Env::new();
    let (status, created) = a.call(Method::POST, key, Some(json!({}))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let (status, target) = a.call(Method::POST, TARGETS, Some(body.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{target}");
    a.write("big.pdf", &big);
    let outcome = a.run().await;
    assert_eq!(outcome["summary"]["pushed"], 1, "{outcome}");

    let b = Env::new();
    let identity = json!({ "identity": created["identity"] });
    assert_eq!(
        b.call(Method::POST, key, Some(identity)).await.0,
        StatusCode::CREATED
    );
    let (status, target) = b.call(Method::POST, TARGETS, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{target}");
    let outcome = b.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    let skipped = outcome["summary"]["skipped"].as_array();
    assert!(skipped.is_none_or(Vec::is_empty), "{outcome}");
    assert!(b.read("big.pdf").unwrap() == big);
}

/// Owner report 2026-12-16 (WebDAV): notes in sub-folders never synced. S3 has no folders to
/// make; this keeps nested keys (two levels, a space, an accent) synced both ways.
#[tokio::test]
async fn notes_in_nested_folders_sync_both_ways() {
    let (fake, endpoint) = fake_store().await;
    let env = Env::new();
    env.write("a.md", "# A\n");
    env.write("projets/x/index.md", "# X\n");
    env.write("mes projets/été/note.md", "# Été\n");
    env.fake_target("sync", &endpoint).await;
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["pushed"], 3, "{outcome}");
    assert_eq!(remote(&fake, "projets/x/index.md").unwrap(), b"# X\n");
    assert_eq!(
        remote(&fake, "mes projets/été/note.md").unwrap(),
        "# Été\n".as_bytes()
    );

    remote_write(&fake, "d'ailleurs/très/loin.md", b"there\n");
    let outcome = env.run().await;
    assert_eq!(outcome["summary"]["pulled"], 1, "{outcome}");
    assert_eq!(env.read("d'ailleurs/très/loin.md").unwrap(), b"there\n");
}
