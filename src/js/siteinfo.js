// Site info popover (the lock icon in the address bar) and permission
// prompts. Backend: src-tauri/src/siteinfo.rs. Loaded after app.js (uses
// getTab, activeId, call, invoke, hostOf, isInternalUrl, closeMenu,
// closeShield, openShield, extClose, syncChrome, renderTabs, TAURI).
// Both popovers are watched by watchPicker(): while one is open the page is
// shown as a still image (the native page view would cover them).

const $site = document.getElementById('site-pop');
const $perm = document.getElementById('perm-pop');
const $siteBtn = document.getElementById('btn-site');

const SI_PERMS = [
  ['camera', 'camera'], ['microphone', 'mic'], ['geolocation', 'pin'],
  ['notifications', 'bell'], ['clipboard', 'clipboard'], ['popups', 'popup'],
];
const siteEsc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

let siteTab = null; // { id, url } the popover was opened for
let siteData = null;
let siteSure = false; // "Websitedaten löschen" waits for the second click
let siteMsg = null; // { text, err }

/* ---------- address bar icon ---------- */
function siteKind(t) {
  if (!t || !t.url || isInternalUrl(t.url)) return t && t.url ? 'internal' : 'none';
  if (/^https:/i.test(t.url)) return 'secure';
  if (/^http:/i.test(t.url)) return 'insecure';
  return 'internal';
}

function siteSyncIcon() {
  const t = getTab(activeId);
  const kind = siteKind(t);
  const icon = kind === 'insecure' ? 'unlock' : 'lock';
  $siteBtn.dataset.kind = kind;
  if ($siteBtn.dataset.icon !== icon) { $siteBtn.dataset.icon = icon; $siteBtn.innerHTML = popbroIcon(icon); }
  $siteBtn.title = kind === 'insecure' ? tr('si.insecure') : kind === 'secure' ? tr('si.secure') : tr('si.tip');
  // the popover follows the tab: other tab or other page -> close
  if (!$site.hidden && (!t || !siteTab || t.id !== siteTab.id || t.url !== siteTab.url)) closeSite();
  if (typeof permSync === 'function') permSync();
}

/* ---------- popover ---------- */
function siteDate(sec) {
  return new Date(sec * 1000).toLocaleDateString(currentLocale(), { year: 'numeric', month: 'short', day: 'numeric' });
}

function siteRow(label, value, cls = '') {
  return `<div class="si-row"><span>${siteEsc(label)}</span><span class="si-val ${cls}" title="${siteEsc(value)}">${siteEsc(value)}</span></div>`;
}

function sitePrivateVia() {
  if (!IS_PRIVATE || typeof priv === 'undefined') return '';
  const m = priv.status && priv.status.mode;
  const key = m === 'tor' ? 'si.viaTor' : m === 'proxy' ? 'si.viaProxy' : m === 'doh' ? 'si.viaDoh' : '';
  return key ? `<div class="si-via"><span data-icon="${m === 'tor' ? 'lock' : 'dns'}"></span>${siteEsc(tr(key))}</div>` : '';
}

