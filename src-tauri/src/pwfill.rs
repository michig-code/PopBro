//! Password manager in pages: offer to save a login, and autofill it later.
//!
//! Every normal (non-private) tab gets an init script (top frame only). When
//! the user sends a login (Enter in a login field, a submit, or a click on a
//! button of the form) the script posts `{pb:"pws", u, p}` through
//! `chrome.webview.postMessage`. Rust takes the site's origin from WebView2
//! (`args.Source()`, never from the page), keeps the login as "pending" for
//! that tab and asks the UI to show a save prompt in the Dynamic Island. Only
//! the UI's answer (`pw_offer_answer`) writes it to the encrypted vault.
//!
//! When a login field is focused the script asks `{pb:"pwq"}`; Rust answers
//! with the user names saved for the page's origin, the script shows them in a
//! small list under the field, and a click asks `{pb:"pwf", u}` for the
//! password, which is filled into the form.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::{AppHandle, Manager, Webview};

use crate::vault::{self, Login};
use crate::winctx::{TabRef, WinCtx};

/// A login the user just sent, waiting for "save?" (per tab label).
struct Pending {
    origin: String,
    username: String,
    password: String,
    at: Instant,
}

#[derive(Default)]
pub struct PwState(Mutex<HashMap<String, Pending>>);

#[derive(Deserialize)]
struct Msg {
    pb: String,
    #[serde(default)]
    u: String,
    #[serde(default)]
    p: String,
}

fn origin_of(src: &str) -> Option<String> {
    let u = tauri::Url::parse(src).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.origin().ascii_serialization())
}

fn never_list(app: &AppHandle) -> Vec<String> {
    vault::setting_json(app, "pw_never")
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// Handle one message from a tab page. Returns the JSON reply for the page.
fn on_message(app: &AppHandle, tab: &TabRef, src: &str, raw: &str) -> Option<String> {
    if !raw.starts_with("{\"pb\":\"pw") {
        return None;
    }
    let m: Msg = serde_json::from_str(raw).ok()?;
    let origin = origin_of(src)?;
    if !vault::is_unlocked(app) {
        return None;
    }
    match m.pb.as_str() {
        // login sent: offer to save it
        "pws" => {
            if m.p.is_empty() || m.p.len() > 4000 || m.u.len() > 500 || never_list(app).contains(&origin) {
                return None;
            }
            let known = vault::with_store(app, false, |s| {
                s.logins
                    .iter()
                    .find(|l| l.origin == origin && l.username == m.u)
                    .map(|l| l.password == m.p)
            })
            .ok()?;
            if known == Some(true) {
                return None; // already saved
            }
            app.state::<PwState>().0.lock().unwrap().insert(
                tab.label.clone(),
                Pending { origin: origin.clone(), username: m.u.clone(), password: m.p, at: Instant::now() },
            );
            crate::emit_ui(
                app,
                &tab.ui,
                "pw-offer",
                serde_json::json!({ "id": tab.id, "origin": origin, "username": m.u, "update": known.is_some() }),
            );
            None
        }
        // login field focused: which accounts are saved here?
        "pwq" => {
            let mut users = vault::with_store(app, false, |s| {
                s.logins
                    .iter()
                    .filter(|l| l.origin == origin)
                    .map(|l| l.username.clone())
                    .collect::<Vec<_>>()
            })
            .ok()?;
            users.sort();
            users.dedup();
            Some(serde_json::json!({ "pb": "pwl", "o": origin, "users": users }).to_string())
        }
        // account picked: its password
        "pwf" => {
            let p = vault::with_store(app, false, |s| {
                s.logins
                    .iter()
                    .find(|l| l.origin == origin && l.username == m.u)
                    .map(|l| l.password.clone())
            })
            .ok()??;
            Some(serde_json::json!({ "pb": "pwv", "o": origin, "u": m.u, "p": p }).to_string())
        }
        _ => None,
    }
}

/// UI: answer to the save prompt of tab `id`: "save", "no" or "never".
#[tauri::command]
pub async fn pw_offer_answer(app: AppHandle, webview: Webview, id: u32, choice: String) -> Result<(), String> {
    let ctx = WinCtx::from_ui(webview.label()).ok_or("not allowed from this webview")?;
    if ctx.private.is_some() {
        return Err("not allowed from this webview".into());
    }
    let Some(p) = app.state::<PwState>().0.lock().unwrap().remove(&ctx.tab_label(id)) else {
        return Ok(());
    };
    if p.at.elapsed() > Duration::from_secs(600) {
        return Ok(());
    }
    match choice.as_str() {
        "save" => vault::with_store(&app, true, |s| {
            match s.logins.iter_mut().find(|l| l.origin == p.origin && l.username == p.username) {
                Some(l) => l.password = p.password.clone(),
                None => s.logins.push(Login {
                    origin: p.origin.clone(),
                    username: p.username.clone(),
                    password: p.password.clone(),
                    added: vault::now_secs(),
                    source: "browser".into(),
                }),
            }
        }),
        "never" => {
            let mut list = never_list(&app);
            if !list.contains(&p.origin) {
                list.push(p.origin);
            }
            vault::set_setting_json(&app, "pw_never", serde_json::json!(list))
        }
        _ => Ok(()),
    }
}

pub fn install(app: &AppHandle, tab: &TabRef, webview: &Webview) {
    #[cfg(windows)]
    {
        let (a, t) = (app.clone(), tab.clone());
        if let Err(e) = webview.with_webview(move |w| {
            if let Err(e) = win::hook(a, t, &w) {
                crate::diag::log(format!("pwfill: hook failed: {e}"));
            }
        }) {
            crate::diag::log(format!("pwfill: with_webview failed: {e}"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, tab, webview);
    }
}

#[cfg(windows)]
mod win {
    use tauri::webview::PlatformWebview;
    use tauri::AppHandle;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
    use windows::core::{Interface, HSTRING, PWSTR};

    use crate::winctx::TabRef;

    fn s(f: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>) -> String {
        let mut p = PWSTR::null();
        if f(&mut p).is_ok() && !p.is_null() {
            take_pwstr(p)
        } else {
            String::new()
        }
    }

    pub fn hook(app: AppHandle, tab: TabRef, w: &PlatformWebview) -> windows::core::Result<()> {
        unsafe {
            let core = w.controller().CoreWebView2()?;
            // Edge's own autofill / save prompts would cover PopBro's list.
            if let Ok(st) = core.Settings()?.cast::<ICoreWebView2Settings4>() {
                let _ = st.SetIsGeneralAutofillEnabled(false);
                let _ = st.SetIsPasswordAutosaveEnabled(false);
            }
            let handler = WebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else {
                    return Ok(());
                };
                let src = s(|p| args.Source(p));
                let msg = s(|p| args.TryGetWebMessageAsString(p));
                if let Some(reply) = super::on_message(&app, &tab, &src, &msg) {
                    // only if the page is still the one that asked
                    if s(|p| sender.Source(p)) == src {
                        let _ = sender.PostWebMessageAsJson(&HSTRING::from(reply));
                    }
                }
                Ok(())
            }));
            let mut token = 0i64;
            core.add_WebMessageReceived(&handler, &mut token)?;
        }
        Ok(())
    }
}

