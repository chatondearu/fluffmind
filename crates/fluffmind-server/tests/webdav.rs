//! The `webdav` sync module (card sync-2) through the routes, against a small in-process WebDAV
//! server (`Fake`), and against a real one when `FLUFFMIND_TEST_WEBDAV_URL` (with
//! `FLUFFMIND_TEST_WEBDAV_USER` and `FLUFFMIND_TEST_WEBDAV_PASSWORD`) names it: CI's Apache
//! `mod_dav` container. Without the variable the real-server test passes doing nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Router;
use base64::Engine;
use fluffmind_server::config::load_entries;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use serde_json::{json, Value};
use tower::ServiceExt;

const USER: &str = "ana";
const PASSWORD: &str = "s3cret-pass-42";
const TARGETS: &str = "/api/vaults/notes/sync/targets";

// ---- The fake WebDAV server ---------------------------------------------------------------

/// A WebDAV folder at `/dav/` in memory: files (bytes, ETag number) and folders, by decoded
/// path relative to `/dav/` (`""` is the root). The flags steer it.
#[derive(Default)]
struct Dav {
    files: BTreeMap<String, (Vec<u8>, u64)>,
    dirs: BTreeSet<String>,
    next: u64,
    /// `PROPFIND Depth: infinity` answers 403 `propfind-finite-depth` (Apache's default).
    refuse_infinity: bool,
    /// A `PROPFIND` of this folder answers 500.
    fail_folder: Option<String>,
    /// Every call answers 403.
    forbidden: bool,
    /// A missing parent folder answers 403 to a `PUT` and 500 to a `MOVE`, not 409 (Apache
    /// 2.4.37).
    apache_missing_parent: bool,
    /// A missing parent folder answers 404 to a `PUT`, checked after the preconditions
    /// (sabre/dav: Nextcloud, ownCloud).
    sabre_missing_parent: bool,
    /// A `MKCOL` into a missing folder answers 404, not 409.
    mkcol_404: bool,
    /// Another device deletes this folder just before a `PUT` into it.
    race_delete_folder: Option<String>,
    /// `If-None-Match: *` is ignored: a create-only PUT replaces an existing file.
    ignore_if_none_match: bool,
    /// Another device creates this path just before a `MOVE` onto it.
    race_move_to: Option<String>,
    /// `PROPFIND Depth: infinity` is answered as `Depth: 1`, with no sign of it (sabre/dav).
    downgrade_infinity: bool,
    /// A `PUT` of a file with one of these names answers 403 (names the server forbids).
    forbidden_names: Vec<String>,
    /// A `PROPFIND` of this folder answers 207 cut before its last response, the body ending
    /// cleanly between two elements.
    cut_folder: Option<String>,
    /// Each folder's listing names the folder again, without its trailing `/`.
    self_child: bool,
    /// `PUT`, `MOVE` and `DELETE` answer 403 (a read-only share; `MKCOL` of an existing
    /// folder still answers 405).
    read_only: bool,
    /// `PROPFIND Depth: 1` calls.
    depth1: usize,
}

type Fake = Arc<Mutex<Dav>>;

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn decode(path: &str) -> String {
    path.trim_start_matches("/dav")
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| percent_decode_str(s).decode_utf8().unwrap().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn href(path: &str, dir: bool) -> String {
    let mut out = String::from("/dav/");
    let encoded: Vec<String> = path
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| utf8_percent_encode(s, NON_ALPHANUMERIC).to_string())
        .collect();
    out.push_str(&encoded.join("/"));
    if dir && !path.is_empty() {
        out.push('/');
    }
    out
}

fn status(code: StatusCode) -> Response {
    code.into_response()
}

fn etag(n: u64) -> String {
    format!("\"e{n}\"")
}

impl Dav {
    fn file_xml(&self, path: &str) -> String {
        let (bytes, n) = &self.files[path];
        format!(
            "<d:response><d:href>{}</d:href><d:propstat><d:prop><d:resourcetype/><d:getetag>{}</d:getetag><d:getcontentlength>{}</d:getcontentlength></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>",
            href(path, false),
            etag(*n).replace('"', "&quot;"),
            bytes.len()
        )
    }

    fn dir_xml(path: &str) -> String {
        format!(
            "<d:response><d:href>{}</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>",
            href(path, true)
        )
    }

    fn under(path: &str, other: &str, depth_one: bool) -> bool {
        let inside = path.is_empty() || other.starts_with(&format!("{path}/"));
        inside && other != path && (!depth_one || parent(other) == path)
    }