function siteRender() {
  const t = siteTab;
  const d = siteData;
  const kind = siteKind(t);
  const host = hostOf(t.url);
  if (kind === 'none' || kind === 'internal') {
    $site.innerHTML = `<div class="si-head internal"><span class="si-badge" data-icon="lock"></span><div class="si-title"><b>${siteEsc(tr('si.internal'))}</b></div></div>
      <div class="si-sub">${siteEsc(tr('si.internalSub'))}</div>`;
    hydrateIcons($site);
    return;
  }
  const secure = kind === 'secure';
  let h = `<div class="si-head ${secure ? '' : 'insecure'}"><span class="si-badge" data-icon="${secure ? 'lock' : 'unlock'}"></span>
    <div class="si-title"><b title="${siteEsc(host)}">${siteEsc(host)}</b><span>${siteEsc(tr(secure ? 'si.secure' : 'si.insecure'))}</span></div></div>
    <div class="si-sub">${siteEsc(tr(secure ? 'si.secureSub' : 'si.insecureSub'))}</div>${sitePrivateVia()}`;
  if (!d) {
    h += '<div class="si-skel"></div><div class="si-skel" style="width:60%"></div><div class="si-skel" style="width:75%"></div>';
    $site.innerHTML = h;
    hydrateIcons($site);
    return;
  }

  // certificate
  if (secure) {
    h += '<div class="menu-sep"></div><div class="si-sec"><div class="menu-head"><span data-icon="doc"></span>' + siteEsc(tr('si.cert')) + '</div>';
    if (d.cert) {
      const c = d.cert;
      const expired = c.valid_to && c.valid_to * 1000 < Date.now();
      h += '<div class="si-rows">' + siteRow(tr('si.certSubject'), c.subject || host) + siteRow(tr('si.certIssuer'), c.issuer || '–');
      if (c.valid_to) h += siteRow(tr('si.certValid'), `${c.valid_from ? siteDate(c.valid_from) + ' – ' : ''}${siteDate(c.valid_to)}${expired ? ' · ' + tr('si.certExpired') : ''}`, expired ? 'bad' : '');
      if (c.protocol) h += siteRow(tr('si.certTls'), [c.protocol, c.cipher].filter(Boolean).join(' · '));
      h += '</div>';
    } else {
      h += `<div class="si-note">${siteEsc(tr('si.certNone'))}</div>`;
  }
    h += '</div>';
  }

  // trackers & scripts
  h += `<div class="menu-sep"></div><div class="si-sec"><div class="menu-head"><span data-icon="shield"></span>${siteEsc(tr('si.trackersHead'))}<button type="button" class="si-link" id="si-details">${siteEsc(tr('si.details'))}</button></div>
    <div class="si-rows">${siteRow(tr('island.trackers'), d.blocked_trackers)}${siteRow(tr('si.scriptsScanned'), d.scripts.scanned)}${siteRow(tr('si.scriptsBlocked'), d.scripts.blocked)}</div></div>`;

  // cookies & site data
  h += `<div class="menu-sep"></div><div class="si-sec"><div class="menu-head"><span data-icon="cookie"></span>${siteEsc(tr('si.cookiesHead'))}</div>
    <div class="si-rows">${siteRow(tr('si.cookiesN'), d.cookies_count == null ? tr('si.cookiesNA') : d.cookies_count)}</div>
    <button type="button" class="si-btn${siteSure ? ' sure' : ''}" id="si-clear">${siteEsc(tr(siteSure ? 'si.clearSure' : 'si.clear'))}</button>
    <div class="si-msg${siteMsg && siteMsg.err ? ' err' : ''}">${siteMsg ? siteEsc(siteMsg.text) : ''}</div></div>`;

  // permissions
  h += `<div class="menu-sep"></div><div class="si-sec"><div class="menu-head"><span data-icon="key"></span>${siteEsc(tr('si.perms'))}</div>`;
  const ro = !d.can_remember;
  d.permissions.forEach((p) => {
    const ic = (SI_PERMS.find((x) => x[0] === p.key) || [])[1] || 'key';
    const vals = p.key === 'popups' ? ['allow', 'block'] : ['ask', 'allow', 'block'];
    const cur = vals.includes(p.value) ? p.value : 'allow';
    h += `<div class="si-perm${cur === 'block' ? ' off' : ''}"><i data-icon="${ic}"></i><span>${siteEsc(tr('si.p.' + p.key))}</span>
      <div class="si-seg${ro ? ' ro' : ''}" data-perm="${p.key}">${vals.map((v) => `<button type="button" data-v="${v}" class="${cur === v ? 'on' : ''}">${siteEsc(tr(v === 'ask' ? 'si.ask' : 'si.' + v))}</button>`).join('')}</div></div>`;
  });
  if (ro) h += `<div class="si-note">${siteEsc(tr('si.permPrivate'))}</div>`;
  h += '</div>';
  if (!ro) h += `<div class="menu-sep"></div><button type="button" class="si-btn ghost" id="si-reset">${siteEsc(tr('si.reset'))}</button>`;
  $site.innerHTML = h;
  hydrateIcons($site);
}

async function siteLoad() {
  const t = siteTab;
  try {
    const d = await call('site_info', { id: t.id, url: t.url });
    if (siteTab !== t) return;
    siteData = d;
  } catch (e) {
    console.warn('site_info', e);
    if (siteTab !== t) return;
    siteData = { url: t.url, host: hostOf(t.url), secure: /^https:/i.test(t.url), cert: null, blocked_trackers: t.blocked || 0, scripts: { scanned: 0, blocked: 0 }, cookies_count: null, permissions: SI_PERMS.map(([key]) => ({ key, value: key === 'popups' ? 'allow' : 'ask', site: false })), can_remember: !IS_PRIVATE };
  }
  if (!$site.hidden) siteRender();
}

