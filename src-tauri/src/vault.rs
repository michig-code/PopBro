//! PopBro vault: all browser data is encrypted with a key derived from the
//! user's browser password (crypto details in vault_crypto.rs).
//!
//! Files (see paths.rs): vault.json, store.enc (bookmarks/settings),
//! profile.enc (tar of the WebView2 tab profile).
//!
//! Lifecycle
//! * Locked (startup): no key in memory, no `session/` directory, tab
//!   webviews refused (`require_unlocked`).
//! * Unlock: Argon2id → verify → decrypt store.enc into memory and
//!   profile.enc into the tab profile folder (paths::profile_dir, a named
//!   WebView2 profile inside the shared environment), then the UI creates tabs.
//! * Lock / exit: close every tab webview, wait for WebView2 to let go of
//!   the profile's files, tar+encrypt the profile folder → profile.enc
//!   (atomic), then overwrite and delete it and `session/`.
//!
//! Crash limitation: if PopBro is killed while unlocked (crash, power loss,
//! task manager), the tab profile stays on disk IN PLAINTEXT until the next
//! successful unlock. On that unlock it is the newest state, so it is reused
//! instead of profile.enc and gets encrypted at the next lock. We cannot do
//! better without the key, which only exists after the password is entered.
//! Likewise WebView2 keeps its working files (cookies DB, small caches) in
//! plaintext inside `session/` while unlocked; disk caches are minimised via
//! browser args (lib.rs) and cache dirs are never archived.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, EventTarget, Manager};
use zeroize::Zeroizing;

use crate::paths;
use crate::vault_crypto::{self as vc, Key, VaultFile};

const MIN_PASSWORD_CHARS: usize = 8;
const WRONG_PASSWORD: &str = "Falsches Passwort";
const REKEY_MARKER: &str = "rekey.commit";
const REKEY_FILES: [&str; 3] = ["store.enc", "profile.enc", "vault.json"];

#[derive(Serialize, Deserialize, Clone)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    /// unix seconds
    pub added: u64,
}

/// One visited page (normal windows only; private windows never record).
#[derive(Serialize, Deserialize, Clone)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    /// last visit, unix seconds
    pub last: u64,
    #[serde(default)]
    pub visits: u32,
}

/// A saved login (password manager / imported from another browser).
#[derive(Serialize, Deserialize, Clone)]
pub struct Login {
    /// scheme://host[:port] of the site
    pub origin: String,
    pub username: String,
    pub password: String,
    /// unix seconds
    pub added: u64,
    /// where it came from ("chrome", "csv", "manual", …)
    #[serde(default)]
    pub source: String,
}

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Store {
    #[serde(default)]
    pub(crate) bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub(crate) settings: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    pub(crate) history: Vec<HistoryEntry>,
    #[serde(default)]
    pub(crate) logins: Vec<Login>,
}

#[derive(Default)]
struct Inner {
    key: Option<Key>,
    store: Store,
    locking: bool,
}

#[derive(Default)]
pub struct VaultState {
    inner: Mutex<Inner>,
    /// serialises unlock / lock / setup / change-password
    op: Mutex<()>,
    /// serialises store.enc writes (encryption + disk I/O happen outside `inner`)
    save: Mutex<()>,
    exit_started: AtomicBool,
    exit_done: AtomicBool,
    /// in-memory store has changes not yet written (deferred saves, e.g. history)
    dirty: AtomicBool,
    /// a deferred save is scheduled
    flush_pending: AtomicBool,
}

#[derive(Serialize)]
pub struct VaultStatus {
    initialized: bool,
    unlocked: bool,
}

/* -------------------------------------------------------------- helpers */

struct Files {
    root: PathBuf,
    profile: PathBuf,
}

