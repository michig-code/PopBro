// PopBro tab bar: the tabs live in the topbar, right of the wordmark, and flow
// around the Dynamic Island (left of it first, then right of it, never under it).
// Tabs can be sorted by drag & drop; dropping a tab onto the middle of another
// tab makes a tab group (coloured chip + tint). Dragging down into the page
// area still opens split view (split.js owns the pointer, it asks us first).
registerStrings('de', {
  'tg.group': 'Gruppe',
  'tg.unnamed': 'Gruppe',
  'tg.name': 'Name der Gruppe',
  'tg.newTab': 'Neuer Tab in der Gruppe',
  'tg.ungroup': 'Gruppierung aufheben',
  'tg.closeAll': 'Gruppe schließen',
  'tg.collapse': 'Klicken: ein-/ausklappen · Rechtsklick: bearbeiten',
  'tg.created': 'Tab-Gruppe erstellt',
  'tg.joined': 'Zur Gruppe „{name}“ hinzugefügt',
  'tg.dropGroup': 'Loslassen: Gruppe bilden',
  'tg.dropJoin': 'Loslassen: zur Gruppe',
  'tg.closed': 'Tab geschlossen',
  'tg.reopen': 'Wiederherstellen',
  'tg.more': '{n} weitere Tabs',
});
registerStrings('en', {
  'tg.group': 'Group',
  'tg.unnamed': 'Group',
  'tg.name': 'Group name',
  'tg.newTab': 'New tab in group',
  'tg.ungroup': 'Ungroup',
  'tg.closeAll': 'Close group',
  'tg.collapse': 'Click: collapse/expand · Right-click: edit',
  'tg.created': 'Tab group created',
  'tg.joined': 'Added to group “{name}”',
  'tg.dropGroup': 'Release: make a group',
  'tg.dropJoin': 'Release: add to group',
  'tg.closed': 'Tab closed',
  'tg.reopen': 'Reopen',
  'tg.more': '{n} more tabs',
});
Object.assign(POPBRO_ICONS, {
  group: '<rect x="3.5" y="6.5" width="11" height="11" rx="2.5"/><path d="M8 4.5h8.5a3 3 0 0 1 3 3V16"/>',
  ungroup: '<rect x="3.5" y="8.5" width="8" height="8" rx="2"/><rect x="12.5" y="7.5" width="8" height="8" rx="2"/>',
  undo: '<path d="M9 7 4.5 11.5 9 16"/><path d="M4.5 11.5H14a5.5 5.5 0 0 1 0 11h-2" transform="translate(0 -4)"/>',
});

const TG_COLORS = {
  blue: '#5aa9ff', teal: '#3fd6c6', green: '#6fd66b', yellow: '#ffd24a',
  orange: '#ff9a4a', red: '#ff6470', pink: '#ff6fc0', purple: '#a98bff', grey: '#9aa3b2',
};
const TG_MIN_W = 36; // favicon only
const TG_MAX_W = 196;
const TG_GAP = 6;
const tabGroups = new Map(); // id -> { id, name, color, collapsed }
let tgNextId = 1;
let tgLayoutRaf = 0;
const tgClosed = []; // recently closed tabs: { url, title, group }

function tgColorNext() {
  const used = [...tabGroups.values()].map((g) => g.color);
  const keys = Object.keys(TG_COLORS);
  return keys.find((k) => !used.includes(k)) || keys[tabGroups.size % keys.length];
}
const tgName = (g) => g.name || tr('tg.unnamed');

/* ---------- Model ---------- */
/* Group members stay next to each other; empty groups vanish. */
function tgNormalize() {
  if (typeof split !== 'undefined' && split) {
    const a = getTab(split.a);
    const b = getTab(split.b);
    if (a && b && a.group !== b.group) b.group = a.group || null; // a split pair never straddles a group edge
  }
  const seen = new Set();
  const out = [];
  tabs.forEach((t) => {
    if (t.group != null && !tabGroups.has(t.group)) t.group = null;
    if (t.group == null) { out.push(t); return; }
    if (seen.has(t.group)) return;
    seen.add(t.group);
    tabs.forEach((m) => { if (m.group === t.group) out.push(m); });
  });
  tabs.splice(0, tabs.length, ...out);
  [...tabGroups.keys()].forEach((id) => { if (!seen.has(id)) tabGroups.delete(id); });
}

