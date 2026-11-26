//! Discord presence tracking.
//!
//! The user creates a Discord bot, enables the Presence intent and invites it to
//! servers where the people they watch are members. We keep a gateway WebSocket
//! connection open and log each person's online/offline transitions, the same way
//! the Telegram side does. Discord exposes only online/idle/dnd/offline (no
//! "last seen" timestamp), and only for members of servers the bot shares.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use tokio::time::{interval, sleep, Instant};
use tokio_tungstenite::tungstenite::Message;

use crate::store::{now_ms, write_atomic, AccountDir, Event};
use crate::tracker::{self, Live, Obs, TState};

const GATEWAY: &str = "wss://gateway.discord.gg/?v=10&encoding=json";
const API: &str = "https://discord.com/api/v10";
const UA: &str = "DiscordBot (https://github.com/online-eye/online-eye, 1.0)";
// GUILDS (1<<0) | GUILD_PRESENCES (1<<8). Presence is a privileged intent.
const INTENTS: u64 = 1 | (1 << 8);

#[derive(Serialize, Deserialize, Clone)]
pub struct DTarget {
    /// Real Discord user id (snowflake). Kept as i64 — fits, but is unsafe as a JS number.
    pub did: i64,
    /// Small stable key the UI uses as the person's id (safe JS integer).
    pub key: i64,
    pub name: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default = "yes")]
    pub notify: bool,
    #[serde(default)]
    pub added: i64,
}
fn yes() -> bool {
    true
}

pub struct Discord {
    pub app: AppHandle,
    pub dir: AccountDir,
    pub targets: Mutex<Vec<DTarget>>,
    pub live: Mutex<HashMap<i64, TState>>, // by did
    pub fine: Mutex<HashMap<i64, &'static str>>, // did -> online/idle/dnd/offline
    pub guilds: Mutex<HashSet<i64>>,
    pub hb: Mutex<Option<i64>>,
    pub gen: AtomicU64,
    pub state: Mutex<&'static str>, // off / connecting / ok / bad_token / no_token / error
    pub me: Mutex<Option<String>>,  // bot name
    pub app_id: Mutex<Option<String>>, // application id, for the invite link
    pub wake: Notify,
}

fn ensure_tls() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

impl Discord {
    pub fn new(app: &AppHandle, base: &std::path::Path) -> Arc<Self> {
        let dir = AccountDir(base.join("discord"));
        let targets = dir.load_targets_as();
        let mut live = HashMap::new();
        for t in &targets {
            let log = dir.read_log(t.did);
            live.insert(t.did, TState { live: Live::Unknown, last: log.last().cloned(), reg: tracker::last_reg(&log) });
        }
        Arc::new(Self {
            app: app.clone(),
            hb: Mutex::new(dir.read_alive()),
            dir,
            targets: Mutex::new(targets),
            live: Mutex::new(live),
            fine: Mutex::new(HashMap::new()),
            guilds: Mutex::new(HashSet::new()),
            gen: AtomicU64::new(0),
            state: Mutex::new("off"),
            me: Mutex::new(None),
            app_id: Mutex::new(None),
            wake: Notify::new(),
        })
    }

    fn token(&self) -> Option<String> {
        let c = crate::tg::core(&self.app).cfg.lock().unwrap().discord_token.clone();
        (!c.is_empty()).then_some(c)
    }

    fn set_state(&self, s: &'static str) {
        *self.state.lock().unwrap() = s;
        self.push();
    }

    /// Sends the connection summary (state, bot name, server count) to the UI.
    fn push(&self) {
        let _ = self.app.emit("discord", status(self));
    }

    fn next_key(&self) -> i64 {
        self.targets.lock().unwrap().iter().map(|t| t.key).max().unwrap_or(0) + 1
    }

    fn watched(&self) -> Vec<i64> {
        self.targets.lock().unwrap().iter().map(|t| t.did).collect()
    }

