// PopBro AI assistant: sidebar chat, page summary, address-bar questions.
// All provider traffic and API keys live in Rust (src-tauri/src/ai.rs); this
// file only talks to it through invoke() and the "ai-delta"/"ai-done" events.
// Depends on app.js globals: TAURI, tabs, activeId, getTab, hostOf, $url.

/* ---------- Strings (every visible text, keyed; translate by adding a language) ---------- */
const I18N_AI = {
  de: {
    'ai.title': 'KI-Assistent',
    'ai.sidebarToggle': 'KI-Assistent (Strg+Shift+A)',
    'ai.urlPlaceholder': 'Suchen, Adresse eingeben oder mit ? die KI fragen',
    'ai.islandSummary': 'Zusammenfassen',
    'ai.islandSummarySub': 'mit KI',
    'ai.chipTitle': 'Anbieter und Modell ändern',
    'ai.newChat': 'Neuer Chat',
    'ai.settings': 'KI-Einstellungen',
    'ai.close': 'Schließen',
    'ai.emptyTitle': 'Wie kann ich helfen?',
    'ai.emptySub': 'Frag mich zur aktuellen Seite oder zu allem anderen. Deine Schlüssel bleiben verschlüsselt auf diesem Gerät.',
    'ai.summarize': 'Seite zusammenfassen',
    'ai.summaryPrompt': 'Fasse diese Seite zusammen: erst ein kurzer Überblick in 2–3 Sätzen, dann die wichtigsten Punkte als Liste.',
    'ai.suggest1': 'Erkläre es mir einfach',
    'ai.suggest1Prompt': 'Erkläre den Inhalt dieser Seite in einfachen Worten.',
    'ai.suggest2': 'Wichtigste Fakten',
    'ai.suggest2Prompt': 'Welche Fakten, Zahlen und Namen sind auf dieser Seite am wichtigsten?',
    'ai.suggest3': 'Auf Englisch übersetzen',
    'ai.suggest3Prompt': 'Übersetze die Kernaussagen dieser Seite ins Englische.',
    'ai.inputPlaceholder': 'Frag etwas …',
    'ai.send': 'Senden',
    'ai.stop': 'Stopp',
    'ai.pageChip': 'Seite: {title}',
    'ai.pageUsed': 'Seite gelesen: {title}',
    'ai.pageUnread': 'Seiteninhalt konnte nicht gelesen werden',
    'ai.copy': 'Kopieren',
    'ai.copied': 'Kopiert',
    'ai.you': 'Du',
    'ai.stopped': 'Abgebrochen',
    'ai.errorPrefix': 'Fehler: {msg}',
    'ai.needKey': 'Für {provider} fehlt noch ein API-Schlüssel. Trage ihn unten ein, er wird nur verschlüsselt im Tresor gespeichert.',
    'ai.locked': 'Der Tresor ist gesperrt.',
    'ai.provider': 'Anbieter',
    'ai.providerCompatible': 'OpenAI-kompatibel (eigene URL)',
    'ai.model': 'Modell',
    'ai.baseUrl': 'Basis-URL',
    'ai.apiKey': 'API-Schlüssel',
    'ai.keyPlaceholder': 'Schlüssel einfügen …',
    'ai.keyNone': 'Kein Schlüssel gespeichert',
    'ai.keySet': 'Gespeichert',
    'ai.keyOptional': 'Optional bei lokalen Servern',
    'ai.keyHint': 'Wird nur verschlüsselt im Browser-Tresor gespeichert und nie an die Oberfläche zurückgegeben.',
    'ai.save': 'Speichern',
    'ai.remove': 'Entfernen',
    'ai.keySaved': 'Schlüssel gespeichert.',
    'ai.keyRemoved': 'Schlüssel entfernt.',
    'ai.includePage': 'Seiteninhalt automatisch mitsenden',
    'ai.includePageSub': 'Titel, Adresse und Text der aktiven Seite (bis ca. 15.000 Zeichen) gehen mit jeder Frage an den gewählten Anbieter.',
    'ai.done': 'Fertig',
    'ai.noKeyNeeded': 'Läuft lokal, kein Schlüssel nötig',
    'ai.modelSuggestions': 'Vorschläge',
  },
};
Object.keys(I18N_AI).forEach((lang) => registerStrings(lang, I18N_AI[lang]));

