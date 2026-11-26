#[cfg(target_os = "android")]
mod android;
mod api;
mod discord;
mod guest;
mod host;
mod notify;
mod session;
mod sound;
mod store;
mod sync;
mod tg;
mod tracker;

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use grammers_client::client::{LoginToken, PasswordToken};
use grammers_client::SignInError;
use grammers_tl_types as tl;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use store::{now_ms, AccountDir, Config, Event, Me, Settings, Target};
use tg::{core, TargetView};
use tracker::{StatusView, TState};

/// Shared application state.
pub struct Core {
    pub dir: PathBuf,
    pub mobile: bool,
    pub cfg: Mutex<Config>,
    pub acc: Mutex<Option<AccountDir>>,
    pub targets: Mutex<Vec<Target>>,
    pub live: Mutex<HashMap<i64, TState>>,
    pub client: Mutex<Option<grammers_client::Client>>,
    pub login: tokio::sync::Mutex<Login>,
    pub gen: AtomicU64,
    pub wake: Notify,
    pub net: AtomicBool,
    /// End of a pause Telegram asked for (ms), 0 if none.
    pub flood_until: std::sync::atomic::AtomicI64,
    /// The app is on screen (fast polling) vs hidden (slow polling).
    pub fg: AtomicBool,
    pub hb: Mutex<Option<i64>>,
    pub contacts: Mutex<HashMap<i64, Target>>,
    pub sync: Mutex<SyncStatus>,
    pub sync_wake: Notify,
    /// Built-in server ("work as a server"), if running.
    pub host: Mutex<Option<Arc<tiny_http::Server>>>,
    pub host_err: Mutex<Option<String>>,
    /// People from other devices that could not be validated (not retried this run).
    pub sync_skip: Mutex<std::collections::HashSet<i64>>,
    /// Discord presence tracking (independent of the Telegram account).
    pub discord: Arc<discord::Discord>,
}

#[derive(Default, Clone, Serialize)]
pub struct SyncStatus {
    pub last_ok: Option<i64>,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Login {
    token: Option<LoginToken>,
    pw: Option<PasswordToken>,
    phone: String,
}

impl Core {
    fn save_cfg(&self) -> Result<(), String> {
        let cfg = self.cfg.lock().unwrap().clone();
        store::save_json(&self.dir.join("config.json"), &cfg)
    }
}

/// Runs a future on its own task so a panic inside a library call
/// turns into an error message instead of a stuck UI.
async fn guarded<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: Future<Output = Result<T, String>> + Send + 'static,
{
    tauri::async_runtime::spawn(f)
        .await
        .map_err(|_| "Внутренняя ошибка, попробуйте ещё раз".to_string())?
}

/* ---------------- state for the UI ---------------- */

#[derive(Serialize, Clone)]
struct StateView {
    stage: &'static str,
    platform: &'static str,
    me: Option<Me>,
    guest: bool,
    has_api: bool,
    settings: Settings,
    version: &'static str,
    phone: Option<String>,
    hint: Option<String>,
    custom_sound: bool,
}

async fn state_view(app: &AppHandle) -> StateView {
    let core = core(app);
    let login = core.login.lock().await;
    let cfg = core.cfg.lock().unwrap().clone();
    let has_api = tg::api(&core).is_some();
    let stage = if cfg.me.is_some() && has_api {
        "ready"
    } else if cfg.guest {
        "ready"
    } else if !has_api {
        "api"
    } else if login.pw.is_some() {
        "password"
    } else if login.token.is_some() {
        "code"
    } else {
        "phone"
    };
    StateView {
        stage,
        platform: if core.mobile { "android" } else { "desktop" },
        guest: cfg.me.is_none() && cfg.guest,
        me: cfg.me,
        has_api,
        settings: cfg.settings,
        version: env!("CARGO_PKG_VERSION"),
        phone: (!login.phone.is_empty()).then(|| login.phone.clone()),
        hint: login.pw.as_ref().and_then(|p| p.hint().map(str::to_string)),
        custom_sound: sound::has_custom(&core.dir),
    }
}

#[tauri::command]
async fn get_state(app: AppHandle) -> StateView {
    state_view(&app).await
}

/* ---------------- login ---------------- */

#[tauri::command]
async fn set_api(app: AppHandle, api_id: i32, api_hash: String) -> Result<(), String> {
    let hash = api_hash.trim().to_lowercase();
    if api_id <= 0 || hash.len() != 32 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Проверьте API ID и API Hash".into());
    }
    let core = core(&app);
    {
        let mut c = core.cfg.lock().unwrap();
        c.api_id = api_id;
        c.api_hash = hash;
    }
    core.save_cfg()?;
    tg::drop_client(&core);
    *core.login.lock().await = Login::default();
    Ok(())
}

