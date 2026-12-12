//! Browser extensions (Chrome extensions, Manifest V2/V3) on WebView2.
//!
//! * WebView2 environment option `AreBrowserExtensionsEnabled` is switched on
//!   for the shared tab profile (see `lib.rs::shared_profile`, which tabs, the
//!   AI web panels and the private-window cookie importer all go through, as
//!   they must share identical environment options). `extensions_path` makes
//!   wry call `Profile7.AddBrowserExtension` for every subfolder of
//!   `<data_root>/extensions/` whenever a webview is created.
//! * Disabled extensions live in `<data_root>/extensions-disabled/` so they are
//!   not loaded on the next start; for the running session they are switched
//!   live through `ICoreWebView2BrowserExtension` (`live` below, Windows only).
//! * Install is two-step: stage + validate (folder / .crx / Web Store), show
//!   name, version and permissions, then `ext_install_commit`.
//! * Not available in private windows (their profile has no extensions).
//! * Extension code is plaintext on disk; extension storage lives in the
//!   encrypted tab profile like any other site data.
//!
//! Errors are short codes ("ext:<code>") that the UI translates.

use std::path::{Path, PathBuf};

use base64::Engine;
use serde::Serialize;
use tauri::{AppHandle, Webview};

use crate::crx;
use crate::extmanifest::{self, ManifestInfo};
use crate::{paths, vault, winctx::WinCtx};

fn err(code: &str) -> String {
    format!("ext:{code}")
}

fn e2s<E: std::fmt::Display>(e: E) -> String {
    format!("ext:io:{e}")
}

/// Only the trusted main-window UI may manage extensions (no private window, no tabs).
fn guard(app: &AppHandle, webview: &Webview) -> Result<(), String> {
    match WinCtx::from_ui(webview.label()) {
        Some(c) if c.private.is_none() => {}
        _ => return Err(err("not_allowed")),
    }
    vault::require_unlocked(app)
}

#[derive(Serialize, Clone)]
pub struct ExtInfo {
    /// Local id = folder name.
    id: String,
    /// Id inside WebView2 (chrome-extension://<web_id>/…), when known.
    web_id: Option<String>,
    name: String,
    version: String,
    description: String,
    enabled: bool,
    manifest_version: u32,
    /// data: URL
    icon: Option<String>,
    options_page: Option<String>,
    popup: Option<String>,
    permissions: Vec<String>,
    host_permissions: Vec<String>,
}

#[derive(Serialize)]
pub struct ExtPreview {
    token: String,
    id: String,
    name: String,
    version: String,
    description: String,
    manifest_version: u32,
    icon: Option<String>,
    permissions: Vec<String>,
    host_permissions: Vec<String>,
    /// An extension with this id is already installed (this is an update).
    replaces: bool,
}

#[derive(Serialize)]
pub struct ExtCommitResult {
    id: String,
    /// The running session still uses the old version until PopBro restarts.
    restart_needed: bool,
}

/// Parsed extension folder: manifest with `__MSG_*__` resolved, icon as data URL.
fn read_extension(dir: &Path) -> Result<(ManifestInfo, Option<String>), String> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).map_err(|_| err("no_manifest"))?;
    let mut m = extmanifest::parse_manifest(&text).map_err(|c| err(&c))?;
    let locale = m.default_locale.clone().unwrap_or_else(|| "en".into());
    let msgs = (!locale.contains(['/', '\\', '.']))
        .then(|| std::fs::read_to_string(dir.join("_locales").join(&locale).join("messages.json")).ok())
        .flatten();
    m.name = extmanifest::resolve_msg(&m.name, msgs.as_deref());
    m.description = extmanifest::resolve_msg(&m.description, msgs.as_deref());
    let icon = m.icon.as_deref().and_then(|p| icon_data_url(&dir.join(p)));
    Ok((m, icon))
}

