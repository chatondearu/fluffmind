//! WASM component host: wasmtime + our WIT world. The plugin gets WASI p2 with an
//! empty context (no preopened folder, no env, no sockets) plus our `host` imports.
use std::time::{Duration, Instant};

use common::{Backend, Entry, Env};
use wasmtime::component::{Component, HasSelf, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

wasmtime::component::bindgen!({ path: "../wit", world: "sync-plugin" });

use fluffmind::sync::host::HttpResponse;

struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
    env: Env,
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.wasi, table: &mut self.table }
    }
}

impl fluffmind::sync::host::Host for State {
    fn http_fetch(
        &mut self,
        method: String,
        url: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Result<HttpResponse, String> {
        let (status, body) = common::fetch(&self.env.allowed, &method, &url, &headers, &body)?;
        Ok(HttpResponse { status, body })
    }
    fn config(&mut self, key: String) -> Option<String> {
        self.env.config(&key)
    }
    fn secret(&mut self, name: String) -> Option<String> {
        self.env.secret(&name)
    }
}

/// 1 s per call: the epoch ticks every 10 ms.
const DEADLINE_TICKS: u64 = 100;

struct Wasm {
    linker: Linker<State>,
    component: Component,
    engine: Engine,
    env: Env,
    store: Store<State>,
    plugin: SyncPlugin,
}

fn engine() -> Engine {
    let mut config = Config::new();
    config.epoch_interruption(true);
    let engine = Engine::new(&config).unwrap();
    let ticker = engine.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(10));
            ticker.increment_epoch();
        }
    });
    engine
}

fn instantiate(engine: &Engine, linker: &Linker<State>, component: &Component, env: &Env) -> Result<(Store<State>, SyncPlugin), String> {
    let state = State {
        wasi: WasiCtx::builder().build(),
        table: ResourceTable::new(),
        limits: StoreLimitsBuilder::new().memory_size(64 << 20).build(),
        env: env.clone(),
    };
    let mut store = Store::new(engine, state);
    store.limiter(|s| &mut s.limits);
    store.set_epoch_deadline(DEADLINE_TICKS);
    let plugin = SyncPlugin::instantiate(&mut store, component, linker).map_err(|e| e.to_string())?;
    Ok((store, plugin))
}

fn load(path: &str, env: &Env) -> Result<Wasm, String> {
    let engine = engine();
    let component = Component::from_file(&engine, path).map_err(|e| e.to_string())?;
    let mut linker = Linker::new(&engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(|e| e.to_string())?;
    SyncPlugin::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s).map_err(|e| e.to_string())?;
    let (store, plugin) = instantiate(&engine, &linker, &component, env)?;
    Ok(Wasm { linker, component, engine, env: env.clone(), store, plugin })
}

impl Wasm {
    fn arm(&mut self) {
        self.store.set_epoch_deadline(DEADLINE_TICKS);
    }
}

impl Backend for Wasm {
    fn version(&mut self) -> Result<String, String> {
        self.arm();
        self.plugin.fluffmind_sync_backend().call_version(&mut self.store).map_err(|e| e.to_string())
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<Entry>, String> {
        self.arm();
        let r = self.plugin.fluffmind_sync_backend().call_list(&mut self.store, prefix).map_err(|e| e.to_string())??;
        Ok(r.into_iter().map(|e| Entry { path: e.path, size: e.size, etag: e.etag }).collect())
    }
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<String, String> {
        self.arm();
        self.plugin.fluffmind_sync_backend().call_put(&mut self.store, path, bytes).map_err(|e| e.to_string())?
    }
    fn probe(&mut self, kind: &str) -> String {
        self.arm();
        match self.plugin.fluffmind_sync_backend().call_probe(&mut self.store, kind) {
            Ok(s) => s,
            Err(e) => {
                // A trapped instance cannot be entered again: start a fresh one.
                let msg = format!("trapped: {}", e.root_cause());
                match instantiate(&self.engine, &self.linker, &self.component, &self.env) {
                    Ok((store, plugin)) => {
                        self.store = store;
                        self.plugin = plugin;
                        format!("{msg}; re-instantiated")
                    }
                    Err(e) => format!("{msg}; re-instantiate failed: {e}"),
                }
            }
        }
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: host-wasmtime <plugin.wasm>");
    // Extra numbers: compile vs precompiled (.cwasm) load, and instantiate alone.
    let engine = engine();
    let t = Instant::now();
    let component = Component::from_file(&engine, &path).unwrap();
    let compile_ms = t.elapsed().as_secs_f64() * 1e3;
    let cwasm = component.serialize().unwrap();
    let t = Instant::now();
    let component = unsafe { Component::deserialize(&engine, &cwasm) }.unwrap();
    let deserialize_ms = t.elapsed().as_secs_f64() * 1e3;
    let env = common::start();
    let mut linker = Linker::new(&engine);
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker).unwrap();
    SyncPlugin::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s).unwrap();
    let n = 200;
    let t = Instant::now();
    for _ in 0..n {
        instantiate(&engine, &linker, &component, &env).unwrap();
    }
    let instantiate_us = t.elapsed().as_secs_f64() * 1e6 / n as f64;
    println!(
        "{}",
        serde_json::json!({
            "host": "wasmtime-extra",
            "compile_ms": (compile_ms * 100.0).round() / 100.0,
            "deserialize_cwasm_ms": (deserialize_ms * 100.0).round() / 100.0,
            "cwasm_bytes": cwasm.len(),
            "instantiate_us": instantiate_us.round(),
        })
    );
    common::run(if cfg!(feature = "full") { "wasmtime-full" } else { "wasmtime" }, |env| load(&path, env));
}
