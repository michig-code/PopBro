// PopBro UI logic: window controls, tabs, lock screen (vault), bookmarks, menu.
const TAURI = window.__TAURI__;
if (!TAURI) document.documentElement.classList.add('preview');

/* Which window am I? "ui" = normal window, "pui-<n>" = private window. */
const PB_LABEL = (() => {
  try { return window.__TAURI_INTERNALS__.metadata.currentWebview.label || 'ui'; } catch { return 'ui'; }
})();
const IS_PRIVATE = /^pui-/.test(PB_LABEL) || new URLSearchParams(location.search).get('private') === '1';
if (IS_PRIVATE) document.documentElement.classList.add('private');

/* Native events of *this* window only. A plain listen() would also receive
   events the backend sends to the other windows' UI webviews. */
function onNative(event, handler) {
  return TAURI.event.listen(event, handler, { target: PB_LABEL });
}

/* ---------- Window controls (custom topbar) ---------- */
function setupWindowControls() {
  const maxIcon = document.querySelector('#win-max span');
  if (!TAURI) return;
  const inv = (cmd) => TAURI.core.invoke(cmd).catch((e) => reportError(cmd, e));
  const syncMax = async () => {
    const maxed = await TAURI.core.invoke('win_is_maximized').catch(() => false);
    maxIcon.dataset.icon = maxed ? 'restore' : 'max';
    maxIcon.innerHTML = popbroIcon(maxIcon.dataset.icon);
    document.documentElement.classList.toggle('maximized', !!maxed);
  };
  const bind = (id, fn) => { const el = document.getElementById(id); if (el) el.onclick = (e) => { e.stopPropagation(); fn(); }; };
  bind('win-min', () => inv('win_minimize'));
  bind('win-max', async () => { await inv('win_toggle_maximize'); syncMax(); });
  bind('win-close', () => inv('win_close'));
  bind('lock-min', () => inv('win_minimize'));
  bind('lock-close', () => inv('win_close'));
  // Window dragging: any element marked as drag region (but not its buttons/inputs).
  document.addEventListener('mousedown', (e) => {
    if (e.button !== 0) return;
    const region = e.target.closest('[data-tauri-drag-region]');
    if (!region || e.target.closest('button, input, a, select, textarea, [role="button"], .dynamic-island, .tab')) return;
    if (e.detail === 2) { inv('win_toggle_maximize').then(syncMax); return; }
    inv('win_start_drag');
  });
  window.addEventListener('resize', () => { clearTimeout(syncMax.t); syncMax.t = setTimeout(syncMax, 150); });
  syncMax();
}

/* ---------- Visible errors (so problems on a real PC can be reported) ---------- */
function reportError(what, err) {
  console.error(what, err);
  let box = document.getElementById('pb-errors');
  if (!box) {
    box = document.createElement('div');
    box.id = 'pb-errors';
    box.style.cssText = 'position:fixed;left:50%;bottom:18px;transform:translateX(-50%);z-index:9999;display:grid;gap:6px;max-width:min(640px,90vw);pointer-events:none';
    document.body.appendChild(box);
  }
  const el = document.createElement('div');
  el.style.cssText = 'pointer-events:auto;padding:10px 14px;border-radius:14px;background:rgba(40,10,14,.92);color:#ffd9dc;border:1px solid rgba(229,72,77,.5);font-size:12px;box-shadow:0 10px 30px -10px #000;user-select:text';
  el.textContent = `⚠ ${what}: ${err && err.message ? err.message : err}`;
  box.appendChild(el);
  setTimeout(() => el.remove(), 9000);
}
window.addEventListener('error', (e) => reportError('JS', e.message));
window.addEventListener('unhandledrejection', (e) => reportError('JS', e.reason));
/* F12 / Ctrl+Shift+I: PopBro DevTools (js/devtools.js); Ctrl+Shift+Alt+I: the UI's own WebView2 tools. */
document.addEventListener('keydown', (e) => {
  if (e.key === 'F11') { e.preventDefault(); if (!e.repeat) setAppFullscreen(!appFs); }
  // Esc leaves fullscreen unless it is closing a popover first
  else if (e.key === 'Escape' && appFs && !pickerOpen) setAppFullscreen(false);
});

/* ---------- Fullscreen ----------
   App fullscreen (F11 / menu): the window goes fullscreen and the chrome
   hides (html.fullscreen); the page view follows via set_viewport. A video's
   own fullscreen button is handled natively ("tab-fullscreen"): that page
   view covers the whole window until the video leaves fullscreen. While the
   keyboard focus is inside a page, F11 / Esc arrive as "fs-key". */
let appFs = false;
let elemFs = false;

function applyFsClass() {
  const root = document.documentElement;
  root.classList.toggle('fullscreen', appFs || elemFs);
  root.classList.toggle('elem-fs', elemFs);
  if (!appFs) root.classList.remove('fs-peek');
  // the radius changes with the class even when the size does not
  requestAnimationFrame(() => { if (typeof syncViewport === 'function') syncViewport(); });
}

function setAppFullscreen(on) {
  on = !!on;
  if (on === appFs) return;
  appFs = on;
  applyFsClass();
  if (TAURI) TAURI.core.invoke('win_set_fullscreen', { on }).catch((e) => reportError('win_set_fullscreen', e));
  if (on) fsHint();
  else { clearTimeout(fsHint.t); document.getElementById('fs-hint')?.remove(); document.documentElement.classList.remove('fs-hinting'); }
}

function fsHint() {
  let el = document.getElementById('fs-hint');
  if (!el) {
    el = document.createElement('div');
    el.id = 'fs-hint';
    el.className = 'fs-hint';
    document.body.appendChild(el);
  }
  el.textContent = tr('fs.hint');
  el.classList.remove('out');
  // the native page view covers the UI: a short band above the page holds the hint
  const root = document.documentElement;
  root.classList.add('fs-hinting');
  clearTimeout(fsHint.t);
  fsHint.t = setTimeout(() => {
    el.classList.add('out');
    setTimeout(() => { el.remove(); root.classList.remove('fs-hinting'); }, 350);
  }, 2000);
}

/* Mouse at the top edge in app fullscreen: show the chrome again (it pushes
   the page down) until the pointer goes back into the page. */
function setupFullscreenPeek() {
  const root = document.documentElement;
  let hideT = 0;
  const hideSoon = () => {
    clearTimeout(hideT);
    hideT = setTimeout(() => {
      if (pickerOpen || document.activeElement === $url) return;
      root.classList.remove('fs-peek');
    }, 700);
  };
  document.addEventListener('mousemove', (e) => {
    if (!appFs || elemFs) return;
    if (!root.classList.contains('fs-peek')) {
      if (e.clientY <= 2) { clearTimeout(hideT); root.classList.add('fs-peek'); }
      return;
    }
    const top = $viewport.getBoundingClientRect().top;
    if (e.clientY > top + 4) hideSoon(); else clearTimeout(hideT);
  });
  // the pointer moved into the native page view
  document.documentElement.addEventListener('mouseleave', () => { if (appFs && root.classList.contains('fs-peek')) hideSoon(); });
}

