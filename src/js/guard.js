// Script guard ("Script-Schutz") UI: stats section in the shield popover and
// the warning interstitial shown before a risky page loads. Backend:
// src-tauri/src/scriptguard.rs. Loaded after app.js (uses getTab, activeId,
// syncChrome, renderTabs, showActiveNative, hostOf, invoke).

registerStrings('de', {
  'guard.title': 'Script-Schutz',
  'guard.stateOn': 'Prüft JavaScript, bevor es läuft',
  'guard.stateOff': 'Ausgeschaltet',
  'guard.site': 'Schutz auf {host}',
  'guard.siteOn': 'Tracker-Blocker + Script-Schutz aktiv',
  'guard.siteOff': 'Aus für diese Seite – falls sie sonst nicht lädt',
  'guard.stats': 'Geprüfte Skripte: {scanned} · Blockiert: {blocked}',
  'guard.unchecked': '{n} nicht geprüft (Zeitlimit / zu groß)',
  'guard.noFindings': 'Keine auffälligen Skripte.',
  'guard.noPage': 'Öffne eine Seite, um ihre Skripte zu prüfen.',
  'guard.level.blocked': 'blockiert',
  'guard.level.warn': 'verdächtig',
  'guard.cat.miner': 'Krypto-Miner',
  'guard.cat.skimmer': 'Kartendaten-Skimmer',
  'guard.cat.keylogger': 'Keylogger',
  'guard.cat.clipboard': 'Zwischenablage-Diebstahl',
  'guard.cat.scam': 'Betrugsmasche',
  'guard.cat.redirect': 'Schadhafte Umleitung',
  'guard.cat.obfuscation': 'Stark verschleierter Code',
  'guard.warnTitle': 'Diese Seite wirkt gefährlich',
  'guard.warnSub': 'PopBro hat die Seite angehalten, bevor sie geladen wurde. Nichts von ihr wurde ausgeführt.',
  'guard.reasons': 'Warum?',
  'guard.back': 'Zurück',
  'guard.proceed': 'Trotzdem öffnen',
  'guard.proceedHint': 'Nur wenn du der Adresse sicher vertraust.',
  'guard.note': 'Heuristische Prüfung – sie kann sich irren.',
  'guard.reason.data_url': 'Die Seite steckt komplett in der Adresse (data:-URL) – ein typischer Phishing-Trick.',
  'guard.reason.javascript_url': 'Die Adresse führt direkt Code aus (javascript:).',
  'guard.reason.userinfo_trick': 'Die Adresse täuscht mit „{detail}@…“ eine andere Seite vor.',
  'guard.reason.userinfo': 'Die Adresse enthält Anmeldedaten vor dem Hostnamen.',
  'guard.reason.ip_login': 'Anmeldeseite auf einer nackten IP-Adresse ({detail}) statt einer Domain.',
  'guard.reason.ip_host': 'Die Seite nutzt eine IP-Adresse statt einer Domain.',
  'guard.reason.idn_lookalike': 'Die Adresse imitiert „{detail}“ mit ähnlich aussehenden Sonderzeichen.',
  'guard.reason.idn_mixed': 'Die Adresse mischt Schriftsysteme ({detail}).',
  'guard.reason.typosquat': 'Die Adresse ähnelt „{detail}“, ist es aber nicht (Tippfehler-Domain).',
  'guard.reason.brand_subdomain': '„{detail}“ steht nur als Tarnung vorne in der Adresse – die echte Seite ist eine andere.',
  'guard.reason.brand_combo': 'Die Domain kombiniert „{detail}“ mit Wörtern wie Login/Support – typisch für Phishing.',
  'guard.reason.deep_subdomain': 'Ungewöhnlich verschachtelte Adresse mit Anmelde-Begriffen.',
});

