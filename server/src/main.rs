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

#[path = "../../src-tauri/src/api.rs"]
mod api;
#[path = "../../src-tauri/src/session.rs"]
mod session;
#[path = "../../src-tauri/src/store.rs"]
mod store;
#[path = "../../src-tauri/src/tracker.rs"]
mod tracker;

use std::collections::HashMap;
use std::io::Write;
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

/// Console language: Russian when OE_LANG / LC_ALL / LANG start with "ru", English otherwise.
fn ru() -> bool {
    static RU: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *RU.get_or_init(|| {
        ["OE_LANG", "LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
            .is_some_and(|v| v.to_lowercase().starts_with("ru"))
    })
}

/// Picks the Russian or English text.
macro_rules! tr {
    ($ru:expr, $en:expr) => {
        if ru() {
            $ru
        } else {
            $en
        }
    };
}

fn err_text(e: &InvocationError) -> String {
    match e {
        InvocationError::Rpc(r) if r.code == 420 => {
            let s = r.value.unwrap_or(0);
            tr!(format!("Telegram просит подождать {s} с"), format!("Telegram asks to wait {s} s"))
        }
        InvocationError::Rpc(r) => tr!(format!("Ошибка Telegram: {}", r.name), format!("Telegram error: {}", r.name)),
        _ => tr!("Нет соединения с Telegram", "No connection to Telegram").into(),
    }
}

/* ---------------- login ---------------- */

async fn login(dir: PathBuf, then_run: bool) -> Result<(), String> {
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cfg = load_cfg(&dir);
    println!("Online Eye Server {VERSION} — {}\n", tr!("вход в Telegram", "Telegram sign-in"));
    if cfg.api_id == 0 {
        println!(
            "{}",
            tr!(
                "Нужен API-ключ: https://my.telegram.org/apps → API development tools.",
                "An API key is needed: https://my.telegram.org/apps → API development tools."
            )
        );
        cfg.api_id = prompt("API ID: ").parse().map_err(|_| tr!("API ID — это число", "API ID is a number"))?;
    }
    if cfg.api_hash.len() != 32 {
        cfg.api_hash = prompt("API Hash: ");
        if cfg.api_hash.len() != 32 {
            return Err(tr!("API Hash — 32 символа", "API Hash is 32 characters").into());
        }
    }
    save_cfg(&dir, &cfg)?;
    let (client, _updates) = connect(&dir, cfg.api_id);
    if client.is_authorized().await.map_err(|e| err_text(&e))? {
        let me = get_me(&client).await?;
        println!("{} {}", tr!("Вход уже выполнен:", "Already signed in:"), me.name);
        cfg.me = Some(me);
        save_cfg(&dir, &cfg)?;
        return Ok(());
    }
    let phone: String = prompt(tr!("Номер телефона (+7...): ", "Phone number (+1...): "))
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    let token = client.request_login_code(&phone, &cfg.api_hash).await.map_err(|e| err_text(&e))?;
    let code = prompt(tr!("Код из Telegram: ", "Code from Telegram: "));
    let user = match client.sign_in(&token, &code).await {
        Ok(u) => u,
        Err(SignInError::PasswordRequired(pt)) => {
            let hint = pt.hint().map(|h| format!(" ({} {h})", tr!("подсказка:", "hint:"))).unwrap_or_default();
            let pw = rpassword::prompt_password(format!("{}{hint}: ", tr!("Облачный пароль", "Cloud password")))
                .map_err(|e| e.to_string())?;
            client.check_password(pt, pw.trim()).await.map_err(|e| e.to_string())?
        }
        Err(SignInError::InvalidCode) => return Err(tr!("Неверный код", "Wrong code").into()),
        Err(e) => return Err(e.to_string()),
    };
    let me = me_of(&user.raw);
    println!("\n{} {}", tr!("Готово! Аккаунт:", "Done! Account:"), me.name);
    cfg.me = Some(me);
    save_cfg(&dir, &cfg)?;
    if !then_run {
        println!("{}   online-eye-server run", tr!("Запустите сервер:", "Start the server:"));
        println!("{} {}", tr!("Токен для приложения:", "Token for the app:"), cfg.token);
    }
    Ok(())
}

fn needs_login(cfg: &Cfg, dir: &Path) -> bool {
    cfg.api_id == 0 || cfg.api_hash.len() != 32 || !dir.join("session.json").exists()
}

/// Ready-to-paste connection codes ("http://IP:PORT#TOKEN") for every network address.
fn connect_codes(port: u16, token: &str) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    for a in if_addrs::get_if_addrs().unwrap_or_default() {
        let std::net::IpAddr::V4(ip) = a.ip() else { continue };
        if ip.is_loopback() || ip.is_link_local() {
            continue;
        }
        let o = ip.octets();
        let kind = if o[0] == 100 && (64..128).contains(&o[1]) {
            "Tailscale"
        } else if ip.is_private() {
            tr!("локальная сеть", "local network")
        } else {
            tr!("интернет", "internet")
        };
        out.push((format!("http://{ip}:{port}#{token}"), kind));
    }
    // Tailscale first: it works from anywhere.
    out.sort_by_key(|(_, k)| if *k == "Tailscale" { 0 } else { 1 });
    out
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
    /// Current adaptive polling interval (ms).
    pace_ms: Mutex<u64>,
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
        self.acc.unmark_removed(t.id);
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
            "on" => tr!("в сети", "online"),
            "off" => tr!("вышел(ла)", "went offline"),
            "seen" => tr!("заходил(а) ненадолго", "was online briefly"),
            _ => tr!("скрыл(а) статус", "hid their status"),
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
    // Starts at the configured interval, then adapts to what Telegram tolerates.
    let mut pace = tracker::Pace::new(srv.cfg.lock().unwrap().interval_ms, 1_000);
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
                    eprintln!(
                        "[{}] {}",
                        clock(),
                        tr!(
                            "Сессия Telegram завершена — выполните `online-eye-server login` заново",
                            "The Telegram session has ended — run `online-eye-server login` again"
                        )
                    );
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
        if let Some(d) = pause {
            pace.flood(d.as_secs());
        } else if ok && !srv.targets.lock().unwrap().is_empty() {
            // Only real polls count as "calm".
            pace.ok();
        }
        *srv.pace_ms.lock().unwrap() = pace.ms();
        if last_alive.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
            last_alive = Some(Instant::now());
            srv.acc.write_alive(now_ms());
        }
        match pause {
            Some(d) => tokio::time::sleep(d).await,
            None => {
                let wait = Duration::from_millis(pace.ms());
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
/// Someone removed here after the device added them is "rejected" (the device drops them).
async fn upsert(srv: &Srv, incoming: Vec<api::TargetIn>) -> Value {
    let known: Vec<i64> = srv.targets.lock().unwrap().iter().map(|t| t.id).collect();
    let removed = srv.acc.load_removed();
    let mut rejected = Vec::new();
    let mut fresh = Vec::new();
    for t in incoming.into_iter().filter(|t| !known.contains(&t.id) && t.id > 0) {
        match removed.get(&t.id) {
            Some(&r) if t.added <= r => rejected.push(t.id),
            _ => fresh.push(t),
        }
    }
    let (mut added, mut failed) = (0, Vec::new());
    let Some(client) = srv.client() else {
        return json!({ "added": 0, "failed": fresh.iter().map(|t| t.id).collect::<Vec<_>>(), "rejected": rejected, "error": "Сервер не вошёл в Telegram" });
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
            Some(mut target) => {
                if t.added > 0 {
                    target.added = t.added;
                }
                if srv.add(target) {
                    added += 1;
                }
            }
            None => failed.push(t.id),
        }
    }
    json!({ "added": added, "failed": failed, "rejected": rejected })
}

/* ---------------- HTTP API ---------------- */

struct SrvHost {
    srv: Arc<Srv>,
    rt: tokio::runtime::Handle,
}

impl api::Host for SrvHost {
    fn token(&self) -> String {
        self.srv.cfg.lock().unwrap().token.clone()
    }
    fn status(&self) -> Value {
        let c = self.srv.cfg.lock().unwrap().clone();
        json!({
            "ok": true,
            "kind": "server",
            "version": VERSION,
            "telegram": *self.srv.telegram.lock().unwrap(),
            "me": c.me,
            "targets": self.srv.targets.lock().unwrap().len(),
            "interval_ms": *self.srv.pace_ms.lock().unwrap(),
            "now": now_ms(),
        })
    }
    fn targets(&self) -> Value {
        let targets = self.srv.targets.lock().unwrap().clone();
        let live = self.srv.live.lock().unwrap();
        let list: Vec<Value> = targets
            .iter()
            .map(|t| {
                let st = live.get(&t.id);
                json!({
                    "id": t.id, "access_hash": t.access_hash, "name": t.name, "username": t.username, "added": t.added,
                    "status": st.map(|s| tracker::view(&s.live)), "reg": st.and_then(|s| s.reg),
                })
            })
            .collect();
        json!({ "targets": list, "removed": self.srv.acc.load_removed() })
    }
    fn upsert(&self, list: Vec<api::TargetIn>) -> Value {
        self.rt.block_on(upsert(&self.srv, list))
    }
    fn add_query(&self, query: &str) -> Result<i64, String> {
        let t = self.rt.block_on(resolve(&self.srv, query))?;
        let id = t.id;
        self.srv.add(t);
        Ok(id)
    }
    fn remove(&self, id: i64) {
        let mut targets = self.srv.targets.lock().unwrap();
        if let Some(t) = targets.iter().find(|t| t.id == id) {
            println!("[{}] - {}", clock(), t.name);
        }
        targets.retain(|t| t.id != id);
        let _ = self.srv.acc.save_targets(&targets);
        self.srv.live.lock().unwrap().remove(&id);
        self.srv.acc.mark_removed(id, now_ms());
    }
    fn log(&self, id: i64, since: i64) -> Value {
        let events: Vec<_> = self.srv.acc.read_log(id).into_iter().filter(|e| e.t > since).collect();
        let online = matches!(self.srv.live.lock().unwrap().get(&id).map(|s| s.live), Some(Live::Online { .. }));
        json!({ "events": events, "online": online, "now": now_ms() })
    }
}

async fn run(dir: PathBuf, rt: tokio::runtime::Handle) -> Result<(), String> {
    use std::io::IsTerminal;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut cfg = load_cfg(&dir);
    save_cfg(&dir, &cfg)?;
    if needs_login(&cfg, &dir) && std::io::stdin().is_terminal() {
        println!(
            "{}\n",
            tr!("Первый запуск — войдём в Telegram прямо сейчас (один раз).", "First launch — let's sign in to Telegram now (once).")
        );
        login(dir.clone(), true).await?;
        cfg = load_cfg(&dir);
        println!();
    }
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
        pace_ms: Mutex::new(cfg.interval_ms),
    });

    let _server = api::start(cfg.port, Arc::new(SrvHost { srv: srv.clone(), rt }))?;
    println!(
        "Online Eye Server {VERSION} {}\n",
        tr!("работает. Не закрывайте это окно.", "is running. Keep this window open.")
    );
    println!(
        "{}",
        tr!(
            "Код подключения — вставьте его в приложении: Настройки → Связь устройств → «Код подключения»:",
            "Connection code — paste it in the app: Settings → Связь устройств (device linking) → «Код подключения»:"
        )
    );
    let codes = connect_codes(cfg.port, &cfg.token);
    if codes.is_empty() {
        println!("  http://<{}>:{}#{}", tr!("адрес этой машины", "this machine's address"), cfg.port, cfg.token);
    }
    for (code, kind) in &codes {
        println!("  {code}   ({kind})");
    }
    println!("\n  {} {}", tr!("Данные:", "Data:"), dir.display());

    if needs_login(&cfg, &dir) {
        println!(
            "\n{} online-eye-server login",
            tr!("Вход в Telegram не выполнен. Выполните:", "Not signed in to Telegram. Run:")
        );
        println!("({} docker compose run --rm online-eye login)", tr!("в Docker:", "in Docker:"));
        std::future::pending::<()>().await;
    }
    let (client, updates) = connect(&dir, cfg.api_id);
    match client.is_authorized().await {
        Ok(true) => {}
        Ok(false) => {
            *srv.telegram.lock().unwrap() = "not_logged_in";
            println!("\n{} online-eye-server login", tr!("Сессия недействительна. Выполните:", "The session is invalid. Run:"));
            std::future::pending::<()>().await;
        }
        Err(e) => eprintln!(
            "{} ({})…",
            tr!("Telegram пока недоступен, продолжаю попытки", "Telegram is unreachable for now, retrying"),
            err_text(&e)
        ),
    }
    *srv.client.lock().unwrap() = Some(client);
    *srv.telegram.lock().unwrap() = "ok";
    let n = srv.targets.lock().unwrap().len();
    println!(
        "  {}\n",
        tr!(
            format!("Слежу за: {n} чел. Частота опроса подстраивается сама (старт — {} мс).", cfg.interval_ms),
            format!("Watching {n} people. Poll rate adapts by itself (starting at {} ms).", cfg.interval_ms)
        )
    );
    tokio::spawn(consume_updates(srv.clone(), updates));
    track_loop(srv).await;
    std::future::pending::<()>().await;
    Ok(())
}

