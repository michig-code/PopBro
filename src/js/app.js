// PopBro UI logic (Phase 1: look + window controls + demo tabs).
const TAURI = window.__TAURI__;
if (!TAURI) document.documentElement.classList.add('preview');

/* ---------- Window controls (custom topbar) ---------- */
function setupWindowControls() {
  const maxIcon = document.querySelector('#win-max span');
  if (!TAURI) return;
  const win = TAURI.window.getCurrentWindow();
  const syncMax = async () => {
    const maxed = await win.isMaximized();
    maxIcon.dataset.icon = maxed ? 'restore' : 'max';
    maxIcon.innerHTML = popbroIcon(maxIcon.dataset.icon);
    document.documentElement.classList.toggle('maximized', maxed);
  };
  document.getElementById('win-min').onclick = () => win.minimize();
  document.getElementById('win-max').onclick = async () => { await win.toggleMaximize(); syncMax(); };
  document.getElementById('win-close').onclick = () => win.close();
  win.onResized(syncMax);
  syncMax();
}

/* ---------- Native bridge (no-op in browser preview) ---------- */
const invoke = (cmd, args) => (TAURI ? TAURI.core.invoke(cmd, args).catch((e) => console.warn(cmd, e)) : Promise.resolve());

/* ---------- Tabs (real webviews via Rust commands) ---------- */
let tabs = [];
let activeId = null;
let nextId = 1;
let pickerOpen = false;

const $url = document.getElementById('url');
const $viewport = document.getElementById('viewport');

function hostOf(url) {
  try { return new URL(url).host; } catch { return ''; }
}