    pub fn save(&self) {
        let t = self.targets.lock().unwrap();
        let _ = crate::store::save_json(&self.dir.targets(), &*t);
    }
}

/* ---------------- views for the UI ---------------- */

pub fn status_view(d: &Discord, did: i64) -> Value {
    let live = d.live.lock().unwrap();
    let fine = d.fine.lock().unwrap();
    let f = fine.get(&did).copied();
    match live.get(&did).map(|s| s.live) {
        Some(Live::Online { since, .. }) => json!({ "kind": "online", "d": f.unwrap_or("online"), "since": since }),
        Some(Live::Offline { .. }) => json!({ "kind": "offline", "d": "offline" }),
        _ => json!({ "kind": f.map_or("unknown", |_| "offline"), "d": f.unwrap_or("unknown") }),
    }
}

pub fn target_view(d: &Discord, t: &DTarget) -> Value {
    let reg = d.live.lock().unwrap().get(&t.did).and_then(|s| s.reg);
    json!({
        "id": t.key, "did": t.did.to_string(), "name": t.name, "username": t.username,
        "status": status_view(d, t.did), "reg": reg, "notify": t.notify,
        "avatar": t.avatar,
    })
}

pub fn list(d: &Discord) -> Value {
    let targets = d.targets.lock().unwrap().clone();
    Value::Array(targets.iter().map(|t| target_view(d, t)).collect())
}

pub fn status(d: &Discord) -> Value {
    json!({
        "state": *d.state.lock().unwrap(),
        "me": *d.me.lock().unwrap(),
        "app_id": *d.app_id.lock().unwrap(),
        "targets": d.targets.lock().unwrap().len(),
        "guilds": d.guilds.lock().unwrap().len(),
        "has_token": d.token().is_some(),
    })
}

/* ---------------- REST ---------------- */

fn rest_agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).build()
}

fn rest_get(token: &str, path: &str) -> Result<Value, (u16, String)> {
    let resp = rest_agent()
        .get(&format!("{API}{path}"))
        .set("Authorization", &format!("Bot {token}"))
        .set("User-Agent", UA)
        .call();
    match resp {
        Ok(r) => {
            let body = r.into_string().map_err(|_| (0, "read".to_string()))?;
            serde_json::from_str::<Value>(&body).map_err(|_| (0, "bad json".into()))
        }
        Err(ureq::Error::Status(code, r)) => Err((code, r.into_string().unwrap_or_default())),
        Err(_) => Err((0, "network".into())),
    }
}

fn err_code(code: u16) -> String {
    match code {
        401 => "Неверный токен бота".into(),
        403 => "Боту не хватает прав".into(),
        404 => "Пользователь с таким ID не найден".into(),
        429 => "Discord просит подождать, попробуйте позже".into(),
        0 => "Нет соединения с Discord".into(),
        c => format!("Discord вернул ошибку {c}"),
    }
}

/// Validates the bot token (GET /users/@me). Returns the bot's name.
pub fn check_token(token: &str) -> Result<String, String> {
    let me = rest_get(token, "/users/@me").map_err(|(c, _)| err_code(c))?;
    let name = me["username"].as_str().unwrap_or("бот").to_string();
    Ok(name)
}

fn avatar_url(id: i64, hash: &str) -> String {
    // .png also works for animated avatars (first frame) — matches the data: URI below.
    format!("https://cdn.discordapp.com/avatars/{id}/{hash}.png?size=128")
}

fn fetch_avatar(url: &str) -> Option<String> {
    let resp = rest_agent().get(url).set("User-Agent", UA).call().ok()?;
    let mut bytes = Vec::new();
    use std::io::Read;
    resp.into_reader().take(2_000_000).read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty()).then(|| format!("data:image/png;base64,{}", B64.encode(bytes)))
}

fn display_name(u: &Value) -> String {
    u["global_name"].as_str().filter(|s| !s.is_empty()).map(str::to_string).or_else(|| {
        u["username"].as_str().map(str::to_string)
    }).unwrap_or_else(|| "Пользователь".into())
}