/* ---------- Native bridge (no-op in browser preview) ---------- */
const invoke = (cmd, args) => (TAURI ? TAURI.core.invoke(cmd, args).catch((e) => { console.warn(cmd, e); if (/^(tab_|set_layout|aiweb_|ext_|private_|guard_proceed)/.test(cmd)) reportError(cmd, e); }) : Promise.resolve());
/* Like invoke, but errors reach the caller. In preview, a small demo backend. */
const call = (cmd, args) => (TAURI ? TAURI.core.invoke(cmd, args) : demoBackend(cmd, args || {}));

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
  if (!IS_PRIVATE && /^popbro:\/\/settings\b/i.test(s)) return SETTINGS_URL;
  if (/^popbro:\/\/game\/?$/i.test(s)) return GAME_URL;
  if (!/\s/.test(s) && /\./.test(s)) return 'https://' + s;
  if (!/\s/.test(s) && /^localhost(:\d+)?(\/|$)/i.test(s)) return 'http://' + s;
  return typeof searchUrlFor === 'function' ? searchUrlFor(s) : 'https://duckduckgo.com/?q=' + encodeURIComponent(s);
}

function getTab(id) { return tabs.find((t) => t.id === id); }

function setFavicon(el, t) {
  const fav = el.querySelector('.favicon');
  // private windows never fetch favicons: the UI webview is not behind the
  // private proxy, the lookup would reveal the visited host
  if (t.url === GAME_URL) {
    if (fav.dataset.icon !== 'play') { fav.dataset.host = ''; fav.dataset.icon = 'play'; fav.innerHTML = popbroIcon('play'); }
    return;
  }
  if (isInternalUrl(t.url)) {
    if (fav.dataset.icon !== 'gear') { fav.dataset.host = ''; fav.dataset.icon = 'gear'; fav.innerHTML = popbroIcon('gear'); }
    return;
  }
  const host = IS_PRIVATE ? '' : hostOf(t.url);
  if (!host) {
    if (fav.dataset.host || fav.dataset.icon === 'gear') { fav.dataset.host = ''; fav.dataset.icon = 'globe'; fav.innerHTML = ''; hydrateIcons(el); }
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
  const existing = new Map([...box.querySelectorAll('.tab')].map((el) => [Number(el.dataset.id), el]));
  tabs.forEach((t) => {
    let el = existing.get(t.id);
    if (!el) {
      el = document.createElement('div');
      el.className = 'tab';
      el.dataset.id = t.id;
      el.innerHTML = `<span class="favicon" data-icon="globe"></span><span class="title"></span>
        <button class="tab-close" title="${tr('tab.close')}"><span data-icon="close"></span></button>`;
      hydrateIcons(el);
      el.addEventListener('click', (e) => {
        if (e.target.closest('.tab-close')) closeTab(t.id);
        else activateTab(t.id);
      });
      el.addEventListener('auxclick', (e) => { if (e.button === 1) closeTab(t.id); });
      box.appendChild(el);
    }
    el.querySelector('.title').textContent = t.title || tr('tab.new');
    el.querySelector('.tab-close').title = tr('tab.close');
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
  if (typeof splitDecorate === 'function') splitDecorate();
  if (typeof tabsAfterRender === 'function') tabsAfterRender();
  if (typeof aiSyncContext === 'function') aiSyncContext();
  if (typeof rememberSession === 'function' && tabs.length) rememberSession();
}

function syncChrome() {
  const t = getTab(activeId);
  if (!t) return;
  syncBookmarkStar();
  if (document.activeElement !== $url) $url.value = t.url;
  const internal = isInternalUrl(t.url);
  document.getElementById('island-host').textContent = internal ? tr('set.title') : hostOf(t.url) || tr('tab.new');
  document.getElementById('btn-reload').classList.toggle('loading', !!t.loading);
  $viewport.classList.toggle('has-page', !!t.url && !internal);
  if (internal !== $viewport.classList.contains('internal')) {
    $viewport.classList.toggle('internal', internal);
    if (internal) renderSettings();
  }
  syncShield();
  if (typeof siteSyncIcon === 'function') siteSyncIcon();
  if (typeof aiSyncContext === 'function') aiSyncContext();
}

function showActiveNative() {
  if (typeof aiwebSync === 'function') aiwebSync(); // AI web panels hide while popovers/animations are up
  // private window: cookie question / HTTPS interstitial hold the page back
  if (typeof privateHoldsTab === 'function' && privateHoldsTab(activeId)) { invoke('tab_hide_all'); return; }
  if (typeof splitApplyNative === 'function' && splitApplyNative()) return;
  const t = getTab(activeId);
  const held = typeof guardHoldsTab === 'function' && guardHoldsTab(activeId); // script-guard interstitial
  if (!t || !t.url || isInternalUrl(t.url) || pickerOpen || held) invoke('tab_hide_all');
  else invoke('tab_show', { id: t.id });
}

function newTab(url = '') {
  const tab = { id: nextId++, url: '', title: '', loading: false };
  tabs.push(tab);
  activeId = tab.id;
  if (isInternalUrl(url)) { tab.url = url; tab.title = tr('set.title'); tab.titled = true; }
  else if (url) { tab.url = url; tab.title = hostOf(url) || url; tab.loading = true; }
  if (!isInternalUrl(url)) invoke('tab_create', { id: tab.id, url });
  activateTab(tab.id);
}

function activateTab(id) {
  const switched = id !== activateTab.last; // newTab() sets activeId first
  activateTab.last = id;
  activeId = id;
  // a popover is open: its still image showed the old tab, take a new one
  if (switched && holeEls.length) { const els = holeEls; holeEls = []; pageSnapHide(); setPageHoles(els); }
  if (switched) { const q = document.querySelector('#start form input, .start-search input'); if (q) q.value = ''; }
  if (typeof perfOnActivate === 'function') perfOnActivate(id);
  if (typeof splitOnActivate === 'function') splitOnActivate(id);
  syncChrome();
  renderTabs();
  showActiveNative();
}

function closeTab(id) {
  const i = tabs.findIndex((t) => t.id === id);
  if (i < 0) return;
  const [gone] = tabs.splice(i, 1);
  if (typeof tgRememberClosed === 'function') tgRememberClosed(gone);
  invoke('tab_close', { id });
  const partner = typeof splitOnClose === 'function' ? splitOnClose(id) : null;
  if (!tabs.length) return newTab();
  if (activeId === id) activateTab(partner != null ? partner : tabs[Math.min(i, tabs.length - 1)].id);
  else renderTabs();
}

function navigate(raw) {
  const url = normalizeInput(raw);
  const t = getTab(activeId);
  if (!url || !t) return;
  t.url = url;
  if (isInternalUrl(url)) { t.title = tr('set.title'); t.titled = true; t.loading = false; }
  else { t.title = hostOf(url) || url; t.titled = false; t.loading = true; invoke('tab_navigate', { id: t.id, url }); }
  syncChrome();
  renderTabs();
  showActiveNative();
}

/* ---------- Viewport sync ---------- */
function syncViewport() {
  const r = $viewport.getBoundingClientRect();
  // the native page view gets the same rounded corners as the glass frame
  const radius = parseFloat(getComputedStyle($viewport).borderTopLeftRadius) || 0;
  invoke('set_viewport', { x: r.x, y: r.y, width: r.width, height: r.height, radius });
  if (typeof splitRelayout === 'function') splitRelayout();
}

/* ---------- Native events ---------- */
function listenNative() {
  if (!TAURI) return;
  const listen = onNative;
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
    if (!t.loading && typeof recordHistory === 'function') recordHistory(t);
  });
  listen('tab-loading', ({ payload: { id, loading } }) => {
    const t = getTab(id);
    if (!t) return;
    const finished = t.loading && !loading;
    t.loading = loading;
    if (finished && typeof recordHistory === 'function') recordHistory(t);
    if (id === activeId) syncChrome();
    renderTabs();
  });
  listen('tab-blocked', ({ payload: { id, count, recent } }) => {
    const t = getTab(id);
    if (!t) return;
    t.blocked = count;
    t.recent = recent || [];
    if (id === activeId) syncShield();
  });
  listen('tab-pip-restore', ({ payload: { id } }) => { if (getTab(id) && id !== activeId) activateTab(id); });
  listen('tab-open-request', ({ payload: { url } }) => newTab(url));
  listen('tab-fullscreen', ({ payload: { on } }) => { elemFs = !!on; applyFsClass(); });
  listen('fs-key', ({ payload: { key } }) => {
    if (key === 'F11') setAppFullscreen(!appFs);
    else if (key === 'Escape' && appFs) setAppFullscreen(false);
  });
}

/* ---------- Popovers: native webviews would cover them, so hide tabs ----------
   So the page doesn't vanish behind the popover (the start page would show
   through), a still image of the tab is painted in its place meanwhile. */
const pickerSources = { main: false, private: false };
let pickerWant = false;
let pickerSeq = 0;

function pageSnapHide() {
  const snap = document.getElementById('page-snap');
  snap.hidden = true;
  snap.removeAttribute('src');
}

async function setPickerOpen(open, allowSnap = true) {
  if (isLocked()) pageSnapHide(); // never leave page content on screen while locked
  if (open === pickerWant) return;
  pickerWant = open;
  const seq = ++pickerSeq;
  const snap = document.getElementById('page-snap');
  if (open) {
    const t = getTab(activeId);
    const blocked = (typeof split !== 'undefined' && split && split.active)
      || (typeof privateHoldsTab === 'function' && privateHoldsTab(activeId))
      || (typeof guardHoldsTab === 'function' && guardHoldsTab(activeId));
    if (allowSnap && t && t.url && !blocked) {
      const url = await invoke('tab_snapshot', { id: t.id });
      if (seq !== pickerSeq) return; // closed again meanwhile
      if (url && !isLocked()) {
        // Decode and paint the still image BEFORE the native view goes away,
        // otherwise the start page flashes for a frame.
        snap.src = url;
        try { await snap.decode(); } catch { /* show anyway */ }
        if (seq !== pickerSeq) return;
        snap.hidden = false;
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        // rAF only means "frame committed"; WebView2 presents it to the screen
        // a little later. Hiding the native view right away let the start page
        // flash for a frame on Windows, so give the compositor a moment.
        await new Promise((r) => setTimeout(r, 70));
        if (seq !== pickerSeq) return;
      }
    }
  }
  pickerOpen = open;
  showActiveNative();
  // native view needs a moment to repaint before the picture goes away
  if (!open) setTimeout(() => { if (seq === pickerSeq) pageSnapHide(); }, 150);
}

/* Popovers over a web page: instead of hiding the page (which froze videos),
   their shapes are cut out of the native view; a still image of the page
   lies under them so their glass still blurs page content. */
let holeEls = [];
let holeTimers = [];
let holeSnapSeq = 0;

function sendPageHoles() {
  const holes = holeEls.filter((e) => !e.hidden).map((e) => {
    if (e.id === 'island') return islandHole(e);
    const r = e.getBoundingClientRect();
    const rad = parseFloat(getComputedStyle(e).borderTopLeftRadius) || 0;
    return [r.x - 1, r.y - 1, r.width + 2, r.height + 2, rad];
  }).filter((h) => h[2] > 4 && h[3] > 4);
  window.pbHolesSent = invoke('set_page_holes', { holes });
}

/* The island's hole follows its growth one step AHEAD: the size is predicted
   ~45 ms into the spring animation (same curve as the CSS), so no frame of the
   island lands under the page and no empty ring shows around it. */
const ISL_MS = 450;
function islBezier(x) { // cubic-bezier(0.32, 1.4, 0.4, 1)
  const c = (t, a, b) => 3 * (1 - t) * (1 - t) * t * a + 3 * (1 - t) * t * t * b + t * t * t;
  let lo = 0, hi = 1, t = x;
  for (let i = 0; i < 20; i++) { t = (lo + hi) / 2; if (c(t, 0.32, 0.4) < x) lo = t; else hi = t; }
  return c(t, 1.4, 1);
}
function islandHole(e) {
  const r = e.getBoundingClientRect();
  let w = r.width, h = r.height;
  const a = window.pbIslandAnim;
  if (a && e.classList.contains('grow')) {
    const p = islBezier(Math.min(1, (performance.now() - a.t + 45) / ISL_MS));
    w = Math.max(w, a.w0 + (a.w1 - a.w0) * p);
    h = Math.max(h, a.h0 + (a.h1 - a.h0) * p);
  }
  const cx = r.x + r.width / 2;
  const rad = parseFloat(getComputedStyle(e).borderBottomLeftRadius) || 18;
  return [cx - w / 2 - 1, r.y - 1, w + 2, h + 2, rad];
}

/* while the island animates, send its hole every frame */
function islandHoleLoop() {
  const end = performance.now() + ISL_MS + 80;
  const step = () => { if (holeEls.length) sendPageHoles(); if (performance.now() < end) requestAnimationFrame(step); };
  requestAnimationFrame(step);
}

async function setPageHoles(els) {
  const was = holeEls.length > 0;
  holeEls = els;
  holeTimers.forEach(clearTimeout);
  sendPageHoles();
  // popovers animate in / the island grows: measure again when settled
  holeTimers = [120, 300].map((ms) => setTimeout(sendPageHoles, ms));
  const seq = ++holeSnapSeq;
  if (!els.length) { if (was && !pickerOpen) pageSnapHide(); return; }
  if (was) return;
  const t = getTab(activeId);
  if (!t || !t.url || isInternalUrl(t.url) || isLocked()) return;
  const url = await invoke('tab_snapshot', { id: t.id });
  if (seq !== holeSnapSeq || !url || isLocked()) return;
  const snap = document.getElementById('page-snap');
  snap.src = url;
  snap.hidden = false;
}

function watchPicker() {
  const menu = document.getElementById('menu');
  const shield = document.getElementById('shield-pop');
  const extPop = document.getElementById('ext-pop');
  const omniPop = document.getElementById('omni'); // suggestions: the page shows as a still image meanwhile
  const sitePop = document.getElementById('site-pop'); // lock icon: site info
  const permPop = document.getElementById('perm-pop'); // permission prompt
  const island = document.getElementById('island'); // expanded island reaches over the page
  const extra = [...document.querySelectorAll('.menu-pop[data-covers-page]')]; // tab group editor, performance panel
  const update = () => {
    const open = [menu, shield, extPop, omniPop, sitePop, permPop, ...extra].filter((p) => !p.hidden);
    if (island.classList.contains('open') || island.classList.contains('activity')) open.push(island);
    const hold = isLocked() || isAssembling();
    // Lock screen / start animation: the page goes away completely.
    pickerSources.main = hold;
    setPickerOpen(pickerSources.main || pickerSources.private, false);
    // Popovers: cut them out of the live page (videos keep playing).
    setPageHoles(hold ? [] : open);
  };
  const opts = { attributes: true, attributeFilter: ['hidden', 'class', 'style'] };
  new MutationObserver(update).observe(menu, opts);
  new MutationObserver(update).observe(shield, opts);
  new MutationObserver(update).observe(extPop, opts);
  new MutationObserver(update).observe(omniPop, opts);
  new MutationObserver(update).observe(sitePop, opts);
  new MutationObserver(update).observe(permPop, opts);
  extra.forEach((p) => new MutationObserver(update).observe(p, opts));
  new MutationObserver(update).observe(island, { attributes: true, attributeFilter: ['class'] });
  new MutationObserver(update).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
}

/* ---------- Clocks ---------- */
function tick() {
  const now = new Date();
  const locale = currentLocale();
  const fmt = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' });
  const time = fmt.format(now);
  // big start clock: AM/PM marker (12-hour locales) drawn small
  const clock = document.getElementById('start-clock');
  clock.replaceChildren();
  fmt.formatToParts(now).forEach((p) => {
    if (p.type === 'dayPeriod') {
      const s = document.createElement('small');
      s.className = 'day-period';
      s.textContent = p.value;
      clock.append(s);
    } else if (!(p.type === 'literal' && !p.value.trim())) clock.append(p.value);
  });
  document.getElementById('island-clock').textContent = tr('island.clock', { time });
  document.getElementById('start-date').textContent = now.toLocaleDateString(locale, {
    weekday: 'long', day: 'numeric', month: 'long',
  });
}

/* ---------- Demo backend (browser preview only, no real crypto) ---------- */
const params = new URLSearchParams(location.search);
const demo = { initialized: params.get('lock') !== 'setup', unlocked: false, bookmarks: [
  { title: 'Google Maps', url: 'https://www.google.com/maps', added: 1700000300 }, { title: 'GitHub · PopBro', url: 'https://github.com/michig-code/popbro', added: 1700000200 },
  { title: 'Gmail', url: 'https://mail.google.com/', added: 1700000100 }], shield: true, prefs: {}, pin: params.get('pin') };
const DEMO_NOW = Math.floor(Date.now() / 1000);
const DEMO_HISTORY = [
  ['https://www.google.com/', 'Google', 200], ['https://news.google.com/', 'Google News', 2500], ['https://www.golem.de/', 'Golem.de: IT-News für Profis', 9000],
  ['https://github.com/michig-code/popbro', 'PopBro · GitHub', 300], ['https://www.youtube.com/', 'YouTube', 1800],
  ['https://de.wikipedia.org/wiki/Pop!_OS', 'Pop!_OS – Wikipedia', 4000], ['https://system76.com/cosmic', 'COSMIC Desktop', 7200],
  ['https://tauri.app/start/', 'What is Tauri? | Tauri', 90000], ['https://developer.mozilla.org/de/', 'MDN Web Docs', 95000],
  ['https://www.reddit.com/r/pop_os/', 'r/pop_os', 180000],
].map(([url, title, ago]) => ({ url, title, last: DEMO_NOW - ago, visits: 3 }));
const DEMO_LOGINS = [
  { origin: 'https://github.com', username: 'michig-code', password: 'demo-passwort-1', added: DEMO_NOW, source: 'chrome' },
  { origin: 'https://www.reddit.com', username: 'michi', password: 'demo-passwort-2', added: DEMO_NOW, source: 'edge' },
  { origin: 'https://accounts.google.com', username: 'michi@example.com', password: 'demo-passwort-3', added: DEMO_NOW, source: 'csv' },
];
const DEMO_SOURCES = [
  { browser: 'chrome', name: 'Google Chrome', profile: 'Default', profile_name: 'Michi', path: 'x', bookmarks: true, history: true, passwords: true, passwords_direct: true, cookies: true },
  { browser: 'edge', name: 'Microsoft Edge', profile: 'Default', profile_name: 'Profil 1', path: 'y', bookmarks: true, history: true, passwords: true, passwords_direct: true, cookies: true },
  { browser: 'firefox', name: 'Mozilla Firefox', profile: 'abc.default-release', profile_name: 'default-release', path: 'z', bookmarks: true, history: true, passwords: true, passwords_direct: false, cookies: true },
  { browser: 'operagx', name: 'Opera GX', profile: 'Opera GX Stable', profile_name: 'Opera GX', path: 'g', bookmarks: true, history: true, passwords: true, passwords_direct: true, cookies: true },
];
function demoBackend(cmd, a) {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  switch (cmd) {
    case 'vault_status': return Promise.resolve({ initialized: demo.initialized, unlocked: demo.unlocked });
    case 'vault_setup':
    case 'vault_unlock': return wait(900).then(() => { demo.initialized = demo.unlocked = true; });
    case 'vault_setup_pin': return wait(900).then(() => { demo.initialized = demo.unlocked = true; demo.pin = a.pin; return 'A1B2-C3D4-E5F6-0718-293A-4B5C-6D7E-8F90'; });
    case 'vault_lock': return wait(700).then(() => { demo.unlocked = false; });
    case 'vault_change_password': return wait(900);
    case 'vault_pin_status': return Promise.resolve({ enabled: !!demo.pin, digits: demo.pin ? demo.pin.length : 0, supported: true });
    case 'vault_pin_set': return wait(700).then(() => { demo.pin = a.pin; });
    case 'vault_pin_remove': demo.pin = null; return Promise.resolve();
    case 'vault_unlock_pin': return wait(700).then(() => { if (a.pin !== demo.pin) throw 'Falsche PIN (4)'; demo.unlocked = true; });
    case 'bookmark_add':
      if (!demo.bookmarks.some((b) => b.url === a.url)) demo.bookmarks.push({ title: a.title, url: a.url, added: Date.now() / 1000 | 0 });
      return Promise.resolve();
    case 'bookmark_remove': demo.bookmarks = demo.bookmarks.filter((b) => b.url !== a.url); return Promise.resolve();
    case 'bookmark_is': return Promise.resolve(demo.bookmarks.some((b) => b.url === a.url));
    case 'settings_get': return Promise.resolve({ ...demo.prefs });
    case 'settings_set': Object.entries(a.patch).forEach(([k, v]) => { if (v === '' || v == null) delete demo.prefs[k]; else demo.prefs[k] = v; }); return wait(80).then(() => ({ ...demo.prefs }));
    case 'settings_default_download_dir': return Promise.resolve('C:\\Users\\Michi\\Downloads');
    case 'history_list': {
      const q = (a.query || '').toLowerCase();
      const items = DEMO_HISTORY.filter((h) => !q || (h.url + h.title).toLowerCase().includes(q));
      return Promise.resolve({ items: items.slice(a.offset, a.offset + a.limit), total: items.length });
    }
    case 'bookmarks_list': return Promise.resolve(demo.bookmarks.length ? demo.bookmarks.slice() : [
      { title: 'PopBro auf GitHub', url: 'https://github.com/michig-code/popbro', added: DEMO_NOW },
      { title: 'Pop!_OS', url: 'https://pop.system76.com/', added: DEMO_NOW },
      { title: 'YouTube', url: 'https://www.youtube.com/', added: DEMO_NOW },
    ]);
    case 'logins_list': return Promise.resolve(DEMO_LOGINS.filter((l) => !a.query || l.origin.includes(a.query)));
    case 'import_detect': return wait(300).then(() => DEMO_SOURCES);
    case 'import_run': return wait(1200).then(() => ({ bookmarks: a.bookmarks ? 48 : 0, history: a.history ? 2311 : 0, passwords: a.passwords ? 37 : 0, passwords_skipped: 0, cookies: a.cookies ? 1834 : 0, cookies_skipped: a.cookies ? 12 : 0, errors: [] }));
    case 'omni_suggest': return wait(180).then(() => (typeof omniDemoSuggest === 'function' ? omniDemoSuggest(a.q) : []));
    case 'blocker_status': return Promise.resolve({ enabled: demo.shield, total_blocked: 1284 });
    case 'blocker_set_enabled': demo.shield = a.enabled; return Promise.resolve();
    case 'site_info': case 'site_perm_set': case 'site_reset': case 'site_clear_data': case 'permission_answer': return siteDemo(cmd, a);
    default: return Promise.resolve();
  }
}

/* ---------- Vault: lock screen ---------- */
const $ = (sel) => document.querySelector(sel);
const $lock = $('#lock-card');
const $pw = $('#lock-pw');
const $pw2 = $('#lock-pw2');
const $lockErr = $('#lock-error');
const $lockBtn = $('#lock-btn');
let lockMode = 'unlock';
/* PIN unlock (vault_pin_*): set up in Settings → Privacy */
let pinInfo = { enabled: false, digits: 0 };
let pinMode = false;

const LOCK_TEXT = {
  unlock: { title: 'lock.title', sub: 'lock.sub', btn: 'lock.btn', busy: 'lock.busyUnlock' },
  setup: { title: 'lock.setupTitle', sub: 'lock.setupSub', btn: 'lock.setupBtn', busy: 'lock.busyEnc' },
};

function isLocked() { return document.documentElement.classList.contains('locked'); }
/* Start-up animation running (onboarding.js): native tab views stay hidden meanwhile */
function isAssembling() { return document.documentElement.classList.contains('assembling'); }

function showLock(mode, busyText = tr('lock.busyEnc')) {
  document.documentElement.classList.add('locked');
  if (typeof resetLockBubbles === 'function') resetLockBubbles();
  closeMenu();
  if (mode === 'busy') {
    $('#lock-title').textContent = tr('lock.lockingTitle');
    $('#lock-sub').textContent = tr('lock.lockingSub');
    $('#lock-busy-text').textContent = busyText;
  } else {
    lockMode = mode;
    const k = LOCK_TEXT[mode];
    $('#lock-title').textContent = tr(k.title);
    $('#lock-sub').textContent = tr(k.sub);
    $('#lock-btn-text').textContent = tr(k.btn);
    $pw.placeholder = tr(mode === 'setup' ? 'lock.pwNew' : 'lock.pw');
    $pw.value = $pw2.value = '';
    $lockErr.textContent = '';
    updateMeter();
    setPinMode(false);
    if (mode === 'unlock') refreshPinInfo(true);
    setTimeout(() => $pw.focus(), 60);
  }
  $lock.dataset.mode = mode;
  $lock.classList.remove('pending');
}

function hideLock() {
  document.documentElement.classList.remove('locked');
  $pw.value = $pw2.value = '';
  $pw.blur();
}

function shake(el) {
  el.classList.remove('shake');
  void el.offsetWidth; // restart animation
  el.classList.add('shake');
}

function lockError(msg) {
  $lockErr.textContent = msg;
  shake($lock);
  $pw.focus();
  $pw.select();
}

function setLockBusy(on) {
  $lockBtn.classList.toggle('busy', on);
  $lockBtn.disabled = on;
  $pw.disabled = $pw2.disabled = on;
  $('#lock-btn-text').textContent = tr(on ? LOCK_TEXT[lockMode].busy : LOCK_TEXT[lockMode].btn);
}

function strength(pw) {
  if (!pw) return 0;
  let s = Math.min(pw.length, 16) / 16 * 2;
  s += [/[a-z]/, /[A-Z]/, /\d/, /[^A-Za-z0-9]/].filter((r) => r.test(pw)).length * 0.5;
  return Math.min(4, Math.round(s));
}

/* Shared by the lock card and the onboarding password step */
function paintMeter(meter, label, pw) {
  const lvl = strength(pw);
  const colors = ['var(--danger)', 'var(--danger)', 'var(--accent-2)', 'var(--accent)', 'var(--ok)'];
  meter.style.setProperty('--strength', `${pw ? Math.max(8, lvl * 25) : 0}%`);
  meter.style.setProperty('--meter', colors[lvl]);
  label.textContent = pw ? tr(`strength.${lvl}`) : '';
}

function updateMeter() {
  paintMeter($('#lock-meter'), $('#lock-meter-text'), $pw.value);
}

async function refreshPinInfo(usePin) {
  if (IS_PRIVATE) return;
  try { pinInfo = (await call('vault_pin_status')) || pinInfo; } catch { pinInfo = { enabled: false, digits: 0 }; }
  if (isLocked() && lockMode === 'unlock' && $lock.dataset.mode === 'unlock') setPinMode(usePin && pinInfo.enabled);
}

/* Lock screen in PIN mode: digits only, dots, unlocks once all digits are in */
function setPinMode(on) {
  pinMode = !!on && pinInfo.enabled && lockMode === 'unlock';
  $lock.classList.toggle('pin-mode', pinMode);
  $pw.value = '';
  $pw.type = 'password';
  $pw.inputMode = pinMode ? 'numeric' : 'text';
  $pw.maxLength = pinMode ? pinInfo.digits : 1024;
  $pw.placeholder = tr(pinMode ? 'pin.enter' : 'lock.pw');
  $('#lock-sub').textContent = tr(lockMode === 'setup' ? 'lock.setupSub' : pinMode ? 'pin.sub' : 'lock.sub');
  const alt = $('#lock-alt');
  alt.hidden = !(pinInfo.enabled && lockMode === 'unlock');
  alt.textContent = tr(pinMode ? 'pin.usePw' : 'pin.usePin');
  renderPinDots();
  $lockErr.textContent = '';
}

function renderPinDots() {
  const box = $('#pin-dots');
  if (!pinMode) { box.innerHTML = ''; return; }
  const n = $pw.value.length;
  box.innerHTML = Array.from({ length: pinInfo.digits }, (_, i) => `<i class="${i < n ? 'on' : ''}"></i>`).join('');
}

async function submitLock(e) {
  e.preventDefault();
  if ($lockBtn.disabled) return;
  if (pinMode) return submitPin();
  const pw = $pw.value;
  if (!pw) return lockError(tr('lock.errEmpty'));
  if (lockMode === 'setup') {
    if ([...pw].length < 8) return lockError(tr('lock.errLen'));
    if (pw !== $pw2.value) return lockError(tr('lock.errMatch'));
  }
  $lockErr.textContent = '';
  setLockBusy(true);
  try {
    await call(lockMode === 'setup' ? 'vault_setup' : 'vault_unlock', { password: pw });
    hideLock();
    startBrowsing();
    playAssemble();
  } catch (err) {
    setLockBusy(false);
    lockError(localizeError(err));
    return;
  }
  setLockBusy(false);
}

async function submitPin() {
  const pin = $pw.value;
  if (pin.length < 4) return lockError(tr('pin.errShort'));
  $lockErr.textContent = '';
  setLockBusy(true);
  try {
    await call('vault_unlock_pin', { pin });
    setLockBusy(false);
    hideLock();
    startBrowsing();
    playAssemble();
  } catch (err) {
    setLockBusy(false);
    const msg = String(err);
    if (/^PIN (gesperrt|ungültig)/.test(msg) || msg === 'PIN ist nicht eingerichtet') {
      pinInfo = { enabled: false, digits: 0 };
      setPinMode(false);
    } else {
      $pw.value = '';
      renderPinDots();
    }
    lockError(localizeError(err));
  }
}

function setupLockScreen() {
  $('#lock-form').addEventListener('submit', submitLock);
  $('#lock-alt').onclick = () => { setPinMode(!pinMode); $pw.focus(); };
  $pw.addEventListener('input', () => {
    if (!pinMode) return;
    const digits = $pw.value.replace(/\D/g, '');
    if (digits !== $pw.value) $pw.value = digits;
    renderPinDots();
    if (digits.length === pinInfo.digits) submitPin();
  });
  $pw.addEventListener('input', () => { updateMeter(); $lockErr.textContent = ''; });
  $pw2.addEventListener('input', () => { $lockErr.textContent = ''; });
  $('#lock-eye').onclick = () => {
    const show = $pw.type === 'password';
    $pw.type = $pw2.type = show ? 'text' : 'password';
    const ic = $('#lock-eye span');
    ic.dataset.icon = show ? 'eye-off' : 'eye';
    ic.innerHTML = popbroIcon(ic.dataset.icon);
    $pw.focus();
  };
  if (TAURI) {
    onNative('vault-locking', () => { if (!isLocked()) { resetTabs(); showLock('busy'); } });
    onNative('vault-locked', () => { if ($lock.dataset.mode === 'busy') showLock('unlock'); });
  }
}

function resetTabs() {
  if (typeof splitReset === 'function') splitReset();
  if (typeof tabsReset === 'function') tabsReset();
  tabs = [];
  activeId = null;
  starUrl = null;
  renderTabs();
}

function startBrowsing() {
  resetTabs();
  newTab();
  // preferences (search engine, start-up tabs) come from the unlocked vault
  if (typeof loadPrefs !== 'function') return;
  loadPrefs().then(() => {
    const urls = startupTabs();
    if (!urls.length || tabs.length !== 1 || tabs[0].url) return;
    const first = tabs[0].id;
    navigate(urls[0]);
    urls.slice(1).forEach((u) => newTab(u));
    activateTab(first);
  });
}

async function lockNow() {
  if (isLocked()) return;
  // private window: locking the vault closes every private window (this one too)
  if (IS_PRIVATE) { invoke('vault_lock'); return; }
  resetTabs();
  showLock('busy');
  try {
    await call('vault_lock');
    showLock('unlock');
  } catch (err) {
    // vault stays unlocked (nothing lost): go back to browsing, report it
    hideLock();
    startBrowsing();
    openMenu();
    $('#menu-msg').textContent = tr('menu.lockFailed', { err: localizeError(err) });
  }
}

async function initVault() {
  // Private windows only exist while the vault is open (locking closes them).
  if (IS_PRIVATE) { hideLock(); startBrowsing(); if (typeof privateIntro === 'function') privateIntro(); return; }
  if (!TAURI && params.get('lock') === 'off') { hideLock(); startBrowsing(); return; }
  if (!TAURI && params.get('onboarding') === '1') demo.initialized = false;
  try {
    // dev builds (npm run dev): separate test vault, opened without a password
    if (TAURI) await call('vault_dev_unlock').catch(() => false);
    const st = await call('vault_status');
    if (st.unlocked) { hideLock(); startBrowsing(); playAssemble(); }
    else if (!st.initialized && typeof startOnboarding === 'function') startOnboarding();
    else showLock(st.initialized ? 'unlock' : 'setup');
  } catch (err) {
    showLock('unlock');
    lockError(localizeError(err));
  }
}

/* ---------- Bookmarks (stored encrypted in store.enc) ---------- */
let starUrl = null;
const $star = $('#btn-bookmark');

async function syncBookmarkStar() {
  const t = getTab(activeId);
  const url = (t && t.url) || '';
  if (url === starUrl) return;
  starUrl = url;
  if (!url) { $star.classList.remove('active'); return; }
  const is = await call('bookmark_is', { url }).catch(() => false);
  if (starUrl === url) $star.classList.toggle('active', !!is);
}

async function toggleBookmark() {
  const t = getTab(activeId);
  if (!t || !t.url) return;
  const on = $star.classList.contains('active');
  try {
    if (on) await call('bookmark_remove', { url: t.url });
    else await call('bookmark_add', { title: t.title, url: t.url });
    $star.classList.toggle('active', !on);
    $star.classList.remove('pop');
    void $star.offsetWidth;
    $star.classList.add('pop');
    if (typeof bmbarRefresh === 'function') bmbarRefresh();
  } catch (err) {
    console.warn('bookmark', err);
  }
}

async function renderBookmarks() {
  const box = $('#menu-bookmarks');
  const list = await call('bookmarks_list').catch(() => []);
  box.innerHTML = '';
  if (!list.length) {
    box.innerHTML = '';
    const empty = document.createElement('div');
    empty.className = 'menu-empty';
    empty.textContent = tr('menu.noBookmarks');
    box.append(empty);
    return;
  }
  list.slice().sort((a, b) => b.added - a.added).slice(0, 12).forEach((b) => {
    const el = document.createElement('button');
    el.className = 'menu-item';
    el.title = b.url;
    const host = hostOf(b.url);
    const img = new Image();
    img.alt = '';
    img.src = `https://icons.duckduckgo.com/ip3/${host}.ico`;
    img.onerror = () => { const s = document.createElement('span'); s.innerHTML = popbroIcon('globe'); img.replaceWith(s); };
    const title = document.createElement('span');
    title.className = 'bm-title';
    title.textContent = b.title || host;
    el.append(img, title);
    el.onclick = () => { closeMenu(); navigate(b.url); };
    box.appendChild(el);
  });
}

/* ---------- Main menu ---------- */
const $menu = $('#menu');

/* Popover under its button; in right-to-left layouts the buttons sit on the left */
function placePopover(pop, btn) {
  const r = btn.getBoundingClientRect();
  pop.style.top = `${r.bottom + 10}px`;
  if (document.documentElement.dir === 'rtl') {
    pop.style.left = `${Math.max(8, r.left - 6)}px`;
    pop.style.right = 'auto';
  } else {
    pop.style.right = `${Math.max(8, innerWidth - r.right - 6)}px`;
    pop.style.left = 'auto';
  }
}

function openMenu() {
  closeShield();
  if (typeof extClose === 'function') extClose();
  placePopover($menu, $('#btn-menu'));
  $menu.hidden = false;
  renderBookmarks();
}

function closeMenu() {
  if (!$menu || $menu.hidden) return;
  $menu.hidden = true;
  $('#menu-msg').textContent = '';
  togglePwForm(false);
  if (typeof toggleLangPanel === 'function') toggleLangPanel(false);
}

function togglePwForm(show) {
  const form = $('#pw-form');
  const open = show ?? form.hidden;
  form.hidden = !open;
  $('#menu-pw').classList.toggle('open', open);
  form.querySelectorAll('input').forEach((i) => { i.value = ''; });
  $('#pw-msg').textContent = '';
  if (open) setTimeout(() => $('#pw-old').focus(), 30);
}

async function changePassword(e) {
  e.preventDefault();
  const form = $('#pw-form');
  const msg = $('#pw-msg');
  const btn = $('#pw-submit');
  if (btn.disabled) return;
  const old = $('#pw-old').value;
  const next = $('#pw-new').value;
  const fail = (text) => { msg.className = 'menu-msg'; msg.textContent = text; shake(form); };
  if (!old) return fail(tr('pw.errOld'));
  if ([...next].length < 8) return fail(tr('pw.errLen'));
  if (next !== $('#pw-new2').value) return fail(tr('pw.errMatch'));
  msg.textContent = '';
  btn.disabled = true;
  btn.classList.add('busy');
  try {
    await call('vault_change_password', { old, new: next });
    form.querySelectorAll('input').forEach((i) => { i.value = ''; });
    msg.className = 'menu-msg ok';
    msg.textContent = tr('pw.done');
    setTimeout(() => togglePwForm(false), 1800);
  } catch (err) {
    fail(localizeError(err));
  } finally {
    btn.disabled = false;
    btn.classList.remove('busy');
  }
}

function setupMenu() {
  $('#btn-menu').addEventListener('click', (e) => {
    e.stopPropagation();
    if ($menu.hidden) openMenu(); else closeMenu();
  });
  document.addEventListener('click', (e) => {
    if (!$menu.hidden && !$menu.contains(e.target)) closeMenu();
  });
  $('#menu-lock').onclick = () => { closeMenu(); lockNow(); };
  $('#menu-private').onclick = () => { closeMenu(); openPrivateWindow(); };
  $('#menu-logs').onclick = () => { closeMenu(); invoke('open_log_folder'); };
  $('#menu-fullscreen').onclick = () => { closeMenu(); setAppFullscreen(!appFs); };
  $('#menu-settings').onclick = () => { closeMenu(); openSettings('general'); };
  $('#menu-game').onclick = () => { closeMenu(); const t = getTab(activeId); if (t && !t.url) navigate(GAME_URL); else newTab(GAME_URL); };
  $('#menu-history').onclick = () => { closeMenu(); openSettings('history'); };
  $('#menu-import').onclick = () => { closeMenu(); openSettings('import'); };
  $('#menu-bm-all').onclick = () => { closeMenu(); openSettings('bookmarks'); };
  if (IS_PRIVATE) ['#menu-settings', '#menu-history', '#menu-import', '#menu-bm-all'].forEach((s) => { $(s).hidden = true; });
  $('#menu-pw').onclick = () => togglePwForm();
  $('#pw-cancel').onclick = () => togglePwForm(false);
  $('#pw-form').addEventListener('submit', changePassword);
}

/* Ctrl+Shift+N / menu: new private window (needs the unlocked vault) */
async function openPrivateWindow() {
  if (!TAURI) { window.open(location.pathname + '?private=1&lock=off', '_blank'); return; }
  try { await TAURI.core.invoke('private_open'); } catch (err) {
    openMenu();
    $('#menu-msg').textContent = localizeError(err);
  }
}

/* ---------- Tracker shield ---------- */
const $shield = $('#shield-pop');
const DEMO_HOSTS = ['securepubads.g.doubleclick.net', 'www.google-analytics.com', 'connect.facebook.net', 'static.criteo.net', 'cdn.taboola.com', 'script.hotjar.com'];
let shieldOn = true;

function shieldData() {
  const t = getTab(activeId);
  if (!t) return { count: 0, recent: [], host: '' };
  if (!TAURI && t.url && t.blocked == null) { // preview: lively fake numbers
    t.blocked = 23 + (hostOf(t.url).length * 7) % 40;
    t.recent = DEMO_HOSTS.slice(0, 5);
  }
  return { count: t.blocked || 0, recent: t.recent || [], host: hostOf(t.url) };
}

function syncShield() {
  const { count, recent, host } = shieldData();
  const badge = $('#shield-badge');
  const shown = shieldOn && count > 0;
  const text = count > 999 ? '999+' : String(count);
  if (badge.textContent !== text && shown) { badge.classList.remove('bump'); void badge.offsetWidth; badge.classList.add('bump'); }
  badge.textContent = text;
  badge.hidden = !count;
  $('#btn-shield').classList.toggle('off', !shieldOn);
  $('#island-trackers').textContent = count;
  $('#tile-trackers').textContent = count;
  $('#island-trackers').classList.toggle('off', !shieldOn);
  $('#shield-count').textContent = count;
  $('#shield-host').textContent = host ? tr('shield.onHost', { host }) : tr('shield.openPage');
  const list = $('#shield-list');
  list.innerHTML = '';
  if (!recent.length) {
    const e = document.createElement('div');
    e.className = 'menu-empty';
    e.textContent = tr(shieldOn ? 'shield.none' : 'shield.disabled');
    list.append(e);
  }
  recent.slice(0, 5).forEach((h) => { const d = document.createElement('div'); d.textContent = h; d.title = h; list.append(d); });
  $('#shield-switch').checked = shieldOn;
  $('#shield-state').textContent = tr(shieldOn ? 'shield.on' : 'shield.off');
}

function openShield() {
  placePopover($shield, $('#btn-shield'));
  syncShield();
  $shield.hidden = false;
}

function closeShield() { if ($shield && !$shield.hidden) $shield.hidden = true; }

async function setupShield() {
  try { const s = await call('blocker_status'); if (s) shieldOn = s.enabled; } catch {}
  syncShield();
  $('#btn-shield').addEventListener('click', (e) => {
    e.stopPropagation();
    closeMenu();
    if (typeof extClose === 'function') extClose();
    if ($shield.hidden) openShield(); else closeShield();
  });
  document.addEventListener('click', (e) => {
    if (!$shield.hidden && !$shield.contains(e.target)) closeShield();
  });
  $('#shield-switch').addEventListener('change', async (e) => {
    shieldOn = e.target.checked;
    syncShield();
    try { await call('blocker_set_enabled', { enabled: shieldOn }); } catch (err) { console.warn(err); }
  });
}

/* ---------- Language: menu picker + refresh of dynamic texts ---------- */
function buildLangPicker() {
  const row = $('#menu-lang');
  const panel = $('#lang-panel');
  const list = $('#lang-list');
  const filter = $('#lang-filter');
  const render = () => {
    const q = filter.value.trim().toLowerCase();
    const cur = currentLang();
    list.replaceChildren();
    POPBRO_LANGS.filter((l) => !q || `${l.name} ${l.en} ${l.code}`.toLowerCase().includes(q)).forEach((l) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'lang-opt' + (l.code === cur ? ' selected' : '');
      b.setAttribute('role', 'option');
      b.setAttribute('aria-selected', l.code === cur);
      b.lang = l.code;
      if (l.dir) b.dir = l.dir;
      const n = document.createElement('span');
      n.textContent = l.name;
      const sub = document.createElement('small');
      sub.textContent = l.en;
      b.append(n, sub);
      b.onclick = (e) => { e.stopPropagation(); setLang(l.code); toggle(false); };
      list.append(b);
    });
  };
  const toggle = (open = panel.hidden) => {
    panel.hidden = !open;
    row.classList.toggle('open', open);
    row.setAttribute('aria-expanded', open);
    if (open) { filter.value = ''; render(); setTimeout(() => filter.focus(), 30); }
  };
  row.onclick = (e) => { e.stopPropagation(); toggle(); };
  filter.addEventListener('input', render);
  filter.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') { const first = list.querySelector('.lang-opt'); if (first) first.click(); }
    if (e.key === 'Escape') { e.stopPropagation(); toggle(false); }
  });
  const syncLabel = () => { $('#lang-current').textContent = (langInfo(currentLang()) || {}).name || ''; };
  syncLabel();
  document.addEventListener('popbro-lang-change', syncLabel);
  return toggle;
}

