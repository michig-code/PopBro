// Performance limiter: sleeping background tabs, RAM limit (unloads the
// longest-unused background tabs), CPU cap per page process, frame-rate cap
// for pages and an eco mode for PopBro's own glass effects. Live RAM / CPU
// numbers show in the island tile and the "Leistung" panel.
registerStrings('de', {
  'perf.title': 'Leistung',
  'perf.tile': 'Leistung',
  'perf.ram': 'Arbeitsspeicher',
  'perf.cpu': 'Prozessor',
  'perf.sleep': 'Tabs schlafen legen',
  'perf.sleepSub': 'Nicht benutzte Hintergrund-Tabs ruhen und sparen Strom',
  'perf.ramLimit': 'RAM-Grenze',
  'perf.ramLimitSub': 'Darüber werden die ältesten Hintergrund-Tabs entladen',
  'perf.cpuLimit': 'CPU-Grenze pro Seite',
  'perf.cpuLimitSub': 'Eine Seite darf höchstens so viel Prozessor nutzen',
  'perf.fps': 'Bildrate von Seiten',
  'perf.fpsSub': 'Drosselt Animationen und Spiele',
  'perf.eco': 'Sparmodus für PopBro',
  'perf.ecoSub': 'Weniger Glas-Effekte und Animationen',
  'perf.off': 'Aus',
  'perf.min': '{n} Min',
  'perf.gb': '{n} GB',
  'perf.sleeping': '{n} schlafen',
  'perf.capped': 'CPU-Grenze aktiv für {n} Seiten',
  'perf.unloaded': 'Tab entladen, um RAM zu sparen',
  'perf.limitHit': 'RAM-Grenze erreicht',
});
registerStrings('en', {
  'perf.title': 'Performance',
  'perf.tile': 'Performance',
  'perf.ram': 'Memory',
  'perf.cpu': 'Processor',
  'perf.sleep': 'Put tabs to sleep',
  'perf.sleepSub': 'Unused background tabs rest and save power',
  'perf.ramLimit': 'RAM limit',
  'perf.ramLimitSub': 'Above it the oldest background tabs are unloaded',
  'perf.cpuLimit': 'CPU limit per page',
  'perf.cpuLimitSub': 'A page may use at most this much processor',
  'perf.fps': 'Page frame rate',
  'perf.fpsSub': 'Throttles animations and games',
  'perf.eco': 'Eco mode for PopBro',
  'perf.ecoSub': 'Fewer glass effects and animations',
  'perf.off': 'Off',
  'perf.min': '{n} min',
  'perf.gb': '{n} GB',
  'perf.sleeping': '{n} sleeping',
  'perf.capped': 'CPU limit active for {n} pages',
  'perf.unloaded': 'Tab unloaded to save RAM',
  'perf.limitHit': 'RAM limit reached',
});

const PERF_DEFAULTS = { sleep_min: 30, ram_mb: 0, cpu: 0, fps: 0, eco: false };
const PERF_CHOICES = {
  sleep_min: [0, 5, 15, 30, 60],
  ram_mb: [0, 1024, 2048, 4096, 8192],
  cpu: [0, 25, 50, 75],
  fps: [0, 60, 30],
};
const perfLastActive = new Map(); // tab id -> ms
const perfCpuHist = [];
let perfStatsLast = null;
let perfTimer = 0;

const perfCfg = () => ({ ...PERF_DEFAULTS, ...((typeof pbPrefs !== 'undefined' && pbPrefs.perf) || {}) });

function perfLabel(key, v) {
  if (!v) return tr('perf.off');
  if (key === 'sleep_min') return tr('perf.min', { n: v });
  if (key === 'ram_mb') return tr('perf.gb', { n: v / 1024 });
  if (key === 'cpu') return `${v} %`;
  return `${v} FPS`;
}

async function perfSave(patch) {
  const next = { ...perfCfg(), ...patch };
  if (typeof pbPrefs !== 'undefined') pbPrefs.perf = next;
  perfApply();
  perfRenderPanel();
  try {
    const p = await call('settings_set', { patch: { perf: next } });
    if (p && typeof pbPrefs !== 'undefined') pbPrefs = p;
  } catch (e) { console.warn('perf save', e); }
}

/* Push the limits to the native side and the eco class to the UI. */
function perfApply() {
  if (IS_PRIVATE) return;
  const c = perfCfg();
  document.documentElement.classList.toggle('eco', !!c.eco);
  invoke('perf_set_limits', { cpu: c.cpu || 0, fps: c.fps || 0 });
}