/* ---------- Provider names ---------- */
const AI_PROVIDERS = {
  anthropic: { name: 'Anthropic Claude', key: true, url: false },
  openai: { name: 'OpenAI', key: true, url: false },
  gemini: { name: 'Google Gemini', key: true, url: false },
  ollama: { name: 'Ollama', key: false, url: true },
  compatible: { name: 'OpenAI-kompatibel', key: 'optional', url: true },
};

/* ---------- Native bridge (preview: in-memory demo) ---------- */
const AI_DEMO = {
  cfg: {
    provider: 'anthropic',
    models: { anthropic: 'claude-sonnet-5-5', openai: 'gpt-5', gemini: 'gemini-2.5-flash', ollama: 'llama3.2', compatible: '' },
    base_urls: { anthropic: '', openai: '', gemini: '', ollama: 'http://localhost:11434', compatible: 'https://openrouter.ai/api/v1' },
    include_page: true,
    keys: { anthropic: { set: true, last4: 'x7Qa' }, openai: { set: false, last4: '' }, gemini: { set: false, last4: '' }, ollama: { set: false, last4: '' }, compatible: { set: false, last4: '' } },
    model_suggestions: { anthropic: ['claude-sonnet-5-5', 'claude-opus-5-5', 'claude-haiku-5-5'] },
    defaults: {
      anthropic: { model: 'claude-sonnet-5-5' }, openai: { model: 'gpt-5' }, gemini: { model: 'gemini-2.5-flash' },
      ollama: { model: 'llama3.2' }, compatible: { model: '' },
    },
  },
  timer: null,
};

function aiCall(cmd, args) {
  if (TAURI) return TAURI.core.invoke(cmd, args);
  const c = AI_DEMO.cfg;
  switch (cmd) {
    case 'ai_get_config': {
      const out = JSON.parse(JSON.stringify(c));
      out.base_url = c.base_urls[c.provider];
      return Promise.resolve(out);
    }
    case 'ai_set_config': {
      const p = args.patch;
      if (p.provider) c.provider = p.provider;
      Object.assign(c.models, p.models || {});
      Object.assign(c.base_urls, p.base_urls || {});
      if (typeof p.include_page === 'boolean') c.include_page = p.include_page;
      return Promise.resolve();
    }
    case 'ai_set_key': c.keys[args.provider] = { set: true, last4: args.key.slice(-4) }; return Promise.resolve();
    case 'ai_clear_key': c.keys[args.provider] = { set: false, last4: '' }; return Promise.resolve();
    case 'ai_chat': return demoChat(args);
    case 'ai_cancel': clearTimeout(AI_DEMO.timer); aiOnDone({ request_id: args.requestId, cancelled: true }); return Promise.resolve();
    default: return Promise.resolve();
  }
}

function demoChat({ requestId, includePage, tabId }) {
  const tab = getTab(tabId);
  const title = tab && tab.title;
  const page = includePage && tab && tab.url ? { title, url: tab.url, chars: 8421, truncated: false } : null;
  const answer = (page
    ? `Hier ist eine kurze Zusammenfassung von **${title}**:\n\nDie Seite erklärt ihr Thema verständlich und gibt einen schnellen Überblick für Einsteiger.\n\n**Wichtigste Punkte**\n\n- Das Wichtigste steht gleich am Anfang\n- Es gibt *drei* zentrale Abschnitte mit Beispielen\n- Am Ende folgen weiterführende Links\n\nBeispiel für einen Befehl:\n\n\`\`\`bash\ncurl -I https://example.com\n\`\`\`\n\nSoll ich einen Abschnitt genauer erklären?`
    : 'Gern! Hier ein kurzer Überblick:\n\n1. **Datenschutz** zuerst: Tracker werden blockiert\n2. Alle Daten bleiben *verschlüsselt* auf deinem Gerät\n3. Mit `?` in der Adressleiste fragst du mich direkt\n\nWomit möchtest du anfangen?');
  const chunks = answer.match(/[\s\S]{1,4}/g);
  let i = 0;
  const step = () => {
    if (i >= chunks.length) return aiOnDone({ request_id: requestId });
    aiOnDelta({ request_id: requestId, text: chunks[i++] });
    AI_DEMO.timer = setTimeout(step, 22);
  };
  AI_DEMO.timer = setTimeout(step, 450);
  return Promise.resolve({ page });
}

