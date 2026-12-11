// PopBro omnibox: type-to-search on the start page and the suggestion
// dropdown under the address bar / start-page search field.
// Sources: open tabs (here), history + bookmarks (encrypted vault, existing
// history_list / bookmarks_list commands) and DuckDuckGo suggestions (omni_suggest).
// Depends on app.js (tabs, navigate, call, hostOf ...) and settings.js (pref ...).

const $omni = document.getElementById('omni');
const $startInp = document.querySelector('.start-search input');
const OMNI_WEB_KEY = 'popbro.suggestWeb';
const OMNI_DEBOUNCE = 150;

const omni = { inp: null, anchor: null, q: '', items: [], sel: 0, seq: 0, webTimer: 0, web: [], hist: [], bms: null, bmsAt: 0, completion: '', lastInputType: '' };

const omniWebOn = () => !IS_PRIVATE && localStorage.getItem(OMNI_WEB_KEY) !== '0';
const omniEsc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const omniBare = (url) => String(url || '').replace(/^https?:\/\/(www\.)?/i, '').replace(/\/$/, '');

/* "goo" -> looks like the beginning of an address? Plain words without dots are searches. */
function omniLooksLikeUrl(s) {
  return /^https?:\/\//i.test(s) || (!/\s/.test(s) && /\./.test(s)) || /^localhost(:\d+)?(\/|$)/i.test(s);
}

