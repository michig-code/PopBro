// PopBro Android UI: tabs, address bar, Dynamic Island, sheets.
// Tabs are native WebViews (Kotlin) shown inside #viewport; whenever a
// sheet or overlay opens, the page is swapped for a snapshot image so the
// glass UI can sit on top of it.

Object.assign(POPBRO_ICONS, {
  star: '<path d="M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.6-5.1-2.7-5.1 2.7 1-5.6-4.1-4 5.7-.8z"/>',
  clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>',
  monitor: '<rect x="3.5" y="4.5" width="17" height="11.5" rx="2"/><path d="M9 20h6M12 16v4"/>',
  share: '<circle cx="17.5" cy="6" r="2.5"/><circle cx="6.5" cy="12" r="2.5"/><circle cx="17.5" cy="18" r="2.5"/><path d="M8.7 10.8l6.6-3.6M8.7 13.2l6.6 3.6"/>',
  backspace: '<path d="M9 5.5h10a1.5 1.5 0 0 1 1.5 1.5v10a1.5 1.5 0 0 1-1.5 1.5H9L3.5 12z"/><path d="M11.5 9.5l5 5M16.5 9.5l-5 5"/>',
});

const tr = (k, p) => t(k, p);
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

const ENGINES = {
  duckduckgo: { name: 'DuckDuckGo', url: 'https://duckduckgo.com/?q=' },
  startpage: { name: 'Startpage', url: 'https://www.startpage.com/do/search?q=' },
  brave: { name: 'Brave Search', url: 'https://search.brave.com/search?q=' },
  ecosia: { name: 'Ecosia', url: 'https://www.ecosia.org/search?q=' },
  google: { name: 'Google', url: 'https://www.google.com/search?q=' },
};

const S = {
  tabs: [],
  active: null,
  nextId: 1,
  sheet: null,
  overlay: false, // address editor / guard / lock on top
  unlocked: false,
  insets: { top: 28, bottom: 16, ime: 0 },
  prefs: { engine: 'duckduckgo', history: true, autolock: 5, session: null },
  pausedAt: 0,
  tabMode: 'normal',
};

const getTab = (id) => S.tabs.find((t) => t.id === id);
const activeTab = () => getTab(S.active);

function hostOf(url) {
  try {
    return new URL(url).hostname.replace(/^www\./, '');
  } catch {
    return '';
  }
}

/* ------------------------------------------------------------ toast */
let toastTimer;
function toast(msg) {
  const el = $('#toast');
  el.textContent = msg;
  el.hidden = false;
  requestAnimationFrame(() => el.classList.add('show'));
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    el.classList.remove('show');
    setTimeout(() => (el.hidden = true), 250);
  }, 2600);
}

/* ------------------------------------------------------------ layout */
function applyInsets() {
  const r = document.documentElement.style;
  r.setProperty('--sat', S.insets.top + 'px');
  r.setProperty('--sab', S.insets.bottom + 'px');
  r.setProperty('--ime', S.insets.ime + 'px');
  document.body.classList.toggle('ime', S.insets.ime > 40 && !S.overlay);
  syncViewport();
}

let vpRaf = 0;
function syncViewport() {
  cancelAnimationFrame(vpRaf);
  vpRaf = requestAnimationFrame(() => {
    const r = $('#viewport').getBoundingClientRect();
    invoke('set_viewport', { x: r.left, y: r.top, width: r.width, height: r.height }).catch(() => {});
  });
}
window.addEventListener('resize', syncViewport);

/* Which tab should be visible natively right now. */
async function showActive() {
  const t = activeTab();
  if (!t || !t.url) setCompact(false);
  const blocked = S.sheet || S.overlay || !S.unlocked || document.body.classList.contains('island-open');
  const live = t && t.native && t.url;
  $('#start').hidden = !!live;
  if (live && !blocked) {
    $('#snapshot').classList.remove('on');
    await invoke('tab_show', { id: t.id }).catch(() => {});
  } else {
    await invoke('tab_hide_all').catch(() => {});
  }
  renderChrome();
}

/* Freeze the page as an image, then hide the native view. */
async function freezePage() {
  const t = activeTab();
  const snap = $('#snapshot');
  if (t && t.native && t.url) {
    try {
      const data = await invoke('tab_snapshot', { id: t.id, scale: 0.5 });
      if (data) {
        t.thumb = data;
        snap.style.backgroundImage = `url("${data}")`;
        snap.classList.add('on');
      }
    } catch {}
  }
  await invoke('tab_hide_all').catch(() => {});
}

