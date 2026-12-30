//! Remote servers (RS2, ADR-025 § 4–6 and 8, PRD-045 § 6–7): a solo instance bound to
//! loopback registers other FluffMind servers and signs in to each once, with that server's own
//! password or PIN. The remote answers a device credential (RS1), kept in table `remote` of this
//! instance's `fluffmind.db` **in plain** (it must be presented), with the remote's last vault
//! list (id, name, role: metadata only, Q1).
//!
//! RS3 (ADR-025 § 1–2, 6–7): a UI call on vault `<server>~<vault>` is relayed to that server
//! with its device credential (`proxy`), and the local `GET /api/vaults` lists every server's
//! vaults (`vaults`).
//!
//! RS4 (ADR-025 § 2, 6–7): `GET /api/events` on such a vault opens one stream of the remote's
//! events per local subscriber (`stream`), their `workspaceId` set to the local id.
//!
//! Card A10 (ADR-034 § 6): a local agent token of vault `<server>~<vault>` (minted by Settings →
//! Agents, never by an agent) has its `/api/agent/*` calls relayed the same way; the remote takes
//! the device credential there only while that vault's agent access is on, at the device's role.
//!
//! `GET|POST /api/remotes` · `PATCH|DELETE /api/remotes/{id}` · `POST /api/remotes/{id}/sign-in`:
//! the owner's, routed only where `AppState::remotes_on` holds, and answered only to a loopback
//! `Host` without `Sec-Fetch-Site: cross-site`, whatever the lock (`local_only`). The secret
//! sent to a remote is wiped from memory once its sign-in is done and is never logged; neither
//! is the credential, which no answer carries.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use reqwest::{Method, Url};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::{Stream, StreamExt};
use tokio_util::sync::CancellationToken;
use zeroize::{Zeroize, Zeroizing};

use crate::agent::AgentAuth;
use crate::attachments::{sniff, type_of_name, MAX_UPLOAD};
use crate::auth::{device_token, unix_now, Store, DEVICE_PREFIX, LOGIN_BODY_LIMIT};
use crate::config::is_valid_id;
use crate::pages;
use crate::server::{
    content_type_is, delivery, is_loopback_host, json_body, path_vault, proxied_route,
    requested_vault, ticks, ApiError, Delivery, Shared, SoloSession, BODY_LIMIT, REMOTE_API,
};
use crate::team::Role;

/// What one call to a remote may take (ADR-025 § 6). A relayed request body is the server's
/// own `BODY_LIMIT`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub(crate) connect: Duration,
    /// Any call, its answer read in full.
    pub(crate) call: Duration,
    pub(crate) login: Duration,
    /// A status probe (`/health` then `/api/vaults`), and a best-effort sign-out.
    pub(crate) probe: Duration,
    /// The largest answer read.
    pub(crate) response: usize,
    pub(crate) in_flight: usize,
    /// Event streams open at once (RS4), not counted in `in_flight`.
    pub(crate) streams: usize,
    /// An event stream the remote sends nothing on (not even a keep-alive) this long closes.
    pub(crate) event_idle: Duration,
    /// The largest event relayed: a larger one closes the stream.
    pub(crate) event_size: usize,
    /// A relayed upload during which no byte moves this long ends (C2.3, as A1b's): it has no
    /// total deadline.
    pub(crate) upload_idle: Duration,
}

pub(crate) const LIMITS: Limits = Limits {
    connect: Duration::from_secs(5),
    call: Duration::from_secs(30),
    login: Duration::from_secs(10),
    probe: Duration::from_secs(5),
    response: 32 * 1024 * 1024,
    in_flight: 8,
    streams: 16,
    event_idle: Duration::from_secs(90),
    event_size: 64 * 1024,
    upload_idle: Duration::from_secs(30),
};

/// Every call to a remote says what it comes from.
const USER_AGENT: &str = concat!("FluffMind/", env!("CARGO_PKG_VERSION"));

/// A remote's status older than this is probed again when the vault list is read.
const STATUS_TTL: i64 = 30;
/// The longest the local `GET /api/vaults` waits for those probes (PRD-045 § 6).
const LIST_WAIT: Duration = Duration::from_secs(2);

/// The longest server name.
const MAX_NAME: usize = 100;
/// The longest remote message passed on to the app.
const MAX_MESSAGE: usize = 200;

/// A remote's origin, `scheme://host[:port]` (ADR-025 § 6, PRD-045 Q3): `https`, or `http` to a
/// literal loopback IP (an SSH tunnel); never the name `localhost` (the hosts file decides where
/// it goes); no user info, path, query or fragment.
pub(crate) fn parse_origin(input: &str) -> Result<String, String> {
    let url = Url::parse(input.trim()).map_err(|_| "Not a server address".to_string())?;
    let host = url.host_str().unwrap_or_default();
    let ip = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
        .ok();
    if host.trim_end_matches('.').eq_ignore_ascii_case("localhost") {
        return Err("Use 127.0.0.1 rather than localhost".into());
    }
    match url.scheme() {
        "https" if !host.is_empty() => {}
        "http" if ip.is_some_and(|ip| ip.is_loopback()) => {}
        "http" => {
            return Err(
                "Use https:// (http:// only to a loopback IP such as 127.0.0.1, an SSH tunnel)"
                    .into(),
            )
        }
        _ => return Err("The address must start with https://".into()),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("The address must not hold a user name or password".into());
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err("Give the server's address only, without a path".into());
    }
    Ok(url.origin().ascii_serialization())
}

/// One HTTP client per remote origin, kept while the server runs.
#[derive(Default)]
pub(crate) struct Clients(Mutex<HashMap<String, Arc<Client>>>);

impl Clients {
    fn client(&self, origin: &str) -> Result<Arc<Client>, ApiError> {
        let mut clients = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(client) = clients.get(origin) {
            return Ok(client.clone());
        }
        let client = Arc::new(
            Client::new(origin, LIMITS)
                .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?,
        );
        clients.insert(origin.to_string(), client.clone());
        Ok(client)
    }

    /// A removed remote: its open event streams end with it.
    fn forget(&self, origin: &str) {
        let removed = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(origin);
        if let Some(client) = removed {
            client.gone.cancel();
        }
    }
}

/// When this instance may open the next event stream to a remote whose last ones it ended
/// early (`SHORT_STREAM`): a remote that answers then closes at once, or sends an event too
/// large, is not called again in a loop.
#[derive(Debug, Default)]
struct Backoff {
    until: Option<Instant>,
    wait: Duration,
}

/// The first wait after a stream the remote ended early, doubled up to `STREAM_RETRY_MAX`.
const STREAM_RETRY: Duration = Duration::from_secs(2);
const STREAM_RETRY_MAX: Duration = Duration::from_secs(30);
/// A stream the remote ends sooner than this counts as ended early.
const SHORT_STREAM: Duration = Duration::from_secs(10);

impl Backoff {
    /// How long a new stream must still wait, if at all.
    fn wait(&self, now: Instant) -> Option<Duration> {
        self.until
            .filter(|until| *until > now)
            .map(|until| until - now)
    }

    /// A stream the remote ended after `lasted`.
    fn ended(&mut self, lasted: Duration, now: Instant) {
        if lasted >= SHORT_STREAM {
            *self = Self::default();
            return;
        }
        self.wait = (self.wait * 2).clamp(STREAM_RETRY, STREAM_RETRY_MAX);
        self.until = Some(now + self.wait);
    }
}

/// A hardened client of one origin (ADR-025 § 6): certificates checked against the OS trust
/// store (`rustls-platform-verifier`, no exception), no redirect followed, no proxy, no
/// cookie store, `Limits`.
pub(crate) struct Client {
    origin: String,
    http: reqwest::Client,
    slots: Semaphore,
    /// One per open event stream (RS4), held while it lasts.
    streams: Arc<Semaphore>,
    backoff: Mutex<Backoff>,
    /// Cancelled once the remote is removed (`Clients::forget`).
    gone: CancellationToken,
    limits: Limits,
}

/// Why a call got no usable answer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// Unreachable, the connection dropped, or a certificate the OS does not trust.
    Offline,
    /// No whole answer in time (a free call slot included): the remote may be up but slow.
    Timeout,
    /// An answer over `Limits::response`.
    TooLarge,
    /// A redirect (never followed) to this host: a sign-in proxy (SSO) in front.
    Redirect(String),
}

impl From<reqwest::Error> for Failure {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else {
            Self::Offline
        }
    }
}

/// Why a relayed upload ended on the app's side: answered here as the local upload (A1b) would,
/// the remote's request cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cut {
    TooLarge,
    Stalled,
    Interrupted,
}

impl Cut {
    fn response(self) -> Response {
        let (status, message) = match self {
            Self::TooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "The file is larger than 25 MB",
            ),
            Self::Stalled => (
                StatusCode::REQUEST_TIMEOUT,
                "The upload stalled: nothing received for 30 s",
            ),
            Self::Interrupted => (StatusCode::BAD_REQUEST, "The upload was interrupted"),
        };
        ApiError::new(status, message).into_response()
    }
}

