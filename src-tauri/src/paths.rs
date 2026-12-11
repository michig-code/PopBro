//! Where PopBro keeps its data.
//!
//! Layout below `data_root`:
//!   vault.json         KDF parameters + password verifier (no secrets)
//!   store.enc          encrypted bookmarks/settings
//!   profile.enc        encrypted tar archive of the WebView2 tab profile
//!   webview/           the ONE WebView2 data dir (one browser process) shared
//!                      by the browser chrome and all normal tabs; the chrome
//!                      uses its default profile, tabs a named profile:
//!   webview/EBWebView/WV2Profile_<id>/  plaintext tab profile, exists only
//!                      while unlocked (or after a crash, see vault.rs)
//!   private/<random>/  ephemeral profile of one private window (wiped)
//!   extensions/<id>/   unpacked, active browser extensions (plaintext code)
//!   extensions-disabled/<id>/  installed but switched off
//!   extensions-staging/        pending installs (wiped at start)
//!   tor/               own Tor client (bin/ = verified Expert Bundle, data/ =
//!                      Tor state, torrc), only after "Tor herunterladen"
//!   session/           other plaintext scratch of an unlocked session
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
    // Dev builds (`npm run dev`) keep their own data, so local testing never
    // touches the real, password-protected profile (see vault::vault_dev_unlock).
    #[cfg(debug_assertions)]
    let root = if portable_root().is_none() { root.join("dev-data") } else { root };
    let _ = std::fs::create_dir_all(&root);
    root
}

/// Data dir of the WebView2 environment shared by the browser chrome ("ui" /
/// "pui-*" webviews, default profile) and all normal tabs (named profile
/// [`TAB_PROFILE_ID`]). One data dir = one browser + GPU process instead of two.
/// The chrome's profile holds no browsing data and stays usable while the tab
/// profile is locked/encrypted.
pub fn webview_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    let dir = data_root(app).join("webview");
    // Builds before the shared environment kept the chrome's data in ui/
    // (theme, onboarding state in localStorage): adopt it once.
    let legacy = data_root(app).join("ui");
    if !dir.exists() && legacy.is_dir() {
        let _ = std::fs::rename(&legacy, &dir);
    }
    dir
}

/// WebView2 profile identifier of the tab profile (cookies, history, logins of
/// websites). Fixed: it names the profile folder that the vault encrypts.
pub const TAB_PROFILE_ID: [u8; 16] = *b"popbro-tab-prof1";

/// Folder WebView2 uses for the named tab profile inside [`webview_dir`]
/// (`EBWebView/WV2Profile_<lowercase hex of the id>`, see tauri-runtime-wry).
pub fn tab_profile_folder(webview_dir: &std::path::Path) -> PathBuf {
    let hex: String = TAB_PROFILE_ID.iter().map(|b| format!("{b:02x}")).collect();
    webview_dir.join("EBWebView").join(format!("WV2Profile_{hex}"))
}

/// Plaintext working area, only present while the vault is unlocked.
pub fn session_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    data_root(app).join("session")
}

/// The plaintext WebView2 profile of all tab webviews (while unlocked).
pub fn profile_dir<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    tab_profile_folder(&webview_dir(app))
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