/* ------------------------------------------------------------ tabs */
function newTab(url = '', { private: priv = false, opener = null, activate = true } = {}) {
  const t = {
    id: S.nextId++,
    url: '',
    title: '',
    loading: false,
    progress: 0,
    canBack: false,
    canForward: false,
    private: priv,
    native: false,
    trackers: 0,
    scripts: 0,
    thumb: '',
    opener,
    desktop: false,
  };
  S.tabs.push(t);
  if (activate) S.active = t.id;
  if (url) navigate(t, url);
  else if (activate) showActive();
  saveSession();
  renderChrome();
  return t;
}

function selectTab(id) {
  S.active = id;
  saveSession();
  showActive();
}

async function closeTab(id) {
  const i = S.tabs.findIndex((t) => t.id === id);
  if (i < 0) return;
  const [t] = S.tabs.splice(i, 1);
  if (t.native) invoke('tab_close', { id }).catch(() => {});
  if (S.active === id) {
    const same = S.tabs.filter((x) => x.private === t.private);
    const next = getTab(t.opener) || same[Math.min(i, same.length - 1)] || S.tabs[S.tabs.length - 1];
    S.active = next ? next.id : null;
  }
  if (!S.tabs.length) newTab('', { activate: true });
  saveSession();
  if (S.sheet === 'tabs') renderTabGrid();
  if (!S.sheet) showActive();
  renderChrome();
}