/// A relayed upload's body as it goes upstream: the chunks `received`, then an error unless
/// `completed` was set before the sender went away (`Client::upload`).
fn upload_body(
    received: mpsc::Receiver<Result<Bytes, std::io::Error>>,
    completed: Arc<AtomicBool>,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static {
    let end = std::iter::once_with(move || {
        (!completed.load(Ordering::Acquire)).then(|| Err(std::io::Error::other("upload cut")))
    });
    ReceiverStream::new(received).chain(tokio_stream::iter(end.flatten()))
}

/// A remote's answer, read in full.
pub(crate) struct Answer {
    status: u16,
    /// Its `KEPT` headers only.
    headers: HeaderMap,
    body: Vec<u8>,
}

/// The answer headers that come back to the app (ADR-025 § 6, ADR-026 § 8); the others (a
/// `Set-Cookie`, the remote's own security headers) never do.
const KEPT: [header::HeaderName; 4] = [
    header::CONTENT_TYPE,
    header::RETRY_AFTER,
    header::CONTENT_DISPOSITION,
    header::ETAG,
];

impl Answer {
    pub(crate) fn status(&self) -> u16 {
        self.status
    }

    pub(crate) fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    fn content_type(&self) -> &str {
        self.headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }

    fn html(&self) -> bool {
        self.content_type()
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("text/html")
    }
}

impl Client {
    pub(crate) fn new(origin: &str, limits: Limits) -> Result<Self, String> {
        // reqwest's rustls without its default provider (aws-lc-rs): ring, once per process.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            // A proxy would be one more host seeing the credential (only registered origins).
            .no_proxy()
            .user_agent(USER_AGENT)
            .connect_timeout(limits.connect)
            .timeout(limits.call)
            .build()
            .map_err(|_| "The HTTP client does not start (TLS setup)".to_string())?;
        Ok(Self {
            origin: origin.to_string(),
            http,
            slots: Semaphore::new(limits.in_flight),
            streams: Arc::new(Semaphore::new(limits.streams)),
            backoff: Mutex::default(),
            gone: CancellationToken::new(),
            limits,
        })
    }

    /// `method <origin><path>` (`path` a constant of this module, or one `cli` builds from
    /// encoded segments; never a caller's raw text), its whole answer within `timeout` and
    /// `Limits::response`.
    pub(crate) async fn call(
        &self,
        method: Method,
        path: &str,
        bearer: Option<&str>,
        body: Option<Bytes>,
        timeout: Duration,
    ) -> Result<Answer, Failure> {
        let mut request = self
            .http
            .request(method, format!("{}{path}", self.origin))
            .header(header::ACCEPT, "application/json");
        if let Some(token) = bearer {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request
                .header(header::CONTENT_TYPE, "application/json")
                .body(body);
        }
        self.send(request, timeout).await
    }

    /// A relayed UI call (RS3): `url` on this origin (built by `proxy`), the caller's
    /// `Content-Type`, `Accept` and `If-None-Match` (an attachment's revalidation) only, and the
    /// device credential.
    async fn relay(
        &self,
        method: Method,
        url: Url,
        token: &str,
        headers: &HeaderMap,
        body: Bytes,
    ) -> Result<Answer, Failure> {
        let mut request = self.http.request(method, url).bearer_auth(token);
        for name in [header::CONTENT_TYPE, header::ACCEPT, header::IF_NONE_MATCH] {
            if let Some(value) = headers.get(&name) {
                request = request.header(name, value.clone());
            }
        }
        if !body.is_empty() {
            request = request.body(body);
        }
        self.send(request, self.limits.call).await
    }

    /// Sends once a call slot is free and reads the whole answer, within `Limits::response`
    /// and one `timeout` for all of it (the wait for a slot included).
    async fn send(
        &self,
        request: reqwest::RequestBuilder,
        timeout: Duration,
    ) -> Result<Answer, Failure> {
        tokio::time::timeout(timeout, self.send_now(request))
            .await
            .unwrap_or(Err(Failure::Timeout))
    }

    async fn send_now(&self, request: reqwest::RequestBuilder) -> Result<Answer, Failure> {
        let _slot = self.slots.acquire().await.map_err(|_| Failure::Offline)?;
        self.read(request.send().await?).await
    }

    /// A relayed attachment upload (ADR-026 § 8): the app's `body` streamed to `url` as it comes,
    /// never buffered. Past `MAX_UPLOAD` bytes, or once the app's body fails, the upstream
    /// request is dropped mid-body, so the remote keeps nothing (its own upload removes its temp
    /// file). No total deadline: it ends after `Limits::upload_idle` without a byte moving
    /// (C2.3), a `Cut::Stalled` while the app sends nothing, a `Failure::Timeout` while the
    /// remote reads or answers nothing. The wait for a call slot keeps `Limits::call`.
    async fn upload(
        &self,
        url: Url,
        token: &str,
        body: Body,
    ) -> Result<Result<Answer, Failure>, Cut> {
        let idle = self.limits.upload_idle;
        let _slot = match tokio::time::timeout(self.limits.call, self.slots.acquire()).await {
            Ok(Ok(slot)) => slot,
            Ok(Err(_)) => return Ok(Err(Failure::Offline)),
            Err(_) => return Ok(Err(Failure::Timeout)),
        };
        let (chunks, outgoing) = mpsc::channel::<Result<Bytes, std::io::Error>>(1);
        // When a byte last moved; whether the app's next bytes are awaited; why the app's side
        // ended the upload.
        let progress = Mutex::new(Instant::now());
        let waiting = AtomicBool::new(false);
        let cut = Mutex::new(None);
        let (moved, waiting_ref, cut_ref) = (&progress, &waiting, &cut);
        let mark = move || *moved.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        // Set once the app's whole body went into `chunks`. The upstream body is sent by the
        // connection's own task, which outlives this call (a cut, a timeout, the app going
        // away): `chunks` closed without it ends that body with an error, never cleanly, so the
        // remote never keeps a short file.
        let completed = Arc::new(AtomicBool::new(false));
        let outgoing = upload_body(outgoing, completed.clone());
        let feed = async move {
            let mut stream = body.into_data_stream();
            let mut size = 0u64;
            let reason = loop {
                waiting_ref.store(true, Ordering::Relaxed);
                let next = stream.next().await;
                waiting_ref.store(false, Ordering::Relaxed);
                mark();
                let chunk = match next {
                    None => {
                        completed.store(true, Ordering::Release);
                        return;
                    }
                    Some(Ok(chunk)) => chunk,
                    Some(Err(_)) => break Cut::Interrupted,
                };
                size += chunk.len() as u64;
                if size > MAX_UPLOAD {
                    break Cut::TooLarge;
                }
                if chunks.send(Ok(chunk)).await.is_err() {
                    return;
                }
                mark();
            };
            // Dropping `chunks` without `completed` ends the upstream body with an error.
            *cut_ref.lock().unwrap_or_else(|e| e.into_inner()) = Some(reason);
        };
        let cut_now = || *cut.lock().unwrap_or_else(|e| e.into_inner());
        let send = self
            .http
            .post(url)
            .bearer_auth(token)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .header(header::ACCEPT, "application/json")
            .timeout(Duration::MAX)
            .body(reqwest::Body::wrap_stream(outgoing))
            .send();
        tokio::pin!(send, feed);
        let mut fed = false;
        let sent = loop {
            let deadline = *progress.lock().unwrap_or_else(|e| e.into_inner()) + idle;
            tokio::select! {
                sent = &mut send => break sent,
                () = &mut feed, if !fed => fed = true,
                () = tokio::time::sleep_until(deadline) => {
                    let last = *progress.lock().unwrap_or_else(|e| e.into_inner());
                    if last.elapsed() >= idle {
                        return match waiting.load(Ordering::Relaxed) {
                            true => Err(Cut::Stalled),
                            false => Ok(Err(Failure::Timeout)),
                        };
                    }
                }
            }
            // The feed dropped `chunks` without `completed`: the remote sees its body cut.
            if let Some(reason) = cut_now() {
                return Err(reason);
            }
        };
        if let Some(reason) = cut_now() {
            return Err(reason);
        }
        let response = match sent {
            Ok(response) => response,
            Err(error) => return Ok(Err(error.into())),
        };
        Ok(tokio::time::timeout(self.limits.call, self.read(response))
            .await
            .unwrap_or(Err(Failure::Timeout)))
    }

    /// The remote's event stream at `url` (RS4) with the device credential, outside the call
    /// slots: its head within `Limits::call`; its body has no deadline (`pump` closes it once
    /// idle).
    async fn events(&self, url: Url, token: &str) -> Result<reqwest::Response, Failure> {
        let request = self
            .http
            .get(url)
            .bearer_auth(token)
            .header(header::ACCEPT, "text/event-stream")
            .timeout(Duration::MAX);
        match tokio::time::timeout(self.limits.call, request.send()).await {
            Ok(response) => Ok(response?),
            Err(_) => Err(Failure::Timeout),
        }
    }

    fn backoff(&self) -> std::sync::MutexGuard<'_, Backoff> {
        self.backoff.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The whole answer, within `Limits::response`; a redirect (but a 304) is a failure.
    async fn read(&self, mut response: reqwest::Response) -> Result<Answer, Failure> {
        let status = response.status();
        // A 304 is an answer (an attachment's `ETag` still matches), not a redirect.
        if status.is_redirection() && status != StatusCode::NOT_MODIFIED {
            let to = response
                .headers()
                .get(header::LOCATION)
                .and_then(|l| l.to_str().ok())
                .and_then(|l| Url::parse(&self.origin).ok()?.join(l).ok())
                .and_then(|url| url.host_str().map(str::to_string))
                .unwrap_or_else(|| "another address".into());
            return Err(Failure::Redirect(to));
        }
        if response
            .content_length()
            .is_some_and(|n| n > self.limits.response as u64)
        {
            return Err(Failure::TooLarge);
        }
        let mut headers = HeaderMap::new();
        for name in KEPT {
            if let Some(value) = response.headers().get(&name) {
                headers.insert(name, value.clone());
            }
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if body.len() + chunk.len() > self.limits.response {
                return Err(Failure::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Answer {
            status: status.as_u16(),
            headers,
            body,
        })
    }
}

/// A remote's state (ADR-025 § 7), stored with it.
#[derive(Debug, PartialEq)]
pub(crate) enum Probe {
    /// Its vault list: `[{ id, name, role, roots?, templates? }]`, and what its `/health` says it
    /// does.
    Online(Vec<Value>, Features),
    Offline,
    /// The remote answered 401: the credential is dropped, never retried.
    SignedOut,
    /// Another `api` (ADR-025 § 8).
    Incompatible,
}

/// What a remote's `/health` says it does; an older remote leaves a flag out (`false`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Features {
    /// Its moves rewrite links (`relink`, ADR-028 § 9).
    pub(crate) relink: bool,
    /// It takes relayed attachment uploads (with `folder=`), moves and deletes
    /// (`attachmentWrites`, ADR-026 § 8, ADR-029).
    pub(crate) attachment_writes: bool,
    /// Note history and Recently deleted (`history`, ADR-036 § 11).
    pub(crate) history: bool,
}

impl Probe {
    fn status(&self) -> &'static str {
        match self {
            Self::Online(..) => "online",
            Self::Offline => "offline",
            Self::SignedOut => "signed-out",
            Self::Incompatible => "incompatible",
        }
    }
}

/// A remote vault's `roots` (its content roots, PRD-047 Q4) when it is a non-empty list of
/// strings; anything else is left out.
fn content_roots(vault: &Value) -> Option<Value> {
    let roots = vault["roots"].as_array()?;
    (!roots.is_empty() && roots.iter().all(Value::is_string)).then(|| Value::Array(roots.clone()))
}

/// A remote vault's `templates` folder (PRD-049 § 6) when it reads as a vault-relative folder
/// (`config::normalize_templates`, its own content roots unknown here); else left out, and the
/// app assumes `templates` (an older remote never sends it).
fn templates(vault: &Value) -> Option<Value> {
    let folder = vault["templates"].as_str()?;
    crate::config::normalize_templates(folder, &[])
        .ok()
        .flatten()
        .map(Value::String)
}

/// `GET /health` (the same `api`?) then `GET /api/vaults` with the credential, both within
/// `Limits::probe`.
pub(crate) async fn probe(client: &Client, token: &str) -> Probe {
    let timeout = client.limits.probe;
    let run = async {
        let health = match client
            .call(Method::GET, "/health", None, None, timeout)
            .await
        {
            Ok(answer) if answer.status == 200 && !answer.html() => answer.json(),
            _ => return Probe::Offline,
        };
        if !health.is_object() {
            return Probe::Offline;
        }
        if health["api"] != json!(REMOTE_API) {
            return Probe::Incompatible;
        }
        let features = Features {
            relink: health["relink"] == json!(true),
            attachment_writes: health["attachmentWrites"] == json!(true),
            history: health["history"] == json!(true),
        };
        let vaults = client
            .call(Method::GET, "/api/vaults", Some(token), None, timeout)
            .await;
        match vaults {
            Ok(answer) if answer.status == 401 => Probe::SignedOut,
            Ok(answer) if answer.status == 200 => match answer.json() {
                Value::Array(list) => Probe::Online(
                    list.iter()
                        .filter(|v| ["id", "name", "role"].iter().all(|k| v[k].is_string()))
                        .map(|v| {
                            let mut vault =
                                json!({ "id": v["id"], "name": v["name"], "role": v["role"] });
                            if let Some(roots) = content_roots(v) {
                                vault["roots"] = roots;
                            }
                            if let Some(folder) = templates(v) {
                                vault["templates"] = folder;
                            }
                            vault
                        })
                        .collect(),
                    features,
                ),
                _ => Probe::Offline,
            },
            _ => Probe::Offline,
        }
    };
    tokio::time::timeout(timeout, run)
        .await
        .unwrap_or(Probe::Offline)
}

/// A refusal to add or sign in to a remote: `{ error, reason? }`, or the remote's own answer to
/// a sign-in passed on as data (`{ error, attemptsLeft?, retryAfter? }`).
#[derive(Debug)]
pub(crate) struct Refusal {
    status: StatusCode,
    body: Value,
    retry_after: Option<u64>,
}

impl Refusal {
    fn new(status: StatusCode, reason: &str, error: String) -> Self {
        Self {
            status,
            body: json!({ "error": error, "reason": reason }),
            retry_after: None,
        }
    }

    fn failed(failure: Failure, origin: &str) -> Self {
        match failure {
            Failure::Offline | Failure::Timeout | Failure::TooLarge => Self::new(
                StatusCode::BAD_GATEWAY,
                "offline",
                format!(
                    "Cannot reach {origin}: it is offline, too slow, or its certificate is not trusted by this computer"
                ),
            ),
            Failure::Redirect(host) => Self::sso(origin, Some(&host)),
        }
    }

    /// PRD-045 Q2: a sign-in proxy redirects or answers its own page.
    fn sso(origin: &str, to: Option<&str>) -> Self {
        let to = to.map(|host| format!(" (to {host})")).unwrap_or_default();
        Self::new(
            StatusCode::BAD_GATEWAY,
            "sso",
            format!("{origin} answers with a redirect or a sign-in page{to}: a sign-in proxy (SSO) in front of FluffMind is not supported"),
        )
    }

    fn incompatible(origin: &str) -> Self {
        Self::new(
            StatusCode::BAD_GATEWAY,
            "incompatible",
            format!("{origin} runs a FluffMind with another API version: update the older one"),
        )
    }
}

impl From<ApiError> for Refusal {
    fn from(error: ApiError) -> Self {
        Self {
            status: error.0,
            body: error.body(),
            retry_after: None,
        }
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let mut response = (self.status, Json(self.body)).into_response();
        if let Some(seconds) = self.retry_after {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, seconds.into());
        }
        response
    }
}