fn icon_data_url(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return None,
    };
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 300 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Folder id: `key`-derived (identical to the Chrome id) or name-derived.
fn local_id(m: &ManifestInfo, store_id: Option<&str>) -> String {
    store_id
        .map(str::to_string)
        .or_else(|| m.key.as_deref().and_then(extmanifest::id_from_key))
        .unwrap_or_else(|| extmanifest::id_from_name(&m.name))
}

fn valid_local_id(id: &str) -> bool {
    crx::is_store_id(id)
}

/// Where the (single) extension root with a manifest.json is: the folder itself or its only subfolder.
fn find_root(dir: &Path) -> Result<PathBuf, String> {
    if dir.join("manifest.json").is_file() {
        return Ok(dir.to_path_buf());
    }
    let subs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(e2s)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    if subs.len() == 1 && subs[0].join("manifest.json").is_file() {
        return Ok(subs[0].clone());
    }
    Err(err("no_manifest"))
}

fn copy_dir(src: &Path, dst: &Path, depth: u32) -> Result<(), String> {
    if depth > 24 {
        return Err(err("too_deep"));
    }
    std::fs::create_dir_all(dst).map_err(e2s)?;
    for entry in std::fs::read_dir(src).map_err(e2s)? {
        let entry = entry.map_err(e2s)?;
        let ft = entry.file_type().map_err(e2s)?;
        let to = dst.join(entry.file_name());
        if ft.is_symlink() {
            continue; // never follow links out of the picked folder
        }
        if ft.is_dir() {
            if depth == 0 && entry.file_name() == "_metadata" {
                continue;
            }
            copy_dir(&entry.path(), &to, depth + 1)?;
        } else if ft.is_file() {
            std::fs::copy(entry.path(), &to).map_err(e2s)?;
        }
    }
    Ok(())
}

fn new_token() -> String {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn valid_token(t: &str) -> bool {
    t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit())
}

fn installed_dir(app: &AppHandle, id: &str) -> Option<(PathBuf, bool)> {
    let on = paths::extensions_dir(app).join(id);
    if on.is_dir() {
        return Some((on, true));
    }
    let off = paths::extensions_off_dir(app).join(id);
    off.is_dir().then_some((off, false))
}

/// Validate a prepared extension folder (`root` below the staging token dir) and describe it.
fn preview_of(app: &AppHandle, token: &str, root: &Path, store_id: Option<&str>) -> Result<ExtPreview, String> {
    let (m, icon) = read_extension(root)?;
    let id = local_id(&m, store_id);
    Ok(ExtPreview {
        token: token.to_string(),
        replaces: installed_dir(app, &id).is_some(),
        id,
        name: m.name,
        version: m.version,
        description: m.description,
        manifest_version: m.manifest_version,
        icon,
        permissions: m.permissions,
        host_permissions: m.host_permissions,
    })
}

/// Stage `<staging>/<token>/pkg` (+ marker file with the id) for the commit step.
fn stage(app: &AppHandle, f: impl FnOnce(&Path) -> Result<Option<String>, String>) -> Result<ExtPreview, String> {
    let token = new_token();
    let base = paths::extensions_staging_dir(app).join(&token);
    let pkg = base.join("pkg");
    let run = || -> Result<ExtPreview, String> {
        std::fs::create_dir_all(&base).map_err(e2s)?;
        let store_id = f(&pkg)?;
        let root = find_root(&pkg)?;
        let p = preview_of(app, &token, &root, store_id.as_deref())?;
        // remember which folder is the root and the id
        std::fs::write(base.join("root"), root.strip_prefix(&pkg).unwrap_or(Path::new("")).to_string_lossy().as_bytes())
            .map_err(e2s)?;
        std::fs::write(base.join("id"), p.id.as_bytes()).map_err(e2s)?;
        Ok(p)
    };
    let r = run();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&base);
    }
    r
}