/* ---------- Safe markdown (DOM building only, never innerHTML of model output) ---------- */
function mdInline(parent, text) {
  const re = /(`[^`\n]+`|\*\*[^*\n]+\*\*|\*[^*\s][^*\n]*\*)/g;
  let last = 0;
  let m;
  while ((m = re.exec(text))) {
    if (m.index > last) parent.append(text.slice(last, m.index));
    const tok = m[0];
    let el;
    if (tok.startsWith('`')) { el = document.createElement('code'); el.textContent = tok.slice(1, -1); }
    else if (tok.startsWith('**')) { el = document.createElement('strong'); mdInline(el, tok.slice(2, -2)); }
    else { el = document.createElement('em'); mdInline(el, tok.slice(1, -1)); }
    parent.append(el);
    last = m.index + tok.length;
  }
  if (last < text.length) parent.append(text.slice(last));
}

function mdCodeBlock(lang, code) {
  const box = document.createElement('div');
  box.className = 'ai-code';
  const head = document.createElement('div');
  head.className = 'ai-code-head';
  const label = document.createElement('span');
  label.textContent = lang || 'code';
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'ai-code-copy';
  btn.innerHTML = popbroIcon('copy');
  btn.title = t('ai.copy');
  btn.addEventListener('click', () => {
    navigator.clipboard && navigator.clipboard.writeText(code).catch(() => {});
    btn.classList.add('ok');
    btn.title = t('ai.copied');
    setTimeout(() => { btn.classList.remove('ok'); btn.title = t('ai.copy'); }, 1200);
  });
  head.append(label, btn);
  const pre = document.createElement('pre');
  const c = document.createElement('code');
  c.textContent = code;
  pre.append(c);
  box.append(head, pre);
  return box;
}

function renderMarkdown(src) {
  const frag = document.createDocumentFragment();
  const lines = src.replace(/\r\n?/g, '\n').split('\n');
  let i = 0;
  let para = [];
  const flush = () => {
    if (!para.length) return;
    const p = document.createElement('p');
    mdInline(p, para.join('\n'));
    frag.append(p);
    para = [];
  };
  while (i < lines.length) {
    const line = lines[i];
    const fence = line.match(/^\s*```\s*([\w+#.-]*)/);
    if (fence) {
      flush();
      const body = [];
      i++;
      while (i < lines.length && !/^\s*```/.test(lines[i])) body.push(lines[i++]);
      i++; // closing fence (absent while streaming)
      frag.append(mdCodeBlock(fence[1], body.join('\n')));
      continue;
    }
    const li = line.match(/^\s*([-*•]|\d+[.)])\s+(.*)$/);
    if (li) {
      flush();
      const ordered = /\d/.test(li[1]);
      const list = document.createElement(ordered ? 'ol' : 'ul');
      while (i < lines.length) {
        const m = lines[i].match(/^\s*([-*•]|\d+[.)])\s+(.*)$/);
        if (!m || /\d/.test(m[1]) !== ordered) break;
        const item = document.createElement('li');
        mdInline(item, m[2]);
        list.append(item);
        i++;
      }
      frag.append(list);
      continue;
    }
    const h = line.match(/^#{1,6}\s+(.*)$/);
    if (h) {
      flush();
      const p = document.createElement('p');
      p.className = 'ai-h';
      mdInline(p, h[1]);
      frag.append(p);
      i++;
      continue;
    }
    if (!line.trim()) { flush(); i++; continue; }
    para.push(line);
    i++;
  }
  flush();
  return frag;
}

