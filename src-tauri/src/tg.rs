//! Telegram connection, status polling, update handling and avatars.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use grammers_client::media::Downloadable;
use grammers_client::{Client, InvocationError};
use grammers_mtsender::{AutoSleep, ConnectionParams, SenderPool};
use grammers_session::updates::UpdatesLike;
use grammers_tl_types as tl;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tokio::time::{sleep, timeout};

use crate::session::FileSession;
use crate::store::{now_ms, write_atomic, AccountDir, Me, Target};
use crate::tracker::{self, Live, StatusView, TState};
use crate::Core;

pub fn core(app: &AppHandle) -> Arc<Core> {
    app.state::<Arc<Core>>().inner().clone()
}

/// API credentials baked in at build time (optional).
pub fn builtin_api() -> Option<(i32, String)> {
    let id = option_env!("TG_API_ID")?.trim().parse().ok()?;
    let hash = option_env!("TG_API_HASH")?.trim().to_string();
    (id != 0 && hash.len() == 32).then_some((id, hash))
}

pub fn api(core: &Core) -> Option<(i32, String)> {
    let c = core.cfg.lock().unwrap();
    if c.api_id != 0 && c.api_hash.len() == 32 {
        return Some((c.api_id, c.api_hash.clone()));
    }
    drop(c);
    builtin_api()
}

fn device_model() -> String {
    if cfg!(target_os = "android") {
        "Online Eye · Android".into()
    } else {
        "Online Eye · Windows".into()
    }
}

/// Returns the connected client, creating the connection pool on first use.
pub fn client(app: &AppHandle) -> Result<Client, String> {
    let core = core(app);
    let mut guard = core.client.lock().unwrap();
    if let Some(c) = guard.as_ref() {
        return Ok(c.clone());
    }
    let (api_id, _) = api(&core).ok_or("Не указан API-ключ Telegram")?;
    let session = Arc::new(FileSession::open(core.dir.join("session.json")));
    let params = ConnectionParams {
        device_model: device_model(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        // Retry a dropped connection once; flood waits are handled by our own loop.
        retry_policy: Box::new(AutoSleep {
            tries: NonZeroU32::MIN,
            threshold: Duration::ZERO,
            io_errors_as_flood_of: Some(Duration::from_millis(400)),
        }),
        ..Default::default()
    };
    let SenderPool { runner, handle, updates } = SenderPool::with_configuration(session, api_id, params);
    let client = Client::new(handle);
    tauri::async_runtime::spawn(runner.run());
    tauri::async_runtime::spawn(consume_updates(app.clone(), updates));
    *guard = Some(client.clone());
    Ok(client)
}

pub fn drop_client(core: &Core) {
    if let Some(c) = core.client.lock().unwrap().take() {
        c.disconnect();
    }
}

/// Run a request with a timeout so a dead network never hangs the app.
pub async fn call<R: tl::RemoteCall>(client: &Client, req: &R) -> Result<R::Return, InvocationError> {
    match timeout(Duration::from_secs(30), client.invoke(req)).await {
        Ok(r) => r,
        Err(_) => Err(InvocationError::Dropped("timeout")),
    }
}

pub fn err_text(e: &InvocationError) -> String {
    match e {
        InvocationError::Rpc(r) => {
            let n = r.name.as_str();
            match n {
                "PHONE_NUMBER_INVALID" => "Неверный номер телефона".into(),
                "PHONE_NUMBER_BANNED" => "Этот номер заблокирован в Telegram".into(),
                "PHONE_NUMBER_UNOCCUPIED" => "На этот номер нет аккаунта Telegram".into(),
                "PHONE_CODE_INVALID" | "PHONE_CODE_EMPTY" => "Неверный код".into(),
                "PHONE_CODE_EXPIRED" => "Код истёк — запросите новый".into(),
                "API_ID_INVALID" | "API_ID_PUBLISHED_FLOOD" => "Неверный API ID / API Hash — проверьте на my.telegram.org".into(),
                "USERNAME_NOT_OCCUPIED" | "USERNAME_INVALID" => "Пользователь с таким юзернеймом не найден".into(),
                "PHONE_NOT_OCCUPIED" => "Номер не найден или скрыт настройками приватности".into(),
                "PASSWORD_HASH_INVALID" => "Неверный пароль".into(),
                "QUERY_TOO_SHORT" | "SEARCH_QUERY_EMPTY" => "Слишком короткий запрос".into(),
                "AUTH_KEY_UNREGISTERED" | "SESSION_REVOKED" | "SESSION_EXPIRED" => "Сессия завершена — войдите снова".into(),
                _ if r.code == 420 || n.contains("FLOOD") => match r.value {
                    Some(s) if s > 90 => format!("Слишком много запросов. Подождите {} мин", s.div_ceil(60)),
                    Some(s) => format!("Слишком много запросов. Подождите {s} с"),
                    None => "Слишком много запросов. Попробуйте позже".into(),
                },
                _ => format!("Ошибка Telegram: {n}"),
            }
        }
        InvocationError::Io(_) | InvocationError::Transport(_) | InvocationError::Dropped(_) | InvocationError::Authentication(_) => {
            "Нет соединения с Telegram".into()
        }
        other => format!("Ошибка: {other}"),
    }
}

fn auth_dead(e: &InvocationError) -> bool {
    matches!(e, InvocationError::Rpc(r) if r.code == 401)
}

fn flood_wait(e: &InvocationError) -> Option<Duration> {
    match e {
        InvocationError::Rpc(r) if r.code == 420 => Some(Duration::from_secs(r.value.unwrap_or(5).max(1) as u64 + 1)),
        _ => None,
    }
}

/* ---------------- helpers for users ---------------- */

pub fn display_name(u: &tl::types::User) -> String {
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
    } else if u.deleted {
        "Удалённый аккаунт".into()
    } else {
        format!("ID {}", u.id)
    }
}