function siteOpen() {
  const t = getTab(activeId);
  if (!t) return;
  closeMenu();
  closeShield();
  if (typeof extClose === 'function') extClose();
  if (typeof permHide === 'function') permHide();
  siteTab = { id: t.id, url: t.url, blocked: t.blocked };
  siteData = null;
  siteSure = false;
  siteMsg = null;
  const r = $siteBtn.getBoundingClientRect();
  $site.style.top = `${r.bottom + 10}px`;
  if (document.documentElement.dir === 'rtl') { $site.style.right = `${Math.max(8, innerWidth - r.right - 6)}px`; $site.style.left = 'auto'; }
  else { $site.style.left = `${Math.max(8, r.left - 6)}px`; $site.style.right = 'auto'; }
  siteRender();
  $site.hidden = false;
  const kind = siteKind(t);
  if (kind === 'secure' || kind === 'insecure') siteLoad();
}

function closeSite() {
  if ($site.hidden) return;
  $site.hidden = true;
  siteTab = null;
  siteSure = false;
  if (typeof permSync === 'function') permSync();
}

let siteSureTimer = null;
async function siteClear() {
  if (!siteSure) {
    siteSure = true;
    siteRender();
    clearTimeout(siteSureTimer);
    siteSureTimer = setTimeout(() => { siteSure = false; if (!$site.hidden && siteData) siteRender(); }, 3500);
    return;
  }
  clearTimeout(siteSureTimer);
  siteSure = false;
  const btn = $site.querySelector('#si-clear');
  if (btn) { btn.disabled = true; btn.textContent = tr('si.clearing'); }
  const t = siteTab;
  try {
    const n = await call('site_clear_data', { id: t.id, url: t.url });
    siteMsg = { text: tr('si.cleared', { n: n || 0 }) };
    if (siteTab === t) { siteData.cookies_count = 0; }
    if (!TAURI) { const tab = getTab(t.id); if (tab) { tab.loading = true; renderTabs(); setTimeout(() => { tab.loading = false; syncChrome(); }, 700); } }
  } catch (e) {
    console.warn('site_clear_data', e);
    siteMsg = { text: tr('si.clearFail'), err: true };
  }
  if (!$site.hidden && siteTab === t) siteRender();
}

async function sitePermSet(perm, value) {
  if (!siteData) return;
  const p = siteData.permissions.find((x) => x.key === perm);
  if (p) { p.value = value; p.site = true; }
  siteRender();
  try { await call('site_perm_set', { host: hostOf(siteTab.url).replace(/:\d+$/, ''), perm, value }); } catch (e) { console.warn('site_perm_set', e); siteLoad(); }
}

async function siteReset() {
  try { await call('site_reset', { host: hostOf(siteTab.url).replace(/:\d+$/, '') }); } catch (e) { console.warn('site_reset', e); }
  siteLoad();
}

$siteBtn.addEventListener('click', (e) => {
  e.preventDefault();
  e.stopPropagation();
  if ($site.hidden) siteOpen(); else closeSite();
});
$site.addEventListener('click', (e) => {
  const el = e.target.closest('button');
  if (!el) return;
  if (el.id === 'si-details') { closeSite(); openShield(); }
  else if (el.id === 'si-clear') siteClear();
  else if (el.id === 'si-reset') siteReset();
  else if (el.dataset.v && el.parentElement.dataset.perm) sitePermSet(el.parentElement.dataset.perm, el.dataset.v);
});
// capture phase: other buttons stop propagation of their clicks
document.addEventListener('click', (e) => {
  if (!$site.hidden && !$site.contains(e.target) && !$siteBtn.contains(e.target)) closeSite();
}, true);
document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !$site.hidden) closeSite(); });
document.addEventListener('popbro-lang-change', () => { siteSyncIcon(); if (!$site.hidden && siteTab) siteRender(); permRender(); });

/* ---------- permission prompt ---------- */
const permQueue = []; // { id, tab, host, perm, remember, until }
let permShown = null;

function permHide() { if (!$perm.hidden) $perm.hidden = true; permShown = null; }

