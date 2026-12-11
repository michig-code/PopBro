//! Diagnostics: a tiny file logger plus a main-thread watchdog.
//!
//! * Log file: `<data_root>/logs/popbro.log`, rotated to `popbro.log.1` at
//!   2 MB. Lines are handed to a writer thread through a channel, so logging
//!   never does file I/O on the caller's thread (WebView2 handlers run on the
//!   main thread).
//! * Privacy: the log is plaintext while browsing data is encrypted, so it
//!   never contains URLs or hosts of browsing — only the scheme (`url_kind`).
//! * Watchdog: every 2 s a no-op is posted to the main thread (event loop,
//!   which also runs every WebView2 callback and every *sync* command). If it
//!   has not run within 1 s, "MAIN THREAD BLOCKED" is logged together with
//!   the last operation that started on the main thread.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::AppHandle;

const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Sync commands slower than this are logged.
pub const SLOW_MS: u128 = 50;

static TX: OnceLock<Mutex<Sender<String>>> = OnceLock::new();
static DIR: OnceLock<PathBuf> = OnceLock::new();
/// Last operation that started on the main thread (command / WebView2 handler).
static LAST_OP: Mutex<(String, Option<Instant>)> = Mutex::new((String::new(), None));
static ACK: AtomicU64 = AtomicU64::new(0);

fn stamp() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    // days since epoch -> civil date (UTC)
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {h:02}:{m:02}:{s:02}.{:03}Z", d.subsec_millis())
}

fn open(path: &Path) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Start the writer thread. Safe to call once; later calls are ignored.
pub fn init(app: &AppHandle) {
    let dir = crate::paths::data_root(app).join("logs");
    let _ = fs::create_dir_all(&dir);
    if DIR.set(dir.clone()).is_err() {
        return;
    }
    let (tx, rx) = channel::<String>();
    let _ = TX.set(Mutex::new(tx));
    std::thread::Builder::new()
        .name("popbro-log".into())
        .spawn(move || {
            let path = dir.join("popbro.log");
            let mut file = open(&path);
            let mut size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            for line in rx {
                if size > MAX_BYTES {
                    drop(file.take());
                    let _ = fs::rename(&path, dir.join("popbro.log.1"));
                    file = open(&path);
                    size = 0;
                }
                if let Some(f) = file.as_mut() {
                    if f.write_all(line.as_bytes()).is_ok() {
                        size += line.len() as u64;
                    }
                }
            }
        })
        .ok();
}

/// Append one line (non-blocking for the caller). Debug builds mirror it to stderr.
pub fn log(msg: impl AsRef<str>) {
    let line = format!("{} {}\n", stamp(), msg.as_ref());
    #[cfg(debug_assertions)]
    eprint!("{line}");
    if let Some(tx) = TX.get() {
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(line);
        }
    }
}

/// Folder of the log file (for "open log folder").
pub fn log_dir(app: &AppHandle) -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| crate::paths::data_root(app).join("logs"))
}

/// Remember what the main thread is doing right now (cheap).
pub fn main_op(op: &str) {
    if let Ok(mut g) = LAST_OP.lock() {
        g.0.clear();
        g.0.push_str(op);
        g.1 = Some(Instant::now());
    }
}

fn last_op() -> String {
    match LAST_OP.lock() {
        Ok(g) => match g.1 {
            Some(t) => format!("{} (started {:.1}s ago)", g.0, t.elapsed().as_secs_f64()),
            None => "-".into(),
        },
        Err(_) => "?".into(),
    }
}

/// Only the scheme of a URL ("https:", "about:"), never host/path (privacy).
pub fn url_kind(url: &str) -> String {
    match tauri::Url::parse(url) {
        Ok(u) => format!("{}:", u.scheme()),
        Err(_) => "<invalid url>".into(),
    }
}

/// Background thread pinging the main thread every 2 s.
pub fn start_watchdog(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("popbro-watchdog".into())
        .spawn(move || {
            let mut seq = 0u64;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                seq += 1;
                let s = seq;
                let posted = Instant::now();
                if app.run_on_main_thread(move || ACK.store(s, Ordering::SeqCst)).is_err() {
                    return; // event loop gone (exit)
                }
                let acked = |deadline: Duration| {
                    while posted.elapsed() < deadline {
                        if ACK.load(Ordering::SeqCst) >= s {
                            return true;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    ACK.load(Ordering::SeqCst) >= s
                };
                if acked(Duration::from_secs(1)) {
                    continue;
                }
                log(format!("MAIN THREAD BLOCKED for 1s; last main-thread op: {}", last_op()));
                let mut next_report = 2u64;
                loop {
                    if acked(Duration::from_secs(next_report)) {
                        log(format!("main thread recovered after {:.1}s", posted.elapsed().as_secs_f64()));
                        break;
                    }
                    log(format!(
                        "MAIN THREAD BLOCKED for {}s; last main-thread op: {}",
                        posted.elapsed().as_secs(),
                        last_op()
                    ));
                    next_report = (next_report * 2).min(next_report + 30);
                }
            }
        })
        .ok();
}

/// Open the log folder in Explorer.
#[tauri::command]
pub async fn open_log_folder(app: AppHandle) -> Result<(), String> {
    let dir = log_dir(&app);
    let _ = fs::create_dir_all(&dir);
    #[cfg(windows)]
    let prog = "explorer.exe";
    #[cfg(target_os = "macos")]
    let prog = "open";
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let prog = "xdg-open";
    // explorer.exe returns exit code 1 even on success: only spawn errors count.
    std::process::Command::new(prog).arg(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_only() {
        assert_eq!(url_kind("https://example.com/secret?q=1"), "https:");
        assert_eq!(url_kind("about:blank"), "about:");
        assert_eq!(url_kind("nonsense"), "<invalid url>");
    }

    #[test]
    fn stamp_format() {
        let s = stamp();
        assert_eq!(s.len(), "2026-01-01 00:00:00.000Z".len());
        assert!(s.starts_with("20"));
    }
}
