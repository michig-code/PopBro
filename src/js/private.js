// Private window UI: "Privat" badge + settings popover (network mode:
// Direkt (DoH) / Eigener Proxy / Tor, DoH provider, proxy form, Tor status), the
// cookie question shown before a site loads, the HTTPS-only interstitial and
// the "Verschlüsselt" status in the Dynamic Island. Backend: private.rs /
// private_net.rs. Loaded after app.js (uses getTab, activeId, syncChrome,
// renderTabs, showActiveNative, hostOf, invoke, placePopover, IS_PRIVATE).

// Strings: js/lang/*.js ("private.*" keys).

const PRIV_PROVIDERS = [
  { code: 'cloudflare', name: 'Cloudflare' },
  { code: 'quad9', name: 'Quad9' },
  { code: 'mullvad', name: 'Mullvad' },
];

const priv = {
  holds: new Map(), // tab id -> { kind: 'cookies'|'https', url, host, site }
  el: null,
  shownKey: null,
  status: { mode: 'doh', strict: false, doh: 'cloudflare', cookie_default: null, proxy: null, custom: null, tor: { phase: 'off', progress: 0 } },
  remember: false,
  busy: false,
  pane: null, // pane shown in the popover (null = current mode)
  kind: 'socks5', // proxy form type
  test: null, // { state: 'busy'|'ok'|'err', ip, loc, ms, err }
};

// extra line icons (24x24 grid, same style as js/icons.js)
Object.assign(POPBRO_ICONS, {
  onion: '<path d="M12 3.5c-.4 1.6-1.3 2.6-2.4 3.2"/><path d="M12 6.5c4.1 1.2 6.5 4.4 6.5 7.6 0 3.6-2.9 6.4-6.5 6.4s-6.5-2.8-6.5-6.4c0-3.2 2.4-6.4 6.5-7.6z"/><path d="M12 9.2c2.3 1.1 3.6 3 3.6 5 0 2.1-1.6 3.6-3.6 3.6s-3.6-1.5-3.6-3.6c0-2 1.3-3.9 3.6-5z"/><path d="M12 12c.9.6 1.2 1.3 1.2 2.1 0 .8-.5 1.3-1.2 1.3s-1.2-.5-1.2-1.3c0-.8.3-1.5 1.2-2.1z"/>',
  route: '<circle cx="6" cy="18" r="2.2"/><circle cx="18" cy="6" r="2.2"/><path d="M8.2 18H15a3 3 0 0 0 0-6H9a3 3 0 0 1 0-6h6.8"/>',
  identity: '<circle cx="12" cy="9" r="3.2"/><path d="M5.8 19.2c1.1-3 3.4-4.6 6.2-4.6s5.1 1.6 6.2 4.6"/><path d="M19.5 4.5v3.2h-3.2"/><path d="M19.5 7.7A8.5 8.5 0 0 0 4.6 8"/>',
});

const privEsc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const privProvName = (code) => (PRIV_PROVIDERS.find((p) => p.code === code) || PRIV_PROVIDERS[0]).name;
const privCall = (cmd, args) => (TAURI ? TAURI.core.invoke(cmd, args) : Promise.resolve(null));

/* ---------- status: badge, island, start page ---------- */
const privTor = () => priv.status.tor || { phase: 'off', progress: 0 };
const privTorBusy = (tor = privTor()) => ['downloading', 'verifying', 'starting'].includes(tor.phase);

function privDnsLabel() {
  const s = priv.status;
  if (s.mode === 'tor') {
    const tor = privTor();
    return tor.phase === 'ready' ? t('private.viaTor') : t('private.torConnecting', { pct: tor.progress || 0 });
  }
  return s.mode === 'proxy' && s.proxy ? t('private.viaProxy', { proxy: s.proxy }) : t('private.dohVia', { provider: privProvName(s.doh) });
}

