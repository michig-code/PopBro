// PopBro first-run onboarding + the "bubbles assemble the browser" start animation.
// Depends on app.js globals (call, TAURI, $, strength, paintMeter, shake, hideLock,
// startBrowsing, localizeError) and ai.js (aiCall) — all loaded before this file.

const REDUCED_MOTION = matchMedia('(prefers-reduced-motion: reduce)');

/* ---------- Floating glass bubbles (lock screen + onboarding background) ---------- */
const BUBBLE_LAYOUT = [
  // x%, y%, size px, color slot, drift x/y px, seconds
  [12, 22, 150, 1, 40, -30, 13], [86, 18, 110, 2, -36, 28, 11], [78, 78, 190, 3, -30, -40, 15],
  [18, 80, 120, 2, 34, -26, 12], [50, 9, 56, 1, 24, 20, 9], [27, 38, 44, 3, -20, 26, 10],
  [73, 42, 70, 1, 26, -22, 12], [93, 52, 40, 2, -16, -24, 9], [6, 52, 64, 3, 22, 18, 11],
  [56, 90, 48, 1, -22, -18, 10],
];

function spawnBubbles(layer) {
  if (!layer || layer.childElementCount) return;
  BUBBLE_LAYOUT.forEach(([x, y, s, c, dx, dy, d], i) => {
    const b = document.createElement('i');
    b.className = `c${c}`;
    b.style.cssText = `--x:${x}%;--y:${y}%;--s:${s}px;--dx:${dx}px;--dy:${dy}px;--d:${d}s;--in:${(i * 0.07).toFixed(2)}s`;
    layer.append(b);
  });
}

/* ---------- Start-up animation: chrome pieces fly in as glass bubbles ---------- */
// "Springy" easing for the last segment (overshoots a little, then settles).
const SPRING = 'linear(0, 0.029, 0.105, 0.21, 0.331, 0.458, 0.582, 0.696, 0.797, 0.882, 0.952, 1.006, 1.046, 1.072, 1.088, 1.094, 1.094, 1.088, 1.079, 1.068, 1.056, 1.045, 1.033, 1.023, 1.014, 1.007, 1.001, 0.997, 0.994, 0.992, 0.991, 0.991, 0.991, 0.992, 0.993, 0.994, 1)';
// big surfaces (page, main island) settle softer: overshoot on huge boxes looks wobbly
const SPRING_SOFT = 'linear(0, 0.015, 0.053, 0.107, 0.172, 0.243, 0.316, 0.389, 0.459, 0.526, 0.589, 0.647, 0.699, 0.745, 0.787, 0.824, 0.855, 0.883, 0.906, 0.926, 0.943, 0.957, 0.968, 0.978, 0.985, 0.991, 0.996, 0.999, 1.002, 1.004, 1.005, 1.006, 1.006, 1.006, 1.006, 1.006, 1)';
let assembleRun = null;

function assembleTargets() {
  return ['#viewport', '.glass-island', '#tabs', '.dynamic-island', '.win-bubble', '#btn-newtab', '.brand']
    .map((s) => document.querySelector(s))
    .filter((el) => el && el.getBoundingClientRect().width > 0);
}

/* Re-lock: bring back the bubbles that flew onto the chrome (they restart their float-in) */
function resetLockBubbles() {
  const layer = document.querySelector('#lock .pb-bubbles');
  if (!layer) return;
  spawnBubbles(layer);
  [...layer.children].forEach((el) => {
    if (!el.classList.contains('launched')) return;
    el.classList.remove('launched');
    el.style.animation = 'none';
    void el.offsetWidth;
    el.style.animation = '';
  });
}

/* Bubbles currently floating on the lock screen / onboarding, largest first */
function liveBubbles() {
  const layer = document.querySelector(
    document.documentElement.classList.contains('onboarding') ? '#onboarding .pb-bubbles' : '#lock .pb-bubbles'
  );
  if (!layer || REDUCED_MOTION.matches) return [];
  return [...layer.children].map((el) => {
    const r = el.getBoundingClientRect();
    return { el, x: r.left + r.width / 2, y: r.top + r.height / 2, s: r.width };
  }).filter((b) => b.s > 0 && b.x > -40 && b.x < innerWidth + 40).sort((a, b) => b.s - a.s);
}

