//! Notification sounds: a few synthesized built-ins plus a user-provided clip.

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;

pub const BUILTIN: &[&str] = &["drop", "bell", "chime", "pulse", "glass"];
const RATE: u32 = 22_050;

fn dir(base: &Path) -> PathBuf {
    base.join("sounds")
}

/// A person's own notification sound.
pub fn person_path(base: &Path, id: i64) -> PathBuf {
    dir(base).join(format!("person-{id}.wav"))
}

/// Like [`path`], but also understands "own" (the sound uploaded for one person).
pub fn resolve(base: &Path, name: &str, target: Option<i64>) -> Option<PathBuf> {
    if name == "own" {
        let p = person_path(base, target?);
        return p.exists().then_some(p);
    }
    path(base, name)
}

/// Path of a playable WAV for the given sound name, generating built-ins on demand.
pub fn path(base: &Path, name: &str) -> Option<PathBuf> {
    let d = dir(base);
    if name == "custom" {
        let p = d.join("custom.wav");
        return p.exists().then_some(p);
    }
    if !BUILTIN.contains(&name) {
        return None;
    }
    let p = d.join(format!("{name}-v1.wav"));
    if !p.exists() {
        let _ = std::fs::create_dir_all(&d);
        let _ = crate::store::write_atomic(&p, &wav(&synth(name)));
    }
    Some(p)
}

pub fn has_custom(base: &Path) -> bool {
    dir(base).join("custom.wav").exists()
}

pub fn data_url(base: &Path, name: &str, target: Option<i64>) -> Result<String, String> {
    let p = resolve(base, name, target).ok_or("Звук не найден")?;
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    Ok(format!("data:audio/wav;base64,{}", B64.encode(bytes)))
}

/// Stores a WAV clip prepared (trimmed and encoded) by the UI: the common custom
/// sound, or a person's own sound when `target` is set.
pub fn save_custom(base: &Path, b64: &str, target: Option<i64>) -> Result<(), String> {
    let b64 = b64.split_once(',').map(|(_, d)| d).unwrap_or(b64);
    let bytes = B64.decode(b64.trim()).map_err(|_| "Повреждённые данные звука")?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Нужен WAV-файл".into());
    }
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("Звук слишком большой".into());
    }
    let d = dir(base);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let file = match target {
        Some(id) => person_path(base, id),
        None => d.join("custom.wav"),
    };
    crate::store::write_atomic(&file, &bytes).map_err(|e| e.to_string())
}

/// Reads a sound file and applies the volume (0-150 %). Louder than 100 % is
/// soft-limited so it does not crackle. Non-16-bit files are returned unchanged.
pub fn prepared(p: &Path, volume: u8) -> Option<Vec<u8>> {
    let mut bytes = std::fs::read(p).ok()?;
    if volume == 100 {
        return Some(bytes);
    }
    let gain = volume as f32 / 100.0;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Some(bytes);
    }
    let (mut pcm16, mut pos) = (false, 12usize);
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
        let body = pos + 8;
        if id == b"fmt " && body + 16 <= bytes.len() {
            let format = u16::from_le_bytes([bytes[body], bytes[body + 1]]);
            let bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
            pcm16 = format == 1 && bits == 16;
        } else if id == b"data" && pcm16 {
            let end = (body + size).min(bytes.len());
            for i in (body..end.saturating_sub(1)).step_by(2) {
                let x = i16::from_le_bytes([bytes[i], bytes[i + 1]]) as f32 / 32768.0 * gain;
                let y = if gain > 1.0 { x.tanh() } else { x };
                let v = (y.clamp(-1.0, 1.0) * 32767.0) as i16;
                bytes[i..i + 2].copy_from_slice(&v.to_le_bytes());
            }
            break;
        }
        pos = body + size + (size & 1);
    }
    Some(bytes)
}