/* Bold the part of `text` that matches the typed words */
function omniHighlight(text, q) {
  const words = q.trim().split(/\s+/).filter(Boolean).sort((a, b) => b.length - a.length);
  if (!words.length) return omniEsc(text);
  const re = new RegExp(words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|'), 'gi');
  let out = '';
  let last = 0;
  for (const m of text.matchAll(re)) {
    if (!m[0]) continue;
    out += omniEsc(text.slice(last, m.index)) + '<b>' + omniEsc(m[0]) + '</b>';
    last = m.index + m[0].length;
  }
  return out + omniEsc(text.slice(last));
}

/* ---------- data ---------- */
async function omniBookmarks() {
  if (IS_PRIVATE) return [];
  if (!omni.bms || Date.now() - omni.bmsAt > 5000) {
    omni.bms = await call('bookmarks_list').catch(() => []) || [];
    omni.bmsAt = Date.now();
  }
  return omni.bms;
}

async function omniHistory(q) {
  if (IS_PRIVATE) return [];
  try {
    const page = await call('history_list', { query: q, offset: 0, limit: 120 });
    return (page && page.items) || [];
  } catch { return []; }
}

function omniScore(url, title, q, extra = 0) {
  const ql = q.toLowerCase();
  const bare = omniBare(url).toLowerCase();
  const host = bare.split('/')[0];
  let s = extra;
  if (host.startsWith(ql)) s += 100;
  else if (bare.startsWith(ql)) s += 80;
  else if ((title || '').toLowerCase().startsWith(ql)) s += 60;
  else if (host.includes(ql)) s += 45;
  else s += 25;
  return s;
}

function omniTabs(q) {
  const ql = q.toLowerCase();
  return tabs.filter((t) => t.id !== activeId && t.url && !isInternalUrl(t.url) && `${t.title} ${t.url}`.toLowerCase().includes(ql)).slice(0, 3);
}

/* ---------- build rows ---------- */
function omniBuild(q) {
  const items = [];
  const seen = new Set();
  const engine = pref('search_engine');
  const engName = engine === 'custom' ? tr('set.searchCustom') : (SEARCH_NAMES[engine] || 'DuckDuckGo');
  const url = omniLooksLikeUrl(q);

  // inline completion candidate: the best host/url that starts with what was typed
  let comp = null;
  if (!/\s/.test(q) && q.length >= 1 && omni.lastInputType !== 'delete') {
    const ql = q.toLowerCase();
    const cands = [...omni.hist.map((h) => ({ url: h.url, title: h.title, s: omniScore(h.url, h.title, q, Math.min(20, (h.visits || 1) * 2)) })),
      ...(omni.bms || []).map((b) => ({ url: b.url, title: b.title, s: omniScore(b.url, b.title, q, 30) }))];
    cands.sort((a, b) => b.s - a.s);
    for (const c of cands) {
      const bare = omniBare(c.url);
      if (bare.toLowerCase().startsWith(ql) && /^https?:\/\//i.test(c.url)) {
        const host = bare.split('/')[0];
        const text = q.includes('/') ? bare : host;
        if (text.toLowerCase().startsWith(ql) && text.length > q.length) {
          let nav;
          try { nav = q.includes('/') ? c.url : new URL(c.url).origin + '/'; } catch { continue; }
          comp = { text: q + text.slice(q.length), url: nav };
          break;
        }
      }
    }
  }
  omni.completion = comp ? comp.text : '';

  // 1: the typed text itself (or its completion) is always the first row
  if (comp) items.push({ kind: 'nav', sec: 'suggest', title: comp.text, sub: tr('omni.openUrl'), url: comp.url, fill: comp.text, icon: 'globe', host: hostOf(comp.url), top: true });
  else if (url) items.push({ kind: 'literal', sec: 'suggest', title: q, sub: tr('omni.openUrl'), fill: q, icon: 'globe', host: '', top: true });
  else items.push({ kind: 'literal', sec: 'suggest', title: q, sub: tr('omni.searchWith', { name: engName }), fill: q, icon: 'search', top: true });
  seen.add(q.toLowerCase());

  // 2: search suggestions from the web
  if (!url) {
    omni.web.filter((s) => !seen.has(s.toLowerCase())).slice(0, 5).forEach((s) => {
      seen.add(s.toLowerCase());
      items.push({ kind: 'search', sec: 'suggest', title: s, sub: '', fill: s, icon: 'search' });
    });
  }

  // 3: history and bookmarks
  const bms = (omni.bms || []).filter((b) => /^https?:\/\//i.test(b.url) && `${b.title} ${b.url}`.toLowerCase().includes(q.toLowerCase()))
    .map((b) => ({ b, s: omniScore(b.url, b.title, q) })).sort((a, b) => b.s - a.s).slice(0, 3);
  const bmUrls = new Set(bms.map((x) => x.b.url));
  const hist = omni.hist.filter((h) => !bmUrls.has(h.url))
    .map((h) => ({ h, s: omniScore(h.url, h.title, q, Math.min(20, (h.visits || 1) * 2) + (h.last || 0) / 1e10) })).sort((a, b) => b.s - a.s).slice(0, 4);
  hist.forEach(({ h }) => items.push({ kind: 'history', sec: 'history', title: h.title || omniBare(h.url), sub: omniBare(h.url), url: h.url, fill: h.url, host: hostOf(h.url), icon: 'globe', removable: true }));
  bms.forEach(({ b }) => items.push({ kind: 'bookmark', sec: 'bookmarks', title: b.title || omniBare(b.url), sub: omniBare(b.url), url: b.url, fill: b.url, host: hostOf(b.url), icon: 'bookmark' }));
  omniTabs(q).forEach((t) => items.push({ kind: 'tab', sec: 'tabs', title: t.title || hostOf(t.url), sub: omniBare(t.url), tabId: t.id, fill: t.url, host: hostOf(t.url), icon: 'tabs' }));
  return items;
}

/* ---------- rendering ---------- */
const OMNI_SECTIONS = [['suggest', 'omni.sec.suggest'], ['history', 'omni.sec.history'], ['bookmarks', 'omni.sec.bookmarks'], ['tabs', 'omni.sec.tabs']];

function omniRender() {
  const q = omni.q;
  // order rows by section so keyboard order equals visual order
  omni.items = OMNI_SECTIONS.flatMap(([id]) => omni.items.filter((i) => i.sec === id));
  if (omni.sel >= omni.items.length) omni.sel = omni.items.length - 1;
  $omni.replaceChildren();
  let idx = 0;
  OMNI_SECTIONS.forEach(([id, key]) => {
    const rows = omni.items.filter((i) => i.sec === id);
    if (!rows.length) return;
    const head = document.createElement('div');
    head.className = 'omni-head';
    head.textContent = tr(key);
    $omni.append(head);
    rows.forEach((it) => {
      const i = idx++;
      const row = document.createElement('div');
      row.className = 'omni-row' + (i === omni.sel ? ' sel' : '');
      row.dataset.i = i;
      row.setAttribute('role', 'option');
      const ic = document.createElement('span');
      ic.className = 'omni-ico';
      const fallback = () => { ic.replaceChildren(); ic.innerHTML = popbroIcon(it.icon); };
      if (it.host && !IS_PRIVATE) {
        const img = new Image();
        img.alt = '';
        img.src = `https://icons.duckduckgo.com/ip3/${it.host}.ico`;
        img.onerror = fallback;
        ic.append(img);
      } else fallback();
      const txt = document.createElement('span');
      txt.className = 'omni-txt';
      const ti = document.createElement('span');
      ti.className = 'omni-title';
      ti.innerHTML = it.kind === 'nav' || it.kind === 'literal' ? omniEsc(it.title) : omniHighlight(it.title, q);
      txt.append(ti);
      if (it.sub) {
        const su = document.createElement('span');
        su.className = 'omni-sub';
        if (it.kind === 'history' || it.kind === 'bookmark' || it.kind === 'tab') su.innerHTML = omniHighlight(it.sub, q);
        else su.textContent = it.sub;
        txt.append(su);
      }
      row.append(ic, txt);
      if (it.kind === 'tab') {
        const b = document.createElement('span');
        b.className = 'omni-act';
        b.textContent = tr('omni.switchTab');
        row.append(b);
      }
      if (it.removable) {
        const x = document.createElement('button');
        x.type = 'button';
        x.className = 'omni-x';
        x.title = tr('omni.remove');
        x.innerHTML = popbroIcon('close');
        x.addEventListener('mousedown', (e) => { e.preventDefault(); e.stopPropagation(); omniRemove(it); });
        row.append(x);
      }
      row.addEventListener('mousemove', () => { if (omni.sel !== i) { omni.sel = i; omniMark(); } });
      row.addEventListener('mousedown', (e) => { e.preventDefault(); omniActivate(it); });
      $omni.append(row);
    });
  });
  if (!omni.items.length) return omniClose();
  omniPlace();
  if ($omni.hidden) { $omni.hidden = false; }
}

function omniMark() {
  $omni.querySelectorAll('.omni-row').forEach((r) => r.classList.toggle('sel', Number(r.dataset.i) === omni.sel));
  const cur = $omni.querySelector('.omni-row.sel');
  if (cur) cur.scrollIntoView({ block: 'nearest' });
}

function omniPlace() {
  const box = omni.inp === $startInp ? $startInp.closest('.start-search') : $url.closest('.urlbar');
  const r = box.getBoundingClientRect();
  const w = Math.min(Math.max(r.width, 420), 720);
  $omni.style.top = `${r.bottom + 8}px`;
  $omni.style.width = `${Math.min(w, innerWidth - 16)}px`;
  const rtl = document.documentElement.dir === 'rtl';
  const left = rtl ? r.right - w : r.left;
  $omni.style.left = `${Math.max(8, Math.min(left, innerWidth - w - 8))}px`;
  $omni.style.maxHeight = `${Math.max(160, innerHeight - r.bottom - 24)}px`;
}

function omniClose() {
  clearTimeout(omni.webTimer);
  omni.seq++;
  omni.items = [];
  omni.web = [];
  omni.completion = '';
  if (!$omni.hidden) $omni.hidden = true;
}

/* ---------- query ---------- */
function omniInline(inp, q) {
  if (!omni.completion || inp.value !== q || document.activeElement !== inp) return;
  if (inp.selectionStart !== q.length || inp.selectionEnd !== q.length) return;
  inp.value = omni.completion;
  inp.setSelectionRange(q.length, omni.completion.length);
}

async function omniQuery(inp, q) {
  const seq = ++omni.seq;
  clearTimeout(omni.webTimer);
  omni.q = q;
  omni.inp = inp;
  if (!q.trim()) { omni.web = []; return omniClose(); }
  const [hist, bms] = await Promise.all([omniHistory(q.trim()), omniBookmarks()]);
  if (seq !== omni.seq) return;
  omni.hist = hist;
  const ql = q.toLowerCase();
  omni.web = omni.web.filter((w) => w.toLowerCase().startsWith(ql)); // keep matching ones until new answers arrive
  omni.items = omniBuild(q);
  omni.sel = 0;
  omniRender();
  omniInline(inp, q);
  if (omniWebOn() && !omniLooksLikeUrl(q)) {
    omni.webTimer = setTimeout(async () => {
      let list = [];
      try { list = (await call('omni_suggest', { q })) || []; } catch { list = []; }
      if (seq !== omni.seq || !Array.isArray(list) || !list.length) return;
      omni.web = list;
      const keep = omni.items[omni.sel];
      const sameTyped = inp.value === q || (omni.completion && inp.value === omni.completion);
      omni.items = omniBuild(q);
      omni.sel = keep && sameTyped && omni.sel > 0 ? Math.max(0, omni.items.findIndex((i) => i.kind === keep.kind && i.title === keep.title && i.url === keep.url)) : 0;
      omniRender();
    }, OMNI_DEBOUNCE);
  }
}

/* Preview mode: demo web suggestions */
function omniDemoSuggest(q) {
  const base = q.toLowerCase();
  return ['', ' maps', ' übersetzer', ' wetter', ' news'].map((s) => base + s).filter((s) => s !== base);
}

/* ---------- actions ---------- */
function omniActivate(it) {
  const inp = omni.inp;
  omniClose();
  if (inp === $startInp) { inp.value = ''; $url.value = ''; }
  inp && inp.blur();
  if (it.kind === 'tab') { activateTab(it.tabId); syncChrome(); return; }
  if (!IS_PRIVATE && (it.kind === 'search' || it.kind === 'literal') && typeof aiHandleUrlInput === 'function' && aiHandleUrlInput(it.title, false)) { syncChrome(); return; }
  navigate(it.url || it.title);
}

async function omniRemove(it) {
  if (!it || !it.removable) return;
  await call('history_remove', { url: it.url }).catch(() => {});
  omni.hist = omni.hist.filter((h) => h.url !== it.url);
  omni.items = omni.items.filter((x) => x !== it);
  if (omni.sel >= omni.items.length) omni.sel = Math.max(0, omni.items.length - 1);
  omniRender();
}

/* Enter in an address field: true when a suggestion (not just the typed text) was chosen */
function omniEnter(e) {
  if ($omni.hidden || !omni.items.length || e.shiftKey) return false;
  const it = omni.items[omni.sel];
  if (!it) return false;
  if (it.kind === 'literal') return false; // typed text: normal navigate / AI handling
  e.preventDefault();
  omniActivate(it);
  return true;
}

function omniKey(e) {
  const inp = e.target;
  if (e.isComposing) return;
  if ($omni.hidden) {
    if (e.key === 'ArrowDown' && inp.value.trim() && !e.altKey) { e.preventDefault(); omniQuery(inp, inp.value); }
    return;
  }
  const n = omni.items.length;
  const move = (d) => {
    e.preventDefault();
    omni.sel = (omni.sel + d + n) % n;
    const it = omni.items[omni.sel];
    // show the chosen row in the field (the typed text returns on the first row)
    inp.value = omni.sel === 0 && omni.completion ? omni.completion : (omni.sel === 0 ? omni.q : it.fill);
    mirror(inp);
    omniMark();
  };
  if (e.key === 'ArrowDown') move(1);
  else if (e.key === 'ArrowUp') move(-1);
  else if (e.key === 'Tab' && !e.shiftKey && omni.completion && inp.selectionStart !== inp.selectionEnd) {
    e.preventDefault();
    acceptCompletion(inp);
  } else if (e.key === 'ArrowRight' && inp.selectionStart !== inp.selectionEnd && inp.selectionEnd === inp.value.length) {
    e.preventDefault();
    acceptCompletion(inp);
  } else if (e.key === 'Delete' && e.shiftKey) {
    const it = omni.items[omni.sel];
    if (it && it.removable) { e.preventDefault(); omniRemove(it); }
  } else if (e.key === 'Escape') omniClose();
}

function acceptCompletion(inp) {
  const full = inp.value;
  inp.setSelectionRange(full.length, full.length);
  omni.lastInputType = 'accept';
  mirror(inp);
  omniQuery(inp, full);
}

/* One source of truth is the focused field; the other one mirrors it. */
function mirror(from) {
  const typed = from.selectionStart !== from.selectionEnd && from.selectionEnd === from.value.length ? from.value.slice(0, from.selectionStart) : from.value;
  if (startVisible()) {
    if (from === $url) $startInp.value = typed;
    else if (from === $startInp) $url.value = typed;
  }
}

/* ---------- start page: typing without focus goes to the search ---------- */
function startVisible() {
  const t = getTab(activeId);
  if (!t || t.url || isInternalUrl(t.url)) return false;
  const sp = document.querySelector('.startpage');
  if (!sp || getComputedStyle(sp).visibility === 'hidden' || getComputedStyle(sp).display === 'none') return false;
  return !$viewport.classList.contains('internal') && !$viewport.classList.contains('split-on');
}

function typingTarget(el) {
  if (!el || el === document.body || el === document.documentElement) return false;
  return el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName) || el.closest('[role="dialog"], [contenteditable="true"]');
}

document.addEventListener('keydown', (e) => {
  if (e.defaultPrevented || e.isComposing || e.key.length !== 1 || e.key === ' ') return;
  if ((e.ctrlKey || e.metaKey || e.altKey) && !e.getModifierState('AltGraph')) return;
  if (isLocked() || isAssembling() || typingTarget(document.activeElement)) return;
  if (!$menu.hidden || !$shield.hidden || !document.getElementById('ext-pop').hidden || (document.activeElement && document.activeElement.closest('.menu-pop'))) return;
  if (document.documentElement.classList.contains('onboarding') || !startVisible()) return;
  e.preventDefault();
  $startInp.focus();
  $startInp.value = e.key;
  omni.lastInputType = 'insert';
  $url.value = e.key;
  omniQuery($startInp, e.key);
}, true);

/* ---------- wiring ---------- */
function omniWire(inp) {
  inp.addEventListener('input', (e) => {
    const t = e.inputType || '';
    omni.lastInputType = /^delete/.test(t) ? 'delete' : 'insert';
    // value without a selected completion = what the user really typed
    const q = inp.selectionStart !== inp.selectionEnd && inp.selectionEnd === inp.value.length ? inp.value.slice(0, inp.selectionStart) : inp.value;
    mirror(inp);
    omniQuery(inp, q);
  });
  inp.addEventListener('keydown', omniKey);
  inp.addEventListener('blur', () => { if (omni.inp === inp) omniClose(); });
}
$omni.addEventListener('mousedown', (e) => e.preventDefault()); // keep the focus in the field
omniWire($url);
omniWire($startInp);
window.addEventListener('resize', () => { if (!$omni.hidden) omniPlace(); });
document.addEventListener('popbro-lang-change', () => { if (!$omni.hidden) omniRender(); });
// tab switch / page change: stale suggestions disappear
document.addEventListener('mousedown', (e) => { if (!$omni.hidden && !$omni.contains(e.target) && e.target !== omni.inp) omniClose(); }, true);