#[tauri::command]
async fn send_code(app: AppHandle, phone: String) -> Result<(), String> {
    let phone: String = phone.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
    guarded(async move {
        let core = core(&app);
        let (_, hash) = tg::api(&core).ok_or("Не указан API-ключ")?;
        let client = tg::client(&app)?;
        let fut = client.request_login_code(&phone, &hash);
        let token = match tokio::time::timeout(Duration::from_secs(40), fut).await {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => return Err(tg::err_text(&e)),
            Err(_) => return Err("Нет соединения с Telegram".into()),
        };
        let mut login = core.login.lock().await;
        login.token = Some(token);
        login.pw = None;
        login.phone = phone;
        Ok(())
    })
    .await
}

#[derive(Serialize)]
#[serde(untagged)]
enum SignInResult {
    Password { stage: &'static str, hint: Option<String> },
    Done(StateView),
}

#[tauri::command]
async fn sign_in(app: AppHandle, code: String) -> Result<SignInResult, String> {
    let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    let app2 = app.clone();
    let res = guarded(async move {
        let core = core(&app2);
        let client = tg::client(&app2)?;
        let mut login = core.login.lock().await;
        let token = login.token.as_ref().ok_or("Сначала запросите код")?;
        match client.sign_in(token, &code).await {
            Ok(user) => {
                login.token = None;
                Ok(Some(tg::me_from(&user.raw)))
            }
            Err(SignInError::PasswordRequired(pt)) => {
                login.token = None;
                login.pw = Some(pt);
                Ok(None)
            }
            Err(SignInError::InvalidCode) => Err("Неверный код".to_string()),
            Err(SignInError::SignUpRequired) => {
                Err("На этот номер нет аккаунта. Сначала зарегистрируйтесь в официальном приложении Telegram".into())
            }
            Err(SignInError::InvalidPassword(_)) => Err("Неверный пароль".into()),
            Err(SignInError::Other(e)) => Err(tg::err_text(&e)),
        }
    })
    .await?;
    match res {
        Some(me) => {
            finish_login(&app, me).await?;
            Ok(SignInResult::Done(state_view(&app).await))
        }
        None => {
            let hint = core(&app).login.lock().await.pw.as_ref().and_then(|p| p.hint().map(str::to_string));
            Ok(SignInResult::Password { stage: "password", hint })
        }
    }
}

#[tauri::command]
async fn check_password(app: AppHandle, password: String) -> Result<StateView, String> {
    let app2 = app.clone();
    let me = guarded(async move {
        let core = core(&app2);
        let client = tg::client(&app2)?;
        let mut login = core.login.lock().await;
        let pt = login.pw.take().ok_or("Начните вход заново")?;
        match client.check_password(pt, password.as_bytes()).await {
            Ok(user) => Ok(tg::me_from(&user.raw)),
            Err(SignInError::InvalidPassword(pt)) => {
                login.pw = Some(pt);
                Err("Неверный пароль".to_string())
            }
            Err(SignInError::Other(e)) => Err(tg::err_text(&e)),
            Err(_) => Err("Не удалось войти, начните заново".into()),
        }
    })
    .await?;
    finish_login(&app, me).await?;
    Ok(state_view(&app).await)
}

async fn finish_login(app: &AppHandle, me: Me) -> Result<(), String> {
    let core = core(app);
    let id = me.id;
    // People added in guest mode get resolved with the real account.
    let guest_names: Vec<String> = if core.cfg.lock().unwrap().guest {
        AccountDir(core.dir.join("accounts").join("guest"))
            .load_targets()
            .into_iter()
            .filter_map(|t| t.username)
            .collect()
    } else {
        Vec::new()
    };
    {
        let mut c = core.cfg.lock().unwrap();
        c.me = Some(me);
        c.guest = false;
    }
    core.save_cfg()?;
    *core.login.lock().await = Login::default();
    tg::activate_account(&core, &id.to_string());
    tg::start_tracking(app);
    host::apply(app);
    if !guest_names.is_empty() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            for name in guest_names {
                if let Ok((t, st)) = resolve(&app, name, false).await {
                    let _ = add_resolved(&app, t, st);
                }
            }
            let _ = AccountDir(core.dir.join("accounts").join("guest")).save_targets(&[]);
            let _ = app.emit("targets", ());
        });
    }
    Ok(())
}

#[tauri::command]
async fn reset_login(app: AppHandle) {
    let core = core(&app);
    let mut l = core.login.lock().await;
    l.token = None;
    l.pw = None;
}

#[tauri::command]
async fn enter_guest(app: AppHandle) -> Result<StateView, String> {
    let core = core(&app);
    core.cfg.lock().unwrap().guest = true;
    core.save_cfg()?;
    tg::activate_account(&core, "guest");
    Ok(state_view(&app).await)
}

#[tauri::command]
async fn leave_guest(app: AppHandle) -> Result<StateView, String> {
    let core = core(&app);
    core.cfg.lock().unwrap().guest = false;
    core.save_cfg()?;
    *core.acc.lock().unwrap() = None;
    core.targets.lock().unwrap().clear();
    Ok(state_view(&app).await)
}

