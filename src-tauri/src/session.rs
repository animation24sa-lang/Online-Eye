//! Tiny persistent session storage for grammers.
//!
//! Only what is needed to stay logged in is written to disk (home DC and
//! the per-DC authorization keys). Peer cache and update state live in memory.
//! This avoids pulling in an SQLite engine.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use grammers_session::types::{ChannelState, DcOption, PeerId, PeerInfo, UpdateState, UpdatesState};
use grammers_session::{BoxFuture, Session, SessionData};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct DcDisk {
    id: i32,
    v4: String,
    v6: String,
    key: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Disk {
    home: i32,
    dcs: Vec<DcDisk>,
}

#[derive(Debug)]
pub struct SessionError;

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "session lock poisoned")
    }
}
impl std::error::Error for SessionError {}

pub struct FileSession {
    path: PathBuf,
    data: Mutex<SessionData>,
}

impl FileSession {
    pub fn open(path: PathBuf) -> Self {
        let mut data = SessionData::default();
        if let Some(disk) = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Disk>(&s).ok())
        {
            data.home_dc = disk.home;
            for dc in disk.dcs {
                let (Ok(ipv4), Ok(ipv6)) = (dc.v4.parse(), dc.v6.parse()) else {
                    continue;
                };
                let auth_key = dc
                    .key
                    .and_then(|k| B64.decode(k).ok())
                    .and_then(|v| <[u8; 256]>::try_from(v).ok());
                data.dc_options.insert(dc.id, DcOption { id: dc.id, ipv4, ipv6, auth_key });
            }
        }
        Self { path, data: Mutex::new(data) }
    }

    fn lock(&self) -> Result<MutexGuard<'_, SessionData>, SessionError> {
        self.data.lock().map_err(|_| SessionError)
    }

    fn persist(&self, d: &SessionData) {
        let mut dcs: Vec<DcDisk> = d
            .dc_options
            .values()
            .map(|o| DcDisk {
                id: o.id,
                v4: o.ipv4.to_string(),
                v6: o.ipv6.to_string(),
                key: o.auth_key.map(|k| B64.encode(k)),
            })
            .collect();
        dcs.sort_by_key(|d| d.id);
        let disk = Disk { home: d.home_dc, dcs };
        if let Ok(json) = serde_json::to_string(&disk) {
            let _ = crate::store::write_atomic(&self.path, json.as_bytes());
        }
    }
}

impl Session for FileSession {
    type Error = SessionError;

    fn home_dc_id(&self) -> Result<i32, SessionError> {
        Ok(self.lock()?.home_dc)
    }

    fn set_home_dc_id(&self, dc_id: i32) -> BoxFuture<'_, Result<(), SessionError>> {
        Box::pin(async move {
            let mut d = self.lock()?;
            d.home_dc = dc_id;
            self.persist(&d);
            Ok(())
        })
    }

    fn dc_option(&self, dc_id: i32) -> Result<Option<DcOption>, SessionError> {
        Ok(self.lock()?.dc_options.get(&dc_id).cloned())
    }

    fn set_dc_option(&self, dc_option: &DcOption) -> BoxFuture<'_, Result<(), SessionError>> {
        let dc_option = dc_option.clone();
        Box::pin(async move {
            let mut d = self.lock()?;
            let changed = d.dc_options.get(&dc_option.id) != Some(&dc_option);
            d.dc_options.insert(dc_option.id, dc_option);
            if changed {
                self.persist(&d);
            }
            Ok(())
        })
    }

    fn peer(&self, peer: PeerId) -> BoxFuture<'_, Result<Option<PeerInfo>, SessionError>> {
        Box::pin(async move { Ok(self.lock()?.peer_infos.get(&peer).cloned()) })
    }

    fn cache_peer(&self, peer: PeerInfo) -> BoxFuture<'_, Result<(), SessionError>> {
        Box::pin(async move {
            let mut d = self.lock()?;
            // Keep the in-memory cache bounded.
            if d.peer_infos.len() > 20_000 {
                d.peer_infos = HashMap::new();
            }
            d.peer_infos
                .entry(peer.id())
                .or_insert_with(|| peer.clone())
                .extend_info(&peer);
            Ok(())
        })
    }

    fn updates_state(&self) -> BoxFuture<'_, Result<UpdatesState, SessionError>> {
        Box::pin(async move { Ok(self.lock()?.updates_state.clone()) })
    }

    fn set_update_state(&self, update: UpdateState) -> BoxFuture<'_, Result<(), SessionError>> {
        Box::pin(async move {
            let mut d = self.lock()?;
            match update {
                UpdateState::All(s) => d.updates_state = s,
                UpdateState::Primary { pts, date, seq } => {
                    d.updates_state.pts = pts;
                    d.updates_state.date = date;
                    d.updates_state.seq = seq;
                }
                UpdateState::Secondary { qts } => d.updates_state.qts = qts,
                UpdateState::Channel { id, pts } => {
                    d.updates_state.channels.retain(|c| c.id != id);
                    d.updates_state.channels.push(ChannelState { id, pts });
                }
            }
            Ok(())
        })
    }
}