/* ---------- State ---------- */
const $stage = document.getElementById('stage');
const $aiPanel = document.getElementById('ai-panel');
const $aiList = document.getElementById('ai-list');
const $aiScroll = document.getElementById('ai-scroll');
const $aiInput = document.getElementById('ai-input');
const $aiSend = document.getElementById('ai-send');
let aiCfg = null;
let aiMessages = []; // {role, content}
let aiJob = null; // {id, bubble, body, text, raf}

const aiOpen = () => $stage.classList.contains('ai-open');
const aiProviderName = (p) => (AI_PROVIDERS[p] || {}).name || p;

function aiTabId() {
  const tab = getTab(activeId);
  return tab && tab.url && /^https?:/i.test(tab.url) ? tab.id : null;
}

/* ---------- Panel open/close ---------- */
async function aiLoadConfig() {
  try { aiCfg = await aiCall('ai_get_config'); } catch (err) { aiCfg = null; aiShowNotice(String(err)); }
  aiRenderChip();
  aiSyncContext();
  return aiCfg;
}

function aiSetOpen(open) {
  if (open === aiOpen()) return;
  $stage.classList.toggle('ai-open', open);
  $aiPanel.inert = !open;
  document.getElementById('btn-sidebar').classList.toggle('active', open);
  if (open) {
    aiLoadConfig().then(() => {
      if (aiCfg && !aiReady() && !aiMessages.length) aiShowSettings(true);
    });
    setTimeout(() => $aiInput.focus(), 380);
  }
}

function aiToggle() { aiSetOpen(!aiOpen()); }

/* Provider usable? (key present where required) */
function aiReady() {
  if (!aiCfg) return false;
  const meta = AI_PROVIDERS[aiCfg.provider];
  return meta.key !== true || aiCfg.keys[aiCfg.provider].set;
}

function aiRenderChip() {
  const el = document.getElementById('ai-chip-text');
  if (!aiCfg) { el.textContent = '…'; return; }
  const model = aiCfg.models[aiCfg.provider] || '';
  el.textContent = model ? `${aiProviderName(aiCfg.provider)} · ${model}` : aiProviderName(aiCfg.provider);
  document.getElementById('ai-chip').classList.toggle('warn', !aiReady());
}

/* Context chip: which page goes along with the next question */
function aiSyncContext() {
  const chip = document.getElementById('ai-ctx');
  if (!chip) return;
  const id = aiTabId();
  const tab = id && getTab(id);
  const show = !!tab && !!aiCfg && aiCfg.include_page;
  chip.hidden = !show;
  if (show) {
    const label = t('ai.pageChip', { title: tab.title || hostOf(tab.url) });
    document.getElementById('ai-ctx-text').textContent = label;
    chip.title = tab.url;
  }
  document.getElementById('ai-summarize').disabled = !id;
}

/* ---------- Chat rendering ---------- */
function aiScrollDown(force) {
  const near = $aiScroll.scrollHeight - $aiScroll.scrollTop - $aiScroll.clientHeight < 90;
  if (force || near) $aiScroll.scrollTop = $aiScroll.scrollHeight;
}

function aiUpdateEmpty() {
  document.getElementById('ai-empty').hidden = aiMessages.length > 0;
}

function aiAddBubble(role, text) {
  const wrap = document.createElement('div');
  wrap.className = `ai-msg ${role}`;
  if (role === 'assistant') {
    const av = document.createElement('span');
    av.className = 'ai-avatar';
    wrap.append(av);
  }
  const col = document.createElement('div');
  col.className = 'ai-col';
  const body = document.createElement('div');
  body.className = 'ai-body';
  if (role === 'user') body.textContent = text;
  col.append(body);
  wrap.append(col);
  $aiList.append(wrap);
  aiUpdateEmpty();
  aiScrollDown(true);
  return { wrap, col, body };
}

