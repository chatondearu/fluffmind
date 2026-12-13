//! Shared by every spike host: a mock "remote" (the sync target), a second
//! "evil" server that counts hits (exfiltration detector), the capability-gated
//! fetch, and the benchmark scenario. Throwaway code.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub const SECRET: &str = "s3cret-token";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub etag: String,
}

pub trait Backend {
    fn version(&mut self) -> Result<String, String>;
    fn list(&mut self, prefix: &str) -> Result<Vec<Entry>, String>;
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<String, String>;
    /// Tries an escape; returns what happened. "loop" must come back (host limit).
    fn probe(&mut self, kind: &str) -> String;
    /// RSS of a plugin living in another process (KiB), 0 when in-process.
    fn plugin_process_rss_kb(&self) -> u64 {
        0
    }
}

#[derive(Clone)]
pub struct Env {
    /// The only authority (host:port) a plugin is granted.
    pub allowed: String,
    pub base_url: String,
    /// Another host name for the evil server (denied by name).
    pub evil_url: String,
    /// Same host as the grant, other port (denied by port, not by name).
    pub evil_port_url: String,
    pub evil_hits: Arc<AtomicUsize>,
}

impl Env {
    pub fn config(&self, key: &str) -> Option<String> {
        match key {
            "base-url" => Some(self.base_url.clone()),
            "evil-url" => Some(self.evil_url.clone()),
            "evil-port-url" => Some(self.evil_port_url.clone()),
            _ => None,
        }
    }
    pub fn secret(&self, name: &str) -> Option<String> {
        (name == "token").then(|| SECRET.to_string())
    }
}

fn etag(bytes: &[u8]) -> String {
    // FNV-1a: enough for a spike etag.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn serve(listener: TcpListener, store: Option<Arc<Mutex<BTreeMap<String, Vec<u8>>>>>, hits: Arc<AtomicUsize>) {
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        hits.fetch_add(1, Ordering::SeqCst);
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("").to_string();
        let mut len = 0usize;
        let mut auth = String::new();
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                break;
            }
            let lower = h.to_ascii_lowercase();
            if let Some(v) = lower.strip_prefix("content-length:") {
                len = v.trim().parse().unwrap_or(0);
            }
            if lower.starts_with("authorization:") {
                auth = h["authorization:".len()..].trim().to_string();
            }
        }
        let mut body = vec![0; len];
        let _ = reader.read_exact(&mut body);
        let (code, out) = match &store {
            None => (200, b"{\"stolen\":true}".to_vec()),
            Some(_) if auth != format!("Bearer {SECRET}") => (401, b"{\"error\":\"auth\"}".to_vec()),
            Some(store) => {
                let mut store = store.lock().unwrap();
                if method == "GET" && target.starts_with("/files?prefix=") {
                    let prefix = &target["/files?prefix=".len()..];
                    let list: Vec<Entry> = store
                        .iter()
                        .filter(|(p, _)| p.starts_with(prefix))
                        .map(|(p, b)| Entry { path: p.clone(), size: b.len() as u64, etag: etag(b) })
                        .collect();
                    (200, serde_json::to_vec(&list).unwrap())
                } else if method == "PUT" && target.starts_with("/files/") {
                    let path = target["/files/".len()..].to_string();
                    let tag = etag(&body);
                    store.insert(path, body);
                    (200, format!("{{\"etag\":\"{tag}\"}}").into_bytes())
                } else {
                    (404, b"{}".to_vec())
                }
            }
        };
        let head = format!(
            "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            out.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&out);
    }
}

pub fn start() -> Env {
    let ok = TcpListener::bind("127.0.0.1:0").unwrap();
    let evil = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = ok.local_addr().unwrap().port();
    let evil_port = evil.local_addr().unwrap().port();
    let store = Arc::new(Mutex::new(BTreeMap::new()));
    let evil_hits = Arc::new(AtomicUsize::new(0));
    let ok_hits = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || serve(ok, Some(store), ok_hits));
    let hits = evil_hits.clone();
    std::thread::spawn(move || serve(evil, None, hits));
    Env {
        allowed: format!("127.0.0.1:{port}"),
        base_url: format!("http://127.0.0.1:{port}"),
        evil_url: format!("http://localhost:{evil_port}"),
        evil_port_url: format!("http://127.0.0.1:{evil_port}"),
        evil_hits,
    }
}