/* Input → URL (address or search). */
function toUrl(input, priv) {
  const s = input.trim();
  if (!s) return '';
  if (/^https?:\/\//i.test(s)) return s;
  if (/^[\w-]+(\.[\w-]+)+(:\d+)?(\/\S*)?$/.test(s) && !/\s/.test(s)) return (priv ? 'https://' : 'https://') + s;
  if (/^localhost(:\d+)?(\/\S*)?$/.test(s)) return 'http://' + s;
  const eng = ENGINES[S.prefs.engine] || ENGINES.duckduckgo;
  return eng.url + encodeURIComponent(s);
}

async function navigate(t, url) {
  if (!url) return;
  t.url = url;
  t.loading = true;
  t.progress = 5;
  t.trackers = 0;
  t.scripts = 0;
  const exists = t.native;
  t.native = true;
  renderChrome();
  try {
    const r = await invoke('tab_navigate', { id: t.id, url, private: t.private, exists });
    if (r && r.guard) {
      t.loading = false;
      showGuard(t, r.url, r.guard);
      return;
    }
  } catch (e) {
    t.loading = false;
    if (String(e).includes('private-unsupported')) {
      toast(tr('toast.privateUnsupported'));
      closeTab(t.id);
      return;
    }
    toast(String(e));
  }
  if (t.id === S.active) showActive();
}

function savePrefs() {
  if (S.unlocked) invoke('prefs_set', { prefs: S.prefs }).catch(() => {});
}

function saveSession() {
  if (!S.unlocked) return;
  clearTimeout(saveSession.t);
  saveSession.t = setTimeout(() => {
    const tabs = S.tabs.filter((t) => !t.private && t.url).map((t) => ({ url: t.url, title: t.title }));
    const act = activeTab();
    S.prefs.session = { tabs, active: act && !act.private ? tabs.findIndex((x) => x.url === act.url) : -1 };
    invoke('prefs_set', { prefs: S.prefs }).catch(() => {});
  }, 600);
}

/* ------------------------------------------------------------ chrome */
function renderChrome() {
  const t = activeTab();
  document.body.classList.toggle('private', !!(t && t.private));
  const url = t && t.url;
  const host = url ? hostOf(url) : '';
  const secure = url && url.startsWith('https://');
  $('#addr-text').textContent = host || t?.title || (t && t.private ? tr('addr.privatePlaceholder') : tr('addr.placeholder'));
  $('#addr-text').classList.toggle('dim', !host);
  $('#addr-icon').innerHTML = popbroIcon(url ? (secure ? 'lock' : 'warn') : t && t.private ? 'mask' : 'search');
  $('#addr-icon').classList.toggle('bad', !!url && !secure);
  $('#addr-action').innerHTML = popbroIcon(t && t.loading ? 'close' : 'reload');
  $('#addr-action').hidden = !url;
  $('#btn-back').disabled = !(t && (t.canBack || t.opener || t.url));
  $('#btn-forward').disabled = !(t && t.canForward);
  const n = S.tabs.filter((x) => !x.private).length;
  const np = S.tabs.filter((x) => x.private).length;
  $('#tab-count').textContent = t && t.private ? np : n;
  // progress bar
  const p = $('#progress');
  p.classList.toggle('on', !!(t && t.loading));
  p.firstElementChild.style.width = (t && t.loading ? Math.max(8, t.progress) : 100) + '%';
  renderIsland();
}

function renderIsland() {
  const t = activeTab();
  const isl = $('#island');
  const url = t && t.url;
  let icon = 'shield';
  let text = tr('island.start');
  if (t && t.private) {
    icon = 'mask';
    text = url ? hostOf(url) : tr('island.private');
  } else if (url) {
    icon = url.startsWith('https://') ? 'lock' : 'warn';
    text = t.loading ? hostOf(url) : t.trackers ? tr('island.trackers', { n: t.trackers }) : hostOf(url);
  }
  $('#isl-icon').innerHTML = popbroIcon(icon);
  $('#isl-text').textContent = text;
  const badge = $('#isl-badge');
  badge.hidden = !(t && t.trackers);
  badge.textContent = t ? t.trackers : 0;
  isl.classList.toggle('loading', !!(t && t.loading));
  isl.classList.toggle('private', !!(t && t.private));
  $('#isl-trackers').textContent = t ? t.trackers : 0;
  $('#isl-scripts').textContent = t ? t.scripts : 0;
  $('#isl-tabs').textContent = S.tabs.length;
  $('#isl-conn').textContent = url ? (url.startsWith('https://') ? tr('island.secure') : tr('island.insecure')) : tr('island.secure');
  $('#isl-clock').textContent = new Date().toLocaleTimeString(currentLocale(), { hour: '2-digit', minute: '2-digit' });
}

function pulseIsland() {
  const isl = $('#island');
  isl.classList.remove('pulse');
  void isl.offsetWidth;
  isl.classList.add('pulse');
}

/* tap: expand the island with live info; tap again: protection sheet.
   The expanded island overlaps the page, so the page is frozen meanwhile. */
async function openIsland() {
  const isl = $('#island');
  renderIsland();
  document.body.classList.add('island-open');
  await freezePage();
  isl.classList.add('open');
  clearTimeout(isl._t);
  isl._t = setTimeout(() => closeIsland(), 4500);
}

function closeIsland(keepHidden = false) {
  const isl = $('#island');
  if (!isl.classList.contains('open')) return;
  clearTimeout(isl._t);
  isl.classList.remove('open');
  document.body.classList.remove('island-open');
  if (!keepHidden) setTimeout(() => !S.sheet && !S.overlay && showActive(), 300);
}

$('#island').addEventListener('click', () => {
  if ($('#island').classList.contains('open')) {
    closeIsland(true);
    openSheet('shield');
  } else if (!S.sheet) {
    openIsland();
  }
});

/* ------------------------------------------------------------ start page */
async function renderStart() {
  const box = $('#start-favs');
  let list = [];
  try {
    list = await invoke('bookmarks_list');
  } catch {}
  box.innerHTML = list
    .slice(0, 8)
    .map((b) => {
      const h = hostOf(b.url);
      return `<button class="fav" data-url="${esc(b.url)}"><span class="fav-ico glass">${esc((b.title || h).charAt(0).toUpperCase())}</span><span class="fav-name">${esc(b.title || h)}</span></button>`;
    })
    .join('');
  $('.start-favs-title').hidden = !list.length;
}
$('#start-favs').addEventListener('click', (e) => {
  const b = e.target.closest('.fav');
  if (b) navigate(activeTab() || newTab(), b.dataset.url);
});
$('#start-search').addEventListener('click', () => openEditor());

/* ------------------------------------------------------------ address editor */
async function openEditor() {
  if (S.sheet) await closeSheet(true);
  S.overlay = true;
  document.body.classList.add('editing');
  await freezePage();
  const t = activeTab();
  const ed = $('#edit');
  ed.hidden = false;
  const inp = $('#edit-input');
  inp.value = t && t.url ? t.url : '';
  inp.placeholder = t && t.private ? tr('addr.privatePlaceholder') : tr('addr.placeholder');
  requestAnimationFrame(() => {
    ed.classList.add('open');
    inp.focus();
    inp.select();
  });
  renderSuggest();
}

function closeEditor() {
  const ed = $('#edit');
  if (ed.hidden) return;
  ed.classList.remove('open');
  document.body.classList.remove('editing');
  $('#edit-input').blur();
  setTimeout(() => (ed.hidden = true), 200);
  S.overlay = false;
  showActive();
}

async function renderSuggest() {
  const q = $('#edit-input').value.trim();
  const box = $('#suggest');
  const t = activeTab();
  const rows = [];
  if (q) rows.push({ icon: 'search', title: tr('addr.suggest.search', { q }), url: toUrl(q, t && t.private), go: q });
  let hist = [];
  let marks = [];
  try {
    [hist, marks] = await Promise.all([invoke('history_list', { query: q, limit: 6 }), invoke('bookmarks_list')]);
  } catch {}
  const ql = q.toLowerCase();
  marks
    .filter((b) => !q || b.url.toLowerCase().includes(ql) || (b.title || '').toLowerCase().includes(ql))
    .slice(0, 4)
    .forEach((b) => rows.push({ icon: 'bookmark', title: b.title || hostOf(b.url), sub: b.url, go: b.url }));
  hist
    .filter((h) => !rows.some((r) => r.go === h.url))
    .slice(0, 6)
    .forEach((h) => rows.push({ icon: 'clock', title: h.title || hostOf(h.url), sub: h.url, go: h.url }));
  box.innerHTML = rows
    .map(
      (r) => `<button class="sg glass" data-go="${esc(r.go)}"><span class="sg-ico" >${popbroIcon(r.icon)}</span><span class="sg-txt"><b>${esc(r.title)}</b>${r.sub ? `<small>${esc(r.sub)}</small>` : ''}</span></button>`
    )
    .join('');
}

$('#edit-input').addEventListener('input', () => renderSuggest());
$('#edit-input').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    e.preventDefault();
    go($('#edit-input').value);
  } else if (e.key === 'Escape') closeEditor();
});
$('#edit-clear').addEventListener('click', () => {
  $('#edit-input').value = '';
  $('#edit-input').focus();
  renderSuggest();
});
$('#suggest').addEventListener('click', (e) => {
  const b = e.target.closest('.sg');
  if (b) go(b.dataset.go);
});
$('#edit').addEventListener('click', (e) => {
  if (e.target.id === 'edit' || e.target.id === 'suggest') closeEditor();
});