/* island pill: "Verschlüsselt" / "Proxy" / "Tor verbindet … 45 %" / "Tor" */
function privSyncIsland() {
  const enc = document.getElementById('island-enc');
  if (!enc) return;
  const s = priv.status;
  const tor = privTor();
  let text = t('private.encrypted');
  let icon = 'mask';
  let state = s.mode;
  if (s.mode === 'tor') {
    icon = 'onion';
    if (tor.phase === 'ready') text = t('private.modeTor');
    else {
      text = tor.phase === 'downloading' || tor.phase === 'verifying' || tor.phase === 'starting'
        ? t('private.torConnecting', { pct: tor.phase === 'starting' ? tor.progress || 0 : 0 })
        : t(tor.phase === 'error' ? 'private.torError' : 'private.torMissing');
      state = tor.phase === 'error' || tor.phase === 'missing' ? 'tor-off' : 'tor-busy';
    }
  } else if (s.mode === 'proxy') { icon = 'route'; text = t('private.modeProxy'); }
  enc.dataset.state = state;
  enc.style.setProperty('--p', `${s.mode === 'tor' && tor.phase === 'starting' ? tor.progress || 0 : 0}%`);
  if (enc.dataset.icon !== icon || !enc.querySelector('.enc-text')) {
    enc.dataset.icon = icon;
    enc.innerHTML = `<span data-icon="${icon}"></span><span class="enc-text"></span>`;
    hydrateIcons(enc);
  }
  enc.querySelector('.enc-text').textContent = text;
  enc.title = privDnsLabel();
}

function privSyncStatus() {
  const label = privDnsLabel();
  const tile = document.getElementById('tile-private-dns');
  if (tile) tile.textContent = label;
  const ph = document.getElementById('ph-dns');
  if (ph) ph.textContent = label;
  privSyncIsland();
}

async function privLoadStatus() {
  if (!TAURI) { privSyncStatus(); return; }
  try { const s = await privCall('private_status'); if (s) priv.status = s; } catch (e) { console.warn('private_status', e); }
  privSyncStatus();
}

/* ---------- settings popover ---------- */
function privRenderProviders() {
  const box = document.getElementById('pp-providers');
  box.replaceChildren();
  PRIV_PROVIDERS.forEach((p) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'pp-prov' + (p.code === priv.status.doh ? ' selected' : '');
    b.setAttribute('role', 'radio');
    b.setAttribute('aria-checked', p.code === priv.status.doh);
    b.innerHTML = `<i class="pp-radio"></i><span><b>${privEsc(p.name)}</b><small>${privEsc(t('private.prov.' + p.code))}</small></span>`;
    b.onclick = async (e) => {
      e.stopPropagation();
      const prev = priv.status.doh;
      priv.status.doh = p.code;
      privRenderPop();
      privSyncStatus();
      try { if (TAURI) await privCall('private_set_doh', { provider: p.code }); } catch (err) {
        priv.status.doh = prev;
        privRenderPop();
        privSyncStatus();
        document.getElementById('pp-note').textContent = localizeError(err);
      }
    };
    box.append(b);
  });
  document.getElementById('pp-note').textContent = t('private.dnsNote', { provider: privProvName(priv.status.doh) });
}

function privFillProxyForm() {
  const c = priv.status.custom;
  const form = document.getElementById('pp-proxy');
  if (form.dataset.filled === '1') return; // keep what the user is typing
  form.dataset.filled = '1';
  priv.kind = c ? c.kind : 'socks5';
  document.getElementById('pp-host').value = c ? c.host : '';
  document.getElementById('pp-port').value = c ? String(c.port) : '';
  document.getElementById('pp-user').value = c ? c.user : '';
  document.getElementById('pp-pass').value = '';
}

function privSyncProxyForm() {
  const c = priv.status.custom;
  document.querySelectorAll('#pp-proxy [data-kind]').forEach((b) => {
    b.classList.toggle('selected', b.dataset.kind === priv.kind);
    b.setAttribute('aria-checked', b.dataset.kind === priv.kind);
  });
  const pass = document.getElementById('pp-pass');
  pass.placeholder = c && c.has_pass ? t('private.proxyPassKept') : '';
  document.getElementById('pp-port').placeholder = priv.kind === 'http' ? '8080' : '1080';
}