/// How the remote signs in (`signIn` of its `/health`, RS1): `email-password`, `password` or
/// `pin`, once it is a FluffMind server of this `api` with a lock.
async fn sign_in_kind(client: &Client) -> Result<String, Refusal> {
    let origin = &client.origin;
    let answer = client
        .call(Method::GET, "/health", None, None, client.limits.probe)
        .await
        .map_err(|failure| Refusal::failed(failure, origin))?;
    if answer.html() {
        return Err(Refusal::sso(origin, None));
    }
    if answer.status >= 500 {
        return Err(Refusal::failed(Failure::Offline, origin));
    }
    let health = answer.json();
    if answer.status != 200 || health["app"] != "fluffmind" {
        return Err(Refusal::new(
            StatusCode::BAD_GATEWAY,
            "not-fluffmind",
            format!("{origin} is not a FluffMind server"),
        ));
    }
    if health["api"] != json!(REMOTE_API) {
        return Err(Refusal::incompatible(origin));
    }
    match health["signIn"].as_str() {
        Some("none") => Err(Refusal::new(
            StatusCode::BAD_GATEWAY,
            "no-lock",
            "This server has no lock: set a password on it first".into(),
        )),
        Some(kind @ ("email-password" | "password" | "pin")) => Ok(kind.to_string()),
        _ => Err(Refusal::incompatible(origin)),
    }
}

#[derive(Serialize)]
struct SoloLogin<'a> {
    secret: &'a str,
    device: &'a str,
}

#[derive(Serialize)]
struct TeamLogin<'a> {
    email: &'a str,
    password: &'a str,
    device: &'a str,
}

/// A request body that wipes itself once the HTTP client drops it.
struct Wiped(Zeroizing<Vec<u8>>);

impl AsRef<[u8]> for Wiped {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// This machine's name (`hostname`), without control characters, at most `max` characters.
pub(crate) async fn hostname(max: usize) -> Option<String> {
    tokio::process::Command::new("hostname")
        .output()
        .await
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|name| {
            let name = name.trim().chars().filter(|c| !c.is_control());
            name.take(max).collect::<String>()
        })
        .filter(|name| !name.is_empty())
}

/// `FluffMind app on <hostname>`: the name the remote lists this device by.
async fn device_label() -> String {
    let host = hostname(MAX_NAME - 20)
        .await
        .unwrap_or_else(|| "this computer".into());
    format!("FluffMind app on {host}")
}

/// The device credential the remote's `/login` answers (RS1). Its refusals reach the app as
/// data, never retried here: a wrong secret 401 `{ error, attemptsLeft, retryAfter? }`, a
/// lockout 429 `{ error, retryAfter }`, a disabled account 403.
async fn login(
    client: &Client,
    kind: &str,
    email: Option<&str>,
    secret: &str,
) -> Result<String, Refusal> {
    let origin = &client.origin;
    let device = device_label().await;
    let mut body = Zeroizing::new(Vec::new());
    let written = match (kind, email) {
        ("email-password", Some(email)) => serde_json::to_writer(
            &mut *body,
            &TeamLogin {
                email,
                password: secret,
                device: &device,
            },
        ),
        ("email-password", None) => {
            return Err(Refusal::new(
                StatusCode::BAD_REQUEST,
                "email",
                "This server signs in with an email and a password".into(),
            ))
        }
        _ => serde_json::to_writer(
            &mut *body,
            &SoloLogin {
                secret,
                device: &device,
            },
        ),
    };
    written.map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    let answer = client
        .call(
            Method::POST,
            "/login",
            None,
            Some(Bytes::from_owner(Wiped(body))),
            client.limits.login,
        )
        .await
        .map_err(|failure| Refusal::failed(failure, origin))?;
    let reply = answer.json();
    match answer.status {
        200 => match reply["token"].as_str() {
            Some(token)
                if token.starts_with(DEVICE_PREFIX) && reply["api"] == json!(REMOTE_API) =>
            {
                Ok(token.to_string())
            }
            other => {
                // A credential this app will not keep must not stay live on the remote.
                if let Some(token) = other {
                    logout(client, token).await;
                }
                Err(Refusal::incompatible(origin))
            }
        },
        400..=499 if !answer.html() => {
            // The remote's own words, unless they echo the secret back.
            let error = reply["error"]
                .as_str()
                .filter(|m| !m.contains(secret))
                .map(|m| m.chars().take(MAX_MESSAGE).collect::<String>())
                .unwrap_or_else(|| "The server refused the sign-in".into());
            let mut body = json!({ "error": error });
            for field in ["attemptsLeft", "retryAfter"] {
                if let Some(n) = reply[field].as_u64() {
                    body[field] = json!(n);
                }
            }
            Err(Refusal {
                status: StatusCode::from_u16(answer.status).unwrap_or(StatusCode::BAD_GATEWAY),
                retry_after: (answer.status == 429)
                    .then(|| reply["retryAfter"].as_u64())
                    .flatten(),
                body,
            })
        }
        _ if answer.html() => Err(Refusal::sso(origin, None)),
        _ => Err(Refusal::failed(Failure::Offline, origin)),
    }
}

/// Signs `token` out of the remote, best effort (a removed remote, a replaced credential).
async fn logout(client: &Client, token: &str) {
    let body = Bytes::from_static(b"{}");
    let _ = client
        .call(
            Method::POST,
            "/logout",
            Some(token),
            Some(body),
            client.limits.probe,
        )
        .await;
}

// --- Table `remote` --------------------------------------------------------------------------

struct Row {
    id: String,
    name: String,
    origin: String,
    account: Option<String>,
    token: Option<String>,
    api: Option<i64>,
    status: String,
    /// The last vault list, JSON `[{ id, name, role }]`.
    vaults: String,
    /// Its last probe said its moves rewrite links (`relink`).
    relink: bool,
    /// Its last probe said it takes relayed attachment writes (`attachmentWrites`).
    attachment_writes: bool,
    /// Its last probe said it has note history (`history`).
    history: bool,
}

impl Row {
    /// What the app sees: never the token.
    fn item(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "origin": self.origin,
            "account": self.account,
            "status": self.status,
            "api": self.api,
        })
    }
}

const COLUMNS: &str =
    "id, name, origin, account, token, api, status, vaults, relink, attachment_writes, history";

fn read_row(row: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: row.get(0)?,
        name: row.get(1)?,
        origin: row.get(2)?,
        account: row.get(3)?,
        token: row.get(4)?,
        api: row.get(5)?,
        status: row.get(6)?,
        vaults: row.get(7)?,
        relink: row.get(8)?,
        attachment_writes: row.get(9)?,
        history: row.get(10)?,
    })
}

fn db_error(e: rusqlite::Error) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())
}

fn rows(store: &Store) -> Result<Vec<Row>, ApiError> {
    let conn = store.conn();
    let mut statement = conn
        .prepare(&format!("SELECT {COLUMNS} FROM remote ORDER BY rowid"))
        .map_err(db_error)?;
    let rows = statement.query_map([], read_row).map_err(db_error)?;
    rows.collect::<Result<_, _>>().map_err(db_error)
}

fn row(store: &Store, id: &str) -> Result<Row, ApiError> {
    store
        .conn()
        .query_row(
            &format!("SELECT {COLUMNS} FROM remote WHERE id = ?1"),
            [id],
            read_row,
        )
        .optional()
        .map_err(db_error)?
        .ok_or_else(|| ApiError::not_found("Unknown server"))
}

/// A new remote's id from its name, by the vault id rules (`dedibox`, then `dedibox-2`…).
fn new_id(conn: &rusqlite::Connection, name: &str) -> rusqlite::Result<String> {
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| match c {
            'a'..='z' | '0'..='9' | '.' | '_' | '-' => c,
            _ => '-',
        })
        .collect();
    let slug: String = slug
        .trim_matches(|c| c == '-' || c == '.')
        .chars()
        .take(40)
        .collect();
    let base = if is_valid_id(&slug) {
        slug
    } else {
        "server".to_string()
    };
    for n in 1.. {
        let id = match n {
            1 => base.clone(),
            n => format!("{base}-{n}"),
        };
        let taken = conn
            .query_row("SELECT 1 FROM remote WHERE id = ?1", [&id], |_| Ok(()))
            .optional()?
            .is_some();
        if !taken {
            return Ok(id);
        }
    }
    unreachable!("an id is free")
}

/// Stores a probe's outcome, unless the credential changed meanwhile (a new sign-in).
fn save_probe(store: &Store, id: &str, token: &str, probe: &Probe) {
    let (vaults, features) = match probe {
        Probe::Online(list, features) => {
            (Some(Value::Array(list.clone()).to_string()), Some(features))
        }
        _ => (None, None),
    };
    let _ = store.conn().execute(
        "UPDATE remote SET status = ?3, checked_at = ?4, vaults = COALESCE(?5, vaults), \
         relink = COALESCE(?6, relink), attachment_writes = COALESCE(?7, attachment_writes), \
         history = COALESCE(?8, history), \
         token = CASE WHEN ?3 = 'signed-out' THEN NULL ELSE token END \
         WHERE id = ?1 AND token = ?2",
        params![
            id,
            token,
            probe.status(),
            unix_now(),
            vaults,
            features.map(|f| f.relink),
            features.map(|f| f.attachment_writes),
            features.map(|f| f.history),
        ],
    );
}