function tgCreate(memberIds) {
  const g = { id: tgNextId++, name: '', color: tgColorNext(), collapsed: false };
  tabGroups.set(g.id, g);
  memberIds.forEach((id) => { const t = getTab(id); if (t) t.group = g.id; });
  return g;
}

function tgMove(id, beforeId) {
  const t = getTab(id);
  const i = tabs.indexOf(t);
  tabs.splice(i, 1);
  const j = beforeId == null ? tabs.length : tabs.findIndex((x) => x.id === beforeId);
  tabs.splice(j < 0 ? tabs.length : j, 0, t);
}

/* ---------- Rendering (called at the end of renderTabs) ---------- */
function tgChip(g) {
  const box = document.getElementById('tabs');
  let el = box.querySelector(`.tab-group[data-group="${g.id}"]`);
  if (!el) {
    el = document.createElement('button');
    el.type = 'button';
    el.className = 'tab-group';
    el.dataset.group = g.id;
    el.innerHTML = '<i class="tg-dot"></i><span class="tg-name"></span><b class="tg-count"></b>';
    el.addEventListener('click', (e) => { e.stopPropagation(); if (tgSwallowClick) return; tgToggle(g.id); });
    el.addEventListener('contextmenu', (e) => { e.preventDefault(); e.stopPropagation(); tgOpenEditor(g.id); });
    el.addEventListener('dblclick', (e) => { e.stopPropagation(); tgOpenEditor(g.id); });
  }
  const n = tabs.filter((t) => t.group === g.id).length;
  el.style.setProperty('--g', TG_COLORS[g.color]);
  el.querySelector('.tg-name').textContent = g.name;
  el.classList.toggle('unnamed', !g.name);
  el.classList.toggle('collapsed', g.collapsed);
  el.querySelector('.tg-count').textContent = n;
  el.title = `${tgName(g)} · ${tr('tg.collapse')}`;
  return el;
}

function tabsAfterRender() {
  const box = document.getElementById('tabs');
  if (!box) return;
  tgNormalize();
  const want = [];
  const chips = new Set();
  let prevGroup = null;
  tabs.forEach((t) => {
    const el = box.querySelector(`.tab[data-id="${t.id}"]`);
    if (!el) return;
    if (t.group != null && t.group !== prevGroup) {
      const chip = tgChip(tabGroups.get(t.group));
      chips.add(chip);
      want.push(chip);
    }
    prevGroup = t.group;
    const g = t.group != null ? tabGroups.get(t.group) : null;
    el.classList.toggle('grouped', !!g);
    if (g) el.style.setProperty('--g', TG_COLORS[g.color]); else el.style.removeProperty('--g');
    const groupTabs = g ? tabs.filter((x) => x.group === g.id) : [];
    el.classList.toggle('g-first', !!g && groupTabs[0] === t);
    el.classList.toggle('g-last', !!g && groupTabs[groupTabs.length - 1] === t);
    el.classList.toggle('g-hidden', !!g && g.collapsed && t.id !== activeId);
    el.classList.toggle('sleeping', !!t.sleeping || !!t.discarded);
    el.classList.toggle('audible', !!t.audible && !t.muted);
    el.classList.toggle('muted', !!t.muted);
    let au = el.querySelector('.tab-audio');
    if ((t.audible || t.muted) && !au) {
      au = document.createElement('button');
      au.type = 'button';
      au.className = 'tab-audio';
      au.addEventListener('click', (e) => { e.stopPropagation(); const x = getTab(Number(el.dataset.id)); if (x && typeof tabSetMuted === 'function') tabSetMuted(x.id, !x.muted); });
      el.insertBefore(au, el.querySelector('.tab-close'));
    }
    if (au) {
      const icon = t.muted ? 'mute' : 'volume';
      if (au.dataset.icon !== icon) { au.dataset.icon = icon; au.innerHTML = popbroIcon(icon); }
      au.title = tr(t.muted ? 'isl.unmute' : 'isl.mute');
    }
    want.push(el);
  });
  box.querySelectorAll('.tab-group').forEach((c) => { if (!chips.has(c)) c.remove(); });
  // move only what is out of place (re-inserting a node restarts its animation)
  let cur = box.firstElementChild;
  const skip = () => { while (cur && cur.classList.contains('closing')) cur = cur.nextElementSibling; };
  want.forEach((el) => {
    skip();
    if (cur === el) { cur = cur.nextElementSibling; return; }
    box.insertBefore(el, cur);
  });
  tabsLayout();
  if (typeof syncIsland === 'function') syncIsland();
}

