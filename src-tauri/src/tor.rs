//! Tor for private windows.
//!
//! No Tor binaries ship with PopBro. "Tor" mode uses, in this order:
//! 1. a Tor that is already running: Tor Browser (SOCKS 127.0.0.1:9150) or
//!    the tor service (9050), detected by a SOCKS5 greeting;
//! 2. PopBro's own copy below `<data_root>/tor/`, downloaded on request
//!    ("Tor herunterladen") from torproject.org: the official Tor Expert
//!    Bundle for Windows x86_64, accepted only if its OpenPGP signature
//!    verifies against the Tor Browser Developers key (fingerprint pinned
//!    in tor_rules.rs) and its SHA-256 matches the signed sums file.
//!
//! The own copy runs as a child process (no console window) with a torrc
//! written on every start: random SOCKS + control port on 127.0.0.1, cookie
//! auth, ClientOnly, AvoidDiskWrites, `__OwningControllerProcess` (Tor quits
//! by itself if PopBro crashes). Bootstrap progress is parsed from stdout and
//! pushed to the private windows ("private-tor").
//!
//! PopBro's local proxy (private_net.rs) then tunnels every connection via
//! Tor's SOCKS port with remote name resolution. The SOCKS user name is an
//! isolation key (Tor's IsolateSOCKSAuth): "Neue Identität" changes it,
//! drops all open tunnels and sends SIGNAL NEWNYM on the control port.

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::netchain::{ProxyKind, Upstream};
use crate::{paths, tor_rules as tr};