function go(input) {
  const t = activeTab() || newTab();
  const url = toUrl(input, t.private);
  if (!url) return;
  closeEditor();
  navigate(t, url);
}

$('#address').addEventListener('click', (e) => {
  if (e.target.closest('#addr-action')) {
    const t = activeTab();
    if (!t) return;
    if (t.loading) invoke('tab_stop', { id: t.id }).catch(() => {});
    else invoke('tab_reload', { id: t.id }).catch(() => {});
    return;
  }
  openEditor();
});

/* ------------------------------------------------------------ toolbar */
$('#btn-back').addEventListener('click', () => goBack());
$('#btn-forward').addEventListener('click', () => {
  const t = activeTab();
  if (t) invoke('tab_forward', { id: t.id }).catch(() => {});
});
$('#btn-tabs').addEventListener('click', () => openSheet('tabs'));
$('#btn-menu').addEventListener('click', () => openSheet('menu'));
$('#btn-ai').addEventListener('click', () => openSheet('ai'));

async function goBack() {
  const t = activeTab();
  if (!t) return false;
  if (t.native && (await invoke('tab_back', { id: t.id }).catch(() => false))) return true;
  if (t.opener && getTab(t.opener)) {
    closeTab(t.id);
    return true;
  }
  if (t.url) {
    // back to the start page of this tab
    invoke('tab_close', { id: t.id }).catch(() => {});
    Object.assign(t, { url: '', title: '', native: false, canBack: false, canForward: false, trackers: 0, scripts: 0, loading: false });
    showActive();
    return true;
  }
  return false;
}

