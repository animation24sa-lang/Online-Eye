//! Online Eye server.
//!
//! Runs on an always-on machine (VPS, Raspberry Pi, home server, NAS), keeps the
//! online/offline journal 24/7 with its own Telegram session and serves it to the
//! Windows/Android apps over a small token-protected HTTP API. The apps merge the
//! server copy with their own journal, so nothing is lost while they are switched off.
//!
//!   online-eye-server login     one-time Telegram login (phone, code, 2FA)
//!   online-eye-server run       start tracking + HTTP API (default)
//!   online-eye-server token     print the access token for the apps
//!   online-eye-server add @x    start tracking someone
//!   online-eye-server list      show tracked people
//!
//! Data lives in ./data (or $OE_DATA): server.json, session.json, targets.json, logs/.
#![allow(dead_code)]

#[path = "../../src-tauri/src/session.rs"]
mod session;
#[path = "../../src-tauri/src/store.rs"]
mod store;
#[path = "../../src-tauri/src/tracker.rs"]
mod tracker;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use grammers_client::{Client, InvocationError, SignInError};
use grammers_mtsender::{AutoSleep, ConnectionParams, SenderPool};
use grammers_session::updates::UpdatesLike;
use grammers_tl_types as tl;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Notify;

use session::FileSession;
use store::{now_ms, AccountDir, Me, Target};
use tracker::{Live, TState};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/* ---------------- config ---------------- */

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Cfg {
    api_id: i32,
    api_hash: String,
    token: String,
    port: u16,
    interval_ms: u64,
    me: Option<Me>,
}

