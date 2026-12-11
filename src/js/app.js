// PopBro UI logic (Phase 1: look + window controls + demo tabs).
const TAURI = window.__TAURI__;
if (!TAURI) document.documentElement.classList.add('preview');

/* ---------- Window controls (custom topbar) ---------- */
function setupWindowControls() {
  const maxIcon = document.querySelector('#win-max span');
  if (!TAURI) return;
  const win = TAURI.window.getCurrentWindow();
  const syncMax = async () => {
    const maxed = await win.isMaximized();
    maxIcon.dataset.icon = maxed ? 'restore' : 'max';
    maxIcon.innerHTML = popbroIcon(maxIcon.dataset.icon);
    document.documentElement.classList.toggle('maximized', maxed);
  };
  document.getElementById('win-min').onclick = () => win.minimize();
  document.getElementById('win-max').onclick = async () => { await win.toggleMaximize(); syncMax(); };
  document.getElementById('win-close').onclick = () => win.close();
  win.onResized(syncMax);
  syncMax();
}

/* ---------- Tabs (demo; real web views arrive in Phase 2) ---------- */
let tabs = [];
let activeId = null;
let nextId = 1;

function hostOf(url) {
  try { return new URL(url).host; } catch { return ''; }
}

function renderTabs() {
  const box = document.getElementById('tabs');
  const existing = new Map([...box.children].map((el) => [Number(el.dataset.id), el]));
  tabs.forEach((t) => {
    let el = existing.get(t.id);
    if (!el) {
      el = document.createElement('div');
      el.className = 'tab';
      el.dataset.id = t.id;
      el.innerHTML = `<span class="favicon" data-icon="globe"></span><span class="title"></span>
        <button class="tab-close" title="Tab schließen"><span data-icon="close"></span></button>`;
      hydrateIcons(el);
      el.addEventListener('click', (e) => {
        if (e.target.closest('.tab-close')) closeTab(t.id);
        else activateTab(t.id);
      });
      el.addEventListener('auxclick', (e) => { if (e.button === 1) closeTab(t.id); });
      box.appendChild(el);
    }
    el.querySelector('.title').textContent = t.title;
    el.classList.toggle('active', t.id === activeId);
    existing.delete(t.id);
  });
  existing.forEach((el) => {
    el.classList.add('closing');
    el.addEventListener('animationend', () => el.remove(), { once: true });
  });
  document.getElementById('tile-tabs').textContent = tabs.length;
}

function newTab(url = '', title = 'Neuer Tab') {
  const tab = { id: nextId++, url, title };
  tabs.push(tab);
  activateTab(tab.id);
}

function activateTab(id) {
  activeId = id;
  const tab = tabs.find((t) => t.id === id);
  document.getElementById('url').value = tab.url;
  document.getElementById('island-host').textContent = hostOf(tab.url) || 'Neuer Tab';
  renderTabs();
}

function closeTab(id) {
  const i = tabs.findIndex((t) => t.id === id);
  if (i < 0) return;
  tabs.splice(i, 1);
  if (!tabs.length) return newTab();
  if (activeId === id) activateTab(tabs[Math.min(i, tabs.length - 1)].id);
  else renderTabs();
}

/* ---------- Clocks ---------- */
function tick() {
  const now = new Date();
  const time = now.toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
  document.getElementById('start-clock').textContent = time;
  document.getElementById('island-clock').textContent =
    `${time} · PopBro schützt deine Privatsphäre`;
  document.getElementById('start-date').textContent = now.toLocaleDateString('de-DE', {
    weekday: 'long', day: 'numeric', month: 'long',
  });
}

/* ---------- Boot ---------- */
hydrateIcons();
buildThemePicker();
setupWindowControls();
document.getElementById('btn-newtab').onclick = () => newTab();
document.addEventListener('keydown', (e) => {
  if (e.ctrlKey && e.key === 't') { e.preventDefault(); newTab(); }
  if (e.ctrlKey && e.key === 'w') { e.preventDefault(); closeTab(activeId); }
  if (e.ctrlKey && e.key === 'l') { e.preventDefault(); document.getElementById('url').select(); }
});
newTab();
newTab('https://pop.system76.com/', 'Pop!_OS by System76');
newTab('https://github.com/', 'GitHub');
activateTab(1);
tick();
setInterval(tick, 10_000);