const SYSTEM_PORTS: [(u16, u16); 2] = [(9150, 9151), (9050, 9051)];
const MAX_BUNDLE: usize = 120 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Default)]
pub struct TorStatus {
    /// "off" | "missing" | "downloading" | "verifying" | "starting" | "ready" | "error"
    pub phase: &'static str,
    /// download or bootstrap progress, 0..=100
    pub progress: u8,
    pub summary: String,
    /// "system" (Tor Browser / service) or "bundled"
    pub source: Option<&'static str>,
    pub socks_port: Option<u16>,
    pub version: Option<String>,
    pub installed: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct TorState {
    status: Mutex<TorStatus>,
    /// our tor.exe with a launch number (the reader thread of an old
    /// process must not touch a newer one)
    child: Mutex<Option<(u64, Child)>>,
    launches: std::sync::atomic::AtomicU64,
    /// control port + cookie file of the Tor we use (if known)
    control: Mutex<Option<(u16, Option<PathBuf>)>>,
    busy: tokio::sync::Mutex<()>,
}

fn st(app: &AppHandle) -> &TorState {
    app.state::<TorState>().inner()
}

fn tor_dir(app: &AppHandle) -> PathBuf {
    paths::data_root(app).join("tor")
}

fn exe_path(app: &AppHandle) -> Option<PathBuf> {
    let p = tor_dir(app).join("bin").join("tor").join("tor.exe");
    p.is_file().then_some(p)
}

fn installed_version(app: &AppHandle) -> Option<String> {
    std::fs::read_to_string(tor_dir(app).join("bin").join("VERSION"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|v| tr::valid_version(v))
}

pub fn status(app: &AppHandle) -> TorStatus {
    let mut s = st(app).status.lock().unwrap().clone();
    if s.phase.is_empty() {
        s.phase = "off";
    }
    s.installed = exe_path(app).is_some();
    if s.version.is_none() {
        s.version = installed_version(app);
    }
    s
}

fn set(app: &AppHandle, f: impl FnOnce(&mut TorStatus)) {
    {
        let mut g = st(app).status.lock().unwrap();
        f(&mut g);
    }
    crate::private::emit_all(app, "private-tor", status(app));
}

/// Upstream for the local proxy while Tor is ready; None -> fail closed.
pub fn upstream(app: &AppHandle, isolation: u64) -> Option<Upstream> {
    let g = st(app).status.lock().unwrap();
    if g.phase != "ready" {
        return None;
    }
    Some(Upstream {
        kind: ProxyKind::Socks5,
        host: "127.0.0.1".into(),
        port: g.socks_port?,
        auth: Some(("popbro".into(), format!("id{isolation}"))),
    })
}

/// Does something on this port speak SOCKS5 without auth (as Tor does)?
async fn is_socks5(port: u16) -> bool {
    let probe = async {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        s.write_all(&[5, 1, 0]).await.ok()?;
        let mut r = [0u8; 2];
        s.read_exact(&mut r).await.ok()?;
        Some(r == [5, 0])
    };
    tokio::time::timeout(Duration::from_millis(800), probe).await.ok().flatten().unwrap_or(false)
}

/// Make Tor available (detect, or start the downloaded copy). Never
/// downloads by itself.
pub async fn ensure(app: &AppHandle) {
    let _one = st(app).busy.lock().await;
    let cur = status(app);
    let alive = st(app).child.lock().unwrap().is_some();
    if cur.source == Some("bundled") && alive && matches!(cur.phase, "ready" | "starting") {
        return;
    }
    if let (Some("system"), "ready", Some(p)) = (cur.source, cur.phase, cur.socks_port) {
        if is_socks5(p).await {
            return;
        }
    }
    for (socks, control) in SYSTEM_PORTS {
        if is_socks5(socks).await {
            *st(app).control.lock().unwrap() = Some((control, None));
            set(app, |s| {
                *s = TorStatus {
                    phase: "ready",
                    progress: 100,
                    source: Some("system"),
                    socks_port: Some(socks),
                    summary: format!("127.0.0.1:{socks}"),
                    ..Default::default()
                }
            });
            crate::private_net::new_route(app);
            return;
        }
    }
    match exe_path(app) {
        Some(exe) => {
            if let Err(e) = launch(app, &exe) {
                set(app, |s| {
                    s.phase = "error";
                    s.error = Some(e);
                });
            }
        }
        None => set(app, |s| {
            *s = TorStatus { phase: "missing", ..Default::default() };
        }),
    }
}

fn free_port() -> Result<u16, String> {
    let l = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
    Ok(l.local_addr().map_err(|e| e.to_string())?.port())
}

fn launch(app: &AppHandle, exe: &Path) -> Result<(), String> {
    stop(app);
    let dir = tor_dir(app);
    let data = dir.join("data");
    std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let (socks, control) = (free_port()?, free_port()?);
    if socks == control {
        return Err("no free port".into());
    }
    let cookie = data.join("control_auth_cookie");
    let bin = dir.join("bin");
    let geoip = bin.join("data").join("geoip");
    let geoip6 = bin.join("data").join("geoip6");
    let rc = tr::torrc(&tr::TorConfig {
        socks_port: socks,
        control_port: control,
        data_dir: &data,
        cookie_file: &cookie,
        geoip: geoip.is_file().then_some(geoip.as_path()),
        geoip6: geoip6.is_file().then_some(geoip6.as_path()),
        owner_pid: std::process::id(),
    });
    let torrc = dir.join("torrc");
    std::fs::write(&torrc, rc).map_err(|e| e.to_string())?;
    // empty defaults: nothing from a system-wide torrc-defaults applies
    let defaults = dir.join("torrc-defaults");
    std::fs::write(&defaults, "").map_err(|e| e.to_string())?;

    let mut cmd = Command::new(exe);
    cmd.arg("-f").arg(&torrc).arg("--defaults-torrc").arg(&defaults);
    cmd.current_dir(exe.parent().unwrap_or(&dir)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| format!("tor.exe startet nicht: {e}"))?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let launch_no = st(app).launches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    *st(app).child.lock().unwrap() = Some((launch_no, child));
    *st(app).control.lock().unwrap() = Some((control, Some(cookie)));
    let version = installed_version(app);
    set(app, |s| {
        *s = TorStatus {
            phase: "starting",
            source: Some("bundled"),
            socks_port: Some(socks),
            version,
            ..Default::default()
        }
    });

    let app = app.clone();
    std::thread::spawn(move || {
        let mut problem = None;
        for line in std::io::BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            let current = st(&app).child.lock().unwrap().as_ref().is_some_and(|(no, _)| *no == launch_no);
            if !current {
                break;
            }
            if let Some(b) = tr::parse_bootstrap(&line) {
                set(&app, |s| {
                    s.progress = b.percent;
                    s.summary = b.summary.clone();
                    if b.percent >= 100 {
                        s.phase = "ready";
                        s.error = None;
                    }
                });
                if b.percent >= 100 {
                    crate::private_net::new_route(&app);
                }
            } else if let Some(p) = tr::log_problem(&line) {
                problem = Some(p);
            }
        }
        // stdout closed: tor exited
        let ours = {
            let mut g = st(&app).child.lock().unwrap();
            if g.as_ref().is_some_and(|(no, _)| *no == launch_no) {
                g.take()
            } else {
                None
            }
        };
        if let Some((_, mut c)) = ours {
            let _ = c.wait();
            set(&app, |s| {
                s.phase = "error";
                s.socks_port = None;
                s.error = Some(problem.unwrap_or_else(|| "Tor wurde beendet".into()));
            });
            crate::private_net::new_route(&app);
        }
    });
    Ok(())
}

/// Kill our tor.exe (app exit, restart). A system Tor is left alone.
pub fn stop(app: &AppHandle) {
    let child = st(app).child.lock().unwrap().take();
    if let Some((_, mut c)) = child {
        let _ = c.kill();
        let _ = c.wait();
        let mut g = st(app).status.lock().unwrap();
        if g.source == Some("bundled") {
            *g = TorStatus { phase: "off", ..Default::default() };
        }
    }
}

/* ---------------------------------------------------------------- download */

async fn fetch(client: &reqwest::Client, url: &str, cap: usize) -> Result<Vec<u8>, String> {
    let r = client.get(url).send().await.map_err(|e| format!("{url}: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("{url}: HTTP {}", r.status()));
    }
    let b = r.bytes().await.map_err(|e| format!("{url}: {e}"))?;
    if b.len() > cap {
        return Err(format!("{url}: zu groß"));
    }
    Ok(b.to_vec())
}

async fn fetch_progress(app: &AppHandle, client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    use futures_util::StreamExt;
    let r = client.get(url).send().await.map_err(|e| format!("Download: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("Download: HTTP {}", r.status()));
    }
    let total = r.content_length().unwrap_or(0) as usize;
    if total > MAX_BUNDLE {
        return Err("Download: Datei zu groß".into());
    }
    let mut out = Vec::with_capacity(total);
    let mut stream = r.bytes_stream();
    let mut last = 0u8;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download: {e}"))?;
        out.extend_from_slice(&chunk);
        if out.len() > MAX_BUNDLE {
            return Err("Download: Datei zu groß".into());
        }
        if let Some(pct) = (out.len() * 100).checked_div(total) {
            let pct = pct.min(100) as u8;
            if pct != last {
                last = pct;
                set(app, |s| s.progress = pct);
            }
        }
    }
    Ok(out)
}

/// Public key with the pinned fingerprint (first source that has it).
async fn signing_key(client: &reqwest::Client) -> Result<Vec<u8>, String> {
    let mut last = String::new();
    for url in tr::KEY_URLS {
        match fetch(client, url, 512 * 1024).await {
            Ok(k) => return Ok(k),
            Err(e) => last = e,
        }
    }
    Err(format!("Signaturschlüssel nicht erreichbar: {last}"))
}

async fn download_inner(app: &AppHandle) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(600))
        .user_agent("PopBro")
        .https_only(true)
        .build()
        .map_err(|e| e.to_string())?;
    set(app, |s| {
        *s = TorStatus { phase: "downloading", summary: "version".into(), ..Default::default() };
    });
    let info = fetch(&client, tr::VERSION_URL, 64 * 1024).await?;
    let version = tr::parse_version_json(&String::from_utf8_lossy(&info))?;
    set(app, |s| s.version = Some(version.clone()));
    let key = signing_key(&client).await?;