/// Init script for tab pages (top frame).
pub const SCRIPT: &str = r#"(()=>{if(window.top!==window||!window.chrome||!chrome.webview||window.__pbPw)return;window.__pbPw=1;
const W=chrome.webview,de=/^de\b/i.test(navigator.language||'');
const post=o=>{try{W.postMessage(JSON.stringify(o));}catch(e){}};
const vis=e=>!!(e&&e.isConnected&&!e.disabled&&e.offsetParent!==null);
const isPw=e=>e&&e.tagName==='INPUT'&&e.type==='password';
const isUser=e=>e&&e.tagName==='INPUT'&&/^(text|email|tel|)$/.test(e.type)&&(/user|mail|login|name|account|konto|benutzer|id/i.test((e.name||'')+(e.id||'')+(e.autocomplete||'')+(e.placeholder||''))||e.type==='email');
function pwOf(root){return [...(root||document).querySelectorAll('input[type=password]')].filter(vis);}
function userFor(pw){const scope=(pw&&pw.form)||document;const all=[...scope.querySelectorAll('input')].filter(vis);const i=pw?all.indexOf(pw):all.length;
for(let k=i-1;k>=0;k--){const e=all[k];if(isUser(e)||(e.tagName==='INPUT'&&/^(text|email)$/.test(e.type)))return e;}return null;}
let lastU='';
document.addEventListener('input',e=>{const t=e.target;if(isUser(t)&&t.value)lastU=t.value;},true);
let sent='';
function grab(from){const pws=pwOf(from&&from.form||null).filter(p=>p.value);const pw=pws[0]||(isPw(from)&&from.value?from:null);if(!pw)return;
const ue=userFor(pw);const u=(ue&&ue.value)||lastU||'';const key=u+'\n'+pw.value;if(key===sent)return;sent=key;setTimeout(()=>{sent='';},3000);
post({pb:'pws',u:u,p:pw.value});}
document.addEventListener('submit',e=>grab(e.target.querySelector('input[type=password]')||e.target),true);
document.addEventListener('keydown',e=>{if(e.key==='Enter'&&e.target&&e.target.tagName==='INPUT'&&(isPw(e.target)||pwOf().some(p=>p.value)))grab(e.target);},true);
document.addEventListener('click',e=>{const b=e.target&&e.target.closest&&e.target.closest('button,input[type=submit],[role=button]');if(b&&pwOf().some(p=>p.value))grab(b.form?b.form.querySelector('input[type=password]')||b:b);},true);
/* ---- autofill list ---- */
let users=null,asked=false,host=null,list=null,field=null;
function setVal(e,v){const d=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value');d.set.call(e,v);e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}));}
function hide(){if(host)host.style.display='none';}
function show(){if(!users||!users.length||!field||!vis(field))return;
if(!host){host=document.createElement('popbro-pw');host.style.cssText='position:fixed;z-index:2147483647;display:none;';const sh=host.attachShadow({mode:'closed'});
sh.innerHTML='<style>.b{min-width:220px;max-width:340px;padding:6px;border-radius:14px;border:1px solid rgba(255,255,255,.22);background:rgba(22,24,32,.86);backdrop-filter:blur(18px) saturate(1.6);-webkit-backdrop-filter:blur(18px) saturate(1.6);box-shadow:0 10px 30px rgba(0,0,0,.35);font:13px system-ui,"Segoe UI",sans-serif;color:#fff}.h{display:flex;align-items:center;gap:6px;padding:4px 8px 6px;font-size:11px;font-weight:600;color:rgba(255,255,255,.65)}.h i{width:10px;height:10px;border-radius:50%;background:linear-gradient(135deg,#2bb5b5,#8a5cf6 60%,#f08a4b)}button{display:flex;align-items:center;gap:9px;width:100%;padding:8px 10px;border:0;border-radius:10px;background:transparent;color:inherit;font:inherit;text-align:left;cursor:pointer}button:hover,button:focus{background:linear-gradient(135deg,rgba(43,181,181,.55),rgba(138,92,246,.55))}button span{flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}button small{opacity:.55;letter-spacing:2px}svg{width:16px;height:16px;flex-shrink:0}</style><div class="b"><div class="h"><i></i>'+(de?'PopBro · Gespeicherte Anmeldungen':'PopBro · Saved logins')+'</div><div class="l"></div></div>';
list=sh.querySelector('.l');sh.addEventListener('mousedown',e=>e.preventDefault());document.documentElement.appendChild(host);}
list.textContent='';for(const u of users){const b=document.createElement('button');b.type='button';b.innerHTML='<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="8" r="4"/><path d="M4 20c1.5-4 4.5-6 8-6s6.5 2 8 6"/></svg><span></span><small>••••••</small>';
b.querySelector('span').textContent=u||(de?'(ohne Benutzername)':'(no user name)');b.addEventListener('click',()=>{hide();post({pb:'pwf',u:u});});list.appendChild(b);}
const r=field.getBoundingClientRect();host.style.left=Math.round(r.left)+'px';host.style.top=Math.round(r.bottom+4)+'px';host.style.display='block';}
function onField(t){if(!(isPw(t)||(isUser(t)&&pwOf().length)))return;field=t;if(users)show();else if(!asked){asked=true;post({pb:'pwq'});}}
document.addEventListener('focusin',e=>onField(e.target),true);
document.addEventListener('mousedown',e=>{if(host&&e.composedPath().includes(host))return;if(e.target===field&&users){show();return;}hide();onField(e.target);},true);
document.addEventListener('keydown',e=>{if(e.key==='Escape')hide();else if(e.target===field&&e.key.length===1)hide();},true);
document.addEventListener('scroll',()=>hide(),{capture:true,passive:true});
W.addEventListener('message',e=>{const d=e.data;if(!d||typeof d!=='object'||d.o!==location.origin)return;
if(d.pb==='pwl'){users=d.users||[];if(field&&document.activeElement===field)show();}
else if(d.pb==='pwv'){const pw=isPw(field)?field:(pwOf(field&&field.form)[0]||pwOf()[0]);const ue=pw?userFor(pw):(isUser(field)?field:null);
if(ue&&d.u)setVal(ue,d.u);if(pw)setVal(pw,d.p);sent=(d.u||'')+'\n'+d.p;}});
})();"#;
