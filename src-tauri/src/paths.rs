//! Where PopBro keeps its data.
//!
//! Layout below `data_root`:
//!   vault.json         KDF parameters + password verifier (no secrets)
//!   store.enc          encrypted bookmarks/settings
//!   profile.enc        encrypted tar archive of the WebView2 tab profile
//!   ui/                WebView2 data of the browser chrome ("ui" webview) only
//!   private/<random>/  ephemeral profile of one private window (wiped)
//!   extensions/<id>/   unpacked, active browser extensions (plaintext code)
//!   extensions-disabled/<id>/  installed but switched off
//!   extensions-staging/        pending installs (wiped at start)
//!   tor/               own Tor client (bin/ = verified Expert Bundle, data/ =
//!                      Tor state, torrc), only after "Tor herunterladen"
//!   session/profile/   plaintext tab profile, exists only while unlocked
//!                      (or after a crash, see vault.rs)
//!
//! Portable mode: if a file `popbro.portable` sits next to the executable,
//! everything lives in `<exe dir>/PopBro-Data` (the installer's portable
//! option creates that flag file). Otherwise the per-user local app data dir.

use std::path::PathBuf;

use tauri::{AppHandle, Manager, Runtime};

pub const PORTABLE_FLAG: &str = "popbro.portable";

fn portable_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join(PORTABLE_FLAG)
        .is_file()
        .then(|| dir.join("PopBro-Data"))
}

pub fn data_root<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    let root = portable_root().unwrap_or_else(|| {
        app.path()
            .app_local_data_dir()
            .unwrap_or_else(|_| std::env::temp_dir().join("popbro"))
    });
    let _ = std::fs::create_dir_all(&root);
    root
}

/// WebView2 data dir of the trusted "ui" webview (theme in localStorage etc.).
/// Separate from the tab profile on purpose: it must stay alive while the
/// tab profile is locked/encrypted, and it holds no browsing data.
pub fn ui_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    data_root(app).join("ui")
}

/// Plaintext working area, only present while the vault is unlocked.
pub fn session_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    data_root(app).join("session")
}

/// The shared WebView2 profile of all tab webviews (inside `session/`).
pub fn profile_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    session_dir(app).join("profile")
}

/// Ephemeral WebView2 profiles of private windows, one random subdir per
/// window. Wiped when the window closes and on every start (leftovers).
pub fn private_root<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    data_root(app).join("private")
}

/// Unpacked browser extensions that are active (one subdir per extension).
/// WebView2 loads every subdir of this folder into the shared tab profile, so
/// it must contain nothing but extension folders. Extension code is not user
/// data, so it stays plaintext; extension *storage* lives in the (encrypted)
/// tab profile.
pub fn extensions_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    let dir = data_root(app).join("extensions");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Installed but switched-off extensions (not loaded).
pub fn extensions_off_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    data_root(app).join("extensions-disabled")
}

/// Downloaded / picked extensions waiting for the user's confirmation.
pub fn extensions_staging_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    data_root(app).join("extensions-staging")
}
