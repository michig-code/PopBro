// PopBro settings page (popbro://settings): typical browser settings, history,
// saved passwords and data import from other browsers. Rendered by the UI
// webview inside the viewport; the native tab view is hidden meanwhile.
// Preferences live encrypted in the vault (settings_get / settings_set).

const SETTINGS_URL = 'popbro://settings';
const SEARCH_URLS = {
  duckduckgo: 'https://duckduckgo.com/?q=%s',
  google: 'https://www.google.com/search?q=%s',
  bing: 'https://www.bing.com/search?q=%s',
  brave: 'https://search.brave.com/search?q=%s',
  startpage: 'https://www.startpage.com/do/search?q=%s',
  ecosia: 'https://www.ecosia.org/search?q=%s',
  qwant: 'https://www.qwant.com/?q=%s',
};
const SEARCH_NAMES = { duckduckgo: 'DuckDuckGo', google: 'Google', bing: 'Bing', brave: 'Brave Search', startpage: 'Startpage', ecosia: 'Ecosia', qwant: 'Qwant' };

/* Current preferences (filled after unlock). Defaults apply for missing keys. */
let pbPrefs = {};
const PREF_DEFAULTS = {
  search_engine: 'duckduckgo', startup: 'newtab', home_url: '', zoom: 1, autolock_min: 0,
  history_enabled: true, clear_history_on_exit: false, download_ask: false, download_popup: true,
  perm_camera: 'ask', perm_microphone: 'ask', perm_geolocation: 'ask', perm_notifications: 'ask', perm_clipboard: 'ask',
};
const pref = (k) => (pbPrefs[k] !== undefined ? pbPrefs[k] : PREF_DEFAULTS[k]);

/* Search URL for typed text (used by normalizeInput in app.js) */
function searchUrlFor(q) {
  const eng = pref('search_engine');
  const tpl = eng === 'custom' && pbPrefs.search_custom ? pbPrefs.search_custom : SEARCH_URLS[eng] || SEARCH_URLS.duckduckgo;
  return tpl.replace('%s', encodeURIComponent(q));
}

// popbro://game is a real tab page (error-page mini game), not a UI page
const GAME_URL = 'popbro://game';
function isInternalUrl(url) { return typeof url === 'string' && url.startsWith('popbro://') && url !== GAME_URL; }

async function loadPrefs() {
  try { pbPrefs = (await call('settings_get')) || {}; } catch { pbPrefs = {}; }
  syncSearchPlaceholder();
}

async function savePrefs(patch) {
  try {
    pbPrefs = (await call('settings_set', { patch })) || pbPrefs;
    setToast(tr('set.saved'));
    return true;
  } catch (err) {
    setToast(localizeError(err), true);
    return false;
  }
}

function syncSearchPlaceholder() {
  const eng = pref('search_engine');
  const name = eng === 'custom' ? tr('set.searchCustom') : SEARCH_NAMES[eng] || 'DuckDuckGo';
  const inp = document.querySelector('.start-search input');
  if (inp && !IS_PRIVATE) inp.placeholder = tr('set.searchWith', { name });
}

/* ---------- start-up: what the first tab(s) show ---------- */
function startupTabs() {
  if (IS_PRIVATE) return [];
  const mode = pref('startup');
  if (mode === 'restore' && Array.isArray(pbPrefs.last_session) && pbPrefs.last_session.length) return pbPrefs.last_session.slice(0, 30);
  if (mode === 'home' && pbPrefs.home_url) return [pbPrefs.home_url];
  return [];
}

/* remember open tabs for "continue where you left off" (only when chosen) */
let sessionTimer = 0;
let lastSessionJson = '';
function rememberSession() {
  if (IS_PRIVATE || pref('startup') !== 'restore' || isLocked()) return;
  clearTimeout(sessionTimer);
  sessionTimer = setTimeout(() => {
    const urls = tabs.map((t) => t.url).filter((u) => /^https?:\/\//i.test(u || '') && u.length <= 4000).slice(0, 60);
    const json = JSON.stringify(urls);
    if (json === lastSessionJson || !TAURI) return;
    lastSessionJson = json;
    TAURI.core.invoke('settings_set', { patch: { last_session: urls } }).then((p) => { if (p) pbPrefs = p; }).catch(() => {});
  }, 2000);
}

/* ---------- history recording (normal window only) ---------- */
function recordHistory(t) {
  if (IS_PRIVATE || !TAURI || !t || !/^https?:\/\//i.test(t.url || '')) return;
  if (!pref('history_enabled')) return;
  TAURI.core.invoke('history_add', { url: t.url, title: t.titled ? t.title : '' }).catch(() => {});
}

/* ---------- small helpers ---------- */
const sEsc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
let toastTimer = 0;
function setToast(text, err = false) {
  const el = document.getElementById('set-toast');
  if (!el) return;
  el.textContent = text;
  el.className = 'set-toast show' + (err ? ' err' : '');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.className = 'set-toast'; }, err ? 4200 : 1600);
}
function fmtDate(secs) {
  try { return new Date(secs * 1000).toLocaleString(currentLocale(), { dateStyle: 'medium', timeStyle: 'short' }); } catch { return ''; }
}
function favicon(url) {
  try { return `https://icons.duckduckgo.com/ip3/${new URL(url).host}.ico`; } catch { return ''; }
}