/// Adds a person by numeric Discord user id.
pub fn add(d: &Discord, query: &str) -> Result<Value, String> {
    let token = d.token().ok_or("Сначала подключите бота Discord")?;
    // Accepts a bare id, a mention like <@123…> or a link like discord.com/users/123…
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    let did: i64 = (15..=21)
        .contains(&digits.len())
        .then(|| digits.parse().ok())
        .flatten()
        .ok_or_else(|| {
            "Введите числовой ID пользователя. В Discord включите «Режим разработчика» (Настройки → Расширенные), затем правой кнопкой по человеку → «Копировать ID».".to_string()
        })?;
    if d.targets.lock().unwrap().iter().any(|t| t.did == did) {
        return Err("Этот человек уже в списке".into());
    }
    let u = rest_get(&token, &format!("/users/{did}")).map_err(|(c, _)| err_code(c))?;
    if u["bot"].as_bool() == Some(true) {
        return Err("Это бот — у ботов нет обычного статуса".into());
    }
    let avatar = u["avatar"].as_str().map(|h| avatar_url(did, h)).and_then(|url| fetch_avatar(&url));
    if let Some(data) = &avatar {
        let _ = write_atomic(&d.dir.avatar(did), &B64.decode(data.split_once(',').map(|x| x.1).unwrap_or("")).unwrap_or_default());
    }
    let t = DTarget {
        did,
        key: d.next_key(),
        name: display_name(&u),
        username: u["username"].as_str().map(str::to_string),
        avatar,
        notify: true,
        added: now_ms(),
    };
    {
        let mut targets = d.targets.lock().unwrap();
        targets.push(t.clone());
    }
    d.live
        .lock()
        .unwrap()
        .insert(did, {
            let log = d.dir.read_log(did);
            TState { live: Live::Unknown, last: log.last().cloned(), reg: tracker::last_reg(&log) }
        });
    d.save();
    d.wake.notify_one();
    Ok(target_view(d, &t))
}

pub fn remove(d: &Discord, key: i64) {
    let did = d.targets.lock().unwrap().iter().find(|t| t.key == key).map(|t| t.did);
    d.targets.lock().unwrap().retain(|t| t.key != key);
    if let Some(did) = did {
        d.live.lock().unwrap().remove(&did);
        d.fine.lock().unwrap().remove(&did);
    }
    d.save();
}

pub fn set_notify(d: &Discord, key: i64, on: bool) {
    let mut t = d.targets.lock().unwrap();
    if let Some(x) = t.iter_mut().find(|t| t.key == key) {
        x.notify = on;
    }
    drop(t);
    d.save();
}

fn did_of(d: &Discord, key: i64) -> Option<i64> {
    d.targets.lock().unwrap().iter().find(|t| t.key == key).map(|t| t.did)
}

pub fn read_log(d: &Discord, key: i64) -> Vec<Event> {
    did_of(d, key).map(|did| d.dir.read_log(did)).unwrap_or_default()
}

pub fn clear_log(d: &Discord, key: i64) {
    if let Some(did) = did_of(d, key) {
        d.dir.clear_log(did);
        if let Some(st) = d.live.lock().unwrap().get_mut(&did) {
            st.last = None;
            st.reg = None;
        }
    }
}

/* ---------------- presence tracking ---------------- */

fn map_status(s: &str) -> (bool, &'static str) {
    match s {
        "online" => (true, "online"),
        "idle" => (true, "idle"),
        "dnd" => (true, "dnd"),
        _ => (false, "offline"),
    }
}