registerStrings('en', {
  'guard.title': 'Script guard',
  'guard.stateOn': 'Checks JavaScript before it runs',
  'guard.stateOff': 'Turned off',
  'guard.site': 'Protection on {host}',
  'guard.siteOn': 'Tracker blocker + script guard active',
  'guard.siteOff': 'Off for this site – use if it does not load otherwise',
  'guard.stats': 'Scripts checked: {scanned} · Blocked: {blocked}',
  'guard.unchecked': '{n} not checked (timeout / too large)',
  'guard.noFindings': 'No suspicious scripts.',
  'guard.noPage': 'Open a page to check its scripts.',
  'guard.level.blocked': 'blocked',
  'guard.level.warn': 'suspicious',
  'guard.cat.miner': 'Crypto miner',
  'guard.cat.skimmer': 'Card skimmer',
  'guard.cat.keylogger': 'Keylogger',
  'guard.cat.clipboard': 'Clipboard hijack',
  'guard.cat.scam': 'Scam',
  'guard.cat.redirect': 'Malicious redirect',
  'guard.cat.obfuscation': 'Heavily obfuscated code',
  'guard.warnTitle': 'This page looks dangerous',
  'guard.warnSub': 'PopBro stopped the page before it loaded. Nothing from it has run.',
  'guard.reasons': 'Why?',
  'guard.back': 'Go back',
  'guard.proceed': 'Open anyway',
  'guard.proceedHint': 'Only if you really trust this address.',
  'guard.note': 'Heuristic check – it can be wrong.',
  'guard.reason.data_url': 'The whole page is hidden inside the address (data: URL) – a common phishing trick.',
  'guard.reason.javascript_url': 'The address runs code directly (javascript:).',
  'guard.reason.userinfo_trick': 'The address fakes another site with “{detail}@…”.',
  'guard.reason.userinfo': 'The address contains credentials before the host name.',
  'guard.reason.ip_login': 'Login page on a bare IP address ({detail}) instead of a domain.',
  'guard.reason.ip_host': 'The page uses an IP address instead of a domain.',
  'guard.reason.idn_lookalike': 'The address imitates “{detail}” using look-alike characters.',
  'guard.reason.idn_mixed': 'The address mixes writing systems ({detail}).',
  'guard.reason.typosquat': 'The address resembles “{detail}” but is not it (typo domain).',
  'guard.reason.brand_subdomain': '“{detail}” is only a disguise at the start of the address – the real site is another one.',
  'guard.reason.brand_combo': 'The domain combines “{detail}” with words like login/support – typical for phishing.',
  'guard.reason.deep_subdomain': 'Unusually nested address with login words.',
});

const guard = {
  on: true,
  stats: new Map(), // tab id -> { scanned, blocked, unchecked, findings }
  warnings: new Map(), // tab id -> { url, reasons }
  el: null,
  shownFor: null,
  siteOff: new Map(), // host -> protection turned off for that site
};

const GUARD_DEMO_STATS = {
  scanned: 37, blocked: 1, unchecked: 2,
  findings: [
    { host: 'cdn-stats-analytics.top', category: 'skimmer', level: 'blocked', rule: 'image_beacon' },
    { host: 'static.adnet-delivery.com', category: 'obfuscation', level: 'warn', rule: 'eval_decoded' },
  ],
};

const guardEsc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

/* ---------- shield popover section ---------- */
function guardStatsFor(t) {
  if (!t || !t.url) return null;
  if (!TAURI) return GUARD_DEMO_STATS;
  return guard.stats.get(t.id) || { scanned: 0, blocked: 0, unchecked: 0, findings: [] };
}