/* ---------- Layout around the island ---------- */
function tabsLayout() {
  cancelAnimationFrame(tgLayoutRaf);
  tgLayoutRaf = requestAnimationFrame(tabsLayoutNow);
}

function tabsLayoutNow() {
  const box = document.getElementById('tabs');
  const strip = document.getElementById('tabstrip');
  const plus = document.getElementById('btn-newtab');
  const topbar = document.querySelector('.topbar');
  if (!box || !strip || !topbar) return;
  const rtl = getComputedStyle(topbar).direction === 'rtl';
  const tb = topbar.getBoundingClientRect();
  const sr = strip.getBoundingClientRect();
  const islandW = parseFloat(getComputedStyle(topbar).getPropertyValue('--island-hole')) || 256;
  // everything in inline-start coordinates relative to the strip
  const startX = rtl ? sr.right : sr.left;
  const pos = (x) => (rtl ? startX - x : x - startX);
  const holeA = Math.min(pos(tb.left + (tb.width - islandW) / 2), pos(tb.left + (tb.width + islandW) / 2));
  const holeB = holeA + islandW;
  const end = sr.width;
  const items = [...box.children].filter((el) => !el.classList.contains('closing') && !el.classList.contains('g-hidden'));
  items.push(plus);
  const fixed = items.map((el) => (el.classList.contains('tab') ? null : (el === plus ? 28 : el.offsetWidth)));
  const fit = (w) => {
    let x = 0;
    let hole = -1;
    let at = 0;
    for (let i = 0; i < items.length; i++) {
      const iw = fixed[i] == null ? w : fixed[i];
      if (hole < 0 && x + iw > holeA) {
        if (holeA < 0) { hole = i; at = x; x = Math.max(x, holeB); }
        else { hole = i; at = x; x = holeB; }
      }
      if (x + iw > end) return null;
      x += iw + TG_GAP;
    }
    return { hole, at };
  };
  let lo = TG_MIN_W;
  let hi = TG_MAX_W;
  let best = fit(lo);
  let w = lo;
  if (best) {
    while (lo < hi) {
      const mid = Math.ceil((lo + hi) / 2);
      const r = fit(mid);
      if (r) { lo = mid; best = r; } else hi = mid - 1;
    }
    w = lo;
    best = fit(w);
  }
  box.style.setProperty('--tab-w', `${w}px`);
  box.classList.toggle('narrow', w < 96);
  box.classList.toggle('tiny', w < 62);
  box.classList.toggle('overflow', !best);
  items.forEach((el) => { el.style.marginInlineStart = ''; el.classList.remove('after-island'); });
  if (!best) {
    // even favicon-sized tabs don't fit: everything right of the island scrolls
    let x = 0;
    for (let i = 0; i < items.length; i++) {
      const iw = fixed[i] == null ? w : fixed[i];
      if (x + iw > holeA) { items[i].style.marginInlineStart = `${Math.max(0, holeB - x)}px`; items[i].classList.add('after-island'); break; }
      x += iw + TG_GAP;
    }
    return;
  }
  if (best.hole >= 0) {
    const el = items[best.hole];
    el.style.marginInlineStart = `${Math.max(0, holeB - best.at)}px`;
    el.classList.add('after-island');
  }
  if (typeof splitPlaceUnlink === 'function') requestAnimationFrame(splitPlaceUnlink);
}