fn data_dir() -> PathBuf {
    std::env::var("OE_DATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("data"))
}

fn load_cfg(dir: &Path) -> Cfg {
    let mut c: Cfg = store::load_json(&dir.join("server.json"));
    if let Some(id) = std::env::var("TG_API_ID").ok().and_then(|v| v.trim().parse().ok()) {
        c.api_id = id;
    }
    if let Ok(v) = std::env::var("TG_API_HASH") {
        if v.trim().len() == 32 {
            c.api_hash = v.trim().to_string();
        }
    }
    if let Ok(v) = std::env::var("OE_TOKEN") {
        if v.len() >= 16 {
            c.token = v;
        }
    }
    if let Some(p) = std::env::var("OE_PORT").ok().and_then(|v| v.parse().ok()) {
        c.port = p;
    }
    if let Some(p) = std::env::var("OE_INTERVAL_MS").ok().and_then(|v| v.parse().ok()) {
        c.interval_ms = p;
    }
    if c.port == 0 {
        c.port = 8787;
    }
    if c.interval_ms == 0 {
        c.interval_ms = 5000;
    }
    c.interval_ms = c.interval_ms.clamp(1000, 600_000);
    if c.token.len() < 16 {
        c.token = random_token();
    }
    c
}

fn save_cfg(dir: &Path, c: &Cfg) -> Result<(), String> {
    store::save_json(&dir.join("server.json"), c)
}

fn random_token() -> String {
    let mut b = [0u8; 24];
    getrandom::getrandom(&mut b).expect("random generator");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn clock() -> String {
    let s = (now_ms() / 1000) % 86_400;
    format!("{:02}:{:02}:{:02} UTC", s / 3600, s % 3600 / 60, s % 60)
}

fn prompt(msg: &str) -> String {
    print!("{msg}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    line.trim().to_string()
}

/* ---------------- telegram helpers ---------------- */

fn connect(dir: &Path, api_id: i32) -> (Client, tokio::sync::mpsc::Receiver<UpdatesLike>) {
    let session = Arc::new(FileSession::open(dir.join("session.json")));
    let params = ConnectionParams {
        device_model: "Online Eye · Server".into(),
        app_version: VERSION.into(),
        retry_policy: Box::new(AutoSleep {
            tries: NonZeroU32::MIN,
            threshold: Duration::ZERO,
            io_errors_as_flood_of: Some(Duration::from_millis(500)),
        }),
        ..Default::default()
    };
    let SenderPool { runner, handle, updates } = SenderPool::with_configuration(session, api_id, params);
    let client = Client::new(handle);
    tokio::spawn(runner.run());
    (client, updates)
}

async fn call<R: tl::RemoteCall>(client: &Client, req: &R) -> Result<R::Return, InvocationError> {
    match tokio::time::timeout(Duration::from_secs(30), client.invoke(req)).await {
        Ok(r) => r,
        Err(_) => Err(InvocationError::Dropped("timeout")),
    }
}

fn display_name(u: &tl::types::User) -> String {
    let mut n = u.first_name.clone().unwrap_or_default();
    if let Some(l) = u.last_name.as_deref().filter(|l| !l.is_empty()) {
        if !n.is_empty() {
            n.push(' ');
        }
        n.push_str(l);
    }
    let n = n.trim().to_string();
    if !n.is_empty() {
        n
    } else if let Some(un) = main_username(u) {
        format!("@{un}")
    } else {
        format!("ID {}", u.id)
    }
}

fn main_username(u: &tl::types::User) -> Option<String> {
    u.username.clone().or_else(|| {
        u.usernames.as_ref().and_then(|v| {
            v.iter().find_map(|x| {
                let tl::enums::Username::Username(x) = x;
                x.active.then(|| x.username.clone())
            })
        })
    })
}

fn target_from(u: &tl::types::User) -> Option<Target> {
    if u.min {
        return None;
    }
    Some(Target {
        id: u.id,
        access_hash: u.access_hash?,
        name: display_name(u),
        username: main_username(u),
        added: now_ms(),
        photo_id: None,
        photo_dc: None,
        notify: true,
        guest: false,
        bio: None,
        sound: None,
        volume: None,
    })
}

fn me_of(u: &tl::enums::User) -> Me {
    match u {
        tl::enums::User::User(u) => Me {
            id: u.id,
            name: display_name(u),
            username: main_username(u),
            phone: u.phone.as_ref().map(|p| format!("+{p}")),
        },
        tl::enums::User::Empty(e) => Me { id: e.id, name: format!("ID {}", e.id), ..Default::default() },
    }
}

fn err_text(e: &InvocationError) -> String {
    match e {
        InvocationError::Rpc(r) if r.code == 420 => format!("Telegram просит подождать {} с", r.value.unwrap_or(0)),
        InvocationError::Rpc(r) => format!("Ошибка Telegram: {}", r.name),
        _ => "Нет соединения с Telegram".into(),
    }
}

/* ---------------- login ---------------- */

async fn login(dir: PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cfg = load_cfg(&dir);
    println!("Online Eye Server {VERSION} — вход в Telegram\n");
    if cfg.api_id == 0 {
        println!("Нужен API-ключ: https://my.telegram.org/apps → API development tools.");
        cfg.api_id = prompt("API ID: ").parse().map_err(|_| "API ID — это число")?;
    }
    if cfg.api_hash.len() != 32 {
        cfg.api_hash = prompt("API Hash: ");
        if cfg.api_hash.len() != 32 {
            return Err("API Hash — 32 символа".into());
        }
    }
    save_cfg(&dir, &cfg)?;
    let (client, _updates) = connect(&dir, cfg.api_id);
    if client.is_authorized().await.map_err(|e| err_text(&e))? {
        let me = get_me(&client).await?;
        println!("Вход уже выполнен: {}", me.name);
        cfg.me = Some(me);
        save_cfg(&dir, &cfg)?;
        return Ok(());
    }
    let phone: String = prompt("Номер телефона (+7...): ").chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
    let token = client.request_login_code(&phone, &cfg.api_hash).await.map_err(|e| err_text(&e))?;
    let code = prompt("Код из Telegram: ");
    let user = match client.sign_in(&token, &code).await {
        Ok(u) => u,
        Err(SignInError::PasswordRequired(pt)) => {
            let hint = pt.hint().map(|h| format!(" (подсказка: {h})")).unwrap_or_default();
            let pw = rpassword::prompt_password(format!("Облачный пароль{hint}: ")).map_err(|e| e.to_string())?;
            client.check_password(pt, pw.trim()).await.map_err(|e| e.to_string())?
        }
        Err(SignInError::InvalidCode) => return Err("Неверный код".into()),
        Err(e) => return Err(e.to_string()),
    };
    let me = me_of(&user.raw);
    println!("\nГотово! Аккаунт: {}", me.name);
    cfg.me = Some(me);
    save_cfg(&dir, &cfg)?;
    println!("Запустите сервер:   online-eye-server run");
    println!("Токен для приложения: {}", cfg.token);
    Ok(())
}

async fn get_me(client: &Client) -> Result<Me, String> {
    let users = call(client, &tl::functions::users::GetUsers { id: vec![tl::enums::InputUser::UserSelf] })
        .await
        .map_err(|e| err_text(&e))?;
    users.first().map(me_of).ok_or_else(|| "Не удалось получить аккаунт".to_string())
}

/* ---------------- tracking ---------------- */

struct Srv {
    acc: AccountDir,
    cfg: Mutex<Cfg>,
    client: Mutex<Option<Client>>,
    targets: Mutex<Vec<Target>>,
    live: Mutex<HashMap<i64, TState>>,
    hb: Option<i64>,
    wake: Notify,
    telegram: Mutex<&'static str>,
}

impl Srv {
    fn client(&self) -> Option<Client> {
        self.client.lock().unwrap().clone()
    }
    fn add(&self, t: Target) -> bool {
        let mut targets = self.targets.lock().unwrap();
        if targets.iter().any(|x| x.id == t.id) {
            return false;
        }
        let log = self.acc.read_log(t.id);
        self.live
            .lock()
            .unwrap()
            .insert(t.id, TState { live: Live::Unknown, last: log.last().cloned(), reg: tracker::last_reg(&log) });
        println!("[{}] + {} {}", clock(), t.name, t.username.as_deref().map(|u| format!("(@{u})")).unwrap_or_default());
        targets.push(t);
        let _ = self.acc.save_targets(&targets);
        self.acc.remember(&targets);
        drop(targets);
        self.wake.notify_one();
        true
    }
}

fn observe(srv: &Srv, id: i64, status: Option<&tl::enums::UserStatus>, now: i64) {
    let events = {
        let mut live = srv.live.lock().unwrap();
        let Some(st) = live.get_mut(&id) else {
            return;
        };
        let ev = tracker::step(st, tracker::obs_from(status, now), now, srv.hb);
        for e in &ev {
            if e.k != "hidden" {
                st.reg = Some(e.t);
            }
        }
        ev
    };
    if events.is_empty() {
        return;
    }
    srv.acc.append(id, &events);
    let name = srv.targets.lock().unwrap().iter().find(|t| t.id == id).map(|t| t.name.clone()).unwrap_or_default();
    for e in &events {
        let what = match e.k.as_str() {
            "on" => "в сети",
            "off" => "вышел(ла)",
            "seen" => "заходил(а) ненадолго",
            _ => "скрыл(а) статус",
        };
        println!("[{}] {name}: {what}", clock());
    }
}

async fn consume_updates(srv: Arc<Srv>, mut rx: tokio::sync::mpsc::Receiver<UpdatesLike>) {
    while let Some(u) = rx.recv().await {
        if let UpdatesLike::Updates(upd) = u {
            use tl::enums::{Update, Updates};
            let list: Vec<&Update> = match &upd {
                Updates::UpdateShort(s) => vec![&s.update],
                Updates::Combined(c) => c.updates.iter().collect(),
                Updates::Updates(c) => c.updates.iter().collect(),
                _ => Vec::new(),
            };
            let now = now_ms();
            for x in list {
                if let Update::UserStatus(s) = x {
                    observe(&srv, s.user_id, Some(&s.status), now);
                }
            }
        } else if let UpdatesLike::ConnectionClosed = u {
            srv.wake.notify_one();
        }
    }
}

async fn track_loop(srv: Arc<Srv>) {
    let mut need_state = true;
    let mut last_state = Instant::now();
    let mut last_alive: Option<Instant> = None;
    let mut boost_ms: u64 = 0;
    loop {
        let Some(client) = srv.client() else { return };
        let mut ok = true;
        let mut pause: Option<Duration> = None;
        if need_state || last_state.elapsed() > Duration::from_secs(300) {
            match call(&client, &tl::functions::updates::GetState {}).await {
                Ok(_) => {
                    need_state = false;
                    last_state = Instant::now();
                }
                Err(InvocationError::Rpc(r)) if r.code == 401 => {
                    *srv.telegram.lock().unwrap() = "session_ended";
                    eprintln!("[{}] Сессия Telegram завершена — выполните `online-eye-server login` заново", clock());
                    return;
                }
                Err(InvocationError::Rpc(r)) if r.code == 420 => pause = Some(Duration::from_secs(r.value.unwrap_or(5) as u64 + 1)),
                Err(_) => ok = false,
            }
        }
        let targets = srv.targets.lock().unwrap().clone();
        if ok && pause.is_none() {
            for chunk in targets.chunks(100) {
                let req = tl::functions::users::GetUsers {
                    id: chunk
                        .iter()
                        .map(|t| tl::enums::InputUser::User(tl::types::InputUser { user_id: t.id, access_hash: t.access_hash }))
                        .collect(),
                };
                match call(&client, &req).await {
                    Ok(users) => {
                        let now = now_ms();
                        for u in users {
                            if let tl::enums::User::User(u) = u {
                                observe(&srv, u.id, u.status.as_ref(), now);
                            }
                        }
                    }
                    Err(InvocationError::Rpc(r)) if r.code == 420 => {
                        pause = Some(Duration::from_secs(r.value.unwrap_or(5) as u64 + 1));
                        break;
                    }
                    Err(InvocationError::Rpc(r)) if r.code == 401 => {
                        *srv.telegram.lock().unwrap() = "session_ended";
                        return;
                    }
                    Err(_) => {
                        ok = false;
                        need_state = true;
                        break;
                    }
                }
            }
        }
        *srv.telegram.lock().unwrap() = if ok { "ok" } else { "offline" };
        if pause.is_some() {
            boost_ms = (boost_ms * 2).clamp(1000, 30_000);
        } else if ok {
            boost_ms = boost_ms.saturating_sub(100);
        }
        if last_alive.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
            last_alive = Some(Instant::now());
            srv.acc.write_alive(now_ms());
        }
        match pause {
            Some(d) => tokio::time::sleep(d).await,
            None => {
                let wait = Duration::from_millis(srv.cfg.lock().unwrap().interval_ms + boost_ms);
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = srv.wake.notified() => {}
                }
            }
        }
    }
}

async fn resolve(srv: &Srv, query: &str) -> Result<Target, String> {
    let client = srv.client().ok_or("Сервер не вошёл в Telegram")?;
    let mut q = query.trim().to_string();
    for p in ["https://", "http://", "t.me/", "@"] {
        if q.to_lowercase().starts_with(p) {
            q = q[p.len()..].to_string();
        }
    }
    let q = q.split(['/', '?']).next().unwrap_or("").to_string();
    let phone = q.starts_with('+') || (q.len() >= 7 && q.chars().all(|c| c.is_ascii_digit()));
    let res = if phone {
        call(&client, &tl::functions::contacts::ResolvePhone { phone: q.chars().filter(|c| c.is_ascii_digit()).collect() }).await
    } else {
        call(&client, &tl::functions::contacts::ResolveUsername { username: q, referer: None }).await
    };
    let tl::enums::contacts::ResolvedPeer::Peer(r) = res.map_err(|e| err_text(&e))?;
    let tl::enums::Peer::User(pu) = r.peer else {
        return Err("Это канал или группа".into());
    };
    r.users
        .iter()
        .find_map(|u| match u {
            tl::enums::User::User(u) if u.id == pu.user_id && !u.bot => target_from(u),
            _ => None,
        })
        .ok_or_else(|| "Пользователь не найден".into())
}

/// Adds people sent by an app. Access hashes are per-account, so each new entry is
/// checked with this server's session and re-resolved by username if needed.
async fn upsert(srv: &Srv, incoming: Vec<TargetIn>) -> Value {
    let known: Vec<i64> = srv.targets.lock().unwrap().iter().map(|t| t.id).collect();
    let fresh: Vec<TargetIn> = incoming.into_iter().filter(|t| !known.contains(&t.id) && t.id > 0).collect();
    let (mut added, mut failed) = (0, Vec::new());
    let Some(client) = srv.client() else {
        return json!({ "added": 0, "failed": fresh.iter().map(|t| t.id).collect::<Vec<_>>(), "error": "Сервер не вошёл в Telegram" });
    };
    for t in fresh {
        let check = tl::functions::users::GetUsers {
            id: vec![tl::enums::InputUser::User(tl::types::InputUser { user_id: t.id, access_hash: t.access_hash })],
        };
        let mut got = match call(&client, &check).await {
            Ok(users) => users.iter().find_map(|u| match u {
                tl::enums::User::User(u) if u.id == t.id => target_from(u),
                _ => None,
            }),
            Err(_) => None,
        };
        if got.is_none() {
            if let Some(un) = &t.username {
                got = resolve(srv, un).await.ok().filter(|x| x.id == t.id);
            }
        }
        match got {
            Some(target) => {
                if srv.add(target) {
                    added += 1;
                }
            }
            None => failed.push(t.id),
        }
    }
    json!({ "added": added, "failed": failed })
}

#[derive(Deserialize)]
struct TargetIn {
    id: i64,
    #[serde(default)]
    access_hash: i64,
    #[serde(default)]
    username: Option<String>,
}

/* ---------------- HTTP API ---------------- */

fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn route(srv: &Srv, rt: &tokio::runtime::Handle, method: &tiny_http::Method, path: &str, query: &str, body: &str) -> (u16, Value) {
    use tiny_http::Method::*;
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let param = |k: &str| {
        query.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| v.to_string()))
    };
    match (method, parts.as_slice()) {
        (Get, ["api", "status"]) => {
            let c = srv.cfg.lock().unwrap().clone();
            (200, json!({
                "ok": true,
                "version": VERSION,
                "telegram": *srv.telegram.lock().unwrap(),
                "me": c.me,
                "targets": srv.targets.lock().unwrap().len(),
                "interval_ms": c.interval_ms,
                "now": now_ms(),
            }))
        }
        (Get, ["api", "targets"]) => {
            let live = srv.live.lock().unwrap();
            let list: Vec<Value> = srv
                .targets
                .lock()
                .unwrap()
                .iter()
                .map(|t| {
                    let st = live.get(&t.id);
                    json!({
                        "id": t.id, "name": t.name, "username": t.username,
                        "status": st.map(|s| tracker::view(&s.live)), "reg": st.and_then(|s| s.reg),
                    })
                })
                .collect();
            (200, json!(list))
        }
        (Put, ["api", "targets"]) => match serde_json::from_str::<Vec<TargetIn>>(body) {
            Ok(list) => (200, rt.block_on(upsert(srv, list))),
            Err(_) => (400, json!({ "error": "ожидается список [{id, access_hash, username}]" })),
        },
        (Post, ["api", "targets"]) => {
            let q = serde_json::from_str::<Value>(body).ok().and_then(|v| v["query"].as_str().map(str::to_string));
            let Some(q) = q else {
                return (400, json!({ "error": "нужно поле query" }));
            };
            match rt.block_on(resolve(srv, &q)) {
                Ok(t) => {
                    let id = t.id;
                    srv.add(t);
                    (200, json!({ "id": id }))
                }
                Err(e) => (404, json!({ "error": e })),
            }
        }
        (Delete, ["api", "targets", id]) => {
            let Ok(id) = id.parse::<i64>() else {
                return (400, json!({ "error": "bad id" }));
            };
            let mut targets = srv.targets.lock().unwrap();
            targets.retain(|t| t.id != id);
            let _ = srv.acc.save_targets(&targets);
            srv.live.lock().unwrap().remove(&id);
            (200, json!({ "ok": true }))
        }
        (Get, ["api", "log", id]) => {
            let Ok(id) = id.parse::<i64>() else {
                return (400, json!({ "error": "bad id" }));
            };
            let since: i64 = param("since").and_then(|v| v.parse().ok()).unwrap_or(0);
            let events: Vec<_> = srv.acc.read_log(id).into_iter().filter(|e| e.t > since).collect();
            let online = matches!(srv.live.lock().unwrap().get(&id).map(|s| s.live), Some(Live::Online { .. }));
            (200, json!({ "events": events, "online": online, "now": now_ms() }))
        }
        _ => (404, json!({ "error": "not found" })),
    }
}

