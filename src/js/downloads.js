// Download manager (like Chrome's download bubble / Firefox's downloads panel):
// a download button with a progress ring appears on the glass island after the
// first download; its panel lists this session's downloads with progress,
// speed, time left, pause / resume / cancel, open and "show in folder".
// A new download opens the panel briefly (setting "download_popup"); with
// "download_ask" a Save dialog asks where each file goes (downloads.rs).
registerStrings('de', {
  'dl.title': 'Downloads',
  'dl.empty': 'Noch keine Downloads in dieser Sitzung',
  'dl.folder': 'Download-Ordner öffnen',
  'dl.clear': 'Liste leeren',
  'dl.pause': 'Pausieren',
  'dl.resume': 'Fortsetzen',
  'dl.cancel': 'Abbrechen',
  'dl.retry': 'Erneut versuchen',
  'dl.open': 'Öffnen',
  'dl.show': 'Im Ordner anzeigen',
  'dl.remove': 'Aus der Liste entfernen',
  'dl.copy': 'Link kopieren',
  'dl.of': '{a} von {b}',
  'dl.left': 'noch {t}',
  'dl.done': 'Fertig',
  'dl.paused': 'Pausiert',
  'dl.failed': 'Fehlgeschlagen',
  'dl.cancelled': 'Abgebrochen',
  'dl.asking': 'Speicherort wählen …',
  'dl.started': 'Download gestartet',
  'dl.finished': 'Download fertig',
  'dl.active': '{n} Downloads laufen',
  'dl.shot': 'Screenshot',
  'dl.shotLong': 'Screenshot der Seite',
  'dl.shotNone': 'Hier gibt es keine Webseite zum Abfotografieren',
  'set.dlAsk': 'Vor jedem Download fragen, wo gespeichert wird',
  'set.dlAskSub': 'Öffnet einen Speichern-Dialog statt direkt in den Ordner zu laden',
  'set.dlPopup': 'Download-Liste bei neuem Download zeigen',
  'set.dlPopupSub': 'Die Liste klappt kurz auf, wenn ein Download startet',
});
registerStrings('en', {
  'dl.title': 'Downloads',
  'dl.empty': 'No downloads in this session yet',
  'dl.folder': 'Open download folder',
  'dl.clear': 'Clear list',
  'dl.pause': 'Pause',
  'dl.resume': 'Resume',
  'dl.cancel': 'Cancel',
  'dl.retry': 'Retry',
  'dl.open': 'Open',
  'dl.show': 'Show in folder',
  'dl.remove': 'Remove from list',
  'dl.copy': 'Copy link',
  'dl.of': '{a} of {b}',
  'dl.left': '{t} left',
  'dl.done': 'Done',
  'dl.paused': 'Paused',
  'dl.failed': 'Failed',
  'dl.cancelled': 'Cancelled',
  'dl.asking': 'Choosing location …',
  'dl.started': 'Download started',
  'dl.finished': 'Download finished',
  'dl.active': '{n} downloads running',
  'dl.shot': 'Screenshot',
  'dl.shotLong': 'Page screenshot',
  'dl.shotNone': 'There is no web page to capture here',
  'set.dlAsk': 'Ask where to save each file',
  'set.dlAskSub': 'Opens a Save dialog instead of saving straight to the folder',
  'set.dlPopup': 'Show the download list on new downloads',
  'set.dlPopupSub': 'The list opens briefly when a download starts',
});

const dls = new Map(); // id -> download (from downloads.rs) + speed
let dlAutoClose = 0;
const dlSeen = new Set(); // ids that already got their start notice

const DL_RUNNING = new Set(['progress', 'asking']);
const $dlBtn = document.getElementById('btn-dl');
const $dlPop = document.getElementById('dl-pop');
const $dlList = document.getElementById('dl-list');

function dlSize(n) {
  if (!(n > 0)) return '0 B';
  const u = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
  const v = n / 1024 ** i;
  return `${new Intl.NumberFormat(currentLocale(), { maximumFractionDigits: v < 10 && i ? 1 : 0 }).format(v)} ${u[i]}`;
}

function dlTime(s) {
  s = Math.max(1, Math.round(s));
  if (s < 60) return `${s} s`;
  if (s < 3600) return `${Math.round(s / 60)} min`;
  return `${Math.floor(s / 3600)} h ${Math.round((s % 3600) / 60)} min`;
}