function privProxyInput() {
  const host = document.getElementById('pp-host').value.trim();
  const port = Number(document.getElementById('pp-port').value.trim());
  const user = document.getElementById('pp-user').value.trim();
  const passEl = document.getElementById('pp-pass');
  if (!host || !Number.isInteger(port) || port < 1 || port > 65535) return null;
  const c = priv.status.custom;
  // empty password field + stored password + same user -> keep it (null)
  const pass = passEl.value === '' && c && c.has_pass && c.user === user ? null : passEl.value;
  return { kind: priv.kind, host, port, user, pass };
}

function privTorCard() {
  const tor = privTor();
  const pct = tor.progress || 0;
  let orb = 'idle';
  let title = '';
  let sub = '';
  let actions = '';
  const btn = (act, cls, icon, label) => `<button type="button" class="pp-btn ${cls}" data-tor="${act}">${icon ? `<span data-icon="${icon}"></span>` : ''}<span>${privEsc(label)}</span></button>`;
  switch (tor.phase) {
    case 'ready':
      orb = 'ready';
      title = t('private.torReady');
      sub = tor.source === 'system' ? t('private.torReadySystem', { port: tor.socks_port }) : t('private.torReadyBundled', { version: tor.version || '' });
      actions = btn('newid', 'primary', 'identity', t('private.torNewId')) + btn('test', 'ghost', 'spark', t('private.test'));
      break;
    case 'downloading':
      orb = 'busy';
      title = t('private.torDownloading', { version: tor.version || '', pct });
      sub = 'torproject.org';
      break;
    case 'verifying':
      orb = 'busy';
      title = t('private.torVerifying');
      sub = 'Tor Browser Developers · EF6E 286D … 8793 298290';
      break;
    case 'starting':
      orb = 'busy';
      title = t('private.torConnecting', { pct });
      sub = tor.summary || '';
      break;
    case 'error':
      orb = 'err';
      title = t('private.torError');
      sub = localizeError(tor.error || '');
      actions = btn('retry', 'ghost', 'reload', t('private.torRetry')) + (tor.installed ? '' : btn('download', 'primary', 'onion', t('private.torDownload')));
      break;
    default:
      orb = 'idle';
      title = t('private.torMissing');
      sub = t('private.torMissingSub');
      actions = btn('retry', 'ghost', 'reload', t('private.torRetry')) + btn('download', 'primary', 'onion', t('private.torDownload'));
  }
  const ring = orb === 'busy' ? (tor.phase === 'verifying' ? 100 : pct) : orb === 'ready' ? 100 : 0;
  const strictNote = priv.status.strict ? t('private.torStrict') : t('private.torStrictNew');
  return `
    <div class="pt-card ${orb}">
      <div class="pt-orb" style="--p:${ring}">
        <svg class="pt-ring" viewBox="0 0 48 48" aria-hidden="true"><circle class="pt-track" cx="24" cy="24" r="21"/><circle class="pt-bar" cx="24" cy="24" r="21" pathLength="100"/></svg>
        <span data-icon="onion"></span>
      </div>
      <div class="pt-text"><b>${privEsc(title)}</b><small>${privEsc(sub)}</small></div>
    </div>
    ${orb === 'busy' ? `<div class="pt-bar-line"><i style="width:${ring}%"></i></div>` : ''}
    ${actions ? `<div class="pp-actions">${actions}</div>` : ''}
    ${orb !== 'ready' && priv.status.mode === 'tor' ? `<div class="pt-note block"><span data-icon="lock"></span><span>${privEsc(t('private.torBlocked'))}</span></div>` : ''}
    <div class="pt-note warn"><span data-icon="warn"></span><span>${privEsc(t('private.torWarn'))}</span></div>
    <div class="pt-note"><span data-icon="shield"></span><span>${privEsc(strictNote)}</span></div>`;
}

function privRenderTest() {
  const el = document.getElementById('pp-test');
  const r = priv.test;
  const pane = priv.pane || priv.status.mode;
  if (!r || r.pane !== pane) { el.hidden = true; return; }
  el.hidden = false;
  el.className = `pp-test ${r.state}`;
  if (r.state === 'busy') el.innerHTML = `<span class="spinner"></span><span>${privEsc(t('private.testing'))}</span>`;
  else if (r.state === 'ok') {
    el.innerHTML = `<span data-icon="check"></span><span><b>${privEsc(t('private.testOk', { ip: r.ip }))}</b><small>${privEsc(t('private.testMeta', { loc: r.loc || '??', ms: r.ms }))}</small></span>`;
  } else el.innerHTML = `<span data-icon="warn"></span><span>${privEsc(t('private.testFail', { err: localizeError(r.err) }))}</span>`;
  hydrateIcons(el);
}