/* ---------- Sleeping / unloading ---------- */
function perfVisibleIds() {
  const ids = new Set([activeId]);
  if (typeof split !== 'undefined' && split && split.active) { ids.add(split.a); ids.add(split.b); }
  return ids;
}

function perfCanRest(t, visible) {
  return t.url && !isInternalUrl(t.url) && !visible.has(t.id) && !t.audible && !t.loading && !t.discarded;
}

function perfSleep(t) {
  if (t.sleeping) return false;
  t.sleeping = true;
  invoke('tab_sleep', { id: t.id });
  return true;
}

function perfSleepAll() {
  const visible = perfVisibleIds();
  let n = 0;
  tabs.forEach((t) => { if (perfCanRest(t, visible) && perfSleep(t)) n++; });
  renderTabs();
  if (typeof islandActivity === 'function') islandActivity({ icon: 'moon', text: tr('isl.slept', { n }), color: 'var(--accent-2)' });
}

function perfUnload(t) {
  t.discarded = true;
  t.sleeping = false;
  invoke('tab_close', { id: t.id });
}

/* Called from activateTab(): wake or reload the tab that comes to the front. */
function perfOnActivate(id) {
  perfLastActive.set(id, Date.now());
  const t = getTab(id);
  if (!t) return;
  if (t.discarded) {
    t.discarded = false;
    t.loading = true;
    invoke('tab_create', { id: t.id, url: t.url });
  } else if (t.sleeping) {
    t.sleeping = false;
    invoke('tab_wake', { id: t.id });
  }
  if (typeof split !== 'undefined' && split && split.active) {
    [split.a, split.b].forEach((x) => { const p = getTab(x); if (p && p.sleeping) { p.sleeping = false; invoke('tab_wake', { id: x }); } });
  }
}

function perfTick() {
  if (isLocked() || IS_PRIVATE) return;
  const c = perfCfg();
  const now = Date.now();
  const visible = perfVisibleIds();
  let changed = false;
  if (c.sleep_min > 0) {
    tabs.forEach((t) => {
      if (!perfLastActive.has(t.id)) perfLastActive.set(t.id, now);
      if (perfCanRest(t, visible) && now - perfLastActive.get(t.id) > c.sleep_min * 60_000) changed = perfSleep(t) || changed;
    });
  }
  if (changed) renderTabs();
}

/* RAM limit: unload the longest-unused background tab (one per check). */
function perfEnforceRam(stats) {
  const c = perfCfg();
  if (!c.ram_mb || !stats || stats.ram_mb <= c.ram_mb) return;
  const visible = perfVisibleIds();
  const victim = tabs.filter((t) => perfCanRest(t, visible))
    .sort((a, b) => (perfLastActive.get(a.id) || 0) - (perfLastActive.get(b.id) || 0))[0];
  if (!victim) return;
  perfUnload(victim);
  renderTabs();
  if (typeof islandActivity === 'function') islandActivity({ icon: 'memory', text: tr('perf.unloaded'), sub: victim.title || hostOf(victim.url), color: 'var(--accent-2)' });
}

/* ---------- Live numbers ---------- */
async function perfPoll() {
  clearTimeout(perfTimer);
  const panelOpen = !document.getElementById('perf-pop').hidden;
  const islandOpen = document.getElementById('island').matches(':hover, :focus-visible');
  if (!isLocked() && !IS_PRIVATE) {
    let s = null;
    if (TAURI) { try { s = await call('perf_stats'); } catch { s = null; } }
    else {
      const prev = perfStatsLast || { ram_mb: 820, cpu: 6 };
      s = { ram_mb: Math.max(300, Math.round(prev.ram_mb + (Math.random() - 0.45) * 40)), cpu: Math.max(0, Math.min(100, +(prev.cpu + (Math.random() - 0.5) * 6).toFixed(1))), processes: 9, capped: 0 };
    }
    if (s) {
      perfStatsLast = s;
      perfCpuHist.push(s.cpu);
      if (perfCpuHist.length > 30) perfCpuHist.shift();
      perfRenderLive();
      perfEnforceRam(s);
    }
  }
  perfTimer = setTimeout(perfPoll, panelOpen || islandOpen ? 2000 : 8000);
}

