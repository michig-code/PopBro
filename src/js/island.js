// Dynamic Island extras: live activities (short notices with an action, e.g.
// "Tab closed · Reopen"), a loading bar for the active tab, media (a tab plays
// audio: equalizer, jump there, mute) and quick actions in the expanded island.
registerStrings('de', {
  'isl.copyLink': 'Link kopieren',
  'isl.copied': 'Link kopiert',
  'isl.reopen': 'Geschlossenen Tab öffnen',
  'isl.sleepAll': 'Hintergrund-Tabs schlafen legen',
  'isl.slept': '{n} Tabs schlafen jetzt',
  'isl.goTo': 'Hin',
  'isl.mute': 'Stumm',
  'isl.unmute': 'Ton an',
  'isl.playing': 'Spielt Audio',
  'isl.mutedTab': 'Stummgeschaltet',
  'pw.save': 'Passwort speichern?',
  'pw.update': 'Passwort aktualisieren?',
  'pw.yes': 'Speichern',
  'pw.yesUpdate': 'Aktualisieren',
  'pw.no': 'Nein',
  'pw.saved': 'Passwort gespeichert',
});
registerStrings('en', {
  'isl.copyLink': 'Copy link',
  'isl.copied': 'Link copied',
  'isl.reopen': 'Reopen closed tab',
  'isl.sleepAll': 'Put background tabs to sleep',
  'isl.slept': '{n} tabs are sleeping now',
  'isl.goTo': 'Go',
  'isl.mute': 'Mute',
  'isl.unmute': 'Unmute',
  'isl.playing': 'Playing audio',
  'isl.mutedTab': 'Muted',
  'pw.save': 'Save password?',
  'pw.update': 'Update password?',
  'pw.yes': 'Save',
  'pw.yesUpdate': 'Update',
  'pw.no': 'No',
  'pw.saved': 'Password saved',
});
Object.assign(POPBRO_ICONS, {
  volume: '<path d="M4.5 9.5h3l4.5-4v13l-4.5-4h-3z"/><path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11"/>',
  mute: '<path d="M4.5 9.5h3l4.5-4v13l-4.5-4h-3z"/><path d="M16 9.5l5 5M21 9.5l-5 5"/>',
  moon: '<path d="M19.5 14.5A7.5 7.5 0 1 1 9.5 4.5a6 6 0 0 0 10 10z"/>',
  gauge: '<path d="M4.5 16.5a8 8 0 1 1 15 0"/><path d="M12 13.5l4-4.5"/><circle cx="12" cy="14" r="1.2"/>',
  memory: '<rect x="4" y="7" width="16" height="10" rx="2"/><path d="M8 7v10M12 7v10M16 7v10M6 17v2.5M10 17v2.5M14 17v2.5M18 17v2.5"/>',
  film: '<rect x="4" y="5" width="16" height="14" rx="2.5"/><path d="M8 5v14M16 5v14M4 9.5h4M4 14.5h4M16 9.5h4M16 14.5h4"/>',
  leaf: '<path d="M5 19c0-8 5-13 14-14-1 9-6 14-14 14z"/><path d="M5 19l7-7"/>',
  check: '<path d="M5.5 12.5l4 4 9-9"/>',
});

const $island = document.getElementById('island');
const $ia = document.getElementById('island-activity');
let iaTimer = 0;
let iaAction = null;
let iaAlt = null;

/* A short notice that drops out of the island: { icon, text, sub, color, action: { label, run }, ms } */
function islandActivity(o) {
  if (!$ia || isLocked()) return;
  clearTimeout(iaTimer);
  const ico = $ia.querySelector('.ia-icon');
  ico.innerHTML = popbroIcon(o.icon || 'spark');
  $ia.style.setProperty('--ia', o.color || 'var(--accent)');
  $ia.querySelector('b').textContent = o.text || '';
  const sub = $ia.querySelector('small');
  sub.textContent = o.sub || '';
  sub.hidden = !o.sub;
  const btn = $ia.querySelector('.ia-action');
  iaAction = o.action ? o.action.run : null;
  btn.textContent = o.action ? o.action.label : '';
  btn.hidden = !o.action;
  const alt = $ia.querySelector('.ia-alt');
  if (iaAlt) { const f = iaAlt; iaAlt = null; f(); } // an unanswered older second choice counts as "no"
  iaAlt = o.alt ? o.alt.run : null;
  alt.textContent = o.alt ? o.alt.label : '';
  alt.hidden = !o.alt;
  $island.classList.remove('activity');
  $island.classList.toggle('ia-wide', !!o.alt);
  void $island.offsetWidth;
  $island.classList.add('activity');
  iaTimer = setTimeout(islandActivityEnd, o.ms || 2600);
}

