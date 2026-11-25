//! "Came online" notifications with a custom sound, on desktop and Android.

use std::path::PathBuf;

use tauri::AppHandle;

use crate::store::Target;
use crate::tg::core;

pub fn online(app: &AppHandle, t: &Target) {
    let core = core(app);
    let (on, sound) = {
        let c = core.cfg.lock().unwrap();
        (c.settings.notify, c.settings.sound.clone())
    };
    if !on || !t.notify {
        return;
    }
    let title = format!("{} в сети", t.name);
    let body = match &t.username {
        Some(u) => format!("@{u} · Online Eye"),
        None => "Online Eye".to_string(),
    };
    show(app, &title, &body, crate::sound::path(&core.dir, &sound));
}

pub fn test(app: &AppHandle) {
    let core = core(app);
    let sound = core.cfg.lock().unwrap().settings.sound.clone();
    show(app, "Проверка уведомления", "Так будет выглядеть «… в сети»", crate::sound::path(&core.dir, &sound));
}

#[cfg(desktop)]
fn show(app: &AppHandle, title: &str, body: &str, sound: Option<PathBuf>) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title(title).body(body).show();
    if let Some(p) = sound {
        crate::sound::play_native(&p);
    }
}

#[cfg(target_os = "android")]
fn show(app: &AppHandle, title: &str, body: &str, sound: Option<PathBuf>) {
    crate::android::notify(app, title, body, sound.map(|p| p.to_string_lossy().to_string()));
}

#[cfg(all(mobile, not(target_os = "android")))]
fn show(_app: &AppHandle, _title: &str, _body: &str, _sound: Option<PathBuf>) {}