function privRenderPop() {
  const s = priv.status;
  const pane = priv.pane || s.mode;
  const seg = document.getElementById('pp-mode');
  const order = ['doh', 'proxy', 'tor'];
  seg.style.setProperty('--i', order.indexOf(pane));
  seg.querySelectorAll('[data-mode]').forEach((b) => {
    b.classList.toggle('selected', b.dataset.mode === pane);
    b.classList.toggle('active', b.dataset.mode === s.mode);
    b.setAttribute('aria-checked', b.dataset.mode === pane);
  });
  document.querySelectorAll('#private-pop [data-pane]').forEach((p) => { p.hidden = p.dataset.pane !== pane; });
  if (pane === 'doh') privRenderProviders();
  if (pane === 'proxy') { privFillProxyForm(); privSyncProxyForm(); }
  if (pane === 'tor') {
    const box = document.getElementById('pp-tor');
    box.innerHTML = privTorCard();
    hydrateIcons(box);
    box.querySelectorAll('[data-tor]').forEach((b) => { b.onclick = (e) => { e.stopPropagation(); privTorAct(b.dataset.tor); }; });
  }
  privRenderTest();
  const cd = s.cookie_default;
  document.getElementById('pp-cookies').textContent = t(cd == null ? 'private.cookiesAsk' : cd ? 'private.cookiesAlways' : 'private.cookiesNever');
}

async function privSetMode(mode) {
  const prev = priv.status.mode;
  priv.pane = mode;
  if (mode === 'proxy' && !priv.status.custom) { privRenderPop(); setTimeout(() => document.getElementById('pp-host').focus(), 30); return; }
  priv.status.mode = mode;
  if (mode === 'tor' && !TAURI && privTor().phase === 'off') priv.status.tor = { phase: 'missing', progress: 0 };
  privRenderPop();
  privSyncStatus();
  try {
    if (TAURI) { await privCall('private_set_mode', { mode }); await privLoadStatus(); privRenderPop(); }
  } catch (err) {
    priv.status.mode = prev;
    privRenderPop();
    privSyncStatus();
    privToast(localizeError(err), 'err');
  }
}

async function privRunTest(proxy) {
  const pane = priv.pane || priv.status.mode;
  priv.test = { state: 'busy', pane };
  privRenderTest();
  try {
    const r = TAURI
      ? await privCall('private_net_test', { proxy: proxy || null })
      : await new Promise((res) => setTimeout(() => res({ ip: pane === 'tor' ? '185.220.101.47' : '203.0.113.24', loc: pane === 'tor' ? 'NL' : 'DE', ms: pane === 'tor' ? 812 : 64 }), 700));
    priv.test = { state: 'ok', pane, ...r };
  } catch (err) {
    priv.test = { state: 'err', pane, err: String(err) };
  }
  privRenderTest();
}

async function privTorAct(act) {
  if (act === 'test') return privRunTest(null);
  if (act === 'newid') {
    try {
      if (TAURI) await privCall('private_tor_new_identity');
      privToast(t('private.torNewIdDone'));
      priv.test = null;
      privRenderTest();
    } catch (err) { privToast(localizeError(err), 'err'); }
    return;
  }
  if (act === 'retry') {
    try { if (TAURI) priv.status.tor = await privCall('private_tor_start'); } catch (err) { console.warn(err); }
    privRenderPop();
    privSyncStatus();
    return;
  }
  if (act === 'download') {
    priv.status.tor = { ...privTor(), phase: 'downloading', progress: 0, error: null };
    privRenderPop();
    privSyncStatus();
    if (!TAURI) return privDemoTor();
    try { await privCall('private_tor_download'); } catch (err) {
      priv.status.tor = { ...privTor(), phase: 'error', error: String(err) };
      privRenderPop();
      privSyncStatus();
    }
  }
}