function playAssemble() {
  if (assembleRun) assembleRun.finish();
  const root = document.documentElement;
  const from = liveBubbles();
  root.classList.add('assembling');
  const targets = assembleTargets();
  const anims = [];
  let done;
  const finished = new Promise((r) => { done = r; });

  const cleanup = () => {
    targets.forEach((el) => el.classList.remove('asm-target', 'asm-in'));
    root.classList.remove('assembling');
    // transforms don't fire the ResizeObserver: measure the page area again
    if (typeof syncViewport === 'function') requestAnimationFrame(syncViewport);
    window.removeEventListener('pointerdown', skip, true);
    window.removeEventListener('keydown', skip, true);
    assembleRun = null;
    done();
  };
  const skip = () => anims.forEach((a) => a.finish());
  window.addEventListener('pointerdown', skip, true);
  window.addEventListener('keydown', skip, true);

  if (REDUCED_MOTION.matches) {
    const a = document.querySelector('.app').animate([{ opacity: 0 }, { opacity: 1 }], { duration: 320, easing: 'ease-out' });
    anims.push(a);
    a.finished.then(cleanup, cleanup);
    assembleRun = { finish: skip, finished };
    return finished;
  }

  const W = innerWidth;
  const H = innerHeight;
  const rects = targets.map((el) => el.getBoundingClientRect());
  // bubbles leave their layer: they become the chrome
  from.forEach((b) => b.el.classList.add('launched'));

  targets.forEach((el, i) => {
    const r = rects[i];
    const src = from[i];
    let cx;
    let cy;
    let d;
    if (src) { cx = src.x; cy = src.y; d = src.s; }
    else {
      const ang = (i / targets.length) * Math.PI * 2 + Math.random() * 0.5 - 0.25;
      const rad = (0.22 + Math.random() * 0.14) * Math.min(W, H);
      cx = W / 2 + Math.cos(ang) * rad;
      cy = H / 2 + Math.sin(ang) * rad;
      d = Math.sqrt(r.width * r.height) * 0.42;
    }
    d = Math.max(30, Math.min(d, 200));
    const dx = cx - (r.left + r.width / 2);
    const dy = cy - (r.top + r.height / 2);
    const sx = d / r.width;
    const sy = d / r.height;
    const round = `${r.width / 2}px / ${r.height / 2}px`;
    const finalRadius = getComputedStyle(el).borderRadius || '0px';
    const bubble = `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})`;
    el.classList.add('asm-target');
    const delay = i * 45;
    const duration = 1050;
    const a = el.animate([
      src
        ? { transform: bubble, borderRadius: round, opacity: 1, easing: 'cubic-bezier(.45,0,.55,1)' }
        : { transform: `translate(${dx}px, ${dy}px) scale(${sx * 0.4}, ${sy * 0.4})`, borderRadius: round, opacity: 0, easing: 'cubic-bezier(.3,1.5,.5,1)' },
      // a little "breath" before take-off
      { offset: 0.2, transform: `translate(${dx}px, ${dy + 4}px) scale(${sx * 1.1}, ${sy * 0.94})`, borderRadius: round, opacity: 1, easing: r.width * r.height > 40000 ? SPRING_SOFT : SPRING },
      { transform: 'none', borderRadius: finalRadius, opacity: 1 },
    ], { duration, delay, fill: 'backwards' });
    anims.push(a);
    // content fades in while the shape settles
    const reveal = setTimeout(() => el.classList.add('asm-in'), delay + duration * 0.55);
    a.finished.then(() => { clearTimeout(reveal); el.classList.add('asm-in'); }, () => {});
  });

  Promise.all(anims.map((a) => a.finished)).then(() => setTimeout(cleanup, 120), cleanup);
  assembleRun = { finish: skip, finished };
  return finished;
}

/* ---------- Onboarding flow ---------- */
const $onb = document.getElementById('onboarding');
const ONB_STEPS = 6;
const onb = { step: 1, vaultReady: false, provider: 'anthropic', aiSaved: null };
const ONB_PROVIDERS = [
  { id: 'anthropic', name: 'Claude', sub: 'Anthropic', mono: 'A' },
  { id: 'openai', name: 'ChatGPT', sub: 'OpenAI', mono: 'O' },
  { id: 'gemini', name: 'Gemini', sub: 'Google', mono: 'G' },
  { id: 'ollama', name: 'Ollama', sub: 'lokal', mono: 'L' },
];

