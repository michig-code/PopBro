// PopBro split view: drag a tab onto a side of the page area to show two pages
// next to each other. Panes are DOM glass frames (header + body); the native tab
// webviews are positioned over the bodies via the set_layout command.
registerStrings('de', {
  'split.dropLeft': 'Links',
  'split.dropRight': 'Rechts',
  'split.dropTop': 'Oben',
  'split.dropBottom': 'Unten',
  'split.dropCancel': 'Abbrechen',
  'split.hint': 'Zum Teilen an eine Seite ziehen',
  'split.swap': 'Seiten tauschen',
  'split.maximize': 'Nur diese Seite zeigen',
  'split.close': 'Teilung beenden',
  'split.pair': 'Geteilte Ansicht',
  'split.divider': 'Ziehen zum Anpassen',
  'split.newTab': 'Neuer Tab',
  'split.search': 'Suchen oder Adresse eingeben',
  'split.unlink': 'Verknüpfung trennen',
});
registerStrings('en', {
  'split.dropLeft': 'Left',
  'split.dropRight': 'Right',
  'split.dropTop': 'Top',
  'split.dropBottom': 'Bottom',
  'split.dropCancel': 'Cancel',
  'split.hint': 'Drag to a side to split',
  'split.swap': 'Swap panes',
  'split.maximize': 'Show only this page',
  'split.close': 'Close split',
  'split.pair': 'Split view',
  'split.divider': 'Drag to resize',
  'split.newTab': 'New tab',
  'split.search': 'Search or enter address',
  'split.unlink': 'Unlink tabs',
});
Object.assign(POPBRO_ICONS, {
  swap: '<path d="M4.5 8.5h13M14 5l3.5 3.5L14 12"/><path d="M19.5 15.5h-13M10 12l-3.5 3.5L10 19"/>',
  split: '<rect x="3.5" y="5" width="17" height="14" rx="2.5"/><path d="M12 5v14"/>',
  focus: '<rect x="4.5" y="5.5" width="15" height="13" rx="2.5"/>',
  unlink: '<path d="M9.5 14.5 7.8 16.2a3 3 0 0 1-4.2-4.2l1.7-1.7M14.5 9.5l1.7-1.7a3 3 0 0 1 4.2 4.2l-1.7 1.7"/><path d="M8 4v2.5M4 8h2.5M16 20v-2.5M20 16h-2.5"/>',
});

const SPLIT_MIN = 0.2;
let split = null; // { a, b, dir: 'h'|'v', ratio, focus: 'a'|'b', active }
let splitDrag = null; // { id, ghost, zone, started }
let splitLayer = null;
let splitLayoutRaf = 0;

const splitSides = () => [['a', split.a], ['b', split.b]];
const splitIsMember = (id) => !!split && (split.a === id || split.b === id);

/* ---------- Split state: hooks called from app.js ---------- */
function splitOnActivate(id) {
  if (!split) return;
  if (splitIsMember(id)) { split.active = true; split.focus = split.a === id ? 'a' : 'b'; }
  else split.active = false;
}

function splitOnClose(id) {
  if (!splitIsMember(id)) return null;
  const partner = split.a === id ? split.b : split.a;
  split = null;
  return getTab(partner) ? partner : null;
}

function splitReset() {
  split = null;
  if (splitLayer) { splitLayer.hidden = true; splitPlaceSettings(); }
  splitDrag = null;
  if (splitLayer) splitLayer.hidden = true;
}

/* Called by showActiveNative(); returns true when the split layer owns the native views. */
function splitApplyNative() {
  // dragging into the page area: the drop zones need the native views out of the way
  if (splitDrag && splitDrag.started && splitDrag.mode === 'split') { invoke('tab_hide_all'); return true; }
  if (!split || !split.active || !getTab(split.a) || !getTab(split.b)) {
    if (split && (!getTab(split.a) || !getTab(split.b))) split = null;
    if (splitLayer) { splitLayer.hidden = true; $viewport.classList.remove('split-on'); splitPlaceSettings(); }
    return false;
  }
  splitRender();
  if (pickerOpen || isLocked()) { invoke('tab_hide_all'); return true; }
  splitSendLayout();
  return true;
}