/* ---------- FLIP: tabs glide to their new place ---------- */
function tgFlip(mutate) {
  const box = document.getElementById('tabs');
  const before = new Map([...box.children].map((el) => [el, el.getBoundingClientRect().left]));
  mutate();
  renderTabs();
  tabsLayoutNow();
  [...box.children].forEach((el) => {
    const old = before.get(el);
    if (old == null) return;
    const dx = old - el.getBoundingClientRect().left;
    if (Math.abs(dx) < 1) return;
    el.animate([{ transform: `translateX(${dx}px)` }, { transform: 'none' }], { duration: 260, easing: 'cubic-bezier(0.32, 1.2, 0.4, 1)' });
  });
}

/* ---------- Drag inside the tab bar (pointer owned by split.js) ---------- */
let tgSwallowClick = false;
let tgCaret = null;

function tabStripZone(ev) {
  const top = document.querySelector('.topbar').getBoundingClientRect();
  return ev.clientY <= top.bottom + 14;
}

function tabStripTarget(ev, dragId) {
  const box = document.getElementById('tabs');
  const els = [...box.children].filter((el) => !el.classList.contains('closing') && !el.classList.contains('g-hidden'));
  const x = ev.clientX;
  const dragged = getTab(dragId);
  for (const el of els) {
    const r = el.getBoundingClientRect();
    if (x < r.left || x > r.right) continue;
    const rel = (x - r.left) / r.width;
    if (el.classList.contains('tab-group')) {
      const gid = Number(el.dataset.group);
      const first = tabs.find((t) => t.group === gid);
      if (rel > 0.5) return { kind: 'join', group: gid, before: first.id, el };
      return { kind: 'insert', before: first.id, group: null, caret: r.left };
    }
    const id = Number(el.dataset.id);
    if (id === dragId) return { kind: 'none' };
    const t = getTab(id);
    if (rel > 0.27 && rel < 0.73) {
      if (dragged.group != null && dragged.group === t.group) return { kind: 'none' };
      return { kind: 'merge', target: id, el };
    }
    const i = tabs.indexOf(t);
    const after = rel >= 0.73;
    const next = after ? tabs[i + 1] : t;
    const prev = after ? t : tabs[i - 1];
    return { kind: 'insert', before: next ? next.id : null, prev, next, caret: after ? r.right + TG_GAP / 2 : r.left - TG_GAP / 2 };
  }
  // between items or in the island hole: nearest gap
  let best = null;
  els.forEach((el) => {
    const r = el.getBoundingClientRect();
    [[r.left - TG_GAP / 2, el, false], [r.right + TG_GAP / 2, el, true]].forEach(([cx, e, after]) => {
      const d = Math.abs(cx - x);
      if (!best || d < best.d) best = { d, cx, el: e, after };
    });
  });
  if (!best) return { kind: 'none' };
  if (best.el.classList.contains('tab-group')) {
    const first = tabs.find((t) => t.group === Number(best.el.dataset.group));
    return { kind: 'insert', before: first.id, caret: best.cx };
  }
  const t = getTab(Number(best.el.dataset.id));
  const i = tabs.indexOf(t);
  const next = best.after ? tabs[i + 1] : t;
  const prev = best.after ? t : tabs[i - 1];
  return { kind: 'insert', before: next ? next.id : null, prev, next, caret: best.cx };
}

function tabStripDragStart(d) {
  const el = document.querySelector(`#tabs .tab[data-id="${d.id}"]`);
  if (el) el.classList.add('drag-src');
  if (!tgCaret) {
    tgCaret = document.createElement('i');
    tgCaret.className = 'tab-caret';
    document.body.appendChild(tgCaret);
  }
}

function tabStripDragMove(ev, d) {
  const tgt = tabStripTarget(ev, d.id);
  d.strip = tgt;
  document.querySelectorAll('#tabs .merge-target').forEach((e) => { if (e !== tgt.el) e.classList.remove('merge-target'); });
  if (tgt.el && (tgt.kind === 'merge' || tgt.kind === 'join')) tgt.el.classList.add('merge-target');
  const top = document.getElementById('tabs').getBoundingClientRect();
  tgCaret.classList.toggle('on', tgt.kind === 'insert');
  if (tgt.kind === 'insert') {
    tgCaret.style.left = `${tgt.caret}px`;
    tgCaret.style.top = `${top.top + 4}px`;
    tgCaret.style.height = `${top.height - 8}px`;
  }
  if (d.ghost) {
    const hint = d.ghost.querySelector('.tg-hint');
    const txt = tgt.kind === 'merge' ? (getTab(tgt.target).group != null ? tr('tg.dropJoin') : tr('tg.dropGroup'))
      : tgt.kind === 'join' ? tr('tg.dropJoin') : '';
    if (hint) { hint.textContent = txt; hint.hidden = !txt; }
    d.ghost.classList.toggle('grouping', !!txt);
  }
}