function permRender() {
  const now = Date.now();
  for (let i = permQueue.length - 1; i >= 0; i--) if (permQueue[i].until < now) permQueue.splice(i, 1);
  const next = !$site.hidden || isLocked() ? null : permQueue.find((p) => p.tab === activeId);
  if (!next) { permHide(); return; }
  permShown = next;
  const ic = (SI_PERMS.find((x) => x[0] === next.perm) || [])[1] || 'key';
  $perm.innerHTML = `<div class="pp-ask"><span class="si-badge" data-icon="${ic}"></span><p>${siteEsc(tr('si.ask.' + next.perm, { host: next.host }))}</p></div>
    ${next.remember ? `<label class="pp-remember"><input type="checkbox" id="pp-rem" /><span>${siteEsc(tr('si.remember'))}</span></label>` : ''}
    <div class="pp-btns"><button type="button" class="si-btn" data-a="block">${siteEsc(tr('si.block'))}</button><button type="button" class="si-btn primary" data-a="allow">${siteEsc(tr('si.allow'))}</button></div>
    <div class="pp-more">${siteEsc(tr('si.askSub'))}</div>`;
  hydrateIcons($perm);
  const r = $siteBtn.getBoundingClientRect();
  $perm.style.top = `${r.bottom + 10}px`;
  if (document.documentElement.dir === 'rtl') { $perm.style.right = `${Math.max(8, innerWidth - r.right - 6)}px`; $perm.style.left = 'auto'; }
  else { $perm.style.left = `${Math.max(8, r.left - 6)}px`; $perm.style.right = 'auto'; }
  $perm.hidden = false;
}

// also called whenever the tab / address bar state changes
function permSync() { permRender(); }

function permAnswer(allow) {
  const p = permShown;
  if (!p) return;
  const remember = !!($perm.querySelector('#pp-rem') || {}).checked;
  permQueue.splice(permQueue.indexOf(p), 1);
  permHide();
  call('permission_answer', { requestId: p.id, allow, remember: remember && p.remember }).catch((e) => console.warn('permission_answer', e));
  permRender();
}

$perm.addEventListener('click', (e) => {
  const b = e.target.closest('button[data-a]');
  if (b) permAnswer(b.dataset.a === 'allow');
});

function permAdd(p) {
  if (!SI_PERMS.some((x) => x[0] === p.perm)) return;
  permQueue.push({ id: p.id, tab: p.tab, host: p.host, perm: p.perm, remember: !!p.remember, until: Date.now() + 60000 });
  permRender();
  setTimeout(permRender, 60500); // the backend denies after 60 s
}

if (TAURI) {
  onNative('perm-request', ({ payload }) => permAdd(payload));
  onNative('perm-expired', ({ payload: { id } }) => {
    const i = permQueue.findIndex((p) => p.id === id);
    if (i >= 0) permQueue.splice(i, 1);
    permRender();
  });
}

/* ---------- browser preview: demo backend + ?siteinfo=1 / ?permdemo=1 ---------- */
const siteDemoPerms = {};
function siteDemo(cmd, a) {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  if (cmd === 'site_info') {
    const host = hostOf(a.url) || 'de.wikipedia.org';
    const secure = /^https:/i.test(a.url || 'https://');
    const now = Math.floor(Date.now() / 1000);
    const perms = siteDemoPerms[host] || (siteDemoPerms[host] = {});
    return wait(220).then(() => ({
      url: a.url, host, secure,
      cert: secure ? { subject: host.startsWith('www.') ? host : '*.' + host.replace(/^[^.]+\./, ''), issuer: 'DigiCert Global G2 TLS RSA SHA256 2020 CA1', valid_from: now - 86400 * 70, valid_to: now + 86400 * 295, protocol: 'TLS 1.3', cipher: 'AES_256_GCM', san: [host] } : null,
      blocked_trackers: 3, scripts: { scanned: 14, blocked: 0 }, cookies_count: 7,
      permissions: SI_PERMS.map(([key]) => ({ key, value: perms[key] || (key === 'popups' ? 'allow' : 'ask'), site: !!perms[key] })),
      can_remember: !IS_PRIVATE,
    }));
  }
  if (cmd === 'site_perm_set') { (siteDemoPerms[a.host] || (siteDemoPerms[a.host] = {}))[a.perm] = a.value; return Promise.resolve(); }
  if (cmd === 'site_reset') { delete siteDemoPerms[a.host]; return Promise.resolve(); }
  if (cmd === 'site_clear_data') return wait(600).then(() => 7);
  return Promise.resolve();
}

if (!TAURI) {
  const q = new URLSearchParams(location.search);
  if (q.get('siteinfo') === '1' || q.get('permdemo') === '1') {
    const boot = setInterval(() => {
      const t = getTab(activeId);
      if (!t || isLocked()) return;
      clearInterval(boot);
      t.url = 'https://de.wikipedia.org/wiki/Wikipedia:Hauptseite';
      t.title = 'Wikipedia – Die freie Enzyklopädie';
      t.blocked = 3;
      syncChrome();
      renderTabs();
      if (q.get('siteinfo') === '1') setTimeout(siteOpen, 200);
      if (q.get('permdemo') === '1') setTimeout(() => permAdd({ id: 0, tab: activeId, host: 'meet.example.org', perm: 'camera', remember: true }), 200);
    }, 150);
  }
}
