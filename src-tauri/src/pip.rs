//! Video mini player (picture-in-picture).
//!
//! Every tab gets an init script that slides a small "Mini-Player" pill down
//! from the top edge of a video while the mouse moves over it. A click moves
//! the video into WebView2's picture-in-picture window. When the mini player
//! is closed, the video keeps playing in the page and the script asks for the
//! browser window to come back (un-minimize + focus + select the tab) by
//! navigating the top frame to a marker path that `on_navigation` cancels.

use tauri::{AppHandle, Manager};

use crate::winctx::TabRef;

/// Marker path the script navigates to when the mini player closes.
pub const RESTORE_PATH: &str = "/__popbro_pip_restore__";

pub fn is_restore(host: Option<&str>, path: &str) -> bool {
    host == Some("popbro.invalid") && path == RESTORE_PATH
}

/// Bring the tab's browser window back and select the tab.
pub fn restore(app: &AppHandle, tab: &TabRef) {
    crate::emit_ui(
        app,
        &tab.ui,
        "tab-pip-restore",
        serde_json::json!({ "id": tab.id }),
    );
    let app = app.clone();
    let label = tab.label.clone();
    // We are inside NavigationStarting on the main thread: do the window
    // calls afterwards, from another thread.
    std::thread::spawn(move || {
        let Some(wv) = app.get_webview(&label) else {
            return;
        };
        let win = wv.window();
        if win.is_minimized().unwrap_or(false) {
            let _ = win.unminimize();
        }
        let _ = win.show();
        let _ = win.set_focus();
    });
}

/// Init script for all frames of every tab.
pub const PIP_JS: &str = r#"(()=>{if(window.__popbroPip)return;window.__popbroPip=1;
if(!('pictureInPictureEnabled' in document))return;
const de=(navigator.language||'').toLowerCase().startsWith('de');
const label=de?'Mini-Player':'Mini player';
const tip=de?'Video im Mini-Player abspielen':'Play video in mini player';
let host,btn,cur=null,hideT=0,raf=0,mx=0,my=0;
function build(){host=document.createElement('popbro-pip');
host.style.cssText='all:initial;position:fixed;z-index:2147483647;left:0;top:0;pointer-events:none';
const sh=host.attachShadow({mode:'closed'});
sh.innerHTML='<style>button{pointer-events:auto;display:flex;align-items:center;gap:7px;padding:7px 14px 7px 11px;border:1px solid rgba(255,255,255,.28);border-radius:999px;font:600 13px system-ui,"Segoe UI",sans-serif;color:#fff;background:rgba(20,22,30,.62);backdrop-filter:blur(14px) saturate(1.6);-webkit-backdrop-filter:blur(14px) saturate(1.6);box-shadow:0 6px 20px rgba(0,0,0,.35);cursor:pointer;opacity:0;transform:translate(-50%,-140%);transition:opacity .18s,transform .22s cubic-bezier(.2,.9,.3,1.3),background .15s;position:absolute;left:0;top:0;white-space:nowrap}button.on{opacity:1;transform:translate(-50%,0)}button:hover{background:linear-gradient(135deg,rgba(43,181,181,.9),rgba(138,92,246,.9) 60%,rgba(240,138,75,.9))}svg{width:16px;height:16px}</style><button type="button" title="'+tip+'"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="16" rx="3"/><rect x="12" y="11" width="8" height="7" rx="1.5" fill="currentColor"/></svg>'+label+'</button>';
btn=sh.querySelector('button');
btn.addEventListener('mousedown',e=>{e.stopPropagation();e.preventDefault();},true);
btn.addEventListener('click',e=>{e.stopPropagation();e.preventDefault();const v=cur;hide();if(v)enter(v);},true);}
function mount(){if(!host)build();const p=document.fullscreenElement||document.body||document.documentElement;if(host.parentNode!==p)p.appendChild(host);}
function ok(v){if(v.disablePictureInPicture||v.readyState<1)return false;const r=v.getBoundingClientRect();
return r.width>=200&&r.height>=110&&getComputedStyle(v).visibility!=='hidden';}
function under(x,y){for(const v of document.querySelectorAll('video')){const r=v.getBoundingClientRect();
if(x>=r.left&&x<=r.right&&y>=r.top&&y<=r.bottom&&ok(v))return v;}return null;}
function place(v){const r=v.getBoundingClientRect();btn.style.left=(r.left+r.width/2)+'px';btn.style.top=(Math.max(r.top,0)+12)+'px';}
function show(v){mount();cur=v;place(v);btn.classList.add('on');clearTimeout(hideT);hideT=setTimeout(hide,2500);}
function hide(){clearTimeout(hideT);cur=null;if(btn)btn.classList.remove('on');}
function tick(){raf=0;if(document.pictureInPictureElement)return hide();
if(host&&host.matches(':hover')){clearTimeout(hideT);return;}
const v=under(mx,my);if(v)show(v);else if(cur)hide();}
document.addEventListener('mousemove',e=>{mx=e.clientX;my=e.clientY;if(!raf)raf=requestAnimationFrame(tick);},{capture:true,passive:true});
document.addEventListener('mouseleave',()=>{if(!(host&&host.matches(':hover')))hide();});
document.addEventListener('scroll',()=>{if(cur)place(cur);},{capture:true,passive:true});
document.addEventListener('fullscreenchange',()=>{hide();});
async function enter(v){try{await v.requestPictureInPicture();}catch(e){console.warn('[PopBro] mini player:',e);return;}
v.addEventListener('leavepictureinpicture',()=>{
if(!v.ended){const p=v.play();if(p&&p.catch)p.catch(()=>{});}
try{top.location.href='https://popbro.invalid__R__';}catch(e){}
},{once:true});}
})();"#;

/// The script with the marker path filled in.
pub fn script() -> String {
    PIP_JS.replace("__R__", RESTORE_PATH)
}
