// Browser extensions UI: popover under the puzzle button (#btn-ext). Backend:
// src-tauri/src/ext.rs (commands ext_*). Loaded after app.js (uses $, call,
// TAURI, IS_PRIVATE, placePopover, closeMenu, closeShield, newTab, tr/t,
// hydrateIcons). Not available in private windows (their profile has no
// extensions). In the browser preview a small demo backend stands in.

const ext = {
  list: [],
  view: 'list', // list | store | confirm
  preview: null, // staged install awaiting confirmation
  busy: '',
  error: '',
  notice: '',
};

const extEsc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

/* ---------- demo backend (preview only) ---------- */
const extDemoIcon = (c1, c2, glyph) => 'data:image/svg+xml;utf8,' + encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${c1}"/><stop offset="1" stop-color="${c2}"/></linearGradient></defs><rect width="48" height="48" rx="12" fill="url(#g)"/>${glyph}</svg>`);
const extDemo = {
  list: [
    { id: 'ddkjiahejlhfcafbddmgiahcphecmpfh', web_id: 'ddkjiahejlhfcafbddmgiahcphecmpfh', name: 'uBlock Origin Lite', version: '2025.1.1', description: 'Ein effizienter Inhaltsblocker', enabled: true, manifest_version: 3, options_page: 'dashboard.html', permissions: ['declarativeNetRequest', 'scripting', 'storage'], host_permissions: ['<all_urls>'],
      icon: extDemoIcon('#c8261f', '#8c1410', '<path d="M24 9l12 4.6v8.6c0 7.4-4.8 13.2-12 16-7.2-2.8-12-8.6-12-16v-8.6z" fill="#fff"/><path d="M19 24l4 4 7-8" stroke="#8c1410" stroke-width="3.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/>') },
    { id: 'eimadpbcbfnmbkopoojfekhnkhdbieeh', web_id: 'eimadpbcbfnmbkopoojfekhnkhdbieeh', name: 'Dark Reader', version: '4.9.99', description: 'Dunkles Design für jede Webseite', enabled: true, manifest_version: 3, options_page: null, permissions: ['storage', 'scripting', 'tabs'], host_permissions: ['<all_urls>'],
      icon: extDemoIcon('#2b3a55', '#0e1626', '<path d="M30 11a14 14 0 1 0 7 25 11 11 0 0 1-7-25z" fill="#f4d35e"/>') },
    { id: 'nngceckbapebfimnlniiiahkandclblb', web_id: null, name: 'Bitwarden Passwort-Manager', version: '2025.2.0', description: 'Ein sicherer Passwort-Manager', enabled: false, manifest_version: 3, options_page: null, permissions: ['storage', 'clipboardWrite', 'nativeMessaging'], host_permissions: ['https://*/*'],
      icon: extDemoIcon('#175ddc', '#0b3a94', '<path d="M24 10l11 4.5v9c0 6-4.5 10.6-11 13-6.5-2.4-11-7-11-13v-9z" fill="#fff"/><path d="M24 15v18" stroke="#175ddc" stroke-width="3"/>') },
  ],
  staged: {
    token: 'a'.repeat(32), id: 'pkehgijcmpdhfbdbbnkijodmdjhbjlgp', name: 'Privacy Badger', version: '2025.1.8',
    description: 'Blockiert unsichtbare Tracker automatisch', manifest_version: 3, replaces: false,
    icon: extDemoIcon('#e6592a', '#a3300d', '<path d="M14 32c2-9 6-14 10-14s8 5 10 14c-6 3-14 3-20 0z" fill="#fff"/><circle cx="20.5" cy="25" r="1.8" fill="#a3300d"/><circle cx="27.5" cy="25" r="1.8" fill="#a3300d"/>'),
    permissions: ['storage', 'tabs', 'webRequest', 'cookies', 'privacy'], host_permissions: ['<all_urls>'],
  },
};

async function extCall(cmd, args) {
  if (TAURI) return call(cmd, args);
  await new Promise((r) => setTimeout(r, 350));
  switch (cmd) {
    case 'ext_list': return extDemo.list.map((e) => ({ ...e }));
    case 'ext_pick': return args.kind === 'crx' ? 'C:\\Downloads\\privacy-badger.crx' : 'C:\\dev\\my-extension';
    case 'ext_install_folder': case 'ext_install_crx': case 'ext_install_store': return { ...extDemo.staged };
    case 'ext_install_commit':
      extDemo.list.push({ ...extDemo.staged, web_id: extDemo.staged.id, enabled: true, options_page: 'options.html' });
      return { id: extDemo.staged.id, restart_needed: false };
    case 'ext_set_enabled': extDemo.list.find((e) => e.id === args.id).enabled = args.enabled; return;
    case 'ext_remove': extDemo.list = extDemo.list.filter((e) => e.id !== args.id); return;
    default: return;
  }
}

/* ---------- strings ---------- */
function extError(e) {
  const s = String(e);
  const m = /^ext:([a-z_]+)(?::(.*))?$/.exec(s);
  if (!m) return localizeError(s);
  const key = 'ext.err.' + m[1];
  const S = POPBRO_STRINGS;
  const has = S[currentLang()]?.[key] || S.en?.[key] || S.de?.[key];
  return has ? t(key, { detail: m[2] || '' }) : t('ext.err.generic', { detail: m[2] || m[1] });
}

const EXT_RISKY = new Set(['<all_urls>', 'webRequest', 'webRequestBlocking', 'cookies', 'history', 'tabs', 'nativeMessaging', 'debugger', 'proxy', 'privacy', 'management', 'downloads', 'clipboardRead', 'declarativeNetRequestFeedback', 'browsingData', 'topSites']);

function extPermLabel(p) {
  const key = 'ext.perm.' + p;
  const has = POPBRO_STRINGS[currentLang()]?.[key] || POPBRO_STRINGS.en?.[key] || POPBRO_STRINGS.de?.[key];
  return has ? t(key) : p;
}

/* [{ text, risky }] */
function extPermRows(e) {
  const rows = [];
  const hosts = e.host_permissions || [];
  if (hosts.some((h) => h === '<all_urls>' || /^(\*|https?|http\*):\/\/\*\/\*$/.test(h) || h === '*://*/*')) rows.push({ text: t('ext.host.all'), risky: true });
  else if (hosts.length) rows.push({ text: t('ext.host.some', { n: hosts.length }), title: hosts.join('\n'), risky: false });
  (e.permissions || []).forEach((p) => rows.push({ text: extPermLabel(p), risky: EXT_RISKY.has(p) }));
  return rows;
}

/* ---------- pinned extensions (icons next to the puzzle button) ---------- */
const EXT_PIN_KEY = 'pb.extPins';
function extPins() { try { return JSON.parse(localStorage.getItem(EXT_PIN_KEY)); } catch { return null; } }
// never touched: every extension with a popup counts as pinned
function extIsPinned(e) { const p = extPins(); return p ? p.includes(e.id) : !!e.popup; }
function extTogglePin(e) {
  const cur = extPins() || ext.list.filter((x) => x.popup).map((x) => x.id);
  const next = cur.includes(e.id) ? cur.filter((i) => i !== e.id) : [...cur, e.id];
  localStorage.setItem(EXT_PIN_KEY, JSON.stringify(next));
}
function extRenderPins() {
  const box = document.getElementById('ext-pins');
  if (!box) return;
  box.innerHTML = '';
  if (typeof IS_PRIVATE !== 'undefined' && IS_PRIVATE) return;
  ext.list.filter((e) => e.enabled && e.web_id && e.popup && extIsPinned(e)).forEach((e) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'ico ext-pin';
    b.title = e.name;
    b.innerHTML = e.icon ? `<img src="${extEsc(e.icon)}" alt="" />` : '<span data-icon="puzzle"></span>';
    b.addEventListener('click', (ev) => { ev.stopPropagation(); if (extPopupShown) { extPopupClose(); return; } extPopupOpen(e, b); });
    box.appendChild(b);
  });
  hydrateIcons(box);
}