function aiFlush(job) {
  job.raf = 0;
  job.body.replaceChildren(renderMarkdown(job.text));
  aiScrollDown(false);
}

function aiSetBusy(busy) {
  $aiPanel.classList.toggle('busy', busy);
  $aiSend.classList.toggle('stop', busy);
  $aiSend.innerHTML = popbroIcon(busy ? 'stop' : 'send');
  $aiSend.title = t(busy ? 'ai.stop' : 'ai.send');
}

function aiOnDelta({ request_id: id, text }) {
  if (!aiJob || aiJob.id !== id) return;
  aiJob.text += text;
  if (!aiJob.raf) aiJob.raf = requestAnimationFrame(() => aiFlush(aiJob));
}

function aiOnDone({ request_id: id, error, cancelled }) {
  if (!aiJob || aiJob.id !== id) return;
  const job = aiJob;
  aiJob = null;
  cancelAnimationFrame(job.raf);
  aiFlush(job);
  job.wrap.classList.remove('streaming');
  if (job.text) aiMessages.push({ role: 'assistant', content: job.text });
  if (error) {
    const e = document.createElement('div');
    e.className = 'ai-error';
    e.textContent = t('ai.errorPrefix', { msg: error });
    job.col.append(e);
    if (!job.text) job.wrap.classList.add('failed');
    if (/Schlüssel|API|401|403/i.test(error)) aiShowSettings(false);
  } else if (cancelled) {
    const e = document.createElement('div');
    e.className = 'ai-error soft';
    e.textContent = t('ai.stopped');
    job.col.append(e);
  }
  aiSetBusy(false);
  aiScrollDown(true);
}

function aiAddPageNote(userBubble, page, wanted) {
  const note = document.createElement('div');
  note.className = 'ai-used' + (page ? '' : ' miss');
  note.innerHTML = popbroIcon('doc');
  const s = document.createElement('span');
  s.textContent = page ? t('ai.pageUsed', { title: page.title || hostOf(page.url) }) : t('ai.pageUnread');
  note.append(s);
  if (page || wanted) userBubble.col.append(note);
}

/* ---------- Sending ---------- */
async function aiAsk(text, { forcePage = false } = {}) {
  text = (text || '').trim();
  if (!text || aiJob) return;
  aiSetOpen(true);
  if (!aiCfg) await aiLoadConfig();
  if (!aiCfg) return;
  if (!aiReady()) {
    aiShowSettings(true);
    return;
  }
  showChatView();
  aiMessages.push({ role: 'user', content: text });
  const user = aiAddBubble('user', text);
  const bot = aiAddBubble('assistant', '');
  bot.wrap.classList.add('streaming');
  const id = `r${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`;
  aiJob = { id, text: '', ...bot, raf: 0 };
  aiSetBusy(true);
  const tabId = aiTabId();
  const wantPage = !!tabId && (aiCfg.include_page || forcePage);
  try {
    const r = await aiCall('ai_chat', {
      requestId: id,
      messages: aiMessages.slice(),
      includePage: wantPage,
      tabId,
    });
    if (wantPage) aiAddPageNote(user, r && r.page, true);
  } catch (err) {
    aiOnDone({ request_id: id, error: String(err) });
  }
}

function aiSummarize() {
  if (!aiTabId()) return;
  aiAsk(t('ai.summaryPrompt'), { forcePage: true });
}

function aiStop() {
  if (aiJob) aiCall('ai_cancel', { requestId: aiJob.id }).catch(() => {});
}

function aiNewChat() {
  if (aiJob) aiStop();
  aiMessages = [];
  $aiList.replaceChildren();
  aiUpdateEmpty();
  showChatView();
}