/// A relayed call's outcome (RS3): the status only (a 401 also drops the credential), never
/// the vault list or `checked_at`, unless the credential changed meanwhile.
fn set_status(store: &Store, id: &str, token: &str, status: &str) {
    let _ = store.conn().execute(
        "UPDATE remote SET status = ?3, \
         token = CASE WHEN ?3 = 'signed-out' THEN NULL ELSE token END \
         WHERE id = ?1 AND token = ?2",
        params![id, token, status],
    );
}

async fn refresh(state: &Shared, store: &Store, row: &Row) -> Result<(), ApiError> {
    if let Some(token) = &row.token {
        let client = state.remotes.client(&row.origin)?;
        save_probe(store, &row.id, token, &probe(&client, token).await);
    }
    Ok(())
}

// --- HTTP ------------------------------------------------------------------------------------

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/remotes", get(list).post(add))
        .route("/api/remotes/{id}", patch(rename).delete(remove))
        .route("/api/remotes/{id}/sign-in", post(sign_in))
        .route_layer(middleware::from_fn(local_only))
}

/// ADR-025 § 5: whatever the lock, only a page of this machine reaches the stored credentials:
/// a loopback `Host` (a DNS-rebinding page sends its own name), no `Sec-Fetch-Site:
/// cross-site`, and no `Forwarded` / `X-Forwarded-For` (a reverse proxy on the same host would
/// relay the network to a loopback bind). A missing `Host` is not a browser (in-process tests).
pub(crate) async fn local_only(request: Request, next: Next) -> Response {
    if !from_this_machine(request.headers()) {
        return ApiError::new(StatusCode::FORBIDDEN, "Forbidden").into_response();
    }
    next.run(request).await
}

fn from_this_machine(headers: &HeaderMap) -> bool {
    let host_ok = headers
        .get(header::HOST)
        .is_none_or(|h| h.to_str().is_ok_and(is_loopback_host));
    let cross_site = headers
        .get("sec-fetch-site")
        .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"cross-site"));
    let proxied =
        headers.contains_key(header::FORWARDED) || headers.contains_key("x-forwarded-for");
    host_ok && !cross_site && !proxied
}

fn store(state: &Shared) -> Result<&Store, ApiError> {
    state
        .store()
        .ok_or_else(|| ApiError::not_found("Not found"))
}

/// A body that may carry a secret: the raw bytes are wiped once parsed.
async fn read_body(body: Body) -> Result<Value, ApiError> {
    let bytes = axum::body::to_bytes(body, LOGIN_BODY_LIMIT)
        .await
        .map_err(|_| ApiError::bad_request("Invalid body"))?;
    let value = json_body(Ok(bytes.clone()));
    if let Ok(mut raw) = bytes.try_into_mut() {
        raw.as_mut().zeroize();
    }
    value
}

/// Takes `secret` out of the body, to be wiped once dropped.
fn take_secret(body: &mut Value) -> Result<Zeroizing<String>, ApiError> {
    let secret = match body.get_mut("secret").map(Value::take) {
        Some(Value::String(s)) => Zeroizing::new(s),
        _ => Zeroizing::new(String::new()),
    };
    if secret.is_empty() {
        return Err(ApiError::bad_request("Body must include string \"secret\""));
    }
    Ok(secret)
}

fn email(body: &Value) -> Option<String> {
    body["email"]
        .as_str()
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(str::to_string)
}

/// 1–100 characters, no control characters.
fn valid_name(value: &Value) -> Result<String, ApiError> {
    let name = value.as_str().unwrap_or("").trim();
    if (1..=MAX_NAME).contains(&name.chars().count()) && !name.chars().any(char::is_control) {
        Ok(name.to_string())
    } else {
        Err(ApiError::bad_request(&format!(
            "\"name\" must have 1 to {MAX_NAME} characters"
        )))
    }
}

/// `[{ id, name, origin, account, status, api }]`, each remote with a credential probed first.
async fn list(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    let mut probes = tokio::task::JoinSet::new();
    for row in rows(store)? {
        let Some(token) = row.token else { continue };
        let client = state.remotes.client(&row.origin)?;
        probes.spawn(async move {
            let probe = probe(&client, &token).await;
            (row.id, token, probe)
        });
    }
    while let Some(done) = probes.join_next().await {
        if let Ok((id, token, probe)) = done {
            save_probe(store, &id, &token, &probe);
        }
    }
    let items: Vec<Value> = rows(store)?.iter().map(Row::item).collect();
    Ok(Json(json!(items)))
}

/// `POST /api/remotes` `{ url, name?, email?, secret }`: checks the remote's `/health`, signs in
/// as a device, stores the credential. 201 with the new remote.
async fn add(State(state): State<Shared>, request: Request) -> Result<Response, Refusal> {
    let store = store(&state)?;
    let mut body = read_body(request.into_body()).await?;
    let secret = take_secret(&mut body)?;
    let url = body["url"].as_str().unwrap_or_default();
    let origin = parse_origin(url).map_err(|e| ApiError::bad_request(&e))?;
    let name = match &body["name"] {
        Value::Null => Url::parse(&origin)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| origin.clone()),
        name => valid_name(name)?,
    };
    let email = email(&body);
    let taken = || ApiError::new(StatusCode::CONFLICT, "This server is already in the list");
    let known = store
        .conn()
        .query_row("SELECT 1 FROM remote WHERE origin = ?1", [&origin], |_| {
            Ok(())
        })
        .optional()
        .map_err(db_error)?;
    if known.is_some() {
        return Err(taken().into());
    }
    let client = state.remotes.client(&origin)?;
    let kind = sign_in_kind(&client).await?;
    let token = login(&client, &kind, email.as_deref(), &secret).await?;
    drop(secret);
    let account = email.filter(|_| kind == "email-password");
    let inserted = {
        let conn = store.conn();
        new_id(&conn, &name).and_then(|id| {
            conn.execute(
                "INSERT INTO remote (id, name, origin, account, token, api, status, checked_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'online', ?7)",
                params![id, name, origin, account, token, REMOTE_API, unix_now()],
            )
            .map(|_| id)
        })
    };
    let id = match inserted {
        Ok(id) => id,
        Err(error) => {
            // Added twice at once: this credential is not kept, so it goes.
            logout(&client, &token).await;
            return Err(match error {
                rusqlite::Error::SqliteFailure(e, _)
                    if e.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    taken()
                }
                other => db_error(other),
            }
            .into());
        }
    };
    let added = row(store, &id)?;
    refresh(&state, store, &added).await?;
    Ok((StatusCode::CREATED, Json(row(store, &id)?.item())).into_response())
}

/// `POST /api/remotes/{id}/sign-in` `{ email?, secret }`: a new credential (after `signed-out`);
/// the one it replaces is signed out of the remote.
async fn sign_in(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    request: Request,
) -> Result<Json<Value>, Refusal> {
    let store = store(&state)?;
    let current = row(store, &id)?;
    let mut body = read_body(request.into_body()).await?;
    let secret = take_secret(&mut body)?;
    let email = email(&body).or(current.account.clone());
    let client = state.remotes.client(&current.origin)?;
    let kind = sign_in_kind(&client).await?;
    let token = login(&client, &kind, email.as_deref(), &secret).await?;
    drop(secret);
    let account = email.filter(|_| kind == "email-password");
    let updated = store.conn().execute(
        "UPDATE remote SET token = ?2, account = ?3, api = ?4, status = 'online', checked_at = ?5 \
         WHERE id = ?1",
        params![id, token, account, REMOTE_API, unix_now()],
    );
    if !matches!(updated, Ok(1)) {
        // Not stored (removed meanwhile, or a database error): this credential goes.
        logout(&client, &token).await;
        return Err(match updated {
            Err(error) => db_error(error),
            Ok(_) => ApiError::not_found("Unknown server"),
        }
        .into());
    }
    if let Some(old) = current.token.filter(|old| *old != token) {
        logout(&client, &old).await;
    }
    let signed_in = row(store, &id)?;
    refresh(&state, store, &signed_in).await?;
    Ok(Json(row(store, &id)?.item()))
}

/// `PATCH /api/remotes/{id}` `{ name }`.
async fn rename(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    request: Request,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    let body = read_body(request.into_body()).await?;
    let name = valid_name(&body["name"])?;
    let changed = store
        .conn()
        .execute(
            "UPDATE remote SET name = ?2 WHERE id = ?1",
            params![id, name],
        )
        .map_err(db_error)?;
    if changed == 0 {
        return Err(ApiError::not_found("Unknown server"));
    }
    Ok(Json(row(store, &id)?.item()))
}