function tabStripDragLeave() {
  document.querySelectorAll('#tabs .merge-target').forEach((e) => e.classList.remove('merge-target'));
  if (tgCaret) tgCaret.classList.remove('on');
}

function tabStripDragEnd(d, commit) {
  tabStripDragLeave();
  document.querySelectorAll('#tabs .drag-src').forEach((e) => e.classList.remove('drag-src'));
  const tgt = d.strip;
  if (!commit || !tgt || tgt.kind === 'none') return;
  const dragged = getTab(d.id);
  if (!dragged) return;
  let created = null;
  let joined = null;
  tgFlip(() => {
    if (tgt.kind === 'merge') {
      const target = getTab(tgt.target);
      if (target.group == null) created = tgCreate([target.id]);
      else joined = tabGroups.get(target.group);
      dragged.group = target.group;
      const rest = tabs.filter((x) => x !== dragged);
      const next = rest[rest.indexOf(target) + 1];
      tgMove(dragged.id, next ? next.id : null);
    } else if (tgt.kind === 'join') {
      dragged.group = tgt.group;
      joined = tabGroups.get(tgt.group);
      tgMove(dragged.id, tgt.before === dragged.id ? (tabs[tabs.indexOf(dragged) + 1] || {}).id : tgt.before);
    } else {
      if (tgt.before === dragged.id) return;
      const { prev, next } = tgt;
      const p = prev && prev.id !== dragged.id ? prev : null;
      const n = next && next.id !== dragged.id ? next : null;
      const own = dragged.group;
      if (p && n && p.group != null && p.group === n.group) dragged.group = p.group;
      else if (own != null && ((p && p.group === own) || (n && n.group === own))) dragged.group = own;
      else dragged.group = null;
      tgMove(dragged.id, tgt.before);
    }
  });
  if (created && typeof islandActivity === 'function') islandActivity({ icon: 'group', text: tr('tg.created'), color: TG_COLORS[created.color] });
  else if (joined && typeof islandActivity === 'function') islandActivity({ icon: 'group', text: tr('tg.joined', { name: tgName(joined) }), color: TG_COLORS[joined.color] });
  if (created) setTimeout(() => tgOpenEditor(created.id, true), 280);
}

/* ---------- Group actions ---------- */
function tgToggle(gid) {
  const g = tabGroups.get(gid);
  if (!g) return;
  tgFlip(() => { g.collapsed = !g.collapsed; });
  const active = getTab(activeId);
  if (g.collapsed && active && active.group === gid) {
    // the active tab stays visible; move focus out of the group like other browsers
    const other = tabs.find((t) => t.group !== gid);
    if (other) activateTab(other.id);
  }
}

function tgUngroup(gid) {
  tgFlip(() => { tabs.forEach((t) => { if (t.group === gid) t.group = null; }); tabGroups.delete(gid); });
}

function tgCloseGroup(gid) {
  tabs.filter((t) => t.group === gid).map((t) => t.id).forEach((id) => closeTab(id));
}

function tgNewTabIn(gid) {
  const members = tabs.filter((t) => t.group === gid);
  const g = tabGroups.get(gid);
  if (g) g.collapsed = false;
  newTab();
  const t = getTab(activeId);
  t.group = gid;
  const last = members[members.length - 1];
  const after = last ? tabs[tabs.indexOf(last) + 1] : null;
  tgMove(t.id, after && after.id !== t.id ? after.id : null);
  renderTabs();
}

