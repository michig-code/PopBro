//! PopBro vault on Android: unlocked with a 4–6 digit PIN.
//!
//! A short PIN alone could be brute-forced offline in seconds, so the key is
//! derived (Argon2id, same parameters and file format as on Windows) from
//! the PIN *plus* a 32-byte device secret that only this phone's Android
//! Keystore can decrypt (see `deviceSecret` in TabsPlugin.kt). Copying the
//! app's files off the phone is therefore useless, and on the phone itself
//! repeated wrong PINs are slowed down by an escalating wait.
//!
//! Files in the app's private data dir:
//! * `vault.json`   – KDF parameters, salt, verifier (vault_crypto::VaultFile)
//! * `store.enc`    – bookmarks, history, settings, AI keys (AES-256-GCM)
//! * `lockout.json` – failed attempts + wait until (not secret)
//!
//! Cookies and site data live in the WebView's own storage inside the app
//! sandbox (Android file-based encryption); "clear browsing data" wipes them.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, Manager};
use tauri_plugin_popbro_tabs::NativeExt;
use zeroize::Zeroizing;

use crate::vault_crypto::{self as vc, Key, VaultFile};

const MAX_HISTORY: usize = 1000;
/// Wrong PINs allowed before waits start; then 30 s, 60 s, 2 min … max 1 h.
const FREE_TRIES: u32 = 4;
const MAX_WAIT_SECS: u64 = 3600;

#[derive(Serialize, Deserialize, Clone)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    pub added: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Visit {
    pub title: String,
    pub url: String,
    pub at: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct Store {
    #[serde(default)]
    bookmarks: Vec<Bookmark>,
    #[serde(default)]
    history: Vec<Visit>,
    #[serde(default)]
    settings: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Default)]
struct Lockout {
    fails: u32,
    until: u64,
}

#[derive(Default)]
struct Inner {
    key: Option<Key>,
    store: Option<Store>,
}

#[derive(Default)]
pub struct VaultState {
    inner: Mutex<Inner>,
    /// Serialises setup / unlock / change (Argon2 is slow; no double runs).
    busy: tokio::sync::Mutex<()>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn dir(app: &AppHandle) -> PathBuf {
    let d = app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from("."));
    let _ = fs::create_dir_all(&d);
    d
}

fn vault_path(app: &AppHandle) -> PathBuf {
    dir(app).join("vault.json")
}
fn store_path(app: &AppHandle) -> PathBuf {
    dir(app).join("store.enc")
}
fn lockout_path(app: &AppHandle) -> PathBuf {
    dir(app).join("lockout.json")
}

fn state(app: &AppHandle) -> &VaultState {
    app.state::<VaultState>().inner()
}

pub fn init(app: &AppHandle) {
    crate::diag::log(format!("vault dir {}", dir(app).display()));
}

fn check_pin(pin: &str) -> Result<(), String> {
    let n = pin.chars().count();
    if !(4..=6).contains(&n) || !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err("pin-format".into());
    }
    Ok(())
}

/// PIN + Keystore-protected device secret → the password string fed to Argon2.
async fn secret_password(app: &AppHandle, pin: &str) -> Result<Zeroizing<String>, String> {
    let r: Value = app.native().call("deviceSecret", serde_json::json!({})).await?;
    let secret = r["secret"].as_str().ok_or("keystore: no secret")?;
    if B64.decode(secret).map(|b| b.len()).unwrap_or(0) != 32 {
        return Err("keystore: bad secret".into());
    }
    Ok(Zeroizing::new(format!("popbro-pin:{pin}:{secret}")))
}

