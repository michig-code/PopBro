// PopBro Android extras: downloads (menu, ask-where-to-save, progress in
// the Dynamic Island), long-press menu for links/images, find in page,
// text size, incognito keyboard. Hooks into app.js by wrapping a few of
// its global functions.

const nat = (cmd, args = {}) => invoke('native_call', { cmd, args });

S.downloads = [];
let findTab = null;
S.notice = null;
S.prefs.dlAsk = S.prefs.dlAsk ?? false;
S.prefs.incognitoKeyboard = S.prefs.incognitoKeyboard ?? false;

function fmtBytes(n) {
  if (!(n > 0)) return '0 B';
  const u = ['B', 'KB', 'MB', 'GB'];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toLocaleString(currentLocale(), { maximumFractionDigits: i ? 1 : 0 })} ${u[i]}`;
}
const extOf = (name) => {
  const m = /\.([a-z0-9]{1,5})$/i.exec(name || '');
  return m ? m[1].toUpperCase() : 'FILE';
};

/* ------------------------------------------------------------ Dynamic Island activity
   Native tab WebViews sit on top of the UI, so a toast above the bar would be
   hidden behind the page. Messages go into the Dynamic Island instead. */
function notice(text, icon = 'spark', action = null, ms = 2800) {
  S.notice = { text, icon, action, until: Date.now() + ms };
  renderIsland();
  pulseIsland();
  clearTimeout(notice.t);
  notice.t = setTimeout(renderIsland, ms + 30);
}

const pageLive = () => {
  const t = activeTab();
  return !!(t && t.native && t.url && S.unlocked && !S.sheet && !S.overlay && !document.body.classList.contains('island-open'));
};

const baseToast = toast;
toast = function (msg) {
  if (pageLive()) notice(msg);
  else baseToast(msg);
};

const baseRenderIsland = renderIsland;
renderIsland = function () {
  baseRenderIsland();
  const isl = $('#island');
  const run = S.downloads.filter((d) => d.status === 'running');
  const n = S.notice && Date.now() < S.notice.until ? S.notice : null;
  isl.classList.toggle('notice', !!n);
  isl.classList.toggle('dl', !n && run.length > 0);
  if (n) {
    $('#isl-icon').innerHTML = popbroIcon(n.icon);
    $('#isl-text').textContent = n.text;
  } else if (run.length) {
    const total = run.reduce((a, d) => a + (d.total > 0 ? d.total : 0), 0);
    const done = run.reduce((a, d) => a + d.done, 0);
    const pct = total > 0 ? Math.min(100, Math.round((done / total) * 100)) : null;
    const name = run.length > 1 ? `${run.length} × ${tr('dl.title')}` : run[0].name;
    $('#isl-icon').innerHTML = popbroIcon('download');
    $('#isl-text').textContent = tr('dl.island', { pct: pct === null ? fmtBytes(done) : pct + ' %', name });
    isl.style.setProperty('--dlp', (pct === null ? 35 : pct) + '%');
  }
};

// Taps on an island that shows a download / notice act on it first.
$('#island').addEventListener(
  'click',
  (e) => {
    if ($('#island').classList.contains('open')) return;
    const n = S.notice && Date.now() < S.notice.until ? S.notice : null;
    if (n && n.action) {
      e.stopImmediatePropagation();
      S.notice = null;
      n.action();
      renderIsland();
    } else if (!n && S.downloads.some((d) => d.status === 'running') && !S.sheet) {
      e.stopImmediatePropagation();
      openSheet('downloads');
    }
  },
  true
);

/* ------------------------------------------------------------ incognito keyboard */
let kbdState = '';
function syncKeyboard() {
  if (!S.unlocked || !TAURI) {
    kbdState = '';
    return;
  }
  const t = activeTab();
  const priv = !!(t && t.private);
  const always = !!S.prefs.incognitoKeyboard;
  const k = `${priv}|${always}`;
  if (k === kbdState) return;
  kbdState = k;
  nat('setKeyboard', { incognito: priv, always }).catch(() => (kbdState = ''));
}

const baseRenderChrome = renderChrome;
renderChrome = function () {
  baseRenderChrome();
  syncKeyboard();
  if (findTab !== null && findTab !== S.active) closeFind();
};

/* ------------------------------------------------------------ menu */
const ZOOMS = [100, 115, 130, 150, 85];
const baseRenderMenu = renderMenu;
renderMenu = async function () {
  await baseRenderMenu();
  const t = activeTab();
  const live = !!(t && t.url && t.native);
  $('#menu-find').disabled = !live;
  $('#menu-copy').disabled = !(t && t.url);
  $('#menu-zoom').disabled = !live;
  $('#menu-zoom-label').textContent = tr('menu.zoom', { n: (t && t.zoom) || 100 });
  $('#menu-zoom').classList.toggle('on', !!(t && t.zoom && t.zoom !== 100));
  $('#menu-downloads').classList.toggle('on', S.downloads.some((d) => d.status === 'running'));
};

$('#sheet-menu').addEventListener('click', async (e) => {
  const b = e.target.closest('[data-act]');
  if (!b || b.disabled) return;
  const t = activeTab();
  switch (b.dataset.act) {
    case 'downloads':
      openSheet('downloads');
      break;
    case 'find':
      await closeSheet(true);
      openFind();
      break;
    case 'copy':
      await nat('copyText', { id: 0, url: t.url }).catch(() => {});
      closeSheet();
      setTimeout(() => toast(tr('toast.copied')), 260);
      break;
    case 'zoom': {
      const z = ZOOMS[(ZOOMS.indexOf(t.zoom || 100) + 1) % ZOOMS.length];
      t.zoom = z;
      nat('setZoom', { id: t.id, zoom: z }).catch(() => {});
      renderMenu();
      break;
    }
  }
});

/* ------------------------------------------------------------ sheets hook */
const prevSheetOpen = window.onSheetOpen;
window.onSheetOpen = (name) => {
  if (prevSheetOpen) prevSheetOpen(name);
  if (name === 'downloads') loadDownloads();
};

/* ------------------------------------------------------------ downloads */
async function loadDownloads() {
  try {
    const r = await nat('downloadsList');
    S.downloads = (r && r.items) || [];
  } catch {}
  renderDownloads();
}

function dlStatus(d) {
  const tags = [];
  if (d.status === 'running') tags.push(d.total > 0 ? tr('dl.running', { done: fmtBytes(d.done), total: fmtBytes(d.total) }) : tr('dl.runningUnknown', { done: fmtBytes(d.done) }));
  else if (d.status === 'done') tags.push(tr('dl.done', { size: fmtBytes(d.total || d.done) }));
  else tags.push(tr(d.status === 'canceled' ? 'dl.canceled' : 'dl.failed'));
  if (d.private) tags.push(tr('dl.private'));
  if (d.kind === 'saf') tags.push(tr('dl.picked'));
  return tags.join(' · ');
}

function renderDownloads() {
  if (S.sheet !== 'downloads') return;
  const items = [...S.downloads].reverse();
  $('#dl-list').innerHTML = items.length
    ? items
        .map((d) => {
          const pct = d.total > 0 ? Math.min(100, (d.done / d.total) * 100) : 30;
          const btns =
            d.status === 'running'
              ? `<button class="li-x" data-dl-cancel="${esc(d.id)}" aria-label="${esc(tr('dl.cancel'))}">${popbroIcon('close')}</button>`
              : d.status === 'done'
                ? `<button class="li-x" data-dl-remove="${esc(d.id)}" aria-label="${esc(tr('dl.remove'))}">${popbroIcon('close')}</button><button class="li-x" data-dl-delete="${esc(d.id)}" aria-label="${esc(tr('dl.delete'))}">${popbroIcon('trash')}</button>`
                : `<button class="li-x" data-dl-remove="${esc(d.id)}" aria-label="${esc(tr('dl.remove'))}">${popbroIcon('close')}</button>`;
          return `<div class="li dl-item ${esc(d.status)}"><button class="li-main" ${d.status === 'done' ? `data-dl-open="${esc(d.id)}"` : ''}><span class="dl-ext">${esc(extOf(d.name))}</span><span class="sg-txt"><b>${esc(d.name)}</b><small>${esc(dlStatus(d))}</small>${d.status === 'running' ? `<span class="dl-bar ${d.total > 0 ? '' : 'indet'}"><i style="width:${pct}%"></i></span>` : ''}</span></button>${btns}</div>`;
        })
        .join('')
    : `<p class="empty">${tr('dl.empty')}</p>`;
}

function openDownload(id) {
  nat('downloadOpen', { id, name: '' }).catch((e) => toast(String(e).includes('noapp') ? tr('dl.noApp') : tr('toast.downloadFailed')));
}

$('#dl-list').addEventListener('click', async (e) => {
  const o = e.target.closest('[data-dl-open]');
  if (o) return openDownload(o.dataset.dlOpen);
  const c = e.target.closest('[data-dl-cancel]');
  if (c) return nat('downloadCancel', { id: c.dataset.dlCancel, name: '' }).catch(() => {});
  const r = e.target.closest('[data-dl-remove]');
  if (r) return nat('downloadRemove', { id: r.dataset.dlRemove, name: '', deleteFile: false }).catch(() => {});
  const d = e.target.closest('[data-dl-delete]');
  if (d) return nat('downloadRemove', { id: d.dataset.dlDelete, name: '', deleteFile: true }).catch(() => {});
});
$('#dl-folder').addEventListener('click', () => nat('downloadsFolder').catch(() => {}));
$('#dl-clear').addEventListener('click', () => nat('downloadsClear').catch(() => {}));

onNative('downloads', (d) => {
  S.downloads = d.items || [];
  renderDownloads();
  renderIsland();
});

onNative('download-request', async (d) => {
  if (!S.prefs.dlAsk) {
    await nat('downloadStart', { id: d.id, name: d.name, mode: 'auto' }).catch(() => {});
    notice(tr('toast.download', { name: d.name }), 'download', () => openSheet('downloads'), 2200);
    return;
  }
  S.dlPending = d;
  await openSheet('dlask');
  $('#dlask-name').value = d.name;
  $('#dlask-ext').textContent = extOf(d.name);
  $('#dlask-info').textContent = [d.total > 0 ? fmtBytes(d.total) : '', hostOf(d.url)].filter(Boolean).join(' · ');
  $('#dlask-always').checked = true;
});

onNative('download-finished', (d) => {
  if (d.status === 'done') notice(tr('dl.finished', { name: d.name }), 'check', () => openDownload(d.id), 6000);
  else if (d.status === 'failed') notice(tr('toast.downloadFailed'), 'warn', () => openSheet('downloads'), 4000);
});

onNative('download-error', (d) => toast(d.reason === 'unsupported' ? tr('dl.unsupported') : tr('toast.downloadFailed')));

async function startPending(mode) {
  const d = S.dlPending;
  if (!d) return;
  S.dlPending = null;
  const name = $('#dlask-name').value.trim() || d.name;
  await closeSheet();
  await nat('downloadStart', { id: d.id, name, mode }).catch(() => {});
  if (mode === 'auto') notice(tr('toast.download', { name }), 'download', () => openSheet('downloads'), 2200);
}
$('#dlask-go').addEventListener('click', () => startPending('auto'));
$('#dlask-pick').addEventListener('click', () => startPending('pick'));
$('#dlask-cancel').addEventListener('click', async () => {
  const d = S.dlPending;
  S.dlPending = null;
  if (d) nat('downloadCancel', { id: d.id, name: '' }).catch(() => {});
  closeSheet();
});
$('#dlask-always').addEventListener('change', (e) => {
  S.prefs.dlAsk = e.target.checked;
  savePrefs();
});

/* ------------------------------------------------------------ long press on links / images */
onNative('context', async (d) => {
  if (d.id !== S.active || S.overlay) return;
  S.ctx = d;
  const link = d.link || '';
  const img = d.image || '';
  const web = (u) => /^https?:/i.test(u);
  const rows = [];
  if (link && web(link)) rows.push(['openTab', 'tab-new'], ['openBg', 'tabs'], ['openPrivate', 'mask']);
  if (link) rows.push(['copyLink', 'copy'], ['shareLink', 'share']);
  if (link && web(link)) rows.push(['downloadLink', 'download']);
  if (img) rows.push(['openImage', 'image'], ['downloadImage', 'download'], ['copyImage', 'copy']);
  $('#ctx-head').innerHTML = `${img ? `<span class="ctx-img" style="background-image:url(&quot;${esc(img)}&quot;)"></span>` : `<span class="fav-ico glass">${esc(hostOf(link).charAt(0).toUpperCase() || '·')}</span>`}<span class="sg-txt"><b>${esc(hostOf(link || img))}</b><small>${esc(link || img)}</small></span>`;
  $('#ctx-list').innerHTML = rows.map(([k, ic]) => `<button data-ctx="${k}"><span data-icon="${ic}">${popbroIcon(ic)}</span><span>${esc(tr('ctx.' + k))}</span></button>`).join('');
  openSheet('ctx');
});

$('#ctx-list').addEventListener('click', async (e) => {
  const b = e.target.closest('[data-ctx]');
  if (!b || !S.ctx) return;
  const { id, link, image } = S.ctx;
  const from = getTab(id);
  const priv = !!(from && from.private);
  switch (b.dataset.ctx) {
    case 'openTab':
      await closeSheet(true);
      newTab(link, { private: priv, opener: id });
      break;
    case 'openBg':
      newTab(link, { private: priv, opener: id, activate: false });
      await closeSheet();
      toast(tr('toast.bgTab'));
      break;
    case 'openPrivate':
      await closeSheet(true);
      newTab(link, { private: true });
      break;
    case 'copyLink':
    case 'copyImage':
      await nat('copyText', { id: 0, url: b.dataset.ctx === 'copyLink' ? link : image }).catch(() => {});
      await closeSheet();
      toast(tr('toast.copied'));
      break;
    case 'shareLink':
      closeSheet();
      invoke('share_url', { url: link }).catch(() => {});
      break;
    case 'downloadLink':
    case 'downloadImage':
      await closeSheet();
      nat('downloadUrl', { id, url: b.dataset.ctx === 'downloadLink' ? link : image }).catch(() => toast(tr('toast.downloadFailed')));
      break;
    case 'openImage':
      await closeSheet(true);
      newTab(image, { private: priv, opener: id });
      break;
  }
  S.ctx = null;
});

/* ------------------------------------------------------------ find in page */
function openFind() {
  const t = activeTab();
  if (!t || !t.native) return;
  findTab = t.id;
  setCompact(false);
  document.body.classList.add('finding');
  $('#findbar').hidden = false;
  $('#find-count').textContent = '';
  const inp = $('#find-input');
  inp.value = '';
  syncViewport();
  showActive();
  setTimeout(() => inp.focus(), 60);
}
function closeFind() {
  if (findTab === null) return;
  const id = findTab;
  findTab = null;
  nat('find', { id, text: '' }).catch(() => {});
  $('#find-input').blur();
  $('#findbar').hidden = true;
  document.body.classList.remove('finding');
  syncViewport();
}
window.findOpen = () => findTab !== null;
window.closeFind = closeFind;

let findDeb;
$('#find-input').addEventListener('input', (e) => {
  clearTimeout(findDeb);
  const text = e.target.value;
  findDeb = setTimeout(() => findTab !== null && nat('find', { id: findTab, text }).catch(() => {}), 140);
  if (!text) $('#find-count').textContent = '';
});
$('#find-input').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') {
    e.preventDefault();
    nat('findNext', { id: findTab, text: '', forward: true }).catch(() => {});
  }
});
$('#find-next').addEventListener('click', () => nat('findNext', { id: findTab, text: '', forward: true }).catch(() => {}));
$('#find-prev').addEventListener('click', () => nat('findNext', { id: findTab, text: '', forward: false }).catch(() => {}));
$('#find-close').addEventListener('click', closeFind);
onNative('find', (d) => {
  if (d.id !== findTab) return;
  const c = $('#find-count');
  c.textContent = $('#find-input').value ? (d.count ? `${d.active + 1}/${d.count}` : tr('find.none')) : '';
  c.classList.toggle('none', !d.count);
});

/* ------------------------------------------------------------ settings */
const baseRenderSettings = window.renderSettings;
window.renderSettings = async function () {
  await baseRenderSettings();
  $('#set-kbd').checked = !!S.prefs.incognitoKeyboard;
  $('#set-dlask').checked = !!S.prefs.dlAsk;
};
$('#set-kbd').addEventListener('change', (e) => {
  S.prefs.incognitoKeyboard = e.target.checked;
  savePrefs();
  syncKeyboard();
  if (e.target.checked) toast(tr('island.kbd'));
});
$('#set-dlask').addEventListener('change', (e) => {
  S.prefs.dlAsk = e.target.checked;
  savePrefs();
});