/* ---------- rendering ---------- */
const $extPop = document.getElementById('ext-pop');

function extIconHtml(e) {
  return e.icon
    ? `<img src="${extEsc(e.icon)}" alt="" />`
    : `<span class="ext-fallback" data-icon="puzzle"></span>`;
}

function extRender() {
  if (!$extPop) return;
  const body = $extPop.querySelector('.ext-body');
  if (typeof IS_PRIVATE !== 'undefined' && IS_PRIVATE) {
    body.innerHTML = `<div class="ext-empty"><span data-icon="mask"></span><b>${extEsc(t('ext.privTitle'))}</b><small>${extEsc(t('ext.privText'))}</small></div>`;
    hydrateIcons(body);
    return;
  }
  if (ext.view === 'confirm' && ext.preview) body.innerHTML = extConfirmHtml(ext.preview);
  else if (ext.view === 'store') body.innerHTML = extStoreHtml();
  else body.innerHTML = extListHtml();
  hydrateIcons(body);
  extBind(body);
}

function extPopAttr(e) {
  return e.popup && e.web_id && e.enabled ? ` data-act="popup" style="cursor:pointer" title="${extEsc(t('ext.openPopup'))}"` : '';
}

function extListHtml() {
  const rows = ext.list.map((e) => `
    <div class="ext-row${e.enabled ? '' : ' off'}" data-id="${extEsc(e.id)}">
      <div class="ext-ico"${extPopAttr(e)}>${extIconHtml(e)}</div>
      <div class="ext-main"${extPopAttr(e)}>
        <b title="${extEsc(e.name)}">${extEsc(e.name)}</b>
        <small>v${extEsc(e.version)}${e.manifest_version === 2 ? ` · <em class="ext-mv2" title="${extEsc(t('ext.mv2tip'))}">MV2</em>` : ''}${e.enabled ? '' : ` · ${extEsc(t('ext.off'))}`}</small>
      </div>
      <div class="ext-actions">
        ${e.popup && e.web_id && e.enabled ? `<button type="button" class="ext-act${extIsPinned(e) ? ' pinned' : ''}" data-act="pin" title="${extEsc(t('ext.pin'))}"><span data-icon="pin"></span></button>` : ''}
        ${e.options_page && e.web_id && e.enabled ? `<button type="button" class="ext-act" data-act="options" title="${extEsc(t('ext.options'))}"><span data-icon="gear"></span></button>` : ''}
        <button type="button" class="ext-act danger" data-act="remove" title="${extEsc(t('ext.remove'))}"><span data-icon="trash"></span></button>
        <label class="ext-sw" title="${extEsc(t(e.enabled ? 'ext.disable' : 'ext.enable'))}">
          <input type="checkbox" data-act="toggle" ${e.enabled ? 'checked' : ''} />
          <i class="switch" aria-hidden="true"></i>
        </label>
      </div>
    </div>`).join('');
  const empty = `<div class="ext-empty"><span data-icon="puzzle"></span><b>${extEsc(t('ext.emptyTitle'))}</b><small>${extEsc(t('ext.emptyText'))}</small></div>`;
  const busy = ext.busy ? `<div class="ext-busy"><i></i>${extEsc(t('ext.busy.' + ext.busy))}</div>` : '';
  return `
    <div class="ext-list">${ext.list.length ? rows : empty}</div>
    ${ext.notice ? `<div class="menu-msg ok ext-msg">${extEsc(ext.notice)}</div>` : ''}
    ${ext.error ? `<div class="menu-msg ext-msg">${extEsc(ext.error)}</div>` : ''}
    ${busy}
    <div class="menu-sep"></div>
    <div class="ext-install">
      <button type="button" class="menu-item" data-act="store"><span data-icon="globe"></span><span class="ext-it"><b>${extEsc(t('ext.fromStore'))}</b><small>${extEsc(t('ext.fromStoreSub'))}</small></span></button>
      <button type="button" class="menu-item" data-act="crx"><span data-icon="doc"></span><span class="ext-it"><b>${extEsc(t('ext.fromCrx'))}</b><small>${extEsc(t('ext.fromCrxSub'))}</small></span></button>
      <button type="button" class="menu-item" data-act="folder"><span data-icon="folder"></span><span class="ext-it"><b>${extEsc(t('ext.fromFolder'))}</b><small>${extEsc(t('ext.fromFolderSub'))}</small></span></button>
    </div>
    <div class="ext-note"><span data-icon="eye-off"></span><span>${extEsc(t('ext.note'))}</span></div>`;
}

