// Private window UI: "Privat" badge + settings popover (DoH provider), the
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
  status: { mode: 'doh', doh: 'cloudflare', cookie_default: null, proxy: null },
  remember: false,
  busy: false,
};

const privEsc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const privProvName = (code) => (PRIV_PROVIDERS.find((p) => p.code === code) || PRIV_PROVIDERS[0]).name;
const privCall = (cmd, args) => (TAURI ? TAURI.core.invoke(cmd, args) : Promise.resolve(null));

/* ---------- status: badge, island, start page ---------- */
function privDnsLabel() {
  const s = priv.status;
  return s.mode === 'proxy' && s.proxy ? t('private.viaProxy', { proxy: s.proxy }) : t('private.dohVia', { provider: privProvName(s.doh) });
}

function privSyncStatus() {
  const label = privDnsLabel();
  const tile = document.getElementById('tile-private-dns');
  if (tile) tile.textContent = label;
  const ph = document.getElementById('ph-dns');
  if (ph) ph.textContent = label;
  const enc = document.getElementById('island-enc');
  if (enc) enc.title = label;
}

async function privLoadStatus() {
  if (!TAURI) { privSyncStatus(); return; }
  try { const s = await privCall('private_status'); if (s) priv.status = s; } catch (e) { console.warn('private_status', e); }
  privSyncStatus();
}

/* ---------- settings popover ---------- */
function privRenderPop() {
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
  const s = priv.status;
  document.getElementById('pp-note').textContent = s.mode === 'proxy' && s.proxy
    ? t('private.proxyNote', { proxy: s.proxy })
    : t('private.dnsNote', { provider: privProvName(s.doh) });
  box.classList.toggle('disabled', s.mode === 'proxy');
  const cd = s.cookie_default;
  document.getElementById('pp-cookies').textContent = t(cd == null ? 'private.cookiesAsk' : cd ? 'private.cookiesAlways' : 'private.cookiesNever');
}

function privOpenPop() {
  const pop = document.getElementById('private-pop');
  if (typeof closeMenu === 'function') closeMenu();
  if (typeof closeShield === 'function') closeShield();
  privRenderPop();
  const btn = document.getElementById('private-badge');
  const r = btn.getBoundingClientRect();
  pop.style.top = `${r.bottom + 10}px`;
  if (document.documentElement.dir === 'rtl') { pop.style.right = `${Math.max(8, innerWidth - r.right)}px`; pop.style.left = 'auto'; }
  else { pop.style.left = `${Math.max(8, r.left)}px`; pop.style.right = 'auto'; }
  pop.hidden = false;
  privLoadStatus().then(() => { if (!pop.hidden) privRenderPop(); });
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
    const open = !pop.hidden;
    if (open !== pickerOpen) { pickerOpen = open; showActiveNative(); }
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
    onNative('private-cookies-imported', ({ payload: { id, count, error } }) => {
      const tab = getTab(id);
      privToastImport(hostOf(tab ? tab.url : '') || '', count, error);
    });
  }
  privLoadStatus();

  // Preview triggers: ?cookiedemo=1 / ?httpsdemo=1 / ?privpop=1
  const q = new URLSearchParams(location.search);
  if (!TAURI && (q.get('cookiedemo') === '1' || q.get('httpsdemo') === '1' || q.get('privpop') === '1')) {
    setTimeout(() => {
      if (q.get('cookiedemo') === '1') privHold(activeId, { kind: 'cookies', url: 'https://mail.google.com/mail/u/0/', host: 'mail.google.com', site: 'google.com' });
      if (q.get('httpsdemo') === '1') privHold(activeId, { kind: 'https', url: 'http://neverssl.com/online/', host: 'neverssl.com' });
      if (q.get('privpop') === '1') privOpenPop();
    }, 300);
  }
}

setupPrivate();