/* ---------- page skeleton ---------- */
const SET_SECTIONS = [
  { id: 'general', icon: 'gear' },
  { id: 'privacy', icon: 'shield' },
  { id: 'perms', icon: 'lock' },
  { id: 'downloads', icon: 'folder' },
  { id: 'look', icon: 'palette' },
  { id: 'bookmarks', icon: 'bookmark' },
  { id: 'history', icon: 'tabs' },
  { id: 'passwords', icon: 'key' },
  { id: 'import', icon: 'vault' },
  { id: 'about', icon: 'spark' },
];
let setSection = 'general';
let setBuilt = false;

function buildSettings() {
  const root = document.getElementById('settings');
  root.innerHTML = `
    <aside class="set-nav glass">
      <div class="set-brand"><span data-icon="gear"></span><span data-i18n="set.title"></span></div>
      <label class="set-find"><span data-icon="search"></span><input id="set-find" type="text" spellcheck="false" data-i18n-placeholder="set.find" /></label>
      <nav id="set-nav-list">${SET_SECTIONS.map((s) => `<button class="set-nav-item" data-sec="${s.id}"><span data-icon="${s.icon}"></span><span data-i18n="set.sec.${s.id}"></span></button>`).join('')}</nav>
    </aside>
    <div class="set-main" id="set-main"></div>
    <div class="set-toast" id="set-toast" role="status"></div>`;
  hydrateIcons(root);
  applyI18n(root);
  root.querySelector('#set-nav-list').addEventListener('click', (e) => {
    const b = e.target.closest('.set-nav-item');
    if (b) showSection(b.dataset.sec);
  });
  root.querySelector('#set-find').addEventListener('input', (e) => filterSettings(e.target.value));
  setBuilt = true;
}

/* simple search over the visible labels of every section */
function filterSettings(q) {
  q = q.trim().toLowerCase();
  const main = document.getElementById('set-main');
  if (!q) { showSection(setSection); return; }
  main.innerHTML = '';
  SET_SECTIONS.forEach((s) => {
    const box = document.createElement('div');
    box.innerHTML = sectionHtml(s.id);
    applyI18n(box);
    const rows = [...box.querySelectorAll('.set-row, .set-card')].filter((r) => r.textContent.toLowerCase().includes(q));
    if (!rows.length) return;
    rows.forEach((r) => main.appendChild(r));
  });
  if (!main.children.length) main.innerHTML = `<div class="set-empty">${sEsc(tr('set.noMatch'))}</div>`;
  hydrateIcons(main);
  wireSection(main);
}

function openSettings(section) {
  if (section) setSection = section;
  const t = getTab(activeId);
  if (t && isInternalUrl(t.url)) { renderSettings(); return; }
  const existing = tabs.find((x) => x.url === SETTINGS_URL);
  if (existing) { activateTab(existing.id); renderSettings(); return; }
  if (t && !t.url) { navigate(SETTINGS_URL); return; }
  newTab(SETTINGS_URL);
}

/* called by app.js whenever the active tab is an internal page */
function renderSettings() {
  if (!setBuilt) buildSettings();
  showSection(setSection);
}

function showSection(id) {
  setSection = id;
  document.querySelectorAll('.set-nav-item').forEach((b) => b.classList.toggle('active', b.dataset.sec === id));
  const find = document.getElementById('set-find');
  if (find) find.value = '';
  const main = document.getElementById('set-main');
  main.innerHTML = sectionHtml(id);
  main.scrollTop = 0;
  hydrateIcons(main);
  applyI18n(main);
  wireSection(main);
  const loader = SECTION_LOADERS[id];
  if (loader) loader(main);
}

/* ---------- section markup ---------- */
const row = (title, desc, control, extra = '') => `<div class="set-row ${extra}"><div class="set-label"><b data-i18n="${title}"></b>${desc ? `<small data-i18n="${desc}"></small>` : ''}</div><div class="set-ctl">${control}</div></div>`;
const toggle = (key) => `<label class="set-switch"><input type="checkbox" data-pref="${key}" ${pref(key) ? 'checked' : ''}/><i class="switch"></i></label>`;
const select = (key, opts) => `<select class="set-select" data-pref="${key}">${opts.map(([v, label, raw]) => `<option value="${v}" ${String(pref(key)) === String(v) ? 'selected' : ''} ${raw ? '' : `data-i18n="${label}"`}>${raw ? sEsc(label) : ''}</option>`).join('')}</select>`;
const seg = (key) => `<div class="set-seg" data-seg="${key}">${['ask', 'allow', 'block'].map((v) => `<button data-v="${v}" class="${pref(key) === v ? 'on' : ''}" data-i18n="set.perm.${v}"></button>`).join('')}</div>`;
const head = (id) => `<header class="set-head"><h1 data-i18n="set.sec.${id}"></h1><p data-i18n="set.secSub.${id}"></p></header>`;