pub fn main_username(u: &tl::types::User) -> Option<String> {
    u.username.clone().or_else(|| {
        u.usernames.as_ref().and_then(|v| {
            v.iter().find_map(|x| {
                let tl::enums::Username::Username(x) = x;
                x.active.then(|| x.username.clone())
            })
        })
    })
}

fn photo_of(u: &tl::types::User) -> (Option<i64>, Option<i32>) {
    match &u.photo {
        Some(tl::enums::UserProfilePhoto::Photo(p)) => (Some(p.photo_id), Some(p.dc_id)),
        _ => (None, None),
    }
}

pub fn target_from(u: &tl::types::User) -> Option<Target> {
    if u.min {
        return None;
    }
    let access_hash = u.access_hash?;
    let (photo_id, photo_dc) = photo_of(u);
    Some(Target {
        id: u.id,
        access_hash,
        name: display_name(u),
        username: main_username(u),
        added: now_ms(),
        photo_id,
        photo_dc,
        notify: true,
        guest: false,
        bio: None,
        sound: None,
        volume: None,
    })
}

pub fn me_from(u: &tl::enums::User) -> Me {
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

fn input_user(t: &Target) -> tl::enums::InputUser {
    tl::enums::InputUser::User(tl::types::InputUser { user_id: t.id, access_hash: t.access_hash })
}

/* ---------------- views for the UI ---------------- */

#[derive(Serialize, Clone)]
pub struct TargetView {
    pub id: i64,
    pub name: String,
    pub username: Option<String>,
    pub status: StatusView,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// Last moment the app registered this person online.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reg: Option<i64>,
    pub notify: bool,
    pub guest: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bio: Option<String>,
    pub sound: Option<String>,
    pub volume: Option<u8>,
}

pub fn data_url(bytes: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", B64.encode(bytes))
}

pub fn guest_status() -> StatusView {
    StatusView { kind: "guest", since: None, last_seen: None, hidden: None }
}

pub fn target_view(core: &Core, t: &Target, with_avatar: bool) -> TargetView {
    let (status, reg) = if t.guest {
        (guest_status(), None)
    } else {
        core.live
            .lock()
            .unwrap()
            .get(&t.id)
            .map(|s| (tracker::view(&s.live), s.reg))
            .unwrap_or_else(|| (tracker::view(&Live::Unknown), None))
    };
    let avatar = if with_avatar {
        core.acc
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|a| std::fs::read(a.avatar(t.id)).ok())
            .map(|b| data_url(&b))
    } else {
        None
    };
    TargetView {
        id: t.id,
        name: t.name.clone(),
        username: t.username.clone(),
        status,
        avatar,
        reg,
        notify: t.notify,
        guest: t.guest,
        bio: t.bio.clone(),
        sound: t.sound.clone(),
        volume: t.volume,
    }
}