fn serve(server: tiny_http::Server, srv: Arc<Srv>, rt: tokio::runtime::Handle) {
    for mut req in server.incoming_requests() {
        let srv = srv.clone();
        let rt = rt.clone();
        std::thread::spawn(move || {
            let url = req.url().to_string();
            let (path, query) = url.split_once('?').unwrap_or((&url, ""));
            let (code, value) = if path == "/" {
                (200, json!({ "app": "Online Eye server", "version": VERSION }))
            } else {
                let token = srv.cfg.lock().unwrap().token.clone();
                let auth = req
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Authorization"))
                    .map(|h| h.value.as_str().to_string())
                    .unwrap_or_default();
                if !ct_eq(auth.strip_prefix("Bearer ").unwrap_or(""), &token) {
                    (401, json!({ "error": "unauthorized" }))
                } else {
                    let mut body = String::new();
                    let _ = req.as_reader().take(2 * 1024 * 1024).read_to_string(&mut body);
                    let method = req.method().clone();
                    route(&srv, &rt, &method, path, query, &body)
                }
            };
            let resp = tiny_http::Response::from_string(value.to_string())
                .with_status_code(code)
                .with_header("Content-Type: application/json; charset=utf-8".parse::<tiny_http::Header>().unwrap());
            let _ = req.respond(resp);
        });
    }
}