fn local_logout(core: &Core) {
    core.gen.fetch_add(1, SeqCst);
    tg::drop_client(core);
    let _ = std::fs::remove_file(core.dir.join("session.json"));
    core.cfg.lock().unwrap().me = None;
    let _ = core.save_cfg();
    *core.acc.lock().unwrap() = None;
    core.targets.lock().unwrap().clear();
    core.live.lock().unwrap().clear();
    core.contacts.lock().unwrap().clear();
}

#[tauri::command]
async fn logout(app: AppHandle) -> Result<(), String> {
    let core = core(&app);
    if let Some(acc) = core.acc.lock().unwrap().as_ref() {
        acc.write_alive(now_ms());
    }
    if core.cfg.lock().unwrap().me.is_some() {
        if let Ok(client) = tg::client(&app) {
            let _ = tokio::time::timeout(Duration::from_secs(8), client.sign_out()).await;
        }
    }
    local_logout(&core);
    core.cfg.lock().unwrap().guest = false;
    let _ = core.save_cfg();
    *core.login.lock().await = Login::default();
    refresh_tray(&app);
    Ok(())
}

/// Called when Telegram reports that the session is no longer valid.
pub fn auth_lost(app: &AppHandle, gen: u64) {
    let core = core(app);
    if core.gen.load(SeqCst) != gen {
        return;
    }
    local_logout(&core);
    refresh_tray(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = state_view(&app).await;
        let _ = app.emit("auth", st);
    });
}

/* ---------------- people ---------------- */

#[tauri::command]
fn list_targets(app: AppHandle) -> Vec<TargetView> {
    let core = core(&app);
    let targets = core.targets.lock().unwrap().clone();
    targets.iter().map(|t| tg::target_view(&core, t, true)).collect()
}

fn me_id(core: &Core) -> Option<i64> {
    core.cfg.lock().unwrap().me.as_ref().map(|m| m.id)
}

#[tauri::command]
async fn get_contacts(app: AppHandle) -> Result<Vec<TargetView>, String> {
    guarded(async move {
        let core = core(&app);
        let client = tg::client(&app)?;
        let res = tg::call(&client, &tl::functions::contacts::GetContacts { hash: 0 })
            .await
            .map_err(|e| tg::err_text(&e))?;
        let users = match res {
            tl::enums::contacts::Contacts::Contacts(c) => c.users,
            tl::enums::contacts::Contacts::NotModified => Vec::new(),
        };
        let me = me_id(&core);
        let now = now_ms();
        let mut out: Vec<TargetView> = users
            .iter()
            .filter_map(|u| match u {
                tl::enums::User::User(u) if !u.bot && !u.deleted && Some(u.id) != me => tg::candidate(&core, u, now),
                _ => None,
            })
            .collect();
        out.sort_by_key(|t| t.name.to_lowercase());
        Ok(out)
    })
    .await
}

/// Global Telegram search by username / name — works for people you never talked to.
#[tauri::command]
async fn search_global(app: AppHandle, query: String) -> Result<Vec<TargetView>, String> {
    let q = query.trim().trim_start_matches('@').to_string();
    if q.chars().count() < 3 || core(&app).cfg.lock().unwrap().me.is_none() {
        return Ok(Vec::new());
    }
    guarded(async move {
        let core = core(&app);
        let client = tg::client(&app)?;
        let tl::enums::contacts::Found::Found(found) =
            tg::call(&client, &tl::functions::contacts::Search { q, limit: 20, bots: false, broadcasts: false })
                .await
                .map_err(|e| tg::err_text(&e))?;
        let me = me_id(&core);
        let now = now_ms();
        Ok(found
            .users
            .iter()
            .filter_map(|u| match u {
                tl::enums::User::User(u) if !u.bot && !u.deleted && Some(u.id) != me => tg::candidate(&core, u, now),
                _ => None,
            })
            .collect())
    })
    .await
}

pub(crate) fn add_resolved(app: &AppHandle, t: Target, status: Option<tl::enums::UserStatus>) -> Result<TargetView, String> {
    let core = core(app);
    let acc = core.acc.lock().unwrap().clone().ok_or("Сначала войдите в аккаунт")?;
    {
        let mut targets = core.targets.lock().unwrap();
        if targets.iter().any(|x| x.id == t.id) {
            return Err(format!("{} уже в списке", t.name));
        }
        targets.push(t.clone());
        acc.save_targets(&targets)?;
    }
    acc.remember(std::slice::from_ref(&t));
    acc.unmark_removed(t.id);
    core.sync_skip.lock().unwrap().remove(&t.id);
    if !t.guest {
        let log = acc.read_log(t.id);
        core.live
            .lock()
            .unwrap()
            .insert(t.id, TState { live: tracker::Live::Unknown, last: log.last().cloned(), reg: tracker::last_reg(&log) });
        tg::observe(app, t.id, status.as_ref(), now_ms());
    }
    let view = tg::target_view(&core, &t, true);
    if !t.guest && t.photo_id.is_some() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { tg::download_avatar(&app, &acc, &t).await });
    }
    core.wake.notify_one();
    Ok(view)
}

