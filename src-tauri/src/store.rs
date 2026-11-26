//! On-disk data: settings, tracked people and their append-only activity logs.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub autostart: bool,
    pub close_to_tray: bool,
    pub autostart_init: bool,
    /// Poll interval while the app is on screen, ms.
    pub fg_ms: u64,
    /// Poll interval while hidden / in the background, ms.
    pub bg_ms: u64,
    pub notify: bool,
    /// "none", a built-in sound name, or "custom".
    pub sound: String,
    /// Notification volume, % (0-150).
    pub volume: u8,
    /// Online Eye Server (24/7 journal) connection.
    pub server_on: bool,
    pub server_url: String,
    pub server_token: String,
    /// "Work as a server": share this device's journal with the user's other devices.
    pub host_on: bool,
    pub host_port: u16,
    pub host_token: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "night".into(),
            autostart: true,
            close_to_tray: true,
            autostart_init: false,
            fg_ms: 1000,
            bg_ms: 30_000,
            notify: true,
            sound: "drop".into(),
            volume: 100,
            server_on: false,
            server_url: String::new(),
            server_token: String::new(),
            host_on: false,
            host_port: 8787,
            host_token: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Me {
    pub id: i64,
    pub name: String,
    pub username: Option<String>,
    pub phone: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Config {
    pub api_id: i32,
    pub api_hash: String,
    pub settings: Settings,
    pub me: Option<Me>,
    pub guest: bool,
    /// Discord bot token (for watching Discord presence).
    pub discord_token: String,
    /// Learned Telegram polling interval (see tracker::Pace); 0 = not learned yet.
    pub poll_ms: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Target {
    pub id: i64,
    pub access_hash: i64,
    pub name: String,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub added: i64,
    #[serde(default)]
    pub photo_id: Option<i64>,
    #[serde(default)]
    pub photo_dc: Option<i32>,
    /// Show a notification when this person comes online.
    #[serde(default = "yes")]
    pub notify: bool,
    /// Added in guest mode (no Telegram account): only public profile data.
    #[serde(default)]
    pub guest: bool,
    #[serde(default)]
    pub bio: Option<String>,
    /// Personal sound for this person (None = the common one; "own" = their own file).
    #[serde(default)]
    pub sound: Option<String>,
    /// Personal volume, % (None = the common one).
    #[serde(default)]
    pub volume: Option<u8>,
}

fn yes() -> bool {
    true
}

/// Name cache for everyone ever tracked, so archived logs keep their names.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Known {
    pub name: String,
    #[serde(default)]
    pub username: Option<String>,
}

/// One line of the activity log.
/// `k`: "on" (came online), "off" (went offline), "seen" (a visit that happened
/// while we could not watch, only the exit time is known), "hidden" (status hidden).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Event {
    pub k: String,
    pub t: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub est: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Event {
    pub fn on(t: i64) -> Self {
        Self { k: "on".into(), t, est: false, h: None }
    }
    pub fn off(t: i64, est: bool) -> Self {
        Self { k: "off".into(), t, est, h: None }
    }
    pub fn seen(t: i64) -> Self {
        Self { k: "seen".into(), t, est: false, h: None }
    }
    pub fn hidden(t: i64, h: &str) -> Self {
        Self { k: "hidden".into(), t, est: false, h: Some(h.into()) }
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    let s = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    write_atomic(path, &s).map_err(|e| format!("Не удалось сохранить файл: {e}"))
}

/// Paths for the data of one Telegram account.
#[derive(Clone)]
pub struct AccountDir(pub PathBuf);

impl AccountDir {
    pub fn targets(&self) -> PathBuf {
        self.0.join("targets.json")
    }
    pub fn log(&self, id: i64) -> PathBuf {
        self.0.join("logs").join(format!("{id}.jsonl"))
    }
    pub fn avatar(&self, id: i64) -> PathBuf {
        self.0.join("avatars").join(format!("{id}.jpg"))
    }
    pub fn alive(&self) -> PathBuf {
        self.0.join("alive")
    }
    pub fn known_path(&self) -> PathBuf {
        self.0.join("people.json")
    }

    pub fn load_known(&self) -> HashMap<i64, Known> {
        load_json(&self.known_path())
    }

    pub fn remember(&self, list: &[Target]) {
        let mut k = self.load_known();
        let mut changed = false;
        for t in list {
            let n = Known { name: t.name.clone(), username: t.username.clone() };
            let same = k.get(&t.id).is_some_and(|o| o.name == n.name && o.username == n.username);
            if !same {
                k.insert(t.id, n);
                changed = true;
            }
        }
        if changed {
            let _ = save_json(&self.known_path(), &k);
        }
    }

    /// IDs of everyone that has a log file.
    pub fn log_ids(&self) -> Vec<i64> {
        let Ok(rd) = fs::read_dir(self.0.join("logs")) else {
            return Vec::new();
        };
        rd.filter_map(|e| e.ok())
            .filter_map(|e| {
                let p = e.path();
                (p.extension()? == "jsonl").then(|| p.file_stem()?.to_str()?.parse().ok())?
            })
            .collect()
    }

    pub fn load_targets(&self) -> Vec<Target> {
        load_json(&self.targets())
    }
    pub fn save_targets(&self, t: &[Target]) -> Result<(), String> {
        save_json(&self.targets(), &t)
    }

    pub fn append(&self, id: i64, events: &[Event]) {
        append_events(&self.log(id), events);
    }

    pub fn read_log(&self, id: i64) -> Vec<Event> {
        read_events(&self.log(id))
    }

    /// Copy of the journal kept by the 24/7 server (see `server/`).
    pub fn remote_log(&self, id: i64) -> PathBuf {
        self.0.join("logs").join(format!("{id}.remote.jsonl"))
    }

    pub fn read_remote(&self, id: i64) -> Vec<Event> {
        read_events(&self.remote_log(id))
    }

    pub fn append_remote(&self, id: i64, events: &[Event]) {
        append_events(&self.remote_log(id), events);
    }

    /// People removed from the list, with the time of removal (ms). Linked devices use
    /// this so a person removed on one device is not brought back by another.
    pub fn load_removed(&self) -> HashMap<i64, i64> {
        load_json(&self.0.join("removed.json"))
    }

    pub fn mark_removed(&self, id: i64, t: i64) {
        let mut m = self.load_removed();
        m.insert(id, t);
        let _ = save_json(&self.0.join("removed.json"), &m);
    }

    pub fn unmark_removed(&self, id: i64) {
        let mut m = self.load_removed();
        if m.remove(&id).is_some() {
            let _ = save_json(&self.0.join("removed.json"), &m);
        }
    }

    pub fn remote_state_path(&self) -> PathBuf {
        self.0.join("remote_sync.json")
    }

    /// Local journal merged with the server copy: what the UI shows.
    pub fn merged_log(&self, id: i64, synced_at: i64) -> Vec<Event> {
        merge_logs(&self.read_log(id), &self.read_remote(id), synced_at)
    }

    pub fn last_event(&self, id: i64) -> Option<Event> {
        let s = fs::read_to_string(self.log(id)).ok()?;
        s.lines()
            .rev()
            .find_map(|l| serde_json::from_str::<Event>(l).ok())
    }

    pub fn clear_log(&self, id: i64) {
        let _ = fs::remove_file(self.log(id));
        let _ = fs::remove_file(self.remote_log(id));
    }

    pub fn read_alive(&self) -> Option<i64> {
        fs::read_to_string(self.alive()).ok()?.trim().parse().ok()
    }
    pub fn write_alive(&self, t: i64) {
        let _ = write_atomic(&self.alive(), t.to_string().as_bytes());
    }
}

pub fn read_events(path: &Path) -> Vec<Event> {
    let Ok(s) = fs::read_to_string(path) else {
        return Vec::new();
    };
    s.lines().filter_map(|l| serde_json::from_str::<Event>(l).ok()).collect()
}

pub fn append_events(path: &Path, events: &[Event]) {
    if events.is_empty() {
        return;
    }
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    let mut buf = String::new();
    for e in events {
        if let Ok(s) = serde_json::to_string(e) {
            buf.push_str(&s);
            buf.push('\n');
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(buf.as_bytes());
    }
}

#[derive(Clone, Copy)]
struct Span {
    a: i64,
    b: Option<i64>,
    est: bool,
}

fn spans(ev: &[Event], open_end: Option<i64>) -> (Vec<Span>, Vec<i64>, Vec<(i64, String)>) {
    let (mut out, mut blips, mut hidden) = (Vec::new(), Vec::new(), Vec::new());
    let mut open: Option<i64> = None;
    for e in ev {
        let close = |open: &mut Option<i64>, out: &mut Vec<Span>, est: bool| {
            if let Some(a) = open.take() {
                out.push(Span { a, b: Some(e.t.max(a)), est });
            }
        };
        match e.k.as_str() {
            "on" => {
                close(&mut open, &mut out, true);
                open = Some(e.t);
            }
            "off" => close(&mut open, &mut out, e.est),
            "seen" => {
                if open.is_some() {
                    close(&mut open, &mut out, false);
                } else {
                    blips.push(e.t);
                }
            }
            "hidden" => {
                close(&mut open, &mut out, true);
                hidden.push((e.t, e.h.clone().unwrap_or_default()));
            }
            _ => {}
        }
    }
    if let Some(a) = open {
        out.push(Span { a, b: open_end.map(|x| x.max(a)), est: open_end.is_some() });
    }
    (out, blips, hidden)
}

/// Union of two observers' journals of the same person (this device + the 24/7 server).
/// Overlapping sessions are joined, duplicates within a minute dropped. An open session in
/// the server copy is treated as lasting until `remote_synced_at` (approximate).
pub fn merge_logs(local: &[Event], remote: &[Event], remote_synced_at: i64) -> Vec<Event> {
    if remote.is_empty() {
        return local.to_vec();
    }
    const JOIN: i64 = 30_000;
    const NEAR: i64 = 60_000;
    let (mut sp, mut blips, mut hidden) = spans(local, None);
    let (sp2, b2, h2) = spans(remote, Some(remote_synced_at));
    sp.extend(sp2);
    blips.extend(b2);
    hidden.extend(h2);
    sp.sort_by_key(|s| s.a);

    let mut joined: Vec<Span> = Vec::new();
    for s in sp {
        if let Some(last) = joined.last_mut() {
            let end = last.b.unwrap_or(i64::MAX);
            if s.a <= end.saturating_add(JOIN) {
                match (last.b, s.b) {
                    (None, _) | (_, None) => {
                        last.b = None;
                        last.est = false;
                    }
                    (Some(b1), Some(b2)) if b2 > b1 => {
                        last.b = Some(b2);
                        last.est = s.est;
                    }
                    _ => {}
                }
                continue;
            }
        }
        joined.push(s);
    }

    let inside = |t: i64| joined.iter().any(|s| t >= s.a - NEAR && t <= s.b.unwrap_or(i64::MAX).saturating_add(NEAR));
    blips.sort_unstable();
    let mut kept_blips: Vec<i64> = Vec::new();
    for t in blips {
        if !inside(t) && kept_blips.last().is_none_or(|p| t - p > NEAR) {
            kept_blips.push(t);
        }
    }
    hidden.sort_by_key(|h| h.0);
    let mut kept_hidden: Vec<(i64, String)> = Vec::new();
    for h in hidden {
        if kept_hidden.last().is_none_or(|p| h.0 - p.0 > NEAR || p.1 != h.1) {
            kept_hidden.push(h);
        }
    }

    // (time, order, event): at equal times "off" sorts before "hidden" and "on".
    let mut out: Vec<(i64, u8, Event)> = Vec::new();
    for s in &joined {
        out.push((s.a, 2, Event::on(s.a)));
        if let Some(b) = s.b {
            out.push((b, 0, Event::off(b, s.est)));
        }
    }
    out.extend(kept_blips.into_iter().map(|t| (t, 1, Event::seen(t))));
    out.extend(kept_hidden.into_iter().map(|(t, h)| (t, 1, Event::hidden(t, &h))));
    out.sort_by_key(|x| (x.0, x.1));
    out.into_iter().map(|x| x.2).collect()
}

#[cfg(test)]
mod merge_tests {
    use super::*;

    fn kinds(v: &[Event]) -> Vec<(String, i64)> {
        v.iter().map(|e| (e.k.clone(), e.t)).collect()
    }

    #[test]
    fn server_fills_the_gap_while_device_was_off() {
        let local = vec![Event::on(1_000), Event::off(100_000, false), Event::on(900_000)];
        let remote = vec![
            Event::on(1_500),
            Event::off(99_000, false),
            Event::on(400_000),
            Event::off(500_000, false),
            Event::on(901_000),
        ];
        let m = merge_logs(&local, &remote, 950_000);
        assert_eq!(
            kinds(&m),
            vec![
                ("on".into(), 1_000),
                ("off".into(), 100_000),
                ("on".into(), 400_000),
                ("off".into(), 500_000),
                ("on".into(), 900_000)
            ]
        );
    }

    #[test]
    fn remote_open_session_ends_at_sync_time() {
        let m = merge_logs(&[], &[Event::on(10_000)], 70_000);
        assert_eq!(kinds(&m), vec![("on".into(), 10_000), ("off".into(), 70_000)]);
        assert!(m[1].est);
    }

    #[test]
    fn duplicate_blips_and_hidden_collapse() {
        let local = vec![Event::seen(50_000), Event::hidden(200_000, "recently")];
        let remote = vec![Event::seen(70_000), Event::hidden(210_000, "recently")];
        let m = merge_logs(&local, &remote, 300_000);
        assert_eq!(kinds(&m), vec![("seen".into(), 50_000), ("hidden".into(), 200_000)]);
    }

    #[test]
    fn no_remote_means_local_unchanged() {
        let local = vec![Event::on(1), Event::off(2, true)];
        assert_eq!(kinds(&merge_logs(&local, &[], 0)), kinds(&local));
    }
}