    fn propfind(&mut self, path: &str, headers: &HeaderMap) -> Response {
        let mut depth = headers
            .get("Depth")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("infinity")
            .to_string();
        if depth == "infinity" && self.downgrade_infinity {
            depth = "1".into();
        }
        if depth == "infinity" && self.refuse_infinity {
            let body = "<?xml version=\"1.0\"?><D:error xmlns:D=\"DAV:\"><D:propfind-finite-depth/></D:error>";
            return (StatusCode::FORBIDDEN, body).into_response();
        }
        if depth == "1" {
            self.depth1 += 1;
        }
        if self.fail_folder.as_deref() == Some(path) {
            return status(StatusCode::INTERNAL_SERVER_ERROR);
        }
        let mut xml = String::from("<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\">");
        if self.files.contains_key(path) {
            xml.push_str(&self.file_xml(path));
        } else if self.dirs.contains(path) {
            // Each folder of the answer, named again without its `/` when `self_child` is set.
            let folder = |xml: &mut String, dir: &str| {
                xml.push_str(&Self::dir_xml(dir));
                if self.self_child && !dir.is_empty() {
                    let me = Self::dir_xml(dir).replacen(&href(dir, true), &href(dir, false), 1);
                    xml.push_str(&me);
                }
            };
            folder(&mut xml, path);
            if depth != "0" {
                let one = depth == "1";
                for dir in self.dirs.iter().filter(|d| Self::under(path, d, one)) {
                    folder(&mut xml, dir);
                }
                for file in self.files.keys().filter(|f| Self::under(path, f, one)) {
                    xml.push_str(&self.file_xml(file));
                }
            }
        } else {
            return status(StatusCode::NOT_FOUND);
        }
        if self.cut_folder.as_deref() == Some(path) {
            let last = xml.rfind("<d:response>").unwrap();
            xml.truncate(last);
        } else {
            xml.push_str("</d:multistatus>");
        }
        (
            StatusCode::MULTI_STATUS,
            [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
            xml,
        )
            .into_response()
    }

    /// The `If-Match` / `If-None-Match: *` preconditions on `path`.
    fn preconditions(&self, path: &str, headers: &HeaderMap) -> bool {
        let current = self.files.get(path).map(|(_, n)| etag(*n));
        let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
        if header("If-None-Match") == Some("*") && current.is_some() && !self.ignore_if_none_match {
            return false;
        }
        match header("If-Match") {
            Some(want) => current.as_deref() == Some(want),
            None => true,
        }
    }

    fn handle(
        &mut self,
        method: &Method,
        path: String,
        headers: &HeaderMap,
        body: Vec<u8>,
    ) -> Response {
        if self.forbidden {
            return status(StatusCode::FORBIDDEN);
        }
        if self.read_only && matches!(method.as_str(), "PUT" | "MOVE" | "DELETE") {
            return status(StatusCode::FORBIDDEN);
        }
        match method.as_str() {
            "PROPFIND" => self.propfind(&path, headers),
            "GET" => match self.files.get(&path) {
                Some((bytes, n)) => ([(header::ETAG, etag(*n))], bytes.clone()).into_response(),
                None => status(StatusCode::NOT_FOUND),
            },
            "PUT" => {
                let name = path.rsplit('/').next().unwrap_or_default();
                if self.forbidden_names.iter().any(|n| n == name) {
                    return status(StatusCode::FORBIDDEN);
                }
                if let Some(dir) = self.race_delete_folder.take() {
                    if parent(&path) == dir {
                        self.files.retain(|f, _| !f.starts_with(&format!("{dir}/")));
                        self.dirs
                            .retain(|d| *d != dir && !d.starts_with(&format!("{dir}/")));
                    } else {
                        self.race_delete_folder = Some(dir);
                    }
                }
                if self.sabre_missing_parent && !self.preconditions(&path, headers) {
                    return status(StatusCode::PRECONDITION_FAILED);
                }
                if !self.dirs.contains(parent(&path)) {
                    return status(
                        match (self.apache_missing_parent, self.sabre_missing_parent) {
                            (true, _) => StatusCode::FORBIDDEN,
                            (_, true) => StatusCode::NOT_FOUND,
                            _ => StatusCode::CONFLICT,
                        },
                    );
                }
                if !self.preconditions(&path, headers) {
                    return status(StatusCode::PRECONDITION_FAILED);
                }
                self.next += 1;
                let created = self.files.insert(path, (body, self.next)).is_none();
                let code = if created {
                    StatusCode::CREATED
                } else {
                    StatusCode::NO_CONTENT
                };
                (code, [(header::ETAG, etag(self.next))]).into_response()
            }
            "DELETE" => {
                if !self.preconditions(&path, headers) {
                    return status(StatusCode::PRECONDITION_FAILED);
                }
                if self.files.remove(&path).is_some() {
                    return status(StatusCode::NO_CONTENT);
                }
                if self.dirs.remove(&path) {
                    self.files
                        .retain(|f, _| !f.starts_with(&format!("{path}/")));
                    self.dirs.retain(|d| !d.starts_with(&format!("{path}/")));
                    return status(StatusCode::NO_CONTENT);
                }
                status(StatusCode::NOT_FOUND)
            }
            "MKCOL" => {
                if self.dirs.contains(&path) || self.files.contains_key(&path) {
                    return status(StatusCode::METHOD_NOT_ALLOWED);
                }
                if !self.dirs.contains(parent(&path)) {
                    return status(match self.mkcol_404 {
                        true => StatusCode::NOT_FOUND,
                        false => StatusCode::CONFLICT,
                    });
                }
                self.dirs.insert(path);
                status(StatusCode::CREATED)
            }
            "MOVE" => {
                let destination = headers
                    .get("Destination")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| reqwest::Url::parse(v).ok())
                    .map(|u| decode(u.path()))
                    .unwrap_or_default();
                if !self.files.contains_key(&path) {
                    return status(StatusCode::NOT_FOUND);
                }
                if self.race_move_to.as_deref() == Some(destination.as_str()) {
                    self.next += 1;
                    let other = (b"from another device\n".to_vec(), self.next);
                    self.files.insert(destination.clone(), other);
                }
                let overwrite = headers.get("Overwrite").and_then(|v| v.to_str().ok());
                if self.files.contains_key(&destination) && overwrite == Some("F") {
                    return status(StatusCode::PRECONDITION_FAILED);
                }
                if !self.dirs.contains(parent(&destination)) {
                    return status(match self.apache_missing_parent {
                        true => StatusCode::INTERNAL_SERVER_ERROR,
                        false => StatusCode::CONFLICT,
                    });
                }
                let file = self.files.remove(&path).unwrap();
                self.files.insert(destination, file);
                status(StatusCode::CREATED)
            }
            _ => status(StatusCode::METHOD_NOT_ALLOWED),
        }
    }
}