#[tauri::command]
async fn add_contact(app: AppHandle, id: i64) -> Result<TargetView, String> {
    let t = core(&app)
        .contacts
        .lock()
        .unwrap()
        .get(&id)
        .cloned()
        .ok_or("Не найден, повторите поиск")?;
    add_resolved(&app, t, None)
}

/// Resolve "@user", "t.me/user" or a phone number with the logged-in account.
pub(crate) async fn resolve(app: &AppHandle, q: String, is_phone: bool) -> Result<(Target, Option<tl::enums::UserStatus>), String> {
    let app = app.clone();
    guarded(async move {
        let core = core(&app);
        let client = tg::client(&app)?;
        let resolved = if is_phone {
            let digits: String = q.chars().filter(|c| c.is_ascii_digit()).collect();
            tg::call(&client, &tl::functions::contacts::ResolvePhone { phone: digits }).await
        } else {
            tg::call(&client, &tl::functions::contacts::ResolveUsername { username: q, referer: None }).await
        };
        let tl::enums::contacts::ResolvedPeer::Peer(r) = resolved.map_err(|e| tg::err_text(&e))?;
        let tl::enums::Peer::User(pu) = r.peer else {
            return Err("Это канал или группа, а не человек".to_string());
        };
        let user = r
            .users
            .into_iter()
            .find_map(|u| match u {
                tl::enums::User::User(u) if u.id == pu.user_id => Some(u),
                _ => None,
            })
            .ok_or("Пользователь не найден")?;
        if user.bot {
            return Err("Это бот — у ботов нет статуса «в сети»".into());
        }
        if me_id(&core) == Some(user.id) {
            return Err("Это ваш собственный аккаунт".into());
        }
        let t = tg::target_from(&user).ok_or("Нет доступа к этому пользователю")?;
        Ok((t, user.status))
    })
    .await
}

#[tauri::command]
async fn add_target(app: AppHandle, query: String) -> Result<TargetView, String> {
    let mut q = query.trim().to_string();
    for p in ["https://", "http://", "www.", "t.me/", "telegram.me/", "telegram.dog/", "@"] {
        if q.to_lowercase().starts_with(p) {
            q = q[p.len()..].to_string();
        }
    }
    let q = q.split(['/', '?']).next().unwrap_or("").trim().to_string();
    if q.is_empty() {
        return Err("Введите юзернейм или номер".into());
    }
    let digits = q.chars().filter(|c| c.is_ascii_digit()).count();
    let is_phone = q.starts_with('+') || (digits >= 7 && q.chars().all(|c| c.is_ascii_digit() || " -()".contains(c)));

    let core = core(&app);
    if core.cfg.lock().unwrap().me.is_none() {
        // Guest mode: public profile only.
        if is_phone {
            return Err("В гостевом режиме поиск только по юзернейму".into());
        }
        let name = q.clone();
        let found = tauri::async_runtime::spawn_blocking(move || guest::lookup(&name))
            .await
            .map_err(|_| "Внутренняя ошибка".to_string())??;
        let id = guest::guest_id(&found.username);
        if let (Some(bytes), Some(acc)) = (&found.avatar, core.acc.lock().unwrap().as_ref()) {
            let _ = store::write_atomic(&acc.avatar(id), bytes);
        }
        let t = Target {
            id,
            access_hash: 0,
            name: found.name,
            username: Some(found.username),
            added: now_ms(),
            photo_id: None,
            photo_dc: None,
            notify: true,
            guest: true,
            bio: found.bio,
            sound: None,
            volume: None,
        };
        return add_resolved(&app, t, None);
    }
    let (t, st) = resolve(&app, q, is_phone).await?;
    add_resolved(&app, t, st)
}

/// Removes a person from this device's list (remembering when, for linked devices).
pub(crate) fn remove_local(app: &AppHandle, id: i64) {
    let core = core(app);
    let Some(acc) = core.acc.lock().unwrap().clone() else {
        return;
    };
    {
        let mut targets = core.targets.lock().unwrap();
        if !targets.iter().any(|t| t.id == id) {
            return;
        }
        targets.retain(|t| t.id != id);
        let _ = acc.save_targets(&targets);
    }
    acc.mark_removed(id, now_ms());
    core.live.lock().unwrap().remove(&id);
    refresh_tray(app);
}

#[tauri::command]
fn remove_target(app: AppHandle, id: i64) -> Result<(), String> {
    remove_local(&app, id);
    sync::remove_remote(&app, id);
    Ok(())
}