function sectionHtml(id) {
  switch (id) {
    case 'general': {
      const engines = Object.keys(SEARCH_NAMES).map((k) => [k, SEARCH_NAMES[k], true]).concat([['custom', 'set.searchCustom']]);
      return head(id) + `<div class="set-card">
        ${row('set.startup', 'set.startupSub', select('startup', [['newtab', 'set.startup.newtab'], ['restore', 'set.startup.restore'], ['home', 'set.startup.home']]))}
        ${row('set.home', 'set.homeSub', `<input class="set-input" data-pref-text="home_url" type="url" spellcheck="false" placeholder="https://…" value="${sEsc(pbPrefs.home_url || '')}"/>`)}
      </div><div class="set-card">
        ${row('set.search', 'set.searchSub', select('search_engine', engines))}
        ${row('set.searchCustomUrl', 'set.searchCustomSub', `<input class="set-input" data-pref-text="search_custom" type="url" spellcheck="false" placeholder="https://example.com/?q=%s" value="${sEsc(pbPrefs.search_custom || '')}"/>`, pref('search_engine') === 'custom' ? '' : 'hidden')}
      </div><div class="set-card">
        ${row('set.zoom', 'set.zoomSub', select('zoom', [0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2].map((z) => [z, `${Math.round(z * 100)} %`, true])))}
      </div>`;
    }
    case 'privacy':
      return head(id) + `<div class="set-card">
        ${row('set.shield', 'set.shieldSub', `<label class="set-switch"><input type="checkbox" id="set-shield" ${shieldOn ? 'checked' : ''}/><i class="switch"></i></label>`)}
        ${row('set.guard', 'set.guardSub', `<label class="set-switch"><input type="checkbox" id="set-guard" ${typeof guard === 'undefined' || guard.on ? 'checked' : ''}/><i class="switch"></i></label>`)}
      </div><div class="set-card">
        ${row('set.historyOn', 'set.historyOnSub', toggle('history_enabled'))}
        ${row('set.suggestWeb', 'set.suggestWebSub', `<label class="set-switch"><input type="checkbox" data-local="popbro.suggestWeb" ${localStorage.getItem('popbro.suggestWeb') !== '0' ? 'checked' : ''}/><i class="switch"></i></label>`)}
        ${row('set.clearOnExit', 'set.clearOnExitSub', toggle('clear_history_on_exit'))}
        ${row('set.autolock', 'set.autolockSub', select('autolock_min', [[0, 'set.autolock.off'], [5, '5 min', true], [10, '10 min', true], [15, '15 min', true], [30, '30 min', true], [60, '60 min', true]]))}
      </div><div class="set-card">
        <div class="set-card-title"><span data-icon="trash"></span><b data-i18n="set.clearTitle"></b></div>
        ${row('set.clearRange', '', select('_range', [[3600, 'set.range.hour'], [86400, 'set.range.day'], [604800, 'set.range.week'], [2419200, 'set.range.month'], [0, 'set.range.all']]))}
        <div class="set-checks">
          <label><input type="checkbox" id="clr-history" checked/><span data-i18n="set.clr.history"></span></label>
          <label><input type="checkbox" id="clr-cookies"/><span data-i18n="set.clr.cookies"></span></label>
          <label><input type="checkbox" id="clr-cache" checked/><span data-i18n="set.clr.cache"></span></label>
        </div>
        <div class="set-actions"><button class="set-btn danger" id="clr-go"><span data-icon="trash"></span><span data-i18n="set.clearBtn"></span></button></div>
      </div><div class="set-card" id="pin-card">
        ${row('pin.title', 'pin.setSub', `<span class="set-badge" id="pin-state"></span><button class="set-btn ghost" id="pin-toggle"></button>`)}
        <form class="set-pwform pin" id="pin-form" hidden autocomplete="off">
          <input class="set-input" id="pf-pw" type="password" data-i18n-placeholder="pin.curPw"/>
          <input class="set-input" id="pf-pin" type="password" inputmode="numeric" maxlength="8" data-i18n-placeholder="pin.new"/>
          <input class="set-input" id="pf-pin2" type="password" inputmode="numeric" maxlength="8" data-i18n-placeholder="pin.repeat"/>
          <button class="set-btn" type="submit"><span class="btn-text" data-i18n="pin.save"></span><span class="spinner"></span></button>
        </form>
        <p class="set-hint flush pin-hint" data-i18n="pin.hint"></p>
      </div><div class="set-card">
        ${row('set.pw', 'set.pwSub', `<button class="set-btn ghost" id="set-pw"><span data-icon="key"></span><span data-i18n="menu.changePw"></span></button>`)}
      </div>`;
    case 'perms':
      return head(id) + `<div class="set-card">
        ${row('set.perm.camera', '', seg('perm_camera'))}
        ${row('set.perm.microphone', '', seg('perm_microphone'))}
        ${row('set.perm.geolocation', '', seg('perm_geolocation'))}
        ${row('set.perm.notifications', '', seg('perm_notifications'))}
        ${row('set.perm.clipboard', '', seg('perm_clipboard'))}
      </div><p class="set-hint" data-i18n="set.permHint"></p>`;
    case 'downloads':
      return head(id) + `<div class="set-card">
        ${row('set.dlDir', 'set.dlDirSub', `<div class="set-path"><code id="dl-dir">…</code></div>`)}
        <div class="set-actions">
          <button class="set-btn" id="dl-pick"><span data-icon="folder"></span><span data-i18n="set.dlPick"></span></button>
          <button class="set-btn ghost" id="dl-reset" data-i18n="set.dlReset"></button>
          <button class="set-btn ghost" id="dl-open" data-i18n="set.dlOpen"></button>
        </div>
      </div>
      <div class="set-card">
        ${row('set.dlAsk', 'set.dlAskSub', toggle('download_ask'))}
        ${row('set.dlPopup', 'set.dlPopupSub', toggle('download_popup'))}
      </div>`;
    case 'look':
      return head(id) + `<div class="set-card">
        <div class="set-card-title"><span data-icon="palette"></span><b data-i18n="menu.design"></b></div>
        <div class="set-themes">${POPBRO_THEMES.map((th) => `<button class="set-theme ${document.documentElement.dataset.theme === th.id ? 'on' : ''}" data-theme-id="${th.id}"><i style="background:${th.swatch}"></i><span>${sEsc(themeName(th))}</span></button>`).join('')}</div>
      </div><div class="set-card">
        <div class="set-card-title"><span data-icon="palette"></span><b>${sEsc(tr('set.custom'))}</b></div>
        ${row('set.cAccent', '', `<span class="set-inline c-inline"><input type="color" id="c-accent" value="${/^#[0-9a-f]{6}$/i.test(getCustom().accent) ? getCustom().accent : '#48b9c7'}"/><button class="set-btn ghost" id="c-accent-reset" data-i18n="set.cReset"></button></span>`)}
        ${row('set.cRound', '', `<input type="range" id="c-round" min="0" max="160" step="5" value="${getCustom().round}"/>`)}
        ${row('set.cBlur', '', `<input type="range" id="c-blur" min="0" max="200" step="5" value="${getCustom().blur}"/>`)}
        ${row('set.cAnim', '', `<label class="set-switch"><input type="checkbox" id="c-anim" ${getCustom().anim ? 'checked' : ''}/><i class="switch"></i></label>`)}
        <div class="set-actions"><button class="set-btn ghost" id="c-reset" data-i18n="set.cResetAll"></button></div>
      </div><div class="set-card">
        ${row('menu.language', '', `<select class="set-select" id="set-lang">${POPBRO_LANGS.map((l) => `<option value="${l.code}" ${l.code === currentLang() ? 'selected' : ''}>${sEsc(l.name)}</option>`).join('')}</select>`)}
      </div>`;
    case 'bookmarks':
      return head(id) + `<div class="set-toolbar">
        <label class="set-find wide"><span data-icon="search"></span><input id="bm-q" type="text" spellcheck="false" data-i18n-placeholder="set.bmFind"/></label>
        <button class="set-btn" id="bm-add"><span data-icon="plus"></span><span data-i18n="set.pwAdd"></span></button>
      </div>
      <form class="set-card set-pwform bm" id="bm-addform" hidden autocomplete="off">
        <input class="set-input" id="ba-title" type="text" spellcheck="false" data-i18n-placeholder="set.bmTitle"/>
        <input class="set-input" id="ba-url" type="text" spellcheck="false" placeholder="https://…"/>
        <button class="set-btn" type="submit" data-i18n="set.pwSave"></button>
      </form>
      <div class="set-list" id="bm-list"></div><p class="set-hint" data-i18n="set.bmHint"></p>`;
    case 'history':
      return head(id) + `<div class="set-toolbar">
        <label class="set-find wide"><span data-icon="search"></span><input id="hist-q" type="text" spellcheck="false" data-i18n-placeholder="set.histFind"/></label>
        <button class="set-btn danger" id="hist-clear"><span data-icon="trash"></span><span data-i18n="set.histClear"></span></button>
      </div><div class="set-list" id="hist-list"></div><div class="set-actions center"><button class="set-btn ghost" id="hist-more" hidden data-i18n="set.more"></button></div>`;
    case 'passwords':
      return head(id) + `<div class="set-toolbar">
        <label class="set-find wide"><span data-icon="search"></span><input id="pw-q" type="text" spellcheck="false" data-i18n-placeholder="set.pwFind"/></label>
        <button class="set-btn" id="pw-add"><span data-icon="plus"></span><span data-i18n="set.pwAdd"></span></button>
      </div>
      <form class="set-card set-pwform" id="pw-addform" hidden autocomplete="off">
        <input class="set-input" id="pa-site" type="text" spellcheck="false" data-i18n-placeholder="set.pwSite"/>
        <input class="set-input" id="pa-user" type="text" spellcheck="false" data-i18n-placeholder="set.pwUser"/>
        <input class="set-input" id="pa-pass" type="password" data-i18n-placeholder="set.pwPass"/>
        <button class="set-btn" type="submit" data-i18n="set.pwSave"></button>
      </form>
      <div class="set-list" id="pw-list"></div><p class="set-hint" data-i18n="set.pwHint"></p>`;
    case 'import':
      return head(id) + `<div class="set-card">
        <div class="set-card-title"><span data-icon="globe"></span><b data-i18n="set.impFound"></b></div>
        <p class="set-hint flush" data-i18n="set.impChoose"></p>
        <div class="imp-sources" id="imp-sources"><div class="set-empty" data-i18n="set.impSearching"></div></div>
      </div><div class="set-card">
        <div class="set-card-title"><span data-icon="doc"></span><b data-i18n="set.impFile"></b></div>
        ${row('set.impCsv', 'set.impCsvSub', `<button class="set-btn ghost" id="imp-csv"><span data-icon="key"></span><span data-i18n="set.impPick"></span></button>`)}
        <label class="set-inline"><input type="checkbox" id="imp-csv-del" checked/><span data-i18n="set.impCsvDel"></span></label>
        ${row('set.impHtml', 'set.impHtmlSub', `<button class="set-btn ghost" id="imp-html"><span data-icon="bookmark"></span><span data-i18n="set.impPick"></span></button>`)}
      </div><div class="set-result" id="imp-result" hidden></div>`;
    case 'about':
      return head(id) + `<div class="set-card set-about">
        <img src="img/logo.svg" alt="" onerror="this.remove()"/>
        <div><b>PopBro</b><small id="about-ver"></small><small data-i18n="set.aboutSub"></small></div>
      </div><div class="set-card">
        ${row('menu.logs', '', `<button class="set-btn ghost" id="about-logs"><span data-icon="doc"></span><span data-i18n="set.open"></span></button>`)}
      </div>`;
    default: return '';
  }
}

