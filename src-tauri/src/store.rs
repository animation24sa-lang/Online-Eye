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
        if events.is_empty() {
            return;
        }
        let path = self.log(id);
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

    pub fn read_log(&self, id: i64) -> Vec<Event> {
        let Ok(s) = fs::read_to_string(self.log(id)) else {
            return Vec::new();
        };
        s.lines()
            .filter_map(|l| serde_json::from_str::<Event>(l).ok())
            .collect()
    }

    pub fn last_event(&self, id: i64) -> Option<Event> {
        let s = fs::read_to_string(self.log(id)).ok()?;
        s.lines()
            .rev()
            .find_map(|l| serde_json::from_str::<Event>(l).ok())
    }

    pub fn clear_log(&self, id: i64) {
        let _ = fs::remove_file(self.log(id));
    }

    pub fn read_alive(&self) -> Option<i64> {
        fs::read_to_string(self.alive()).ok()?.trim().parse().ok()
    }
    pub fn write_alive(&self, t: i64) {
        let _ = write_atomic(&self.alive(), t.to_string().as_bytes());
    }
}