/* browser preview only: walk through download -> bootstrap -> ready */
function privDemoTor() {
  const steps = [['downloading', 30], ['downloading', 80], ['verifying', 100], ['starting', 10], ['starting', 45], ['starting', 85], ['ready', 100]];
  steps.forEach(([phase, progress], i) => setTimeout(() => {
    priv.status.tor = { phase, progress, version: '16.0.4', source: 'bundled', installed: phase === 'starting' || phase === 'ready', socks_port: 41237, summary: phase === 'starting' ? 'Loading relay descriptors' : '' };
    privOnTor();
  }, 500 * (i + 1)));
}

function privOnTor() {
  privSyncStatus();
  const pop = document.getElementById('private-pop');
  if (!pop.hidden && (priv.pane || priv.status.mode) === 'tor') privRenderPop();
}

function privOpenPop() {
  const pop = document.getElementById('private-pop');
  if (typeof closeMenu === 'function') closeMenu();
  if (typeof closeShield === 'function') closeShield();
  priv.pane = null;
  document.getElementById('pp-proxy').dataset.filled = '';
  privRenderPop();
  const btn = document.getElementById('private-badge');
  const r = btn.getBoundingClientRect();
  pop.style.top = `${r.bottom + 10}px`;
  pop.style.maxHeight = `${Math.max(240, innerHeight - r.bottom - 24)}px`;
  if (document.documentElement.dir === 'rtl') { pop.style.right = `${Math.max(8, innerWidth - r.right)}px`; pop.style.left = 'auto'; }
  else { pop.style.left = `${Math.max(8, r.left)}px`; pop.style.right = 'auto'; }
  pop.hidden = false;
  privLoadStatus().then(() => { if (!pop.hidden) privRenderPop(); });
}

function privSetupPop() {
  hydrateIcons(document.getElementById('pp-mode')); // onion / route are added by this file
  document.querySelectorAll('#pp-mode [data-mode]').forEach((b) => {
    b.onclick = (e) => { e.stopPropagation(); privSetMode(b.dataset.mode); };
  });
  document.querySelectorAll('#pp-proxy [data-kind]').forEach((b) => {
    b.onclick = (e) => { e.stopPropagation(); priv.kind = b.dataset.kind; privSyncProxyForm(); };
  });
  const form = document.getElementById('pp-proxy');
  const invalid = () => { priv.test = { state: 'err', pane: 'proxy', err: t('private.proxyInvalid') }; privRenderTest(); };
  document.getElementById('pp-proxy-test').onclick = (e) => {
    e.stopPropagation();
    const p = privProxyInput();
    if (!p) return invalid();
    privRunTest(p);
  };
  form.onsubmit = async (e) => {
    e.preventDefault();
    const p = privProxyInput();
    if (!p) return invalid();
    const btn = document.getElementById('pp-proxy-save');
    btn.disabled = true;
    try {
      if (TAURI) { await privCall('private_set_proxy', { proxy: p }); await privLoadStatus(); }
      else {
        priv.status.custom = { kind: p.kind, host: p.host, port: p.port, user: p.user, has_pass: !!p.pass };
        priv.status.proxy = `${p.kind}://${p.host}:${p.port}`;
        priv.status.mode = 'proxy';
      }
      form.dataset.filled = '';
      privRenderPop();
      privSyncStatus();
      privToast(t('private.proxySaved', { proxy: priv.status.proxy || p.host }));
    } catch (err) {
      priv.test = { state: 'err', pane: 'proxy', err: String(err) };
      privRenderTest();
    } finally { btn.disabled = false; }
  };
  form.addEventListener('keydown', (e) => { if (e.key !== 'Escape') e.stopPropagation(); }); // typing must not trigger browser shortcuts
}

function privClosePop() {
  const pop = document.getElementById('private-pop');
  if (pop && !pop.hidden) pop.hidden = true;
}

/* ---------- gate overlay (cookie question / HTTPS interstitial) ---------- */
function privOverlay() {
  if (priv.el) return priv.el;
  const el = document.createElement('div');
  el.className = 'private-gate';
  el.hidden = true;
  el.setAttribute('role', 'alertdialog');
  el.setAttribute('aria-modal', 'true');
  el.setAttribute('aria-labelledby', 'pg-title');
  document.getElementById('viewport').append(el);
  priv.el = el;
  return el;
}

