//! "Came online" notifications with a custom sound and volume, on desktop and Android.
//! Each person can have their own sound and volume; otherwise the common ones apply.

use tauri::AppHandle;

use crate::store::Target;
use crate::tg::core;

/// The sound + volume that apply to a person (or the common ones for `None`).
fn choice(app: &AppHandle, t: Option<&Target>) -> (String, u8) {
    let core = core(app);
    let c = core.cfg.lock().unwrap();
    let sound = t.and_then(|t| t.sound.clone()).unwrap_or_else(|| c.settings.sound.clone());
    let volume = t.and_then(|t| t.volume).unwrap_or(c.settings.volume);
    (sound, volume)
}

fn sound_bytes(app: &AppHandle, t: Option<&Target>) -> Option<Vec<u8>> {
    let (name, volume) = choice(app, t);
    if volume == 0 {
        return None;
    }
    let p = crate::sound::resolve(&core(app).dir, &name, t.map(|t| t.id))?;
    crate::sound::prepared(&p, volume)
}

pub fn online(app: &AppHandle, t: &Target) {
    if !core(app).cfg.lock().unwrap().settings.notify || !t.notify {
        return;
    }
    let title = format!("{} в сети", t.name);
    let body = match &t.username {
        Some(u) => format!("@{u} · Online Eye"),
        None => "Online Eye".to_string(),
    };
    show(app, &title, &body, sound_bytes(app, Some(t)));
}

/// A notification with the common sound/volume (used by Discord come-online).
pub fn generic(app: &AppHandle, title: &str, body: &str) {
    if !core(app).cfg.lock().unwrap().settings.notify {
        return;
    }
    show(app, title, body, sound_bytes(app, None));
}

/// Test notification, either with the common settings or with one person's.
pub fn test(app: &AppHandle, target: Option<i64>) {
    let t = target.and_then(|id| core(app).targets.lock().unwrap().iter().find(|t| t.id == id).cloned());
    let title = match &t {
        Some(t) => format!("{} в сети", t.name),
        None => "Проверка уведомления".to_string(),
    };
    show(app, &title, "Так будет выглядеть уведомление · Online Eye", sound_bytes(app, t.as_ref()));
}

#[cfg(desktop)]
fn show(app: &AppHandle, title: &str, body: &str, sound: Option<Vec<u8>>) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
    if let Some(b) = sound {
        crate::sound::play_bytes(b);
    }
}

#[cfg(target_os = "android")]
fn show(app: &AppHandle, title: &str, body: &str, sound: Option<Vec<u8>>) {
    // MediaPlayer on the Kotlin side plays a file; write the volume-adjusted clip.
    let path = sound.and_then(|b| {
        let p = core(app).dir.join("sounds").join("_play.wav");
        crate::store::write_atomic(&p, &b).ok().map(|_| p.to_string_lossy().to_string())
    });
    crate::android::notify(app, title, body, path);
}

#[cfg(all(mobile, not(target_os = "android")))]
fn show(_app: &AppHandle, _title: &str, _body: &str, _sound: Option<Vec<u8>>) {}