fn observe(d: &Arc<Discord>, did: i64, status: &str) {
    if !d.targets.lock().unwrap().iter().any(|t| t.did == did) {
        return;
    }
    let (online, fine) = map_status(status);
    d.fine.lock().unwrap().insert(did, fine);
    let now = now_ms();
    let hb = *d.hb.lock().unwrap();
    let (events, came_online) = {
        let mut live = d.live.lock().unwrap();
        let st = live.entry(did).or_insert(TState { live: Live::Unknown, last: None, reg: None });
        // Like Telegram: no "came online" alert for the first status after (re)start.
        let was_unknown = matches!(st.live, Live::Unknown);
        let obs = if online { Obs::Online(now + 600_000) } else { Obs::Offline(now) };
        let ev = tracker::step(st, obs, now, hb);
        for e in &ev {
            if e.k != "hidden" {
                st.reg = Some(e.t);
            }
        }
        let came = !was_unknown && ev.iter().any(|e| e.k == "on");
        (ev, came)
    };
    // Copy what we need and release the lock before emitting / touching the tray
    // (refresh_tray locks `targets` and `live` again).
    let target = d.targets.lock().unwrap().iter().find(|t| t.did == did).cloned();
    let Some(t) = target else { return };
    if !events.is_empty() {
        d.dir.append(did, &events);
        for e in &events {
            let _ = d.app.emit("discord_log", json!({ "id": t.key, "event": e }));
        }
    }
    // Always push the live status (fine state may change without an on/off event).
    let reg = d.live.lock().unwrap().get(&did).and_then(|s| s.reg);
    let _ = d.app.emit("discord_status", json!({ "id": t.key, "status": status_view(d, did), "reg": reg }));
    if came_online && t.notify {
        crate::notify::generic(&d.app, &format!("{} в сети", t.name), "Discord · Online Eye");
    }
    crate::refresh_tray(&d.app);
}

/// Names of watched Discord people who are online right now (for the tray).
#[cfg_attr(mobile, allow(dead_code))]
pub fn online_names(d: &Discord) -> Vec<String> {
    let live = d.live.lock().unwrap();
    d.targets
        .lock()
        .unwrap()
        .iter()
        .filter(|t| matches!(live.get(&t.did).map(|s| s.live), Some(Live::Online { .. })))
        .map(|t| t.name.clone())
        .collect()
}

pub fn start(app: &AppHandle) {
    ensure_tls();
    let core = crate::tg::core(app);
    let d = core.discord.clone();
    let gen = d.gen.fetch_add(1, SeqCst) + 1;
    if d.token().is_none() {
        d.set_state("no_token");
        return;
    }
    tauri::async_runtime::spawn(gateway_loop(d, gen));
}

async fn gateway_loop(d: Arc<Discord>, gen: u64) {
    let mut backoff = 1u64;
    let mut idents: VecDeque<Instant> = VecDeque::new();
    let day = Duration::from_secs(86_400);
    loop {
        if d.gen.load(SeqCst) != gen {
            return;
        }
        // Discord resets a bot's token after 1000 IDENTIFYs in 24 h — stay well below.
        while idents.front().is_some_and(|t| t.elapsed() >= day) {
            idents.pop_front();
        }
        if idents.len() >= 900 {
            d.set_state("error");
            let wait = day.saturating_sub(idents.front().map_or(day, |t| t.elapsed()));
            sleep(wait.min(Duration::from_secs(600))).await;
            continue;
        }
        d.set_state("connecting");
        match connect_once(&d, gen, &mut idents).await {
            Ok(_) => backoff = 1,
            Err(e) => {
                // Fatal: wrong token / Presence Intent not enabled. Wait for new settings.
                if e == "bad_token" || e == "no_intent" {
                    d.set_state(if e == "bad_token" { "bad_token" } else { "no_intent" });
                    return;
                }
                d.set_state("error");
            }
        }
        if d.gen.load(SeqCst) != gen {
            return;
        }
        sleep(Duration::from_secs(backoff)).await;
        backoff = (backoff * 2).min(30);
    }
}

fn identify(token: &str) -> String {
    json!({
        "op": 2,
        "d": {
            "token": token,
            "intents": INTENTS,
            "properties": { "os": "online-eye", "browser": "online-eye", "device": "online-eye" }
        }
    })
    .to_string()
}