function privCookieCard(h) {
  return `
    <div class="pg-card cookies">
      <div class="pg-orb" aria-hidden="true">
        <i class="pg-crumb c1"></i><i class="pg-crumb c2"></i><i class="pg-crumb c3"></i>
        <span data-icon="cookie"></span>
      </div>
      <h2 id="pg-title">${t('private.cookieTitle', { host: `<b class="pg-host">${privEsc(h.host)}</b>` })}</h2>
      <p class="pg-sub">${privEsc(t('private.cookieSub'))}</p>
      <div class="pg-flow" aria-hidden="true">
        <span class="pg-node"><span data-icon="vault"></span></span>
        <span class="pg-arrow"><i></i><i></i><i></i></span>
        <span class="pg-node priv"><span data-icon="mask"></span></span>
      </div>
      <div class="pg-site"><span data-icon="globe"></span>${privEsc(t('private.cookieSite', { site: h.site || h.host }))}</div>
      ${priv.status.mode === 'tor' ? `<div class="pg-torwarn"><span data-icon="onion"></span>${privEsc(t('private.cookieTorWarn'))}</div>` : ''}
      <label class="pg-check">
        <input type="checkbox" id="pg-remember" ${priv.remember ? 'checked' : ''} />
        <i class="pg-box" aria-hidden="true"><span data-icon="check"></span></i>
        <span>${privEsc(t('private.cookieRemember'))}</span>
      </label>
      <div class="pg-actions">
        <button class="pg-btn ghost" type="button" data-act="skip">${privEsc(t('private.cookieSkip'))}</button>
        <button class="pg-btn primary" type="button" data-act="import"><span class="btn-text">${privEsc(t('private.cookieImport'))}</span><span class="spinner"></span></button>
      </div>
    </div>`;
}

function privHttpsCard(h) {
  const rest = h.url.slice(h.url.indexOf(h.host) + h.host.length);
  return `
    <div class="pg-card https">
      <div class="pg-orb warn" aria-hidden="true"><span data-icon="unlock"></span></div>
      <h2 id="pg-title">${privEsc(t('private.httpsTitle'))}</h2>
      <p class="pg-sub">${privEsc(t('private.httpsSub', { host: h.host }))}</p>
      <div class="pg-url" title="${privEsc(h.url)}"><span class="pg-scheme">http://</span><b>${privEsc(h.host)}</b><span class="pg-rest">${privEsc(rest === '/' ? '' : rest)}</span></div>
      <div class="pg-actions">
        <button class="pg-btn primary" type="button" data-act="back">${privEsc(t('private.httpsBack'))}</button>
        <button class="pg-btn danger" type="button" data-act="http">${privEsc(t('private.httpsProceed'))}</button>
      </div>
      <small class="pg-note">${privEsc(t('private.httpsNote'))}</small>
    </div>`;
}

function privRender(id) {
  const el = privOverlay();
  const h = priv.holds.get(id);
  if (!h) { el.hidden = true; priv.shownKey = null; return; }
  const key = `${id}|${h.kind}|${h.url}|${currentLang()}`;
  if (priv.shownKey === key && !el.hidden) return;
  priv.shownKey = key;
  priv.busy = false;
  el.dataset.kind = h.kind;
  el.innerHTML = h.kind === 'cookies' ? privCookieCard(h) : privHttpsCard(h);
  hydrateIcons(el);
  el.hidden = false;
  el.querySelectorAll('[data-act]').forEach((b) => { b.onclick = () => privAct(id, b.dataset.act); });
  const rem = el.querySelector('#pg-remember');
  if (rem) rem.onchange = () => { priv.remember = rem.checked; };
  requestAnimationFrame(() => { const f = el.querySelector('.pg-btn.primary'); if (f) f.focus(); });
}

/* Called by app.js' showActiveNative(): true while the tab's page is held back */
function privateHoldsTab(id) {
  if (!IS_PRIVATE) return false;
  privRender(id);
  return priv.holds.has(id);
}

function privRelease(id) {
  priv.holds.delete(id);
  priv.shownKey = null;
  showActiveNative();
}

