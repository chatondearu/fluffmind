//! Extism host: the plugin uses Extism's own `http_request` (checked against
//! `allowed_hosts`) and reads its settings and secret from the manifest config.
use std::time::Duration;

use common::{Backend, Entry, Env, SECRET};
use extism::{Manifest, Plugin, Wasm};

struct Ext(Plugin);

fn load(path: &str, env: &Env) -> Result<Ext, String> {
    let host = env.allowed.split(':').next().unwrap().to_string();
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let manifest = Manifest::new([Wasm::data(bytes)])
        .with_allowed_host(host)
        .with_config_key("base-url", &env.base_url)
        .with_config_key("evil-url", &env.evil_url)
        .with_config_key("evil-port-url", &env.evil_port_url)
        // No separate secret store in Extism: the secret is one more config key.
        .with_config_key("token", SECRET)
        .with_timeout(Duration::from_secs(1))
        .with_memory_max(1024); // 64 MiB in pages
    Plugin::new(&manifest, [], false).map(Ext).map_err(|e| e.to_string())
}

impl Backend for Ext {
    fn version(&mut self) -> Result<String, String> {
        self.0.call::<&str, String>("version", "").map_err(|e| e.to_string())
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<Entry>, String> {
        let out = self.0.call::<&str, &[u8]>("list", prefix).map_err(|e| e.to_string())?;
        serde_json::from_slice(out).map_err(|e| e.to_string())
    }
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<String, String> {
        // Extism passes one byte buffer per call: our framing is `path \0 bytes`.
        let mut input = path.as_bytes().to_vec();
        input.push(0);
        input.extend_from_slice(bytes);
        self.0.call::<&[u8], String>("put", &input).map_err(|e| e.to_string())
    }
    fn probe(&mut self, kind: &str) -> String {
        match self.0.call::<&str, String>("probe", kind) {
            Ok(s) => s,
            Err(e) => format!("error: {e}"),
        }
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: host-extism <plugin.wasm>");
    common::run(if cfg!(feature = "full") { "extism-full" } else { "extism" }, |env| load(&path, env));
}
