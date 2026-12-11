// Registered themes. `swatch` is the preview shown in the theme picker; the
// visible name comes from the language files (key "theme.<id>").
const POPBRO_THEMES = [
  { id: 'pop-dark', name: 'Pop Dark', swatch: 'linear-gradient(135deg,#2a2e35,#48b9c7 60%,#faa41a)' },
  { id: 'pop-light', name: 'Pop Light', swatch: 'linear-gradient(135deg,#ffffff,#2b8a99 60%,#e08b00)' },
  { id: 'aurora', name: 'Aurora', swatch: 'linear-gradient(135deg,#0a0f2c,#a78bfa 55%,#22d3ee)' },
  { id: 'sunset', name: 'Sunset', swatch: 'linear-gradient(135deg,#4a1942,#fb7185 60%,#fbbf24)' },
  { id: 'frost', name: 'Frost', swatch: 'linear-gradient(135deg,#0c2340,#60a5fa 60%,#e0f2fe)' },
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