/* Android back button */
onNative('back', async () => {
  if (!$('#lock').hidden) return invoke('app_exit').catch(() => {});
  if (!$('#guard').hidden) return guardBack();
  if (!$('#edit').hidden) return closeEditor();
  if ($('#island').classList.contains('open')) return closeIsland();
  if (S.sheet) return closeSheet();
  if (await goBack()) return;
  invoke('app_exit').catch(() => {});
});

/* ------------------------------------------------------------ sheets */
async function openSheet(name) {
  if (S.sheet === name) return;
  setCompact(false);
  if (S.sheet) await closeSheet(true);
  closeIsland(true);
  S.sheet = name;
  document.body.classList.add('sheet-open');
  await freezePage();
  const el = $('#sheet-' + name);
  if (name === 'tabs') {
    S.tabMode = activeTab() && activeTab().private ? 'private' : 'normal';
    renderTabGrid();
  }
  if (name === 'menu') renderMenu();
  if (name === 'shield') renderShield();
  if (window.onSheetOpen) window.onSheetOpen(name);
  document.body.classList.add('sheet-open');
  el.classList.add('open');
  $('#scrim').classList.add('on');
}

function closeSheet(keepHidden = false) {
  return new Promise((res) => {
    if (!S.sheet) return res();
    const el = $('#sheet-' + S.sheet);
    el.classList.remove('open');
    el.style.transform = '';
    $('#scrim').classList.remove('on');
    document.body.classList.remove('sheet-open');
    S.sheet = null;
    if (keepHidden) return res();
    setTimeout(() => {
      if (!S.sheet) showActive();
      res();
    }, 230);
  });
}
$('#scrim').addEventListener('click', () => closeSheet());

/* swipe a sheet down to close it */
$$('.sheet').forEach((sh) => {
  let y0 = null;
  let dy = 0;
  const grip = sh.querySelector('.grip');
  const start = (e) => {
    y0 = e.touches[0].clientY;
    dy = 0;
    sh.style.transition = 'none';
  };
  const move = (e) => {
    if (y0 === null) return;
    dy = Math.max(0, e.touches[0].clientY - y0);
    sh.style.transform = `translateY(${dy}px)`;
  };
  const end = () => {
    if (y0 === null) return;
    y0 = null;
    sh.style.transition = '';
    sh.style.transform = '';
    if (dy > 90) closeSheet();
  };
  [grip, sh.querySelector('.sheet-head')].filter(Boolean).forEach((h) => {
    h.addEventListener('touchstart', start, { passive: true });
    h.addEventListener('touchmove', move, { passive: true });
    h.addEventListener('touchend', end);
  });
});

/* tabs overview */
function renderTabGrid() {
  $$('#tabs-seg button').forEach((b) => b.classList.toggle('on', b.dataset.mode === S.tabMode));
  $('#sheet-tabs').classList.toggle('private', S.tabMode === 'private');
  const list = S.tabs.filter((t) => t.private === (S.tabMode === 'private'));
  const grid = $('#tab-grid');
  if (!list.length) {
    grid.innerHTML = `<div class="tab-empty">${popbroIcon(S.tabMode === 'private' ? 'mask' : 'tabs')}<b>${tr('tabs.empty')}</b>${S.tabMode === 'private' ? `<p>${tr('tabs.emptyPrivate')}</p>` : ''}</div>`;
    return;
  }
  grid.innerHTML = list
    .map((t) => {
      const title = t.title || (t.url ? hostOf(t.url) : tr('tabs.startPage'));
      const thumb = t.thumb ? `style="background-image:url('${t.thumb}')"` : '';
      return `<div class="tcard glass ${t.id === S.active ? 'active' : ''}" data-id="${t.id}">
        <div class="tcard-head"><span class="tcard-title">${esc(title)}</span><button class="tcard-x" data-close="${t.id}">${popbroIcon('close')}</button></div>
        <div class="tcard-thumb ${t.url ? '' : 'start'}" ${thumb}>${t.url ? '' : '<img src="shared/logo.svg" alt="">'}</div></div>`;
    })
    .join('');
}

