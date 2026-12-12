// Bridge to the Rust core + Kotlin plugin. In a normal desktop browser
// (design preview, no Tauri) a small mock stands in, so the UI can be
// opened straight from mobile/src/index.html to tweak the look.
const TAURI = window.__TAURI__ || null;
const nativeHandlers = {};

/* Kotlin calls window.__pbNative(name, payload) for every tab event. */
window.__pbNative = (name, data) => {
  (nativeHandlers[name] || []).forEach((fn) => {
    try {
      fn(data || {});
    } catch (e) {
      console.error('native handler', name, e);
    }
  });
};

function onNative(name, fn) {
  (nativeHandlers[name] = nativeHandlers[name] || []).push(fn);
}

async function invoke(cmd, args = {}) {
  if (TAURI) return TAURI.core.invoke(cmd, args);
  return mock.invoke(cmd, args);
}

async function listen(event, fn) {
  if (TAURI) return TAURI.event.listen(event, (e) => fn(e.payload));
  (mock.listeners[event] = mock.listeners[event] || []).push(fn);
}

/* ------------------------------------------------------------ preview mock */
const mock = {
  listeners: {},
  vault: { initialized: localStorage.getItem('mock.vault') === '1', unlocked: false, pin: localStorage.getItem('mock.pin') || '' },
  bookmarks: [
    { title: 'Wikipedia', url: 'https://de.wikipedia.org/' },
    { title: 'GitHub', url: 'https://github.com/' },
    { title: 'YouTube', url: 'https://www.youtube.com/' },
    { title: 'Pop!_OS', url: 'https://system76.com/pop/' },
    { title: 'DuckDuckGo', url: 'https://duckduckgo.com/' },
    { title: 'Reddit', url: 'https://www.reddit.com/' },
  ],
  history: [],
  prefs: {},
  tabs: {},
  shown: null,
  frame: null,
  emit(ev, payload) {
    (this.listeners[ev] || []).forEach((f) => f(payload));
  },
  page(id) {
    if (!this.frame) {
      this.frame = document.createElement('div');
      this.frame.id = 'mock-page';
      document.body.appendChild(this.frame);
    }
    const t = this.tabs[id];
    this.frame.style.display = t ? 'block' : 'none';
    this.frame.classList.toggle('frozen', !!t && this.shown !== id);
    if (t) this.frame.innerHTML = mockPageHtml(t.url);
  },
  load(id, url) {
    const t = (this.tabs[id] = this.tabs[id] || { url, stack: [] });
    t.stack.push(url);
    t.url = url;
    const host = new URL(url).hostname.replace(/^www\./, '');
    window.__pbNative('loading', { id, loading: true, url });
    window.__pbNative('nav', { id, url, canBack: t.stack.length > 1, canForward: false });
    setTimeout(() => window.__pbNative('progress', { id, progress: 60 }), 150);
    setTimeout(() => {
      window.__pbNative('title', { id, title: host.charAt(0).toUpperCase() + host.slice(1) });
      for (let i = 1; i <= 7; i++) window.__pbNative('blocked', { id, count: i, host: 'tracker.example' });
      window.__pbNative('loading', { id, loading: false, url });
    }, 400);
    this.page(id);
  },
  async invoke(cmd, a) {
    const v = this.vault;
    switch (cmd) {
      case 'app_info':
        return { name: 'PopBro', version: '0.1.0', platform: 'preview' };
      case 'vault_status':
        return { initialized: v.initialized, unlocked: v.unlocked, wait: 0, fails: 0 };
      case 'vault_setup':
        v.initialized = v.unlocked = true;
        v.pin = a.pin;
        localStorage.setItem('mock.vault', '1');
        localStorage.setItem('mock.pin', a.pin);
        return null;
      case 'vault_unlock':
        await new Promise((r) => setTimeout(r, 400));
        if (a.pin !== v.pin) throw 'wrong-pin';
        v.unlocked = true;
        return null;
      case 'vault_lock':
        v.unlocked = false;
        return null;
      case 'vault_reset':
        v.initialized = v.unlocked = false;
        localStorage.removeItem('mock.vault');
        return null;
      case 'vault_change_pin':
        if (a.oldPin !== v.pin) throw 'wrong-pin';
        v.pin = a.newPin;
        return null;
      case 'bookmarks_list':
        return this.bookmarks;
      case 'bookmark_is':
        return this.bookmarks.some((b) => b.url === a.url);
      case 'bookmark_add':
        this.bookmarks.unshift({ title: a.title, url: a.url });
        return null;
      case 'bookmark_remove':
        this.bookmarks = this.bookmarks.filter((b) => b.url !== a.url);
        return null;
      case 'history_add':
        this.history.unshift({ title: a.title, url: a.url, at: Date.now() / 1000 });
        return null;
      case 'history_list':
        return this.history.filter((h) => !a.query || h.url.includes(a.query) || h.title.toLowerCase().includes(a.query.toLowerCase()));
      case 'history_clear':
        this.history = [];
        return null;
      case 'prefs_get':
        return this.prefs;
      case 'prefs_set':
        this.prefs = a.prefs;
        return null;
      case 'tab_create':
        if (a.url && a.url !== 'popbro://newtab') this.load(a.id, a.url);
        return null;
      case 'tab_navigate':
        if (/paypa1|login-secure/.test(a.url)) {
          return { url: a.url, guard: { score: 90, warn: true, host: new URL(a.url).hostname, reasons: [{ code: 'typosquat', detail: 'paypal', score: 60 }, { code: 'brand_combo', detail: 'paypal', score: 40 }] } };
        }
        this.load(a.id, a.url);
        return null;
      case 'tab_show':
        this.shown = a.id;
        this.page(a.id);
        return null;
      case 'tab_hide_all': {
        const keep = this.shown;
        this.shown = null;
        this.page(/sheet-open|editing|island-open/.test(document.body.className) ? keep : null);
        return null;
      }
      case 'tab_close':
        delete this.tabs[a.id];
        if (this.shown === a.id) this.shown = null;
        this.page(this.shown);
        return null;
      case 'tab_back': {
        const t = this.tabs[a.id];
        if (!t || t.stack.length < 2) return false;
        t.stack.pop();
        const prev = t.stack.pop();
        this.load(a.id, prev);
        return true;
      }
      case 'tab_snapshot':
        return '';
      case 'set_viewport': {
        const f = this.frame;
        if (f) Object.assign(f.style, { left: a.x + 'px', top: a.y + 'px', width: a.width + 'px', height: a.height + 'px' });
        this.vp = a;
        return null;
      }
      case 'ai_get_config':
        return {
          provider: 'anthropic',
          models: { anthropic: 'claude-sonnet-5-5', openai: 'gpt-5', gemini: 'gemini-3.5-flash-lite', ollama: 'llama3.2', compatible: '' },
          keys: { anthropic: { set: true, last4: 'x9Qa' }, openai: { set: false }, gemini: { set: false }, ollama: { set: false }, compatible: { set: false } },
          include_page: true,
        };
      case 'ai_chat': {
        const reply = 'Kurz gesagt: Die Seite stellt **Pop!_OS** vor, ein Linux-System von System76.\n\n• Schnell und aufgeräumt\n• Kachel-Fenster mit COSMIC\n• Gut für Entwickler und Gamer';
        let i = 0;
        const step = () => {
          if (i >= reply.length) return this.emit('ai-done', { request_id: a.requestId });
          this.emit('ai-delta', { request_id: a.requestId, text: reply.slice(i, i + 6) });
          i += 6;
          setTimeout(step, 25);
        };
        setTimeout(step, 300);
        return { page: { title: 'Pop!_OS', url: 'https://system76.com/pop/', chars: 4200 } };
      }
      case 'native_call':
        if (a.cmd === 'downloadsList') {
          return {
            items: [
              { id: 'm1', name: 'PopBro-Handbuch.pdf', status: 'done', total: 2400000, done: 2400000, kind: 'dm', private: false },
              { id: 'm2', name: 'urlaub-fotos.zip', status: 'running', total: 84000000, done: 52000000, kind: 'saf', private: false },
              { id: 'm3', name: 'setup.exe', status: 'failed', total: 0, done: 0, kind: 'dm', private: true },
            ],
          };
        }
        return null;
      default:
        return null;
    }
  },
};

function mockPageHtml(url) {
  const host = (() => {
    try {
      return new URL(url).hostname.replace(/^www\./, '');
    } catch {
      return url;
    }
  })();
  return `<div class="mp-hero"><div class="mp-nav"><b>${host}</b><span>☰</span></div>
    <h1>Pop!_OS 24.04</h1><p>Ein Betriebssystem für Entdecker, Macher und Gamer. Mit dem neuen COSMIC-Desktop.</p>
    <span class="mp-btn">Herunterladen</span></div>
    <div class="mp-body"><div class="mp-card"></div><div class="mp-card"></div>
    <p>Pop!_OS ist eine Linux-Distribution von System76, die auf Ubuntu basiert. Sie bringt Kachel-Fenster, einen schnellen Workflow und aktuelle Treiber mit.</p>
    <div class="mp-card wide"></div><p>Mehr Informationen über Installation, Hardware und den COSMIC-Desktop findest du in der Dokumentation.</p></div>`;
}