impl Files {
    fn new(app: &AppHandle) -> Self {
        Files { root: paths::data_root(app), profile: paths::profile_dir(app) }
    }
    fn vault(&self) -> PathBuf {
        self.root.join("vault.json")
    }
    fn store(&self) -> PathBuf {
        self.root.join("store.enc")
    }
    fn pin(&self) -> PathBuf {
        self.root.join("pin.json")
    }
    fn profile_enc(&self) -> PathBuf {
        self.root.join("profile.enc")
    }
    fn session(&self) -> PathBuf {
        self.root.join("session")
    }
    fn profile(&self) -> PathBuf {
        self.profile.clone()
    }
    /// Plaintext profile of builds before the shared environment: a whole
    /// WebView2 data dir whose profile is `EBWebView/Default`.
    fn legacy_profile(&self) -> PathBuf {
        self.session().join("profile")
    }
}

/// Moves a pre-shared-environment profile (a whole WebView2 data dir in
/// `legacy`) into the named tab profile folder. Its cookies stay encrypted
/// with the old data dir's key, so sites need one new login; history,
/// local storage, IndexedDB etc. carry over.
fn adopt_legacy_profile(legacy: &Path, profile: &Path) -> Result<(), String> {
    let inner = legacy.join("EBWebView").join("Default");
    if inner.is_dir() && !profile.exists() {
        if let Some(parent) = profile.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::rename(&inner, profile).map_err(|e| format!("Altes Profil übernehmen: {e}"))?;
    }
    vc::wipe_dir(legacy).map_err(|e| e.to_string())
}

fn state(app: &AppHandle) -> tauri::State<'_, VaultState> {
    app.state::<VaultState>()
}

fn read_vault_file(path: &Path) -> Result<VaultFile, String> {
    let raw = fs::read(path).map_err(|e| format!("vault.json: {e}"))?;
    serde_json::from_slice(&raw).map_err(|e| format!("vault.json: {e}"))
}

fn write_json_atomic<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    vc::atomic_write(path, |f| std::io::Write::write_all(f, &data)).map_err(|e| e.to_string())
}

fn save_store(path: &Path, key: &Key, store: &Store) -> Result<(), String> {
    let plain = Zeroizing::new(serde_json::to_vec(store).map_err(|e| e.to_string())?);
    save_plain(path, key, &plain)
}

fn save_plain(path: &Path, key: &Key, plain: &[u8]) -> Result<(), String> {
    let ct = vc::encrypt_bytes(key, plain).map_err(|e| e.to_string())?;
    vc::atomic_write(path, |f| std::io::Write::write_all(f, &ct)).map_err(|e| e.to_string())
}

fn load_store(path: &Path, key: &Key) -> Result<Store, String> {
    if !path.exists() {
        return Ok(Store::default());
    }
    let ct = fs::read(path).map_err(|e| e.to_string())?;
    let plain = vc::decrypt_bytes(key, &ct).map_err(|e| format!("store.enc beschädigt: {e}"))?;
    serde_json::from_slice(&plain).map_err(|e| format!("store.enc: {e}"))
}