/// Asks Discord for the watched people's presences in one guild, or in all of them.
async fn request_members(write: &mut (impl SinkExt<Message> + Unpin), d: &Discord, only: Option<i64>) -> bool {
    let ids: Vec<String> = d.watched().iter().map(|x| x.to_string()).collect();
    if ids.is_empty() {
        return true;
    }
    let guilds: Vec<i64> = match only {
        Some(g) => vec![g],
        None => d.guilds.lock().unwrap().iter().copied().collect(),
    };
    for g in guilds {
        let msg = json!({ "op": 8, "d": { "guild_id": g.to_string(), "user_ids": ids, "presences": true } }).to_string();
        if write.send(Message::Text(msg.into())).await.is_err() {
            return false;
        }
    }
    true
}

async fn connect_once(d: &Arc<Discord>, gen: u64, idents: &mut VecDeque<Instant>) -> Result<(), String> {
    let token = d.token().ok_or("no_token")?;
    let (ws, _) = tokio_tungstenite::connect_async(GATEWAY).await.map_err(|_| "connect".to_string())?;
    let (mut write, mut read) = ws.split();
    d.guilds.lock().unwrap().clear();

    // HELLO
    let hello = match read.next().await {
        Some(Ok(Message::Text(t))) => serde_json::from_str::<Value>(&t).map_err(|_| "hello".to_string())?,
        _ => return Err("hello".into()),
    };
    let interval_ms = hello["d"]["heartbeat_interval"].as_u64().unwrap_or(41250);

    write.send(Message::Text(identify(&token).into())).await.map_err(|_| "send".to_string())?;
    idents.push_back(Instant::now());

    let mut hb = interval(Duration::from_millis(interval_ms));
    hb.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_seq: Option<i64> = None;
    let mut last_alive = Instant::now();
    // A heartbeat that was never acknowledged means a dead ("zombie") connection.
    let mut acked = true;

    loop {
        if d.gen.load(SeqCst) != gen {
            return Ok(());
        }
        tokio::select! {
            _ = hb.tick() => {
                if !acked {
                    return Err("zombie".into());
                }
                acked = false;
                let m = json!({ "op": 1, "d": last_seq }).to_string();
                if write.send(Message::Text(m.into())).await.is_err() {
                    return Err("hb".into());
                }
            }
            _ = d.wake.notified() => {
                request_members(&mut write, d, None).await;
            }
            msg = read.next() => {
                let msg = match msg {
                    Some(Ok(m)) => m,
                    _ => return Err("closed".into()),
                };
                let text = match msg {
                    Message::Text(t) => t.to_string(),
                    Message::Close(f) => {
                        return Err(match f.map(|f| u16::from(f.code)) {
                            Some(4004) => "bad_token".into(),
                            Some(4013) | Some(4014) => "no_intent".into(),
                            _ => "closed".into(),
                        })
                    }
                    Message::Ping(p) => { let _ = write.send(Message::Pong(p)).await; continue; }
                    _ => continue,
                };
                let v: Value = match serde_json::from_str(&text) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if let Some(s) = v["s"].as_i64() {
                    last_seq = Some(s);
                }
                match v["op"].as_u64().unwrap_or(99) {
                    0 => {
                        let t = v["t"].as_str().unwrap_or("");
                        if let Some(g) = dispatch(d, t, &v["d"]) {
                            request_members(&mut write, d, Some(g)).await;
                        }
                        if t == "READY" {
                            d.set_state("ok");
                        }
                    }
                    1 => {
                        let m = json!({ "op": 1, "d": last_seq }).to_string();
                        let _ = write.send(Message::Text(m.into())).await;
                    }
                    11 => acked = true,
                    7 | 9 => return Ok(()), // reconnect / invalid session -> fresh connect
                    _ => {}
                }
            }
        }
        if last_alive.elapsed() >= Duration::from_secs(60) {
            last_alive = Instant::now();
            d.dir.write_alive(now_ms());
        }
    }
}