function splitRelayout() {
  if (split && split.active) splitSendLayout();
}

function splitSendLayout() {
  if (!splitLayer || !split || !split.active) return;
  const panes = [];
  splitSides().forEach(([side, id]) => {
    const t = getTab(id);
    const body = splitLayer.querySelector(`.split-pane[data-side="${side}"] .sp-body`);
    if (!t || !t.url || !body) return;
    const r = body.getBoundingClientRect();
    const radius = parseFloat(getComputedStyle(body).borderBottomLeftRadius) || 0;
    panes.push({ id, x: r.x, y: r.y, width: Math.max(1, r.width), height: Math.max(1, r.height), radius });
  });
  invoke('set_layout', { panes });
}

function splitQueueLayout() {
  if (splitLayoutRaf) return;
  splitLayoutRaf = requestAnimationFrame(() => { splitLayoutRaf = 0; splitRelayout(); });
}

/* ---------- Pane layer (header + body per pane, draggable divider) ---------- */
function splitBuildLayer() {
  const el = document.createElement('div');
  el.id = 'split-layer';
  el.className = 'split-layer';
  el.innerHTML = ['a', 'b'].map((side, i) => `${i ? '<div class="split-divider" role="separator" tabindex="-1"><i></i></div>' : ''}
    <section class="split-pane" data-side="${side}">
      <header class="sp-head">
        <span class="sp-fav" data-icon="globe"></span>
        <span class="sp-title"></span>
        <span class="sp-actions">
          <button class="sp-btn" data-act="swap"><span data-icon="swap"></span></button>
          <button class="sp-btn" data-act="max"><span data-icon="max"></span></button>
          <button class="sp-btn" data-act="close"><span data-icon="close"></span></button>
        </span>
      </header>
      <div class="sp-body"><div class="sp-card"><span class="sp-card-ico" data-icon="globe"></span>
        <b class="sp-host"></b><span class="sp-url"></span>
        <div class="sp-lines"><i></i><i></i><i></i></div>
        <label class="sp-search"><span data-icon="search"></span><input type="text" spellcheck="false" /></label></div></div>
    </section>`).join('');
  hydrateIcons(el);
  el.querySelectorAll('.split-pane').forEach((pane) => {
    const side = pane.dataset.side;
    pane.addEventListener('pointerdown', () => splitFocus(side));
    pane.querySelectorAll('.sp-btn').forEach((b) => b.addEventListener('click', (e) => {
      e.stopPropagation();
      ({ swap: splitSwap, max: () => splitMaximize(side), close: splitClose })[b.dataset.act]();
    }));
  });
  // blank pane: its own search field, so the new tab in a pane is usable
  el.querySelectorAll('.split-pane').forEach((pane) => {
    const input = pane.querySelector('.sp-search input');
    input.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' || !input.value.trim()) return;
      splitFocus(pane.dataset.side);
      const v = input.value;
      input.value = '';
      if (!IS_PRIVATE && typeof aiHandleUrlInput === 'function' && aiHandleUrlInput(v, e.shiftKey)) return;
      navigate(v);
    });
    pane.querySelector('.sp-card').addEventListener('click', () => { if (pane.classList.contains('blank')) input.focus(); });
  });
  el.querySelector('.split-divider').addEventListener('pointerdown', splitDividerDown);
  new ResizeObserver(splitQueueLayout).observe(el);
  el.querySelectorAll('.sp-body').forEach((b) => new ResizeObserver(splitQueueLayout).observe(b));
  $viewport.appendChild(el);
  return el;
}

