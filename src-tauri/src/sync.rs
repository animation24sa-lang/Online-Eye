//! Sync with Online Eye Server (24/7 journal on an always-on machine).
//! The app pushes its list of people and pulls the server journal into
//! `logs/<id>.remote.jsonl`; the UI shows the union of both journals.

use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::api::TargetIn;
use crate::store::{self, now_ms, AccountDir, Event};
use crate::tg::core;

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
pub struct RemoteState {
    /// When this person's server journal was last fetched.
    pub at: i64,
    /// Ignore server events before this moment (set when the local journal is cleared).
    pub floor: i64,
}

pub type RemoteMap = HashMap<i64, RemoteState>;

pub fn load_state(acc: &AccountDir) -> RemoteMap {
    store::load_json(&acc.remote_state_path())
}

pub fn save_state(acc: &AccountDir, m: &RemoteMap) {
    let _ = store::save_json(&acc.remote_state_path(), m);
}

pub fn normalize_url(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.starts_with("http://") || u.starts_with("https://") {
        u.to_string()
    } else {
        format!("http://{u}")
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).build()
}

fn http_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(401, _) => "Сервер отклонил токен".into(),
        ureq::Error::Status(code, r) => {
            let msg = r.into_string().ok().and_then(|b| serde_json::from_str::<Value>(&b).ok()).and_then(|v| v["error"].as_str().map(str::to_string));
            msg.unwrap_or_else(|| format!("Сервер ответил ошибкой {code}"))
        }
        ureq::Error::Transport(_) => "Сервер недоступен — проверьте адрес и что он запущен".into(),
    }
}

fn get(url: &str, token: &str) -> Result<Value, String> {
    let body = agent()
        .get(url)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(http_err)?
        .into_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|_| "Это не сервер Online Eye".to_string())
}

/// Checks a server address + token; returns its status JSON.
pub fn check(url: &str, token: &str) -> Result<Value, String> {
    let v = get(&format!("{}/api/status", normalize_url(url)), token.trim())?;
    if v["ok"].as_bool() != Some(true) {
        return Err("Это не сервер Online Eye".into());
    }
    Ok(v)
}

pub fn remove_remote(app: &AppHandle, id: i64) {
    let (on, url, token) = settings(app);
    if !on {
        return;
    }
    std::thread::spawn(move || {
        let _ = agent()
            .delete(&format!("{}/api/targets/{id}", normalize_url(&url)))
            .set("Authorization", &format!("Bearer {token}"))
            .call();
    });
}

fn settings(app: &AppHandle) -> (bool, String, String) {
    let core = core(app);
    let c = core.cfg.lock().unwrap();
    let s = &c.settings;
    (s.server_on && !s.server_url.is_empty() && c.me.is_some(), s.server_url.clone(), s.server_token.clone())
}

/// What one round brought back from the other device.
struct Round {
    changed: Vec<i64>,
    theirs: Vec<TargetIn>,
    their_removed: HashMap<i64, i64>,
    rejected: Vec<i64>,
}

/// One sync round with the other device / server:
/// 1. push our people, 2. pull their people (+ who they removed), 3. pull new journal events.
/// Returns ids whose journal changed.
pub async fn sync_once(app: &AppHandle) -> Result<Vec<i64>, String> {
    let (on, url, token) = settings(app);
    if !on {
        return Ok(Vec::new());
    }
    let core = core(app);
    let acc = core.acc.lock().unwrap().clone().ok_or("Нет аккаунта")?;
    let targets: Vec<_> = core.targets.lock().unwrap().iter().filter(|t| !t.guest).cloned().collect();
    let acc2 = acc.clone();
    let res = tauri::async_runtime::spawn_blocking(move || -> Result<Round, String> {
        let acc = acc2;
        let base = normalize_url(&url);
        let auth = format!("Bearer {}", token.trim());
        let list: Vec<Value> = targets
            .iter()
            .map(|t| json!({ "id": t.id, "access_hash": t.access_hash, "username": t.username, "name": t.name, "added": t.added }))
            .collect();
        let put = agent()
            .put(&format!("{base}/api/targets"))
            .set("Authorization", &auth)
            .set("Content-Type", "application/json")
            .send_string(&Value::Array(list).to_string())
            .map_err(http_err)?
            .into_string()
            .unwrap_or_default();
        let rejected: Vec<i64> = serde_json::from_str::<Value>(&put)
            .ok()
            .and_then(|v| serde_json::from_value(v["rejected"].clone()).ok())
            .unwrap_or_default();

        // Their list. Old servers answer with a bare array without access hashes.
        let tv = get(&format!("{base}/api/targets"), &token)?;
        let (theirs, their_removed) = if tv.is_object() {
            (
                serde_json::from_value::<Vec<TargetIn>>(tv["targets"].clone()).unwrap_or_default(),
                serde_json::from_value::<HashMap<i64, i64>>(tv["removed"].clone()).unwrap_or_default(),
            )
        } else {
            (Vec::new(), HashMap::new())
        };

        let mut state = load_state(&acc);
        let mut changed = Vec::new();
        for t in &targets {
            let st = state.get(&t.id).copied().unwrap_or_default();
            let last = acc.read_remote(t.id).last().map(|e| e.t).unwrap_or(0);
            let since = last.max(st.floor);
            let v = get(&format!("{base}/api/log/{}?since={since}", t.id), &token)?;
            let events: Vec<Event> = serde_json::from_value(v["events"].clone()).unwrap_or_default();
            let fresh: Vec<Event> = events.into_iter().filter(|e| e.t > since).collect();
            if !fresh.is_empty() {
                acc.append_remote(t.id, &fresh);
                changed.push(t.id);
            }
            state.insert(t.id, RemoteState { at: v["now"].as_i64().unwrap_or_else(now_ms), floor: st.floor });
        }
        save_state(&acc, &state);
        Ok(Round { changed, theirs, their_removed, rejected })
    })
    .await
    .map_err(|_| "Внутренняя ошибка синхронизации".to_string())?;

    let res = match res {
        Ok(round) => {
            // People removed on the other device after we added them: drop them here too.
            let mine: Vec<(i64, i64)> = core.targets.lock().unwrap().iter().map(|t| (t.id, t.added)).collect();
            let mut list_changed = false;
            for (id, added) in mine {
                let gone = round.rejected.contains(&id) || round.their_removed.get(&id).is_some_and(|&r| added < r);
                if gone {
                    crate::remove_local(app, id);
                    list_changed = true;
                }
            }
            // People the other device has and we don't.
            let (added, _, _) = crate::host::import(app, round.theirs).await;
            if list_changed && added.is_empty() {
                let _ = app.emit("targets", ());
            }
            Ok(round.changed)
        }
        Err(e) => Err(e),
    };

    let mut status = core.sync.lock().unwrap();
    match &res {
        Ok(_) => {
            status.last_ok = Some(now_ms());
            status.error = None;
        }
        Err(e) => status.error = Some(e.clone()),
    }
    drop(status);
    if let Ok(ids) = &res {
        if !ids.is_empty() {
            let _ = app.emit("synced", json!({ "ids": ids }));
        }
    }
    let _ = acc;
    res
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let _ = sync_once(&app).await;
            let core = core(&app);
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(45)) => {}
                _ = core.sync_wake.notified() => {}
            }
        }
    });
}
