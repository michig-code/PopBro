// Customisable start page (new-tab page): background, clock, greeting, search,
// speed dial, widgets. Everything lives in the start page only; the settings are
// kept in localStorage ("popbro.start", not sensitive) and the custom background
// picture as a downscaled JPEG data URL in "popbro.start.bg".
// Not active in private windows (they have their own start page).
(() => {
  if (typeof IS_PRIVATE !== 'undefined' && IS_PRIVATE) return;
  const KEY = 'popbro.start';
  const BG_KEY = 'popbro.start.bg';
  const DEFAULTS = {
    bg: 'default', grad: 'aurora', blur: 0, dim: 0,
    clock: true, size: 'large', date: true, search: true,
    greet: false, name: '', dialOn: true, dial: null,
    stats: false, tip: false, align: 'center',
  };
  const GRADIENTS = {
    'pop-dark': 'radial-gradient(circle at 15% 20%, #48b9c7 0, transparent 42%), radial-gradient(circle at 85% 30%, #faa41a 0, transparent 38%), radial-gradient(circle at 60% 95%, #94ebeb 0, transparent 40%), linear-gradient(135deg, #1b2a35, #33261d)',
    'pop-light': 'radial-gradient(circle at 20% 15%, #bfeaf0 0, transparent 45%), radial-gradient(circle at 85% 25%, #ffd9a0 0, transparent 40%), radial-gradient(circle at 55% 95%, #d5f5f0 0, transparent 45%), linear-gradient(135deg, #f4f7f9, #fbf1e3)',
    aurora: 'radial-gradient(circle at 18% 22%, #7c5cf0 0, transparent 42%), radial-gradient(circle at 82% 28%, #22d3ee 0, transparent 36%), radial-gradient(circle at 55% 95%, #a78bfa 0, transparent 44%), linear-gradient(135deg, #0a0f2c, #14123a)',
    sunset: 'radial-gradient(circle at 20% 25%, #fb7185 0, transparent 42%), radial-gradient(circle at 85% 20%, #fbbf24 0, transparent 36%), radial-gradient(circle at 50% 100%, #c026d3 0, transparent 45%), linear-gradient(135deg, #4a1942, #2a1030)',
    frost: 'radial-gradient(circle at 18% 20%, #60a5fa 0, transparent 42%), radial-gradient(circle at 85% 30%, #e0f2fe 0, transparent 34%), radial-gradient(circle at 55% 95%, #38bdf8 0, transparent 44%), linear-gradient(135deg, #0c2340, #12304f)',
  };
  const TIPS = ['sp.tip1', 'sp.tip2', 'sp.tip3', 'sp.tip4', 'sp.tip5'];
  const $sp = document.querySelector('.startpage');
  if (!$sp) return;

  let cfg = load();
  let bgData = '';
  try { bgData = localStorage.getItem(BG_KEY) || ''; } catch (_) { /* ignore */ }
  let auto = []; // suggestions for the speed dial (bookmarks / history)
  let autoAt = 0;
  let editing = null; // null | -1 (new) | index

  function load() {
    try { return Object.assign({}, DEFAULTS, JSON.parse(localStorage.getItem(KEY) || '{}')); } catch (_) { return Object.assign({}, DEFAULTS); }
  }
  function save() { try { localStorage.setItem(KEY, JSON.stringify(cfg)); } catch (_) { /* ignore */ } }
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const hostOf2 = (u) => { try { return new URL(u).hostname.replace(/^www\./, ''); } catch (_) { return ''; } };
  const ic = (name) => `<span data-icon="${name}"></span>`;
  const SLIDERS = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/></svg>';
  const PENCIL = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20l1-4 11-11 3 3L8 19z"/><path d="M14 7l3 3"/></svg>';
  const TRASH = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"/></svg>';

  /* ---------- static DOM ---------- */
  const bg = document.createElement('div');
  bg.className = 'stp-bg';
  bg.innerHTML = '<i class="stp-bg-img"></i><i class="stp-bg-dim"></i>';
  $sp.prepend(bg);

  const greet = document.createElement('div');
  greet.className = 'stp-greet';
  const dial = document.createElement('div');
  dial.className = 'stp-dial';
  const widgets = document.createElement('div');
  widgets.className = 'stp-widgets';
  const clockEl = document.getElementById('start-clock');
  clockEl.before(greet);
  document.querySelector('.start-search').after(dial);
  document.querySelector('.start-note').after(widgets);

  const fab = document.createElement('button');
  fab.type = 'button';
  fab.className = 'stp-fab';
  fab.innerHTML = `${SLIDERS}<span></span>`;
  $sp.append(fab);

  const panel = document.createElement('aside');
  panel.className = 'stp-panel';
  panel.hidden = true;
  panel.setAttribute('role', 'dialog');
  $sp.append(panel);

  /* ---------- apply ---------- */
  function greetingText() {
    const h = new Date().getHours();
    const key = h < 5 ? 'sp.gn' : h < 11 ? 'sp.gm' : h < 17 ? 'sp.ga' : h < 22 ? 'sp.ge' : 'sp.gn';
    const name = cfg.name.trim();
    return t(key) + (name ? t('sp.sep') + name : '');
  }

  function apply() {
    const c = $sp.classList;
    c.toggle('stp-no-clock', !cfg.clock);
    c.toggle('stp-no-date', !cfg.date);
    c.toggle('stp-no-search', !cfg.search);
    c.toggle('stp-clock-small', cfg.size === 'small');
    c.toggle('stp-top', cfg.align === 'top');
    c.toggle('stp-has-bg', cfg.bg !== 'default' && !(cfg.bg === 'image' && !bgData));
    const img = bg.querySelector('.stp-bg-img');
    img.style.backgroundImage = cfg.bg === 'gradient' ? (GRADIENTS[cfg.grad] || GRADIENTS.aurora) : cfg.bg === 'image' && bgData ? `url("${bgData}")` : 'none';
    img.style.filter = cfg.blur ? `blur(${cfg.blur}px)` : 'none';
    bg.querySelector('.stp-bg-dim').style.background = `rgba(0,0,0,${cfg.dim / 100})`;
    greet.hidden = !cfg.greet;
    greet.textContent = greetingText();
    renderDial();
    renderWidgets();
    if (!panel.hidden) renderPanel();
  }

  /* ---------- speed dial ---------- */
  function currentDial() { return cfg.dial || auto; }

  function faviconHtml(url, title) {
    const host = hostOf2(url);
    const letter = esc((title || host || '?').trim().charAt(0).toUpperCase());
    if (!host) return `<span class="stp-fav"><b>${letter}</b></span>`;
    return `<span class="stp-fav"><b>${letter}</b><img alt="" src="https://icons.duckduckgo.com/ip3/${esc(host)}.ico" onload="if(this.naturalWidth>1)this.parentNode.classList.add('ok');else this.remove()" onerror="this.remove()"></span>`;
  }

  function renderDial() {
    dial.hidden = !cfg.dialOn;
    if (!cfg.dialOn) return;
    const items = currentDial();
    dial.innerHTML = items.map((d, i) => `<a class="stp-tile" data-i="${i}" href="#" title="${esc(d.url)}">${faviconHtml(d.url, d.title)}<span class="stp-tile-t">${esc(d.title || hostOf2(d.url))}</span>
      <span class="stp-tile-act"><button type="button" data-act="edit" aria-label="${esc(t('sp.edit'))}">${PENCIL}</button><button type="button" data-act="del" aria-label="${esc(t('sp.remove'))}">${TRASH}</button></span></a>`).join('')
      + `<button type="button" class="stp-tile stp-tile-add" data-act="add" title="${esc(t('sp.dialAdd'))}"><span class="stp-fav"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg></span><span class="stp-tile-t">${esc(t('sp.dialAdd'))}</span></button>`;
  }

  function materialize() { if (!cfg.dial) cfg.dial = auto.map((d) => ({ title: d.title, url: d.url })); }

  dial.addEventListener('click', (e) => {
    if (dragged) { dragged = false; e.preventDefault(); return; }
    const act = e.target.closest('[data-act]');
    const tile = e.target.closest('.stp-tile');
    if (act) {
      e.preventDefault();
      const a = act.dataset.act;
      if (a === 'add') { openPanel(); startEdit(-1); return; }
      const i = Number(tile.dataset.i);
      if (a === 'edit') { openPanel(); startEdit(i); }
      if (a === 'del') { materialize(); cfg.dial.splice(i, 1); save(); apply(); }
      return;
    }
    if (tile && tile.dataset.i != null) {
      e.preventDefault();
      const d = currentDial()[Number(tile.dataset.i)];
      if (d) { closePanel(); navigate(d.url); }
    }
  });

  /* pointer based drag to reorder (HTML5 DnD is unreliable in the webview) */
  let dragged = false;
  dial.addEventListener('pointerdown', (e) => {
    const tile = e.target.closest('.stp-tile[data-i]');
    if (!tile || e.button !== 0 || e.target.closest('[data-act]')) return;
    const from = Number(tile.dataset.i);
    const sx = e.clientX; const sy = e.clientY;
    let over = from; let moving = false;
    const move = (ev) => {
      if (!moving && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 7) return;
      moving = true; dragged = true;
      tile.classList.add('dragging');
      tile.style.transform = `translate(${ev.clientX - sx}px, ${ev.clientY - sy}px)`;
      over = from;
      dial.querySelectorAll('.stp-tile[data-i]').forEach((el) => {
        const r = el.getBoundingClientRect();
        el.classList.remove('drop');
        if (el !== tile && ev.clientX > r.left && ev.clientX < r.right && ev.clientY > r.top && ev.clientY < r.bottom) { over = Number(el.dataset.i); el.classList.add('drop'); }
      });
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', up);
      if (!moving) return;
      if (over !== from) { materialize(); const [it] = cfg.dial.splice(from, 1); cfg.dial.splice(over, 0, it); save(); }
      apply();
      setTimeout(() => { dragged = false; }, 0);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', up);
  });

  /* suggestions: bookmarks first, then the most visited sites */
  async function refreshAuto(force) {
    if (!force && Date.now() - autoAt < 30000) return;
    try {
      const out = []; const seen = new Set();
      const add = (title, url) => {
        const h = hostOf2(url);
        if (!h || seen.has(h) || !/^https?:/i.test(url) || out.length >= 8) return;
        seen.add(h); out.push({ title: (title || h).slice(0, 40), url });
      };
      const bms = await call('bookmarks_list');
      (bms || []).slice(0, 8).forEach((b) => add(b.title, b.url));
      if (out.length < 8) {
        const page = await call('history_list', { query: '', offset: 0, limit: 200 });
        const by = new Map();
        ((page && page.items) || []).forEach((it) => {
          const h = hostOf2(it.url); if (!h) return;
          const e = by.get(h) || { v: 0, it };
          e.v += it.visits || 1; by.set(h, e);
        });
        [...by.values()].sort((a, b) => b.v - a.v).forEach((e) => add(e.it.title.split(/\s[-–|·]\s/)[0], e.it.url));
      }
      auto = out; autoAt = Date.now();
      if (!cfg.dial) { renderDial(); if (!panel.hidden) renderPanel(); }
    } catch (_) { /* vault locked or no data yet: try again later */ }
  }

  /* ---------- widgets ---------- */
  async function renderWidgets() {
    const parts = [];
    if (cfg.stats) {
      let n = 0;
      try { const s = await call('blocker_status'); n = (s && s.total_blocked) || 0; } catch (_) { /* ignore */ }
      parts.push(`<div class="stp-card"><span class="stp-card-ic">${ic('shield')}</span><div><b>${esc(n.toLocaleString(currentLocale()))}</b><small>${esc(t('sp.stats'))}</small></div></div>`);
    }
    if (cfg.tip) {
      const day = Math.floor(Date.now() / 864e5);
      parts.push(`<div class="stp-card stp-tip"><span class="stp-card-ic">${ic('spark')}</span><div><small>${esc(t('sp.tip'))}</small><span>${esc(t(TIPS[day % TIPS.length]))}</span></div></div>`);
    }
    widgets.innerHTML = parts.join('');
    widgets.hidden = !parts.length;
    hydrateIcons(widgets);
  }

  /* ---------- panel ---------- */
  const sw = (id, on, label) => `<label class="stp-row"><span>${esc(label)}</span><span class="stp-switch"><input type="checkbox" data-k="${id}" ${on ? 'checked' : ''}><i></i></span></label>`;
  const seg = (k, opts, val) => `<div class="stp-seg" data-seg="${k}">${opts.map(([v, l]) => `<button type="button" data-v="${v}" class="${v === val ? 'on' : ''}">${esc(l)}</button>`).join('')}</div>`;

  function renderPanel() {
    const keep = panel.querySelector('.stp-body');
    const scroll = keep ? keep.scrollTop : 0;
    const focused = document.activeElement && panel.contains(document.activeElement) ? document.activeElement.id || document.activeElement.dataset.k : null;
    const grads = Object.keys(GRADIENTS).map((id) => `<button type="button" class="stp-grad ${cfg.bg === 'gradient' && cfg.grad === id ? 'on' : ''}" data-grad="${id}" style="background:${GRADIENTS[id]}" title="${esc(themeName(POPBRO_THEMES.find((x) => x.id === id) || { id, name: id }))}"></button>`).join('');
    const items = currentDial();
    const list = items.map((d, i) => `<div class="stp-li" data-i="${i}">${faviconHtml(d.url, d.title)}<span class="stp-li-t"><b>${esc(d.title || hostOf2(d.url))}</b><small>${esc(hostOf2(d.url) || d.url)}</small></span>
      <button type="button" class="stp-mini" data-act="edit" aria-label="${esc(t('sp.edit'))}">${PENCIL}</button><button type="button" class="stp-mini" data-act="del" aria-label="${esc(t('sp.remove'))}">${TRASH}</button></div>`).join('');
    let form = '';
    if (editing !== null) {
      const cur = editing >= 0 ? items[editing] || {} : {};
      form = `<form class="stp-form"><input id="stp-f-title" type="text" maxlength="40" placeholder="${esc(t('sp.dialTitle'))}" value="${esc(cur.title || '')}"><input id="stp-f-url" type="text" placeholder="${esc(t('sp.dialUrl'))}" value="${esc(cur.url || '')}"><div class="stp-form-btns"><button type="button" class="stp-btn" data-act="cancel">${esc(t('sp.cancel'))}</button><button type="submit" class="stp-btn primary">${esc(t('sp.save'))}</button></div></form>`;
    }
    panel.setAttribute('aria-label', t('sp.title'));
    panel.innerHTML = `<header class="stp-head"><b>${esc(t('sp.title'))}</b><button type="button" class="stp-mini" data-act="close" aria-label="${esc(t('sp.close'))}">${ic('close')}</button></header>
    <div class="stp-body">
      <h4>${esc(t('sp.background'))}</h4>
      ${seg('bg', [['default', t('sp.bgDefault')], ['gradient', t('sp.bgGradient')], ['image', t('sp.bgImage')]], cfg.bg)}
      ${cfg.bg === 'gradient' ? `<div class="stp-grads">${grads}</div>` : ''}
      ${cfg.bg === 'image' ? `<button type="button" class="stp-btn wide" data-act="upload">${esc(t('sp.upload'))}</button>` : ''}
      ${cfg.bg !== 'default' ? `<label class="stp-slider"><span>${esc(t('sp.blur'))}</span><input type="range" min="0" max="30" value="${cfg.blur}" data-k="blur"><em>${cfg.blur}</em></label>
      <label class="stp-slider"><span>${esc(t('sp.dim'))}</span><input type="range" min="0" max="80" value="${cfg.dim}" data-k="dim"><em>${cfg.dim}%</em></label>` : ''}
      <h4>${esc(t('sp.layout'))}</h4>
      ${seg('align', [['center', t('sp.center')], ['top', t('sp.top')]], cfg.align)}
      ${sw('clock', cfg.clock, t('sp.clock'))}
      ${cfg.clock ? seg('size', [['small', t('sp.small')], ['large', t('sp.large')]], cfg.size) : ''}
      ${sw('date', cfg.date, t('sp.date'))}
      ${sw('search', cfg.search, t('sp.search'))}
      ${sw('greet', cfg.greet, t('sp.greeting'))}
      ${cfg.greet ? `<input class="stp-text" id="stp-name" type="text" maxlength="30" data-k="name" placeholder="${esc(t('sp.name'))}" value="${esc(cfg.name)}">` : ''}
      <h4>${esc(t('sp.dial'))}</h4>
      ${sw('dialOn', cfg.dialOn, t('sp.dialShow'))}
      ${cfg.dialOn ? `${cfg.dial ? '' : `<p class="stp-hint">${esc(t('sp.dialAuto'))}</p>`}<div class="stp-list">${list || `<p class="stp-hint">${esc(t('sp.dialEmpty'))}</p>`}</div>${form || `<button type="button" class="stp-btn wide" data-act="add">+ ${esc(t('sp.dialAdd'))}</button>`}` : ''}
      <h4>${esc(t('sp.widgets'))}</h4>
      ${sw('stats', cfg.stats, t('sp.stats'))}
      ${sw('tip', cfg.tip, t('sp.tip'))}
    </div>
    <footer class="stp-foot"><button type="button" class="stp-btn" data-act="reset">${esc(t('sp.reset'))}</button></footer>`;
    hydrateIcons(panel);
    panel.querySelector('.stp-body').scrollTop = scroll;
    if (focused) { const f = panel.querySelector('#' + CSS.escape(focused)) || panel.querySelector(`[data-k="${focused}"]`); if (f && f.type !== 'checkbox') { f.focus(); try { f.setSelectionRange(f.value.length, f.value.length); } catch (_) { /* ignore */ } } }
    if (editing !== null && !focused) { const f = panel.querySelector('#stp-f-title'); if (f) f.focus(); }
  }

  function startEdit(i) { editing = i; renderPanel(); const b = panel.querySelector('.stp-body'); if (i === -1) b.scrollTop = b.scrollHeight; }

  function normUrl(u) {
    u = u.trim(); if (!u) return '';
    if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(u)) u = 'https://' + u;
    try { return new URL(u).href; } catch (_) { return ''; }
  }

  panel.addEventListener('click', (e) => {
    const g = e.target.closest('[data-grad]');
    if (g) { cfg.bg = 'gradient'; cfg.grad = g.dataset.grad; save(); apply(); return; }
    const s = e.target.closest('.stp-seg button');
    if (s) {
      const k = s.parentNode.dataset.seg; cfg[k] = s.dataset.v; save(); apply();
      if (k === 'bg' && cfg.bg === 'image' && !bgData) fileInp.click();
      return;
    }
    const a = e.target.closest('[data-act]');
    if (!a) return;
    const act = a.dataset.act;
    const li = a.closest('.stp-li');
    if (act === 'close') closePanel();
    else if (act === 'upload') fileInp.click();
    else if (act === 'add') startEdit(-1);
    else if (act === 'cancel') { editing = null; renderPanel(); }
    else if (act === 'edit' && li) startEdit(Number(li.dataset.i));
    else if (act === 'del' && li) { materialize(); cfg.dial.splice(Number(li.dataset.i), 1); editing = null; save(); apply(); }
    else if (act === 'reset') reset();
  });
  panel.addEventListener('input', (e) => {
    const k = e.target.dataset.k;
    if (!k) return;
    if (e.target.type === 'range') { cfg[k] = Number(e.target.value); const em = e.target.nextElementSibling; if (em) em.textContent = cfg[k] + (k === 'dim' ? '%' : ''); save(); applyLight(); return; }
    if (e.target.type === 'checkbox') { cfg[k] = e.target.checked; editing = null; save(); apply(); return; }
    cfg[k] = e.target.value; save(); greet.textContent = greetingText();
  });
  panel.addEventListener('submit', (e) => {
    e.preventDefault();
    const url = normUrl(panel.querySelector('#stp-f-url').value);
    if (!url) { panel.querySelector('#stp-f-url').classList.add('bad'); return; }
    const title = panel.querySelector('#stp-f-title').value.trim() || hostOf2(url);
    materialize();
    if (editing >= 0) cfg.dial[editing] = { title, url }; else cfg.dial.push({ title, url });
    editing = null; save(); apply();
  });
  function applyLight() { // slider drag: only the background changes
    const img = bg.querySelector('.stp-bg-img');
    img.style.filter = cfg.blur ? `blur(${cfg.blur}px)` : 'none';
    bg.querySelector('.stp-bg-dim').style.background = `rgba(0,0,0,${cfg.dim / 100})`;
  }

  function reset() {
    cfg = Object.assign({}, DEFAULTS); bgData = ''; editing = null;
    try { localStorage.removeItem(BG_KEY); } catch (_) { /* ignore */ }
    save(); apply(); refreshAuto(true);
  }

  /* custom background: downscale to <= 1920 px JPEG, stay below ~1.4 MB */
  const fileInp = document.createElement('input');
  fileInp.type = 'file'; fileInp.accept = 'image/*'; fileInp.hidden = true;
  $sp.append(fileInp);
  fileInp.addEventListener('change', () => {
    const f = fileInp.files && fileInp.files[0];
    fileInp.value = '';
    if (!f) { if (!bgData && cfg.bg === 'image') { cfg.bg = 'default'; save(); apply(); } return; }
    const url = URL.createObjectURL(f);
    const img = new Image();
    img.onload = () => {
      const k = Math.min(1, 1920 / Math.max(img.naturalWidth, img.naturalHeight));
      const cv = document.createElement('canvas');
      cv.width = Math.max(1, Math.round(img.naturalWidth * k)); cv.height = Math.max(1, Math.round(img.naturalHeight * k));
      cv.getContext('2d').drawImage(img, 0, 0, cv.width, cv.height);
      URL.revokeObjectURL(url);
      let q = 0.85; let data = cv.toDataURL('image/jpeg', q);
      while (data.length * 0.75 > 1.4e6 && q > 0.3) { q -= 0.1; data = cv.toDataURL('image/jpeg', q); }
      try { localStorage.setItem(BG_KEY, data); bgData = data; cfg.bg = 'image'; save(); }
      catch (_) { alert(t('sp.imgErr')); }
      apply();
    };
    img.onerror = () => { URL.revokeObjectURL(url); alert(t('sp.imgErr')); };
    img.src = url;
  });

  /* ---------- open / close ---------- */
  function openPanel() {
    refreshAuto(true);
    panel.hidden = false; renderPanel();
    requestAnimationFrame(() => panel.classList.add('open'));
    fab.classList.add('on');
  }
  function closePanel() {
    editing = null;
    panel.classList.remove('open'); fab.classList.remove('on');
    setTimeout(() => { if (!panel.classList.contains('open')) panel.hidden = true; }, 220);
  }
  fab.addEventListener('click', () => (panel.classList.contains('open') ? closePanel() : openPanel()));
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && panel.classList.contains('open')) closePanel(); });
  $sp.addEventListener('mousedown', (e) => {
    if (panel.classList.contains('open') && !panel.contains(e.target) && !fab.contains(e.target) && !e.target.closest('.stp-tile')) closePanel();
  });

  // navigating (page loads over the start page, internal pages, tab switch): close the panel
  const watchClose = () => { const tb = getTab(activeId); if (panel.classList.contains('open') && (!tb || tb.url || $viewport.classList.contains('internal'))) closePanel(); };
  new MutationObserver(() => { watchClose(); refreshIfShown(); }).observe($viewport, { attributes: true, attributeFilter: ['class'] });
  new MutationObserver(() => { watchClose(); refreshIfShown(); }).observe(document.getElementById('tabs'), { attributes: true, subtree: true, attributeFilter: ['class'] });
  new MutationObserver(() => refreshIfShown()).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  function refreshIfShown() {
    if (document.documentElement.classList.contains('locked')) return;
    const tb = getTab(activeId);
    if (tb && !tb.url) { refreshAuto(false); greet.textContent = greetingText(); }
  }

  function label() {
    fab.querySelector('span').textContent = t('sp.customize');
    fab.title = t('sp.customize');
  }
  document.addEventListener('popbro-lang-change', () => { label(); apply(); });
  setInterval(() => { greet.textContent = greetingText(); }, 60000);

  // for tests / the preview: window.popbroStart.set({...}), .open()
  window.popbroStart = { set(p) { Object.assign(cfg, p); save(); apply(); }, open: openPanel, close: closePanel, reset, config: () => cfg };

  label(); apply(); refreshAuto(true);
})();