function splitRender() {
  const fresh = !splitLayer;
  if (fresh) splitLayer = splitBuildLayer();
  const wasHidden = splitLayer.hidden;
  splitLayer.hidden = false;
  $viewport.classList.add('split-on');
  splitLayer.classList.toggle('dir-v', split.dir === 'v');
  splitLayer.style.setProperty('--r', split.ratio);
  splitLayer.querySelector('.split-divider').title = t('split.divider');
  splitSides().forEach(([side, id]) => {
    const tab = getTab(id);
    const pane = splitLayer.querySelector(`.split-pane[data-side="${side}"]`);
    pane.classList.toggle('focus', split.focus === side);
    pane.querySelector('.sp-title').textContent = tab.title || t('split.newTab');
    const host = hostOf(tab.url);
    pane.querySelector('.sp-host').textContent = host || t('split.newTab');
    pane.querySelector('.sp-url').textContent = tab.url || '';
    pane.classList.toggle('blank', !tab.url);
    pane.classList.toggle('internal', isInternalUrl(tab.url));
    pane.querySelector('.sp-search input').placeholder = t('split.search');
    const titles = { swap: 'split.swap', max: 'split.maximize', close: 'split.close' };
    pane.querySelectorAll('.sp-btn').forEach((b) => { b.title = t(titles[b.dataset.act]); });
    const fav = pane.querySelector('.sp-fav');
    if (host && fav.dataset.host !== host) {
      fav.dataset.host = host;
      const img = new Image();
      img.alt = '';
      img.src = `https://icons.duckduckgo.com/ip3/${host}.ico`;
      img.onerror = () => { fav.dataset.host = ''; fav.innerHTML = popbroIcon('globe'); };
      fav.innerHTML = '';
      fav.appendChild(img);
    }
  });
  splitPlaceSettings();
  if (fresh || wasHidden) {
    splitLayer.classList.remove('enter');
    void splitLayer.offsetWidth;
    splitLayer.classList.add('enter');
  }
}

/* Internal pages (popbro://settings) are DOM, not native views: host the settings
   panel inside the pane that shows them instead of a placeholder card. */
function splitPlaceSettings() {
  const el = document.getElementById('settings');
  if (!el) return;
  const on = split && split.active && splitLayer && !splitLayer.hidden;
  const side = on && splitSides().find(([, id]) => isInternalUrl(getTab(id).url));
  const body = side && splitLayer.querySelector(`.split-pane[data-side="${side[0]}"] .sp-body`);
  splitLayer.querySelectorAll('.split-pane').forEach((p) => p.classList.remove('has-settings'));
  if (body) {
    if (el.parentNode !== body) { body.appendChild(el); renderSettings(); }
    body.parentNode.classList.add('has-settings');
  } else if (el.parentNode !== $viewport) {
    $viewport.insertBefore(el, $viewport.firstChild);
  }
}

function splitFocus(side) {
  if (!split || split.focus === side && getTab(activeId) && activeId === split[side]) return;
  split.focus = side;
  activeId = split[side];
  syncChrome();
  renderTabs();
  splitLayer.querySelectorAll('.split-pane').forEach((p) => p.classList.toggle('focus', p.dataset.side === side));
}

function splitSwap() {
  if (!split) return;
  [split.a, split.b] = [split.b, split.a];
  split.focus = split.focus === 'a' ? 'b' : 'a';
  split.ratio = 1 - split.ratio;
  // keep the strip order in sync with the pane order
  splitReorderPair();
  renderTabs();
  showActiveNative();
}

function splitMaximize(side) {
  if (!split) return;
  activeId = split[side];
  split.active = false;
  syncChrome();
  renderTabs();
  showActiveNative();
}

function splitClose() {
  if (!split) return;
  split = null;
  if (splitLayer) { splitLayer.hidden = true; splitPlaceSettings(); }
  $viewport.classList.remove('split-on');
  syncChrome();
  renderTabs();
  showActiveNative();
}

function splitReorderPair() {
  const ia = tabs.findIndex((x) => x.id === split.a);
  const ib = tabs.findIndex((x) => x.id === split.b);
  const at = Math.min(ia, ib);
  const [ta, tb] = [getTab(split.a), getTab(split.b)];
  tabs = tabs.filter((x) => x !== ta && x !== tb);
  tabs.splice(at, 0, ta, tb);
}