#[cfg(windows)]
static PLAYING: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// Plays WAV bytes without blocking (Windows). The buffer is kept alive while it plays.
#[cfg(windows)]
pub fn play_bytes(bytes: Vec<u8>) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let mut buf = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        // Stop the previous sound before its buffer is replaced.
        PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
    }
    *buf = bytes;
    unsafe {
        PlaySoundW(buf.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn play_bytes(_bytes: Vec<u8>) {}

fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Adds a decaying tone made of harmonic partials `(ratio, gain, decay)`.
fn tone(buf: &mut [f32], start: f32, freq: f32, amp: f32, partials: &[(f32, f32, f32)]) {
    let s0 = (start * RATE as f32) as usize;
    for (i, v) in buf.iter_mut().enumerate().skip(s0) {
        let t = (i - s0) as f32 / RATE as f32;
        let attack = (t / 0.004).min(1.0);
        let mut x = 0.0;
        for &(ratio, gain, decay) in partials {
            x += gain * (TAU * freq * ratio * t).sin() * (-t * decay).exp();
        }
        *v += amp * attack * x;
    }
}

fn synth(name: &str) -> Vec<f32> {
    let secs = match name {
        "bell" => 1.8,
        "chime" => 1.4,
        "glass" => 1.5,
        "pulse" => 0.6,
        _ => 0.5,
    };
    let mut b = vec![0.0f32; (secs * RATE as f32) as usize];
    match name {
        "drop" => {
            // Two water droplets: fast downward pitch sweeps.
            for (start, f0) in [(0.0f32, 1900.0f32), (0.17, 1500.0)] {
                let s0 = (start * RATE as f32) as usize;
                let mut phase = 0.0f32;
                for (i, v) in b.iter_mut().enumerate().skip(s0) {
                    let t = (i - s0) as f32 / RATE as f32;
                    let f = 650.0 + (f0 - 650.0) * (-t * 38.0).exp();
                    phase += TAU * f / RATE as f32;
                    *v += 0.9 * phase.sin() * (-t * 26.0).exp() * (t / 0.002).min(1.0);
                }
            }
        }
        "bell" => tone(&mut b, 0.0, 1046.5, 0.8, &[(1.0, 1.0, 2.6), (2.0, 0.5, 4.0), (3.01, 0.28, 6.0), (4.2, 0.14, 9.0), (5.4, 0.08, 12.0)]),
        "chime" => {
            for (i, f) in [1318.5f32, 1975.5, 2637.0].iter().enumerate() {
                tone(&mut b, i as f32 * 0.13, *f, 0.55, &[(1.0, 1.0, 4.5), (2.0, 0.25, 8.0)]);
            }
        }
        "pulse" => {
            for i in 0..3 {
                tone(&mut b, i as f32 * 0.13, 880.0, 0.75, &[(1.0, 1.0, 28.0), (2.0, 0.3, 40.0)]);
            }
        }
        _ => {
            // "glass": FM tone with a decaying modulation index.
            for (i, v) in b.iter_mut().enumerate() {
                let t = i as f32 / RATE as f32;
                let index = 2.6 * (-t * 5.0).exp();
                let m = (TAU * 1567.98 * 3.5 * t).sin() * index;
                *v = 0.8 * (TAU * 1567.98 * t + m).sin() * (-t * 3.2).exp() * (t / 0.003).min(1.0);
            }
        }
    }
    let peak = b.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    let k = 0.85 / peak;
    let n = b.len();
    for (i, v) in b.iter_mut().enumerate() {
        // Short fade-out to avoid clicks.
        let tail = ((n - i) as f32 / (0.02 * RATE as f32)).min(1.0);
        *v *= k * tail;
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_scales_pcm16() {
        let w = wav(&[0.5, -0.5]);
        let p = std::env::temp_dir().join("oe-vol-test.wav");
        std::fs::write(&p, &w).unwrap();
        let half = prepared(&p, 50).unwrap();
        let s0 = i16::from_le_bytes([half[44], half[45]]);
        assert!((s0 as i32 - 8191).abs() <= 2, "{s0}");
        let loud = prepared(&p, 150).unwrap();
        let s1 = i16::from_le_bytes([loud[44], loud[45]]);
        assert!(s1 > 16383 && s1 < 32767, "{s1}");
        let _ = std::fs::remove_file(p);
    }
}
