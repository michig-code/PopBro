// AI assistant sheet: streams answers from the Rust core (same providers
// and key handling as on Windows: keys live encrypted in the vault).

const ai = { msgs: [], rid: null, cfg: null };

function aiRender() {
  const log = $('#ai-log');
  const rows = ai.msgs.length ? ai.msgs : [{ role: 'assistant', content: tr('ai.hello'), hello: true }];
  log.innerHTML = rows
    .map((m) => `<div class="msg ${m.role} ${m.err ? 'err' : ''}">${aiFormat(m.content)}${m.pending ? '<i class="caret"></i>' : ''}</div>`)
    .join('');
  if (ai.cfg && !aiHasKey()) {
    log.innerHTML += `<div class="msg assistant note">${esc(tr('ai.noKey'))}<button class="pill" id="ai-setup">${esc(tr('ai.openSettings'))}</button></div>`;
  }
  log.scrollTop = log.scrollHeight;
}

/* very small markdown: **bold**, bullet lines, paragraphs */
function aiFormat(s) {
  return esc(s)
    .replace(/\*\*(.+?)\*\*/g, '<b>$1</b>')
    .split(/\n{2,}/)
    .map((p) => `<p>${p.replace(/\n/g, '<br>')}</p>`)
    .join('');
}

function aiHasKey() {
  const c = ai.cfg;
  if (!c) return true;
  if (c.provider === 'ollama') return true;
  return !!(c.keys && c.keys[c.provider] && c.keys[c.provider].set);
}

window.onSheetOpen = async (name) => {
  if (name === 'ai') {
    try {
      ai.cfg = await invoke('ai_get_config');
      $('#ai-page').checked = ai.cfg.include_page !== false;
    } catch {}
    aiRender();
  }
  if (name === 'settings' && window.renderSettings) window.renderSettings();
};

async function aiSend(text) {
  text = text.trim();
  if (!text || ai.rid) return;
  if (!aiHasKey()) return aiRender();
  const tab = activeTab();
  const includePage = $('#ai-page').checked && !!(tab && tab.url && tab.native);
  ai.msgs.push({ role: 'user', content: text });
  const answer = { role: 'assistant', content: '', pending: true };
  ai.msgs.push(answer);
  aiRender();
  $('#ai-input').value = '';
  const rid = 'm' + Date.now().toString(36) + Math.random().toString(36).slice(2, 7);
  ai.rid = rid;
  ai.answer = answer;
  $('#ai-send').innerHTML = popbroIcon('stop');
  try {
    await invoke('ai_chat', {
      requestId: rid,
      messages: ai.msgs.filter((m) => !m.pending && !m.err).map((m) => ({ role: m.role, content: m.content })),
      includePage,
      tabId: includePage ? tab.id : null,
    });
  } catch (e) {
    aiFinish(rid, String(e));
  }
}

function aiFinish(rid, error) {
  if (rid !== ai.rid) return;
  const a = ai.answer;
  if (a) {
    a.pending = false;
    if (error) {
      a.content = tr('ai.error', { e: error });
      a.err = true;
    }
  }
  ai.rid = null;
  ai.answer = null;
  $('#ai-send').innerHTML = popbroIcon('send');
  aiRender();
}

listen('ai-delta', (p) => {
  if (!p || p.request_id !== ai.rid || !ai.answer) return;
  ai.answer.content += p.text || '';
  aiRender();
});
listen('ai-done', (p) => {
  if (!p) return;
  aiFinish(p.request_id, p.cancelled ? null : p.error);
});

$('#ai-form').addEventListener('submit', (e) => {
  e.preventDefault();
  if (ai.rid) {
    invoke('ai_cancel', { requestId: ai.rid }).catch(() => {});
    return;
  }
  aiSend($('#ai-input').value);
});
$('.ai-chips').addEventListener('click', (e) => {
  const b = e.target.closest('[data-prompt]');
  if (b) {
    $('#ai-page').checked = true;
    aiSend(tr(b.dataset.prompt));
  }
});
$('#ai-clear').addEventListener('click', () => {
  if (ai.rid) invoke('ai_cancel', { requestId: ai.rid }).catch(() => {});
  ai.msgs = [];
  ai.rid = null;
  aiRender();
});
$('#ai-log').addEventListener('click', (e) => {
  if (e.target.closest('#ai-setup')) openSheet('settings');
});
$('#ai-page').addEventListener('change', (e) => invoke('ai_set_config', { patch: { include_page: e.target.checked } }).catch(() => {}));