function onbGo(n) {
  n = Math.max(1, Math.min(ONB_STEPS, n));
  if (n < onb.step && onb.vaultReady && n <= 4) return; // vault is set up: no way back to the password
  const forward = n > onb.step || n === onb.step;
  onb.step = n;
  $onb.querySelectorAll('.onb-step').forEach((s) => {
    const k = Number(s.dataset.step);
    s.classList.toggle('active', k === n);
    s.classList.toggle('past', k < n);
    s.inert = k !== n;
  });
  $onb.dataset.dir = forward ? 'fwd' : 'back';
  $onb.dataset.step = n;
  $('#onb-dots').querySelectorAll('i').forEach((d, i) => {
    d.classList.toggle('on', i + 1 === n);
    d.classList.toggle('done', i + 1 < n);
  });
  $('#onb-count').textContent = t('onb.step', { n, total: ONB_STEPS });
  const back = $('#onb-back');
  back.hidden = n === 1 || n === ONB_STEPS || (onb.vaultReady && n <= 5);
  if (n === 4) setTimeout(() => $('#onb-pw').focus(), 450);
  if (n === 5) setTimeout(() => { if (!$('#onb-key-field').hidden) $('#onb-key').focus(); }, 450);
  if (n === 6) onbSummary();
  if (n === 3) {
    const cur = document.documentElement.dataset.theme;
    $('#onb-themes').querySelectorAll('.onb-theme').forEach((x, i) => x.classList.toggle('selected', POPBRO_THEMES[i].id === cur));
  }
}

function onbBuildLangs() {
  const box = $('#onb-langs');
  box.replaceChildren();
  const cur = currentLang();
  POPBRO_LANGS.forEach((l, i) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'onb-lang' + (l.code === cur ? ' selected' : '');
    b.setAttribute('role', 'option');
    b.setAttribute('aria-selected', l.code === cur);
    b.style.setProperty('--i', i);
    const n = document.createElement('b');
    n.textContent = l.name;
    n.lang = l.code;
    if (l.dir) n.dir = l.dir;
    const s = document.createElement('small');
    s.textContent = l.en;
    const tick = document.createElement('span');
    tick.className = 'onb-tick';
    tick.innerHTML = popbroIcon('check');
    b.append(n, s, tick);
    b.onclick = () => {
      setLang(l.code);
      box.querySelectorAll('.onb-lang').forEach((x) => {
        x.classList.toggle('selected', x === b);
        x.setAttribute('aria-selected', x === b);
      });
    };
    box.append(b);
  });
}

function onbBuildThemes() {
  const box = $('#onb-themes');
  box.replaceChildren();
  const cur = document.documentElement.dataset.theme;
  POPBRO_THEMES.forEach((th, i) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'onb-theme' + (th.id === cur ? ' selected' : '');
    b.setAttribute('role', 'option');
    b.style.setProperty('--i', i);
    // the mini browser carries data-theme, so it renders with that theme's variables
    b.innerHTML = `<span class="mini" data-theme="${th.id}">
        <span class="mini-win">
          <span class="mini-top"><i class="mini-isl"></i><i class="mini-dots"></i></span>
          <span class="mini-bar"><i></i><i class="mini-url"></i><i></i></span>
          <span class="mini-tabs"><i class="on"></i><i></i></span>
          <span class="mini-page"><i class="mini-clock"></i><i class="mini-search"></i></span>
        </span>
      </span>
      <span class="onb-theme-name"></span>
      <span class="onb-tick">${popbroIcon('check')}</span>`;
    b.querySelector('.onb-theme-name').textContent = themeName(th);
    b.onclick = () => {
      applyTheme(th.id);
      box.querySelectorAll('.onb-theme').forEach((x) => x.classList.toggle('selected', x === b));
    };
    box.append(b);
  });
}

function onbBuildProviders() {
  const box = $('#onb-providers');
  box.replaceChildren();
  ONB_PROVIDERS.forEach((p) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = `onb-provider p-${p.id}` + (p.id === onb.provider ? ' selected' : '');
    b.setAttribute('role', 'radio');
    b.setAttribute('aria-checked', p.id === onb.provider);
    const mono = document.createElement('span');
    mono.className = 'onb-mono';
    mono.textContent = p.mono;
    const name = document.createElement('b');
    name.textContent = p.name;
    const sub = document.createElement('small');
    sub.textContent = p.id === 'ollama' ? t('ai.providerOllama').replace(/^Ollama\s*/, '').replace(/[()]/g, '') : p.sub;
    b.append(mono, name, sub);
    b.onclick = () => { onb.provider = p.id; onbBuildProviders(); onbSyncKeyField(); };
    box.append(b);
  });
}

