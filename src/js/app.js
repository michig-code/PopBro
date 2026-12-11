// PopBro UI logic: window controls, tabs, lock screen (vault), bookmarks, menu.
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
  document.getElementById('lock-min').onclick = () => win.minimize();
  document.getElementById('lock-close').onclick = () => win.close();
  win.onResized(syncMax);
  syncMax();
}

/* ---------- Native bridge (no-op in browser preview) ---------- */
const invoke = (cmd, args) => (TAURI ? TAURI.core.invoke(cmd, args).catch((e) => console.warn(cmd, e)) : Promise.resolve());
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
  if (typeof splitDecorate === 'function') splitDecorate();
  if (typeof aiSyncContext === 'function') aiSyncContext();
}

function syncChrome() {
  const t = getTab(activeId);
  if (!t) return;
  syncBookmarkStar();
  if (document.activeElement !== $url) $url.value = t.url;
  document.getElementById('island-host').textContent = hostOf(t.url) || 'Neuer Tab';
  document.getElementById('btn-reload').classList.toggle('loading', !!t.loading);
  $viewport.classList.toggle('has-page', !!t.url);
  syncShield();
  if (typeof aiSyncContext === 'function') aiSyncContext();
}

function showActiveNative() {
  if (typeof splitApplyNative === 'function' && splitApplyNative()) return;
  const t = getTab(activeId);
  const held = typeof guardHoldsTab === 'function' && guardHoldsTab(activeId); // script-guard interstitial
  if (!t || !t.url || pickerOpen || held) invoke('tab_hide_all');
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
  if (typeof splitOnActivate === 'function') splitOnActivate(id);
  syncChrome();
  renderTabs();
  showActiveNative();
}

function closeTab(id) {
  const i = tabs.findIndex((t) => t.id === id);
  if (i < 0) return;
  tabs.splice(i, 1);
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
  if (typeof splitRelayout === 'function') splitRelayout();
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
  listen('tab-blocked', ({ payload: { id, count, recent } }) => {
    const t = getTab(id);
    if (!t) return;
    t.blocked = count;
    t.recent = recent || [];
    if (id === activeId) syncShield();
  });
  listen('tab-open-request', ({ payload: { url } }) => newTab(url));
}

