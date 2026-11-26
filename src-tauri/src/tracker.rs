//! Pure status-transition logic: turns raw Telegram statuses into log events.

use serde::Serialize;

use crate::store::Event;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Live {
    Unknown,
    Online { since: i64, expires: i64 },
    Offline { was: i64 },
    Hidden(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub enum Obs {
    Online(i64),
    Offline(i64),
    Hidden(&'static str),
}

pub struct TState {
    pub live: Live,
    pub last: Option<Event>,
    /// Last moment the person was registered online by the app.
    pub reg: Option<i64>,
}

/// Last registered "online" moment found in a log.
pub fn last_reg(events: &[Event]) -> Option<i64> {
    events.iter().rev().find(|e| e.k != "hidden").map(|e| e.t)
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct StatusView {
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<&'static str>,
}

pub fn view(l: &Live) -> StatusView {
    let mut v = StatusView { kind: "unknown", since: None, last_seen: None, hidden: None };
    match *l {
        Live::Unknown => {}
        Live::Online { since, .. } => {
            v.kind = "online";
            v.since = Some(since);
        }
        Live::Offline { was } => {
            v.kind = "offline";
            v.last_seen = Some(was);
        }
        Live::Hidden(h) => {
            v.kind = "hidden";
            v.hidden = Some(h);
        }
    }
    v
}

pub fn obs_from(status: Option<&grammers_tl_types::enums::UserStatus>, now: i64) -> Obs {
    use grammers_tl_types::enums::UserStatus as S;
    match status {
        Some(S::Online(o)) => {
            let exp = o.expires as i64 * 1000;
            if exp + 30_000 < now {
                Obs::Offline(exp)
            } else {
                Obs::Online(exp)
            }
        }
        Some(S::Offline(o)) => Obs::Offline(o.was_online as i64 * 1000),
        // by_me: hidden only because *you* hid your own last seen (Telegram's reciprocity rule).
        Some(S::Recently(r)) => Obs::Hidden(if r.by_me { "by_me" } else { "recently" }),
        Some(S::LastWeek(_)) => Obs::Hidden("week"),
        Some(S::LastMonth(_)) => Obs::Hidden("month"),
        Some(S::Empty) | None => Obs::Hidden("long"),
    }
}

/// Apply a new observation. `hb` is the last moment the app was known to be
/// running before this launch (used to close sessions left open by a restart).
pub fn step(st: &mut TState, obs: Obs, now: i64, hb: Option<i64>) -> Vec<Event> {
    let mut ev = Vec::new();
    let first = matches!(st.live, Live::Unknown);
    let open_on = if first {
        st.last.as_ref().filter(|e| e.k == "on").map(|e| e.t)
    } else {
        None
    };
    // Last moment the app was alive, never before the open session started.
    let alive_at = |on_t: i64| hb.unwrap_or(on_t).max(on_t).min(now);

    match obs {
        Obs::Online(exp) => match st.live {
            Live::Online { since, .. } => st.live = Live::Online { since, expires: exp },
            _ => {
                let mut since = now;
                match open_on {
                    // The app was restarted quickly while the person stayed online.
                    Some(on_t) if now - alive_at(on_t) < 180_000 => since = on_t,
                    Some(on_t) => {
                        ev.push(Event::off(alive_at(on_t), true));
                        ev.push(Event::on(now));
                    }
                    None => ev.push(Event::on(now)),
                }
                st.live = Live::Online { since, expires: exp };
            }
        },
        Obs::Offline(was) => {
            match st.live {
                Live::Online { since, .. } => ev.push(Event::off(was.clamp(since, now), false)),
                _ => {
                    if let Some(on_t) = open_on {
                        if was >= on_t {
                            ev.push(Event::off(was.min(now), false));
                        } else {
                            ev.push(Event::off(alive_at(on_t), true));
                        }
                    } else {
                        // A whole visit happened between two checks (or while the app was off).
                        let mut threshold = st.last.as_ref().map(|e| e.t);
                        if let Live::Offline { was: w0 } = st.live {
                            threshold = Some(threshold.map_or(w0, |t| t.max(w0)));
                        }
                        if let Some(th) = threshold {
                            if was > th + 1500 && was <= now + 5_000 {
                                ev.push(Event::seen(was.min(now)));
                            }
                        }
                    }
                }
            }
            st.live = Live::Offline { was };
        }
        Obs::Hidden(h) => {
            if let Live::Online { .. } = st.live {
                ev.push(Event::off(now, true));
            } else if let Some(on_t) = open_on {
                ev.push(Event::off(alive_at(on_t), true));
            }
            let same = matches!(st.live, Live::Hidden(x) if x == h)
                || (first
                    && st
                        .last
                        .as_ref()
                        .is_some_and(|e| e.k == "hidden" && e.h.as_deref() == Some(h)));
            let brand_new = first && st.last.is_none();
            if !same && !brand_new {
                ev.push(Event::hidden(now, h));
            }
            st.live = Live::Hidden(h);
        }
    }
    if let Some(e) = ev.last() {
        st.last = Some(e.clone());
    }
    ev
}

/// Adaptive polling pace: asks Telegram as often as it tolerates.
///
/// Telegram answers too-frequent requests with FLOOD_WAIT (a forced pause). Instead of
/// a fixed rate we slow down a bit after every pause, so it does not repeat, and creep
/// back up while things stay calm. The learned value is saved and reused next launch.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    ms: u64,
    floor: u64,
    calm: u32,
}

impl Pace {
    pub const CEIL: u64 = 60_000;
    /// Successful polls in a row before we try going faster.
    const CALM: u32 = 90;

    pub fn new(start_ms: u64, floor: u64) -> Self {
        let start = if start_ms == 0 { 2_000 } else { start_ms };
        Self { ms: start.clamp(floor, Self::CEIL), floor, calm: 0 }
    }
    pub fn ms(&self) -> u64 {
        self.ms
    }
    /// A successful poll. Returns true when the pace changed (worth saving).
    pub fn ok(&mut self) -> bool {
        self.calm += 1;
        if self.calm < Self::CALM || self.ms <= self.floor {
            return false;
        }
        self.calm = 0;
        self.ms = (self.ms * 9 / 10).max(self.floor);
        true
    }
    /// Telegram asked for a pause of `secs`: slow down so it does not happen again.
    pub fn flood(&mut self, secs: u64) {
        self.calm = 0;
        let grown = if secs > 60 { self.ms * 2 } else { self.ms * 3 / 2 + 500 };
        self.ms = grown.clamp(self.floor, Self::CEIL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pace_backs_off_and_recovers() {
        let mut p = Pace::new(0, 1_000);
        assert_eq!(p.ms(), 2_000);
        p.flood(10);
        assert_eq!(p.ms(), 3_500);
        p.flood(600);
        assert_eq!(p.ms(), 7_000);
        // Speeds up again only after a long calm streak, never below the floor.
        for _ in 0..89 {
            assert!(!p.ok());
        }
        assert!(p.ok());
        assert_eq!(p.ms(), 6_300);
        for _ in 0..10_000 {
            p.ok();
        }
        assert_eq!(p.ms(), 1_000);
        let mut q = Pace::new(50, 1_000);
        assert_eq!(q.ms(), 1_000);
        for _ in 0..20 {
            q.flood(3600);
        }
        assert_eq!(q.ms(), Pace::CEIL);
    }

    fn st() -> TState {
        TState { live: Live::Unknown, last: None, reg: None }
    }

    #[test]
    fn online_offline_cycle() {
        let mut s = st();
        assert!(step(&mut s, Obs::Offline(1_000), 10_000, None).is_empty());
        let e = step(&mut s, Obs::Online(400_000), 20_000, None);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].k, "on");
        assert!(step(&mut s, Obs::Online(500_000), 30_000, None).is_empty());
        let e = step(&mut s, Obs::Offline(35_000), 40_000, None);
        assert_eq!((e[0].k.as_str(), e[0].t, e[0].est), ("off", 35_000, false));
    }

    #[test]
    fn missed_visit_between_polls() {
        let mut s = st();
        step(&mut s, Obs::Offline(1_000), 10_000, None);
        let e = step(&mut s, Obs::Offline(15_000), 20_000, None);
        assert_eq!(e[0].k, "seen");
        assert_eq!(e[0].t, 15_000);
    }

    #[test]
    fn restart_closes_open_session() {
        let mut s = TState { live: Live::Unknown, last: Some(Event::on(1_000)), reg: None };
        let e = step(&mut s, Obs::Offline(5_000), 100_000, Some(50_000));
        assert_eq!((e[0].k.as_str(), e[0].t, e[0].est), ("off", 5_000, false));

        let mut s = TState { live: Live::Unknown, last: Some(Event::on(1_000)), reg: None };
        let e = step(&mut s, Obs::Online(900_000), 1_000_000, Some(50_000));
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].k.as_str(), e[0].t, e[0].est), ("off", 50_000, true));
        assert_eq!(e[1].k, "on");

        let mut s = TState { live: Live::Unknown, last: Some(Event::on(1_000)), reg: None };
        assert!(step(&mut s, Obs::Online(900_000), 60_000, Some(50_000)).is_empty());
        assert_eq!(s.live, Live::Online { since: 1_000, expires: 900_000 });
    }

    #[test]
    fn hidden_logged_once() {
        let mut s = st();
        assert!(step(&mut s, Obs::Hidden("recently"), 1_000, None).is_empty());
        assert!(step(&mut s, Obs::Hidden("recently"), 2_000, None).is_empty());
        let mut s = TState { live: Live::Unknown, last: Some(Event::off(10, false)), reg: None };
        assert_eq!(step(&mut s, Obs::Hidden("week"), 3_000, None)[0].k, "hidden");
        assert!(step(&mut s, Obs::Hidden("week"), 4_000, None).is_empty());
    }
}