fn read_lockout(app: &AppHandle) -> Lockout {
    fs::read(lockout_path(app)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_lockout(app: &AppHandle, l: &Lockout) {
    if let Ok(b) = serde_json::to_vec(l) {
        let _ = vc::atomic_write(&lockout_path(app), |f| std::io::Write::write_all(f, &b));
    }
}

fn wait_for(fails: u32) -> u64 {
    if fails <= FREE_TRIES {
        return 0;
    }
    let exp = (fails - FREE_TRIES - 1).min(10);
    (30u64 << exp).min(MAX_WAIT_SECS)
}

fn save_store(app: &AppHandle, key: &Key, store: &Store) -> Result<(), String> {
    let plain = Zeroizing::new(serde_json::to_vec(store).map_err(|e| e.to_string())?);
    let ct = vc::encrypt_bytes(key, &plain).map_err(|e| e.to_string())?;
    vc::atomic_write(&store_path(app), |f| std::io::Write::write_all(f, &ct)).map_err(|e| e.to_string())
}

fn load_store(app: &AppHandle, key: &Key) -> Result<Store, String> {
    let p = store_path(app);
    if !p.exists() {
        return Ok(Store::default());
    }
    let ct = fs::read(&p).map_err(|e| e.to_string())?;
    let plain = vc::decrypt_bytes(key, &ct).map_err(|e| format!("store.enc: {e}"))?;
    serde_json::from_slice(&plain).map_err(|e| e.to_string())
}

pub fn is_unlocked(app: &AppHandle) -> bool {
    state(app).inner.lock().unwrap().key.is_some()
}

pub fn require_unlocked(app: &AppHandle) -> Result<(), String> {
    if is_unlocked(app) {
        Ok(())
    } else {
        Err("locked".into())
    }
}

fn with_store<T>(app: &AppHandle, write: bool, f: impl FnOnce(&mut Store) -> T) -> Result<T, String> {
    let mut g = state(app).inner.lock().unwrap();
    let Inner { key, store } = &mut *g;
    let (Some(key), Some(store)) = (key.as_ref(), store.as_mut()) else {
        return Err("locked".into());
    };
    let out = f(store);
    if write {
        save_store(app, key, store)?;
    }
    Ok(out)
}

pub fn setting_json(app: &AppHandle, key: &str) -> Option<Value> {
    with_store(app, false, |s| s.settings.get(key).cloned()).ok().flatten()
}

pub fn setting_bool(app: &AppHandle, key: &str) -> Option<bool> {
    setting_json(app, key).and_then(|v| v.as_bool())
}

pub fn set_setting_json(app: &AppHandle, key: &str, value: Value) -> Result<(), String> {
    with_store(app, true, |s| {
        if value.is_null() {
            s.settings.remove(key);
        } else {
            s.settings.insert(key.to_string(), value);
        }
    })
}

/* ------------------------------------------------------------ commands */

#[derive(Serialize)]
pub struct VaultStatus {
    initialized: bool,
    unlocked: bool,
    /// seconds until the next PIN attempt is allowed
    wait: u64,
    fails: u32,
}

#[tauri::command]
pub async fn vault_status(app: AppHandle) -> VaultStatus {
    let l = read_lockout(&app);
    VaultStatus {
        initialized: vault_path(&app).exists(),
        unlocked: is_unlocked(&app),
        wait: l.until.saturating_sub(now()),
        fails: l.fails,
    }
}

#[tauri::command]
pub async fn vault_setup(app: AppHandle, pin: String) -> Result<(), String> {
    let pin = Zeroizing::new(pin);
    check_pin(&pin)?;
    let _busy = state(&app).busy.lock().await;
    if vault_path(&app).exists() {
        return Err("already-initialized".into());
    }
    let pw = secret_password(&app, &pin).await?;
    let (vf, key) = tauri::async_runtime::spawn_blocking(move || VaultFile::create(&pw))
        .await
        .map_err(|e| e.to_string())??;
    let store = Store::default();
    save_store(&app, &key, &store)?;
    let json = serde_json::to_vec_pretty(&vf).map_err(|e| e.to_string())?;
    vc::atomic_write(&vault_path(&app), |f| std::io::Write::write_all(f, &json)).map_err(|e| e.to_string())?;
    write_lockout(&app, &Lockout::default());
    {
        let mut g = state(&app).inner.lock().unwrap();
        g.key = Some(key);
        g.store = Some(store);
    }
    crate::tabs::apply_protection(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn vault_unlock(app: AppHandle, pin: String) -> Result<(), String> {
    let pin = Zeroizing::new(pin);
    check_pin(&pin)?;
    let _busy = state(&app).busy.lock().await;
    if is_unlocked(&app) {
        return Ok(());
    }
    let mut l = read_lockout(&app);
    let wait = l.until.saturating_sub(now());
    if wait > 0 {
        return Err(format!("wait:{wait}"));
    }
    let raw = fs::read(vault_path(&app)).map_err(|_| "not-initialized".to_string())?;
    let vf: VaultFile = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let pw = secret_password(&app, &pin).await?;
    let key = tauri::async_runtime::spawn_blocking(move || vf.open(&pw)).await.map_err(|e| e.to_string())??;
    let Some(key) = key else {
        l.fails += 1;
        let w = wait_for(l.fails);
        l.until = if w > 0 { now() + w } else { 0 };
        write_lockout(&app, &l);
        return Err(if w > 0 { format!("wrong-pin-wait:{w}") } else { "wrong-pin".into() });
    };
    let store = load_store(&app, &key)?;
    write_lockout(&app, &Lockout::default());
    {
        let mut g = state(&app).inner.lock().unwrap();
        g.key = Some(key);
        g.store = Some(store);
    }
    crate::tabs::apply_protection(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn vault_lock(app: AppHandle) -> Result<(), String> {
    let _ = crate::tabs::tab_close_all(app.clone()).await;
    let mut g = state(&app).inner.lock().unwrap();
    g.key = None;
    g.store = None;
    Ok(())
}

#[tauri::command]
pub async fn vault_change_pin(app: AppHandle, old_pin: String, new_pin: String) -> Result<(), String> {
    let (old_pin, new_pin) = (Zeroizing::new(old_pin), Zeroizing::new(new_pin));
    check_pin(&old_pin)?;
    check_pin(&new_pin)?;
    let _busy = state(&app).busy.lock().await;
    require_unlocked(&app)?;
    let raw = fs::read(vault_path(&app)).map_err(|e| e.to_string())?;
    let vf: VaultFile = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let old_pw = secret_password(&app, &old_pin).await?;
    let ok = tauri::async_runtime::spawn_blocking(move || vf.open(&old_pw)).await.map_err(|e| e.to_string())??;
    if ok.is_none() {
        return Err("wrong-pin".into());
    }
    let new_pw = secret_password(&app, &new_pin).await?;
    let (nvf, nkey) = tauri::async_runtime::spawn_blocking(move || VaultFile::create(&new_pw))
        .await
        .map_err(|e| e.to_string())??;
    // Re-encrypt the store with the new key first, then switch vault.json.
    {
        let g = state(&app).inner.lock().unwrap();
        let store = g.store.as_ref().ok_or("locked")?;
        save_store(&app, &nkey, store)?;
    }
    let json = serde_json::to_vec_pretty(&nvf).map_err(|e| e.to_string())?;
    vc::atomic_write(&vault_path(&app), |f| std::io::Write::write_all(f, &json)).map_err(|e| e.to_string())?;
    state(&app).inner.lock().unwrap().key = Some(nkey);
    Ok(())
}

/// "Forgot PIN": delete the vault (bookmarks, history, keys) and site data.
#[tauri::command]
pub async fn vault_reset(app: AppHandle) -> Result<(), String> {
    let _busy = state(&app).busy.lock().await;
    let _ = crate::tabs::tab_close_all(app.clone()).await;
    let _ = crate::tabs::clear_browsing_data(app.clone()).await;
    for p in [vault_path(&app), store_path(&app), lockout_path(&app)] {
        let _ = fs::remove_file(p);
    }
    let mut g = state(&app).inner.lock().unwrap();
    g.key = None;
    g.store = None;
    Ok(())
}

fn normalize_url(url: &str) -> Result<String, String> {
    let u = tauri::Url::parse(url.trim()).map_err(|e| e.to_string())?;
    match u.scheme() {
        "http" | "https" => Ok(u.to_string()),
        s => Err(format!("scheme not allowed: {s}")),
    }
}

#[tauri::command]
pub async fn bookmarks_list(app: AppHandle) -> Result<Vec<Bookmark>, String> {
    with_store(&app, false, |s| s.bookmarks.clone())
}

#[tauri::command]
pub async fn bookmark_add(app: AppHandle, title: String, url: String) -> Result<(), String> {
    let url = normalize_url(&url)?;
    with_store(&app, true, |s| {
        if !s.bookmarks.iter().any(|b| b.url == url) {
            s.bookmarks.insert(0, Bookmark { title: title.chars().take(300).collect(), url, added: now() });
        }
    })
}

#[tauri::command]
pub async fn bookmark_remove(app: AppHandle, url: String) -> Result<(), String> {
    let url = normalize_url(&url).unwrap_or(url);
    with_store(&app, true, |s| s.bookmarks.retain(|b| b.url != url))
}

#[tauri::command]
pub async fn bookmark_is(app: AppHandle, url: String) -> Result<bool, String> {
    let Ok(url) = normalize_url(&url) else { return Ok(false) };
    with_store(&app, false, |s| s.bookmarks.iter().any(|b| b.url == url))
}

/// Normal tabs only (the UI never reports private tabs).
#[tauri::command]
pub async fn history_add(app: AppHandle, title: String, url: String) -> Result<(), String> {
    if setting_bool(&app, "history.enabled") == Some(false) {
        return Ok(());
    }
    let Ok(url) = normalize_url(&url) else { return Ok(()) };
    with_store(&app, true, |s| {
        s.history.retain(|v| v.url != url);
        s.history.insert(0, Visit { title: title.chars().take(300).collect(), url, at: now() });
        s.history.truncate(MAX_HISTORY);
    })
}

#[tauri::command]
pub async fn history_list(app: AppHandle, query: Option<String>, limit: Option<usize>) -> Result<Vec<Visit>, String> {
    let q = query.unwrap_or_default().to_lowercase();
    let limit = limit.unwrap_or(50).min(MAX_HISTORY);
    with_store(&app, false, |s| {
        s.history
            .iter()
            .filter(|v| q.is_empty() || v.url.to_lowercase().contains(&q) || v.title.to_lowercase().contains(&q))
            .take(limit)
            .cloned()
            .collect()
    })
}

#[tauri::command]
pub async fn history_clear(app: AppHandle) -> Result<(), String> {
    with_store(&app, true, |s| s.history.clear())
}

/// UI preferences (theme, search engine, …) kept inside the encrypted store.
#[tauri::command]
pub async fn prefs_get(app: AppHandle) -> Result<Value, String> {
    Ok(setting_json(&app, "ui.prefs").unwrap_or_else(|| Value::Object(Map::new())))
}

#[tauri::command]
pub async fn prefs_set(app: AppHandle, prefs: Value) -> Result<(), String> {
    if !prefs.is_object() {
        return Err("prefs must be an object".into());
    }
    set_setting_json(&app, "ui.prefs", prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_format() {
        assert!(check_pin("1234").is_ok());
        assert!(check_pin("123456").is_ok());
        assert!(check_pin("123").is_err());
        assert!(check_pin("1234567").is_err());
        assert!(check_pin("12a4").is_err());
    }

    #[test]
    fn waits_escalate() {
        assert_eq!(wait_for(4), 0);
        assert_eq!(wait_for(5), 30);
        assert_eq!(wait_for(6), 60);
        assert_eq!(wait_for(20), MAX_WAIT_SECS);
    }
}