function normalizeInput(raw) {
  const s = raw.trim();
  if (!s) return '';
  if (/^https?:\/\//i.test(s)) return s;
  if (!/\s/.test(s) && /\./.test(s)) return 'https://' + s;
  if (!/\s/.test(s) && /^localhost(:\d+)?(\/|$)/i.test(s)) return 'http://' + s;
  return 'https://duckduckgo.com/?q=' + encodeURIComponent(s);
}

function getTab(id) { return tabs.find((t) => t.id === id); }

function setFavicon(el, t) {
  const fav = el.querySelector('.favicon');
  const host = hostOf(t.url);
  if (!host) {
    if (fav.dataset.host) { fav.dataset.host = ''; fav.dataset.icon = 'globe'; fav.innerHTML = ''; hydrateIcons(el); }
    return;
  }
  if (fav.dataset.host === host) return;
  fav.dataset.host = host;
  const img = new Image();
  img.alt = '';
  img.src = `https://icons.duckduckgo.com/ip3/${host}.ico`;
  img.onerror = () => { fav.dataset.host = ''; fav.innerHTML = popbroIcon('globe'); };
  fav.innerHTML = '';
  fav.appendChild(img);
}

function renderTabs() {
  const box = document.getElementById('tabs');
  const existing = new Map([...box.children].map((el) => [Number(el.dataset.id), el]));
  tabs.forEach((t) => {
    let el = existing.get(t.id);
    if (!el) {
      el = document.createElement('div');
      el.className = 'tab';
      el.dataset.id = t.id;
      el.innerHTML = `<span class="favicon" data-icon="globe"></span><span class="title"></span>
        <button class="tab-close" title="Tab schließen"><span data-icon="close"></span></button>`;
      hydrateIcons(el);
      el.addEventListener('click', (e) => {
        if (e.target.closest('.tab-close')) closeTab(t.id);
        else activateTab(t.id);
      });
      el.addEventListener('auxclick', (e) => { if (e.button === 1) closeTab(t.id); });
      box.appendChild(el);
    }
    el.querySelector('.title').textContent = t.title;
    el.classList.toggle('active', t.id === activeId);
    el.classList.toggle('loading', !!t.loading);
    setFavicon(el, t);
    existing.delete(t.id);
  });
  existing.forEach((el) => {
    el.classList.add('closing');
    el.addEventListener('animationend', () => el.remove(), { once: true });
  });
  document.getElementById('tile-tabs').textContent = tabs.length;
}

function syncChrome() {
  const t = getTab(activeId);
  if (!t) return;
  if (document.activeElement !== $url) $url.value = t.url;
  document.getElementById('island-host').textContent = hostOf(t.url) || 'Neuer Tab';
  document.getElementById('btn-reload').classList.toggle('loading', !!t.loading);
  $viewport.classList.toggle('has-page', !!t.url);
}

function showActiveNative() {
  const t = getTab(activeId);
  if (!t || !t.url || pickerOpen) invoke('tab_hide_all');
  else invoke('tab_show', { id: t.id });
}

function newTab(url = '') {
  const tab = { id: nextId++, url: '', title: 'Neuer Tab', loading: false };
  tabs.push(tab);
  activeId = tab.id;
  if (url) { tab.url = url; tab.title = hostOf(url) || url; tab.loading = true; }
  invoke('tab_create', { id: tab.id, url });
  activateTab(tab.id);
}

function activateTab(id) {
  activeId = id;
  syncChrome();
  renderTabs();
  showActiveNative();
}

function closeTab(id) {
  const i = tabs.findIndex((t) => t.id === id);
  if (i < 0) return;
  tabs.splice(i, 1);
  invoke('tab_close', { id });
  if (!tabs.length) return newTab();
  if (activeId === id) activateTab(tabs[Math.min(i, tabs.length - 1)].id);
  else renderTabs();
}

function navigate(raw) {
  const url = normalizeInput(raw);
  const t = getTab(activeId);
  if (!url || !t) return;
  t.url = url;
  t.title = hostOf(url) || url;
  t.loading = true;
  invoke('tab_navigate', { id: t.id, url });
  syncChrome();
  renderTabs();
  showActiveNative();
}

/* ---------- Viewport sync ---------- */
function syncViewport() {
  const r = $viewport.getBoundingClientRect();
  invoke('set_viewport', { x: r.x, y: r.y, width: r.width, height: r.height });
}

/* ---------- Native events ---------- */
function listenNative() {
  if (!TAURI) return;
  const { listen } = TAURI.event;
  listen('tab-url', ({ payload: { id, url } }) => {
    const t = getTab(id);
    if (!t) return;
    t.url = url;
    if (!t.titled) t.title = hostOf(url) || t.title;
    if (id === activeId) syncChrome();
    renderTabs();
  });
  listen('tab-title', ({ payload: { id, title } }) => {
    const t = getTab(id);
    if (!t || !title) return;
    t.title = title;
    t.titled = true;
    renderTabs();
  });
  listen('tab-loading', ({ payload: { id, loading } }) => {
    const t = getTab(id);
    if (!t) return;
    t.loading = loading;
    if (id === activeId) syncChrome();
    renderTabs();
  });
  listen('tab-open-request', ({ payload: { url } }) => newTab(url));
}

/* ---------- Theme picker: native webview would cover it ---------- */
function watchPicker() {
  const picker = document.getElementById('theme-picker');
  const update = () => {
    const open = !picker.hidden;
    if (open === pickerOpen) return;
    pickerOpen = open;
    showActiveNative();
  };
  new MutationObserver(update).observe(picker, { attributes: true, attributeFilter: ['hidden', 'class', 'style'] });
}

/* ---------- Clocks ---------- */
function tick() {
  const now = new Date();
  const time = now.toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
  document.getElementById('start-clock').textContent = time;
  document.getElementById('island-clock').textContent =
    `${time} · PopBro schützt deine Privatsphäre`;
  document.getElementById('start-date').textContent = now.toLocaleDateString('de-DE', {
    weekday: 'long', day: 'numeric', month: 'long',
  });
}

/* ---------- Boot ---------- */
hydrateIcons();
buildThemePicker();
setupWindowControls();
listenNative();
watchPicker();
new ResizeObserver(syncViewport).observe($viewport);
syncViewport();

document.getElementById('btn-newtab').onclick = () => newTab();
document.getElementById('btn-back').onclick = () => invoke('tab_back', { id: activeId });
document.getElementById('btn-forward').onclick = () => invoke('tab_forward', { id: activeId });
const reload = () => { const t = getTab(activeId); if (t && t.url) invoke('tab_reload', { id: t.id }); };
document.getElementById('btn-reload').onclick = reload;
$url.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') { navigate($url.value); $url.blur(); }
  if (e.key === 'Escape') { syncChrome(); $url.blur(); }
});
$url.addEventListener('focus', () => $url.select());
document.querySelector('.start-search input').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') { navigate(e.target.value); e.target.value = ''; }
});
document.addEventListener('keydown', (e) => {
  const k = e.key.toLowerCase();
  if (e.ctrlKey && k === 't') { e.preventDefault(); newTab(); }
  else if (e.ctrlKey && k === 'w') { e.preventDefault(); closeTab(activeId); }
  else if (e.ctrlKey && k === 'l') { e.preventDefault(); $url.focus(); $url.select(); }
  else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); invoke('tab_back', { id: activeId }); }
  else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); invoke('tab_forward', { id: activeId }); }
  else if (e.key === 'F5' || (e.ctrlKey && k === 'r')) { e.preventDefault(); reload(); }
});
newTab();
tick();
setInterval(tick, 10_000);