/* ---------- Divider ---------- */
function splitDividerDown(e) {
  if (e.button !== 0) return;
  e.preventDefault();
  const div = e.currentTarget;
  div.setPointerCapture(e.pointerId);
  div.classList.add('drag');
  const vert = split.dir === 'v';
  const move = (ev) => {
    const r = splitLayer.getBoundingClientRect();
    const size = (vert ? r.height : r.width) - 8;
    const pos = (vert ? ev.clientY - r.top : ev.clientX - r.left) - 4;
    split.ratio = Math.min(1 - SPLIT_MIN, Math.max(SPLIT_MIN, pos / size));
    splitLayer.style.setProperty('--r', split.ratio);
  };
  const up = () => {
    div.classList.remove('drag');
    div.removeEventListener('pointermove', move);
    div.removeEventListener('pointerup', up);
    div.removeEventListener('pointercancel', up);
    splitRelayout();
  };
  div.addEventListener('pointermove', move);
  div.addEventListener('pointerup', up);
  div.addEventListener('pointercancel', up);
}

/* ---------- Tab strip: joined pill pair ---------- */
function splitDecorate() {
  const box = document.getElementById('tabs');
  if (!box) return;
  if (split && (!getTab(split.a) || !getTab(split.b))) split = null;
  if (split) {
    // pair must be adjacent, first pane first
    const ia = tabs.findIndex((x) => x.id === split.a);
    const ib = tabs.findIndex((x) => x.id === split.b);
    if (ib !== ia + 1) splitReorderPair();
  }
  const els = new Map([...box.children].map((el) => [Number(el.dataset.id), el]));
  let prev = null;
  tabs.forEach((tab) => {
    const el = els.get(tab.id);
    if (!el) return;
    const live = [...box.querySelectorAll('.tab')].filter((c) => !c.classList.contains('closing'));
    const idx = tabs.indexOf(tab);
    if (live[idx] !== el) box.insertBefore(el, live[idx] || null);
    prev = el;
    const first = split && split.a === tab.id;
    const second = split && split.b === tab.id;
    el.classList.toggle('split-a', !!first);
    el.classList.toggle('split-b', !!second);
    el.classList.toggle('split-live', !!(first || second) && split.active);
    el.title = first || second ? t('split.pair') : '';
  });
  splitPlaceUnlink();
  if ($viewport.classList.contains('split-on') && !(split && split.active)) $viewport.classList.remove('split-on');
  if (split && split.active && splitLayer && !splitLayer.hidden) splitRender();
}

/* Unlink button on the joint of the pair. Every tab is its own stacking
   context (backdrop-filter), so the button lives outside the strip and is
   placed over the joint by coordinates. */
let splitUnlinkEl = null;
function splitPlaceUnlink() {
  const box = document.getElementById('tabs');
  const elB = split && box && box.querySelector(`.tab[data-id="${split.b}"]`);
  if (!elB) { if (splitUnlinkEl) splitUnlinkEl.hidden = true; return; }
  if (!splitUnlinkEl) {
    splitUnlinkEl = document.createElement('button');
    splitUnlinkEl.className = 'split-unlink';
    splitUnlinkEl.innerHTML = popbroIcon('unlink');
    splitUnlinkEl.addEventListener('click', (e) => { e.stopPropagation(); splitClose(); });
    document.body.appendChild(splitUnlinkEl);
    const later = () => requestAnimationFrame(splitPlaceUnlink);
    window.addEventListener('resize', later);
    box.addEventListener('scroll', later, { passive: true });
    box.addEventListener('transitionend', later);
  }
  const r = elB.getBoundingClientRect();
  const bx = box.getBoundingClientRect();
  const x = r.left - 2; // the pair overlaps by 5px; centre on the seam
  splitUnlinkEl.hidden = x < bx.left || x > bx.right;
  splitUnlinkEl.style.left = `${x}px`;
  splitUnlinkEl.style.top = `${r.top + r.height / 2}px`;
  splitUnlinkEl.title = t('split.unlink');
}

/* ---------- Drag a tab into the page area ---------- */
function splitZoneAt(x, y, r) {
  if (x < r.left || x > r.right || y < r.top || y > r.bottom) return null;
  const nx = (x - r.left) / r.width - 0.5;
  const ny = (y - r.top) / r.height - 0.5;
  if (Math.abs(nx) < 0.14 && Math.abs(ny) < 0.14) return 'cancel';
  // scale so the diagonals of the page divide it into four triangles
  return Math.abs(nx) * r.height > Math.abs(ny) * r.width ? (nx < 0 ? 'left' : 'right') : (ny < 0 ? 'top' : 'bottom');
}