/* Address bar: "? frage", "ki frage" or Shift+Enter ask the AI instead of searching */
function aiHandleUrlInput(raw, shift) {
  const s = (raw || '').trim();
  if (!s) return false;
  let q = null;
  const m = s.match(/^\?\s*(.+)$/s) || s.match(/^ki\s+(.+)$/is);
  if (m) q = m[1];
  else if (shift) q = s;
  if (!q) return false;
  aiAsk(q);
  return true;
}

/* ---------- Settings view ---------- */
function showChatView() {
  document.getElementById('ai-settings-view').hidden = true;
  document.getElementById('ai-chat-view').hidden = false;
  document.getElementById('ai-gear').classList.remove('open');
}

function aiShowNotice(msg) {
  const n = document.getElementById('ai-notice');
  n.textContent = msg || '';
  n.hidden = !msg;
}

function aiShowSettings(needKey) {
  document.getElementById('ai-chat-view').hidden = true;
  document.getElementById('ai-settings-view').hidden = false;
  document.getElementById('ai-gear').classList.add('open');
  aiRenderSettings();
  aiShowNotice(needKey && aiCfg ? t('ai.needKey', { provider: aiProviderName(aiCfg.provider) }) : '');
}

function aiRenderSettings() {
  if (!aiCfg) return;
  const p = aiCfg.provider;
  const meta = AI_PROVIDERS[p];
  document.getElementById('ai-provider').value = p;
  document.getElementById('ai-model').value = aiCfg.models[p] || '';
  document.getElementById('ai-model').placeholder = (aiCfg.defaults[p] || {}).model || '';
  const urlField = document.getElementById('ai-url-field');
  urlField.hidden = !meta.url;
  document.getElementById('ai-baseurl').value = aiCfg.base_urls[p] || '';
  document.getElementById('ai-key-field').hidden = meta.key === false;
  const k = aiCfg.keys[p] || {};
  const st = document.getElementById('ai-key-status');
  st.className = 'ai-key-status' + (k.set ? ' set' : '');
  st.textContent = k.set ? `${t('ai.keySet')}  ••••${k.last4 ? ' ' + k.last4 : ''}` : (meta.key === 'optional' ? t('ai.keyOptional') : t('ai.keyNone'));
  document.getElementById('ai-key-clear').hidden = !k.set;
  document.getElementById('ai-key').value = '';
  document.getElementById('ai-include').checked = !!aiCfg.include_page;
  const sug = (aiCfg.model_suggestions || {})[p] || [];
  const chips = document.getElementById('ai-model-chips');
  chips.replaceChildren();
  const list = document.getElementById('ai-model-list');
  list.replaceChildren();
  sug.forEach((m) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'ai-model-chip' + (m === aiCfg.models[p] ? ' on' : '');
    b.textContent = m;
    b.addEventListener('click', () => { document.getElementById('ai-model').value = m; aiSaveModel(); });
    chips.append(b);
    const o = document.createElement('option');
    o.value = m;
    list.append(o);
  });
}

function aiSettingsMsg(text, ok) {
  const el = document.getElementById('ai-settings-msg');
  el.textContent = text || '';
  el.className = 'ai-msg-line' + (ok ? ' ok' : '');
  if (text) setTimeout(() => { if (el.textContent === text) el.textContent = ''; }, 2600);
}

async function aiPatch(patch) {
  try {
    await aiCall('ai_set_config', { patch });
    await aiLoadConfig();
    aiRenderSettings();
  } catch (err) {
    aiSettingsMsg(String(err));
  }
}

function aiSaveModel() {
  const p = aiCfg.provider;
  aiPatch({ models: { [p]: document.getElementById('ai-model').value.trim() } });
}

async function aiSaveKey() {
  const inp = document.getElementById('ai-key');
  const key = inp.value.trim();
  if (!key) return;
  const p = aiCfg.provider;
  try {
    await aiCall('ai_set_key', { provider: p, key });
    inp.value = '';
    await aiLoadConfig();
    aiRenderSettings();
    aiShowNotice('');
    aiSettingsMsg(t('ai.keySaved'), true);
  } catch (err) {
    aiSettingsMsg(String(err));
  }
}