/* ---------- Group editor popover ---------- */
let tgEditing = null;
function tgOpenEditor(gid, fresh = false) {
  const g = tabGroups.get(gid);
  const pop = document.getElementById('tg-pop');
  const chip = document.querySelector(`#tabs .tab-group[data-group="${gid}"]`);
  if (!g || !pop || !chip) return;
  tgEditing = gid;
  const input = pop.querySelector('#tg-name');
  input.value = g.name;
  const sw = pop.querySelector('.tg-colors');
  sw.innerHTML = '';
  Object.entries(TG_COLORS).forEach(([k, c]) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'tg-swatch' + (g.color === k ? ' on' : '');
    b.style.setProperty('--g', c);
    b.onclick = () => { g.color = k; sw.querySelectorAll('.tg-swatch').forEach((x) => x.classList.toggle('on', x === b)); renderTabs(); };
    sw.appendChild(b);
  });
  pop.hidden = false;
  const r = chip.getBoundingClientRect();
  const left = Math.max(8, Math.min(r.left - 6, window.innerWidth - pop.offsetWidth - 8));
  pop.style.left = `${left}px`;
  pop.style.right = 'auto';
  pop.style.top = `${r.bottom + 8}px`;
  setTimeout(() => { input.focus(); if (!fresh) input.select(); }, 30);
}

function tgCloseEditor() {
  const pop = document.getElementById('tg-pop');
  if (!pop || pop.hidden) return;
  pop.hidden = true;
  tgEditing = null;
}

function setupTabGroupEditor() {
  const pop = document.getElementById('tg-pop');
  if (!pop) return;
  const input = pop.querySelector('#tg-name');
  input.addEventListener('input', () => {
    const g = tabGroups.get(tgEditing);
    if (g) { g.name = input.value.slice(0, 40); renderTabs(); }
  });
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === 'Escape') { e.stopPropagation(); tgCloseEditor(); } });
  pop.querySelector('#tg-newtab').onclick = () => { const id = tgEditing; tgCloseEditor(); tgNewTabIn(id); };
  pop.querySelector('#tg-ungroup').onclick = () => { const id = tgEditing; tgCloseEditor(); tgUngroup(id); };
  pop.querySelector('#tg-closeall').onclick = () => { const id = tgEditing; tgCloseEditor(); tgCloseGroup(id); };
  document.addEventListener('pointerdown', (e) => {
    if (!pop.hidden && !pop.contains(e.target) && !e.target.closest('.tab-group')) tgCloseEditor();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') tgCloseEditor(); });
}

/* ---------- Recently closed tabs (Ctrl+Shift+T, island "Reopen") ---------- */
function tgRememberClosed(t) {
  if (!t || !t.url || IS_PRIVATE) return;
  tgClosed.push({ url: t.url, title: t.title, group: t.group });
  if (tgClosed.length > 25) tgClosed.shift();
  if (typeof islandActivity === 'function') {
    islandActivity({ icon: 'close', text: tr('tg.closed'), sub: t.title || hostOf(t.url), action: { label: tr('tg.reopen'), run: tgReopen }, ms: 5000 });
  }
}

function tgReopen() {
  const c = tgClosed.pop();
  if (!c) return;
  newTab(c.url);
  if (c.group != null && tabGroups.has(c.group)) {
    const t = getTab(activeId);
    t.group = c.group;
    renderTabs();
  }
}

function tabsReset() {
  tabGroups.clear();
  tgClosed.length = 0;
  tgCloseEditor();
}

document.addEventListener('keydown', (e) => {
  if (isLocked()) return;
  if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 't') { e.preventDefault(); tgReopen(); }
});
new ResizeObserver(tabsLayout).observe(document.querySelector('.topbar'));
document.getElementById('tabs').addEventListener('animationend', (e) => {
  if (e.target.classList.contains('closing')) tabsLayout();
  else if (e.target.classList.contains('tab')) e.target.classList.add('settled');
});
document.getElementById('tabs').addEventListener('wheel', (e) => {
  const box = e.currentTarget;
  if (!box.classList.contains('overflow')) return;
  box.scrollLeft += e.deltaY || e.deltaX;
  e.preventDefault();
}, { passive: false });
document.addEventListener('popbro-lang-change', tabsLayout);
setupTabGroupEditor();