function privHold(id, hold) {
  priv.holds.set(id, hold);
  const tab = getTab(id);
  if (tab) {
    tab.url = hold.url;
    tab.loading = false;
    tab.titled = false;
    tab.title = hold.host || hostOf(hold.url) || hold.url;
  }
  priv.shownKey = null;
  if (id === activeId) syncChrome();
  renderTabs();
  showActiveNative();
}

async function privAct(id, act) {
  const h = priv.holds.get(id);
  if (!h || priv.busy) return;
  const tab = getTab(id);
  if (act === 'import' || act === 'skip') {
    const importing = act === 'import';
    const btn = priv.el.querySelector(`[data-act="${act}"]`);
    priv.busy = true;
    if (importing && btn) { btn.classList.add('busy'); btn.querySelector('.btn-text').textContent = t('private.cookieBusy'); priv.el.querySelector('.pg-card').classList.add('flowing'); }
    priv.el.querySelectorAll('.pg-btn').forEach((b) => { b.disabled = true; });
    let res = null;
    try {
      res = TAURI
        ? await privCall('private_cookie_decide', { id, import: importing, remember: priv.remember })
        : await new Promise((r) => setTimeout(() => r({ imported: importing ? 14 : 0 }), importing ? 900 : 150));
    } catch (err) {
      res = { imported: 0, error: String(err) };
    }
    if (priv.remember) priv.status.cookie_default = importing;
    if (importing && res) privToastImport(h.host, res.imported, res.error);
    if (tab) tab.loading = !!TAURI;
    privRelease(id);
    if (id === activeId) syncChrome();
    renderTabs();
  } else if (act === 'back') {
    let url = null;
    try { url = await privCall('private_https_back', { id }); } catch {}
    if (tab) { tab.url = url || ''; tab.title = url ? hostOf(url) : t('tab.new'); tab.titled = false; tab.loading = false; }
    privRelease(id);
    syncChrome();
    renderTabs();
  } else if (act === 'http') {
    if (tab) tab.loading = !!TAURI;
    privRelease(id);
    if (TAURI) invoke('private_https_allow', { id });
    syncChrome();
    renderTabs();
  }
}

async function privCancel(id) {
  const h = priv.holds.get(id);
  if (!h) return;
  if (h.kind === 'https') return privAct(id, 'back');
  let url = null;
  try { url = await privCall('private_cookie_cancel', { id }); } catch {}
  const tab = getTab(id);
  if (tab) { tab.url = url || ''; tab.title = url ? hostOf(url) : t('tab.new'); tab.titled = false; tab.loading = false; }
  privRelease(id);
  syncChrome();
  renderTabs();
}

/* ---------- toast: the Dynamic Island briefly shows the message ---------- */
let privToastTimer = 0;
function privToast(text, kind = '') {
  const island = document.getElementById('island');
  let el = document.getElementById('island-note');
  if (!el) {
    el = document.createElement('div');
    el.id = 'island-note';
    el.className = 'island-note';
    el.setAttribute('role', 'status');
    island.append(el);
  }
  el.className = `island-note ${kind}`;
  el.innerHTML = `<span data-icon="${kind === 'err' ? 'warn' : 'cookie'}"></span><span></span>`;
  el.lastChild.textContent = text;
  el.title = text;
  hydrateIcons(el);
  island.classList.remove('noting');
  void island.offsetWidth;
  island.classList.add('noting');
  clearTimeout(privToastTimer);
  privToastTimer = setTimeout(() => island.classList.remove('noting'), 3400);
}

function privToastImport(host, n, err) {
  if (err) privToast(t('private.importFailed', { err: localizeError(err) }), 'err');
  else privToast(t(n ? 'private.imported' : 'private.importedNone', { n, host }));
}

/* ---------- intro: the mask bubble glides into the badge ---------- */
function privateIntro() {
  const hero = document.getElementById('private-hero');
  if (hero) { hero.classList.remove('in'); void hero.offsetWidth; hero.classList.add('in'); }
}

