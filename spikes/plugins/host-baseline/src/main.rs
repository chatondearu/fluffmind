//! Baseline: the sync backend compiled into the binary (a built-in module).
//! Its size is the reference every plugin host is compared with.
use common::{Backend, Entry, Env, SECRET, fetch};

struct Builtin(Env);

impl Builtin {
    fn auth(&self) -> Vec<(String, String)> {
        vec![("Authorization".into(), format!("Bearer {SECRET}"))]
    }
}

impl Backend for Builtin {
    fn version(&mut self) -> Result<String, String> {
        Ok("builtin-0.1.0".into())
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<Entry>, String> {
        let url = format!("{}/files?prefix={prefix}", self.0.base_url);
        let (_, body) = fetch(&self.0.allowed, "GET", &url, &self.auth(), &[])?;
        serde_json::from_slice(&body).map_err(|e| e.to_string())
    }
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<String, String> {
        let url = format!("{}/files/{path}", self.0.base_url);
        let (_, body) = fetch(&self.0.allowed, "PUT", &url, &self.auth(), bytes)?;
        let v: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
        Ok(v["etag"].as_str().unwrap_or_default().to_string())
    }
    fn probe(&mut self, _kind: &str) -> String {
        "n/a (our own code)".into()
    }
}

fn main() {
    common::run("baseline", |env| Ok(Builtin(env.clone())));
}