    let name = tr::bundle_name(&version);
    let mut last = String::new();
    for base in tr::DIST_BASES {
        let (bundle_url, sig_url, sums_url) = tr::bundle_urls(base, &version);
        let sig = match fetch(&client, &sig_url, 64 * 1024).await {
            Ok(s) => s,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let sums = fetch(&client, &sums_url, 1024 * 1024).await.ok();
        set(app, |s| s.summary = "bundle".into());
        let bundle = fetch_progress(app, &client, &bundle_url).await?;

        set(app, |s| {
            s.phase = "verifying";
            s.progress = 100;
        });
        let (bundle, sums, key, name2) = (bundle, sums, key.clone(), name.clone());
        let dir = tor_dir(app);
        let ver = version.clone();
        let res = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
            tr::verify_detached(&key, &sig, &bundle, tr::TOR_SIGNING_KEY_FPR)
                .map_err(|e| format!("Signaturprüfung fehlgeschlagen: {e}"))?;
            if let Some(sums) = sums {
                let want = tr::sha256_for(&String::from_utf8_lossy(&sums), &name2)
                    .ok_or("Prüfsumme fehlt in sha256sums-signed-build.txt")?;
                if tr::sha256_hex(&bundle) != want {
                    return Err("SHA-256 stimmt nicht mit der veröffentlichten Prüfsumme überein".into());
                }
            }
            let tmp = dir.join("bin.new");
            let _ = std::fs::remove_dir_all(&tmp);
            std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
            tr::extract_bundle(&bundle, &tmp)?;
            std::fs::write(tmp.join("VERSION"), &ver).map_err(|e| e.to_string())?;
            let bin = dir.join("bin");
            let _ = std::fs::remove_dir_all(&bin);
            std::fs::rename(&tmp, &bin).map_err(|e| e.to_string())?;
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?;
        return res;
    }
    Err(format!("Tor {version} nicht gefunden: {last}"))
}

/// "Tor herunterladen": fetch, verify, unpack, start.
pub async fn download(app: &AppHandle) -> Result<(), String> {
    let _one = st(app).busy.lock().await;
    stop(app);
    match download_inner(app).await {
        Ok(()) => {
            let exe = exe_path(app).ok_or("tor.exe fehlt")?;
            launch(app, &exe).inspect_err(|e| {
                let e = e.clone();
                set(app, |s| {
                    s.phase = "error";
                    s.error = Some(e);
                })
            })
        }
        Err(e) => {
            set(app, |s| {
                s.phase = "error";
                s.error = Some(e.clone());
            });
            Err(e)
        }
    }
}

/* ------------------------------------------------------------ new identity */

async fn control_cmd(s: &mut TcpStream, cmd: &str) -> Result<String, String> {
    s.write_all(cmd.as_bytes()).await.map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !tr::control_complete(&String::from_utf8_lossy(&buf)) {
        let n = s.read(&mut chunk).await.map_err(|e| e.to_string())?;
        if n == 0 || buf.len() > 64 * 1024 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// SIGNAL NEWNYM via the control port (cookie auth). Err if unreachable;
/// the caller's SOCKS isolation change already forces new circuits.
pub async fn newnym(app: &AppHandle) -> Result<(), String> {
    let (port, cookie) = st(app).control.lock().unwrap().clone().ok_or("kein Steuerport")?;
    let run = async {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.map_err(|e| e.to_string())?;
        let cookie = match cookie {
            Some(c) => c,
            None => {
                let pi = control_cmd(&mut s, "PROTOCOLINFO 1\r\n").await?;
                PathBuf::from(tr::protocolinfo_cookie(&pi).ok_or("keine Cookie-Anmeldung")?)
            }
        };
        let c = std::fs::read(&cookie).map_err(|e| format!("Cookie: {e}"))?;
        tr::control_ok(&control_cmd(&mut s, &tr::authenticate_cmd(&c)).await?)?;
        tr::control_ok(&control_cmd(&mut s, "SIGNAL NEWNYM\r\n").await?)?;
        let _ = s.write_all(b"QUIT\r\n").await;
        Ok::<(), String>(())
    };
    tokio::time::timeout(Duration::from_secs(5), run).await.map_err(|_| "Zeitüberschreitung".to_string())?
}