async fn serve_fake(State(fake): State<Fake>, request: Request<Body>) -> Response {
    let want = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{USER}:{PASSWORD}"))
    );
    let signed_in = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        == Some(want.as_str());
    if !signed_in {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Basic realm=\"dav\"")],
        )
            .into_response();
    }
    let method = request.method().clone();
    let path = decode(request.uri().path());
    let headers = request.headers().clone();
    let body = request
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    fake.lock().unwrap().handle(&method, path, &headers, body)
}

/// A WebDAV server for one test: the fake (steerable) or the real one of CI.
struct Server {
    /// The `url` setting (the WebDAV root, ending in `/`).
    url: String,
    user: String,
    password: String,
    fake: Option<Fake>,
}

impl Server {
    async fn fake(setup: impl FnOnce(&mut Dav)) -> Self {
        let mut dav = Dav::default();
        dav.dirs.insert(String::new());
        setup(&mut dav);
        let fake: Fake = Arc::new(Mutex::new(dav));
        let app = Router::new().fallback(serve_fake).with_state(fake.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            url: format!("http://127.0.0.1:{port}/dav/"),
            user: USER.into(),
            password: PASSWORD.into(),
            fake: Some(fake),
        }
    }

    fn real() -> Option<Self> {
        let url = std::env::var("FLUFFMIND_TEST_WEBDAV_URL").ok()?;
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        Some(Self {
            url: if url.ends_with('/') {
                url
            } else {
                format!("{url}/")
            },
            user: var("FLUFFMIND_TEST_WEBDAV_USER"),
            password: var("FLUFFMIND_TEST_WEBDAV_PASSWORD"),
            fake: None,
        })
    }

    fn dav(&self) -> std::sync::MutexGuard<'_, Dav> {
        self.fake.as_ref().unwrap().lock().unwrap()
    }
}

/// The target's folder seen from another WebDAV client (another device).
struct Remote {
    http: reqwest::Client,
    base: reqwest::Url,
    user: String,
    password: String,
}

impl Remote {
    fn new(server: &Server, folder: &str) -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut base = reqwest::Url::parse(&server.url).unwrap();
        base.path_segments_mut()
            .unwrap()
            .pop_if_empty()
            .push(folder)
            .push("");
        Self {
            http: reqwest::Client::new(),
            base,
            user: server.user.clone(),
            password: server.password.clone(),
        }
    }

    fn url(&self, path: &str, dir: bool) -> reqwest::Url {
        let mut url = self.base.clone();
        {
            let mut segments = url.path_segments_mut().unwrap();
            segments
                .pop_if_empty()
                .extend(path.split('/').filter(|s| !s.is_empty()));
            if dir {
                segments.push("");
            }
        }
        url
    }

    async fn call(&self, method: &str, url: reqwest::Url, body: Option<&str>) -> reqwest::Response {
        let mut request = self
            .http
            .request(Method::from_bytes(method.as_bytes()).unwrap(), url)
            .basic_auth(&self.user, Some(&self.password));
        if let Some(body) = body {
            request = request.body(body.to_string());
        }
        request.send().await.unwrap()
    }

    async fn put(&self, path: &str, text: &str) {
        let dirs: Vec<&str> = path.split('/').collect();
        for n in 1..dirs.len() {
            self.call("MKCOL", self.url(&dirs[..n].join("/"), true), None)
                .await;
        }
        let answer = self.call("PUT", self.url(path, false), Some(text)).await;
        assert!(
            answer.status().is_success(),
            "PUT {path}: {}",
            answer.status()
        );
    }

    async fn get(&self, path: &str) -> Option<String> {
        let answer = self.call("GET", self.url(path, false), None).await;
        match answer.status() {
            StatusCode::OK => Some(answer.text().await.unwrap()),
            StatusCode::NOT_FOUND => None,
            other => panic!("GET {path}: {other}"),
        }
    }

    async fn delete(&self, path: &str) {
        let answer = self.call("DELETE", self.url(path, false), None).await;
        assert!(
            answer.status().is_success(),
            "DELETE {path}: {}",
            answer.status()
        );
    }
}