/* ---------- behaviour ---------- */
function wireSection(main) {
  main.querySelectorAll('select[data-pref]').forEach((sel) => {
    if (sel.dataset.pref === '_range') return;
    sel.addEventListener('change', async () => {
      const k = sel.dataset.pref;
      let v = sel.value;
      if (k === 'zoom') v = Number(v);
      if (k === 'autolock_min') v = parseInt(v, 10);
      await savePrefs({ [k]: v });
      if (k === 'search_engine') {
        syncSearchPlaceholder();
        const custom = main.querySelector('[data-pref-text="search_custom"]');
        if (custom) custom.closest('.set-row').classList.toggle('hidden', v !== 'custom');
      }
      if (k === 'startup') rememberSession();
    });
  });
  main.querySelectorAll('input[data-pref]').forEach((inp) => {
    inp.addEventListener('change', () => savePrefs({ [inp.dataset.pref]: inp.checked }));
  });
  main.querySelectorAll('input[data-local]').forEach((inp) => { // plain on/off UI preferences kept on this device
    inp.addEventListener('change', () => { localStorage.setItem(inp.dataset.local, inp.checked ? '1' : '0'); setToast(tr('set.saved')); });
  });
  main.querySelectorAll('input[data-pref-text]').forEach((inp) => {
    const save = async () => {
      const k = inp.dataset.prefText;
      let v = inp.value.trim();
      if (k === 'home_url' && v && !/^https?:\/\//i.test(v)) { v = 'https://' + v; inp.value = v; }
      if (v === (pbPrefs[k] || '')) return;
      const ok = await savePrefs({ [k]: v });
      inp.classList.toggle('bad', !ok);
    };
    inp.addEventListener('change', save);
    inp.addEventListener('keydown', (e) => { if (e.key === 'Enter') inp.blur(); });
  });
  main.querySelectorAll('.set-seg').forEach((segEl) => {
    segEl.addEventListener('click', async (e) => {
      const b = e.target.closest('button');
      if (!b) return;
      if (await savePrefs({ [segEl.dataset.seg]: b.dataset.v })) segEl.querySelectorAll('button').forEach((x) => x.classList.toggle('on', x === b));
    });
  });
  const on = (sel, ev, fn) => { const el = main.querySelector(sel); if (el) el.addEventListener(ev, fn); };
  on('#set-shield', 'change', async (e) => {
    shieldOn = e.target.checked;
    syncShield();
    try { await call('blocker_set_enabled', { enabled: shieldOn }); setToast(tr('set.saved')); } catch (err) { setToast(localizeError(err), true); }
  });
  on('#set-guard', 'change', (e) => {
    if (typeof guard !== 'undefined') { guard.on = e.target.checked; if (typeof guardRenderSection === 'function') guardRenderSection(); }
    invoke('guard_set_enabled', { enabled: e.target.checked });
    setToast(tr('set.saved'));
  });
  on('#clr-go', 'click', clearData);
  if (main.querySelector('#pin-card')) wirePin(main);
  on('#set-pw', 'click', (e) => { e.stopPropagation(); openMenu(); togglePwForm(true); });
  main.querySelectorAll('.set-theme').forEach((b) => b.addEventListener('click', () => {
    applyTheme(b.dataset.themeId);
    main.querySelectorAll('.set-theme').forEach((x) => x.classList.toggle('on', x === b));
  }));
  on('#c-accent', 'input', (e) => setCustom({ accent: e.target.value }));
  on('#c-accent-reset', 'click', () => setCustom({ accent: '' }));
  on('#c-round', 'input', (e) => setCustom({ round: +e.target.value }));
  on('#c-blur', 'input', (e) => setCustom({ blur: +e.target.value }));
  on('#c-anim', 'change', (e) => setCustom({ anim: e.target.checked }));
  on('#c-reset', 'click', () => { resetCustom(); showSection('look'); });
  on('#set-lang', 'change', (e) => setLang(e.target.value));
  on('#about-logs', 'click', () => invoke('open_log_folder'));
}

/* PIN: set up / change / remove (needs the browser password) */
async function wirePin(main) {
  const state = main.querySelector('#pin-state');
  const btn = main.querySelector('#pin-toggle');
  const form = main.querySelector('#pin-form');
  const sync = async () => {
    try { pinInfo = (await call('vault_pin_status')) || pinInfo; } catch {}
    state.textContent = pinInfo.enabled ? tr('pin.on', { n: pinInfo.digits }) : tr('pin.off');
    state.classList.toggle('on', pinInfo.enabled);
    btn.textContent = tr(pinInfo.enabled ? 'pin.remove' : 'pin.setup');
    btn.classList.toggle('danger', pinInfo.enabled);
  };
  btn.onclick = async () => {
    if (pinInfo.enabled) {
      if (!btn.classList.contains('confirm')) { btn.classList.add('confirm'); btn.textContent = tr('set.sure'); setTimeout(() => { btn.classList.remove('confirm'); sync(); }, 3000); return; }
      try { await call('vault_pin_remove'); setToast(tr('pin.removed')); } catch (err) { setToast(localizeError(err), true); }
      btn.classList.remove('confirm');
      sync();
      return;
    }
    form.hidden = !form.hidden;
    if (!form.hidden) form.querySelector('input').focus();
  };
  form.querySelectorAll('input[inputmode="numeric"]').forEach((i) => i.addEventListener('input', () => { i.value = i.value.replace(/\D/g, ''); }));
  form.onsubmit = async (e) => {
    e.preventDefault();
    const sub = form.querySelector('button');
    const pin = form.querySelector('#pf-pin').value;
    if (!/^\d{4,8}$/.test(pin)) return setToast(tr('pin.errFormat'), true);
    if (pin !== form.querySelector('#pf-pin2').value) return setToast(tr('pin.errMatch'), true);
    sub.disabled = true; sub.classList.add('busy');
    try {
      await call('vault_pin_set', { password: form.querySelector('#pf-pw').value, pin });
      form.reset(); form.hidden = true;
      setToast(tr('pin.saved'));
    } catch (err) { setToast(localizeError(err), true); }
    sub.disabled = false; sub.classList.remove('busy');
    sync();
  };
  sync();
}

async function clearData() {
  const btn = document.getElementById('clr-go');
  const range = Number(document.querySelector('select[data-pref="_range"]').value);
  const since = range ? Math.floor(Date.now() / 1000) - range : 0;
  const what = {
    history: document.getElementById('clr-history').checked,
    cookies: document.getElementById('clr-cookies').checked,
    cache: document.getElementById('clr-cache').checked,
  };
  if (!what.history && !what.cookies && !what.cache) return;
  btn.disabled = true;
  btn.classList.add('busy');
  try {
    await call('browsing_clear', { ...what, since });
    setToast(tr('set.cleared'));
  } catch (err) { setToast(localizeError(err), true); }
  btn.disabled = false;
  btn.classList.remove('busy');
}

/* sections that load data */
const SECTION_LOADERS = {
  async downloads(main) {
    const show = async () => {
      const dflt = await call('settings_default_download_dir').catch(() => '');
      main.querySelector('#dl-dir').textContent = pbPrefs.download_dir || `${dflt || '—'}  (${tr('set.dlDefault')})`;
    };
    show();
    main.querySelector('#dl-pick').onclick = async () => {
      const dir = await call('settings_pick_folder').catch(() => null);
      if (dir && await savePrefs({ download_dir: dir })) show();
    };
    main.querySelector('#dl-reset').onclick = async () => { if (await savePrefs({ download_dir: '' })) show(); };
    main.querySelector('#dl-open').onclick = () => invoke('download_show');
  },

  async bookmarks(main) {
    const list = main.querySelector('#bm-list');
    const q = main.querySelector('#bm-q');
    const form = main.querySelector('#bm-addform');
    const load = async () => {
      let items = [];
      try { items = await call('bookmarks_list'); } catch (err) { list.innerHTML = `<div class="set-empty">${sEsc(localizeError(err))}</div>`; return; }
      const f = q.value.trim().toLowerCase();
      items = items.filter((b) => !f || (b.title + ' ' + b.url).toLowerCase().includes(f)).reverse();
      list.innerHTML = items.length ? '' : `<div class="set-empty">${sEsc(tr(f ? 'set.noMatch' : 'set.bmEmpty'))}</div>`;
      items.forEach((b) => {
        const el = document.createElement('div');
        el.className = 'set-item';
        el.innerHTML = `<img alt="" src="${sEsc(favicon(b.url))}"/><a class="si-main"><b></b><small></small></a>
          <button class="set-icon" data-i18n-title="set.remove"><span data-icon="trash"></span></button>`;
        el.querySelector('b').textContent = b.title || b.url;
        el.querySelector('small').textContent = b.url;
        el.querySelector('img').onerror = function () { this.style.visibility = 'hidden'; };
        el.querySelector('.si-main').onclick = () => newTab(b.url);
        el.querySelector('.set-icon').onclick = async () => { await call('bookmark_remove', { url: b.url }).catch(() => {}); el.remove(); syncBookmarkStar(); };
        list.append(el);
      });
      hydrateIcons(list);
      applyI18n(list);
    };
    q.addEventListener('input', load);
    main.querySelector('#bm-add').onclick = () => { form.hidden = !form.hidden; if (!form.hidden) form.querySelector('input').focus(); };
    form.onsubmit = async (e) => {
      e.preventDefault();
      let url = form.querySelector('#ba-url').value.trim();
      if (url && !/^https?:\/\//i.test(url)) url = 'https://' + url;
      try {
        await call('bookmark_add', { title: form.querySelector('#ba-title').value, url });
        form.reset(); form.hidden = true; setToast(tr('set.saved')); load(); syncBookmarkStar();
      } catch (err) { setToast(localizeError(err), true); }
    };
    load();
  },

  async history(main) {
    const list = main.querySelector('#hist-list');
    const more = main.querySelector('#hist-more');
    const q = main.querySelector('#hist-q');
    let offset = 0;
    let timer = 0;
    const load = async (reset) => {
      if (reset) { offset = 0; list.innerHTML = ''; }
      let page;
      try { page = await call('history_list', { query: q.value, offset, limit: 100 }); } catch (err) { list.innerHTML = `<div class="set-empty">${sEsc(localizeError(err))}</div>`; return; }
      let lastDay = list.dataset.lastDay || '';
      if (reset) lastDay = '';
      page.items.forEach((h) => {
        const day = new Date(h.last * 1000).toLocaleDateString(currentLocale(), { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
        if (day !== lastDay) { const d = document.createElement('div'); d.className = 'set-day'; d.textContent = day; list.append(d); lastDay = day; }
        const el = document.createElement('div');
        el.className = 'set-item';
        el.innerHTML = `<img alt="" src="${sEsc(favicon(h.url))}"/><span class="si-time">${sEsc(new Date(h.last * 1000).toLocaleTimeString(currentLocale(), { hour: '2-digit', minute: '2-digit' }))}</span>
          <a class="si-main"><b></b><small></small></a><button class="set-icon" data-i18n-title="set.remove"><span data-icon="close"></span></button>`;
        el.querySelector('b').textContent = h.title || h.url;
        el.querySelector('small').textContent = h.url;
        el.querySelector('img').onerror = function () { this.style.visibility = 'hidden'; };
        el.querySelector('.si-main').onclick = () => newTab(h.url);
        el.querySelector('.set-icon').onclick = async () => { await call('history_remove', { url: h.url }).catch(() => {}); el.remove(); };
        list.append(el);
      });
      list.dataset.lastDay = lastDay;
      offset += page.items.length;
      more.hidden = offset >= page.total;
      if (!list.children.length) list.innerHTML = `<div class="set-empty">${sEsc(tr('set.histEmpty'))}</div>`;
      hydrateIcons(list);
      applyI18n(list);
    };
    q.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(() => load(true), 200); });
    more.onclick = () => load(false);
    main.querySelector('#hist-clear').onclick = async () => {
      const b = main.querySelector('#hist-clear');
      if (!b.classList.contains('confirm')) { b.classList.add('confirm'); b.lastChild.textContent = tr('set.sure'); setTimeout(() => { b.classList.remove('confirm'); b.lastChild.textContent = tr('set.histClear'); }, 3500); return; }
      await call('browsing_clear', { history: true, cookies: false, cache: false, since: 0 }).catch((err) => setToast(localizeError(err), true));
      load(true);
    };
    load(true);
  },

  async passwords(main) {
    const list = main.querySelector('#pw-list');
    const q = main.querySelector('#pw-q');
    const form = main.querySelector('#pw-addform');
    const load = async () => {
      let items = [];
      try { items = await call('logins_list', { query: q.value }); } catch (err) { list.innerHTML = `<div class="set-empty">${sEsc(localizeError(err))}</div>`; return; }
      list.innerHTML = items.length ? '' : `<div class="set-empty">${sEsc(tr('set.pwEmpty'))}</div>`;
      items.forEach((l) => {
        const el = document.createElement('div');
        el.className = 'set-item pw';
        el.innerHTML = `<img alt="" src="${sEsc(favicon(l.origin))}"/><a class="si-main"><b></b><small></small></a>
          <code class="pw-secret">••••••••</code>
          <button class="set-icon" data-act="show" data-i18n-title="lock.showPw"><span data-icon="eye"></span></button>
          <button class="set-icon" data-act="copy" data-i18n-title="set.copy"><span data-icon="copy"></span></button>
          <button class="set-icon" data-act="del" data-i18n-title="set.remove"><span data-icon="trash"></span></button>`;
        el.querySelector('b').textContent = l.origin.replace(/^https?:\/\//, '');
        el.querySelector('small').textContent = l.username || '—';
        el.querySelector('img').onerror = function () { this.style.visibility = 'hidden'; };
        el.querySelector('.si-main').onclick = () => newTab(l.origin);
        const secret = el.querySelector('.pw-secret');
        el.addEventListener('click', async (e) => {
          const b = e.target.closest('[data-act]');
          if (!b) return;
          if (b.dataset.act === 'show') {
            const show = !secret.dataset.shown;
            secret.textContent = show ? l.password : '••••••••';
            secret.dataset.shown = show ? '1' : '';
          }
          if (b.dataset.act === 'copy') {
            try { await navigator.clipboard.writeText(l.password); setToast(tr('set.copied')); } catch { setToast(tr('set.copyFail'), true); }
            // don't leave the password on the clipboard forever
            setTimeout(() => navigator.clipboard.readText().then((c) => { if (c === l.password) navigator.clipboard.writeText(''); }).catch(() => {}), 30000);
          }
          if (b.dataset.act === 'del') {
            if (!b.classList.contains('confirm')) { b.classList.add('confirm'); setTimeout(() => b.classList.remove('confirm'), 3000); return; }
            await call('login_remove', { origin: l.origin, username: l.username }).catch(() => {});
            el.remove();
          }
        });
        list.append(el);
      });
      hydrateIcons(list);
      applyI18n(list);
    };
    let timer = 0;
    q.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(load, 200); });
    main.querySelector('#pw-add').onclick = () => { form.hidden = !form.hidden; if (!form.hidden) form.querySelector('input').focus(); };
    form.onsubmit = async (e) => {
      e.preventDefault();
      try {
        await call('login_save', { origin: form.querySelector('#pa-site').value, username: form.querySelector('#pa-user').value, password: form.querySelector('#pa-pass').value });
        form.reset(); form.hidden = true; setToast(tr('set.saved')); load();
      } catch (err) { setToast(localizeError(err), true); }
    };
    load();
  },

  async import(main) {
    const box = main.querySelector('#imp-sources');
    let sources = [];
    try { sources = await call('import_detect'); } catch (err) { box.innerHTML = `<div class="set-empty">${sEsc(localizeError(err))}</div>`; return; }
    if (!sources.length) { box.innerHTML = `<div class="set-empty">${sEsc(tr('set.impNone'))}</div>`; }
    else box.innerHTML = '';
    const KINDS = [
      ['bookmarks', 'set.imp.bookmarks', 'bookmark'],
      ['history', 'set.imp.history', 'tabs'],
      ['passwords', 'set.imp.passwords', 'key'],
      ['cookies', 'set.imp.cookies', 'cookie'],
    ];
    sources.forEach((s) => {
      const el = document.createElement('div');
      el.className = 'imp-source';
      el.innerHTML = `<div class="imp-row"><span class="imp-logo" data-b="${sEsc(s.browser)}">${sEsc(s.name.replace(/^(Google|Microsoft|Mozilla) /, '')[0] || '?')}</span>
        <div class="imp-text"><b></b><small></small></div>
        <button class="set-btn ghost imp-open"><span data-i18n="set.impChooseBtn"></span><span class="lang-chev" data-icon="forward"></span></button></div>
        <div class="imp-pick" hidden>
          <div class="imp-chips">${KINDS.filter(([k]) => s[k]).map(([k, label, icon]) => `<button class="imp-chip on" data-k="${k}"><span data-icon="${icon}"></span><span data-i18n="${label}"></span>${k === 'passwords' && !s.passwords_direct ? '<small data-i18n="set.imp.viaCsv"></small>' : ''}</button>`).join('')}</div>
          <button class="set-btn imp-go"><span class="btn-text" data-i18n="set.impGo"></span><span class="spinner"></span></button>
        </div>`;
      el.querySelector('b').textContent = s.name;
      el.querySelector('small').textContent = s.profile_name;
      const pick = el.querySelector('.imp-pick');
      el.querySelector('.imp-open').onclick = () => { pick.hidden = !pick.hidden; el.classList.toggle('open', !pick.hidden); };
      pick.querySelectorAll('.imp-chip').forEach((c) => { c.onclick = () => c.classList.toggle('on'); });
      const btn = el.querySelector('.imp-go');
      btn.onclick = async () => {
        if (btn.disabled) return;
        const want = (k) => !!pick.querySelector(`.imp-chip.on[data-k="${k}"]`);
        if (!KINDS.some(([k]) => want(k))) { setToast(tr('set.impNothing'), true); return; }
        btn.disabled = true; btn.classList.add('busy');
        try {
          const r = await call('import_run', { browser: s.browser, path: s.path, bookmarks: want('bookmarks'), history: want('history'), passwords: want('passwords'), cookies: want('cookies') });
          showImportResult(main, `${s.name} (${s.profile_name})`, r, s);
        } catch (err) { showImportResult(main, s.name, { errors: [localizeError(err)] }, s); }
        btn.disabled = false; btn.classList.remove('busy');
      };
      box.append(el);
    });
    hydrateIcons(box);
    applyI18n(box);
    main.querySelector('#imp-csv').onclick = async () => {
      const path = await call('import_pick_file', { kind: 'csv' }).catch(() => null);
      if (!path) return;
      try { showImportResult(main, path.split(/[\\/]/).pop(), await call('import_csv', { path, deleteAfter: main.querySelector('#imp-csv-del').checked })); } catch (err) { showImportResult(main, 'CSV', { errors: [localizeError(err)] }); }
    };
    main.querySelector('#imp-html').onclick = async () => {
      const path = await call('import_pick_file', { kind: 'html' }).catch(() => null);
      if (!path) return;
      try { showImportResult(main, path.split(/[\\/]/).pop(), await call('import_html', { path })); } catch (err) { showImportResult(main, 'HTML', { errors: [localizeError(err)] }); }
    };
  },

  async about(main) {
    const info = TAURI ? await TAURI.core.invoke('app_info').catch(() => null) : { version: 'preview' };
    main.querySelector('#about-ver').textContent = info ? tr('set.version', { v: info.version }) : '';
  },
};

function showImportResult(main, name, r, src) {
  const el = main.querySelector('#imp-result');
  el.hidden = false;
  const n = (k) => r[k] || 0;
  const parts = [
    tr('set.res.bookmarks', { n: n('bookmarks') }),
    tr('set.res.history', { n: n('history') }),
    tr('set.res.passwords', { n: n('passwords') }),
  ];
  if (n('cookies') || n('cookies_skipped')) parts.push(tr('set.res.cookies', { n: n('cookies') }));
  let html = `<div class="set-card-title"><span data-icon="check"></span><b>${sEsc(tr('set.resTitle', { name }))}</b></div><p>${sEsc(parts.join(' · '))}</p>`;
  if (n('cookies_skipped')) html += `<p class="warn">${sEsc(tr('set.res.cookiesSkipped', { n: n('cookies_skipped') }))}</p>`;
  if (n('passwords_skipped')) html += `<p class="warn">${sEsc(tr('set.res.skipped', { n: n('passwords_skipped') }))}</p>`;
  (r.errors || []).forEach((e) => { html += `<p class="warn">${sEsc(e)}</p>`; });
  if (src && (n('passwords_skipped') || (src.passwords && !src.passwords_direct))) html += `<p class="set-hint">${sEsc(tr('set.res.csvHow'))}</p>`;
  el.innerHTML = html;
  hydrateIcons(el);
  el.classList.remove('pop'); void el.offsetWidth; el.classList.add('pop');
  renderBookmarks();
}

/* language switch: rebuild texts */
document.addEventListener('popbro-lang-change', () => {
  if (!setBuilt) return;
  applyI18n(document.getElementById('settings'));
  const t = getTab(activeId);
  if (t && isInternalUrl(t.url)) showSection(setSection);
  syncSearchPlaceholder();
});