function extStoreHtml() {
  return `
    <div class="ext-sub"><button type="button" class="ext-back" data-act="back" title="${extEsc(t('ext.back'))}"><span data-icon="back"></span></button><b>${extEsc(t('ext.fromStore'))}</b></div>
    <form class="menu-form ext-store-form" data-act="store-go">
      <input id="ext-store-input" type="text" spellcheck="false" autocomplete="off" placeholder="${extEsc(t('ext.storePlaceholder'))}" />
      <div class="ext-hint">${extEsc(t('ext.storeHint'))}</div>
      ${ext.error ? `<div class="menu-msg">${extEsc(ext.error)}</div>` : ''}
      <div class="ext-btns">
        <button type="button" class="ext-btn" data-act="back">${extEsc(t('ext.cancel'))}</button>
        <button type="submit" class="ext-btn primary${ext.busy ? ' busy' : ''}">${extEsc(t(ext.busy ? 'ext.busy.download' : 'ext.next'))}</button>
      </div>
    </form>`;
}

function extConfirmHtml(p) {
  const rows = extPermRows(p);
  const warn = [];
  if (p.manifest_version === 2) warn.push(t('ext.warnMv2'));
  if (p.replaces) warn.push(t('ext.warnReplace'));
  return `
    <div class="ext-confirm">
      <div class="ext-hero">
        <div class="ext-ico big">${extIconHtml(p)}</div>
        <div><b title="${extEsc(p.name)}">${extEsc(p.name)}</b><small>v${extEsc(p.version)} · Manifest V${p.manifest_version}</small></div>
      </div>
      ${p.description ? `<p class="ext-desc">${extEsc(p.description)}</p>` : ''}
      <div class="menu-head"><span data-icon="shield"></span><span>${extEsc(t('ext.mayDo'))}</span></div>
      <ul class="ext-perms">
        ${rows.length ? rows.map((r) => `<li class="${r.risky ? 'risky' : ''}"${r.title ? ` title="${extEsc(r.title)}"` : ''}>${extEsc(r.text)}</li>`).join('') : `<li class="none">${extEsc(t('ext.permNone'))}</li>`}
      </ul>
      ${warn.map((w) => `<div class="ext-warn"><span data-icon="warn"></span><span>${extEsc(w)}</span></div>`).join('')}
      ${ext.error ? `<div class="menu-msg">${extEsc(ext.error)}</div>` : ''}
      <div class="ext-btns">
        <button type="button" class="ext-btn" data-act="cancel">${extEsc(t('ext.cancel'))}</button>
        <button type="button" class="ext-btn primary${ext.busy ? ' busy' : ''}" data-act="commit">${extEsc(t(p.replaces ? 'ext.update' : 'ext.add'))}</button>
      </div>
    </div>`;
}