/// `DELETE /api/remotes/{id}`: signs the credential out of the remote (best effort, within
/// `Limits::probe`), then forgets the remote.
async fn remove(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    let current = row(store, &id)?;
    if let Some(token) = &current.token {
        logout(&*state.remotes.client(&current.origin)?, token).await;
    }
    // Its vaults' agent access and tokens go with it (card A10): a server added again under
    // the same id, maybe another origin, never revives them.
    let vaults = {
        let mut conn = store.conn();
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute("DELETE FROM remote WHERE id = ?1", [&id])
            .map_err(db_error)?;
        // Not `LIKE`: `_` is a valid id character.
        let of_server = "substr(vault, 1, length(?1) + 1) = ?1 || '~'";
        let vaults: Vec<String> = tx
            .prepare(&format!(
                "SELECT vault FROM agent_vault WHERE {of_server} \
                 UNION SELECT vault FROM agent_token WHERE {of_server}"
            ))
            .and_then(|mut statement| {
                statement
                    .query_map([&id], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()
            })
            .map_err(db_error)?;
        tx.execute(&format!("DELETE FROM agent_vault WHERE {of_server}"), [&id])
            .map_err(db_error)?;
        tx.execute(
            &format!(
                "UPDATE agent_token SET revoked_at = ?2 WHERE {of_server} AND revoked_at IS NULL"
            ),
            params![id, unix_now()],
        )
        .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        vaults
    };
    // The command line's entries for them (a desktop's `cli@<hostname>` tokens).
    if let Some(link) = state.cli_link() {
        for vault in &vaults {
            if let Err(e) = link.disconnect(store, vault) {
                eprintln!("vault {vault}: command line entry not removed: {e}");
            }
        }
    }
    state.remotes.forget(&current.origin);
    Ok(Json(json!({ "ok": true })))
}

// --- Remote vaults (RS3) ---------------------------------------------------------------------

/// Each remote's last vault list for the local `GET /api/vaults` (PRD-045 § 6, Q1): `{ id:
/// "<server>~<vault>", name, role, roots?, server: { id, name, origin, relink, attachmentWrites
/// }, status }` (`roots`: its content roots, where the app moves items, PRD-047 Q4; `relink`: its
/// moves rewrite links, PRD-047 Q1; `attachmentWrites`: it takes relayed attachment writes,
/// ADR-026 § 8; `origin`: the SPA's
/// "Manage on <server>" link, RS5), a remote's vaults kept whatever its status. Remotes probed `STATUS_TTL` ago or more are probed again (once at a
/// time each), in parallel; the list waits `LIST_WAIT` for them at most, then answers what is
/// stored.
pub(crate) async fn vaults(state: &Shared) -> Vec<Value> {
    let Some(store) = state.store() else {
        return Vec::new();
    };
    let now = unix_now();
    let mut probes = Vec::new();
    for row in rows(store).unwrap_or_default() {
        let Some(token) = row.token else { continue };
        // Claimed first: lists read meanwhile start no second probe of this remote, so polling
        // never fills its call slots.
        let claimed = store.conn().execute(
            "UPDATE remote SET checked_at = ?2 \
             WHERE id = ?1 AND (checked_at IS NULL OR checked_at <= ?2 - ?3)",
            params![row.id, now, STATUS_TTL],
        );
        if !matches!(claimed, Ok(1)) {
            continue;
        }
        let Ok(client) = state.remotes.client(&row.origin) else {
            continue;
        };
        let state = state.clone();
        // Detached: a probe still running when the list answers stores its outcome later.
        probes.push(tokio::spawn(async move {
            let probe = probe(&client, &token).await;
            if let Some(store) = state.store() {
                save_probe(store, &row.id, &token, &probe);
            }
        }));
    }
    let _ = tokio::time::timeout(LIST_WAIT, async {
        for probe in probes {
            let _ = probe.await;
        }
    })
    .await;
    stored(store)
}

/// `vaults` as stored, with no probe.
pub(crate) fn stored(store: &Store) -> Vec<Value> {
    let mut items = Vec::new();
    for row in rows(store).unwrap_or_default() {
        let list: Vec<Value> = serde_json::from_str(&row.vaults).unwrap_or_default();
        for vault in list {
            let Some(id) = vault["id"].as_str().filter(|id| is_valid_id(id)) else {
                continue;
            };
            let mut item = json!({
                "id": format!("{}~{id}", row.id),
                "name": vault["name"],
                "role": vault["role"],
                "server": {
                    "id": row.id, "name": row.name, "origin": row.origin, "relink": row.relink,
                    "attachmentWrites": row.attachment_writes, "history": row.history,
                },
                "status": row.status,
            });
            if let Some(roots) = content_roots(&vault) {
                item["roots"] = roots;
            }
            if let Some(folder) = templates(&vault) {
                item["templates"] = folder;
            }
            items.push(item);
        }
    }
    items
}

/// `id` (`<server>~<vault>`) is in that server's last vault list (card A10: an agent switch or
/// token may name it).
pub(crate) fn listed(store: &Store, id: &str) -> bool {
    stored(store).iter().any(|vault| vault["id"] == id)
}

/// After the gate (local lock, JSON writes): a call on vault `<server>~<vault>` (`?vault=`, or
/// a `path_vault` segment) leaves for that server (`relay`), never for the local handlers.
pub(crate) async fn proxy(State(state): State<Shared>, request: Request, next: Next) -> Response {
    // An agent call's vault is its token's, never one its query names (card A10).
    if let Some(auth) = request.extensions().get::<AgentAuth>() {
        let (vault, scope) = (auth.vault.clone(), auth.scope);
        return match vault.contains('~') {
            true => relay(&state, request, &vault, None, Some(scope)).await,
            false => next.run(request).await,
        };
    }
    // The vault named in the path, with what follows it.
    let in_path =
        path_vault(request.uri().path()).map(|(vault, rest)| (vault.to_string(), rest.to_string()));
    let (vault, rest) = match in_path {
        Some((vault, rest)) => (Some(vault), Some(rest)),
        None => (requested_vault(request.uri()), None),
    };
    match vault.filter(|id| id.contains('~')) {
        Some(id) => relay(&state, request, &id, rest, None).await,
        None => next.run(request).await,
    }
}

/// `<origin><path>?<query, vault=<vault>>` with the device credential, method and body kept
/// (ADR-025 § 6). The answer's status, `KEPT` headers and body come back, nothing else; a
/// failure is a 502 (`judge`). `agent`: the scope of the local agent token that made the call
/// (an agent route, card A10), else `None` (a UI call).
async fn relay(
    state: &Shared,
    request: Request,
    local: &str,
    rest: Option<String>,
    agent: Option<Role>,
) -> Response {
    let refuse = |status, message: &str| ApiError::new(status, message).into_response();
    // As `/api/remotes*` (ADR-025 § 5); and another machine's app (its device credential)
    // never relays through this one.
    if !from_this_machine(request.headers()) || device_token(request.headers()).is_some() {
        return refuse(StatusCode::FORBIDDEN, "Forbidden");
    }
    let path = request.uri().path();
    // Agent routes only for an agent token (MCP never reaches a remote vault).
    let agent_route = path.starts_with("/api/agent/");
    if !proxied_route(path) || agent_route != agent.is_some() {
        return refuse(StatusCode::NOT_FOUND, "Not found");
    }
    // A read token's changes stop here; the remote caps the rest at the device's role.
    let read = request.method() == Method::GET || request.method() == Method::HEAD;
    if agent == Some(Role::Read) && !read {
        return refuse(StatusCode::FORBIDDEN, crate::mcp::READ_ONLY);
    }
    let attachment = path == "/api/attachments" || path.starts_with("/api/attachments/");
    let file = attachment && path != "/api/attachments";
    let events = path == "/api/events";
    let method = request.method().clone();
    // An attachment write is an upload (POST on the list), a move (PATCH) or a delete of a file.
    let attachment_write = attachment
        && !read
        && match file {
            false => method == Method::POST,
            true => method == Method::PATCH || method == Method::DELETE,
        };
    let page = path.starts_with("/api/pages/");
    // A page save (PRD-051 edit) is the one page write.
    let page_save = page && method == Method::PUT;
    let refused_method = (attachment && !read && !attachment_write)
        || (events && method != Method::GET)
        || ((page || path == "/api/pages") && !read && !page_save);
    if !RELAYED_METHODS.contains(&method) || refused_method {
        return refuse(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed");
    }
    let Some((server, vault)) = local
        .split_once('~')
        .filter(|(server, vault)| is_valid_id(server) && is_valid_id(vault))
    else {
        return refuse(StatusCode::NOT_FOUND, "Unknown vault");
    };
    let row = match store(state).and_then(|store| row(store, server)) {
        Ok(row) => row,
        Err(error) => return error.into_response(),
    };
    // ADR-026 § 8 (C2.2): only to a remote whose last probe said it takes them; an older one
    // may ignore `folder=` or have no move.
    if attachment_write && !row.attachment_writes {
        return refuse(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed");
    }
    let Some(token) = row.token.clone() else {
        return unavailable(&row, "signed-out");
    };
    if row.status == "incompatible" {
        return unavailable(&row, "incompatible");
    }
    // The path names the vault (then the query does not), else the query does.
    let upstream = match &rest {
        Some(rest) => format!("/api/vaults/{vault}/{rest}"),
        None => path.to_string(),
    };
    let mut query: Vec<String> = request
        .uri()
        .query()
        .unwrap_or_default()
        .split('&')
        .filter_map(query_pair)
        .collect();
    if rest.is_none() {
        query.push(format!("vault={vault}"));
    }
    let query = match query.is_empty() {
        true => String::new(),
        false => format!("?{}", query.join("&")),
    };
    // The URL parser resolves `.` and `..` segments (`%2e` too): a path it changes would
    // leave the allowlist.
    let Some(url) = Url::parse(&format!("{}{upstream}{query}", row.origin))
        .ok()
        .filter(|url| url.path() == upstream)
    else {
        return refuse(StatusCode::BAD_REQUEST, "Invalid path");
    };
    if events {
        let session = request.extensions().get::<SoloSession>().cloned();
        return stream(state, &row, token, url, local, session).await;
    }
    if attachment_write && !file {
        return upload(state, &row, &token, url, request).await;
    }
    // The type an attachment file's name promises (`None`: no allowed extension).
    let promised = path.rsplit('/').next().and_then(type_of_name);
    let workspace = agent.filter(|_| path == "/api/agent/workspace");
    let (parts, body) = request.into_parts();
    let head = parts.method == Method::HEAD;
    // A page save's JSON is larger than any other; the remote enforces the text cap.
    let limit = if page_save {
        pages::BODY_LIMIT
    } else {
        BODY_LIMIT
    };
    let Ok(body) = axum::body::to_bytes(body, limit).await else {
        return refuse(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large");
    };
    let client = match state.remotes.client(&row.origin) {
        Ok(client) => client,
        Err(error) => return error.into_response(),
    };
    let outcome = client
        .relay(parts.method, url, &token, &parts.headers, body)
        .await;
    let refused = settle(state, &row, &token, &outcome);
    match (outcome, refused) {
        // A file is what its name promises and its first bytes show, as the local serve checks
        // (ADR-026 § 3), never what the remote says it is.
        (Ok(mut answer), None) if file && read && answer.status == 200 => {
            match promised.filter(|mime| head || sniff(&answer.body) == Some(*mime)) {
                Some(mime) => {
                    answer
                        .headers
                        .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
                    relayed(answer, true)
                }
                None => unavailable(&row, "bad-attachment"),
            }
        }
        // A page runs script: its headers are this binary's, never the remote's (H13a).
        (Ok(answer), None) if page && read && answer.status == 200 => {
            if answer.body.len() as u64 > pages::MAX_PAGE {
                return pages::too_large().into_response();
            }
            let mut response = relayed(answer, false);
            response.headers_mut().remove(header::CONTENT_DISPOSITION);
            for (name, value) in pages::HEADERS {
                response
                    .headers_mut()
                    .insert(name, HeaderValue::from_static(value));
            }
            if let Some((name, value)) = pages::framed_by_app(&parts.headers) {
                response.headers_mut().insert(name, value);
            }
            response
        }
        (Ok(answer), None) if answer.status == 200 && workspace.is_some() => {
            relayed(local_workspace(answer, local, workspace), false)
        }
        // A move's or a delete's answer is JSON, not the file.
        (Ok(answer), None) => relayed(answer, file && read),
        (_, reason) => unavailable(&row, reason.unwrap_or("offline")),
    }
}

/// A relayed `GET /api/agent/workspace` as the local token sees it (card A10): the local id
/// (`agent login` checks it), its scope capped at `scope`, no MCP (never relayed).
fn local_workspace(mut answer: Answer, local: &str, scope: Option<Role>) -> Answer {
    let mut value = answer.json();
    if let Some(map) = value.as_object_mut() {
        map.insert("id".into(), local.into());
        map.insert("slug".into(), local.into());
        map.insert("mcpEnabled".into(), false.into());
        if scope == Some(Role::Read) {
            map.insert("scope".into(), json!(Role::Read));
        }
        answer.body = value.to_string().into_bytes();
    }
    answer
}

/// `POST /api/attachments` on a remote vault (ADR-026 § 8): the raw file streamed to the remote
/// (`Client::upload`), refused here first as the local upload would refuse it (another type,
/// a `Content-Length` over 25 MiB). The remote's answer (201, 400, 404, 409, 413, 415, 503,
/// 507…) comes back as any relayed call's.
async fn upload(state: &Shared, row: &Row, token: &str, url: Url, request: Request) -> Response {
    let headers = request.headers();
    if !content_type_is(headers, "application/octet-stream") {
        let message = "Content-Type must be application/octet-stream";
        return ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, message).into_response();
    }
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if length.is_some_and(|length| length > MAX_UPLOAD) {
        return Cut::TooLarge.response();
    }
    let client = match state.remotes.client(&row.origin) {
        Ok(client) => client,
        Err(error) => return error.into_response(),
    };
    let outcome = match client.upload(url, token, request.into_body()).await {
        Ok(outcome) => outcome,
        Err(cut) => return cut.response(),
    };
    match (settle(state, row, token, &outcome), outcome) {
        (None, Ok(answer)) => relayed(answer, false),
        (reason, _) => unavailable(row, reason.unwrap_or("offline")),
    }
}

/// Stores what `outcome` says of the remote (`judge`) and answers the 502's reason, if any.
fn settle(
    state: &Shared,
    row: &Row,
    token: &str,
    outcome: &Result<Answer, Failure>,
) -> Option<&'static str> {
    let (status, refused) = judge(outcome);
    if let (Some(status), Some(store)) = (status, state.store()) {
        if status != row.status {
            set_status(store, &row.id, token, status);
        }
    }
    refused
}

/// `GET /api/events` on remote vault `local` (RS4, ADR-025 § 6): the remote's event stream
/// at `url`, relayed by `pump` while it lasts, at most `Limits::streams` at once per remote,
/// and not while `Backoff` waits (503 then: the app retries later). An answer that is not an
/// event stream comes back as a plain call's would (a 401 `signed-out`, no connection
/// `offline`).
async fn stream(
    state: &Shared,
    row: &Row,
    token: String,
    url: Url,
    local: &str,
    session: Option<SoloSession>,
) -> Response {
    let client = match state.remotes.client(&row.origin) {
        Ok(client) => client,
        Err(error) => return error.into_response(),
    };
    let wait = client.backoff().wait(Instant::now());
    if let Some(wait) = wait {
        let message = format!("{} keeps ending its live stream: try again later", row.name);
        let mut response = ApiError::new(StatusCode::SERVICE_UNAVAILABLE, &message).into_response();
        let seconds = wait.as_secs() + 1;
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, seconds.into());
        return response;
    }
    let Ok(permit) = client.streams.clone().try_acquire_owned() else {
        let message = format!("Too many live streams to {}: try again later", row.name);
        return ApiError::new(StatusCode::SERVICE_UNAVAILABLE, &message).into_response();
    };
    let outcome = match client.events(url, &token).await {
        Ok(upstream) if upstream.status() == StatusCode::OK && event_stream(&upstream) => {
            if let (true, Some(store)) = (row.status != "online", state.store()) {
                set_status(store, &row.id, &token, "online");
            }
            let (events, received) = mpsc::channel(16);
            let (local, state) = (local.to_string(), state.clone());
            tokio::spawn(pump(
                upstream, events, local, client, state, session, permit,
            ));
            return Sse::new(ReceiverStream::new(received).map(Ok::<_, Infallible>))
                .keep_alive(KeepAlive::default())
                .into_response();
        }
        Ok(other) => tokio::time::timeout(client.limits.call, client.read(other))
            .await
            .unwrap_or(Err(Failure::Timeout)),
        Err(failure) => Err(failure),
    };
    match (settle(state, row, &token, &outcome), outcome) {
        (None, Ok(answer)) => relayed(answer, false),
        (reason, _) => unavailable(row, reason.unwrap_or("offline")),
    }
}

fn event_stream(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.trim_start()
                .to_ascii_lowercase()
                .starts_with("text/event-stream")
        })
}