function islandActivityEnd() {
  clearTimeout(iaTimer);
  $island.classList.remove('activity');
  iaAction = null;
  if (iaAlt) { const f = iaAlt; iaAlt = null; f(); }
}

$ia.querySelector('.ia-action:not(.ia-alt)').addEventListener('click', (e) => {
  e.stopPropagation();
  const run = iaAction;
  iaAlt = null;
  islandActivityEnd();
  if (run) run();
});
// hovering a notice keeps it open; leaving lets it fade shortly after
$island.addEventListener('mouseenter', () => { if ($island.classList.contains('activity')) clearTimeout(iaTimer); });
$island.addEventListener('mouseleave', () => { if ($island.classList.contains('activity')) iaTimer = setTimeout(islandActivityEnd, 1500); });

// the icon on the left (e.g. the X of "Tab closed") dismisses the notice
const $iaIcon = $ia.querySelector('.ia-icon');
$iaIcon.addEventListener('click', (e) => { e.stopPropagation(); islandActivityEnd(); });

$ia.querySelector('.ia-alt').addEventListener('click', (e) => {
  e.stopPropagation();
  iaAction = null;
  islandActivityEnd(); // runs the second choice
});

/* Save prompt after a login in a page (pwfill.rs): Save / No in the island. */
if (TAURI) onNative('pw-offer', ({ payload: { id, origin, username, update } }) => {
  const answer = (choice) => invoke('pw_offer_answer', { id, choice }).then(() => {
    if (choice === 'save') islandActivity({ icon: 'check', text: tr('pw.saved'), sub: hostOf(origin) });
  }).catch(() => {});
  islandActivity({
    icon: 'key', text: tr(update ? 'pw.update' : 'pw.save'),
    sub: [username, hostOf(origin)].filter(Boolean).join(' · '),
    action: { label: tr(update ? 'pw.yesUpdate' : 'pw.yes'), run: () => answer('save') },
    alt: { label: tr('pw.no'), run: () => answer('no') },
    ms: 15000,
  });
});

/* ---------- Loading bar + media (called on every renderTabs via syncIsland) ---------- */
function syncIsland() {
  const t = getTab(activeId);
  $island.classList.toggle('loading', !!(t && t.loading && t.url));
  const playing = tabs.filter((x) => x.audible || x.muted);
  const media = playing.find((x) => x.audible && !x.muted) || playing[0];
  const eq = document.getElementById('island-eq');
  eq.hidden = !playing.some((x) => x.audible && !x.muted);
  const box = document.getElementById('island-media');
  box.hidden = !media;
  $island.classList.toggle('has-media', !!media);
  if (media) {
    box.dataset.id = media.id;
    document.getElementById('im-title').textContent = media.title || hostOf(media.url);
    document.getElementById('im-host').textContent = `${hostOf(media.url)} · ${tr(media.muted ? 'isl.mutedTab' : 'isl.playing')}`;
    const mute = document.getElementById('im-mute');
    mute.querySelector('[data-icon]').innerHTML = popbroIcon(media.muted ? 'volume' : 'mute');
    document.getElementById('im-mute-text').textContent = tr(media.muted ? 'isl.unmute' : 'isl.mute');
    box.classList.toggle('muted', !!media.muted);
  }
}

function tabSetMuted(id, muted) {
  const t = getTab(id);
  if (!t) return;
  t.muted = muted;
  invoke('tab_set_muted', { id, muted });
  renderTabs();
}

document.getElementById('im-mute').addEventListener('click', (e) => {
  e.stopPropagation();
  const id = Number(document.getElementById('island-media').dataset.id);
  const t = getTab(id);
  if (t) tabSetMuted(id, !t.muted);
});
document.getElementById('im-go').addEventListener('click', (e) => {
  e.stopPropagation();
  const id = Number(document.getElementById('island-media').dataset.id);
  if (getTab(id)) activateTab(id);
});

/* ---------- Quick actions ---------- */
document.getElementById('ia-copy').addEventListener('click', async (e) => {
  e.stopPropagation();
  const t = getTab(activeId);
  if (!t || !t.url) return;
  try { await navigator.clipboard.writeText(t.url); } catch { /* ignore */ }
  $island.blur();
  islandActivity({ icon: 'check', text: tr('isl.copied'), sub: hostOf(t.url), color: 'var(--ok)' });
});
document.getElementById('ia-reopen').addEventListener('click', (e) => {
  e.stopPropagation();
  if (typeof tgReopen === 'function') tgReopen();
});
document.getElementById('ia-sleep').addEventListener('click', (e) => {
  e.stopPropagation();
  if (typeof perfSleepAll === 'function') perfSleepAll();
});