/* ---------- actions ---------- */
async function extRefresh() {
  try { ext.list = (await extCall('ext_list')) || []; } catch (e) { ext.error = extError(e); }
  extRender();
  extRenderPins();
}

function extFail(e) {
  ext.busy = '';
  ext.error = extError(e);
  extRender();
}

async function extStage(cmd, args, busyKey) {
  ext.error = ext.notice = '';
  ext.busy = busyKey;
  extRender();
  try {
    ext.preview = await extCall(cmd, args);
    ext.busy = '';
    ext.view = 'confirm';
    extRender();
  } catch (e) { extFail(e); }
}

async function extPickAndStage(kind) {
  ext.error = ext.notice = '';
  let path;
  try { path = await extCall('ext_pick', { kind }); } catch (e) { return extFail(e); }
  if (!path) return;
  extStage(kind === 'crx' ? 'ext_install_crx' : 'ext_install_folder', { path }, 'check');
}

async function extCancelStaged() {
  const p = ext.preview;
  ext.preview = null;
  ext.view = 'list';
  ext.error = '';
  if (p) extCall('ext_install_cancel', { token: p.token }).catch(() => {});
  extRender();
}

async function extCommit() {
  if (ext.busy || !ext.preview) return;
  ext.busy = 'install';
  extRender();
  try {
    const r = await extCall('ext_install_commit', { token: ext.preview.token });
    ext.notice = t(r && r.restart_needed ? 'ext.doneRestart' : 'ext.done', { name: ext.preview.name });
    ext.preview = null;
    ext.view = 'list';
    ext.busy = '';
    ext.error = '';
    await extRefresh();
  } catch (e) { extFail(e); }
}