const ZONE_BOX = {
  left: [0, 0, 50, 100], right: [50, 0, 50, 100], top: [0, 0, 100, 50], bottom: [0, 50, 100, 50],
};

let splitDragLayer = null;
function splitBuildDragLayer() {
  const el = document.createElement('div');
  el.className = 'split-drag';
  el.hidden = true;
  el.innerHTML = `<div class="dz-hints">
      <span class="dz-chip" data-z="top"></span><span class="dz-chip" data-z="left"></span>
      <span class="dz-chip" data-z="right"></span><span class="dz-chip" data-z="bottom"></span>
      <span class="dz-center" data-z="cancel"><span data-icon="close"></span><em></em></span></div>
    <div class="dz-other"><b></b><span></span></div>
    <div class="dz-preview"><span class="dz-fav" data-icon="globe"></span><b></b><span></span></div>
    <div class="dz-hint-text"></div>`;
  hydrateIcons(el);
  $viewport.appendChild(el);
  return el;
}

function splitPartnerFor(id) {
  if (activeId !== id) return activeId;
  const i = tabs.findIndex((x) => x.id === id);
  const n = tabs[i + 1] || tabs[i - 1];
  return n ? n.id : null;
}

function splitDragUpdate(ev) {
  const d = splitDrag;
  d.ghost.style.transform = `translate(${ev.clientX + 12}px, ${ev.clientY + 10}px) rotate(-2deg)`;
  // still in the tab bar: sort / group (tabs.js); further down: split zones
  if (typeof tabStripZone === 'function' && tabStripZone(ev)) {
    if (d.mode !== 'strip') {
      d.mode = 'strip';
      d.zone = null;
      d.ghost.classList.remove('split-mode');
      splitDragLayer.classList.remove('in');
      showActiveNative();
    }
    tabStripDragMove(ev, d);
    return;
  }
  if (d.mode !== 'split') {
    d.mode = 'split';
    if (typeof tabStripDragLeave === 'function') tabStripDragLeave();
    d.ghost.classList.add('split-mode');
    d.ghost.classList.remove('grouping');
    const L = splitDragLayer;
    L.hidden = false;
    L.classList.remove('in');
    void L.offsetWidth;
    L.classList.add('in');
    d.zone = undefined;
    showActiveNative(); // hides native views while dragging
  }
  const r = $viewport.getBoundingClientRect();
  const zone = splitZoneAt(ev.clientX, ev.clientY, r);
  if (zone === d.zone) return;
  d.zone = zone;
  splitDragPaint();
}

function splitDragPaint() {
  const el = splitDragLayer;
  const zone = splitDrag.zone;
  const dragged = getTab(splitDrag.id);
  const partner = getTab(splitPartnerFor(splitDrag.id));
  el.dataset.zone = zone || '';
  el.querySelectorAll('[data-z]').forEach((c) => c.classList.toggle('hot', c.dataset.z === zone));
  const prev = el.querySelector('.dz-preview');
  const other = el.querySelector('.dz-other');
  const box = ZONE_BOX[zone];
  prev.classList.toggle('on', !!box);
  other.classList.toggle('on', !!box);
  if (!box) return;
  const set = (n, bx) => Object.entries({ left: bx[0], top: bx[1], width: bx[2], height: bx[3] })
    .forEach(([k, v]) => { n.style[k] = `${v}%`; });
  set(prev, box);
  const opposite = { left: [50, 0, 50, 100], right: [0, 0, 50, 100], top: [0, 50, 100, 50], bottom: [0, 0, 100, 50] }[zone];
  set(other, opposite);
  prev.querySelector('b').textContent = dragged.title || t('split.newTab');
  prev.querySelector('span:last-child').textContent = hostOf(dragged.url);
  other.querySelector('b').textContent = partner ? partner.title : t('split.newTab');
  other.querySelector('span').textContent = partner ? hostOf(partner.url) : '';
}