function onbSyncKeyField() {
  const local = onb.provider === 'ollama';
  $('#onb-key-field').hidden = local;
  $('#onb-local').hidden = !local;
  $('#onb-ai-error').textContent = '';
  if (!local) $('#onb-key').focus();
}

function onbSummary() {
  const box = $('#onb-summary');
  box.replaceChildren();
  const theme = POPBRO_THEMES.find((x) => x.id === document.documentElement.dataset.theme) || POPBRO_THEMES[0];
  const prov = onb.aiSaved && ONB_PROVIDERS.find((p) => p.id === onb.aiSaved);
  [
    ['globe', (langInfo(currentLang()) || {}).name],
    ['palette', themeName(theme)],
    ['vault', t('onb.sumVault')],
    ['spark', prov ? t('onb.sumAi', { provider: prov.name }) : t('onb.sumAiOff')],
  ].forEach(([icon, text], i) => {
    const pill = document.createElement('span');
    pill.className = 'onb-pill';
    pill.style.setProperty('--i', i);
    pill.innerHTML = popbroIcon(icon);
    const s = document.createElement('span');
    s.textContent = text;
    pill.append(s);
    box.append(pill);
  });
}

/* Step 4: same rules and the same vault_setup call as the lock card */
async function onbSubmitPassword(e) {
  e.preventDefault();
  const btn = $('#onb-pw-btn');
  if (btn.disabled) return;
  const pw = $('#onb-pw').value;
  const err = $('#onb-pw-error');
  const fail = (msg) => { err.textContent = msg; shake($('#onb-pw-form')); $('#onb-pw').focus(); };
  if (!pw) return fail(t('lock.errEmpty'));
  if ([...pw].length < 8) return fail(t('lock.errLen'));
  if (pw !== $('#onb-pw2').value) return fail(t('lock.errMatch'));
  err.textContent = '';
  btn.disabled = true;
  btn.classList.add('busy');
  $('#onb-pw-btn-text').textContent = t('lock.busyEnc');
  $('#onb-pw').disabled = $('#onb-pw2').disabled = true;
  try {
    await call('vault_setup', { password: pw });
    onb.vaultReady = true;
    $('#onb-pw').value = $('#onb-pw2').value = '';
    onbGo(5);
  } catch (ex) {
    fail(localizeError(ex));
  } finally {
    btn.disabled = false;
    btn.classList.remove('busy');
    $('#onb-pw-btn-text').textContent = t('lock.setupBtn');
    $('#onb-pw').disabled = $('#onb-pw2').disabled = false;
  }
}

/* Step 4 alternative: PIN only (random recovery key is the fallback password) */
async function onbSubmitPin(e) {
  e.preventDefault();
  const btn = $('#onb-pin-btn');
  if (btn.disabled) return;
  const pin = $('#onb-pin').value;
  const err = $('#onb-pin-error');
  const fail = (msg) => { err.textContent = msg; shake($('#onb-pin-form')); $('#onb-pin').focus(); };
  if (!/^\d{4,8}$/.test(pin)) return fail(t('pin.errFormat'));
  if (pin !== $('#onb-pin2').value) return fail(t('pin.errMatch'));
  err.textContent = '';
  btn.disabled = true;
  btn.classList.add('busy');
  try {
    const key = await call('vault_setup_pin', { pin });
    onb.vaultReady = true;
    $('#onb-pin').value = $('#onb-pin2').value = '';
    $('#onb-reckey').textContent = key;
    $('#onb-pin-form').hidden = true;
    $('#onb-seg').hidden = true;
    $('#onb-rec').hidden = false;
  } catch (ex) {
    fail(localizeError(ex));
  } finally {
    btn.disabled = false;
    btn.classList.remove('busy');
  }
}

function onbPickKind(kind) {
  document.querySelectorAll('#onb-seg button').forEach((b) => b.classList.toggle('on', b.dataset.kind === kind));
  $('#onb-pw-form').hidden = kind !== 'pw';
  $('#onb-pin-form').hidden = kind !== 'pin';
}

async function onbInitKind() {
  let ok = false;
  try { ok = !!(await call('vault_pin_status'))?.supported; } catch {}
  $('#onb-seg').hidden = !ok;
}