/* ---------- Audio events from the tab webviews ---------- */
if (TAURI) {
  onNative('tab-audio', ({ payload: { id, playing, muted } }) => {
    const t = getTab(id);
    if (!t) return;
    const started = playing && !t.audible;
    t.audible = playing;
    t.muted = muted;
    if (playing && t.sleeping) t.sleeping = false;
    renderTabs();
    if (started && id !== activeId && !muted) {
      islandActivity({ icon: 'volume', text: tr('isl.playing'), sub: t.title || hostOf(t.url), action: { label: tr('isl.mute'), run: () => tabSetMuted(id, true) }, ms: 3500 });
    }
  });
}

/* The expanded island reaches down over the page, but native page views are
   drawn above the UI. So the page gets a hole of the island's FINAL size first
   (incl. the spring overshoot) and only then the island grows ("grow"); while
   it shrinks the hole stays, so it never slips behind the page. */
(() => {
  let t = 0;
  let seq = 0;
  const want = () => $island.matches(':hover') || $island.contains(document.activeElement);
  const set = async (on) => {
    clearTimeout(t);
    const my = ++seq;
    if (on) {
      if ($island.classList.contains('grow')) return;
      t = setTimeout(async () => {
        $island.classList.add('open'); // watchPicker() cuts the hole
        await Promise.resolve();
        try { await (window.pbHolesSent || Promise.resolve()); } catch { /* grow anyway */ }
        await new Promise((r) => requestAnimationFrame(r));
        if (my !== seq) return;
        const r = $island.getBoundingClientRect();
        const act = $island.classList.contains('activity');
        window.pbIslandAnim = { t: performance.now(), w0: r.width, h0: r.height,
          w1: act ? ($island.classList.contains('ia-wide') ? 360 : 256) : 620, h1: act ? 72 : ($island.classList.contains('has-media') ? 234 : 186) };
        $island.classList.add('grow');
        if (typeof islandHoleLoop === 'function') islandHoleLoop();
      }, 60);
    } else if (!want()) {
      $island.classList.remove('grow');
      if (typeof islandHoleLoop === 'function') islandHoleLoop();
      t = setTimeout(() => { if (my === seq) $island.classList.remove('open'); }, 470);
    }
  };
  $island.addEventListener('mouseenter', () => set(true));
  // A mouse click leaves focus on the island, which kept it open for good (and a click
  // on the native page view never blurs the UI). Drop mouse focus when the pointer
  // leaves or the window loses focus; keyboard focus (:focus-visible) still holds it.
  const dropMouseFocus = () => {
    const a = document.activeElement;
    if (a && $island.contains(a) && !a.matches(':focus-visible')) a.blur();
  };
  $island.addEventListener('mouseleave', () => { dropMouseFocus(); set(false); });
  window.addEventListener('blur', () => { $island.blur(); document.activeElement && $island.contains(document.activeElement) && document.activeElement.blur(); set(false); });
  $island.addEventListener('focusin', () => set(true));
  $island.addEventListener('focusout', () => setTimeout(() => set(false), 0));
})();

/* Compact island: as wide as its content (site, badge, icons), animated;
   the tab bar keeps a matching gap around it. */
(() => {
  const compact = $island.querySelector('.island-compact');
  const topbar = document.querySelector('.topbar');
  let last = 0;
  const fit = () => {
    let w = 0;
    [...compact.children].forEach((c) => {
      if (c.hidden || getComputedStyle(c).display === 'none') return;
      w += c.classList.contains('island-text') ? Math.min(c.scrollWidth, 260) : c.getBoundingClientRect().width;
      w += 8; // gap
    });
    w = Math.round(Math.min(440, Math.max(150, w - 8 + 36)));
    if (Math.abs(w - last) < 2) return;
    last = w;
    $island.style.setProperty('--isl-w', `${w}px`);
    topbar.style.setProperty('--island-hole', `${w + 16}px`);
    if (typeof tabsLayout === 'function') tabsLayout();
  };
  const soon = () => requestAnimationFrame(fit);
  new MutationObserver(soon).observe(compact, { childList: true, characterData: true, subtree: true, attributes: true, attributeFilter: ['hidden', 'class'] });
  document.addEventListener('popbro-lang-change', soon);
  if (document.fonts) document.fonts.ready.then(soon);
  soon();
})();
