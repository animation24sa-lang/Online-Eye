//! "Work as a server": this device shares its journal and list of people with the
//! user's other devices (ideally over Tailscale), using the same API as Online Eye Server.

use std::net::IpAddr;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

use grammers_tl_types as tl;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::api::{self, Host, TargetIn};
use crate::store::{now_ms, Target};
use crate::tg::{self, core};
use crate::tracker::{self, Live};

/* ---------------- people from another device ---------------- */

/// Checks a person sent by another device with *this* device's Telegram session
/// (access hashes are per account) and re-resolves by username if needed.
pub async fn validate(app: &AppHandle, t: &TargetIn) -> Option<(Target, Option<tl::enums::UserStatus>)> {
    let core = core(app);
    if core.cfg.lock().unwrap().me.is_none() || core.sync_skip.lock().unwrap().contains(&t.id) {
        return None;
    }
    let client = tg::client(app).ok()?;
    let req = tl::functions::users::GetUsers {
        id: vec![tl::enums::InputUser::User(tl::types::InputUser { user_id: t.id, access_hash: t.access_hash })],
    };
    if let Ok(users) = tg::call(&client, &req).await {
        for u in users {
            if let tl::enums::User::User(u) = u {
                if u.id == t.id {
                    if let Some(x) = tg::target_from(&u) {
                        return Some((x, u.status.clone()));
                    }
                }
            }
        }
    }
    if let Some(un) = &t.username {
        if let Ok((x, st)) = crate::resolve(app, un.clone(), false).await {
            if x.id == t.id {
                return Some((x, st));
            }
        }
    }
    // Don't retry hopeless entries every sync round.
    core.sync_skip.lock().unwrap().insert(t.id);
    None
}

/// Adds people another device knows about. `rejected` = removed here after they were added there.
pub async fn import(app: &AppHandle, incoming: Vec<TargetIn>) -> (Vec<i64>, Vec<i64>, Vec<i64>) {
    let core = core(app);
    let Some(acc) = core.acc.lock().unwrap().clone() else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let known: Vec<i64> = core.targets.lock().unwrap().iter().map(|t| t.id).collect();
    let removed = acc.load_removed();
    let (mut added, mut failed, mut rejected) = (Vec::new(), Vec::new(), Vec::new());
    for t in incoming.into_iter().filter(|t| t.id > 0 && !known.contains(&t.id)) {
        if removed.get(&t.id).is_some_and(|&r| t.added <= r) {
            rejected.push(t.id);
            continue;
        }
        match validate(app, &t).await {
            Some((mut target, status)) => {
                if t.added > 0 {
                    target.added = t.added;
                }
                if crate::add_resolved(app, target, status).is_ok() {
                    added.push(t.id);
                }
            }
            None => failed.push(t.id),
        }
    }
    if !added.is_empty() {
        let _ = app.emit("targets", ());
    }
    (added, failed, rejected)
}

/* ---------------- the built-in server ---------------- */

pub struct AppHost(pub AppHandle);

impl Host for AppHost {
    fn token(&self) -> String {
        core(&self.0).cfg.lock().unwrap().settings.host_token.clone()
    }

    fn status(&self) -> Value {
        let core = core(&self.0);
        let c = core.cfg.lock().unwrap().clone();
        let telegram = if c.me.is_none() {
            "not_logged_in"
        } else if core.net.load(SeqCst) {
            "ok"
        } else {
            "offline"
        };
        let n = core.targets.lock().unwrap().iter().filter(|t| !t.guest).count();
        json!({
            "ok": true,
            "kind": "app",
            "device": if core.mobile { "Android" } else { "Windows" },
            "version": env!("CARGO_PKG_VERSION"),
            "telegram": telegram,
            "me": c.me,
            "targets": n,
            "interval_ms": if c.poll_ms == 0 { 2_000 } else { c.poll_ms },
            "now": now_ms(),
        })
    }

    fn targets(&self) -> Value {
        let core = core(&self.0);
        let targets: Vec<Target> = core.targets.lock().unwrap().iter().filter(|t| !t.guest).cloned().collect();
        let removed = core.acc.lock().unwrap().as_ref().map(|a| a.load_removed()).unwrap_or_default();
        let live = core.live.lock().unwrap();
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
        json!({ "targets": list, "removed": removed })
    }

    fn upsert(&self, list: Vec<TargetIn>) -> Value {
        let (added, failed, rejected) = tauri::async_runtime::block_on(import(&self.0, list));
        json!({ "added": added.len(), "failed": failed, "rejected": rejected })
    }

    fn add_query(&self, query: &str) -> Result<i64, String> {
        let app = self.0.clone();
        let q = query.trim().trim_start_matches('@').to_string();
        let id = tauri::async_runtime::block_on(async move {
            let phone = q.starts_with('+');
            let (t, st) = crate::resolve(&app, q, phone).await?;
            let id = t.id;
            crate::add_resolved(&app, t, st)?;
            Ok::<i64, String>(id)
        })?;
        let _ = self.0.emit("targets", ());
        Ok(id)
    }

