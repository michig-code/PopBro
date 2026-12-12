//! PopBro for Android.
//!
//! Same Rust core as the Windows build where it is platform independent
//! (vault crypto, AI providers, tracker list, script-guard heuristics: the
//! files are shared via `#[path]`), plus Android specifics: native WebView
//! tabs through the `popbro-tabs` Kotlin plugin, a PIN vault bound to the
//! Android Keystore, and JNI entry points the Kotlin side calls per request.

#[allow(dead_code)]
#[path = "../../../src-tauri/src/vault_crypto.rs"]
mod vault_crypto;
#[allow(dead_code)]
#[path = "../../../src-tauri/src/ai_stream.rs"]
mod ai_stream;
#[allow(dead_code)]
#[path = "../../../src-tauri/src/ai.rs"]
mod ai;
#[allow(dead_code)]
#[path = "../../../src-tauri/src/blocker_rules.rs"]
mod blocker_rules;
#[allow(dead_code)]
#[path = "../../../src-tauri/src/scriptguard_rules.rs"]
mod scriptguard_rules;

mod aiweb;
mod diag;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod guard;
#[cfg(target_os = "android")]
mod jni_rules;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod tabs;
mod vault;

use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize)]
struct AppInfo {
    name: String,
    version: String,
    platform: &'static str,
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    let info = app.package_info();
    AppInfo { name: info.name.clone(), version: info.version.to_string(), platform: "android" }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_popbro_tabs::init())
        .manage(vault::VaultState::default())
        .manage(ai::AiState::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            vault::vault_status,
            vault::vault_setup,
            vault::vault_unlock,
            vault::vault_lock,
            vault::vault_change_pin,
            vault::vault_reset,
            vault::bookmarks_list,
            vault::bookmark_add,
            vault::bookmark_remove,
            vault::bookmark_is,
            vault::history_add,
            vault::history_list,
            vault::history_clear,
            vault::prefs_get,
            vault::prefs_set,
            tabs::tab_create,
            tabs::tab_navigate,
            tabs::tab_back,
            tabs::tab_forward,
            tabs::tab_reload,
            tabs::tab_stop,
            tabs::tab_show,
            tabs::tab_hide_all,
            tabs::tab_close,
            tabs::tab_close_all,
            tabs::tab_snapshot,
            tabs::tab_set_desktop,
            tabs::set_viewport,
            tabs::guard_proceed,
            tabs::protection_set,
            tabs::app_exit,
            tabs::set_bars,
            tabs::share_url,
            tabs::pick_files,
            tabs::clear_browsing_data,
            tabs::native_call,
            ai::ai_get_config,
            ai::ai_set_config,
            ai::ai_set_key,
            ai::ai_clear_key,
            ai::ai_chat,
            ai::ai_cancel,
        ])
        .setup(|app| {
            vault::init(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running PopBro");
}