/// A person found via contacts or global search (remembered so it can be added).
pub fn candidate(core: &Core, u: &tl::types::User, now: i64) -> Option<TargetView> {
    let t = target_from(u)?;
    let live = match tracker::obs_from(u.status.as_ref(), now) {
        tracker::Obs::Online(e) => Live::Online { since: now, expires: e },
        tracker::Obs::Offline(w) => Live::Offline { was: w },
        tracker::Obs::Hidden(h) => Live::Hidden(h),
    };
    let view = TargetView {
        id: t.id,
        name: t.name.clone(),
        username: t.username.clone(),
        status: tracker::view(&live),
        avatar: None,
        reg: None,
        notify: true,
        guest: false,
        bio: None,
        sound: None,
        volume: None,
    };
    core.contacts.lock().unwrap().insert(t.id, t);
    Some(view)
}

/* ---------------- status tracking ---------------- */

/// Reports the connection state to the UI. `flood` = seconds Telegram asked us to wait.
/// The UI counts down to `flood_until` and is told explicitly when the pause is over.
pub fn set_net(app: &AppHandle, up: bool, flood: Option<u64>) {
    let core = core(app);
    let until = flood.map(|s| now_ms() + s as i64 * 1000).unwrap_or(0);
    let was_flooding = core.flood_until.swap(until, SeqCst) != 0;
    let changed = core.net.swap(up, SeqCst) != up;
    if changed || until != 0 || was_flooding {
        let _ = app.emit(
            "net",
            json!({ "connected": up, "flood": flood, "flood_until": (until != 0).then_some(until) }),
        );
    }
}

/// Feed one observed status into the tracker; logs and emits whatever changed.
pub fn observe(app: &AppHandle, id: i64, status: Option<&tl::enums::UserStatus>, now: i64) {
    let core = core(app);
    let Some(acc) = core.acc.lock().unwrap().clone() else {
        return;
    };
    let hb = *core.hb.lock().unwrap();
    let (events, changed, view, came_online, reg) = {
        let mut live = core.live.lock().unwrap();
        let Some(st) = live.get_mut(&id) else {
            return;
        };
        let was_unknown = matches!(st.live, Live::Unknown);
        let before = tracker::view(&st.live);
        let ev = tracker::step(st, tracker::obs_from(status, now), now, hb);
        for e in &ev {
            if e.k != "hidden" {
                st.reg = Some(e.t);
            }
        }
        let after = tracker::view(&st.live);
        let came = !was_unknown && ev.iter().any(|e| e.k == "on");
        (ev, before != after, after, came, st.reg)
    };
    if !events.is_empty() {
        acc.append(id, &events);
        for e in &events {
            let _ = app.emit("log", json!({ "id": id, "event": e }));
        }
    }
    if changed {
        let _ = app.emit("status", json!({ "id": id, "status": view, "reg": reg }));
        crate::refresh_tray(app);
    }
    if came_online {
        let t = core.targets.lock().unwrap().iter().find(|t| t.id == id).cloned();
        if let Some(t) = t {
            crate::notify::online(app, &t);
        }
    }
}

async fn consume_updates(app: AppHandle, mut rx: tokio::sync::mpsc::Receiver<UpdatesLike>) {
    while let Some(u) = rx.recv().await {
        match u {
            UpdatesLike::Updates(upd) => {
                let mut found = Vec::new();
                collect_statuses(&upd, &mut found);
                if !found.is_empty() {
                    let now = now_ms();
                    for (id, s) in found {
                        observe(&app, id, Some(&s), now);
                    }
                }
            }
            UpdatesLike::ConnectionClosed => {
                set_net(&app, false, None);
                core(&app).wake.notify_one();
            }
            _ => {}
        }
    }
}

fn collect_statuses(u: &tl::enums::Updates, out: &mut Vec<(i64, tl::enums::UserStatus)>) {
    use tl::enums::{Update, Updates};
    let mut take = |x: &Update| {
        if let Update::UserStatus(s) = x {
            out.push((s.user_id, s.status.clone()));
        }
    };
    match u {
        Updates::UpdateShort(s) => take(&s.update),
        Updates::Combined(c) => c.updates.iter().for_each(&mut take),
        Updates::Updates(c) => c.updates.iter().for_each(&mut take),
        _ => {}
    }
}