$('#tab-grid').addEventListener('click', (e) => {
  const x = e.target.closest('[data-close]');
  if (x) {
    e.stopPropagation();
    const card = x.closest('.tcard');
    card.classList.add('gone');
    setTimeout(() => closeTab(+x.dataset.close), 180);
    return;
  }
  const c = e.target.closest('.tcard');
  if (c) {
    S.active = +c.dataset.id;
    saveSession();
    closeSheet();
  }
});
$('#tabs-seg').addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  S.tabMode = b.dataset.mode;
  renderTabGrid();
});
$('#tabs-new').addEventListener('click', async () => {
  await closeSheet(true);
  newTab('', { private: S.tabMode === 'private' });
  openEditor();
});
$('#tabs-done').addEventListener('click', () => closeSheet());
$('#tabs-close-all').addEventListener('click', () => {
  const priv = S.tabMode === 'private';
  S.tabs.filter((t) => t.private === priv).forEach((t) => t.native && invoke('tab_close', { id: t.id }).catch(() => {}));
  S.tabs = S.tabs.filter((t) => t.private !== priv);
  if (!getTab(S.active)) S.active = S.tabs.length ? S.tabs[S.tabs.length - 1].id : null;
  if (!S.tabs.length) newTab('', { activate: true });
  saveSession();
  renderTabGrid();
  renderChrome();
});

/* menu */
async function renderMenu() {
  buildThemePicker();
  const t = activeTab();
  const url = t && t.url;
  let marked = false;
  if (url && !t.private) marked = await invoke('bookmark_is', { url }).catch(() => false);
  const bm = $('#menu-bookmark');
  bm.disabled = !url || t.private;
  bm.classList.toggle('on', marked);
  bm.lastElementChild.textContent = tr(marked ? 'menu.removeBookmark' : 'menu.addBookmark');
  bm.firstElementChild.innerHTML = popbroIcon(marked ? 'star' : 'bookmark');
  $('[data-act="share"]').disabled = !url;
  const d = $('#menu-desktop');
  d.disabled = !url;
  d.classList.toggle('on', !!(t && t.desktop));
}

$('#sheet-menu').addEventListener('click', async (e) => {
  const b = e.target.closest('[data-act]');
  if (!b || b.disabled) return;
  const t = activeTab();
  switch (b.dataset.act) {
    case 'new':
      await closeSheet(true);
      newTab();
      openEditor();
      break;
    case 'new-private':
      await closeSheet(true);
      newTab('', { private: true });
      openEditor();
      break;
    case 'bookmark': {
      const on = b.classList.contains('on');
      if (on) await invoke('bookmark_remove', { url: t.url });
      else await invoke('bookmark_add', { title: t.title || hostOf(t.url), url: t.url });
      toast(tr(on ? 'toast.unbookmarked' : 'toast.bookmarked'));
      renderMenu();
      renderStart();
      break;
    }
    case 'share':
      invoke('share_url', { url: t.url }).catch(() => {});
      closeSheet();
      break;
    case 'desktop':
      t.desktop = !t.desktop;
      invoke('tab_set_desktop', { id: t.id, enabled: t.desktop }).catch(() => {});
      closeSheet();
      break;
    case 'bookmarks':
      openList('bookmarks');
      break;
    case 'history':
      openList('history');
      break;
    case 'shield':
      openSheet('shield');
      break;
    case 'settings':
      openSheet('settings');
      break;
    case 'lock':
      await closeSheet(true);
      lockNow();
      break;
  }
});

/* bookmarks / history list */
let listKind = 'bookmarks';
async function openList(kind) {
  listKind = kind;
  await openSheet('list');
  renderList();
}
async function renderList() {
  $('#list-title').textContent = tr(listKind === 'history' ? 'list.history' : 'list.bookmarks');
  $('#list-clear').hidden = listKind !== 'history';
  const items = await invoke(listKind === 'history' ? 'history_list' : 'bookmarks_list', listKind === 'history' ? { limit: 200 } : {}).catch(() => []);
  $('#list').innerHTML = items.length
    ? items
        .map(
          (i) => `<div class="li"><button class="li-main" data-go="${esc(i.url)}"><span class="fav-ico glass">${esc((i.title || hostOf(i.url)).charAt(0).toUpperCase())}</span><span class="sg-txt"><b>${esc(i.title || hostOf(i.url))}</b><small>${esc(i.url)}</small></span></button>${listKind === 'bookmarks' ? `<button class="li-x" data-del="${esc(i.url)}">${popbroIcon('trash')}</button>` : ''}</div>`
        )
        .join('')
    : `<p class="empty">${tr(listKind === 'history' ? 'list.emptyHistory' : 'list.emptyBookmarks')}</p>`;
}
$('#list').addEventListener('click', async (e) => {
  const del = e.target.closest('[data-del]');
  if (del) {
    await invoke('bookmark_remove', { url: del.dataset.del });
    renderList();
    renderStart();
    return;
  }
  const g = e.target.closest('[data-go]');
  if (g) {
    await closeSheet(true);
    const t = activeTab() && !activeTab().private ? activeTab() : newTab();
    navigate(t, g.dataset.go);
  }
});
$('#list-clear').addEventListener('click', async () => {
  await invoke('history_clear');
  renderList();
});