function dlKind(d) {
  const ext = (d.name.split('.').pop() || '').toLowerCase();
  if (/^(png|jpe?g|gif|webp|avif|svg|bmp|ico|heic)$/.test(ext) || /^image\//.test(d.mime)) return ['image', 'img'];
  if (/^(mp4|mkv|webm|mov|avi|mp3|wav|flac|ogg|m4a)$/.test(ext) || /^(video|audio)\//.test(d.mime)) return ['play', 'media'];
  if (/^(zip|rar|7z|tar|gz|xz|bz2|crx)$/.test(ext)) return ['folder', 'zip'];
  if (/^(exe|msi|msix|bat|cmd|ps1|apk|dmg|deb|appimage)$/.test(ext)) return ['spark', 'app'];
  if (/^(js|ts|json|html|css|py|rs|c|cpp|java|sh|xml|yml|yaml|md)$/.test(ext)) return ['code', 'code'];
  return ['doc', 'doc'];
}

function dlStatus(d) {
  switch (d.state) {
    case 'done': return `${dlSize(d.total || d.received)} · ${tr('dl.done')}`;
    case 'paused': return `${tr('dl.paused')} · ${d.total > 0 ? tr('dl.of', { a: dlSize(d.received), b: dlSize(d.total) }) : dlSize(d.received)}`;
    case 'failed': return tr('dl.failed');
    case 'cancelled': return tr('dl.cancelled');
    case 'asking': return tr('dl.asking');
    default: {
      const parts = [d.total > 0 ? tr('dl.of', { a: dlSize(d.received), b: dlSize(d.total) }) : dlSize(d.received)];
      if (d.speed > 0) {
        parts.push(`${dlSize(d.speed)}/s`);
        if (d.total > d.received) parts.push(tr('dl.left', { t: dlTime((d.total - d.received) / d.speed) }));
      }
      return parts.join(' · ');
    }
  }
}

function dlButtons(d) {
  const b = (act, icon, title) => `<button class="dl-act" data-act="${act}" title="${tr(title)}"><span data-icon="${icon}"></span></button>`;
  if (d.state === 'progress') return b('pause', 'pause', 'dl.pause') + b('cancel', 'close', 'dl.cancel');
  if (d.state === 'asking') return b('cancel', 'close', 'dl.cancel');
  if (d.state === 'paused') return b('resume', 'play', 'dl.resume') + b('cancel', 'close', 'dl.cancel');
  if (d.state === 'failed' && d.can_resume) return b('resume', 'reload', 'dl.retry') + b('remove', 'close', 'dl.remove');
  if (d.state === 'done') return b('show', 'folder', 'dl.show') + b('remove', 'close', 'dl.remove');
  return b('remove', 'close', 'dl.remove');
}

function dlRow(d) {
  const [icon, kind] = dlKind(d);
  const pct = d.total > 0 ? Math.min(100, (d.received / d.total) * 100) : 0;
  const el = document.createElement('div');
  el.className = `dl-row ${d.state}`;
  el.dataset.id = d.id;
  el.title = d.state === 'done' ? `${tr('dl.open')}: ${d.path}` : d.url;
  el.innerHTML = `<span class="dl-icon" data-kind="${kind}" data-icon="${icon}"></span>
    <div class="dl-main"><b></b><small></small>${DL_RUNNING.has(d.state) || d.state === 'paused' ? `<i class="dl-bar${d.total > 0 ? '' : ' indet'}"><i style="width:${pct}%"></i></i>` : ''}</div>
    <div class="dl-acts">${dlButtons(d)}</div>`;
  el.querySelector('b').textContent = d.name || hostOf(d.url) || '…';
  el.querySelector('small').textContent = dlStatus(d);
  hydrateIcons(el);
  return el;
}

function dlRender() {
  const list = [...dls.values()].sort((a, b) => b.started - a.started);
  $dlList.replaceChildren(...list.map(dlRow));
  document.getElementById('dl-empty').hidden = list.length > 0;
  document.getElementById('dl-clear').disabled = !list.some((d) => !DL_RUNNING.has(d.state) && d.state !== 'paused');
  dlSyncButton();
}

/* button + ring: overall progress of running downloads */
function dlSyncButton() {
  const run = [...dls.values()].filter((d) => DL_RUNNING.has(d.state) || d.state === 'paused');
  $dlBtn.hidden = dls.size === 0;
  const tot = run.reduce((s, d) => s + (d.total > 0 ? d.total : 0), 0);
  const rec = run.reduce((s, d) => s + (d.total > 0 ? d.received : 0), 0);
  const p = run.length ? (tot > 0 ? rec / tot : 0.15) : 0;
  $dlBtn.classList.toggle('running', run.length > 0);
  $dlBtn.classList.toggle('indet', run.length > 0 && tot === 0);
  $dlBtn.style.setProperty('--p', p.toFixed(3));
  $dlBtn.title = run.length > 1 ? tr('dl.active', { n: run.length }) : tr('dl.title');
}

function dlOpen(auto = false) {
  if (typeof closeMenu === 'function') closeMenu();
  if (typeof perfClose === 'function') perfClose();
  dlRender();
  $dlPop.hidden = false;
  placePopover($dlPop, $dlBtn.hidden ? document.getElementById('btn-menu') : $dlBtn);
  clearTimeout(dlAutoClose);
  // a popup opened by a new download closes again by itself unless used
  if (auto) dlAutoClose = setTimeout(() => { if (!$dlPop.matches(':hover')) dlClose(); }, 5000);
}

function dlClose() {
  clearTimeout(dlAutoClose);
  if (!$dlPop.hidden) $dlPop.hidden = true;
}

function dlToggle() { if ($dlPop.hidden) dlOpen(); else dlClose(); }

function dlUpsert(d) {
  const old = dls.get(d.id);
  const now = performance.now();
  if (old && d.state === 'progress' && old.t) {
    const dt = (now - old.t) / 1000;
    const inst = dt > 0 ? Math.max(0, d.received - old.received) / dt : 0;
    d.speed = old.speed ? old.speed * 0.7 + inst * 0.3 : inst; // smoothed
  } else d.speed = 0;
  d.t = now;
  dls.set(d.id, d);
  if (!old) { $dlBtn.classList.remove('pulse'); void $dlBtn.offsetWidth; $dlBtn.classList.add('pulse'); }
  if (old && old.state !== 'done' && d.state === 'done' && typeof islandActivity === 'function') {
    islandActivity({ icon: 'check', color: 'var(--ok)', text: tr('dl.finished'), sub: d.name, action: { label: tr('dl.open'), run: () => dlAct(d.id, 'open') }, ms: 4500 });
  }
  if (!$dlPop.hidden) {
    // update in place (no flicker while bytes tick)
    const row = $dlList.querySelector(`.dl-row[data-id="${d.id}"]`);
    if (row && old && old.state === d.state) {
      row.querySelector('small').textContent = dlStatus(d);
      const bar = row.querySelector('.dl-bar > i');
      if (bar && d.total > 0) bar.style.width = `${Math.min(100, (d.received / d.total) * 100)}%`;
      dlSyncButton();
    } else dlRender();
  } else dlSyncButton();
}

async function dlAct(id, act) {
  const d = dls.get(id);
  if (!d) return;
  try {
    if (act === 'open' || act === 'show') await call('dl_open', { id, show: act === 'show' });
    else if (act === 'copy') navigator.clipboard?.writeText(d.url);
    else {
      await call('dl_action', { id, action: act });
      if (act === 'remove') { dls.delete(id); dlRender(); }
    }
  } catch (err) {
    if (typeof privToast === 'function') privToast(localizeError(err), 'err');
  }
}

/* Screenshot of the visible page -> PNG in the download folder (and the list) */
async function dlScreenshot() {
  const t = getTab(activeId);
  if (!t || !t.url || isInternalUrl(t.url)) { if (typeof privToast === 'function') privToast(tr('dl.shotNone'), 'err'); return; }
  if (typeof closeMenu === 'function') closeMenu();
  document.getElementById('island').blur();
  try {
    await call('tab_screenshot', { id: t.id, host: hostOf(t.url) });
  } catch (err) {
    if (typeof privToast === 'function') privToast(localizeError(err), 'err');
  }
}

function setupDownloads() {
  applyI18n($dlPop);
  hydrateIcons($dlPop);
  hydrateIcons($dlBtn);
  $dlBtn.addEventListener('click', (e) => { e.stopPropagation(); dlToggle(); });
  $dlList.addEventListener('click', (e) => {
    const row = e.target.closest('.dl-row');
    if (!row) return;
    const id = Number(row.dataset.id);
    const btn = e.target.closest('.dl-act');
    if (btn) { e.stopPropagation(); dlAct(id, btn.dataset.act); }
    else if (dls.get(id)?.state === 'done') dlAct(id, 'open');
  });
  $dlList.addEventListener('auxclick', (e) => { const row = e.target.closest('.dl-row'); if (row && e.button === 1) dlAct(Number(row.dataset.id), 'copy'); });
  document.getElementById('ia-shot').addEventListener('click', (e) => { e.stopPropagation(); dlScreenshot(); });
  document.getElementById('menu-shot').onclick = () => dlScreenshot();
  document.getElementById('menu-dl').onclick = (e) => { e.stopPropagation(); dlOpen(); };
  document.addEventListener('keydown', (e) => { if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 's') { e.preventDefault(); dlScreenshot(); } });
  document.getElementById('dl-folder').onclick = () => invoke('download_show');
  document.getElementById('dl-clear').onclick = async () => {
    await invoke('dl_clear');
    [...dls.values()].forEach((d) => { if (!DL_RUNNING.has(d.state) && d.state !== 'paused') dls.delete(d.id); });
    dlRender();
  };
  $dlPop.addEventListener('mouseenter', () => clearTimeout(dlAutoClose));
  document.addEventListener('pointerdown', (e) => {
    if (!$dlPop.hidden && !$dlPop.contains(e.target) && !e.target.closest('#btn-dl')) dlClose();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') dlClose(); });
  document.addEventListener('popbro-lang-change', () => { applyI18n($dlPop); if (!$dlPop.hidden) dlRender(); });
  if (TAURI) {
    onNative('dl-update', ({ payload: { dl, popup } }) => {
      dlUpsert(dl);
      if (popup) { if ($dlPop.hidden) dlOpen(true); }
      else if (dl.state === 'progress' && $dlPop.hidden && !dlSeen.has(dl.id) && typeof islandActivity === 'function') {
        // popup switched off: a short notice in the Dynamic Island instead
        islandActivity({ icon: 'download', text: tr('dl.started'), sub: dl.name, action: { label: tr('dl.title'), run: () => dlOpen() }, ms: 3000 });
      }
      dlSeen.add(dl.id);
    });
    // Ctrl+J / Ctrl+Shift+S while the keyboard focus is inside a page (ctxmenu.rs)
    onNative('dl-key', ({ payload: { kind } }) => { if (kind === 'shot') dlScreenshot();
      else if (kind === 'toggle') dlToggle();
      else if (/^ctrl(-shift)?-[a-z]$/.test(kind)) {
        // browser shortcut pressed inside a page: run the UI's own handler
        document.dispatchEvent(new KeyboardEvent('keydown', { key: kind.slice(-1), ctrlKey: true, shiftKey: kind.includes('shift'), bubbles: true }));
      } });
    onNative('dl-removed', ({ payload: { id } }) => { dls.delete(id); dlRender(); });
    call('dl_list').then((list) => { (list || []).forEach((d) => dls.set(d.id, { ...d, speed: 0 })); dlSyncButton(); }).catch(() => {});
  } else if (new URLSearchParams(location.search).has('dl')) {
    // browser preview: a few demo downloads
    const now = Date.now();
    [
      { id: 1, name: 'PopBro-Setup-0.4.exe', path: 'C:\\Users\\Michi\\Downloads\\PopBro-Setup-0.4.exe', url: 'https://github.com/x', mime: '', total: 48_200_000, received: 19_700_000, state: 'progress', can_resume: true, started: now, speed: 6_300_000 },
      { id: 2, name: 'urlaub-2026.jpg', path: 'C:\\Users\\Michi\\Downloads\\urlaub-2026.jpg', url: 'https://example.com', mime: 'image/jpeg', total: 3_400_000, received: 3_400_000, state: 'done', can_resume: false, started: now - 60_000 },
      { id: 3, name: 'Mathe-Arbeitsblatt.pdf', path: '', url: 'https://example.com', mime: 'application/pdf', total: 820_000, received: 200_000, state: 'paused', can_resume: true, started: now - 90_000 },
      { id: 4, name: 'song.mp3', path: '', url: 'https://example.com', mime: 'audio/mpeg', total: 0, received: 0, state: 'failed', can_resume: false, started: now - 120_000 },
    ].forEach((d) => dls.set(d.id, d));
    dlSyncButton();
    setTimeout(() => dlOpen(), 400);
  }
}

setupDownloads();