function guardRenderSection() {
  const box = document.getElementById('guard-section');
  if (!box) return;
  const s = guardStatsFor(getTab(activeId));
  let body;
  if (!guard.on) body = '';
  else if (!s) body = `<div class="menu-empty">${guardEsc(t('guard.noPage'))}</div>`;
  else {
    const rows = s.findings.slice(0, 4).map((f) => `
      <div class="guard-finding ${f.level}" title="${guardEsc(f.host)}${f.rule ? ' · ' + guardEsc(f.rule) : ''}">
        <i></i><span class="gf-host">${guardEsc(f.host)}</span>
        <span class="gf-cat">${guardEsc(t('guard.cat.' + f.category))}</span>
      </div>`).join('');
    body = `
      <div class="guard-stats${s.blocked ? ' has-blocked' : ''}">${guardEsc(t('guard.stats', { scanned: s.scanned, blocked: s.blocked }))}</div>
      ${s.unchecked ? `<div class="guard-unchecked">${guardEsc(t('guard.unchecked', { n: s.unchecked }))}</div>` : ''}
      <div class="guard-findings">${rows || `<div class="menu-empty">${guardEsc(t('guard.noFindings'))}</div>`}</div>`;
  }
  const tab = getTab(activeId);
  const host = tab && /^https?:/i.test(tab.url || '') ? hostOf(tab.url).replace(/:\d+$/, '') : '';
  const showSite = host && !IS_PRIVATE;
  if (showSite && TAURI && !guard.siteOff.has(host)) {
    guard.siteOff.set(host, false);
    invoke('site_shield_get', { host }).then((off) => { if (off) { guard.siteOff.set(host, true); guardRenderSection(); } }).catch(() => {});
  }
  const siteOn = !guard.siteOff.get(host);
  const siteRow = showSite ? `
    <label class="shield-toggle guard-toggle">
      <span class="shield-toggle-text"><b>${guardEsc(t('guard.site', { host }))}</b><small>${guardEsc(t(siteOn ? 'guard.siteOn' : 'guard.siteOff'))}</small></span>
      <input type="checkbox" id="guard-site-switch" ${siteOn ? 'checked' : ''} />
      <i class="switch" aria-hidden="true"></i>
    </label>` : '';
  box.innerHTML = `
    <div class="menu-sep"></div>
    ${body}
    ${siteRow}
    <label class="shield-toggle guard-toggle">
      <span class="shield-toggle-text"><b>${guardEsc(t('guard.title'))}</b><small>${guardEsc(t(guard.on ? 'guard.stateOn' : 'guard.stateOff'))}</small></span>
      <input type="checkbox" id="guard-switch" ${guard.on ? 'checked' : ''} />
      <i class="switch" aria-hidden="true"></i>
    </label>`;
  const siteSw = box.querySelector('#guard-site-switch');
  if (siteSw) siteSw.addEventListener('change', async (e) => {
    const off = !e.target.checked;
    guard.siteOff.set(host, off);
    guardRenderSection();
    if (!TAURI) return;
    try { await TAURI.core.invoke('site_shield_set', { host, off }); invoke('tab_reload', { id: tab.id }); }
    catch (err) { console.warn('site_shield_set', err); guard.siteOff.delete(host); guardRenderSection(); }
  });
  box.querySelector('#guard-switch').addEventListener('change', async (e) => {
    guard.on = e.target.checked;
    guardRenderSection();
    if (TAURI) invoke('guard_set_enabled', { enabled: guard.on });
  });
}

/* ---------- warning interstitial ---------- */
function guardBuildOverlay() {
  const el = document.createElement('div');
  el.className = 'guard-warning';
  el.hidden = true;
  el.setAttribute('role', 'alertdialog');
  el.setAttribute('aria-modal', 'true');
  el.setAttribute('aria-labelledby', 'guard-warn-title');
  document.getElementById('viewport').append(el);
  return el;
}

function guardRenderOverlay(id) {
  const w = guard.warnings.get(id);
  if (!guard.el) guard.el = guardBuildOverlay();
  const el = guard.el;
  if (!w) {
    el.hidden = true;
    guard.shownFor = null;
    return;
  }
  if (guard.shownFor === id && !el.hidden) return;
  guard.shownFor = id;
  const host = hostOf(w.url) || w.url;
  const reasons = (w.reasons || []).map((r) =>
    `<li><span data-icon="warn"></span><span>${guardEsc(t('guard.reason.' + r.code, { detail: r.detail }))}</span></li>`).join('');
  const canProceed = /^https?:/i.test(w.url);
  el.innerHTML = `
    <div class="guard-card">
      <div class="guard-orb" aria-hidden="true"><span data-icon="warn"></span></div>
      <h2 id="guard-warn-title">${guardEsc(t('guard.warnTitle'))}</h2>
      <p class="guard-sub">${guardEsc(t('guard.warnSub'))}</p>
      <div class="guard-url" title="${guardEsc(w.url)}"><span data-icon="lock"></span><b>${guardEsc(host)}</b><span class="guard-url-rest">${guardEsc(w.url.slice(w.url.indexOf(host) + host.length) || '')}</span></div>
      <div class="guard-why">${guardEsc(t('guard.reasons'))}</div>
      <ul class="guard-reasons">${reasons}</ul>
      <div class="guard-actions">
        <button class="menu-btn guard-back" type="button">${guardEsc(t('guard.back'))}</button>
        ${canProceed ? `<button class="guard-proceed" type="button" title="${guardEsc(t('guard.proceedHint'))}">${guardEsc(t('guard.proceed'))}</button>` : ''}
      </div>
      <small class="guard-note">${guardEsc(t('guard.note'))}</small>
    </div>`;
  if (typeof hydrateIcons === 'function') hydrateIcons(el);
  el.hidden = false;
  el.querySelector('.guard-back').onclick = () => guardBack(id);
  const p = el.querySelector('.guard-proceed');
  if (p) p.onclick = () => guardProceed(id, w.url);
  requestAnimationFrame(() => el.querySelector('.guard-back').focus());
}