/* protection sheet */
function renderShield() {
  const t = activeTab();
  $('#shield-host').textContent = t && t.url ? hostOf(t.url) : tr('shield.noPage');
  $('#sh-trackers').textContent = t ? t.trackers : 0;
  $('#sh-scripts').textContent = t ? t.scripts : 0;
}
$('#sw-blocker').addEventListener('change', (e) => {
  S.prefs.blocker = e.target.checked;
  savePrefs();
  invoke('protection_set', { blocker: e.target.checked }).catch(() => {});
});
$('#sw-guard').addEventListener('change', (e) => {
  S.prefs.guard = e.target.checked;
  savePrefs();
  invoke('protection_set', { guard: e.target.checked }).catch(() => {});
});

/* ------------------------------------------------------------ guard */
let guardFor = null;
function showGuard(t, url, verdict) {
  guardFor = { id: t.id, url };
  S.overlay = true;
  invoke('tab_hide_all').catch(() => {});
  $('#guard-host').textContent = verdict.host || hostOf(url);
  $('#guard-reasons').innerHTML = (verdict.reasons || [])
    .map((r) => `<li>${esc(tr('guard.reason.' + r.code, { detail: r.detail }))}</li>`)
    .join('');
  const g = $('#guard');
  g.hidden = false;
  requestAnimationFrame(() => g.classList.add('open'));
}
function hideGuard() {
  const g = $('#guard');
  g.classList.remove('open');
  setTimeout(() => (g.hidden = true), 200);
  S.overlay = false;
  guardFor = null;
}
function guardBack() {
  const f = guardFor;
  hideGuard();
  const t = f && getTab(f.id);
  if (t && !t.canBack) {
    invoke('tab_close', { id: t.id }).catch(() => {});
    Object.assign(t, { url: '', title: '', native: false });
  }
  showActive();
}
$('#guard-back').addEventListener('click', guardBack);
$('#guard-go').addEventListener('click', () => {
  const f = guardFor;
  hideGuard();
  if (!f) return;
  const t = getTab(f.id);
  if (t) {
    t.url = f.url;
    t.native = true;
  }
  invoke('guard_proceed', { id: f.id, url: f.url }).catch(() => {});
  showActive();
});

/* ------------------------------------------------------------ native events */
onNative('insets', (d) => {
  S.insets = { top: d.top || 0, bottom: d.bottom || 0, ime: d.ime || 0 };
  applyInsets();
});
onNative('nav', (d) => {
  const t = getTab(d.id);
  if (!t) return;
  if (d.url && /^https?:/.test(d.url)) t.url = d.url;
  t.canBack = !!d.canBack;
  t.canForward = !!d.canForward;
  if (t.id === S.active) renderChrome();
  saveSession();
});
onNative('loading', (d) => {
  const t = getTab(d.id);
  if (!t) return;
  const was = t.loading;
  t.loading = d.loading;
  if (d.loading) {
    t.progress = 10;
    t.trackers = 0;
    t.scripts = 0;
  }
  if (was && !d.loading && !t.private && t.url && S.prefs.history !== false) {
    invoke('history_add', { title: t.title || hostOf(t.url), url: t.url }).catch(() => {});
  }
  if (t.id === S.active) renderChrome();
});
/* fold the tool row away while reading, bring it back on scroll up */
function setCompact(on) {
  if (document.body.classList.contains('compact') === on) return;
  document.body.classList.toggle('compact', on);
  setTimeout(syncViewport, 270);
}
onNative('scroll', (d) => {
  if (d.id !== S.active || S.sheet || S.overlay) return;
  setCompact(d.dir > 0 && d.y > 60);
});