async fn run(dir: PathBuf, rt: tokio::runtime::Handle) -> Result<(), String> {
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cfg = load_cfg(&dir);
    save_cfg(&dir, &cfg)?;
    let acc = AccountDir(dir.clone());
    let targets = acc.load_targets();
    let mut live = HashMap::new();
    for t in &targets {
        let log = acc.read_log(t.id);
        live.insert(t.id, TState { live: Live::Unknown, last: log.last().cloned(), reg: tracker::last_reg(&log) });
    }
    let srv = Arc::new(Srv {
        hb: acc.read_alive(),
        acc,
        cfg: Mutex::new(cfg.clone()),
        client: Mutex::new(None),
        targets: Mutex::new(targets),
        live: Mutex::new(live),
        wake: Notify::new(),
        telegram: Mutex::new("not_logged_in"),
    });

    let server = tiny_http::Server::http(("0.0.0.0", cfg.port)).map_err(|e| format!("Порт {} занят? {e}", cfg.port))?;
    println!("Online Eye Server {VERSION}");
    println!("  API:    http://0.0.0.0:{}  (в приложении укажите адрес этой машины)", cfg.port);
    println!("  Токен:  {}", cfg.token);
    println!("  Данные: {}", dir.display());
    {
        let srv = srv.clone();
        std::thread::spawn(move || serve(server, srv, rt));
    }

    if cfg.api_id == 0 || cfg.api_hash.len() != 32 || !dir.join("session.json").exists() {
        println!("\nВход в Telegram не выполнен. Остановите сервер и запустите: online-eye-server login");
        std::future::pending::<()>().await;
    }
    let (client, updates) = connect(&dir, cfg.api_id);
    match client.is_authorized().await {
        Ok(true) => {}
        Ok(false) => {
            *srv.telegram.lock().unwrap() = "not_logged_in";
            println!("\nСессия недействительна. Выполните: online-eye-server login");
            std::future::pending::<()>().await;
        }
        Err(e) => eprintln!("Telegram пока недоступен ({}), продолжаю попытки…", err_text(&e)),
    }
    *srv.client.lock().unwrap() = Some(client);
    *srv.telegram.lock().unwrap() = "ok";
    println!("  Слежу за: {} чел., опрос каждые {} мс\n", srv.targets.lock().unwrap().len(), cfg.interval_ms);
    tokio::spawn(consume_updates(srv.clone(), updates));
    track_loop(srv).await;
    std::future::pending::<()>().await;
    Ok(())
}

