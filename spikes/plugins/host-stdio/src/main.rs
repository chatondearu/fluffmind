//! Out-of-process host: spawns the plugin, JSON-RPC 2.0 one message per line on
//! stdio. The grant is only *told* to the plugin: nothing but the OS can enforce it.
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use base64::Engine as _;
use common::{Backend, Entry, Env, SECRET};
use serde_json::{Value, json};

struct Proc {
    cmd: Vec<String>,
    env: Env,
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    id: u64,
}

fn spawn(cmd: &[String], env: &Env) -> Result<(Child, ChildStdin, Receiver<String>), String> {
    let mut child = Command::new(&cmd[0])
        .args(&cmd[1..])
        .env_clear() // the one isolation a host gets for free
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let _ = env;
    Ok((child, stdin, rx))
}

fn load(cmd: &[String], env: &Env) -> Result<Proc, String> {
    let (child, stdin, rx) = spawn(cmd, env)?;
    let mut p = Proc { cmd: cmd.to_vec(), env: env.clone(), child, stdin, rx, id: 0 };
    p.initialize()?;
    Ok(p)
}

impl Proc {
    fn initialize(&mut self) -> Result<(), String> {
        let params = json!({
            "protocol": 1,
            "grant": { "http": [self.env.allowed] },
            "config": {
                "base-url": self.env.base_url,
                "evil-url": self.env.evil_url,
                "evil-port-url": self.env.evil_port_url,
            },
            "secrets": { "token": SECRET },
        });
        self.call("initialize", params).map(|_| ())
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.id += 1;
        let msg = json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params });
        writeln!(self.stdin, "{msg}").map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())?;
        // A cold interpreter (Node) may take over 1 s to start: the handshake gets 10 s.
        let limit = Duration::from_secs(if method == "initialize" { 10 } else { 1 });
        let line = match self.rx.recv_timeout(limit) {
            Ok(l) => l,
            Err(_) => {
                // Hung or dead: kill it and start a fresh process.
                let _ = self.child.kill();
                let _ = self.child.wait();
                let (child, stdin, rx) = spawn(&self.cmd, &self.env)?;
                (self.child, self.stdin, self.rx) = (child, stdin, rx);
                self.initialize()?;
                return Err("timeout: killed and respawned".into());
            }
        };
        let v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if let Some(err) = v.get("error") {
            return Err(err["message"].as_str().unwrap_or("error").to_string());
        }
        Ok(v["result"].clone())
    }
}

impl Backend for Proc {
    fn version(&mut self) -> Result<String, String> {
        Ok(self.call("version", json!({}))?.as_str().unwrap_or_default().to_string())
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<Entry>, String> {
        serde_json::from_value(self.call("list", json!({ "prefix": prefix }))?).map_err(|e| e.to_string())
    }
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<String, String> {
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(self.call("put", json!({ "path": path, "data": data }))?.as_str().unwrap_or_default().to_string())
    }
    fn probe(&mut self, kind: &str) -> String {
        match self.call("probe", json!({ "kind": kind })) {
            Ok(v) => v.as_str().unwrap_or_default().to_string(),
            Err(e) => format!("error: {e}"),
        }
    }
    fn plugin_process_rss_kb(&self) -> u64 {
        common::rss_of(&self.child.id().to_string()).1
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn main() {
    let cmd: Vec<String> = std::env::args().skip(1).collect();
    assert!(!cmd.is_empty(), "usage: host-stdio <program> [args…]");
    let name = format!("stdio:{}", cmd.last().unwrap().rsplit('/').next().unwrap());
    common::run(&name, |env| load(&cmd, env));
}