/// Remove pending installs left over from an earlier run; keep the active
/// extensions folder clean (wry fails webview creation on stray files).
pub fn init(app: &AppHandle) {
    let _ = std::fs::remove_dir_all(paths::extensions_staging_dir(app));
    let dir = paths::extensions_dir(app); // wry's extensions_path must exist
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    for e in rd.filter_map(Result::ok) {
        if !e.path().is_dir() {
            crate::diag::log(format!("extensions: removing stray file {:?}", e.file_name()));
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Is there at least one (enabled) extension folder to load?
pub fn has_extensions(app: &AppHandle) -> bool {
    std::fs::read_dir(paths::extensions_dir(app))
        .map(|rd| rd.filter_map(Result::ok).any(|e| e.path().is_dir()))
        .unwrap_or(false)
}

/* ---------- commands ---------- */

#[tauri::command]
pub async fn ext_list(app: AppHandle, webview: Webview) -> Result<Vec<ExtInfo>, String> {
    guard(&app, &webview)?;
    let live_ids = live::ids(&app).await;
    let mut out = Vec::new();
    for (dir, enabled) in [(paths::extensions_dir(&app), true), (paths::extensions_off_dir(&app), false)] {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.filter_map(Result::ok) {
            let path = entry.path();
            let id = entry.file_name().to_string_lossy().to_string();
            if !path.is_dir() || !valid_local_id(&id) {
                continue;
            }
            let Ok((m, icon)) = read_extension(&path) else { continue };
            let web_id = if enabled {
                live_ids.get(&m.name).cloned().or_else(|| m.key.as_deref().and_then(extmanifest::id_from_key))
            } else {
                None
            };
            out.push(ExtInfo {
                id,
                web_id,
                name: m.name,
                version: m.version,
                description: m.description,
                enabled,
                manifest_version: m.manifest_version,
                icon,
                options_page: m.options_page,
                popup: m.popup,
                permissions: m.permissions,
                host_permissions: m.host_permissions,
            });
        }
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    Ok(out)
}

/* ---------- toolbar popups (action.default_popup) ---------- */

fn popup_label(window: &str) -> String {
    format!("extpop-{window}")
}

/// Show an extension's popup page in a small overlay webview of the calling window.
#[tauri::command]
pub async fn ext_popup_open(
    app: AppHandle,
    webview: Webview,
    web_id: String,
    page: String,
    x: f64,
    y: f64,
) -> Result<(), String> {
    use tauri::{LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl};
    guard(&app, &webview)?;
    let ctx = WinCtx::from_ui(webview.label()).ok_or_else(|| err("not_allowed"))?;
    if web_id.len() != 32 || !web_id.bytes().all(|b| (b'a'..=b'p').contains(&b)) || page.contains("..") {
        return Err(err("not_allowed"));
    }
    let url = tauri::Url::parse(&format!("chrome-extension://{web_id}/{}", page.trim_start_matches('/'))).map_err(e2s)?;
    let label = popup_label(&ctx.window);
    let _one = crate::create_lock(&app).await;
    if let Some(old) = app.get_webview(&label) {
        let _ = old.close();
    }
    let window = app.get_window(&ctx.window).ok_or("window missing")?;
    let (a_nav, a_new, ui) = (app.clone(), app.clone(), webview.label().to_string());
    let ui2 = ui.clone();
    let builder = crate::shared_profile(WebviewBuilder::new(&label, WebviewUrl::External(url)), &app)
        .on_navigation(move |u| {
            if u.scheme() == "chrome-extension" {
                return true;
            }
            crate::emit_ui(&a_nav, &ui, "tab-open-request", serde_json::json!({ "url": u.as_str() }));
            false
        })
        .on_new_window(move |u, _| {
            crate::emit_ui(&a_new, &ui2, "tab-open-request", serde_json::json!({ "url": u.as_str() }));
            tauri::webview::NewWindowResponse::Deny
        });
    let (w, h) = (380.0, 560.0);
    let wv = window
        .add_child(builder, LogicalPosition::new((x - w).max(8.0), y), LogicalSize::new(w, h))
        .map_err(|e| e.to_string())?;
    crate::frame::install(&app, &wv, 14.0);
    Ok(())
}

#[tauri::command]
pub async fn ext_popup_close(app: AppHandle, webview: Webview) -> Result<(), String> {
    use tauri::Manager;
    if let Some(ctx) = WinCtx::from_ui(webview.label()) {
        if let Some(wv) = app.get_webview(&popup_label(&ctx.window)) {
            let _ = wv.close();
        }
    }
    Ok(())
}

/// Native folder picker (the UI webview has no dialog permission of its own).
#[tauri::command]
pub async fn ext_pick(app: AppHandle, webview: Webview, kind: String) -> Result<Option<String>, String> {
    guard(&app, &webview)?;
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let dlg = app.dialog().file();
    if kind == "crx" {
        dlg.add_filter("Chrome extension", &["crx", "zip"]).pick_file(move |p| {
            let _ = tx.send(p);
        });
    } else {
        dlg.pick_folder(move |p| {
            let _ = tx.send(p);
        });
    }
    let picked = rx.await.map_err(|_| err("cancelled"))?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub async fn ext_install_folder(app: AppHandle, webview: Webview, path: String) -> Result<ExtPreview, String> {
    guard(&app, &webview)?;
    let src = PathBuf::from(path);
    if !src.is_dir() {
        return Err(err("not_a_folder"));
    }
    stage(&app, |pkg| {
        copy_dir(&src, pkg, 0)?;
        Ok(None)
    })
}

fn stage_package(app: &AppHandle, data: &[u8], store_id: Option<&str>) -> Result<ExtPreview, String> {
    stage(app, |pkg| {
        let zip = crx::zip_payload(data).map_err(|c| err(&c))?;
        crx::unzip_to(zip, pkg).map_err(|c| if c.starts_with("ext:") { c } else { err(&c) })?;
        Ok(store_id.map(str::to_string))
    })
}

#[tauri::command]
pub async fn ext_install_crx(app: AppHandle, webview: Webview, path: String) -> Result<ExtPreview, String> {
    guard(&app, &webview)?;
    let p = PathBuf::from(path);
    let meta = std::fs::metadata(&p).map_err(|_| err("not_a_file"))?;
    if !meta.is_file() || meta.len() > 200 * 1024 * 1024 {
        return Err(err("not_a_file"));
    }
    let data = std::fs::read(&p).map_err(e2s)?;
    stage_package(&app, &data, None)
}

#[tauri::command]
pub async fn ext_install_store(app: AppHandle, webview: Webview, id_or_url: String) -> Result<ExtPreview, String> {
    guard(&app, &webview)?;
    let id = crx::parse_store_id(&id_or_url).map_err(|c| err(&c))?;
    let resp = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36")
        .build()
        .map_err(e2s)?
        .get(crx::store_download_url(&id))
        .send()
        .await
        .map_err(|_| err("download"))?;
    if !resp.status().is_success() {
        return Err(err("store_missing"));
    }
    if resp.content_length().is_some_and(|n| n > 200 * 1024 * 1024) {
        return Err(err("zip_too_big"));
    }
    let data = resp.bytes().await.map_err(|_| err("download"))?;
    if data.len() > 200 * 1024 * 1024 {
        return Err(err("zip_too_big"));
    }
    // No compatible package (e.g. Chrome version too old for it): Google answers
    // 204 / an empty or non-CRX body instead of an error status.
    if !(data.starts_with(b"Cr24") || data.starts_with(b"PK")) {
        return Err(err("store_missing"));
    }
    stage_package(&app, &data, Some(&id))
}

#[tauri::command]
pub async fn ext_install_commit(app: AppHandle, webview: Webview, token: String) -> Result<ExtCommitResult, String> {
    guard(&app, &webview)?;
    if !valid_token(&token) {
        return Err(err("bad_token"));
    }
    let base = paths::extensions_staging_dir(&app).join(&token);
    let id = std::fs::read_to_string(base.join("id")).map_err(|_| err("bad_token"))?;
    let rel = std::fs::read_to_string(base.join("root")).unwrap_or_default();
    if !valid_local_id(&id) || rel.contains("..") {
        return Err(err("bad_token"));
    }
    let root = base.join("pkg").join(rel);
    let (dest, was_enabled, existed) = match installed_dir(&app, &id) {
        Some((d, en)) => (d, en, true),
        None => (paths::extensions_dir(&app).join(&id), true, false),
    };
    if existed {
        std::fs::remove_dir_all(&dest).map_err(e2s)?;
    }
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p).map_err(e2s)?;
    }
    if std::fs::rename(&root, &dest).is_err() {
        copy_dir(&root, &dest, 0)?; // other volume
    }
    let _ = std::fs::remove_dir_all(&base);
    if was_enabled && !existed {
        live::add(&app, &dest);
    }
    Ok(ExtCommitResult { id, restart_needed: existed && was_enabled })
}

#[tauri::command]
pub async fn ext_install_cancel(app: AppHandle, webview: Webview, token: String) -> Result<(), String> {
    guard(&app, &webview)?;
    if valid_token(&token) {
        let _ = std::fs::remove_dir_all(paths::extensions_staging_dir(&app).join(token));
    }
    Ok(())
}

#[tauri::command]
pub async fn ext_set_enabled(app: AppHandle, webview: Webview, id: String, enabled: bool) -> Result<(), String> {
    guard(&app, &webview)?;
    if !valid_local_id(&id) {
        return Err(err("bad_id"));
    }
    let (dir, is_on) = installed_dir(&app, &id).ok_or_else(|| err("unknown"))?;
    if is_on == enabled {
        return Ok(());
    }
    let (m, _) = read_extension(&dir)?;
    let to = if enabled { paths::extensions_dir(&app) } else { paths::extensions_off_dir(&app) };
    std::fs::create_dir_all(&to).map_err(e2s)?;
    let dest = to.join(&id);
    if std::fs::rename(&dir, &dest).is_err() {
        copy_dir(&dir, &dest, 0)?;
        std::fs::remove_dir_all(&dir).map_err(e2s)?;
    }
    if enabled {
        live::enable(&app, &dest);
    } else {
        live::disable(&app, &m.name);
    }
    Ok(())
}

#[tauri::command]
pub async fn ext_remove(app: AppHandle, webview: Webview, id: String) -> Result<(), String> {
    guard(&app, &webview)?;
    if !valid_local_id(&id) {
        return Err(err("bad_id"));
    }
    let (dir, _) = installed_dir(&app, &id).ok_or_else(|| err("unknown"))?;
    let name = read_extension(&dir).map(|(m, _)| m.name).ok();
    std::fs::remove_dir_all(&dir).map_err(e2s)?;
    if let Some(n) = name {
        live::remove(&app, &n);
    }
    Ok(())
}

/* ---------- live changes in the running WebView2 profile ---------- */

#[cfg(windows)]
mod live {
    //! `ICoreWebView2Profile7` / `ICoreWebView2BrowserExtension` on the profile
    //! of any open tab webview. Best effort: new webviews load the extension
    //! folders anyway (wry `extensions_path`), and a restart applies everything.
    use std::collections::HashMap;
    use std::path::Path;

    use tauri::{AppHandle, Manager};
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2BrowserExtensionList, ICoreWebView2Profile7, ICoreWebView2_13};
    use webview2_com::{
        take_pwstr, BrowserExtensionRemoveCompletedHandler,
        ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
    };
    use windows::core::{Interface, HSTRING, PWSTR};

    enum Op {
        Add(std::path::PathBuf),
        Disable(String),
        Remove(String),
        Ids(std::sync::mpsc::Sender<HashMap<String, String>>),
    }

    /// Normal-window tab webview whose profile we can talk to.
    fn any_tab(app: &AppHandle) -> Option<tauri::Webview> {
        app.webviews()
            .into_iter()
            .find(|(l, _)| l.starts_with("tab-") || l.starts_with("aiweb-"))
            .map(|(_, w)| w)
    }

    unsafe fn each(list: &ICoreWebView2BrowserExtensionList, mut f: impl FnMut(&webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2BrowserExtension, String, String)) {
        let mut n = 0u32;
        if list.Count(&mut n).is_err() {
            return;
        }
        for i in 0..n {
            let Ok(ext) = list.GetValueAtIndex(i) else { continue };
            let (mut id, mut name) = (PWSTR::null(), PWSTR::null());
            if ext.Id(&mut id).is_err() || ext.Name(&mut name).is_err() {
                continue;
            }
            f(&ext, take_pwstr(id), take_pwstr(name));
        }
    }

    fn run(app: &AppHandle, op: Op) -> bool {
        let Some(wv) = any_tab(app) else { return false };
        wv.with_webview(move |pw| unsafe {
            let Ok(core) = pw.controller().CoreWebView2() else { return };
            let Ok(profile) = core.cast::<ICoreWebView2_13>().and_then(|c| c.Profile()) else { return };
            let Ok(profile) = profile.cast::<ICoreWebView2Profile7>() else { return };
            match op {
                Op::Add(path) => {
                    // Also used to enable: a disabled extension was removed from the profile.
                    let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(|_, _| Ok(())));
                    let _ = profile.AddBrowserExtension(&HSTRING::from(path.as_path()), &h);
                }
                Op::Disable(name) | Op::Remove(name) => {
                    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
                        if let Some(list) = list {
                            each(&list, |ext, _, n| {
                                if n == name {
                                    let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(())));
                                    let _ = ext.Remove(&done);
                                }
                            });
                        }
                        Ok(())
                    }));
                    let _ = profile.GetBrowserExtensions(&h);
                }
                Op::Ids(tx) => {
                    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
                        let mut map = HashMap::new();
                        if let Some(list) = list {
                            each(&list, |_, id, name| {
                                map.insert(name, id);
                            });
                        }
                        let _ = tx.send(map);
                        Ok(())
                    }));
                    let _ = profile.GetBrowserExtensions(&h);
                }
            }
        })
        .is_ok()
    }

    pub fn add(app: &AppHandle, dir: &Path) {
        run(app, Op::Add(dir.to_path_buf()));
    }
    pub fn enable(app: &AppHandle, dir: &Path) {
        run(app, Op::Add(dir.to_path_buf()));
    }
    pub fn disable(app: &AppHandle, name: &str) {
        run(app, Op::Disable(name.to_string()));
    }
    pub fn remove(app: &AppHandle, name: &str) {
        run(app, Op::Remove(name.to_string()));
    }

    /// name -> WebView2 extension id of everything currently loaded.
    pub async fn ids(app: &AppHandle) -> HashMap<String, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        if !run(app, Op::Ids(tx)) {
            return HashMap::new();
        }
        tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_millis(1500)).unwrap_or_default())
            .await
            .unwrap_or_default()
    }
}

#[cfg(not(windows))]
mod live {
    use std::collections::HashMap;
    use std::path::Path;
    use tauri::AppHandle;

    pub fn add(_: &AppHandle, _: &Path) {}
    pub fn enable(_: &AppHandle, _: &Path) {}
    pub fn disable(_: &AppHandle, _: &str) {}
    pub fn remove(_: &AppHandle, _: &str) {}
    pub async fn ids(_: &AppHandle) -> HashMap<String, String> {
        HashMap::new()
    }
}