/// Sends `upstream`'s events to `events` as `local_event`s until the remote ends the stream
/// (a device revoked there ends it), sends nothing for `Limits::event_idle`, or sends an event
/// over `Limits::event_size`; until the app goes away (or stops reading for
/// `Limits::event_idle`), the remote is removed, or this instance's session ends. Ending drops
/// `events`, which closes the app's stream, and the stream slot (`_permit`); an end the remote
/// caused feeds its `Backoff`.
async fn pump(
    mut upstream: reqwest::Response,
    events: mpsc::Sender<Event>,
    local: String,
    client: Arc<Client>,
    state: Shared,
    session: Option<SoloSession>,
    _permit: OwnedSemaphorePermit,
) {
    let limits = client.limits;
    let started = Instant::now();
    let mut ticks = std::pin::pin!(ticks(&state));
    let mut blocks = Blocks::new(limits.event_size);
    let mut deadline = started + limits.event_idle;
    let by_remote = 'pump: loop {
        let chunk = tokio::select! {
            _ = events.closed() => break false,
            _ = client.gone.cancelled() => break false,
            _ = session_ended(&mut ticks, &state, session.as_ref()) => break false,
            read = tokio::time::timeout_at(deadline, upstream.chunk()) => match read {
                Ok(Ok(Some(chunk))) => chunk,
                _ => break true,
            },
        };
        deadline = Instant::now() + limits.event_idle;
        let Some(done) = blocks.push(&chunk) else {
            break true;
        };
        for block in done {
            let event = local_event(&block, &local)
                .and_then(|value| Event::default().json_data(value).ok());
            let Some(event) = event else { continue };
            // An app that stops reading is let go like a silent remote; the other ends still
            // count meanwhile.
            tokio::select! {
                sent = events.send(event) => if sent.is_err() { break 'pump false },
                _ = tokio::time::sleep_until(deadline) => break 'pump false,
                _ = client.gone.cancelled() => break 'pump false,
                _ = session_ended(&mut ticks, &state, session.as_ref()) => break 'pump false,
            }
        }
    };
    if by_remote {
        client.backoff().ended(started.elapsed(), Instant::now());
    }
}

/// Resolves once the local session that opened a stream has ended (`delivery`), on one of the
/// `ticks`.
async fn session_ended<T>(
    ticks: &mut (impl Stream<Item = Option<T>> + Unpin),
    state: &Shared,
    session: Option<&SoloSession>,
) {
    while let Some(tick) = ticks.next().await {
        // `None`: a session ended somewhere. Is it this one?
        if tick.is_none() && matches!(delivery(state, None, session, None), Delivery::End) {
            return;
        }
    }
    std::future::pending().await
}

/// Cuts a remote's event stream into its events (blocks ending with a blank line). Each byte
/// is searched for a blank line once, however small the remote's chunks.
struct Blocks {
    pending: Vec<u8>,
    /// `pending[..searched]` holds no blank line.
    searched: usize,
    limit: usize,
}

impl Blocks {
    fn new(limit: usize) -> Self {
        Self {
            pending: Vec::new(),
            searched: 0,
            limit,
        }
    }

    /// The events `chunk` completes, or `None` once one is over `limit` bytes.
    fn push(&mut self, chunk: &[u8]) -> Option<Vec<Vec<u8>>> {
        // FluffMind ends lines with `\n`; a stray `\r` is dropped (JSON escapes its own).
        self.pending.extend(chunk.iter().filter(|b| **b != b'\r'));
        let mut done = Vec::new();
        let mut start = 0;
        // A blank line may straddle the last search's end.
        let mut from = self.searched.saturating_sub(1);
        while let Some(at) = self.pending[from..].windows(2).position(|w| w == b"\n\n") {
            let end = from + at;
            if end - start > self.limit {
                return None;
            }
            done.push(self.pending[start..end].to_vec());
            start = end + 2;
            from = start;
        }
        self.pending.drain(..start);
        self.searched = self.pending.len();
        (self.pending.len() <= self.limit).then_some(done)
    }
}

/// One event of the remote's stream (its `data:` lines, a JSON object) with `workspaceId` set
/// to the local vault id; a comment (keep-alive) or anything else is dropped.
fn local_event(block: &[u8], local: &str) -> Option<Value> {
    let text = std::str::from_utf8(block).ok()?;
    let data: Vec<&str> = text
        .split('\n')
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|data| data.strip_prefix(' ').unwrap_or(data))
        .collect();
    let mut value: Value = serde_json::from_str(&data.join("\n")).ok()?;
    value
        .as_object_mut()?
        .insert("workspaceId".into(), local.into());
    Some(value)
}

/// The methods the UI calls use; any other is a 405, never relayed.
const RELAYED_METHODS: [Method; 6] = [
    Method::GET,
    Method::HEAD,
    Method::POST,
    Method::PUT,
    Method::PATCH,
    Method::DELETE,
];

/// One query pair as it goes out, if it may (ADR-025 § 6, validated segments): a key that
/// decodes to letters and `_` only, never `vault` (the relay sets it); the value as given.
fn query_pair(pair: &str) -> Option<String> {
    let (key, value) = match pair.split_once('=') {
        Some((key, value)) => (key, Some(value)),
        None => (pair, None),
    };
    let mut decoded = Vec::new();
    let mut bytes = key.bytes();
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'%' => {
                let hex = [bytes.next()?, bytes.next()?];
                u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
            }
            byte => byte,
        });
    }
    let plain = !decoded.is_empty()
        && decoded
            .iter()
            .all(|b| b.is_ascii_alphabetic() || *b == b'_')
        && !decoded.eq_ignore_ascii_case(b"vault");
    let key = String::from_utf8(decoded).ok().filter(|_| plain)?;
    Some(match value {
        Some(value) => format!("{key}={value}"),
        None => key,
    })
}

/// What a relayed call's outcome says: the status to store (`None` when it tells nothing of
/// the remote being up: too slow, a too-large answer, a redirect) and, if it failed, the 502's
/// reason. A remote 401 is `signed-out` (never a 401 here: the SPA would show the local lock);
/// no connection or a 502–504 `offline` (ADR-025 § 7).
fn judge(outcome: &Result<Answer, Failure>) -> (Option<&'static str>, Option<&'static str>) {
    match outcome {
        Ok(answer) if answer.status == 401 => (Some("signed-out"), Some("signed-out")),
        Ok(answer) if (502..=504).contains(&answer.status) => (Some("offline"), Some("offline")),
        Ok(_) => (Some("online"), None),
        Err(Failure::Offline) => (Some("offline"), Some("offline")),
        Err(Failure::Timeout) => (None, Some("timeout")),
        Err(Failure::TooLarge) => (None, Some("too-large")),
        Err(Failure::Redirect(_)) => (None, Some("redirect")),
    }
}

/// A remote's answer as the app gets it. Another server's bytes on this origin: this binary's
/// own headers say they never run as a page nor get sniffed (an attachment file's are those of
/// a local one, ADR-026 § 8).
fn relayed(answer: Answer, file: bool) -> Response {
    let safe = if file {
        crate::attachments::safe_headers(answer.content_type()).to_vec()
    } else {
        vec![
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox",
            ),
        ]
    };
    let mut response = Response::new(Body::from(answer.body));
    *response.status_mut() = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::BAD_GATEWAY);
    *response.headers_mut() = answer.headers;
    for (name, value) in safe {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    response
}