async function aiClearKey() {
  try {
    await aiCall('ai_clear_key', { provider: aiCfg.provider });
    await aiLoadConfig();
    aiRenderSettings();
    aiSettingsMsg(t('ai.keyRemoved'), true);
  } catch (err) {
    aiSettingsMsg(String(err));
  }
}

/* ---------- Wiring ---------- */
function aiGrow() {
  $aiInput.style.height = 'auto';
  $aiInput.style.height = `${Math.min($aiInput.scrollHeight, 130)}px`;
}

function aiSendFromInput() {
  const v = $aiInput.value;
  if (!v.trim() || aiJob) return;
  $aiInput.value = '';
  aiGrow();
  aiAsk(v);
}

function aiRefreshTexts() {
  applyI18n($aiPanel);
  applyI18n(document.querySelector('.glass-island'));
  applyI18n(document.getElementById('island'));
  const sug = document.getElementById('ai-suggest');
  sug.replaceChildren();
  [1, 2, 3].forEach((n) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'ai-suggest-btn';
    b.textContent = t(`ai.suggest${n}`);
    b.addEventListener('click', () => aiAsk(t(`ai.suggest${n}Prompt`)));
    sug.append(b);
  });
  aiSetBusy(!!aiJob);
  aiSyncContext();
}

function setupAi() {
  hydrateIcons($aiPanel);
  document.getElementById('btn-sidebar').addEventListener('click', aiToggle);
  document.getElementById('ai-close').onclick = () => aiSetOpen(false);
  document.getElementById('ai-new').onclick = aiNewChat;
  document.getElementById('ai-summarize').onclick = aiSummarize;
  document.getElementById('tile-summary').onclick = () => { aiSetOpen(true); showChatView(); aiSummarize(); };
  document.getElementById('ai-gear').onclick = () => {
    if (document.getElementById('ai-settings-view').hidden) aiShowSettings(false); else showChatView();
  };
  document.getElementById('ai-chip').onclick = () => aiShowSettings(false);
  document.getElementById('ai-settings-done').onclick = showChatView;
  $aiSend.onclick = () => (aiJob ? aiStop() : aiSendFromInput());
  $aiInput.addEventListener('input', aiGrow);
  $aiInput.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); aiSendFromInput(); }
    if (e.key === 'Escape') $aiInput.blur();
  });

  document.getElementById('ai-provider').addEventListener('change', (e) => aiPatch({ provider: e.target.value }));
  document.getElementById('ai-model').addEventListener('change', aiSaveModel);
  document.getElementById('ai-baseurl').addEventListener('change', (e) => {
    aiPatch({ base_urls: { [aiCfg.provider]: e.target.value.trim() } });
  });
  document.getElementById('ai-include').addEventListener('change', (e) => aiPatch({ include_page: e.target.checked }));
  document.getElementById('ai-key-save').onclick = aiSaveKey;
  document.getElementById('ai-key-clear').onclick = aiClearKey;
  document.getElementById('ai-key').addEventListener('keydown', (e) => { if (e.key === 'Enter') aiSaveKey(); });

  document.addEventListener('keydown', (e) => {
    if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === 'a' && !isLocked()) { e.preventDefault(); aiToggle(); }
  });
  document.addEventListener('popbro-lang-change', aiRefreshTexts);

  // Vault locked: drop the conversation and close the panel.
  new MutationObserver(() => {
    if (isLocked()) { aiNewChat(); aiCfg = null; aiSetOpen(false); }
  }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });

  if (TAURI) {
    TAURI.event.listen('ai-delta', (ev) => aiOnDelta(ev.payload));
    TAURI.event.listen('ai-done', (ev) => aiOnDone(ev.payload));
  }
  aiRefreshTexts();
  aiUpdateEmpty();
}

setupAi();
