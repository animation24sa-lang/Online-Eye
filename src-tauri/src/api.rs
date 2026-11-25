//! Small token-protected HTTP API, shared by Online Eye Server (`server/`) and the
//! app's "work as a server" mode. Other devices use it to pull the journal and to
//! keep the list of people in sync.
//!
//!   GET    /api/status
//!   GET    /api/targets            {"targets": [...], "removed": {id: ms}}
//!   PUT    /api/targets            [{id, access_hash, username, name, added}] -> {added, failed, rejected}
//!   POST   /api/targets            {"query": "@user"} -> {id}
//!   DELETE /api/targets/{id}
//!   GET    /api/log/{id}?since=ms  {"events": [...], "online": bool, "now": ms}

use std::io::Read;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TargetIn {
    pub id: i64,
    #[serde(default)]
    pub access_hash: i64,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// When the person was added (ms) — used to resolve add/remove conflicts between devices.
    #[serde(default)]
    pub added: i64,
}

/// What a device exposes over the API. Methods may block (each request has its own thread).
pub trait Host: Send + Sync + 'static {
    fn token(&self) -> String;
    fn status(&self) -> Value;
    fn targets(&self) -> Value;
    fn upsert(&self, list: Vec<TargetIn>) -> Value;
    fn add_query(&self, query: &str) -> Result<i64, String>;
    fn remove(&self, id: i64);
    fn log(&self, id: i64, since: i64) -> Value;
}

fn ct_eq(a: &str, b: &str) -> bool {
    !b.is_empty() && a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn route(host: &dyn Host, method: &tiny_http::Method, path: &str, query: &str, body: &str) -> (u16, Value) {
    use tiny_http::Method::*;
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let param = |k: &str| query.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| v.to_string()));
    match (method, parts.as_slice()) {
        (Get, ["api", "status"]) => (200, host.status()),
        (Get, ["api", "targets"]) => (200, host.targets()),
        (Put, ["api", "targets"]) => match serde_json::from_str::<Vec<TargetIn>>(body) {
            Ok(list) => (200, host.upsert(list)),
            Err(_) => (400, json!({ "error": "ожидается список [{id, access_hash, username}]" })),
        },
        (Post, ["api", "targets"]) => {
            let q = serde_json::from_str::<Value>(body).ok().and_then(|v| v["query"].as_str().map(str::to_string));
            match q {
                Some(q) => match host.add_query(&q) {
                    Ok(id) => (200, json!({ "id": id })),
                    Err(e) => (404, json!({ "error": e })),
                },
                None => (400, json!({ "error": "нужно поле query" })),
            }
        }
        (Delete, ["api", "targets", id]) => match id.parse::<i64>() {
            Ok(id) => {
                host.remove(id);
                (200, json!({ "ok": true }))
            }
            Err(_) => (400, json!({ "error": "bad id" })),
        },
        (Get, ["api", "log", id]) => match id.parse::<i64>() {
            Ok(id) => (200, host.log(id, param("since").and_then(|v| v.parse().ok()).unwrap_or(0))),
            Err(_) => (400, json!({ "error": "bad id" })),
        },
        _ => (404, json!({ "error": "not found" })),
    }
}

fn handle(mut req: tiny_http::Request, host: &dyn Host) {
    let url = req.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let (code, value) = if path == "/" {
        (200, json!({ "app": "Online Eye", "api": 1 }))
    } else {
        let auth = req
            .headers()
            .iter()
            .find(|h| h.field.equiv("Authorization"))
            .map(|h| h.value.as_str().to_string())
            .unwrap_or_default();
        if !ct_eq(auth.strip_prefix("Bearer ").unwrap_or(""), &host.token()) {
            (401, json!({ "error": "unauthorized" }))
        } else {
            let mut body = String::new();
            let _ = req.as_reader().take(2 * 1024 * 1024).read_to_string(&mut body);
            let method = req.method().clone();
            route(host, &method, path, query, &body)
        }
    };
    let resp = tiny_http::Response::from_string(value.to_string())
        .with_status_code(code)
        .with_header("Content-Type: application/json; charset=utf-8".parse::<tiny_http::Header>().unwrap());
    let _ = req.respond(resp);
}

/// Starts listening on 0.0.0.0:port. Call `unblock()` on the returned server to stop.
pub fn start(port: u16, host: Arc<dyn Host>) -> Result<Arc<tiny_http::Server>, String> {
    let mut last = String::new();
    // The previous listener may need a moment to release the port after a restart.
    for _ in 0..10 {
        match tiny_http::Server::http(("0.0.0.0", port)) {
            Ok(s) => {
                let server = Arc::new(s);
                let accept = server.clone();
                std::thread::spawn(move || {
                    for req in accept.incoming_requests() {
                        let host = host.clone();
                        std::thread::spawn(move || handle(req, &*host));
                    }
                });
                return Ok(server);
            }
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    Err(format!("Порт {port} занят другой программой ({last})"))
}
