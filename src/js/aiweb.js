// AI web panels: official AI websites (Claude, ChatGPT, Gemini, Perplexity)
// embedded in the AI sidebar. The user signs in there as on any website, no
// API key needed. The native side (src-tauri/src/aiweb.rs) owns the child
// webviews `aiweb-<service>`; this file picks the mode, keeps the native view
// glued to the panel body and hides it whenever something must draw over it.
// Depends on ai.js / app.js globals: TAURI, aiMode, aiCfg, aiOpen, $aiPanel,
// pickerOpen, isLocked, isAssembling, getTab, activeId, t.

const AIWEB = {
  claude: { name: 'Claude', site: 'claude.ai' },
  chatgpt: { name: 'ChatGPT', site: 'chatgpt.com' },
  gemini: { name: 'Gemini', site: 'gemini.google.com' },
  perplexity: { name: 'Perplexity', site: 'perplexity.ai' },
};
let aiwebTouched = false; // user picked a mode in this session
let aiwebShown = null; // service currently shown natively
let aiwebRect = '';
let aiwebTimer = 0;
let aiwebNotBefore = 0; // timestamp: don't show natively before the panel animation ended

function aiwebCall(cmd, args) {
  if (!TAURI) return Promise.resolve();
  return TAURI.core.invoke(cmd, args).catch((e) => console.warn(cmd, e));
}

function aiwebWanted() {
  return aiOpen() && !!AIWEB[aiMode] && document.getElementById('ai-settings-view').hidden
    && !isLocked() && !isAssembling() && !pickerOpen;
}

/* Hide/show/move the native view. `delay` (ms) postpones showing, e.g. while the panel slides in. */
function aiwebSync(delay) {
  if (delay) aiwebNotBefore = Date.now() + delay;
  clearTimeout(aiwebTimer);
  if (!aiwebWanted()) {
    if (aiwebShown) { aiwebShown = null; aiwebRect = ''; aiwebCall('aiweb_hide_all'); }
    return;
  }
  const wait = aiwebNotBefore - Date.now();
  if (wait > 0) {
    if (aiwebShown) { aiwebShown = null; aiwebRect = ''; aiwebCall('aiweb_hide_all'); }
    aiwebTimer = setTimeout(() => aiwebSync(), wait + 16);
    return;
  }
  const body = document.getElementById('ai-web-body');
  const r = body.getBoundingClientRect();
  if (r.width < 40 || r.height < 40) return;
  const rect = [r.left, r.top, r.width, r.height].map(Math.round).join(',');
  if (aiwebShown === aiMode && rect === aiwebRect) return;
  const radius = parseFloat(getComputedStyle(body).borderTopLeftRadius) || 0;
  const args = { service: aiMode, x: Math.round(r.left), y: Math.round(r.top), width: Math.round(r.width), height: Math.round(r.height), radius };
  aiwebCall(aiwebShown === aiMode ? 'aiweb_set_bounds' : 'aiweb_show', args);
  aiwebShown = aiMode;
  aiwebRect = rect;
}

function aiwebRenderMode() {
  const web = AIWEB[aiMode];
  const nav = document.getElementById('ai-modes');
  let on = null;
  nav.querySelectorAll('button').forEach((b) => {
    const is = b.dataset.mode === aiMode;
    b.classList.toggle('on', is);
    b.setAttribute('aria-selected', String(is));
    if (is) on = b;
  });
  const glow = nav.querySelector('.ai-modes-glow');
  if (on) {
    glow.style.width = `${on.offsetWidth}px`;
    glow.style.transform = `translateX(${on.offsetLeft - 3}px)`;
  }
  const chat = aiMode === 'api';
  document.getElementById('ai-new').hidden = !chat;
  document.getElementById('ai-chip').hidden = !chat;
  if (!chat) {
    document.getElementById('ai-web-name').textContent = web.site;
    document.getElementById('ai-web-title').textContent = t('ai.webTitle', { name: web.name });
    document.getElementById('ai-web-sub').textContent = t('ai.webSub', { name: web.name });
  }
  const view = document.getElementById('ai-web-view');
  view.classList.remove('switching');
  void view.offsetWidth;
  if (!chat) view.classList.add('switching');
}

