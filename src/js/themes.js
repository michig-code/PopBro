// Registered themes. `swatch` is the preview shown in the theme picker.
const POPBRO_THEMES = [
  { id: 'pop-dark', name: 'Pop Dark', swatch: 'linear-gradient(135deg,#2a2e35,#48b9c7 60%,#faa41a)' },
  { id: 'pop-light', name: 'Pop Light', swatch: 'linear-gradient(135deg,#ffffff,#2b8a99 60%,#e08b00)' },
  { id: 'aurora', name: 'Aurora', swatch: 'linear-gradient(135deg,#0a0f2c,#a78bfa 55%,#22d3ee)' },
  { id: 'sunset', name: 'Sunset', swatch: 'linear-gradient(135deg,#4a1942,#fb7185 60%,#fbbf24)' },
  { id: 'frost', name: 'Frost', swatch: 'linear-gradient(135deg,#0c2340,#60a5fa 60%,#e0f2fe)' },
];

const THEME_KEY = 'popbro.theme';

function applyTheme(id) {
  if (!POPBRO_THEMES.some((t) => t.id === id)) id = POPBRO_THEMES[0].id;
  document.documentElement.dataset.theme = id;
  localStorage.setItem(THEME_KEY, id);
  document.querySelectorAll('.theme-option').forEach((el) => {
    el.classList.toggle('selected', el.dataset.theme === id);
  });
}

function buildThemePicker() {
  const picker = document.getElementById('theme-picker');
  picker.innerHTML = POPBRO_THEMES.map(
    (t) => `<button class="theme-option" data-theme="${t.id}">
      <span class="theme-swatch" style="background:${t.swatch}"></span>${t.name}</button>`
  ).join('');
  picker.addEventListener('click', (e) => {
    const opt = e.target.closest('.theme-option');
    if (opt) applyTheme(opt.dataset.theme);
  });
  document.getElementById('theme-btn').addEventListener('click', (e) => {
    e.stopPropagation();
    picker.hidden = !picker.hidden;
  });
  document.addEventListener('click', (e) => {
    if (!picker.contains(e.target)) picker.hidden = true;
  });
  applyTheme(localStorage.getItem(THEME_KEY) || POPBRO_THEMES[0].id);
}