// ---- The app ------------------------------------------------------------------------------

struct Env {
    _root: tempfile::TempDir,
    notes: PathBuf,
    app: Router,
}

impl Env {
    /// Vault `notes` with the `webdav` module on for the instance and the vault.
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        for dir in ["data", "notes"] {
            std::fs::create_dir_all(base.join(dir)).unwrap();
        }
        std::fs::write(
            base.join("data/fluffmind.toml"),
            "[modules]\nenabled = [\"webdav\"]\n\n[[vaults]]\nid = \"notes\"\npath = \"../notes\"\nmodules = [\"webdav\"]\n",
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
            notes: base.join("notes"),
            app,
        }
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.notes.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.notes.join(rel)).ok()
    }

    fn files(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![self.notes.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = path
                    .strip_prefix(&self.notes)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if rel.starts_with('.') {
                    continue;
                }
                if path.is_dir() {
                    stack.push(path);
                } else {
                    out.push(rel);
                }
            }
        }
        out.sort();
        out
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
        assert!(
            !text.contains(PASSWORD),
            "an answer holds the password: {text}"
        );
        (status, serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    /// Adds target `nas` (`mode`) on `server`'s `folder`.
    async fn target(&self, server: &Server, folder: &str, mode: &str, password: &str) -> Value {
        let body = json!({
            "id": "nas",
            "kind": "webdav",
            "mode": mode,
            "settings": { "url": server.url, "folder": folder, "user": server.user },
            "secrets": { "password": password },
        });
        let (status, target) = self.call(Method::POST, TARGETS, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{target}");
        target
    }

    async fn run(&self) -> Value {
        let uri = format!("{TARGETS}/nas/run");
        let (status, outcome) = self.call(Method::POST, &uri, Some(json!({}))).await;
        assert_eq!(status, StatusCode::OK, "{outcome}");
        outcome
    }

    async fn ok(&self) -> Value {
        let outcome = self.run().await;
        assert_eq!(outcome["status"], "ok", "{outcome}");
        outcome
    }
}

fn unique_folder() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("fluffmind-test-{nanos}")
}

/// A note over the 1 KiB move floor (ADR-031 § 2.4).
fn big() -> String {
    "a line of a long note\n".repeat(60)
}

/// First sync, an edit on each side, a conflict copy, a delete each way, a move, a name to
/// encode: the engine's scenarios on `server`.
async fn round_trip(server: &Server) {
    let env = Env::new();
    let folder = unique_folder();
    let remote = Remote::new(server, &folder);
    env.write("a.md", "# A\n");
    env.write("b.md", "# B\n");
    env.write("café & thé #1.md", "# Thé\n");
    env.write("long.md", &big());
    env.target(server, &folder, "sync", &server.password).await;
    // Test connection: the server honours `If-None-Match: *` (the folder is made for it).
    let probe_uri = format!("{TARGETS}/nas/probe");
    let (_, probe) = env.call(Method::POST, &probe_uri, Some(json!({}))).await;
    assert_eq!(probe, json!({ "ok": true }));

    // First sync: the remote folder does not exist yet; it is made by the first upload.
    assert_eq!(env.ok().await["summary"]["pushed"], 4);
    assert_eq!(remote.get("café & thé #1.md").await.unwrap(), "# Thé\n");
    // Nothing changed: nothing moves.
    let idle = env.ok().await;
    assert_eq!(idle["summary"]["pushed"], 0, "{idle}");
    assert_eq!(idle["summary"]["pulled"], 0, "{idle}");

    // An edit on each side.
    remote.put("a.md", "# A there\n").await;
    env.write("b.md", "# B here\n");
    remote.put("sub/new.md", "new there\n").await;
    let outcome = env.ok().await;
    assert_eq!(outcome["summary"]["pulled"], 2, "{outcome}");
    assert_eq!(outcome["summary"]["pushed"], 1, "{outcome}");
    assert_eq!(env.read("a.md").unwrap(), "# A there\n");
    assert_eq!(env.read("sub/new.md").unwrap(), "new there\n");
    assert_eq!(remote.get("b.md").await.unwrap(), "# B here\n");

    // Both sides edit `a.md`: ours stays, theirs is a conflict copy on both sides.
    remote.put("a.md", "# A, their edit\n").await;
    env.write("a.md", "# A, our edit\n");
    let outcome = env.ok().await;
    assert_eq!(outcome["summary"]["conflicts"], 1, "{outcome}");
    assert_eq!(env.read("a.md").unwrap(), "# A, our edit\n");
    assert_eq!(remote.get("a.md").await.unwrap(), "# A, our edit\n");
    let copy = env
        .files()
        .into_iter()
        .find(|f| f.starts_with("a.conflict-nas-"))
        .expect("a conflict copy");
    assert_eq!(env.read(&copy).unwrap(), "# A, their edit\n");
    assert_eq!(remote.get(&copy).await.unwrap(), "# A, their edit\n");

    // A local delete reaches the remote; a remote delete reaches the vault.
    std::fs::remove_file(env.notes.join("b.md")).unwrap();
    assert_eq!(env.ok().await["summary"]["deletedRemote"], 1);
    assert_eq!(remote.get("b.md").await, None);
    remote.delete("sub/new.md").await;
    assert_eq!(env.ok().await["summary"]["deletedLocal"], 1);
    assert_eq!(env.read("sub/new.md"), None);

    // A local move is one `MOVE` on the server.
    std::fs::create_dir_all(env.notes.join("moved")).unwrap();
    std::fs::rename(env.notes.join("long.md"), env.notes.join("moved/long.md")).unwrap();
    let outcome = env.ok().await;
    assert_eq!(outcome["summary"]["renamed"], 1, "{outcome}");
    assert_eq!(remote.get("long.md").await, None);
    assert_eq!(remote.get("moved/long.md").await.unwrap(), big());
    assert_eq!(env.ok().await["summary"]["pushed"], 0);
}

