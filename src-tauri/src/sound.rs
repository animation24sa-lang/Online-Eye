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

pub fn data_url(base: &Path, name: &str) -> Result<String, String> {
    let p = path(base, name).ok_or("Звук не найден")?;
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    Ok(format!("data:audio/wav;base64,{}", B64.encode(bytes)))
}

/// Stores a WAV clip prepared (trimmed and encoded) by the UI.
pub fn save_custom(base: &Path, b64: &str) -> Result<(), String> {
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
    crate::store::write_atomic(&d.join("custom.wav"), &bytes).map_err(|e| e.to_string())
}

/// Plays a WAV file without blocking (desktop).
#[cfg(windows)]
pub fn play_native(p: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        PlaySoundW(w.as_ptr(), std::ptr::null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn play_native(_p: &Path) {}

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