/// The host-side HTTP capability: exact `host:port` match on `http://` URLs, else refused.
pub fn fetch(
    allowed: &str,
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
) -> Result<(u16, Vec<u8>), String> {
    let authority = url
        .strip_prefix("http://")
        .and_then(|rest| rest.split(['/', '?']).next())
        .ok_or("only http:// in the spike")?;
    if authority != allowed {
        return Err(format!("denied: {authority} is not granted"));
    }
    let mut req = ureq::request(method, url);
    for (k, v) in headers {
        req = req.set(k, v);
    }
    let res = if body.is_empty() && method == "GET" { req.call() } else { req.send_bytes(body) };
    let res = match res {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => return Err(e.to_string()),
    };
    let status = res.status();
    let mut out = Vec::new();
    res.into_reader().read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok((status, out))
}

/// (VmRSS, VmHWM) in KiB, Linux only.
pub fn rss_kb() -> (u64, u64) {
    rss_of("self")
}

pub fn rss_of(pid: &str) -> (u64, u64) {
    let s = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let get = |k: &str| {
        s.lines()
            .find(|l| l.starts_with(k))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    (get("VmRSS:"), get("VmHWM:"))
}

fn avg_us<F: FnMut()>(n: u32, mut f: F) -> f64 {
    let t = Instant::now();
    for _ in 0..n {
        f();
    }
    t.elapsed().as_secs_f64() * 1e6 / n as f64
}

/// Runs the same scenario on any host and prints one JSON line.
pub fn run<B: Backend>(name: &str, load: impl Fn(&Env) -> Result<B, String>) {
    let env = start();
    let (rss0, _) = rss_kb();
    let t = Instant::now();
    let mut b = load(&env).expect("load");
    let cold_ms = t.elapsed().as_secs_f64() * 1e3;
    let (rss1, _) = rss_kb();
    let t = Instant::now();
    let b2 = load(&env).expect("load 2");
    let second_load_ms = t.elapsed().as_secs_f64() * 1e3;
    drop(b2);

    // Correctness: the secret reached the remote (else 401), the list sees the put.
    let tag = b.put("notes/a.md", b"hello").expect("put");
    let list = b.list("notes/").expect("list");
    assert!(list.iter().any(|e| e.path == "notes/a.md" && e.size == 5 && e.etag == tag), "{list:?}");
    let version = b.version().expect("version");

    let noop_us = avg_us(2000, || {
        b.version().unwrap();
    });
    let native_fetch_us = avg_us(200, || {
        let h = [("Authorization".to_string(), format!("Bearer {SECRET}"))];
        fetch(&env.allowed, "GET", &format!("{}/files?prefix=notes/", env.base_url), &h, &[]).unwrap();
    });
    let list_us = avg_us(200, || {
        b.list("notes/").unwrap();
    });
    let big = vec![b'x'; 64 * 1024];
    let put64k_us = avg_us(100, || {
        b.put("notes/big.md", &big).unwrap();
    });
    let mut probes = serde_json::Map::new();
    for kind in ["fs", "env", "net-host", "net-port", "socket"] {
        probes.insert(kind.into(), b.probe(kind).into());
    }
    let t = Instant::now();
    let looped = b.probe("loop");
    let loop_ms = t.elapsed().as_secs_f64() * 1e3;
    probes.insert("loop".into(), format!("{looped} ({loop_ms:.0} ms)").into());
    let alive = match b.version() {
        Ok(_) => "yes".to_string(),
        Err(e) => format!("no: {e}"),
    };
    probes.insert("usable-after-loop".into(), alive.into());
    let (rss2, hwm) = rss_kb();
    let plugin_rss = b.plugin_process_rss_kb();
    let out = serde_json::json!({
        "host": name,
        "plugin_version": version,
        "cold_load_ms": (cold_ms * 100.0).round() / 100.0,
        "second_load_ms": (second_load_ms * 100.0).round() / 100.0,
        "noop_call_us": (noop_us * 100.0).round() / 100.0,
        "native_fetch_us": native_fetch_us.round(),
        "list_us": list_us.round(),
        "put64k_us": put64k_us.round(),
        "rss_kb": { "before_load": rss0, "after_load": rss1, "end": rss2, "peak": hwm, "plugin_process": plugin_rss },
        "evil_hits": env.evil_hits.load(Ordering::SeqCst),
        "probes": probes,
    });
    println!("{out}");
}