function perfRenderLive() {
  const s = perfStatsLast;
  if (!s) return;
  const sleeping = tabs.filter((t) => t.sleeping || t.discarded).length;
  const ram = s.ram_mb >= 1024 ? `${(s.ram_mb / 1024).toFixed(1)} GB` : `${s.ram_mb} MB`;
  document.getElementById('tile-perf-ram').textContent = ram;
  document.getElementById('tile-perf-sub').textContent = sleeping ? tr('perf.sleeping', { n: sleeping }) : `CPU ${Math.round(s.cpu)} %`;
  document.getElementById('perf-ram').textContent = ram;
  document.getElementById('perf-cpu').textContent = `${s.cpu.toFixed(1)} %`;
  const c = perfCfg();
  const max = c.ram_mb || Math.max(4096, s.ram_mb * 1.3);
  const bar = document.getElementById('perf-ram-bar');
  bar.style.width = `${Math.min(100, (s.ram_mb / max) * 100)}%`;
  bar.classList.toggle('hot', !!c.ram_mb && s.ram_mb > c.ram_mb * 0.9);
  const pts = perfCpuHist.map((v, i) => `${(i / 29) * 100},${24 - Math.min(24, (v / 100) * 24 * 1.6)}`).join(' ');
  document.getElementById('perf-cpu-line').setAttribute('points', pts);
  const note = [];
  if (sleeping) note.push(tr('perf.sleeping', { n: sleeping }));
  if (s.capped) note.push(tr('perf.capped', { n: s.capped }));
  document.getElementById('perf-note').textContent = note.join(' · ');
}

/* ---------- Panel ---------- */
function perfRenderPanel() {
  const pop = document.getElementById('perf-pop');
  const c = perfCfg();
  pop.querySelectorAll('.perf-seg').forEach((seg) => {
    const key = seg.dataset.perf;
    seg.innerHTML = '';
    PERF_CHOICES[key].forEach((v) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.textContent = perfLabel(key, v);
      b.classList.toggle('on', (c[key] || 0) === v);
      b.onclick = (e) => { e.stopPropagation(); perfSave({ [key]: v }); };
      seg.appendChild(b);
    });
  });
  document.getElementById('perf-eco').checked = !!c.eco;
}

function perfOpen(anchor) {
  const pop = document.getElementById('perf-pop');
  if (typeof closeMenu === 'function') closeMenu();
  perfRenderPanel();
  perfRenderLive();
  pop.hidden = false;
  placePopover(pop, anchor || document.getElementById('btn-menu'));
  if (anchor && anchor.closest('#island')) {
    const r = document.getElementById('island').getBoundingClientRect();
    pop.style.left = `${Math.round(r.left + r.width / 2 - pop.offsetWidth / 2)}px`;
    pop.style.right = 'auto';
    pop.style.top = '52px';
    document.getElementById('island').blur();
  }
  perfPoll();
}

function perfClose() {
  const pop = document.getElementById('perf-pop');
  if (!pop.hidden) pop.hidden = true;
}

function setupPerf() {
  const pop = document.getElementById('perf-pop');
  document.getElementById('perf-eco').addEventListener('change', (e) => perfSave({ eco: e.target.checked }));
  document.getElementById('perf-sleep-now').onclick = () => { perfClose(); perfSleepAll(); };
  document.getElementById('tile-perf').addEventListener('click', (e) => { e.stopPropagation(); perfOpen(e.currentTarget); });
  const menuBtn = document.getElementById('menu-perf');
  if (menuBtn) menuBtn.addEventListener('click', () => perfOpen(document.getElementById('btn-menu')));
  document.addEventListener('pointerdown', (e) => {
    if (!pop.hidden && !pop.contains(e.target) && !e.target.closest('#tile-perf, #menu-perf')) perfClose();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') perfClose(); });
  document.getElementById('island').addEventListener('mouseenter', () => perfPoll());
  document.addEventListener('popbro-lang-change', () => { perfRenderPanel(); perfRenderLive(); });
  // limits from the vault once it is unlocked (prefs load after unlock)
  let wasLocked = isLocked();
  new MutationObserver(() => {
    const locked = isLocked();
    if (wasLocked && !locked) setTimeout(perfApply, 1500);
    wasLocked = locked;
  })
    .observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  setInterval(perfTick, 20_000);
  perfPoll();
}

setupPerf();
// strings and icons registered by tabs.js / island.js / perf.js came after the first pass
applyI18n(document.getElementById('island'));
applyI18n(document.getElementById('tg-pop'));
applyI18n(document.getElementById('perf-pop'));
applyI18n(document.getElementById('menu'));
['group', 'ungroup', 'undo', 'volume', 'mute', 'moon', 'gauge', 'memory', 'film', 'leaf', 'check'].forEach((n) => {
  document.querySelectorAll(`[data-icon="${n}"]`).forEach((el) => { el.innerHTML = popbroIcon(n); });
});
