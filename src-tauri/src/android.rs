//! Bridge to the Kotlin side (NotifierPlugin) for notifications on Android.

use serde_json::json;
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

pub struct Notifier(PluginHandle<Wry>);

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new("notifier")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.onlineeye.app", "NotifierPlugin")?;
            app.manage(Notifier(handle));
            Ok(())
        })
        .build()
}

pub fn bars(app: &AppHandle, color: &str, light: bool) {
    if let Some(n) = app.try_state::<Notifier>() {
        let handle = n.0.clone();
        let payload = json!({ "color": color, "light": light });
        std::thread::spawn(move || {
            let _ = handle.run_mobile_plugin::<serde_json::Value>("bars", payload);
        });
    }
}

pub fn notify(app: &AppHandle, title: &str, body: &str, sound: Option<String>) {
    if let Some(n) = app.try_state::<Notifier>() {
        let handle = n.0.clone();
        let payload = json!({ "title": title, "body": body, "sound": sound });
        // The call blocks until the main thread answers; keep it off the async runtime.
        std::thread::spawn(move || {
            let _ = handle.run_mobile_plugin::<serde_json::Value>("notify", payload);
        });
    }
}