/// Per-person alert: on/off, own sound (None = common) and own volume (None = common).
#[tauri::command]
fn set_target_alert(app: AppHandle, id: i64, notify: bool, sound: Option<String>, volume: Option<u8>) -> Result<(), String> {
    if let Some(s) = &sound {
        let ok = s == "none" || s == "custom" || s == "own" || sound::BUILTIN.contains(&s.as_str());
        if !ok {
            return Err("Неизвестный звук".into());
        }
    }
    let core = core(&app);
    let acc = core.acc.lock().unwrap().clone().ok_or("Нет аккаунта")?;
    let mut targets = core.targets.lock().unwrap();
    if let Some(t) = targets.iter_mut().find(|t| t.id == id) {
        t.notify = notify;
        t.sound = sound;
        t.volume = volume.map(|v| v.min(150));
    }
    acc.save_targets(&targets)
}

fn merged_log(acc: &AccountDir, id: i64) -> Vec<Event> {
    let at = sync::load_state(acc).get(&id).map(|s| s.at).unwrap_or(0);
    acc.merged_log(id, at)
}

#[tauri::command]
fn get_log(app: AppHandle, id: i64) -> Vec<Event> {
    let core = core(&app);
    let acc = core.acc.lock().unwrap().clone();
    acc.map(|a| merged_log(&a, id)).unwrap_or_default()
}

#[tauri::command]
fn clear_log(app: AppHandle, id: i64) -> Result<(), String> {
    let core = core(&app);
    let acc = core.acc.lock().unwrap().clone().ok_or("Нет аккаунта")?;
    acc.clear_log(id);
    let mut rs = sync::load_state(&acc);
    rs.insert(id, sync::RemoteState { at: now_ms(), floor: now_ms() });
    sync::save_state(&acc, &rs);
    if let Some(st) = core.live.lock().unwrap().get_mut(&id) {
        st.last = None;
        st.reg = None;
        // Restart the current session from "now" if the person is online.
        if let tracker::Live::Online { expires, .. } = st.live {
            let now = now_ms();
            st.live = tracker::Live::Online { since: now, expires };
            let e = Event::on(now);
            acc.append(id, std::slice::from_ref(&e));
            st.last = Some(e);
            st.reg = Some(now);
        }
    }
    Ok(())
}

/// Everyone that has a journal on disk, including people no longer tracked.
#[derive(Serialize)]
struct LogInfo {
    id: i64,
    name: String,
    username: Option<String>,
    tracked: bool,
    events: usize,
    sessions: usize,
    total_ms: i64,
    first: Option<i64>,
    reg: Option<i64>,
    status: Option<StatusView>,
    avatar: Option<String>,
}

#[tauri::command]
fn list_logs(app: AppHandle) -> Vec<LogInfo> {
    let core = core(&app);
    let Some(acc) = core.acc.lock().unwrap().clone() else {
        return Vec::new();
    };
    let known = acc.load_known();
    let targets = core.targets.lock().unwrap().clone();
    let mut ids = acc.log_ids();
    for t in targets.iter().filter(|t| !t.guest) {
        if !ids.contains(&t.id) {
            ids.push(t.id);
        }
    }
    let now = now_ms();
    let mut out: Vec<LogInfo> = ids
        .into_iter()
        .map(|id| {
            let ev = merged_log(&acc, id);
            let (mut sessions, mut total, mut open) = (0usize, 0i64, None::<i64>);
            for e in &ev {
                match e.k.as_str() {
                    "on" => {
                        if let Some(s) = open {
                            total += (e.t - s).max(0);
                        }
                        open = Some(e.t);
                        sessions += 1;
                    }
                    "seen" => {
                        if let Some(s) = open.take() {
                            total += (e.t - s).max(0);
                        } else {
                            sessions += 1;
                        }
                    }
                    _ => {
                        if let Some(s) = open.take() {
                            total += (e.t - s).max(0);
                        }
                    }
                }
            }
            let t = targets.iter().find(|t| t.id == id);
            let view = t.map(|t| tg::target_view(&core, t, false));
            if let (Some(s), Some(v)) = (open, view.as_ref()) {
                if v.status.kind == "online" {
                    total += (now - s).max(0);
                }
            }
            let k = known.get(&id);
            LogInfo {
                id,
                name: t.map(|t| t.name.clone()).or_else(|| k.map(|k| k.name.clone())).unwrap_or_else(|| format!("ID {id}")),
                username: t.and_then(|t| t.username.clone()).or_else(|| k.and_then(|k| k.username.clone())),
                tracked: t.is_some(),
                events: ev.len(),
                sessions,
                total_ms: total,
                first: ev.first().map(|e| e.t),
                reg: tracker::last_reg(&ev),
                status: view.map(|v| v.status),
                avatar: std::fs::read(acc.avatar(id)).ok().map(|b| tg::data_url(&b)),
            }
        })
        .collect();
    out.sort_by(|a, b| b.tracked.cmp(&a.tracked).then(b.reg.cmp(&a.reg)));
    out
}