fn usage() {
    if ru() {
        println!(
            "Online Eye Server {VERSION}\n\n\
             Команды:\n  \
             run        запуск слежки и API (по умолчанию; при первом запуске — вход в Telegram)\n  \
             login      вход в Telegram\n  \
             token      показать токен для приложения\n  \
             add @user  добавить человека\n  \
             list       список людей\n\n\
             Переменные: OE_DATA (папка данных, ./data), OE_PORT (8787), OE_INTERVAL_MS (стартовый интервал, 5000),\n\
             OE_TOKEN, OE_LANG (ru/en), TG_API_ID, TG_API_HASH"
        );
    } else {
        println!(
            "Online Eye Server {VERSION}\n\n\
             Commands:\n  \
             run        start tracking + API (default; signs in to Telegram on first launch)\n  \
             login      sign in to Telegram\n  \
             token      print the token for the app\n  \
             add @user  watch someone\n  \
             list       list watched people\n\n\
             Variables: OE_DATA (data folder, ./data), OE_PORT (8787), OE_INTERVAL_MS (starting interval, 5000),\n\
             OE_TOKEN, OE_LANG (ru/en), TG_API_ID, TG_API_HASH"
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = data_dir();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio");
    let handle = rt.handle().clone();
    let res = match args.get(1).map(String::as_str).unwrap_or("run") {
        "login" => rt.block_on(login(dir, false)),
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
                        return Err(tr!("Сначала выполните login", "Run login first").to_string());
                    }
                    let (client, _u) = connect(&dir, cfg.api_id);
                    let acc = AccountDir(dir.clone());
                    let srv = Srv {
                        hb: None,
                        pace_ms: Mutex::new(cfg.interval_ms),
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
                        println!(
                            "{}",
                            tr!(
                                format!("Добавлен: {name}. Перезапустите сервер, если он уже работает."),
                                format!("Added: {name}. Restart the server if it is already running.")
                            )
                        );
                    } else {
                        println!("{name} {}", tr!("уже в списке", "is already on the list"));
                    }
                    Ok(())
                })
            }
            None => Err(tr!("Использование:", "Usage:").to_string() + " online-eye-server add @username"),
        },
        _ => {
            usage();
            Ok(())
        }
    };
    if let Err(e) = res {
        eprintln!("{} {e}", tr!("Ошибка:", "Error:"));
        // Started by double-click: keep the window open so the message can be read.
        if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
            prompt(tr!("\nНажмите Enter, чтобы закрыть…", "\nPress Enter to close…"));
        }
        std::process::exit(1);
    }
}