#[tokio::test]
async fn round_trip_with_a_recursive_listing() {
    let server = Server::fake(|_| {}).await;
    round_trip(&server).await;
}

/// sabre/dav answers `Depth: infinity` as `Depth: 1` without a sign: the files of a sub-folder
/// are missing from the answer, and must never read as remote deletes.
#[tokio::test]
async fn a_silently_downgraded_recursive_listing_never_reads_as_deletes() {
    let server = Server::fake(|_| {}).await;
    let env = Env::new();
    let remote = Remote::new(&server, "vault");
    // Enough top-level files that deleting the nested ones stays under the mass-delete guard.
    for n in 0..5 {
        env.write(&format!("top{n}.md"), "top\n");
    }
    env.write("sub/inner.md", "inner\n");
    env.write("sub/deep/leaf.md", "leaf\n");
    env.target(&server, "vault", "sync", PASSWORD).await;
    assert_eq!(env.ok().await["summary"]["pushed"], 7);

    server.dav().downgrade_infinity = true;
    let outcome = env.ok().await;
    assert_eq!(outcome["summary"]["deletedLocal"], 0, "{outcome}");
    assert_eq!(outcome["summary"]["pushed"], 0, "{outcome}");
    assert_eq!(env.read("sub/deep/leaf.md").unwrap(), "leaf\n");
    // What the walk found is synced as usual.
    remote.put("sub/deep/leaf.md", "leaf there\n").await;
    let outcome = env.ok().await;
    assert_eq!(outcome["summary"]["pulled"], 1, "{outcome}");
    assert_eq!(env.read("sub/deep/leaf.md").unwrap(), "leaf there\n");
}

/// Names the server forbids fail those files only, even more than `READ_ONLY_AFTER` in a row on
/// a share the account can write to; the rest of the run goes on.
#[tokio::test]
async fn files_the_server_refuses_are_listed_and_the_run_goes_on() {
    let bad: Vec<String> = (1..=4).map(|n| format!("bad{n}.md")).collect();
    let names = bad.clone();
    let server = Server::fake(move |dav| dav.forbidden_names = names).await;
    let env = Env::new();
    let remote = Remote::new(&server, "vault");
    env.write("a.md", "a\n");
    for name in &bad {
        env.write(&format!("sub/{name}"), "bad\n");
    }
    env.write("z.md", "z\n");
    env.target(&server, "vault", "sync", PASSWORD).await;
    let outcome = env.run().await;
    assert_ne!(outcome["status"], "forbidden", "{outcome}");
    assert_eq!(outcome["summary"]["pushed"], 2, "{outcome}");
    let errors = outcome["summary"]["errors"].to_string();
    for name in &bad {
        assert!(errors.contains(&format!("sub/{name}")), "{outcome}");
    }
    assert!(errors.contains("403"), "{outcome}");
    assert_eq!(remote.get("a.md").await.unwrap(), "a\n");
    assert_eq!(remote.get("z.md").await.unwrap(), "z\n");
}

/// Apache's answers: no `Depth: infinity`, a 403 (`PUT`) or a 500 (`MOVE`) into a missing folder.
#[tokio::test]
async fn a_refused_recursive_listing_walks_folder_by_folder() {
    let server = Server::fake(|dav| {
        dav.refuse_infinity = true;
        dav.apache_missing_parent = true;
    })
    .await;
    round_trip(&server).await;
    assert!(server.dav().depth1 > 0);
}

/// sabre/dav's answer: a 404 (`PUT`) into a missing folder, the target's folder included.
#[tokio::test]
async fn round_trip_on_a_server_that_answers_404_into_a_missing_folder() {
    round_trip(&Server::fake(|dav| dav.sabre_missing_parent = true).await).await;
}