/* ---------------- settings, sounds & window ---------------- */

#[tauri::command]
fn set_setting(app: AppHandle, key: String, value: serde_json::Value) -> Result<(), String> {
    let core = core(&app);
    {
        let mut c = core.cfg.lock().unwrap();
        let s = &mut c.settings;
        match key.as_str() {
            "theme" => s.theme = value.as_str().unwrap_or("night").to_string(),
            "close_to_tray" => s.close_to_tray = value.as_bool().unwrap_or(true),
            "notify" => s.notify = value.as_bool().unwrap_or(true),
            "sound" => s.sound = value.as_str().unwrap_or("drop").to_string(),
            "volume" => s.volume = value.as_u64().unwrap_or(100).min(150) as u8,
            "fg_ms" => s.fg_ms = value.as_u64().unwrap_or(1000).clamp(500, 60_000),
            "bg_ms" => s.bg_ms = value.as_u64().unwrap_or(30_000).clamp(5_000, 600_000),
            "server_on" => s.server_on = value.as_bool().unwrap_or(false),
            "server_url" => s.server_url = value.as_str().map(sync::normalize_url).unwrap_or_default(),
            "server_token" => s.server_token = value.as_str().unwrap_or("").trim().to_string(),
            "host_on" => s.host_on = value.as_bool().unwrap_or(false),
            "host_port" => s.host_port = value.as_u64().unwrap_or(8787).clamp(1024, 65535) as u16,
            "autostart" => {
                let on = value.as_bool().unwrap_or(true);
                s.autostart = on;
                #[cfg(desktop)]
                apply_autostart(&app, on)?;
            }
            _ => return Err("Неизвестная настройка".into()),
        }
    }
    core.wake.notify_one();
    if key.starts_with("server_") {
        core.sync_wake.notify_one();
    }
    core.save_cfg()?;
    if key.starts_with("host_") {
        let app = app.clone();
        std::thread::spawn(move || host::apply(&app));
    }
    Ok(())
}

#[tauri::command]
fn host_info(app: AppHandle) -> host::HostInfo {
    host::info(&app)
}

#[tauri::command]
fn host_new_token(app: AppHandle) -> Result<host::HostInfo, String> {
    let core = core(&app);
    core.cfg.lock().unwrap().settings.host_token = host::new_token();
    core.save_cfg()?;
    host::apply(&app);
    Ok(host::info(&app))
}

#[tauri::command]
async fn send_to_saved(app: AppHandle, text: String) -> Result<(), String> {
    let app2 = app.clone();
    guarded(async move { host::send_to_saved(&app2, text).await }).await
}

/* ---------------- Discord ---------------- */

#[tauri::command]
fn discord_status(app: AppHandle) -> serde_json::Value {
    discord::status(&core(&app).discord)
}

#[tauri::command]
fn discord_list(app: AppHandle) -> serde_json::Value {
    discord::list(&core(&app).discord)
}

#[tauri::command]
async fn discord_check(token: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || discord::check_token(token.trim()))
        .await
        .map_err(|_| "Внутренняя ошибка".to_string())?
}

/// Saves the bot token (or clears it with an empty string) and (re)starts tracking.
#[tauri::command]
async fn discord_set_token(app: AppHandle, token: String) -> Result<serde_json::Value, String> {
    let token = token.trim().to_string();
    if !token.is_empty() {
        let t = token.clone();
        tauri::async_runtime::spawn_blocking(move || discord::check_token(&t))
            .await
            .map_err(|_| "Внутренняя ошибка".to_string())??;
    }
    let core = core(&app);
    core.cfg.lock().unwrap().discord_token = token;
    core.save_cfg()?;
    core.discord.gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst); // stop the old loop
    discord::start(&app);
    Ok(discord::status(&core.discord))
}

/// Reconnects with the saved token (e.g. after the Presence Intent was enabled).
#[tauri::command]
fn discord_reconnect(app: AppHandle) -> serde_json::Value {
    discord::start(&app);
    discord::status(&core(&app).discord)
}

#[tauri::command]
async fn discord_add(app: AppHandle, query: String) -> Result<serde_json::Value, String> {
    let d = core(&app).discord.clone();
    tauri::async_runtime::spawn_blocking(move || discord::add(&d, &query))
        .await
        .map_err(|_| "Внутренняя ошибка".to_string())?
}

#[tauri::command]
fn discord_remove(app: AppHandle, id: i64) {
    discord::remove(&core(&app).discord, id);
}

#[tauri::command]
fn discord_log(app: AppHandle, id: i64) -> Vec<Event> {
    discord::read_log(&core(&app).discord, id)
}

#[tauri::command]
fn discord_clear_log(app: AppHandle, id: i64) {
    discord::clear_log(&core(&app).discord, id);
}

#[tauri::command]
fn discord_set_notify(app: AppHandle, id: i64, on: bool) {
    discord::set_notify(&core(&app).discord, id, on);
}

