// PopBro – voice input for the AI assistant.
// Windows: native speech recognition (src-tauri/src/speech.rs) via the
// "speech-partial" / "speech-final" / "speech-end" events. Without Tauri
// (file:// preview) the browser's Web Speech API is used when available.
// While listening, the composer shows a live transcript: finished phrases in
// normal text, the current guess shimmering behind them.

(() => {
  const $mic = document.getElementById('ai-mic');
  const $voice = document.getElementById('ai-voice');
  const $fin = $voice.querySelector('.fin');
  const $part = $voice.querySelector('.part');
  const $time = document.getElementById('ai-voice-time');
  const $row = $voice.parentElement;
  const WebSR = window.SpeechRecognition || window.webkitSpeechRecognition;

  let state = 'idle'; // idle | listening | stopping
  let finals = '';
  let partial = '';
  let started = 0;
  let timer = 0;
  let sendAfter = false;
  let webRec = null;
  let discard = false;

  const join = (a, b) => (a && b ? `${a} ${b}` : a || b).replace(/\s+/g, ' ');

  function render() {
    $fin.textContent = finals ? `${finals} ` : '';
    $part.textContent = partial;
    $voice.classList.toggle('has-text', !!(finals || partial));
    $voice.classList.remove('pulse');
    void $voice.offsetWidth; // restart the wave pulse on every new word
    $voice.classList.add('pulse');
    const txt = document.getElementById('ai-voice-text');
    txt.scrollTop = txt.scrollHeight;
  }

  function tick() {
    const s = Math.floor((Date.now() - started) / 1000);
    $time.textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  }

  function setUi(on) {
    $row.classList.toggle('listening', on);
    $voice.hidden = !on;
    $mic.classList.toggle('on', on);
    $mic.innerHTML = popbroIcon(on ? 'stop' : 'mic');
    $mic.title = t(on ? 'ai.voiceStop' : 'ai.voice');
    clearInterval(timer);
    if (on) { started = Date.now(); tick(); timer = setInterval(tick, 500); }
  }

  function start() {
    if (state !== 'idle' || aiJob) return;
    finals = ''; partial = ''; sendAfter = false; discard = false;
    render();
    state = 'listening';
    setUi(true);
    if (TAURI) {
      TAURI.core.invoke('speech_start', { lang: currentLocale() }).catch((e) => end(String(e)));
    } else {
      webRec = new WebSR();
      webRec.lang = currentLocale();
      webRec.continuous = true;
      webRec.interimResults = true;
      webRec.onresult = (ev) => {
        let p = '';
        for (let i = ev.resultIndex; i < ev.results.length; i++) {
          const r = ev.results[i];
          if (r.isFinal) finals = join(finals, r[0].transcript.trim()); else p += r[0].transcript;
        }
        partial = p.trim();
        render();
      };
      webRec.onerror = (ev) => { webRec.lastError = ev.error === 'not-allowed' ? 'mic' : ev.error; };
      webRec.onend = () => end(webRec && webRec.lastError);
      webRec.start();
    }
  }

  function stop(thenSend) {
    if (state !== 'listening') return;
    sendAfter = !!thenSend;
    state = 'stopping';
    $mic.classList.add('busy');
    if (TAURI) TAURI.core.invoke('speech_stop').catch(() => end());
    else if (webRec) webRec.stop();
  }

  // Session over: put the transcript into the input field (or send it).
  function end(error) {
    if (state === 'idle') return;
    state = 'idle';
    webRec = null;
    $mic.classList.remove('busy');
    setUi(false);
    const text = discard ? '' : join(finals, partial).trim();
    finals = ''; partial = '';
    if (text) {
      const cur = $aiInput.value.trimEnd();
      $aiInput.value = cur ? `${cur} ${text}` : text;
      aiGrow();
      if (sendAfter) aiSendFromInput();
      else { $aiInput.focus(); $aiInput.setSelectionRange($aiInput.value.length, $aiInput.value.length); }
    }
    if (error && error !== 'aborted' && error !== 'no-speech') showError(String(error));
  }

  function showError(code) {
    let msg;
    if (code === 'privacy') { msg = t('ai.voicePrivacy'); TAURI && TAURI.core.invoke('speech_open_settings').catch(() => {}); }
    else if (code === 'mic') msg = t('ai.voiceMic');
    else if (code === 'language') msg = t('ai.voiceLang');
    else msg = t('ai.voiceError', { msg: code });
    const e = document.createElement('div');
    e.className = 'ai-error ai-voice-err';
    e.textContent = msg;
    $row.before(e);
    setTimeout(() => e.remove(), 7000);
  }

  function toggle() { if (state === 'idle') start(); else stop(false); }

  async function init() {
    let ok = !!WebSR;
    if (TAURI) ok = await TAURI.core.invoke('speech_supported').catch(() => false);
    if (!ok) return;
    $mic.hidden = false;
    $mic.innerHTML = popbroIcon('mic');
    $mic.addEventListener('click', toggle);
    // Send button / Enter while dictating: stop and send what was said.
    $aiSend.addEventListener('click', (e) => {
      if (state === 'listening') { e.stopImmediatePropagation(); stop(true); }
    }, true);
    $aiInput.addEventListener('keydown', (e) => {
      if (state === 'listening' && e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); e.stopImmediatePropagation(); stop(true); }
      if (state === 'listening' && e.key === 'Escape') { discard = true; stop(false); }
    }, true);
    document.addEventListener('keydown', (e) => {
      if (e.ctrlKey && e.code === 'Space' && aiOpen() && !isLocked()) { e.preventDefault(); toggle(); }
    });
    // Panel closed or vault locked: stop listening.
    new MutationObserver(() => { if (!aiOpen() && state === 'listening') stop(false); })
      .observe($stage, { attributes: true, attributeFilter: ['class'] });
    document.addEventListener('popbro-lang-change', () => { $mic.title = t(state === 'idle' ? 'ai.voice' : 'ai.voiceStop'); });
    if (TAURI) {
      TAURI.event.listen('speech-partial', (ev) => { if (state !== 'idle') { partial = ev.payload.text || ''; render(); } });
      TAURI.event.listen('speech-final', (ev) => { if (state !== 'idle') { finals = join(finals, ev.payload.text.trim()); partial = ''; render(); } });
      TAURI.event.listen('speech-end', (ev) => end(ev.payload && ev.payload.error));
    }
  }

  init();
})();