/// Owner report 2026-12-16 (beta.9): with the target's folder already there, only the vault
/// root synced, every note in a sub-folder failed "not found". A remote left so by beta.9 (the
/// root synced, no sub-folder made) gets its folders on the next run.
#[tokio::test]
async fn notes_in_nested_folders_sync_both_ways() {
    for sabre in [false, true] {
        let server = Server::fake(|dav| {
            dav.sabre_missing_parent = sabre;
            dav.downgrade_infinity = sabre;
            dav.dirs.insert("vault".into());
        })
        .await;
        let env = Env::new();
        let remote = Remote::new(&server, "vault");
        env.write("a.md", "# A\n");
        env.write("projets/x/index.md", "# X\n");
        env.target(&server, "vault", "sync", PASSWORD).await;
        let outcome = env.ok().await;
        assert_eq!(outcome["summary"]["pushed"], 2, "{sabre}: {outcome}");
        assert_eq!(remote.get("projets/x/index.md").await.unwrap(), "# X\n");

        env.write("mes projets/été/note.md", "# Été\n");
        let outcome = env.ok().await;
        assert_eq!(outcome["summary"]["pushed"], 1, "{sabre}: {outcome}");
        assert_eq!(
            remote.get("mes projets/été/note.md").await.unwrap(),
            "# Été\n"
        );

        remote.put("d'ailleurs/très/loin.md", "there\n").await;
        let outcome = env.ok().await;
        assert_eq!(outcome["summary"]["pulled"], 1, "{sabre}: {outcome}");
        assert_eq!(env.read("d'ailleurs/très/loin.md").unwrap(), "there\n");

        // An `If-Match` upload into a folder another device just deleted: the folders made
        // again never let it recreate the file; it is skipped, then pushed back create-only.
        env.write("projets/x/index.md", "# X edited\n");
        server.dav().race_delete_folder = Some("vault/projets/x".into());
        let outcome = env.ok().await;
        assert_eq!(outcome["summary"]["pushed"], 0, "{sabre}: {outcome}");
        assert_eq!(
            outcome["summary"]["skipped"][0]["reason"], "changed-remotely",
            "{sabre}: {outcome}"
        );
        assert_eq!(remote.get("projets/x/index.md").await, None);
        let outcome = env.ok().await;
        assert_eq!(outcome["summary"]["pushed"], 1, "{sabre}: {outcome}");
        assert_eq!(
            remote.get("projets/x/index.md").await.unwrap(),
            "# X edited\n"
        );
    }
}

/// A `MKCOL` answered 404 (the WebDAV address itself is missing) names the cause, never a bare
/// "not found".
#[tokio::test]
async fn a_missing_webdav_address_is_named_in_the_error() {
    let mut server = Server::fake(|dav| {
        dav.sabre_missing_parent = true;
        dav.mkcol_404 = true;
    })
    .await;
    server.url.push_str("missing/");
    let env = Env::new();
    env.write("a.md", "# A\n");
    env.target(&server, "vault", "sync", PASSWORD).await;
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "error", "{outcome}");
    let error = outcome["summary"]["errors"][0]["error"].as_str().unwrap();
    assert!(error.contains("MKCOL: folder missing"), "{outcome}");
}

#[tokio::test]
async fn round_trip_on_the_ci_webdav_server() {
    let Some(server) = Server::real() else {
        eprintln!("FLUFFMIND_TEST_WEBDAV_URL unset: the real WebDAV server test does nothing");
        return;
    };
    round_trip(&server).await;
}