#[tauri::command]
async fn server_check(url: String, token: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || sync::check(&url, &token))
        .await
        .map_err(|_| "Внутренняя ошибка".to_string())?
}

#[tauri::command]
async fn server_sync(app: AppHandle) -> Result<SyncStatus, String> {
    sync::sync_once(&app).await?;
    Ok(core(&app).sync.lock().unwrap().clone())
}

#[tauri::command]
fn server_status(app: AppHandle) -> SyncStatus {
    core(&app).sync.lock().unwrap().clone()
}

#[cfg(desktop)]
fn apply_autostart(app: &AppHandle, on: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    if cfg!(debug_assertions) {
        return Ok(()); // never register dev builds
    }
    let al = app.autolaunch();
    let r = if on { al.enable() } else { al.disable() };
    r.map_err(|e| format!("Автозапуск: {e}"))
}

#[tauri::command]
fn get_sound(app: AppHandle, name: String, target: Option<i64>) -> Result<String, String> {
    sound::data_url(&core(&app).dir, &name, target)
}

/// Saves a trimmed clip: the common custom sound, or a person's own sound.
#[tauri::command]
fn save_sound(app: AppHandle, data: String, target: Option<i64>) -> Result<(), String> {
    let core = core(&app);
    sound::save_custom(&core.dir, &data, target)?;
    if let Some(id) = target {
        let acc = core.acc.lock().unwrap().clone().ok_or("Нет аккаунта")?;
        let mut targets = core.targets.lock().unwrap();
        if let Some(t) = targets.iter_mut().find(|t| t.id == id) {
            t.sound = Some("own".into());
            t.notify = true;
        }
        acc.save_targets(&targets)?;
    }
    Ok(())
}

#[tauri::command]
fn test_notification(app: AppHandle, target: Option<i64>) {
    notify::test(&app, target);
}

fn set_fg(app: &AppHandle, on: bool) {
    let core = core(app);
    if core.fg.swap(on, SeqCst) != on && on {
        core.wake.notify_one();
        core.sync_wake.notify_one();
    }
}

/// Colours the Android system bars to match the theme (no-op on desktop).
#[tauri::command]
fn set_bars(app: AppHandle, color: String, light: bool) {
    let ok = color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    #[cfg(target_os = "android")]
    if ok {
        android::bars(&app, &color, light);
    }
    let _ = (app, ok, light, color);
}

#[tauri::command]
fn set_foreground(app: AppHandle, on: bool) {
    set_fg(&app, on);
}

#[tauri::command]
fn win_minimize(app: AppHandle) {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.minimize();
        set_fg(&app, false);
    }
    #[cfg(not(desktop))]
    let _ = app;
}

#[tauri::command]
fn win_maximize(app: AppHandle) {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let _ = if w.is_maximized().unwrap_or(false) { w.unmaximize() } else { w.maximize() };
    }
    #[cfg(not(desktop))]
    let _ = app;
}

#[tauri::command]
fn win_fullscreen(app: AppHandle) -> bool {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let on = !w.is_fullscreen().unwrap_or(false);
        let _ = w.set_fullscreen(on);
        return on;
    }
    let _ = app;
    false
}

#[tauri::command]
fn win_close(app: AppHandle) {
    let to_tray = core(&app).cfg.lock().unwrap().settings.close_to_tray;
    if to_tray {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.hide();
            set_fg(&app, false);
        }
    } else {
        quit_app(&app);
    }
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    if !url.starts_with("https://") {
        return Err("Недопустимая ссылка".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_data_dir(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let core = core(&app);
    let dir = core.acc.lock().unwrap().as_ref().map(|a| a.0.join("logs")).unwrap_or(core.dir.clone());
    let _ = std::fs::create_dir_all(&dir);
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

pub fn quit_app(app: &AppHandle) {
    let core = core(app);
    if let Some(acc) = core.acc.lock().unwrap().as_ref() {
        acc.write_alive(now_ms());
    }
    app.exit(0);
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(desktop)]
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
    set_fg(app, true);
}

/* ---------------- tray ---------------- */

#[cfg(desktop)]
fn tray_image(on: bool) -> tauri::image::Image<'static> {
    let bytes: &'static [u8] = if on {
        include_bytes!("../icons/tray-on.png")
    } else {
        include_bytes!("../icons/tray.png")
    };
    tauri::image::Image::from_bytes(bytes).expect("tray icon")
}