onNative('progress', (d) => {
  const t = getTab(d.id);
  if (!t) return;
  t.progress = d.progress;
  if (t.id === S.active) {
    $('#progress').firstElementChild.style.width = Math.max(8, d.progress) + '%';
  }
});
onNative('title', (d) => {
  const t = getTab(d.id);
  if (!t) return;
  t.title = d.title;
  if (t.id === S.active) renderChrome();
  saveSession();
});
onNative('blocked', (d) => {
  const t = getTab(d.id);
  if (!t) return;
  t.trackers = d.count;
  if (t.id === S.active) {
    renderIsland();
    pulseIsland();
  }
});
onNative('script-blocked', (d) => {
  const t = getTab(d.id);
  if (!t) return;
  t.scripts = d.count;
  if (t.id === S.active) {
    renderIsland();
    toast(tr('toast.scriptBlocked'));
  }
});
onNative('guard', (d) => {
  const t = getTab(d.id);
  if (t) showGuard(t, d.url, d.verdict || {});
});
onNative('open', (d) => {
  const from = getTab(d.from);
  newTab(d.url, { private: !!(from && from.private), opener: d.from });
});
onNative('crashed', (d) => {
  const t = getTab(d.id);
  if (t) {
    t.native = false;
    t.url = '';
  }
  toast(tr('toast.crashed'));
  showActive();
});
onNative('download', (d) => toast(d.error ? tr('toast.downloadFailed') : tr('toast.download', { name: d.name })));
onNative('filechooser', () => invoke('pick_files').catch(() => {}));
onNative('fullscreen', (d) => document.body.classList.toggle('fullscreen', !!d.on));
onNative('lifecycle', (d) => {
  if (d.state === 'pause') S.pausedAt = Date.now();
  else if (d.state === 'resume' && S.unlocked && S.pausedAt) {
    const mins = Number(S.prefs.autolock);
    if (mins >= 0 && Date.now() - S.pausedAt >= mins * 60000) lockNow();
    S.pausedAt = 0;
  }
});

/* ------------------------------------------------------------ lock / unlock */
async function afterUnlock() {
  S.unlocked = true;
  try {
    S.prefs = Object.assign(S.prefs, await invoke('prefs_get'));
  } catch {}
  $('#sw-blocker').checked = S.prefs.blocker !== false;
  $('#sw-guard').checked = S.prefs.guard !== false;
  $('#app').setAttribute('aria-hidden', 'false');
  // restore the last session (normal tabs only, lazily loaded)
  S.tabs = [];
  S.active = null;
  const sess = S.prefs.session;
  if (sess && sess.tabs && sess.tabs.length) {
    sess.tabs.forEach((x) => {
      const t = newTab('', { activate: false });
      t.url = x.url;
      t.title = x.title;
      t.restore = true;
    });
    const act = S.tabs[sess.active] || S.tabs[S.tabs.length - 1];
    S.active = act.id;
  }
  if (!S.tabs.length) newTab('', { activate: true });
  renderStart();
  syncViewport();
  await showActive();
}

/* Restored tabs get their WebView when first shown. */
const _showActive = showActive;
showActive = async function () {
  const t = activeTab();
  if (t && t.restore) {
    t.restore = false;
    const url = t.url;
    t.url = '';
    navigate(t, url);
    return;
  }
  return _showActive();
};

async function lockNow() {
  S.unlocked = false;
  if (S.sheet) await closeSheet(true);
  closeEditor();
  await invoke('vault_lock').catch(() => {});
  S.tabs.forEach((t) => (t.native = false));
  S.tabs = [];
  showLock();
}

/* ------------------------------------------------------------ boot */
function themeBars() {
  const light = document.documentElement.dataset.theme === 'pop-light';
  invoke('set_bars', { dark: !light }).catch(() => {});
}
const _applyTheme = applyTheme;
applyTheme = function (id) {
  _applyTheme(id);
  themeBars();
};

window.addEventListener('popbro-lang-change', () => {
  renderChrome();
  if (S.sheet === 'tabs') renderTabGrid();
  if (S.sheet === 'menu') renderMenu();
});

function boot() {
  if (!TAURI) document.documentElement.classList.add('preview');
  hydrateIcons();
  applyI18n();
  applyTheme(localStorage.getItem(THEME_KEY) || POPBRO_THEMES[0].id);
  applyInsets();
  renderChrome();
  setInterval(() => $('#island').classList.contains('open') && renderIsland(), 15000);
  showLock();
}

document.addEventListener('DOMContentLoaded', boot);