/* ---------- Popovers: native webviews would cover them, so hide tabs ---------- */
function watchPicker() {
  const menu = document.getElementById('menu');
  const shield = document.getElementById('shield-pop');
  const update = () => {
    const open = !menu.hidden || !shield.hidden || isLocked();
    if (open === pickerOpen) return;
    pickerOpen = open;
    showActiveNative();
  };
  const opts = { attributes: true, attributeFilter: ['hidden', 'class', 'style'] };
  new MutationObserver(update).observe(menu, opts);
  new MutationObserver(update).observe(shield, opts);
  new MutationObserver(update).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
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

/* ---------- Demo backend (browser preview only, no real crypto) ---------- */
const params = new URLSearchParams(location.search);
const demo = { initialized: params.get('lock') !== 'setup', unlocked: false, bookmarks: [], shield: true };
function demoBackend(cmd, a) {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  switch (cmd) {
    case 'vault_status': return Promise.resolve({ initialized: demo.initialized, unlocked: demo.unlocked });
    case 'vault_setup':
    case 'vault_unlock': return wait(900).then(() => { demo.initialized = demo.unlocked = true; });
    case 'vault_lock': return wait(700).then(() => { demo.unlocked = false; });
    case 'vault_change_password': return wait(900);
    case 'bookmarks_list': return Promise.resolve(demo.bookmarks.slice());
    case 'bookmark_add':
      if (!demo.bookmarks.some((b) => b.url === a.url)) demo.bookmarks.push({ title: a.title, url: a.url, added: Date.now() / 1000 | 0 });
      return Promise.resolve();
    case 'bookmark_remove': demo.bookmarks = demo.bookmarks.filter((b) => b.url !== a.url); return Promise.resolve();
    case 'bookmark_is': return Promise.resolve(demo.bookmarks.some((b) => b.url === a.url));
    case 'blocker_status': return Promise.resolve({ enabled: demo.shield, total_blocked: 1284 });
    case 'blocker_set_enabled': demo.shield = a.enabled; return Promise.resolve();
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

const LOCK_TEXT = {
  unlock: {
    title: 'PopBro ist gesperrt',
    sub: 'Gib dein Browser-Passwort ein, um deine verschlüsselten Daten zu öffnen.',
    btn: 'Entsperren',
    busy: 'Entschlüssele …',
  },
  setup: {
    title: 'Browser-Passwort festlegen',
    sub: 'Damit werden Lesezeichen, Cookies, Verlauf und alle Website-Daten auf diesem Gerät verschlüsselt.',
    btn: 'Passwort festlegen',
    busy: 'Verschlüssele …',
  },
};

function isLocked() { return document.documentElement.classList.contains('locked'); }

function showLock(mode, busyText = 'Verschlüssele …') {
  document.documentElement.classList.add('locked');
  closeMenu();
  if (mode === 'busy') {
    $('#lock-title').textContent = 'PopBro wird gesperrt';
    $('#lock-sub').textContent = 'Deine Browserdaten werden verschlüsselt und vom Datenträger entfernt.';
    $('#lock-busy-text').textContent = busyText;
  } else {
    lockMode = mode;
    const t = LOCK_TEXT[mode];
    $('#lock-title').textContent = t.title;
    $('#lock-sub').textContent = t.sub;
    $('#lock-btn-text').textContent = t.btn;
    $pw.placeholder = mode === 'setup' ? 'Neues Browser-Passwort' : 'Browser-Passwort';
    $pw.value = $pw2.value = '';
    $lockErr.textContent = '';
    updateMeter();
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
  $('#lock-btn-text').textContent = on ? LOCK_TEXT[lockMode].busy : LOCK_TEXT[lockMode].btn;
}

function strength(pw) {
  if (!pw) return 0;
  let s = Math.min(pw.length, 16) / 16 * 2;
  s += [/[a-z]/, /[A-Z]/, /\d/, /[^A-Za-z0-9]/].filter((r) => r.test(pw)).length * 0.5;
  return Math.min(4, Math.round(s));
}

function updateMeter() {
  const lvl = strength($pw.value);
  const meter = $('#lock-meter');
  const colors = ['var(--danger)', 'var(--danger)', 'var(--accent-2)', 'var(--accent)', 'var(--ok)'];
  meter.style.setProperty('--strength', `${$pw.value ? Math.max(8, lvl * 25) : 0}%`);
  meter.style.setProperty('--meter', colors[lvl]);
  $('#lock-meter-text').textContent = $pw.value ? ['Sehr schwach', 'Schwach', 'Okay', 'Gut', 'Stark'][lvl] : '';
}

async function submitLock(e) {
  e.preventDefault();
  if ($lockBtn.disabled) return;
  const pw = $pw.value;
  if (!pw) return lockError('Bitte gib ein Passwort ein.');
  if (lockMode === 'setup') {
    if ([...pw].length < 8) return lockError('Mindestens 8 Zeichen.');
    if (pw !== $pw2.value) return lockError('Die Passwörter stimmen nicht überein.');
  }
  $lockErr.textContent = '';
  setLockBusy(true);
  try {
    await call(lockMode === 'setup' ? 'vault_setup' : 'vault_unlock', { password: pw });
    hideLock();
    startBrowsing();
  } catch (err) {
    setLockBusy(false);
    lockError(String(err));
    return;
  }
  setLockBusy(false);
}

function setupLockScreen() {
  $('#lock-form').addEventListener('submit', submitLock);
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
    TAURI.event.listen('vault-locking', () => { if (!isLocked()) { resetTabs(); showLock('busy'); } });
    TAURI.event.listen('vault-locked', () => { if ($lock.dataset.mode === 'busy') showLock('unlock'); });
  }
}

function resetTabs() {
  if (typeof splitReset === 'function') splitReset();
  tabs = [];
  activeId = null;
  starUrl = null;
  renderTabs();
}

function startBrowsing() {
  resetTabs();
  newTab();
}

async function lockNow() {
  if (isLocked()) return;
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
    $('#menu-msg').textContent = `Sperren fehlgeschlagen: ${err}`;
  }
}

async function initVault() {
  if (!TAURI && params.get('lock') === 'off') { hideLock(); startBrowsing(); return; }
  try {
    const st = await call('vault_status');
    if (st.unlocked) { hideLock(); startBrowsing(); }
    else showLock(st.initialized ? 'unlock' : 'setup');
  } catch (err) {
    showLock('unlock');
    lockError(String(err));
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
  } catch (err) {
    console.warn('bookmark', err);
  }
}

async function renderBookmarks() {
  const box = $('#menu-bookmarks');
  const list = await call('bookmarks_list').catch(() => []);
  box.innerHTML = '';
  if (!list.length) {
    box.innerHTML = '<div class="menu-empty">Noch keine Lesezeichen. Tippe auf das Lesezeichen-Symbol in der Adressleiste.</div>';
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

function openMenu() {
  closeShield();
  const r = $('#btn-menu').getBoundingClientRect();
  $menu.style.top = `${r.bottom + 10}px`;
  $menu.style.right = `${Math.max(8, innerWidth - r.right - 6)}px`;
  $menu.hidden = false;
  renderBookmarks();
}

function closeMenu() {
  if (!$menu || $menu.hidden) return;
  $menu.hidden = true;
  $('#menu-msg').textContent = '';
  togglePwForm(false);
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
  const fail = (t) => { msg.className = 'menu-msg'; msg.textContent = t; shake(form); };
  if (!old) return fail('Bitte aktuelles Passwort eingeben.');
  if ([...next].length < 8) return fail('Neues Passwort: mindestens 8 Zeichen.');
  if (next !== $('#pw-new2').value) return fail('Die neuen Passwörter stimmen nicht überein.');
  msg.textContent = '';
  btn.disabled = true;
  btn.classList.add('busy');
  try {
    await call('vault_change_password', { old, new: next });
    form.querySelectorAll('input').forEach((i) => { i.value = ''; });
    msg.className = 'menu-msg ok';
    msg.textContent = 'Passwort geändert. Alle Daten wurden neu verschlüsselt.';
    setTimeout(() => togglePwForm(false), 1800);
  } catch (err) {
    fail(String(err));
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
  $('#menu-pw').onclick = () => togglePwForm();
  $('#pw-cancel').onclick = () => togglePwForm(false);
  $('#pw-form').addEventListener('submit', changePassword);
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
  $('#shield-host').textContent = host ? `auf ${host}` : 'Öffne eine Seite, um Tracker zu sehen';
  const list = $('#shield-list');
  list.innerHTML = '';
  if (!recent.length) {
    const e = document.createElement('div');
    e.className = 'menu-empty';
    e.textContent = shieldOn ? 'Noch nichts blockiert.' : 'Schutz ist ausgeschaltet.';
    list.append(e);
  }
  recent.slice(0, 5).forEach((h) => { const d = document.createElement('div'); d.textContent = h; d.title = h; list.append(d); });
  $('#shield-switch').checked = shieldOn;
  $('#shield-state').textContent = shieldOn ? 'Aktiv auf allen Seiten' : 'Ausgeschaltet';
}

function openShield() {
  const r = $('#btn-shield').getBoundingClientRect();
  $shield.style.top = `${r.bottom + 10}px`;
  $shield.style.right = `${Math.max(8, innerWidth - r.right - 6)}px`;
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
  if (e.key === 'Enter') {
    if (typeof aiHandleUrlInput === 'function' && aiHandleUrlInput($url.value, e.shiftKey)) { syncChrome(); $url.blur(); return; }
    navigate($url.value); $url.blur();
  }
  if (e.key === 'Escape') { syncChrome(); $url.blur(); }
});
$url.addEventListener('focus', () => $url.select());
document.querySelector('.start-search input').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    if (typeof aiHandleUrlInput === 'function' && aiHandleUrlInput(e.target.value, e.shiftKey)) { e.target.value = ''; return; }
    navigate(e.target.value); e.target.value = '';
  }
});
document.addEventListener('keydown', (e) => {
  const k = e.key.toLowerCase();
  if (isLocked()) return;
  if (e.key === 'Escape') { closeMenu(); closeShield(); }
  if (e.ctrlKey && e.shiftKey && k === 'l') { e.preventDefault(); lockNow(); }
  else if (e.ctrlKey && k === 't') { e.preventDefault(); newTab(); }
  else if (e.ctrlKey && k === 'w') { e.preventDefault(); closeTab(activeId); }
  else if (e.ctrlKey && k === 'l') { e.preventDefault(); $url.focus(); $url.select(); }
  else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); invoke('tab_back', { id: activeId }); }
  else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); invoke('tab_forward', { id: activeId }); }
  else if (e.key === 'F5' || (e.ctrlKey && k === 'r')) { e.preventDefault(); reload(); }
});
setupMenu();
setupShield();
setupLockScreen();
document.getElementById('btn-bookmark').onclick = (e) => { e.preventDefault(); toggleBookmark(); };
tick();
setInterval(tick, 10_000);
initVault();