#[cfg(desktop)]
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let open = MenuItem::with_id(app, "open", "Открыть Online Eye", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &sep, &quit])?;
    TrayIconBuilder::with_id("main")
        .icon(tray_image(false))
        .tooltip("Online Eye")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show_main(app),
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Updates the tray tooltip/icon with who is online right now.
pub fn refresh_tray(app: &AppHandle) {
    #[cfg(desktop)]
    {
        let core = core(app);
        let names: Vec<String> = {
            let live = core.live.lock().unwrap();
            let targets = core.targets.lock().unwrap();
            targets
                .iter()
                .filter(|t| matches!(live.get(&t.id).map(|s| s.live), Some(tracker::Live::Online { .. })))
                .map(|t| t.name.clone())
                .chain(discord::online_names(&core.discord))
                .collect()
        };
        if let Some(tray) = app.tray_by_id("main") {
            let mut tip = if names.is_empty() {
                "Online Eye — никого нет в сети".to_string()
            } else {
                format!("Online Eye — в сети: {}", names.join(", "))
            };
            if tip.chars().count() > 120 {
                tip = tip.chars().take(117).collect::<String>() + "…";
            }
            let _ = tray.set_tooltip(Some(tip));
            let _ = tray.set_icon(Some(tray_image(!names.is_empty())));
        }
    }
    #[cfg(not(desktop))]
    let _ = app;
}

/* ---------------- entry ---------------- */

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
            .plugin(tauri_plugin_autostart::Builder::new().args(["--minimized"]).app_name("OnlineEye").build())
            .plugin(tauri_plugin_notification::init());
    }
    #[cfg(target_os = "android")]
    {
        builder = builder.plugin(android::plugin());
    }

    builder
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let mut cfg: Config = store::load_json(&dir.join("config.json"));
            if cfg.me.is_some() && !dir.join("session.json").exists() {
                cfg.me = None;
            }
            let minimized = std::env::args().any(|a| a == "--minimized") && !cfg!(mobile);
            let discord = discord::Discord::new(app.handle(), &dir);
            let core = Arc::new(Core {
                dir,
                mobile: cfg!(mobile),
                cfg: Mutex::new(cfg),
                acc: Mutex::new(None),
                targets: Mutex::new(Vec::new()),
                live: Mutex::new(HashMap::new()),
                client: Mutex::new(None),
                login: tokio::sync::Mutex::new(Login::default()),
                gen: AtomicU64::new(0),
                wake: Notify::new(),
                net: AtomicBool::new(true),
                flood_until: std::sync::atomic::AtomicI64::new(0),
                fg: AtomicBool::new(!minimized),
                hb: Mutex::new(None),
                contacts: Mutex::new(HashMap::new()),
                sync: Mutex::new(SyncStatus::default()),
                sync_wake: Notify::new(),
                host: Mutex::new(None),
                host_err: Mutex::new(None),
                sync_skip: Mutex::new(Default::default()),
                discord,
            });
            app.manage(core.clone());

            #[cfg(desktop)]
            {
                setup_tray(app)?;
                let (autostart, init) = {
                    let c = core.cfg.lock().unwrap();
                    (c.settings.autostart, c.settings.autostart_init)
                };
                // Re-register every launch so the path stays correct after updates.
                let _ = apply_autostart(app.handle(), autostart);
                if !init {
                    core.cfg.lock().unwrap().settings.autostart_init = true;
                    let _ = core.save_cfg();
                }
            }

            if !minimized {
                show_main(app.handle());
            }

            let (me_id, guest) = {
                let c = core.cfg.lock().unwrap();
                (c.me.as_ref().map(|m| m.id), c.guest)
            };
            if let Some(id) = me_id {
                if tg::api(&core).is_some() {
                    tg::activate_account(&core, &id.to_string());
                    tg::start_tracking(app.handle());
                    refresh_tray(app.handle());
                }
            } else if guest {
                tg::activate_account(&core, "guest");
            }
            sync::start(app.handle());
            host::apply(app.handle());
            discord::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(desktop)]
            {
                let app = window.app_handle();
                match event {
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        if core(app).cfg.lock().unwrap().settings.close_to_tray {
                            api.prevent_close();
                            let _ = window.hide();
                            set_fg(app, false);
                        }
                    }
                    tauri::WindowEvent::Focused(_) | tauri::WindowEvent::Resized(_) => {
                        let visible = window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false);
                        set_fg(app, visible);
                    }
                    _ => {}
                }
            }
            #[cfg(not(desktop))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            set_api,
            send_code,
            sign_in,
            check_password,
            reset_login,
            enter_guest,
            leave_guest,
            logout,
            list_targets,
            get_contacts,
            search_global,
            add_contact,
            add_target,
            remove_target,
            set_target_alert,
            get_log,
            clear_log,
            list_logs,
            set_setting,
            get_sound,
            save_sound,
            test_notification,
            set_foreground,
            set_bars,
            server_check,
            server_sync,
            server_status,
            discord_status,
            discord_list,
            discord_reconnect,
            discord_check,
            discord_set_token,
            discord_add,
            discord_remove,
            discord_log,
            discord_clear_log,
            discord_set_notify,
            host_info,
            host_new_token,
            send_to_saved,
            win_minimize,
            win_maximize,
            win_fullscreen,
            win_close,
            open_url,
            open_data_dir
        ])
        .run(tauri::generate_context!())
        .expect("error while running Online Eye");
}