    fn remove(&self, id: i64) {
        crate::remove_local(&self.0, id);
        let _ = self.0.emit("targets", ());
    }

    fn log(&self, id: i64, since: i64) -> Value {
        let core = core(&self.0);
        let events: Vec<_> = core
            .acc
            .lock()
            .unwrap()
            .as_ref()
            .map(|a| a.read_log(id))
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.t > since)
            .collect();
        let online = matches!(core.live.lock().unwrap().get(&id).map(|s| s.live), Some(Live::Online { .. }));
        json!({ "events": events, "online": online, "now": now_ms() })
    }
}

/// Short, easy-to-type token: xxxx-xxxx-xxxx (≈60 bits).
pub fn new_token() -> String {
    const ABC: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut b = [0u8; 12];
    if getrandom::getrandom(&mut b).is_err() {
        let t = now_ms() as u64;
        for (i, x) in b.iter_mut().enumerate() {
            *x = (t >> (i * 5)) as u8;
        }
    }
    let s: String = b.iter().map(|x| ABC[*x as usize % ABC.len()] as char).collect();
    format!("{}-{}-{}", &s[0..4], &s[4..8], &s[8..12])
}

/// Starts, restarts or stops the built-in server according to the settings.
pub fn apply(app: &AppHandle) {
    let core = core(app);
    if let Some(s) = core.host.lock().unwrap().take() {
        s.unblock();
    }
    *core.host_err.lock().unwrap() = None;
    let (on, port, guest) = {
        let mut c = core.cfg.lock().unwrap();
        if c.settings.host_on && c.settings.host_token.is_empty() {
            c.settings.host_token = new_token();
            drop(c);
            let _ = core.save_cfg();
            c = core.cfg.lock().unwrap();
        }
        (c.settings.host_on, c.settings.host_port, c.me.is_none())
    };
    if !on || guest {
        return;
    }
    let port = if port == 0 { 8787 } else { port };
    match api::start(port, Arc::new(AppHost(app.clone()))) {
        Ok(s) => *core.host.lock().unwrap() = Some(s),
        Err(e) => *core.host_err.lock().unwrap() = Some(e),
    }
}

/* ---------------- addresses & connect code ---------------- */

#[derive(Serialize)]
pub struct Addr {
    pub ip: String,
    /// "tailscale", "lan" or "other"
    pub kind: &'static str,
}

/// IPv4 addresses of this device, Tailscale first.
pub fn addresses() -> Vec<Addr> {
    let mut out: Vec<Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            IpAddr::V4(v) if !v.is_loopback() && !v.is_link_local() && !v.is_unspecified() => {
                let o = v.octets();
                let kind = if o[0] == 100 && (64..128).contains(&o[1]) {
                    "tailscale"
                } else if v.is_private() {
                    "lan"
                } else {
                    "other"
                };
                Some(Addr { ip: v.to_string(), kind })
            }
            _ => None,
        })
        .collect();
    out.sort_by_key(|a| match a.kind {
        "tailscale" => 0,
        "lan" => 1,
        _ => 2,
    });
    out.dedup_by(|a, b| a.ip == b.ip);
    out
}

#[derive(Serialize)]
pub struct HostInfo {
    pub on: bool,
    pub running: bool,
    pub port: u16,
    pub token: String,
    pub error: Option<String>,
    pub addrs: Vec<Addr>,
    /// "http://IP:PORT#TOKEN" for the best address (Tailscale if present).
    pub code: Option<String>,
}

pub fn info(app: &AppHandle) -> HostInfo {
    let core = core(app);
    let s = core.cfg.lock().unwrap().settings.clone();
    let port = if s.host_port == 0 { 8787 } else { s.host_port };
    let addrs = addresses();
    let code = addrs.first().map(|a| format!("http://{}:{}#{}", a.ip, port, s.host_token));
    let running = core.host.lock().unwrap().is_some();
    let error = core.host_err.lock().unwrap().clone();
    HostInfo { on: s.host_on, running, port, token: s.host_token, error, addrs, code }
}

/// Sends the connect code to the user's own "Saved Messages" in Telegram,
/// so it can be copied on the other device instead of retyping it.
pub async fn send_to_saved(app: &AppHandle, text: String) -> Result<(), String> {
    let client = tg::client(app)?;
    let mut rnd = [0u8; 8];
    let _ = getrandom::getrandom(&mut rnd);
    let req = tl::functions::messages::SendMessage {
        no_webpage: true,
        silent: false,
        background: false,
        clear_draft: false,
        noforwards: false,
        update_stickersets_order: false,
        invert_media: false,
        allow_paid_floodskip: false,
        peer: tl::enums::InputPeer::PeerSelf,
        reply_to: None,
        message: text,
        random_id: i64::from_le_bytes(rnd),
        reply_markup: None,
        entities: None,
        schedule_date: None,
        schedule_repeat_period: None,
        send_as: None,
        quick_reply_shortcut: None,
        effect: None,
        allow_paid_stars: None,
        suggested_post: None,
        rich_message: None,
    };
    tg::call(&client, &req).await.map(|_| ()).map_err(|e| tg::err_text(&e))
}
