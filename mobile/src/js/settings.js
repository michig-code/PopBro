// Settings sheet: language, search engine, privacy, PIN, AI provider/key.

const AI_PROVIDERS = [
  ['anthropic', 'Claude (Anthropic)'],
  ['openai', 'OpenAI'],
  ['gemini', 'Google Gemini'],
  ['ollama', 'Ollama'],
  ['compatible', 'OpenAI-kompatibel'],
];

function fillSelect(sel, opts, value) {
  sel.innerHTML = opts.map(([v, label]) => `<option value="${esc(v)}" ${String(v) === String(value) ? 'selected' : ''}>${esc(label)}</option>`).join('');
}

async function renderSettings() {
  fillSelect($('#set-lang'), POPBRO_LANGS.map((l) => [l.code, l.name]), currentLang());
  fillSelect($('#set-engine'), Object.entries(ENGINES).map(([k, e]) => [k, e.name]), S.prefs.engine);
  fillSelect($('#set-autolock'), [0, 1, 5, 30, -1].map((m) => [m, tr('settings.autolock.' + m)]), S.prefs.autolock);
  $('#set-history').checked = S.prefs.history !== false;
  try {
    const info = await invoke('app_info');
    $('#set-version').textContent = tr('settings.version', { v: info.version });
  } catch {}
  try {
    ai.cfg = await invoke('ai_get_config');
  } catch {}
  renderAiSettings();
}
window.renderSettings = renderSettings;

function renderAiSettings() {
  const c = ai.cfg;
  if (!c) return;
  fillSelect($('#set-ai-provider'), AI_PROVIDERS, c.provider);
  $('#set-ai-model').value = (c.models && c.models[c.provider]) || '';
  const k = c.keys && c.keys[c.provider];
  $('#set-ai-keystate').textContent = k && k.set ? tr('settings.aiKeySet', { last4: k.last4 || '••••' }) : tr('settings.aiKeyNone');
  $('#set-ai-del').hidden = !(k && k.set);
  $('#set-ai-key').value = '';
}

$('#set-lang').addEventListener('change', (e) => {
  setLang(e.target.value);
  renderSettings();
});
$('#set-engine').addEventListener('change', (e) => {
  S.prefs.engine = e.target.value;
  savePrefs();
});
$('#set-autolock').addEventListener('change', (e) => {
  S.prefs.autolock = Number(e.target.value);
  savePrefs();
});
$('#set-history').addEventListener('change', (e) => {
  S.prefs.history = e.target.checked;
  savePrefs();
  invoke('prefs_set', { prefs: S.prefs }).catch(() => {});
});
$('#set-pin').addEventListener('click', () => changePin());
$('#set-clear').addEventListener('click', async () => {
  await invoke('clear_browsing_data').catch(() => {});
  toast(tr('settings.cleared'));
});
$('#set-ai-provider').addEventListener('change', async (e) => {
  await invoke('ai_set_config', { patch: { provider: e.target.value } }).catch((err) => toast(String(err)));
  ai.cfg = await invoke('ai_get_config').catch(() => ai.cfg);
  renderAiSettings();
});
$('#set-ai-model').addEventListener('change', async (e) => {
  const p = ai.cfg.provider;
  await invoke('ai_set_config', { patch: { models: { [p]: e.target.value } } }).catch((err) => toast(String(err)));
});
$('#set-ai-save').addEventListener('click', async () => {
  const key = $('#set-ai-key').value.trim();
  if (!key) return;
  try {
    await invoke('ai_set_key', { provider: ai.cfg.provider, key });
    ai.cfg = await invoke('ai_get_config');
    renderAiSettings();
  } catch (err) {
    toast(String(err));
  }
});
$('#set-ai-del').addEventListener('click', async () => {
  await invoke('ai_clear_key', { provider: ai.cfg.provider }).catch(() => {});
  ai.cfg = await invoke('ai_get_config').catch(() => ai.cfg);
  renderAiSettings();
});