/* Step 5: optional AI provider + key (vault is unlocked now) */
async function onbSaveAi() {
  const btn = $('#onb-ai-save');
  if (btn.disabled) return;
  const p = onb.provider;
  const key = $('#onb-key').value.trim();
  const err = $('#onb-ai-error');
  if (p !== 'ollama' && !key) { err.textContent = t('onb.aiNoKey'); shake($('#onb-key-field')); return; }
  btn.disabled = true;
  btn.classList.add('busy');
  try {
    await aiCall('ai_set_config', { patch: { provider: p } });
    if (key) await aiCall('ai_set_key', { provider: p, key });
    $('#onb-key').value = '';
    onb.aiSaved = p;
    onbGo(6);
  } catch (ex) {
    err.textContent = localizeError(ex);
  } finally {
    btn.disabled = false;
    btn.classList.remove('busy');
  }
}

/* Finale: the card melts away, the background bubbles become the browser */
function onbLaunch() {
  if ($onb.classList.contains('leaving')) return;
  $onb.classList.add('leaving');
  const wait = REDUCED_MOTION.matches ? 150 : 380;
  setTimeout(() => {
    hideLock();
    startBrowsing();
    playAssemble();
    document.documentElement.classList.remove('onboarding');
    setTimeout(() => { $onb.hidden = true; $onb.classList.remove('leaving'); }, 700);
  }, wait);
}

function startOnboarding() {
  const root = document.documentElement;
  root.classList.add('locked', 'onboarding');
  $onb.hidden = false;
  spawnBubbles($onb.querySelector('.pb-bubbles'));
  onbBuildLangs();
  onbBuildThemes();
  onbBuildProviders();
  onbSyncKeyField();
  applyI18n($onb);
  hydrateIcons($onb);
  onbGo(1);
  setTimeout(() => $onb.querySelector('.onb-step.active .onb-btn').focus(), 600);
}

function setupOnboarding() {
  hydrateIcons($onb);
  $onb.addEventListener('click', (e) => {
    const go = e.target.closest('[data-go]');
    if (go) onbGo(go.dataset.go === 'next' ? onb.step + 1 : onb.step - 1);
  });
  $('#onb-back').onclick = () => onbGo(onb.step - 1);
  $('#onb-pw-form').addEventListener('submit', onbSubmitPassword);
  $('#onb-pin-form').addEventListener('submit', onbSubmitPin);
  document.querySelectorAll('#onb-seg button').forEach((b) => b.addEventListener('click', () => onbPickKind(b.dataset.kind)));
  $('#onb-rec-btn').addEventListener('click', () => { $('#onb-reckey').textContent = ''; onbGo(5); });
  onbInitKind();
  $('#onb-pw').addEventListener('input', () => {
    paintMeter($('#onb-meter'), $('#onb-meter-text'), $('#onb-pw').value);
    $('#onb-pw-error').textContent = '';
  });
  $('#onb-pw2').addEventListener('input', () => { $('#onb-pw-error').textContent = ''; });
  $('#onb-eye').onclick = () => {
    const show = $('#onb-pw').type === 'password';
    $('#onb-pw').type = $('#onb-pw2').type = show ? 'text' : 'password';
    const ic = $('#onb-eye span');
    ic.dataset.icon = show ? 'eye-off' : 'eye';
    ic.innerHTML = popbroIcon(ic.dataset.icon);
  };
  $('#onb-key').addEventListener('input', () => { $('#onb-ai-error').textContent = ''; });
  $('#onb-key').addEventListener('keydown', (e) => { if (e.key === 'Enter') onbSaveAi(); });
  $('#onb-ai-save').onclick = onbSaveAi;
  $('#onb-ai-later').onclick = () => { onb.aiSaved = null; onbGo(6); };
  $('#onb-launch').onclick = onbLaunch;
  document.addEventListener('keydown', (e) => {
    if ($onb.hidden || e.key !== 'Enter' || e.target.closest('input, button, textarea')) return;
    if (onb.step <= 3) onbGo(onb.step + 1);
    else if (onb.step === 6) onbLaunch();
  });
  document.addEventListener('popbro-lang-change', () => {
    if ($onb.hidden) return;
    onbBuildThemes();
    onbBuildProviders();
    $('#onb-count').textContent = t('onb.step', { n: onb.step, total: ONB_STEPS });
    paintMeter($('#onb-meter'), $('#onb-meter-text'), $('#onb-pw').value);
    if (onb.step === 6) onbSummary();
  });
  if (TAURI) {
    $('#onb-min').onclick = () => TAURI.core.invoke('win_minimize').catch((e) => reportError('win_minimize', e));
    $('#onb-close').onclick = () => TAURI.core.invoke('win_close').catch((e) => reportError('win_close', e));
  }
  spawnBubbles(document.querySelector('#lock .pb-bubbles'));
}

setupOnboarding();
