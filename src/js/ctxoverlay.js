// The overlay webview of the PopBro right-click menu (ctxmenu.html).
// The UI (js/ctxmenu.js) sends the menu as "ctxm-model"; this page draws it,
// reports its size (ctxmenu_place) and answers with ctxmenu_pick.
(() => {
  const TAURI = window.__TAURI__;
  const LABEL = (() => { try { return window.__TAURI_INTERNALS__.metadata.currentWebview.label; } catch { return ''; } })();
  const $cm = document.getElementById('cm');
  let open = false;
  let seq = 0;

  const invoke = (cmd, args) => (TAURI ? TAURI.core.invoke(cmd, args).catch((e) => console.warn(cmd, e)) : Promise.resolve());

  function pick(command = null, action = null) {
    if (!open) return;
    open = false;
    $cm.classList.remove('in');
    invoke('ctxmenu_pick', { command, action });
  }

  function place() {
    const r = $cm.getBoundingClientRect();
    return invoke('ctxmenu_place', { width: Math.ceil(r.width), height: Math.ceil($cm.scrollHeight + 0.5) });
  }

  function rows() { return [...$cm.querySelectorAll('.cm-row:not([disabled])')].filter((r) => r.offsetParent); }

  function setOn(row) {
    $cm.querySelectorAll('.cm-row.on').forEach((r) => r.classList.remove('on'));
    if (row) { row.classList.add('on'); row.scrollIntoView({ block: 'nearest' }); }
  }

  function build(items, box) {
    let lastSep = true;
    items.forEach((it) => {
      if (it.type === 'sep') {
        if (lastSep) return;
        const s = document.createElement('div');
        s.className = 'cm-sep';
        box.appendChild(s);
        lastSep = true;
        return;
      }
      if (it.type === 'head') {
        const h = document.createElement('div');
        h.className = 'cm-head';
        const b = document.createElement('b'); b.textContent = it.title || '';
        const s = document.createElement('span'); s.textContent = it.text || '';
        h.append(b, s);
        box.appendChild(h);
        lastSep = false;
        return;
      }
      const row = document.createElement('button');
      row.className = 'cm-row' + (it.style ? ' ' + it.style : '');
      row.setAttribute('role', 'menuitem');
      if (it.disabled) row.disabled = true;
      const ic = document.createElement('span');
      ic.className = 'ic';
      ic.innerHTML = it.icon ? popbroIcon(it.icon) : '';
      const lb = document.createElement('span');
      lb.className = 'lb';
      lb.textContent = it.label;
      row.append(ic, lb);
      if (it.checked) { const c = document.createElement('span'); c.className = 'check'; c.innerHTML = popbroIcon('check'); row.append(c); }
      if (it.shortcut) { const k = document.createElement('kbd'); k.textContent = it.shortcut; row.append(k); }
      box.appendChild(row);
      lastSep = false;
      if (it.type === 'group') {
        const chev = document.createElement('span');
        chev.className = 'chev';
        chev.innerHTML = popbroIcon('forward');
        row.append(chev);
        const sub = document.createElement('div');
        sub.className = 'cm-sub';
        sub.hidden = true;
        build(it.items || [], sub);
        box.appendChild(sub);
        row.addEventListener('click', () => {
          sub.hidden = !sub.hidden;
          row.classList.toggle('open', !sub.hidden);
          place();
        });
        return;
      }
      row.addEventListener('click', () => pick(it.command != null ? it.command : null, it.action != null ? it.action : null));
    });
    // no trailing separator
    if (box.lastElementChild && box.lastElementChild.classList.contains('cm-sep')) box.lastElementChild.remove();
  }

  async function show(model) {
    const my = ++seq;
    document.documentElement.dataset.theme = model.theme || 'pop-dark';
    document.documentElement.dir = model.dir || 'ltr';
    document.documentElement.lang = model.lang || 'en';
    $cm.classList.remove('in');
    $cm.replaceChildren();
    build(model.items || [], $cm);
    open = true;
    // not requestAnimationFrame: the overlay is hidden here and a hidden WebView2 never paints
    await new Promise((r) => setTimeout(r, 0));
    if (my !== seq) return;
    await place();
    $cm.classList.add('in');
    $cm.focus({ preventScroll: true });
  }

  if (TAURI) TAURI.event.listen('ctxm-model', (e) => show(e.payload || {}), { target: LABEL });

  // Click outside / app switch: the overlay loses focus.
  window.addEventListener('blur', () => setTimeout(() => { if (!document.hasFocus()) pick(); }, 0));
  document.addEventListener('contextmenu', (e) => e.preventDefault());
  document.addEventListener('mousemove', (e) => { const r = e.target.closest('.cm-row:not([disabled])'); if (r) setOn(r); });
  document.addEventListener('keydown', (e) => {
    const list = rows();
    const cur = list.indexOf($cm.querySelector('.cm-row.on'));
    if (e.key === 'Escape') { e.preventDefault(); pick(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); setOn(list[(cur + 1) % list.length]); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); setOn(list[(cur - 1 + list.length) % list.length]); }
    else if (e.key === 'Home') { e.preventDefault(); setOn(list[0]); }
    else if (e.key === 'End') { e.preventDefault(); setOn(list[list.length - 1]); }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); const r = $cm.querySelector('.cm-row.on'); if (r) r.click(); }
    else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
      const r = $cm.querySelector('.cm-row.on');
      if (r && r.querySelector('.chev')) { e.preventDefault(); r.click(); }
    }
  });

  // Browser preview (no Tauri): show a demo so the look can be checked.
  if (!TAURI && location.search.includes('demo')) {
    window.ctxmDemo = show;
  }
})();