fn usage() {
    println!(
        "Online Eye Server {VERSION}\n\n\
         Команды:\n  \
         login      вход в Telegram (один раз)\n  \
         run        запуск слежки и API (по умолчанию)\n  \
         token      показать токен для приложения\n  \
         add @user  добавить человека\n  \
         list       список людей\n\n\
         Переменные: OE_DATA (папка данных, ./data), OE_PORT (8787), OE_INTERVAL_MS (5000),\n\
         OE_TOKEN, TG_API_ID, TG_API_HASH"
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = data_dir();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio");
    let handle = rt.handle().clone();
    let res = match args.get(1).map(String::as_str).unwrap_or("run") {
        "login" => rt.block_on(login(dir)),
        "run" => rt.block_on(run(dir, handle)),
        "token" => {
            let c = load_cfg(&dir);
            let _ = std::fs::create_dir_all(&dir);
            let _ = save_cfg(&dir, &c);
            println!("{}", c.token);
            Ok(())
        }
        "list" => {
            for t in AccountDir(dir).load_targets() {
                println!("{}\t{}\t{}", t.id, t.name, t.username.map(|u| format!("@{u}")).unwrap_or_default());
            }
            Ok(())
        }
        "add" => match args.get(2) {
            Some(q) => {
                let q = q.clone();
                rt.block_on(async move {
                    let cfg = load_cfg(&dir);
                    if cfg.api_id == 0 {
                        return Err("Сначала выполните login".to_string());
                    }
                    let (client, _u) = connect(&dir, cfg.api_id);
                    let acc = AccountDir(dir.clone());
                    let srv = Srv {
                        hb: None,
                        cfg: Mutex::new(cfg),
                        client: Mutex::new(Some(client)),
                        targets: Mutex::new(acc.load_targets()),
                        live: Mutex::new(HashMap::new()),
                        wake: Notify::new(),
                        telegram: Mutex::new("ok"),
                        acc,
                    };
                    let t = resolve(&srv, &q).await?;
                    let name = t.name.clone();
                    if srv.add(t) {
                        println!("Добавлен: {name}. Перезапустите сервер, если он уже работает.");
                    } else {
                        println!("{name} уже в списке");
                    }
                    Ok(())
                })
            }
            None => Err("Использование: online-eye-server add @username".into()),
        },
        _ => {
            usage();
            Ok(())
        }
    };
    if let Err(e) = res {
        eprintln!("Ошибка: {e}");
        std::process::exit(1);
    }
}