function aiwebSetMode(mode, user) {
  if (mode !== 'api' && !AIWEB[mode]) mode = 'api';
  if (user) aiwebTouched = true;
  aiMode = mode;
  aiwebRenderMode();
  if (typeof showChatView === 'function' && aiOpen()) showChatView();
  else aiwebSync();
  // layout of the web body changes with the view switch: re-measure
  requestAnimationFrame(() => aiwebSync());
}

/* Panel opened: first time in a session, start in the configured default mode */
function aiwebOnOpen() {
  if (!aiwebTouched && aiCfg) aiwebSetMode(aiCfg.default_mode || 'api', false);
  else aiwebRenderMode();
}

/* ---------- Toast ---------- */
let aiwebToastTimer = 0;
function aiwebToast(msg) {
  let el = document.getElementById('ai-toast');
  if (!el) {
    el = document.createElement('div');
    el.id = 'ai-toast';
    el.className = 'ai-toast';
    el.setAttribute('role', 'status');
    el.innerHTML = `<span>${popbroIcon('copy')}</span><span></span>`;
    document.body.append(el);
  }
  el.lastChild.textContent = msg;
  void el.offsetWidth;
  el.classList.add('show');
  clearTimeout(aiwebToastTimer);
  aiwebToastTimer = setTimeout(() => el.classList.remove('show'), 3200);
}

/* No API key: copy a ready prompt + page text so it can be pasted into the web service */
async function aiwebCopyPrompt() {
  const tab = getTab(activeId);
  const web = AIWEB[aiMode];
  if (!tab || !tab.url || !/^https?:/i.test(tab.url)) { aiwebToast(t('ai.webNoPage')); return; }
  let page = null;
  if (TAURI) {
    try { page = await TAURI.core.invoke('aiweb_page_text', { tabId: tab.id }); } catch (_) { /* fall back to title/url */ }
  } else {
    page = { title: tab.title, url: tab.url, text: 'Beispieltext der Seite …', truncated: false };
  }
  const head = `${t('ai.summaryPrompt')}\n\n---\n${(page && page.title) || tab.title || ''}\n${(page && page.url) || tab.url}\n`;
  const body = page && page.text ? `\n${page.text}${page.truncated ? '\n[…]' : ''}\n` : '';
  try {
    await navigator.clipboard.writeText(head + body);
    aiwebToast(t('ai.webCopied', { name: web.name }));
  } catch (_) {
    aiwebToast(t('ai.webCopyFailed'));
  }
}

function aiwebInit() {
  document.querySelectorAll('#ai-modes button').forEach((b) => {
    b.addEventListener('click', () => aiwebSetMode(b.dataset.mode, true));
  });
  document.getElementById('ai-web-copy').onclick = aiwebCopyPrompt;
  document.getElementById('ai-web-reload').onclick = () => aiwebCall('aiweb_reload', { service: aiMode });
  new ResizeObserver(() => aiwebSync()).observe(document.getElementById('ai-web-body'));
  new ResizeObserver(() => aiwebRenderMode()).observe(document.getElementById('ai-modes'));
  window.addEventListener('resize', () => { aiwebRenderMode(); aiwebSync(); });
  // Vault locked: the native side closes the panels; forget what we showed.
  new MutationObserver(() => {
    if (isLocked()) { aiwebShown = null; aiwebRect = ''; aiwebTouched = false; aiMode = 'api'; aiwebRenderMode(); }
    aiwebSync();
  }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  document.addEventListener('popbro-lang-change', aiwebRenderMode);
  aiwebRenderMode();
}

aiwebInit();
