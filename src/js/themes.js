// Registered themes. `swatch` is the preview shown in the theme picker; the
// visible name comes from the language files (key "theme.<id>").
const POPBRO_THEMES = [
  { id: 'pop-dark', name: 'Pop Dark', swatch: 'linear-gradient(135deg,#2a2e35,#48b9c7 60%,#faa41a)' },
  { id: 'pop-light', name: 'Pop Light', swatch: 'linear-gradient(135deg,#ffffff,#2b8a99 60%,#e08b00)' },
  { id: 'aurora', name: 'Aurora', swatch: 'linear-gradient(135deg,#0a0f2c,#a78bfa 55%,#22d3ee)' },
  { id: 'sunset', name: 'Sunset', swatch: 'linear-gradient(135deg,#4a1942,#fb7185 60%,#fbbf24)' },
  { id: 'frost', name: 'Frost', swatch: 'linear-gradient(135deg,#0c2340,#60a5fa 60%,#e0f2fe)' },
  { id: 'forest', name: 'Forest', swatch: 'linear-gradient(135deg,#06150e,#34d399 60%,#a3e635)' },
  { id: 'ocean', name: 'Ocean', swatch: 'linear-gradient(135deg,#021a2e,#38bdf8 60%,#2dd4bf)' },
  { id: 'rose', name: 'Rose', swatch: 'linear-gradient(135deg,#2a0a1c,#f472b6 60%,#fda4af)' },
  { id: 'mocha', name: 'Mocha', swatch: 'linear-gradient(135deg,#1f1510,#d6a77a 60%,#e9c89b)' },
  { id: 'midnight', name: 'Midnight (OLED)', swatch: 'linear-gradient(135deg,#000,#1a1a24 50%,#8ab4ff)' },
  { id: 'graphite', name: 'Graphite', swatch: 'linear-gradient(135deg,#17181a,#5a5d63 60%,#d0d3d8)' },
  { id: 'lavender', name: 'Lavender', swatch: 'linear-gradient(135deg,#ffffff,#b9a4ff 60%,#ff9ccb)' },
  { id: 'mint', name: 'Mint', swatch: 'linear-gradient(135deg,#ffffff,#6fd9a8 60%,#e6c14d)' },
];

const THEME_KEY = 'popbro.theme';

function themeName(theme) {
  const key = `theme.${theme.id}`;
  const s = typeof t === 'function' ? t(key) : key;
  return s === key ? theme.name : s;
}

function applyTheme(id) {
  if (!POPBRO_THEMES.some((t) => t.id === id)) id = POPBRO_THEMES[0].id;
  document.documentElement.dataset.theme = id;
  localStorage.setItem(THEME_KEY, id);
  document.querySelectorAll('.theme-option').forEach((el) => {
    el.classList.toggle('selected', el.dataset.theme === id);
  });
}

/* (Re)build the theme chips inside the ☰ menu (#theme-picker). Safe to call
   again after a language change. */
function buildThemePicker() {
  const picker = document.getElementById('theme-picker');
  picker.innerHTML = POPBRO_THEMES.map(
    (th) => `<button class="theme-option" data-theme="${th.id}" title="${themeName(th)}">
      <span class="theme-swatch" style="background:${th.swatch}"></span><span class="theme-name">${themeName(th)}</span></button>`
  ).join('');
  if (!picker.dataset.wired) {
    picker.dataset.wired = '1';
    picker.addEventListener('click', (e) => {
      const opt = e.target.closest('.theme-option');
      if (opt) applyTheme(opt.dataset.theme);
    });
  }
  applyTheme(localStorage.getItem(THEME_KEY) || POPBRO_THEMES[0].id);
}

/* ---- UI customization: personal overrides on top of the chosen theme ---- */
const CUSTOM_KEY = 'popbro.uiCustom';
const CUSTOM_DEFAULTS = { accent: '', round: 100, blur: 100, anim: true };

function getCustom() {
  try { return { ...CUSTOM_DEFAULTS, ...JSON.parse(localStorage.getItem(CUSTOM_KEY) || '{}') }; } catch { return { ...CUSTOM_DEFAULTS }; }
}

function applyCustom() {
  const c = getCustom(), st = document.documentElement.style, root = document.documentElement;
  const base = { '--window-radius': 14, '--island-radius': 18, '--viewport-radius': 18 };
  for (const [k, v] of Object.entries(base)) st.setProperty(k, Math.round(v * c.round / 100) + 'px');
  st.setProperty('--glass-blur', Math.round(28 * c.blur / 100) + 'px');
  if (/^#[0-9a-f]{6}$/i.test(c.accent)) {
    const r = parseInt(c.accent.slice(1, 3), 16), g = parseInt(c.accent.slice(3, 5), 16), b = parseInt(c.accent.slice(5, 7), 16);
    st.setProperty('--accent', c.accent);
    st.setProperty('--accent-soft', `rgba(${r},${g},${b},0.35)`);
    st.setProperty('--accent-glow', `rgba(${r},${g},${b},0.3)`);
    st.setProperty('--on-accent', (r * 299 + g * 587 + b * 114) / 1000 > 150 ? '#101010' : '#ffffff');
  } else {
    ['--accent', '--accent-soft', '--accent-glow', '--on-accent'].forEach((p) => st.removeProperty(p));
  }
  root.classList.toggle('no-anim', !c.anim);
}

function setCustom(patch) {
  localStorage.setItem(CUSTOM_KEY, JSON.stringify({ ...getCustom(), ...patch }));
  applyCustom();
}

function resetCustom() { localStorage.removeItem(CUSTOM_KEY); applyCustom(); }

applyCustom();