/// Handles a dispatch event. Returns a guild whose watched members to request.
fn dispatch(d: &Arc<Discord>, t: &str, data: &Value) -> Option<i64> {
    match t {
        "READY" => {
            let u = &data["user"];
            let name = u["global_name"].as_str().or(u["username"].as_str()).map(str::to_string);
            *d.me.lock().unwrap() = name;
            *d.app_id.lock().unwrap() = data["application"]["id"].as_str().or(u["id"].as_str()).map(str::to_string);
            None
        }
        "GUILD_CREATE" => {
            let id = data["id"].as_str().and_then(|s| s.parse::<i64>().ok());
            if let Some(id) = id {
                d.guilds.lock().unwrap().insert(id);
            }
            update_users(d, data["members"].as_array());
            update_presences(d, data["presences"].as_array());
            d.push();
            id
        }
        "GUILD_DELETE" => {
            // Bot was removed from a server (or it went unavailable).
            if data["unavailable"].as_bool() != Some(true) {
                if let Some(id) = data["id"].as_str().and_then(|s| s.parse::<i64>().ok()) {
                    d.guilds.lock().unwrap().remove(&id);
                }
            }
            d.push();
            None
        }
        "GUILD_MEMBERS_CHUNK" => {
            update_users(d, data["members"].as_array());
            update_presences(d, data["presences"].as_array());
            // Discord lists presences only for people who are not offline: a
            // watched member that came back without one is offline right now.
            let with_presence: HashSet<i64> = data["presences"]
                .as_array()
                .map(|a| a.iter().filter_map(|p| p["user"]["id"].as_str().and_then(|s| s.parse().ok())).collect())
                .unwrap_or_default();
            let watched: HashSet<i64> = d.watched().into_iter().collect();
            if let Some(members) = data["members"].as_array() {
                for m in members {
                    if let Some(did) = m["user"]["id"].as_str().and_then(|s| s.parse::<i64>().ok()) {
                        if watched.contains(&did) && !with_presence.contains(&did) {
                            observe(d, did, "offline");
                        }
                    }
                }
            }
            None
        }
        "PRESENCE_UPDATE" => {
            if let (Some(did), Some(status)) = (data["user"]["id"].as_str().and_then(|s| s.parse::<i64>().ok()), data["status"].as_str()) {
                observe(d, did, status);
            }
            None
        }
        _ => None,
    }
}

fn update_presences(d: &Arc<Discord>, arr: Option<&Vec<Value>>) {
    let watched: HashSet<i64> = d.watched().into_iter().collect();
    if let Some(list) = arr {
        for p in list {
            if let (Some(did), Some(status)) = (p["user"]["id"].as_str().and_then(|s| s.parse::<i64>().ok()), p["status"].as_str()) {
                if watched.contains(&did) {
                    observe(d, did, status);
                }
            }
        }
    }
}

fn update_users(d: &Arc<Discord>, arr: Option<&Vec<Value>>) {
    let Some(list) = arr else { return };
    let mut changed = false;
    {
        let mut targets = d.targets.lock().unwrap();
        for m in list {
            let u = &m["user"];
            let Some(did) = u["id"].as_str().and_then(|s| s.parse::<i64>().ok()) else { continue };
            if let Some(t) = targets.iter_mut().find(|t| t.did == did) {
                let name = display_name(u);
                if !name.is_empty() && t.name != name {
                    t.name = name;
                    changed = true;
                }
                if let Some(un) = u["username"].as_str() {
                    if t.username.as_deref() != Some(un) {
                        t.username = Some(un.to_string());
                        changed = true;
                    }
                }
            }
        }
    }
    if changed {
        d.save();
        let _ = d.app.emit("discord_targets", ());
    }
}

/* ---------------- AccountDir helper for i64 did keys ---------------- */

impl AccountDir {
    /// Loads Discord targets (their own shape) from this directory.
    pub fn load_targets_as(&self) -> Vec<DTarget> {
        crate::store::load_json(&self.targets())
    }
}