/* ---------- boot ---------- */
function setupPrivate() {
  if (!IS_PRIVATE) return;
  const syncTexts = () => {
    document.title = 'PopBro – ' + t('private.badge');
    document.getElementById('url').placeholder = t('private.urlPlaceholder'); // no AI in private windows
  };
  syncTexts();
  privSetupPop();
  document.getElementById('private-badge').addEventListener('click', (e) => {
    e.stopPropagation();
    const pop = document.getElementById('private-pop');
    if (pop.hidden) privOpenPop(); else privClosePop();
  });
  document.addEventListener('click', (e) => {
    const pop = document.getElementById('private-pop');
    if (!pop.hidden && !pop.contains(e.target)) privClosePop();
  });
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    privClosePop();
    if (priv.holds.has(activeId)) privCancel(activeId);
  });
  // the popover covers the page like the menu: hide native views meanwhile
  const pop = document.getElementById('private-pop');
  new MutationObserver(() => {
    pickerSources.private = !pop.hidden;
    setPickerOpen(pickerSources.main || pickerSources.private);
  }).observe(pop, { attributes: true, attributeFilter: ['hidden'] });
  document.addEventListener('popbro-lang-change', () => {
    syncTexts();
    privSyncStatus();
    if (!pop.hidden) privRenderPop();
    priv.shownKey = null;
    if (priv.holds.has(activeId)) privRender(activeId);
  });

  if (TAURI) {
    onNative('private-cookie-ask', ({ payload: { id, url, host, site } }) => privHold(id, { kind: 'cookies', url, host, site }));
    onNative('private-https-failed', ({ payload: { id, url, host } }) => privHold(id, { kind: 'https', url, host }));
    onNative('private-tab-ready', ({ payload: { id } }) => { if (id === activeId || (typeof splitIsMember === 'function' && splitIsMember(id))) showActiveNative(); });
    onNative('private-tor', ({ payload }) => { priv.status.tor = payload; privOnTor(); });
    onNative('private-cookies-imported', ({ payload: { id, count, error } }) => {
      const tab = getTab(id);
      privToastImport(hostOf(tab ? tab.url : '') || '', count, error);
    });
  }
  privLoadStatus();

  // Preview triggers: ?cookiedemo=1 / ?httpsdemo=1 / ?privpop=1
  // &netdemo=proxy | tor-bootstrap | tor-ready | tor-missing | tor-walk
  const q = new URLSearchParams(location.search);
  const nd = q.get('netdemo');
  if (!TAURI && nd) {
    if (nd === 'proxy') {
      priv.status = { ...priv.status, mode: 'proxy', proxy: 'socks5://vpn.example.net:1080', custom: { kind: 'socks5', host: 'vpn.example.net', port: 1080, user: 'michi', has_pass: true } };
      priv.test = { state: 'ok', pane: 'proxy', ip: '203.0.113.24', loc: 'CH', ms: 64 };
    } else if (nd.startsWith('tor')) {
      const tor = {
        'tor-bootstrap': { phase: 'starting', progress: 45, summary: 'Loading relay descriptors', source: 'bundled', version: '16.0.4', installed: true },
        'tor-ready': { phase: 'ready', progress: 100, source: 'bundled', version: '16.0.4', installed: true, socks_port: 41237 },
        'tor-missing': { phase: 'missing', progress: 0 },
        'tor-walk': { phase: 'missing', progress: 0 },
      }[nd] || { phase: 'missing', progress: 0 };
      priv.status = { ...priv.status, mode: 'tor', strict: true, tor };
      if (nd === 'tor-ready') priv.test = { state: 'ok', pane: 'tor', ip: '185.220.101.47', loc: 'NL', ms: 812 };
      if (nd === 'tor-walk') setTimeout(() => privTorAct('download'), 600);
    }
    privSyncStatus();
  }
  if (!TAURI && (q.get('cookiedemo') === '1' || q.get('httpsdemo') === '1' || q.get('privpop') === '1')) {
    setTimeout(() => {
      if (q.get('cookiedemo') === '1') privHold(activeId, { kind: 'cookies', url: 'https://mail.google.com/mail/u/0/', host: 'mail.google.com', site: 'google.com' });
      if (q.get('httpsdemo') === '1') privHold(activeId, { kind: 'https', url: 'http://neverssl.com/online/', host: 'neverssl.com' });
      if (q.get('privpop') === '1') privOpenPop();
    }, 300);
  }
}

setupPrivate();