/* Called by app.js' showActiveNative(): syncs the interstitial to the active
   tab and returns true while that tab's page must stay hidden. */
function guardHoldsTab(id) {
  guardRenderOverlay(id);
  return guard.warnings.has(id);
}

function guardDismiss(id) {
  guard.warnings.delete(id);
  guard.shownFor = null;
  showActiveNative();
}

async function guardBack(id) {
  let url = null;
  if (TAURI) { try { url = await TAURI.core.invoke('guard_back', { id }); } catch {} }
  const tab = getTab(id);
  if (tab) {
    tab.url = url || '';
    tab.title = url ? (hostOf(url) || url) : 'Neuer Tab';
    tab.titled = false;
    tab.loading = false;
  }
  guardDismiss(id);
  syncChrome();
  renderTabs();
}

async function guardProceed(id, url) {
  const tab = getTab(id);
  if (tab) { tab.url = url; tab.loading = !!TAURI; }
  guardDismiss(id);
  if (TAURI) invoke('guard_proceed', { id, url });
  syncChrome();
  renderTabs();
}

function guardWarn(id, url, reasons) {
  guard.warnings.set(id, { url, reasons });
  const tab = getTab(id);
  if (tab) {
    tab.url = url;
    tab.loading = false;
    if (!tab.titled) tab.title = hostOf(url) || url;
  }
  guard.shownFor = null;
  if (id === activeId) syncChrome();
  renderTabs();
  showActiveNative();
}

/* ---------- boot ---------- */
async function setupGuard() {
  if (TAURI) {
    try { const s = await TAURI.core.invoke('guard_status'); if (s) guard.on = s.enabled; } catch {}
    onNative('guard-stats', ({ payload }) => {
      guard.stats.set(payload.id, payload);
      const pop = document.getElementById('shield-pop');
      if (payload.id === activeId && pop && !pop.hidden) guardRenderSection();
    });
    onNative('guard-warning', ({ payload: { id, url, reasons } }) => guardWarn(id, url, reasons));
  }
  const pop = document.getElementById('shield-pop');
  if (pop) {
    new MutationObserver(() => { if (!pop.hidden) guardRenderSection(); })
      .observe(pop, { attributes: true, attributeFilter: ['hidden'] });
  }
  document.addEventListener('popbro-lang-change', () => {
    guardRenderSection();
    if (guard.shownFor != null) { const id = guard.shownFor; guard.shownFor = null; guardRenderOverlay(id); }
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && guard.warnings.has(activeId)) guardBack(activeId);
  });
  guardRenderSection();

  // Preview: ?guard=demo shows the interstitial once the (demo) vault is open.
  if (!TAURI && new URLSearchParams(location.search).get('guard') === 'demo') {
    const show = () => {
      if (document.documentElement.classList.contains('locked')) return false;
      guardWarn(activeId, 'https://www.xn--pypal-4ve.com/signin?session=8f2a', [
        { code: 'idn_lookalike', detail: 'paypal' },
      ]);
      return true;
    };
    if (!show()) {
      const mo = new MutationObserver(() => { if (show()) mo.disconnect(); });
      mo.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
    }
  }
}

setupGuard();