/// Card sync-5, review of #336: a 25 MiB file pushed encrypted by one device (its ciphertext
/// over 25 MiB) is pulled whole by a second device holding the key, never cut and read as the
/// wrong key.
async fn an_encrypted_file_at_the_cap(server: &Server) {
    let folder = unique_folder();
    let key = "/api/vaults/notes/sync/key";
    let body = json!({
        "id": "nas",
        "kind": "webdav",
        "mode": "sync",
        "encrypt": true,
        "settings": { "url": server.url, "folder": folder, "user": server.user },
        "secrets": { "password": server.password },
    });
    let big = vec![b'x'; 25 * 1024 * 1024];

    let a = Env::new();
    let (status, created) = a.call(Method::POST, key, Some(json!({}))).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let (status, target) = a.call(Method::POST, TARGETS, Some(body.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{target}");
    std::fs::write(a.notes.join("big.pdf"), &big).unwrap();
    assert_eq!(a.ok().await["summary"]["pushed"], 1);

    let b = Env::new();
    let identity = json!({ "identity": created["identity"] });
    assert_eq!(
        b.call(Method::POST, key, Some(identity)).await.0,
        StatusCode::CREATED
    );
    let (status, target) = b.call(Method::POST, TARGETS, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{target}");
    let outcome = b.ok().await;
    let skipped = outcome["summary"]["skipped"].as_array();
    assert!(skipped.is_none_or(Vec::is_empty), "{outcome}");
    assert!(std::fs::read(b.notes.join("big.pdf")).unwrap() == big);
}

// The fake only: CI's Apache container refuses request bodies this large (its own limit).
#[tokio::test]
async fn an_encrypted_file_at_the_cap_is_pulled_whole() {
    an_encrypted_file_at_the_cap(&Server::fake(|_| {}).await).await;
}

#[tokio::test]
async fn a_folder_that_fails_to_list_aborts_the_run_and_deletes_nothing() {
    let server = Server::fake(|dav| dav.refuse_infinity = true).await;
    let env = Env::new();
    let remote = Remote::new(&server, "vault");
    env.write("top.md", "top\n");
    env.write("sub/inner.md", "inner\n");
    env.target(&server, "vault", "sync", PASSWORD).await;
    env.ok().await;
    assert_eq!(remote.get("sub/inner.md").await.unwrap(), "inner\n");

    // `sub` fails: had it read as empty, `sub/inner.md` would be deleted here.
    server.dav().fail_folder = Some("vault/sub".into());
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert!(
        outcome["error"].as_str().unwrap().contains("listing"),
        "{outcome}"
    );
    assert_eq!(env.files(), ["sub/inner.md", "top.md"]);
    assert_eq!(remote.get("top.md").await.unwrap(), "top\n");
    assert_eq!(remote.get("sub/inner.md").await.unwrap(), "inner\n");
}

/// A `Depth: 1` answer cut between two responses (the body ends cleanly) is never a shorter
/// listing: the walk fails and nothing is deleted.
#[tokio::test]
async fn a_folder_listing_cut_during_the_walk_aborts_the_run() {
    let server = Server::fake(|dav| dav.refuse_infinity = true).await;
    let env = Env::new();
    let remote = Remote::new(&server, "vault");
    env.write("top.md", "top\n");
    env.write("sub/inner.md", "inner\n");
    env.target(&server, "vault", "sync", PASSWORD).await;
    env.ok().await;

    // `sub`'s answer loses `inner.md` and its closing tag.
    server.dav().cut_folder = Some("vault/sub".into());
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert!(
        outcome["error"].as_str().unwrap().contains("cut"),
        "{outcome}"
    );
    assert_eq!(env.files(), ["sub/inner.md", "top.md"]);
    assert_eq!(remote.get("sub/inner.md").await.unwrap(), "inner\n");
}

/// A folder named again in its own listing is neither a sub-folder nor walked twice.
#[tokio::test]
async fn a_folder_listed_as_its_own_child_is_read_once() {
    for refuse_infinity in [false, true] {
        let server = Server::fake(|dav| {
            dav.self_child = true;
            dav.refuse_infinity = refuse_infinity;
        })
        .await;
        let env = Env::new();
        env.write("top.md", "top\n");
        env.write("sub/deep/leaf.md", "leaf\n");
        env.target(&server, "vault", "sync", PASSWORD).await;
        assert_eq!(env.ok().await["summary"]["pushed"], 2);
        server.dav().depth1 = 0;
        let outcome = env.ok().await;
        assert_eq!(outcome["summary"]["pushed"], 0, "{outcome}");
        assert_eq!(outcome["summary"]["pulled"], 0, "{outcome}");
        // vault, sub and sub/deep at most once each on the walk; none on a full listing.
        let walked = server.dav().depth1;
        assert!(walked <= 3, "{refuse_infinity}: {walked} Depth: 1 calls");
    }
}

/// A read-only share refuses every write: the target stops as `forbidden` after a few files
/// instead of listing each one.
#[tokio::test]
async fn a_read_only_share_stops_the_target() {
    let server = Server::fake(|_| {}).await;
    let env = Env::new();
    for n in 0..5 {
        env.write(&format!("n{n}.md"), "first\n");
    }
    env.target(&server, "vault", "sync", PASSWORD).await;
    env.ok().await;

    server.dav().read_only = true;
    for n in 0..5 {
        env.write(&format!("n{n}.md"), "second\n");
    }
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "forbidden", "{outcome}");
}

#[tokio::test]
async fn a_move_never_overwrites_a_file_at_its_destination() {
    let server = Server::fake(|dav| dav.race_move_to = Some("vault/moved.md".into())).await;
    let env = Env::new();
    let remote = Remote::new(&server, "vault");
    env.write("long.md", &big());
    // Enough synced files that one delete stays under the mass-delete guard.
    for name in ["a.md", "b.md", "c.md"] {
        env.write(name, name);
    }
    env.target(&server, "vault", "sync", PASSWORD).await;
    env.ok().await;

    // Another device writes `moved.md` between the listing and the `MOVE`.
    std::fs::rename(env.notes.join("long.md"), env.notes.join("moved.md")).unwrap();
    let outcome = env.ok().await;
    assert_eq!(outcome["summary"]["renamed"], 0, "{outcome}");
    assert_eq!(
        remote.get("moved.md").await.unwrap(),
        "from another device\n"
    );
    assert_eq!(env.read("moved.md").unwrap(), big());
    // The next run plans the pair by the table: theirs becomes a conflict copy, ours stays.
    let outcome = env.ok().await;
    assert_eq!(outcome["summary"]["conflicts"], 1, "{outcome}");
    assert_eq!(env.read("moved.md").unwrap(), big());
    assert_eq!(remote.get("moved.md").await.unwrap(), big());
}

#[tokio::test]
async fn a_401_signs_the_target_out_and_a_403_forbids_it() {
    let server = Server::fake(|_| {}).await;
    let env = Env::new();
    env.write("a.md", "a\n");
    let target = env.target(&server, "vault", "sync", "wrong-password").await;
    assert_eq!(target["secrets"]["password"], json!({ "set": true }));
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "signed-out", "{outcome}");
    assert!(!outcome.to_string().contains("wrong-password"));
    let (_, list) = env.call(Method::GET, TARGETS, None).await;
    assert_eq!(list["targets"][0]["status"]["status"], "signed-out");
    assert!(!list.to_string().contains("wrong-password"));

    let (status, _) = env
        .call(
            Method::PATCH,
            &format!("{TARGETS}/nas"),
            Some(json!({ "secrets": { "password": PASSWORD } })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    server.dav().forbidden = true;
    assert_eq!(env.run().await["status"], "forbidden");
    let (_, probe) = env
        .call(
            Method::POST,
            &format!("{TARGETS}/nas/probe"),
            Some(json!({})),
        )
        .await;
    assert_eq!(probe["status"], "forbidden", "{probe}");
    server.dav().forbidden = false;
    let (_, probe) = env
        .call(
            Method::POST,
            &format!("{TARGETS}/nas/probe"),
            Some(json!({})),
        )
        .await;
    assert_eq!(probe, json!({ "ok": true }));
}

/// A create-only upload must never replace a file: a server that ignores `If-None-Match: *` is
/// refused at Test connection, and its scratch file is removed.
#[tokio::test]
async fn a_server_that_ignores_if_none_match_is_refused_at_probe() {
    let server = Server::fake(|dav| dav.ignore_if_none_match = true).await;
    let env = Env::new();
    env.target(&server, "vault", "sync", PASSWORD).await;
    let probe_uri = format!("{TARGETS}/nas/probe");
    let (_, probe) = env.call(Method::POST, &probe_uri, Some(json!({}))).await;
    assert_eq!(probe["ok"], false, "{probe}");
    assert!(
        probe["error"].as_str().unwrap().contains("If-None-Match"),
        "{probe}"
    );
    assert!(server.dav().files.is_empty());

    server.dav().ignore_if_none_match = false;
    let (_, probe) = env.call(Method::POST, &probe_uri, Some(json!({}))).await;
    assert_eq!(probe, json!({ "ok": true }));
    assert!(server.dav().files.is_empty());
}

#[tokio::test]
async fn a_changed_origin_needs_the_password_again() {
    let server = Server::fake(|_| {}).await;
    let env = Env::new();
    env.write("a.md", "a\n");
    env.target(&server, "vault", "backup", PASSWORD).await;
    env.ok().await;

    // Another host is another origin: the stored password stays with the old one.
    let other = server.url.replace("127.0.0.1", "127.0.0.2");
    let patch = json!({ "settings": { "url": other } });
    let (status, target) = env
        .call(Method::PATCH, &format!("{TARGETS}/nas"), Some(patch))
        .await;
    assert_eq!(status, StatusCode::OK, "{target}");
    assert_eq!(target["secrets"]["password"], json!({ "set": false }));
    let outcome = env.run().await;
    assert_eq!(outcome["status"], "signed-out", "{outcome}");
    // Back to the first origin: the password was dropped, never kept for later.
    let patch = json!({ "settings": { "url": server.url } });
    let (_, target) = env
        .call(Method::PATCH, &format!("{TARGETS}/nas"), Some(patch))
        .await;
    assert_eq!(target["secrets"]["password"], json!({ "set": false }));
}

#[tokio::test]
async fn solo_takes_https_anywhere_and_http_to_a_loopback_ip_only() {
    let env = Env::new();
    for (url, ok) in [
        ("http://192.168.1.20/dav/", false),
        ("http://localhost:9/dav/", false),
        ("http://127.0.0.1:9/dav/", true),
        // A LAN host over https is allowed too (`webdav.rs` unit tests): not dialled here.
        ("https://127.0.0.1:9/dav/", true),
    ] {
        let body = json!({
            "id": "nas",
            "kind": "webdav",
            "mode": "backup",
            "settings": { "url": url, "user": USER },
            "secrets": { "password": PASSWORD },
        });
        let (status, answer) = env.call(Method::POST, TARGETS, Some(body)).await;
        // A refused origin is refused when saved (`sync/net.rs`).
        if !ok {
            assert_eq!(status, StatusCode::BAD_REQUEST, "{url}: {answer}");
            assert!(answer.to_string().contains("https://"), "{url}: {answer}");
            continue;
        }
        assert_eq!(status, StatusCode::CREATED, "{url}: {answer}");
        let (_, probe) = env
            .call(
                Method::POST,
                &format!("{TARGETS}/nas/probe"),
                Some(json!({})),
            )
            .await;
        let error = probe["error"].as_str().unwrap_or_default().to_string();
        // An allowed origin fails on the network (nothing listens), never on the rule.
        assert!(!error.contains("Use https://"), "{url}: {probe}");
        let (status, _) = env
            .call(Method::DELETE, &format!("{TARGETS}/nas"), Some(json!({})))
            .await;
        assert_eq!(status, StatusCode::OK);
    }
}