/// Starts (or restarts) the background tracking loop for the active account.
pub fn start_tracking(app: &AppHandle) {
    let core = core(app);
    let gen = core.gen.fetch_add(1, SeqCst) + 1;
    tauri::async_runtime::spawn(track_loop(app.clone(), gen));
}

/// Fastest we ever poll. Telegram's own timestamps make exits exact anyway:
/// an offline status carries the precise "was online" time.
const POLL_FLOOR_MS: u64 = 1_000;
/// On a phone in the background we keep a little slower pace to spare the battery.
const POLL_FLOOR_BG_MOBILE_MS: u64 = 3_000;

fn targets_empty(core: &Core) -> bool {
    !core.targets.lock().unwrap().iter().any(|t| !t.guest)
}

fn save_pace(core: &Core, pace: &tracker::Pace) {
    let changed = {
        let mut c = core.cfg.lock().unwrap();
        let old = c.poll_ms;
        c.poll_ms = pace.ms();
        old != c.poll_ms
    };
    if changed {
        let _ = core.save_cfg();
    }
}

async fn track_loop(app: AppHandle, gen: u64) {
    let core = core(&app);
    let mut need_state = true;
    let mut last_state = Instant::now();
    let mut last_alive: Option<Instant> = None;
    let mut avatars_checked = false;
    // As fast as Telegram allows without forced pauses; learned across launches.
    let mut pace = tracker::Pace::new(core.cfg.lock().unwrap().poll_ms, POLL_FLOOR_MS);
    loop {
        if core.gen.load(SeqCst) != gen {
            return;
        }
        let mut ok = false;
        let mut pause: Option<Duration> = None;
        if let Ok(client) = client(&app) {
            ok = true;
            // GetState keeps Telegram pushing live updates to this connection.
            if need_state || last_state.elapsed() > Duration::from_secs(300) {
                match call(&client, &tl::functions::updates::GetState {}).await {
                    Ok(_) => {
                        need_state = false;
                        last_state = Instant::now();
                    }
                    Err(e) if auth_dead(&e) => return crate::auth_lost(&app, gen),
                    Err(e) => match flood_wait(&e) {
                        Some(d) => pause = Some(d),
                        None => ok = false,
                    },
                }
            }
            let targets: Vec<Target> = core.targets.lock().unwrap().iter().filter(|t| !t.guest).cloned().collect();
            if ok && pause.is_none() {
                for chunk in targets.chunks(100) {
                    let req = tl::functions::users::GetUsers { id: chunk.iter().map(input_user).collect() };
                    match call(&client, &req).await {
                        Ok(users) => {
                            if core.gen.load(SeqCst) != gen {
                                return;
                            }
                            let now = now_ms();
                            for u in users {
                                if let tl::enums::User::User(u) = u {
                                    observe(&app, u.id, u.status.as_ref(), now);
                                    refresh_meta(&app, &u);
                                }
                            }
                        }
                        Err(e) if auth_dead(&e) => return crate::auth_lost(&app, gen),
                        Err(e) => {
                            match flood_wait(&e) {
                                Some(d) => pause = Some(d),
                                None => {
                                    ok = false;
                                    need_state = true;
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
        if core.gen.load(SeqCst) != gen {
            return;
        }
        set_net(&app, ok, pause.map(|d| d.as_secs()));
        if let Some(d) = pause {
            pace.flood(d.as_secs());
            save_pace(&core, &pace);
        } else if ok && !targets_empty(&core) && pace.ok() {
            // Only real polls count as "calm": an empty list must not drift the pace down.
            save_pace(&core, &pace);
        }
        if ok && !avatars_checked {
            avatars_checked = true;
            tauri::async_runtime::spawn(refresh_avatars(app.clone()));
        }
        if last_alive.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
            last_alive = Some(Instant::now());
            if let Some(acc) = core.acc.lock().unwrap().as_ref() {
                acc.write_alive(now_ms());
            }
        }
        match pause {
            Some(d) => sleep(d).await,
            None => {
                let mut ms = pace.ms();
                if core.mobile && !core.fg.load(SeqCst) {
                    ms = ms.max(POLL_FLOOR_BG_MOBILE_MS);
                }
                let wait = Duration::from_millis(ms);
                tokio::select! {
                    _ = sleep(wait) => {}
                    _ = core.wake.notified() => {}
                }
            }
        }
    }
}

/// Keep stored names/usernames/photos fresh.
fn refresh_meta(app: &AppHandle, u: &tl::types::User) {
    let core = core(app);
    let mut photo_changed = false;
    let mut save = None;
    {
        let mut targets = core.targets.lock().unwrap();
        if let Some(t) = targets.iter_mut().find(|t| t.id == u.id) {
            let name = display_name(u);
            let username = main_username(u);
            let (pid, pdc) = photo_of(u);
            if t.name != name || t.username != username || t.photo_id != pid {
                photo_changed = t.photo_id != pid;
                t.name = name;
                t.username = username;
                t.photo_id = pid;
                t.photo_dc = pdc;
                if !u.min {
                    if let Some(h) = u.access_hash {
                        t.access_hash = h;
                    }
                }
                save = Some(targets.clone());
            }
        }
    }
    let acc = core.acc.lock().unwrap().clone();
    if let (Some(list), Some(acc)) = (save, acc) {
        let _ = acc.save_targets(&list);
        acc.remember(&list);
        if photo_changed {
            let _ = std::fs::remove_file(acc.avatar(u.id));
            if let Some(t) = list.into_iter().find(|t| t.id == u.id) {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { download_avatar(&app, &acc, &t).await });
            }
        }
    }
}

struct AvatarFile {
    loc: tl::enums::InputFileLocation,
    dc: i32,
}

impl Downloadable for AvatarFile {
    fn to_raw_input_location(&self) -> Option<tl::enums::InputFileLocation> {
        Some(self.loc.clone())
    }
    fn dc_id(&self) -> Option<i32> {
        Some(self.dc)
    }
}

pub async fn download_avatar(app: &AppHandle, acc: &AccountDir, t: &Target) -> Option<()> {
    let (photo_id, dc) = (t.photo_id?, t.photo_dc?);
    let client = client(app).ok()?;
    let file = AvatarFile {
        loc: tl::enums::InputFileLocation::InputPeerPhotoFileLocation(tl::types::InputPeerPhotoFileLocation {
            big: false,
            peer: tl::enums::InputPeer::User(tl::types::InputPeerUser { user_id: t.id, access_hash: t.access_hash }),
            photo_id,
        }),
        dc,
    };
    let mut it = client.iter_download(&file);
    let mut bytes = Vec::new();
    while let Some(chunk) = timeout(Duration::from_secs(30), it.next()).await.ok()?.ok()? {
        bytes.extend(chunk);
        if bytes.len() > 4_000_000 {
            return None;
        }
    }
    if bytes.is_empty() {
        return None;
    }
    write_atomic(&acc.avatar(t.id), &bytes).ok()?;
    let _ = app.emit("avatar", json!({ "id": t.id, "data": data_url(&bytes) }));
    Some(())
}

async fn refresh_avatars(app: AppHandle) {
    let core = core(&app);
    let Some(acc) = core.acc.lock().unwrap().clone() else {
        return;
    };
    let targets = core.targets.lock().unwrap().clone();
    for t in targets {
        if !t.guest && t.photo_id.is_some() && !acc.avatar(t.id).exists() {
            download_avatar(&app, &acc, &t).await;
        }
    }
}

/// Builds the per-person runtime state from what is on disk.
pub fn activate_account(core: &Core, dir_name: &str) {
    let acc = AccountDir(core.dir.join("accounts").join(dir_name));
    let targets = acc.load_targets();
    let mut live = HashMap::new();
    for t in targets.iter().filter(|t| !t.guest) {
        let log = acc.read_log(t.id);
        live.insert(t.id, TState { live: Live::Unknown, last: log.last().cloned(), reg: tracker::last_reg(&log) });
    }
    acc.remember(&targets);
    *core.hb.lock().unwrap() = acc.read_alive();
    *core.live.lock().unwrap() = live;
    *core.targets.lock().unwrap() = targets;
    *core.acc.lock().unwrap() = Some(acc);
}
