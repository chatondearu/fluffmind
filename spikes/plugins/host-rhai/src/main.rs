//! Embedded script host (Rhai): the script sees only the functions we register.
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use common::{Backend, Entry, Env};
use rhai::{AST, Blob, Dynamic, Engine, Map, Scope};

struct Script {
    engine: Engine,
    ast: AST,
    started: Rc<Cell<Instant>>,
}

fn load(path: &str, env: &Env) -> Result<Script, String> {
    let mut engine = Engine::new();
    let started = Rc::new(Cell::new(Instant::now()));
    let clock = started.clone();
    // 1 s per call, checked on Rhai's operation counter.
    engine.on_progress(move |_| (clock.get().elapsed() > Duration::from_secs(1)).then(|| "timeout".into()));
    engine.set_max_string_size(32 << 20).set_max_array_size(100_000).set_max_map_size(100_000);
    let e = env.clone();
    engine.register_fn("http_fetch", move |method: &str, url: &str, headers: Map, body: Blob| -> Result<Map, Box<rhai::EvalAltResult>> {
        let headers: Vec<(String, String)> = headers.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let (status, body) = common::fetch(&e.allowed, method, url, &headers, &body).map_err(|m| m.to_string())?;
        let mut out = Map::new();
        out.insert("status".into(), (status as i64).into());
        out.insert("body".into(), Dynamic::from_blob(body));
        Ok(out)
    });
    let e = env.clone();
    engine.register_fn("config", move |k: &str| e.config(k).map(Dynamic::from).unwrap_or(Dynamic::UNIT));
    let e = env.clone();
    engine.register_fn("secret", move |k: &str| e.secret(k).map(Dynamic::from).unwrap_or(Dynamic::UNIT));
    engine.register_fn("json_parse", |s: &str| -> Result<Dynamic, Box<rhai::EvalAltResult>> {
        let v: serde_json::Value = serde_json::from_str(s).map_err(|e| e.to_string())?;
        rhai::serde::to_dynamic(v)
    });
    let ast = engine.compile_file(path.into()).map_err(|e| e.to_string())?;
    Ok(Script { engine, ast, started })
}

impl Script {
    fn call<T: Clone + 'static>(&self, name: &str, args: impl rhai::FuncArgs) -> Result<T, String> {
        self.started.set(Instant::now());
        self.engine.call_fn::<T>(&mut Scope::new(), &self.ast, name, args).map_err(|e| e.to_string())
    }
}

impl Backend for Script {
    fn version(&mut self) -> Result<String, String> {
        self.call::<String>("version", ())
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<Entry>, String> {
        let d = self.call::<Dynamic>("list", (prefix.to_string(),))?;
        rhai::serde::from_dynamic(&d).map_err(|e| e.to_string())
    }
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<String, String> {
        self.call::<String>("put", (path.to_string(), bytes.to_vec()))
    }
    fn probe(&mut self, kind: &str) -> String {
        match self.call::<String>("probe", (kind.to_string(),)) {
            Ok(s) => s,
            Err(e) => format!("error: {e}"),
        }
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: host-rhai <plugin.rhai>");
    common::run("rhai", |env| load(&path, env));
}