/// 502 `{ error, reason, server: { id, name } }`: never a 401 (the SPA would show the local
/// lock).
fn unavailable(row: &Row, reason: &str) -> Response {
    let name = &row.name;
    let error = match reason {
        "signed-out" => format!("Signed out of {name}: sign in to it again"),
        "incompatible" => format!("{name} runs a FluffMind with another API version"),
        "timeout" => format!("{name} did not answer in time"),
        "too-large" => format!("{name} sent an answer over 32 MiB"),
        "bad-attachment" => {
            format!("{name} sent an attachment whose content does not match its type")
        }
        "redirect" => format!(
            "{name} answers with a redirect: a sign-in proxy (SSO) in front of FluffMind is not supported"
        ),
        _ => format!("{name} is offline or cannot be reached"),
    };
    let body = json!({
        "error": error,
        "reason": reason,
        "server": { "id": row.id, "name": name },
    });
    (StatusCode::BAD_GATEWAY, Json(body)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn only_https_or_a_loopback_ip_origin_is_accepted() {
        for refused in [
            "http://example.org",
            "http://localhost:8788",
            "https://localhost",
            "http://LOCALHOST.:1",
            "http://192.168.1.2",
            "http://[::ffff:127.0.0.1]:1",
            "https://u:p@host.example",
            "https://u@host.example",
            "https://host.example/path",
            "https://host.example/?q=1",
            "https://host.example/#f",
            "ftp://host.example",
            "file:///etc/passwd",
            "host.example",
            "",
        ] {
            assert!(parse_origin(refused).is_err(), "{refused}");
        }
        for (accepted, origin) in [
            ("http://127.0.0.1:8788", "http://127.0.0.1:8788"),
            ("http://127.0.0.2:1", "http://127.0.0.2:1"),
            ("http://[::1]:1", "http://[::1]:1"),
            ("https://Notes.Example.org/", "https://notes.example.org"),
            ("https://notes.example.org:443", "https://notes.example.org"),
            (" https://192.168.1.2:8788 ", "https://192.168.1.2:8788"),
        ] {
            assert_eq!(parse_origin(accepted).as_deref(), Ok(origin), "{accepted}");
        }
    }

    /// The relayed routes are a contract (ADR-025 § 8): each one a device credential opens on
    /// the remote, nothing else.
    #[test]
    fn only_the_ui_vault_routes_are_relayed() {
        use crate::server::{device_route, need};
        for path in [
            "/api/notes",
            "/api/notes/a/b",
            "/api/folders",
            "/api/folders/a",
            "/api/graph",
            "/api/search",
            "/api/daily-template",
            "/api/sync-status",
            "/api/sync/snapshot",
            "/api/attachments",
            "/api/attachments/img/a.png",
            "/api/vaults/notes/prefs/pins",
            "/api/vaults/notes/templates/files",
            "/api/vaults/notes/templates/files/templates/a.md",
            "/api/events",
            // Card A10: for a local agent token of a remote vault.
            "/api/agent/workspace",
            "/api/agent/notes/a/b",
        ] {
            assert!(proxied_route(path), "{path}");
            for method in [Method::GET, Method::PUT] {
                assert!(device_route(&need(&method, path), path), "{method} {path}");
            }
        }
        for path in [
            "/api/vaults",
            "/api/session",
            "/api/remotes",
            "/api/notesx",
            "/api/mcp",
            "/api/agent/vaults",
            "/api/vaults/notes/agent",
            "/api/vaults/notes/templates",
            "/api/vaults/notes/templates/filesx",
            "/api/admin/vaults",
            "/api/lock",
            "/core/v1/vaults/notes/notes",
            "/logout",
            "/",
        ] {
            assert!(!proxied_route(path), "{path}");
        }
        // MCP and Settings → Agents' list never open to a device credential.
        for path in ["/api/mcp", "/api/agent/vaults"] {
            assert!(!device_route(&need(&Method::GET, path), path), "{path}");
        }
    }

    #[test]
    fn ids_follow_the_vault_id_rules_and_never_collide() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("CREATE TABLE remote (id TEXT PRIMARY KEY, origin TEXT)", [])
            .unwrap();
        for (name, id) in [
            ("Dedibox", "dedibox"),
            ("notes.example.org", "notes.example.org"),
            ("[::1]", "1"),
            ("Mon serveur à la maison", "mon-serveur---la-maison"),
            ("..", "server"),
            ("~", "server"),
        ] {
            assert_eq!(new_id(&conn, name).unwrap(), id, "{name}");
        }
        conn.execute(
            "INSERT INTO remote (id) VALUES ('dedibox'), ('dedibox-2')",
            [],
        )
        .unwrap();
        assert_eq!(new_id(&conn, "Dedibox").unwrap(), "dedibox-3");
    }

    fn quick() -> Limits {
        Limits {
            connect: Duration::from_millis(500),
            call: Duration::from_millis(300),
            login: Duration::from_millis(300),
            probe: Duration::from_millis(300),
            response: 1024,
            in_flight: 8,
            ..LIMITS
        }
    }

    /// The upstream body of an upload ends cleanly only once the app's whole body went in: a
    /// sender gone without it (a cut, a timeout, the app away) ends it with an error, so the
    /// remote's upload fails and keeps no short file.
    #[tokio::test]
    async fn an_upload_body_ends_cleanly_only_when_complete() {
        for complete in [false, true] {
            let (chunks, received) = mpsc::channel(1);
            let completed = Arc::new(AtomicBool::new(false));
            let body = upload_body(received, completed.clone());
            chunks.send(Ok(Bytes::from_static(b"part"))).await.unwrap();
            completed.store(complete, Ordering::Release);
            drop(chunks);
            let items: Vec<_> = body.collect().await;
            assert!(matches!(items[0], Ok(ref b) if b == "part"), "{complete}");
            assert_eq!(items.len(), if complete { 1 } else { 2 }, "{complete}");
            assert_eq!(items.last().unwrap().is_err(), !complete, "{complete}");
        }
    }

    /// A relayed upload has no total deadline but ends once nothing moves for `upload_idle`
    /// (C2.3): a 408 when the app stops sending, a timeout when the remote stops answering.
    #[tokio::test]
    async fn a_relayed_upload_ends_once_idle() {
        let limits = Limits {
            upload_idle: Duration::from_millis(300),
            ..quick()
        };
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        // A remote that reads the whole body, then answers.
        let reading = serve(Router::new().fallback(|request: Request| async move {
            let body = axum::body::to_bytes(request.into_body(), usize::MAX).await;
            (
                StatusCode::CREATED,
                format!("{}", body.map_or(0, |b| b.len())),
            )
        }))
        .await;
        let client = Client::new(&reading, limits).unwrap();
        let url = Url::parse(&format!("{reading}/api/attachments")).unwrap();
        // Slow but steady (a chunk every 200 ms, 1 s in all): never idle, so never cut.
        let steady = tokio_stream::iter(0..5)
            .throttle(Duration::from_millis(200))
            .map(|_| Ok::<_, Infallible>(Bytes::from_static(png)));
        let answer = client
            .upload(url.clone(), "fm_device_x", Body::from_stream(steady))
            .await
            .unwrap()
            .unwrap();
        assert_eq!((answer.status, answer.body), (201, b"80".to_vec()));
        // The app sends a first chunk, then nothing.
        let stalled = tokio_stream::iter([Ok::<_, Infallible>(Bytes::from_static(png))])
            .chain(tokio_stream::pending());
        let ended = client
            .upload(url, "fm_device_x", Body::from_stream(stalled))
            .await;
        assert_eq!(ended.err(), Some(Cut::Stalled));

        // A remote that never answers.
        let silent = serve(Router::new().fallback(std::future::pending::<()>)).await;
        let client = Client::new(&silent, limits).unwrap();
        let url = Url::parse(&format!("{silent}/api/attachments")).unwrap();
        let ended = client
            .upload(url, "fm_device_x", Body::from(&png[..]))
            .await;
        assert!(matches!(ended, Ok(Err(Failure::Timeout))));
    }

    /// A remote that keeps its stream open but sends nothing, not even a keep-alive, is let go.
    #[tokio::test]
    async fn an_idle_stream_closes() {
        let silent = serve(Router::new().fallback(|| async {
            let body = Body::from_stream(tokio_stream::pending::<Result<Bytes, Infallible>>());
            ([(header::CONTENT_TYPE, "text/event-stream")], body)
        }))
        .await;
        let (client, mut received) = pumped(&silent, 16).await;
        let ended = tokio::time::timeout(Duration::from_secs(2), received.recv()).await;
        assert!(matches!(ended, Ok(None)), "still open");
        assert_eq!(client.streams.available_permits(), client.limits.streams);
        // The remote's silence ended it: the next stream waits.
        assert!(client.backoff().wait(Instant::now()).is_some());
    }

    /// A pump of `origin`'s `/api/events` to a channel of `capacity` (idle after 300 ms).
    async fn pumped(origin: &str, capacity: usize) -> (Arc<Client>, mpsc::Receiver<Event>) {
        let limits = Limits {
            event_idle: Duration::from_millis(300),
            ..quick()
        };
        let client = Arc::new(Client::new(origin, limits).unwrap());
        let url = Url::parse(&format!("{origin}/api/events")).unwrap();
        let upstream = client.events(url, "fm_device_x").await.unwrap();
        let state = crate::server::state(Default::default()).unwrap();
        let permit = client.streams.clone().try_acquire_owned().unwrap();
        let (events, received) = mpsc::channel(capacity);
        let local = "fake~notes".to_string();
        let pump = pump(upstream, events, local, client.clone(), state, None, permit);
        tokio::spawn(pump);
        (client, received)
    }

    /// An app that stops reading frees its slot once idle, though the remote keeps talking; a
    /// removed remote's streams end at once.
    #[tokio::test]
    async fn a_stream_nobody_reads_or_of_a_removed_remote_ends() {
        let chatty = serve(Router::new().fallback(|| async {
            let event = "data: {\"type\":\"vault-invalidate\",\"reason\":\"index\"}\n\n";
            let first = tokio_stream::iter([Ok::<_, Infallible>(Bytes::from(event.repeat(3)))]);
            let ticks = tokio::time::interval(Duration::from_millis(50));
            let alive = tokio_stream::wrappers::IntervalStream::new(ticks)
                .map(|_| Ok::<_, Infallible>(Bytes::from_static(b": alive\n\n")));
            let body = Body::from_stream(first.chain(alive));
            ([(header::CONTENT_TYPE, "text/event-stream")], body)
        }))
        .await;
        let (client, received) = pumped(&chatty, 1).await;
        let started = std::time::Instant::now();
        while client.streams.available_permits() < client.limits.streams {
            assert!(started.elapsed() < Duration::from_secs(2), "still open");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        drop(received);
        // This side let it go: no backoff.
        assert_eq!(client.backoff().wait(Instant::now()), None);

        let (client, mut received) = pumped(&chatty, 16).await;
        assert!(received.recv().await.is_some());
        client.gone.cancel();
        let mut ended = false;
        for _ in 0..4 {
            match tokio::time::timeout(Duration::from_millis(200), received.recv()).await {
                Ok(None) => {
                    ended = true;
                    break;
                }
                Ok(Some(_)) => continue,
                Err(_) => break,
            }
        }
        assert!(ended, "still open");
    }

    /// However the remote cuts its chunks (one byte at a time included), each byte is searched
    /// once and the events come out whole.
    #[test]
    fn events_are_cut_out_of_any_chunks_in_linear_time() {
        let stream = b"data: {\"a\":1}\r\n\r\n: keep\n\ndata: {\"b\":2}\n\n";
        let mut blocks = Blocks::new(64);
        let mut events = Vec::new();
        for byte in stream {
            events.extend(blocks.push(&[*byte]).unwrap());
        }
        let expected: Vec<&[u8]> = vec![b"data: {\"a\":1}", b": keep", b"data: {\"b\":2}"];
        assert_eq!(events, expected);
        let mut whole = Blocks::new(64);
        assert_eq!(whole.push(stream).unwrap(), expected);

        // Over the limit, whole or still pending.
        assert!(Blocks::new(8).push(b"data: 123456789\n\n").is_none());
        let mut long = Blocks::new(8);
        assert!(long.push(b"data: 12").is_some());
        assert!(long.push(b"3").is_none());

        // 64 KiB one byte at a time, then 32 768 empty events in one chunk: linear, not
        // quadratic (that would take seconds here).
        let started = std::time::Instant::now();
        let mut slow = Blocks::new(64 * 1024);
        for _ in 0..64 * 1024 {
            assert!(slow.push(b"x").unwrap().is_empty());
        }
        let mut many = Blocks::new(64 * 1024);
        assert_eq!(
            many.push(&b"\n\n".repeat(32 * 1024)).unwrap().len(),
            32 * 1024
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn streams_the_remote_ends_early_wait_longer_each_time() {
        let now = Instant::now();
        let mut backoff = Backoff::default();
        assert_eq!(backoff.wait(now), None);
        let mut waits = Vec::new();
        for _ in 0..6 {
            backoff.ended(Duration::from_secs(1), now);
            waits.push(backoff.wait(now).unwrap().as_secs());
        }
        assert_eq!(waits, [2, 4, 8, 16, 30, 30]);
        assert_eq!(backoff.wait(now + Duration::from_secs(30)), None);
        // A stream that lasted starts it over.
        backoff.ended(SHORT_STREAM, now);
        assert_eq!(backoff.wait(now), None);
        backoff.ended(Duration::ZERO, now);
        assert_eq!(backoff.wait(now), Some(STREAM_RETRY));
    }

    #[test]
    fn a_relayed_event_names_the_local_vault() {
        let event = local_event(
            b"data: {\"type\":\"vault-invalidate\",\"workspaceId\":\"notes\",\n\
              data: \"reason\":\"note-write\",\"noteId\":\"a\"}",
            "dedibox~notes",
        );
        assert_eq!(
            event,
            Some(
                json!({ "type": "vault-invalidate", "workspaceId": "dedibox~notes",
                         "reason": "note-write", "noteId": "a" })
            )
        );
        for dropped in [
            &b":"[..],
            b"data: not json",
            b"data: [1]",
            b"event: x",
            b"data: \xff",
        ] {
            assert!(local_event(dropped, "dedibox~notes").is_none());
        }
    }

    /// Serves `app` on a loopback port; the task ends with the test's runtime.
    async fn serve(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        origin
    }

    fn health() -> Json<Value> {
        Json(json!({ "ok": true, "app": "fluffmind", "api": REMOTE_API, "signIn": "password" }))
    }

    #[tokio::test]
    async fn a_redirect_is_never_followed() {
        let hits = Arc::new(AtomicUsize::new(0));
        let counted = hits.clone();
        let elsewhere = serve(Router::new().fallback(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            async { health() }
        }))
        .await;
        let to = format!("{elsewhere}/health");
        let remote = serve(Router::new().fallback(move || {
            let to = to.clone();
            async move { axum::response::Redirect::to(&to) }
        }))
        .await;
        let client = Client::new(&remote, quick()).unwrap();
        let answer = client.call(Method::GET, "/health", None, None, quick().call);
        assert_eq!(
            answer.await.err(),
            Some(Failure::Redirect("127.0.0.1".into()))
        );
        let refusal = sign_in_kind(&client).await.unwrap_err();
        assert_eq!(refusal.body["reason"], "sso");
        assert_eq!(probe(&client, "fm_device_x").await, Probe::Offline);
        assert_eq!(
            hits.load(Ordering::SeqCst),
            0,
            "the other host got a request"
        );
    }

    #[tokio::test]
    async fn a_slow_or_oversized_answer_is_cut() {
        let slow = serve(Router::new().fallback(|| async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            health()
        }))
        .await;
        let client = Client::new(&slow, quick()).unwrap();
        let started = std::time::Instant::now();
        let call = client.call(Method::GET, "/health", None, None, quick().call);
        assert_eq!(call.await.err(), Some(Failure::Timeout));
        assert_eq!(probe(&client, "fm_device_x").await, Probe::Offline);
        assert!(started.elapsed() < Duration::from_secs(3));

        // Announced (`Content-Length`) or streamed, more than `Limits::response` is cut.
        let big = serve(
            Router::new()
                .route("/health", get(|| async { "x".repeat(2048) }))
                .route(
                    "/api/vaults",
                    get(|| async {
                        let chunks = (0..8).map(|_| Ok::<_, std::io::Error>(vec![b' '; 512]));
                        Body::from_stream(tokio_stream::iter(chunks))
                    }),
                ),
        )
        .await;
        let client = Client::new(&big, quick()).unwrap();
        for path in ["/health", "/api/vaults"] {
            let call = client.call(Method::GET, path, None, None, quick().call);
            assert_eq!(call.await.err(), Some(Failure::TooLarge), "{path}");
        }
    }

    /// One deadline for the wait for a call slot and the call: a call that waited for its slot
    /// does not get a whole timeout again.
    #[tokio::test]
    async fn the_wait_for_a_slot_counts_in_the_timeout() {
        let slow = serve(Router::new().fallback(|| async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            health()
        }))
        .await;
        let limits = Limits {
            call: Duration::from_millis(450),
            in_flight: 1,
            ..quick()
        };
        let client = Client::new(&slow, limits).unwrap();
        let (first, second) = tokio::join!(
            client.call(Method::GET, "/health", None, None, limits.call),
            client.call(Method::GET, "/health", None, None, limits.call),
        );
        let mut outcomes = [first.map(|a| a.status), second.map(|a| a.status)];
        outcomes.sort_by_key(|o| o.is_err());
        assert_eq!(outcomes, [Ok(200), Err(Failure::Timeout)]);
    }

    #[test]
    fn only_a_remote_that_answered_or_refused_a_connection_changes_status() {
        let answer = |status| {
            Ok(Answer {
                status,
                headers: HeaderMap::new(),
                body: Vec::new(),
            })
        };
        for (outcome, judged) in [
            (answer(200), (Some("online"), None)),
            (answer(403), (Some("online"), None)),
            (answer(409), (Some("online"), None)),
            (answer(500), (Some("online"), None)),
            (answer(401), (Some("signed-out"), Some("signed-out"))),
            (answer(502), (Some("offline"), Some("offline"))),
            (answer(504), (Some("offline"), Some("offline"))),
            (Err(Failure::Offline), (Some("offline"), Some("offline"))),
            (Err(Failure::Timeout), (None, Some("timeout"))),
            (Err(Failure::TooLarge), (None, Some("too-large"))),
            (
                Err(Failure::Redirect("sso".into())),
                (None, Some("redirect")),
            ),
        ] {
            assert_eq!(judge(&outcome), judged);
        }
    }

    #[test]
    fn only_plain_query_keys_go_out_and_never_vault() {
        for (pair, out) in [
            ("q=a%20b", Some("q=a%20b")),
            ("limit=3", Some("limit=3")),
            ("recursive", Some("recursive")),
            ("expected_hash=", Some("expected_hash=")),
            ("%71=x", Some("q=x")),
            ("vault=x", None),
            ("Vault=x", None),
            ("%76ault=x", None),
            ("vault", None),
            ("q%26vault=x", None),
            ("a.b=1", None),
            ("a b=1", None),
            ("q1=x", None),
            ("=x", None),
            ("%zz=x", None),
            ("%7=x", None),
        ] {
            assert_eq!(query_pair(pair).as_deref(), out, "{pair}");
        }
    }

    #[tokio::test]
    async fn the_probe_tells_each_status_apart() {
        let remote = |api: u32, vaults: StatusCode| {
            Router::new()
                .route(
                    "/health",
                    get(move || async move { Json(json!({ "app": "fluffmind", "api": api })) }),
                )
                .route(
                    "/api/vaults",
                    get(move || async move {
                        let list = json!([
                            { "id": "notes", "name": "Notes", "role": "owner", "extra": 1 },
                            { "id": 5 },
                            { "id": "docs", "name": "Docs", "role": "read", "roots": ["foam", "notes"], "templates": "foam/t/" },
                            { "id": "odd", "name": "Odd", "role": "read", "roots": ["foam", 3], "templates": "../x" },
                            { "id": "none", "name": "None", "role": "read", "roots": [], "templates": 3 },
                        ]);
                        (vaults, Json(list))
                    }),
                )
        };
        let probe_of = |app: Router| async move {
            let client = Client::new(&serve(app).await, quick()).unwrap();
            probe(&client, "fm_device_x").await
        };
        assert_eq!(
            probe_of(remote(REMOTE_API, StatusCode::OK)).await,
            // A remote whose `/health` has no `relink`: its moves rewrite no link. A vault's
            // content roots (`roots`, PRD-047 Q4) are kept when they are a list of strings, its
            // templates folder (PRD-049 § 6) when it reads as a vault-relative folder.
            Probe::Online(
                vec![
                    json!({ "id": "notes", "name": "Notes", "role": "owner" }),
                    json!({ "id": "docs", "name": "Docs", "role": "read", "roots": ["foam", "notes"], "templates": "foam/t" }),
                    json!({ "id": "odd", "name": "Odd", "role": "read" }),
                    json!({ "id": "none", "name": "None", "role": "read" }),
                ],
                Features::default()
            )
        );
        assert_eq!(
            probe_of(remote(REMOTE_API, StatusCode::UNAUTHORIZED)).await,
            Probe::SignedOut
        );
        assert_eq!(
            probe_of(remote(REMOTE_API, StatusCode::BAD_GATEWAY)).await,
            Probe::Offline
        );
        assert_eq!(
            probe_of(remote(REMOTE_API + 1, StatusCode::OK)).await,
            Probe::Incompatible
        );
        // Nothing listens there any more.
        let gone = Client::new("http://127.0.0.1:1", quick()).unwrap();
        assert_eq!(probe(&gone, "fm_device_x").await, Probe::Offline);
    }

    #[tokio::test]
    async fn a_certificate_the_os_does_not_trust_is_refused() {
        let cert = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(cert.signing_key.serialize_der().into());
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.cert.der().clone()], key)
        .unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("https://{}", listener.local_addr().unwrap());
        let handshakes = Arc::new(AtomicUsize::new(0));
        let done = handshakes.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                if acceptor.accept(socket).await.is_ok() {
                    done.fetch_add(1, Ordering::SeqCst);
                }
            }
        });
        let client = Client::new(&origin, quick()).unwrap();
        let refusal = sign_in_kind(&client).await.unwrap_err();
        assert_eq!(refusal.body["reason"], "offline");
        assert_eq!(handshakes.load(Ordering::SeqCst), 0, "a TLS session opened");
    }
}