function refreshDynamicTexts() {
  tick();
  renderTabs();
  syncChrome();
  syncShield();
  buildThemePicker();
  if (isLocked() && $lock.dataset.mode !== 'busy') {
    const k = LOCK_TEXT[lockMode];
    $('#lock-title').textContent = tr(k.title);
    $('#lock-sub').textContent = tr(k.sub);
    $('#lock-btn-text').textContent = tr(k.btn);
    $pw.placeholder = tr(lockMode === 'setup' ? 'lock.pwNew' : 'lock.pw');
    if (lockMode === 'unlock' && $lock.dataset.mode === 'unlock') { const v = $pw.value; setPinMode(pinMode); $pw.value = v; renderPinDots(); }
  }
  updateMeter();
}

/* ---------- Boot ---------- */
applyI18n();
hydrateIcons();
buildThemePicker();
setupWindowControls();
listenNative();
watchPicker();
new ResizeObserver(syncViewport).observe($viewport);
// The lock screen scales .app to 0.98 with a transition. A transform does not
// fire the ResizeObserver, so a viewport measured mid-transition (e.g. right
// after unlocking) would leave the native page view 2 % too small and inset,
// and the still image (#page-snap, laid out without the transform) would then
// look bigger when a popover opens. Re-measure once the transform settles.
document.querySelector('.app').addEventListener('transitionend', (e) => {
  if (e.propertyName === 'transform' && e.target === e.currentTarget) syncViewport();
});
// transitionend is not reliable here (it is skipped when the transition is
// interrupted or the window is not painting), so also re-measure after the
// 0.5 s transition whenever the locked state flips.
{
  const state = () => ['locked', 'assembling'].map((c) => document.documentElement.classList.contains(c)).join();
  let was = state();
  new MutationObserver(() => {
    const now = state();
    if (now === was) return;
    was = now;
    setTimeout(syncViewport, 600);
  }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
}
syncViewport();

document.getElementById('btn-newtab').onclick = () => newTab();
document.getElementById('btn-back').onclick = () => invoke('tab_back', { id: activeId });
document.getElementById('btn-forward').onclick = () => invoke('tab_forward', { id: activeId });
const reload = () => { const t = getTab(activeId); if (t && t.url) invoke('tab_reload', { id: t.id }); };
document.getElementById('btn-reload').onclick = reload;
$url.addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    if (typeof omniEnter === 'function' && omniEnter(e)) return;
    if (!IS_PRIVATE && typeof aiHandleUrlInput === 'function' && aiHandleUrlInput($url.value, e.shiftKey)) { syncChrome(); $url.blur(); return; }
    navigate($url.value); $url.blur();
  }
  if (e.key === 'Escape') { syncChrome(); $url.blur(); }
});
$url.addEventListener('focus', () => $url.select());
document.querySelector('.start-search input').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    if (typeof omniEnter === 'function' && omniEnter(e)) return;
    if (!IS_PRIVATE && typeof aiHandleUrlInput === 'function' && aiHandleUrlInput(e.target.value, e.shiftKey)) { e.target.value = ''; return; }
    navigate(e.target.value); e.target.value = ''; $url.value = '';
  }
});
document.addEventListener('keydown', (e) => {
  const k = e.key.toLowerCase();
  if (isLocked()) return;
  if (e.key === 'Escape') { closeMenu(); closeShield(); }
  if (e.ctrlKey && e.shiftKey && k === 'l') { e.preventDefault(); lockNow(); }
  else if (e.ctrlKey && e.shiftKey && k === 'n') { e.preventDefault(); openPrivateWindow(); }
  else if (e.ctrlKey && k === 't') { e.preventDefault(); newTab(); }
  else if (e.ctrlKey && (k === ',' || (k === 'h' && !e.shiftKey)) && !IS_PRIVATE) { e.preventDefault(); openSettings(k === 'h' ? 'history' : 'general'); }
  else if (e.ctrlKey && e.shiftKey && k === 'o' && !IS_PRIVATE) { e.preventDefault(); openSettings('bookmarks'); }
  else if (e.ctrlKey && k === 'j') { e.preventDefault(); if (typeof dlToggle === 'function') dlToggle(); }
  else if (e.ctrlKey && k === 'w') { e.preventDefault(); closeTab(activeId); }
  else if (e.ctrlKey && k === 'l') { e.preventDefault(); $url.focus(); $url.select(); }
  else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); invoke('tab_back', { id: activeId }); }
  else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); invoke('tab_forward', { id: activeId }); }
  else if (e.key === 'F5' || (e.ctrlKey && k === 'r')) { e.preventDefault(); reload(); }
});
const toggleLangPanel = buildLangPicker();
document.addEventListener('popbro-lang-change', refreshDynamicTexts);
setupMenu();
setupFullscreenPeek();
setupShield();
setupLockScreen();
document.getElementById('btn-bookmark').onclick = (e) => { e.preventDefault(); toggleBookmark(); };
tick();
setInterval(tick, 10_000);
// after every script (ai.js, onboarding.js) has loaded
if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', initVault);
else initVault();