fn emit_ui(app: &AppHandle, event: &str) {
    let _ = app.emit_to(EventTarget::webview("ui"), event, ());
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

/// Called once from setup(): finish an interrupted password change and
/// drop leftovers of interrupted atomic writes / unpacks.
pub fn init(app: &AppHandle) {
    let f = Files::new(app);
    let marker = f.root.join(REKEY_MARKER);
    for name in REKEY_FILES {
        let target = f.root.join(name);
        let mut new = target.clone().into_os_string();
        new.push(".new");
        let new = PathBuf::from(new);
        if new.exists() {
            if marker.exists() {
                // commit point was reached: roll forward
                let _ = fs::rename(&new, &target);
            } else {
                // crashed before commit: old files are intact
                let _ = fs::remove_file(&new);
            }
        }
        let mut tmp = target.into_os_string();
        tmp.push(".tmp");
        let _ = fs::remove_file(PathBuf::from(tmp));
    }
    let _ = fs::remove_file(&marker);
    let _ = vc::wipe_dir(&f.session().join("profile.part"));
    let mut part = f.profile().into_os_string();
    part.push(".part");
    let _ = vc::wipe_dir(Path::new(&part));
}

pub fn is_unlocked(app: &AppHandle) -> bool {
    let st = state(app);
    let g = st.inner.lock().unwrap();
    g.key.is_some() && !g.locking
}

pub fn require_unlocked(app: &AppHandle) -> Result<(), String> {
    if is_unlocked(app) {
        Ok(())
    } else {
        Err("Tresor ist gesperrt".into())
    }
}

fn check_new_password(pw: &str) -> Result<(), String> {
    if pw.chars().count() < MIN_PASSWORD_CHARS {
        return Err(format!("Mindestens {MIN_PASSWORD_CHARS} Zeichen"));
    }
    Ok(())
}

/// Retry `f` with backoff: WebView2 processes release file handles a moment
/// after their controllers are closed (ERROR_SHARING_VIOLATION meanwhile).
fn with_retries<F: FnMut(bool) -> std::io::Result<()>>(mut f: F) -> std::io::Result<()> {
    const ATTEMPTS: u32 = 8;
    let mut delay = Duration::from_millis(200);
    for i in 0..ATTEMPTS {
        let last = i + 1 == ATTEMPTS;
        match f(last) {
            Ok(()) => return Ok(()),
            Err(e) if last => return Err(e),
            Err(_) => {
                std::thread::sleep(delay);
                delay = (delay * 2).min(Duration::from_secs(2));
            }
        }
    }
    unreachable!()
}

/// Tab webviews on the (encrypted) normal profile, incl. the hidden cookie
/// source of the private mode's cookie import.
fn on_profile(label: &str) -> bool {
    label.starts_with("tab-") || label.starts_with("aiweb-") || label == crate::private::COOKIE_SOURCE_LABEL
}

fn close_tab_webviews(app: &AppHandle) {
    // Private windows hold cookies copied from the profile: they go too.
    crate::private::close_all(app);
    for (label, wv) in app.webviews() {
        if on_profile(&label) {
            let _ = wv.close();
        }
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let open = app.webviews();
        if !open.keys().any(|l| on_profile(l)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // give the WebView2 browser process time to flush + exit
    std::thread::sleep(Duration::from_millis(500));
}

/// Lock: close tabs, encrypt the profile, wipe plaintext, forget the key.
/// Blocking: call from a worker thread, never the main thread.
pub fn lock_now(app: &AppHandle) -> Result<(), String> {
    let st = state(app);
    let _op = st.op.lock().unwrap();
    // write deferred changes (history) while the store is still writable
    if let Err(e) = flush_store(app) {
        crate::diag::log(format!("store flush before lock failed: {e}"));
    }
    let key = {
        let mut g = st.inner.lock().unwrap();
        let Some(k) = g.key.as_ref() else { return Ok(()) };
        let k = Zeroizing::new(**k);
        g.locking = true;
        k
    };
    emit_ui(app, "vault-locking");
    close_tab_webviews(app);

    let f = Files::new(app);
    let res = (|| -> Result<(), String> {
        if f.profile().exists() {
            with_retries(|lenient| vc::seal_dir(&key, &f.profile(), &f.profile_enc(), lenient))
                .map_err(|e| format!("Profil konnte nicht verschlüsselt werden: {e}"))?;
        }
        // Only after profile.enc is safely written. Retry: handles may linger.
        with_retries(|_| vc::wipe_dir(&f.profile()))
            .map_err(|e| format!("Profildaten konnten nicht gelöscht werden: {e}"))?;
        with_retries(|_| vc::wipe_dir(&f.session()))
            .map_err(|e| format!("Sitzungsdaten konnten nicht gelöscht werden: {e}"))?;
        Ok(())
    })();

    let mut g = st.inner.lock().unwrap();
    g.locking = false;
    if res.is_ok() {
        g.key = None;
        g.store = Store::default();
        drop(g);
        emit_ui(app, "vault-locked");
    } else {
        // keep the key + plaintext session so nothing is lost; the UI may
        // retry. (On exit we quit anyway; crash recovery picks it up.)
        drop(g);
        emit_ui(app, "vault-lock-failed");
    }
    res
}

/// Exit hook for CloseRequested("main") / ExitRequested. Returns true if the
/// caller must prevent the close/exit because we encrypt first and then call
/// `app.exit(0)` ourselves.
pub fn begin_exit(app: &AppHandle) -> bool {
    let st = state(app);
    if st.exit_done.load(Ordering::SeqCst) {
        return false;
    }
    if st.exit_started.swap(true, Ordering::SeqCst) {
        return true; // still encrypting
    }
    if st.inner.lock().unwrap().key.is_none() {
        st.exit_done.store(true, Ordering::SeqCst);
        return false;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        crate::browsing::on_exit(&app);
        if let Err(e) = lock_now(&app) {
            crate::diag::log(format!("lock on exit failed: {e}"));
        }
        state(&app).exit_done.store(true, Ordering::SeqCst);
        app.exit(0);
    });
    true
}

/* ------------------------------------------------------------- commands */

#[tauri::command]
pub async fn vault_status(app: AppHandle) -> VaultStatus {
    VaultStatus {
        initialized: Files::new(&app).vault().exists(),
        unlocked: is_unlocked(&app),
    }
}

#[tauri::command]
pub async fn vault_setup(app: AppHandle, password: String) -> Result<(), String> {
    setup_inner(app, password).await
}

async fn setup_inner(app: AppHandle, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    check_new_password(&password)?;
    let app2 = app.clone();
    let res = blocking(move || {
        let st = state(&app);
        let _op = st.op.lock().unwrap();
        let f = Files::new(&app);
        if f.vault().exists() {
            return Err("Tresor ist bereits eingerichtet".into());
        }
        let (vf, key) = VaultFile::create(&password)?;
        let store = Store::default();
        save_store(&f.store(), &key, &store)?;
        // Phase-2 builds kept a plaintext profile at <root>/profile: adopt it
        // so it gets encrypted at the next lock instead of lingering.
        let legacy = f.root.join("profile");
        if legacy.is_dir() {
            adopt_legacy_profile(&legacy, &f.profile())?;
        }
        fs::create_dir_all(f.profile()).map_err(|e| e.to_string())?;
        // vault.json last: it marks the vault as initialised
        write_json_atomic(&f.vault(), &vf)?;
        let mut g = st.inner.lock().unwrap();
        g.key = Some(key);
        g.store = store;
        Ok(())
    })
    .await;
    after_unlock(&app2, &res, "setup");
    res
}

#[tauri::command]
pub async fn vault_unlock(app: AppHandle, password: String) -> Result<(), String> {
    let password = Zeroizing::new(password);
    let app2 = app.clone();
    let res = blocking(move || {
        let st = state(&app);
        let _op = st.op.lock().unwrap();
        let f = Files::new(&app);
        let vf = read_vault_file(&f.vault())?;
        let Some(key) = vf.open(&password)? else {
            // small extra delay on top of Argon2 against online guessing
            std::thread::sleep(Duration::from_millis(800));
            return Err(WRONG_PASSWORD.into());
        };
        open_with_key(&app, &f, key)
    })
    .await;
    after_unlock(&app2, &res, "unlock");
    res
}

/// Second half of an unlock, once the key is verified (password or PIN).
/// Caller holds the `op` lock.
fn open_with_key(app: &AppHandle, f: &Files, key: Key) -> Result<(), String> {
        let st = state(app);
        // Already unlocked (e.g. a failed lock kept the key): the secret was
        // still verified by the caller, so this is no bypass.
        if st.inner.lock().unwrap().key.is_some() {
            return Ok(());
        }
        let store = load_store(&f.store(), &key)?;
        if f.legacy_profile().is_dir() {
            // crash leftover of a build before the shared environment
            adopt_legacy_profile(&f.legacy_profile(), &f.profile())?;
        }
        if f.profile().is_dir() {
            // crash recovery: plaintext session from last run is newer than
            // profile.enc; keep it, it is encrypted at the next lock.
        } else if f.profile_enc().exists() {
            if let Some(parent) = f.profile().parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            vc::open_dir(&key, &f.profile_enc(), &f.profile())
                .map_err(|e| format!("profile.enc beschädigt: {e}"))?;
            // profile.enc of a build before the shared environment holds a
            // whole data dir: unpack it to the legacy place and adopt it.
            if f.profile().join("EBWebView").join("Default").is_dir() {
                fs::create_dir_all(f.session()).map_err(|e| e.to_string())?;
                fs::rename(f.profile(), f.legacy_profile()).map_err(|e| e.to_string())?;
                adopt_legacy_profile(&f.legacy_profile(), &f.profile())?;
            }
        } else {
            fs::create_dir_all(f.profile()).map_err(|e| e.to_string())?;
        }
        let mut g = st.inner.lock().unwrap();
        g.key = Some(key);
        g.store = store;
        Ok(())
}

/// Cache hot-path flags once the store is readable; log the outcome.
fn after_unlock(app: &AppHandle, res: &Result<(), String>, what: &str) {
    match res {
        Ok(()) => {
            crate::diag::log(format!("vault {what}: ok"));
            crate::blocker::on_unlock(app);
            crate::scriptguard::on_unlock(app);
        }
        Err(e) if e == WRONG_PASSWORD => crate::diag::log(format!("vault {what}: wrong password")),
        Err(e) => crate::diag::log(format!("vault {what} failed: {e}")),
    }
}

#[tauri::command]
pub async fn vault_lock(app: AppHandle) -> Result<(), String> {
    crate::diag::log("vault lock requested");
    let res = blocking(move || lock_now(&app)).await;
    if let Err(e) = &res {
        crate::diag::log(format!("vault lock failed: {e}"));
    }
    res
}

#[tauri::command]
pub async fn vault_change_password(
    app: AppHandle,
    old: String,
    new: String,
) -> Result<(), String> {
    let old = Zeroizing::new(old);
    let new = Zeroizing::new(new);
    check_new_password(&new)?;
    blocking(move || {
        let st = state(&app);
        let _op = st.op.lock().unwrap();
        let f = Files::new(&app);
        let vf = read_vault_file(&f.vault())?;
        let Some(old_key) = vf.open(&old)? else {
            std::thread::sleep(Duration::from_millis(800));
            return Err(WRONG_PASSWORD.into());
        };
        flush_store(&app)?;
        let (new_vf, new_key) = VaultFile::create(&new)?;
        let new_path = |name: &str| f.root.join(format!("{name}.new"));

        // 1) everything under the new key into *.new (old files untouched)
        let store = load_store(&f.store(), &old_key)?;
        save_store(&new_path("store.enc"), &new_key, &store)?;
        if f.profile_enc().exists() {
            vc::rekey_file(&old_key, &new_key, &f.profile_enc(), &new_path("profile.enc"))
                .map_err(|e| e.to_string())?;
        }
        write_json_atomic(&new_path("vault.json"), &new_vf)?;
        // 2) commit point; init() rolls forward if we crash after this
        let marker = f.root.join(REKEY_MARKER);
        vc::atomic_write(&marker, |_| Ok(())).map_err(|e| e.to_string())?;
        // 3) swap in
        for name in REKEY_FILES {
            if new_path(name).exists() {
                fs::rename(new_path(name), f.root.join(name)).map_err(|e| e.to_string())?;
            }
        }
        let _ = fs::remove_file(&marker);
        // the PIN wraps the old key: it has to be set up again
        let _ = fs::remove_file(f.pin());

        let mut g = st.inner.lock().unwrap();
        if g.key.is_some() {
            g.key = Some(new_key);
        }
        Ok(())
    })
    .await
}

/* ------------------------------------------------------------------ PIN */

/// Wrong PINs in a row before the PIN is deleted (password needed then).
const PIN_MAX_FAILURES: u32 = 5;
const PIN_ENTROPY: &[u8] = b"PopBro vault PIN";

#[derive(Serialize)]
pub struct PinStatus {
    enabled: bool,
    digits: u32,
    supported: bool,
}

fn read_pin(f: &Files) -> Option<vc::PinFile> {
    fs::read(f.pin()).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

#[tauri::command]
pub async fn vault_pin_status(app: AppHandle) -> PinStatus {
    let pf = read_pin(&Files::new(&app));
    PinStatus { enabled: pf.is_some(), digits: pf.map(|p| p.digits).unwrap_or(0), supported: cfg!(windows) }
}

/// Set up (or replace) the PIN. Needs the unlocked vault AND the password.
#[tauri::command]
pub async fn vault_pin_set(app: AppHandle, webview: tauri::Webview, password: String, pin: String) -> Result<(), String> {
    if webview.label() != "ui" {
        return Err("not allowed from this webview".into());
    }
    let password = Zeroizing::new(password);
    let pin = Zeroizing::new(pin);
    require_unlocked(&app)?;
    pin_set_inner(app, password, pin).await
}

async fn pin_set_inner(app: AppHandle, password: Zeroizing<String>, pin: Zeroizing<String>) -> Result<(), String> {
    if !vc::valid_pin(&pin) {
        return Err("PIN muss 4 bis 8 Ziffern haben".into());
    }
    blocking(move || {
        let st = state(&app);
        let _op = st.op.lock().unwrap();
        let f = Files::new(&app);
        let vf = read_vault_file(&f.vault())?;
        let Some(key) = vf.open(&password)? else {
            std::thread::sleep(Duration::from_millis(800));
            return Err(WRONG_PASSWORD.into());
        };
        let pf = vc::pin_wrap(&pin, &key, |d| crate::dpapi::protect(d, Some(PIN_ENTROPY)))?;
        write_json_atomic(&f.pin(), &pf)?;
        crate::diag::log("vault PIN set up");
        Ok(())
    })
    .await
}

/// Onboarding "PIN only": the vault password is a random recovery key that is
/// returned once; the PIN is the everyday way to unlock.
#[tauri::command]
pub async fn vault_setup_pin(app: AppHandle, webview: tauri::Webview, pin: String) -> Result<String, String> {
    use rand::RngCore;
    if webview.label() != "ui" {
        return Err("not allowed from this webview".into());
    }
    if !vc::valid_pin(&pin) {
        return Err("PIN muss 4 bis 8 Ziffern haben".into());
    }
    let mut raw = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut raw);
    let hex: String = raw.iter().map(|b| format!("{b:02X}")).collect();
    let recovery = hex.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-");
    setup_inner(app.clone(), recovery.clone()).await?;
    pin_set_inner(app, Zeroizing::new(recovery.clone()), Zeroizing::new(pin)).await?;
    Ok(recovery)
}

#[tauri::command]
pub async fn vault_pin_remove(app: AppHandle, webview: tauri::Webview) -> Result<(), String> {
    if webview.label() != "ui" {
        return Err("not allowed from this webview".into());
    }
    require_unlocked(&app)?;
    let f = Files::new(&app);
    match fs::remove_file(f.pin()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[tauri::command]
pub async fn vault_unlock_pin(app: AppHandle, pin: String) -> Result<(), String> {
    let pin = Zeroizing::new(pin);
    let app2 = app.clone();
    let res = blocking(move || {
        let st = state(&app);
        let _op = st.op.lock().unwrap();
        let f = Files::new(&app);
        let mut pf = read_pin(&f).ok_or("PIN ist nicht eingerichtet")?;
        if pf.failures >= PIN_MAX_FAILURES {
            let _ = fs::remove_file(f.pin());
            return Err("PIN gesperrt".into());
        }
        let key = match vc::pin_unwrap(&pf, &pin, |d| crate::dpapi::unprotect(d, Some(PIN_ENTROPY))) {
            Ok(Some(k)) => k,
            Ok(None) => {
                pf.failures += 1;
                // growing delay on top of Argon2
                std::thread::sleep(Duration::from_millis(600 * pf.failures as u64));
                if pf.failures >= PIN_MAX_FAILURES {
                    let _ = fs::remove_file(f.pin());
                    return Err("PIN gesperrt".into());
                }
                write_json_atomic(&f.pin(), &pf)?;
                return Err(format!("Falsche PIN ({})", PIN_MAX_FAILURES - pf.failures));
            }
            Err(e) => {
                let _ = fs::remove_file(f.pin());
                return Err(format!("PIN ungültig: {e}"));
            }
        };
        // the key must still be the vault's (password may have changed elsewhere)
        let vf = read_vault_file(&f.vault())?;
        if !vf.verifier_matches(&key) {
            let _ = fs::remove_file(f.pin());
            return Err("PIN ungültig: Passwort wurde geändert".into());
        }
        if pf.failures > 0 {
            pf.failures = 0;
            let _ = write_json_atomic(&f.pin(), &pf);
        }
        open_with_key(&app, &f, key)
    })
    .await;
    after_unlock(&app2, &res, "PIN unlock");
    res
}

/* ------------------------------------------------------------ bookmarks */

/// Read or change the in-memory store. The `inner` lock is only held for the
/// closure and serialisation; encryption + disk write happen outside it
/// (writers are serialised by `save`, so the newest snapshot lands last).
pub(crate) fn with_store<T>(
    app: &AppHandle,
    persist: bool,
    f: impl FnOnce(&mut Store) -> T,
) -> Result<T, String> {
    let st = state(app);
    let _writer = persist.then(|| st.save.lock().unwrap());
    if persist {
        st.dirty.store(false, Ordering::SeqCst); // this save includes earlier deferred changes
    }
    let (out, snapshot) = {
        let mut guard = st.inner.lock().unwrap();
        let g = &mut *guard;
        if g.locking {
            return Err("Tresor ist gesperrt".into());
        }
        let key = g.key.as_ref().ok_or("Tresor ist gesperrt")?.clone();
        let out = f(&mut g.store);
        let snapshot = if persist {
            Some((key, Zeroizing::new(serde_json::to_vec(&g.store).map_err(|e| e.to_string())?)))
        } else {
            None
        };
        (out, snapshot)
    };
    if let Some((key, plain)) = snapshot {
        save_plain(&Files::new(app).store(), &key, &plain)?;
    }
    Ok(out)
}

/// Change the store and write it a few seconds later (batched). For frequent,
/// low-value changes such as history entries. Lock / exit / password change
/// flush first, so nothing is lost there.
pub(crate) fn with_store_deferred<T>(app: &AppHandle, f: impl FnOnce(&mut Store) -> T) -> Result<T, String> {
    let out = with_store(app, false, f)?;
    let st = state(app);
    st.dirty.store(true, Ordering::SeqCst);
    if !st.flush_pending.swap(true, Ordering::SeqCst) {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            state(&app).flush_pending.store(false, Ordering::SeqCst);
            if let Err(e) = flush_store(&app) {
                crate::diag::log(format!("deferred store save failed: {e}"));
            }
        });
    }
    Ok(out)
}

/// Write the store now if deferred changes are pending.
pub(crate) fn flush_store(app: &AppHandle) -> Result<(), String> {
    let st = state(app);
    if !st.dirty.load(Ordering::SeqCst) {
        return Ok(());
    }
    match with_store(app, true, |_| ()) {
        Err(e) if e == "Tresor ist gesperrt" => Ok(()),
        r => r,
    }
}

pub(crate) fn normalize_url(url: &str) -> Result<String, String> {
    let u = tauri::Url::parse(url).map_err(|e| e.to_string())?;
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
    let title: String = title.trim().chars().take(300).collect();
    with_store(&app, true, |s| {
        if !s.bookmarks.iter().any(|b| b.url == url) {
            s.bookmarks.push(Bookmark {
                title: if title.is_empty() { url.clone() } else { title },
                url,
                added: now_secs(),
            });
        }
    })
}

#[tauri::command]
pub async fn bookmark_remove(app: AppHandle, url: String) -> Result<(), String> {
    let url = normalize_url(&url).unwrap_or(url);
    with_store(&app, true, |s| s.bookmarks.retain(|b| b.url != url))
}

/// Rename / re-target a bookmark in place (keeps its position).
#[tauri::command]
pub async fn bookmark_update(app: AppHandle, old_url: String, title: String, url: String) -> Result<(), String> {
    let old = normalize_url(&old_url).unwrap_or(old_url);
    let url = normalize_url(&url)?;
    let title: String = title.trim().chars().take(300).collect();
    with_store(&app, true, |s| {
        if url != old {
            s.bookmarks.retain(|b| b.url != url);
        }
        if let Some(b) = s.bookmarks.iter_mut().find(|b| b.url == old) {
            b.title = if title.is_empty() { url.clone() } else { title };
            b.url = url;
        }
    })
}

/// New order of the bookmarks (drag & drop in the bookmarks bar). URLs not
/// listed keep their relative order at the end.
#[tauri::command]
pub async fn bookmarks_reorder(app: AppHandle, urls: Vec<String>) -> Result<(), String> {
    with_store(&app, true, |s| {
        let rank = |u: &str| urls.iter().position(|x| x == u).unwrap_or(usize::MAX);
        s.bookmarks.sort_by_key(|b| rank(&b.url)); // stable: unknown ones keep order
    })
}

#[tauri::command]
pub async fn bookmark_is(app: AppHandle, url: String) -> Result<bool, String> {
    let Ok(url) = normalize_url(&url) else { return Ok(false) };
    with_store(&app, false, |s| s.bookmarks.iter().any(|b| b.url == url))
}

/* ------------------------------------------------------------- settings */

/// Read a boolean setting from the encrypted store (None while locked / unset).
pub fn setting_bool(app: &AppHandle, key: &str) -> Option<bool> {
    with_store(app, false, |s| s.settings.get(key).and_then(|v| v.as_bool()))
        .ok()
        .flatten()
}

/// Persist a boolean setting in the encrypted store.
pub fn set_setting_bool(app: &AppHandle, key: &str, value: bool) -> Result<(), String> {
    with_store(app, true, |s| {
        s.settings.insert(key.to_string(), serde_json::Value::Bool(value));
    })
}

/// Read any JSON setting from the encrypted store (None while locked / unset).
pub fn setting_json(app: &AppHandle, key: &str) -> Option<serde_json::Value> {
    with_store(app, false, |s| s.settings.get(key).cloned()).ok().flatten()
}

/// Persist any JSON setting in the encrypted store (`Null` removes it).
pub fn set_setting_json(app: &AppHandle, key: &str, value: serde_json::Value) -> Result<(), String> {
    with_store(app, true, |s| {
        if value.is_null() {
            s.settings.remove(key);
        } else {
            s.settings.insert(key.to_string(), value);
        }
    })
}

/// Password of the throw-away vault of dev builds (`npm run dev`).
#[cfg(debug_assertions)]
pub const DEV_PASSWORD: &str = "popbro-dev";

/// Dev builds only: set up / unlock their separate test vault without asking,
/// so local testing needs no password. Release builds return false.
#[tauri::command]
pub async fn vault_dev_unlock(app: AppHandle) -> Result<bool, String> {
    #[cfg(debug_assertions)]
    {
        if is_unlocked(&app) {
            return Ok(true);
        }
        if Files::new(&app).vault().exists() {
            vault_unlock(app, DEV_PASSWORD.into()).await?;
        } else {
            vault_setup(app, DEV_PASSWORD.into()).await?;
        }
        Ok(true)
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = app;
        Ok(false)
    }
}