function extBind(body) {
  body.querySelectorAll('[data-act]').forEach((el) => {
    const act = el.dataset.act;
    const row = el.closest('.ext-row');
    const id = row && row.dataset.id;
    if (act === 'toggle') {
      el.addEventListener('change', async () => {
        ext.error = ext.notice = '';
        try { await extCall('ext_set_enabled', { id, enabled: el.checked }); } catch (e) { ext.error = extError(e); }
        await extRefresh();
      });
    } else if (act === 'store-go') {
      el.addEventListener('submit', (ev) => {
        ev.preventDefault();
        const v = body.querySelector('#ext-store-input').value.trim();
        if (!v || ext.busy) return;
        extStage('ext_install_store', { idOrUrl: v }, 'download');
      });
    } else {
      el.addEventListener('click', async (ev) => {
        ev.preventDefault();
        if (act === 'back' || act === 'cancel') { if (act === 'cancel') return extCancelStaged(); ext.view = 'list'; ext.error = ''; return extRender(); }
        if (act === 'store') { ext.view = 'store'; ext.error = ext.notice = ''; extRender(); return setTimeout(() => body.querySelector('#ext-store-input')?.focus(), 30); }
        if (act === 'crx' || act === 'folder') return extPickAndStage(act);
        if (act === 'commit') return extCommit();
        if (act === 'pin') {
          const e = ext.list.find((x) => x.id === id);
          if (e) { extTogglePin(e); extRender(); extRenderPins(); }
          return;
        }
        if (act === 'popup') {
          const e = ext.list.find((x) => x.id === id);
          if (e) extPopupOpen(e);
          return;
        }
        if (act === 'options') {
          const e = ext.list.find((x) => x.id === id);
          if (e) { extClose(); newTab(`chrome-extension://${e.web_id}/${e.options_page}`); }
          return;
        }
        if (act === 'remove') {
          if (!row.classList.contains('confirm')) { // second click confirms
            row.classList.add('confirm');
            el.title = t('ext.removeSure');
            setTimeout(() => row && row.classList.remove('confirm'), 3500);
            return;
          }
          ext.error = ext.notice = '';
          try { await extCall('ext_remove', { id }); } catch (e) { ext.error = extError(e); }
          await extRefresh();
        }
      });
    }
  });
}

/* Extension toolbar popup (e.g. Bitwarden login) in an overlay webview under the puzzle button. */
let extPopupShown = false;
async function extPopupOpen(e, anchor) {
  extClose();
  const r = (anchor || document.getElementById('btn-ext')).getBoundingClientRect();
  try {
    await extCall('ext_popup_open', { webId: e.web_id, page: e.popup, x: Math.round(r.right), y: Math.round(r.bottom + 8) });
    extPopupShown = true;
  } catch (err) { console.warn('ext popup', err); }
}
function extPopupClose() {
  if (!extPopupShown) return;
  extPopupShown = false;
  extCall('ext_popup_close').catch(() => {});
}

function extOpen() {
  if (typeof closeMenu === 'function') closeMenu();
  if (typeof closeShield === 'function') closeShield();
  if (typeof privClosePop === 'function') privClosePop();
  placePopover($extPop, document.getElementById('btn-ext'));
  ext.view = 'list';
  ext.error = ext.notice = '';
  ext.busy = '';
  extRender();
  $extPop.hidden = false;
  extRefresh();
}

function extClose() {
  if ($extPop && !$extPop.hidden) {
    $extPop.hidden = true;
    if (ext.preview) extCancelStaged();
  }
}

function setupExt() {
  const btn = document.getElementById('btn-ext');
  if (!btn || !$extPop) return;
  btn.addEventListener('click', (e) => {
    e.stopPropagation();
    if (extPopupShown) { extPopupClose(); return; }
    if ($extPop.hidden) extOpen(); else extClose();
  });
  document.addEventListener('click', (e) => {
    if (!$extPop.hidden && !e.composedPath().includes($extPop)) extClose(); // path: the target may have been re-rendered away
  });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') { extClose(); extPopupClose(); } });
  document.addEventListener('mousedown', (e) => { if (!e.composedPath().includes(btn) && !e.target.closest?.('.ext-pin')) extPopupClose(); });
  document.addEventListener('popbro-lang-change', () => { if (!$extPop.hidden) extRender(); });
  // "Add to PopBro" button on a Chrome Web Store page: open the panel with the install preview.
  if (TAURI && typeof onNative === 'function') {
    onNative('ext-store-install', ({ payload: { id } }) => {
      if (ext.busy) return;
      if ($extPop.hidden) extOpen();
      extStage('ext_install_store', { idOrUrl: id }, 'download');
    });
  }
}

setupExt();
extRefresh();
// after a start no page webview exists yet, so WebView2 ids are unknown: refresh once a page has loaded
if (TAURI && typeof onNative === 'function') {
  onNative('tab-loading', ({ payload }) => {
    if (!payload.loading && ext.list.some((e) => e.enabled && e.popup && !e.web_id)) extRefresh();
  });
}
// the vault must be unlocked to list extensions: load them (and the pinned icons) again after unlocking
(() => {
  let was = document.documentElement.classList.contains('locked');
  new MutationObserver(() => {
    const now = document.documentElement.classList.contains('locked');
    if (was && !now) extRefresh();
    was = now;
  }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
})();