function splitDragStart(ev) {
  const d = splitDrag;
  d.started = true;
  document.documentElement.classList.add('split-dragging');
  const tab = getTab(d.id);
  const g = document.createElement('div');
  g.className = 'tab-ghost glass';
  g.innerHTML = `<span class="tg-ico-tab" data-icon="tabs"></span><span class="tg-ico-split" data-icon="split"></span><span class="tg-title"></span><em class="tg-hint" hidden></em>`;
  g.querySelector('.tg-title').textContent = tab.title;
  hydrateIcons(g);
  document.body.appendChild(g);
  d.ghost = g;
  if (!splitDragLayer) splitDragLayer = splitBuildDragLayer();
  const L = splitDragLayer;
  ['top', 'left', 'right', 'bottom'].forEach((z) => {
    L.querySelector(`.dz-chip[data-z="${z}"]`).textContent = t('split.drop' + z[0].toUpperCase() + z.slice(1));
  });
  L.querySelector('.dz-center em').textContent = t('split.dropCancel');
  L.querySelector('.dz-hint-text').textContent = t('split.hint');
  d.mode = null;
  d.zone = undefined;
  if (typeof tabStripDragStart === 'function') tabStripDragStart(d);
  splitDragUpdate(ev);
}

function splitDragEnd(commit) {
  const d = splitDrag;
  splitDrag = null;
  document.removeEventListener('pointermove', splitOnMove, true);
  document.removeEventListener('pointerup', splitOnUp, true);
  document.removeEventListener('keydown', splitOnKey, true);
  if (!d || !d.started) return;
  document.documentElement.classList.remove('split-dragging');
  d.ghost.remove();
  const L = splitDragLayer;
  L.classList.remove('in');
  setTimeout(() => { if (!splitDrag) L.hidden = true; }, 200);
  if (typeof tabStripDragEnd === 'function') tabStripDragEnd(d, commit && d.mode === 'strip');
  if (commit && d.mode === 'split' && ZONE_BOX[d.zone]) splitCreate(d.id, d.zone);
  else showActiveNative();
  // swallow the click that follows a drag
  const swallow = (e) => { e.stopPropagation(); e.preventDefault(); };
  window.addEventListener('click', swallow, { capture: true, once: true });
  setTimeout(() => window.removeEventListener('click', swallow, true), 80);
}

function splitOnMove(ev) {
  const d = splitDrag;
  if (!d) return;
  if (!d.started) {
    if (Math.hypot(ev.clientX - d.x, ev.clientY - d.y) < 7) return;
    splitDragStart(ev);
    return;
  }
  splitDragUpdate(ev);
}
function splitOnUp() { splitDragEnd(true); }
function splitOnKey(e) { if (e.key === 'Escape') { e.stopPropagation(); splitDragEnd(false); } }

function splitCreate(draggedId, zone) {
  let partner = splitPartnerFor(draggedId);
  if (partner == null) { newTab(); partner = activeId; }
  if (partner === draggedId) return showActiveNative();
  const draggedFirst = zone === 'left' || zone === 'top';
  split = {
    a: draggedFirst ? draggedId : partner,
    b: draggedFirst ? partner : draggedId,
    dir: zone === 'left' || zone === 'right' ? 'h' : 'v',
    ratio: 0.5,
    focus: draggedFirst ? 'a' : 'b',
    active: true,
  };
  splitReorderPair();
  activeId = draggedId;
  if (splitLayer) splitLayer.hidden = true; // re-run the enter animation
  syncChrome();
  renderTabs();
  showActiveNative();
}

function setupSplitDrag() {
  const box = document.getElementById('tabs');
  box.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || e.target.closest('.tab-close') || isLocked()) return;
    const el = e.target.closest('.tab');
    if (!el || el.classList.contains('closing')) return;
    splitDrag = { id: Number(el.dataset.id), x: e.clientX, y: e.clientY, started: false };
    document.addEventListener('pointermove', splitOnMove, true);
    document.addEventListener('pointerup', splitOnUp, true);
    document.addEventListener('keydown', splitOnKey, true);
  });
}

document.addEventListener('popbro-lang-change', () => { if (split && split.active) splitRender(); });
setupSplitDrag();
splitDecorate();
