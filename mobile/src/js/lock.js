// Lock screen (PIN pad), first-run onboarding and PIN change.
// PIN: 4–6 digits. The Rust vault binds it to the Android Keystore.

const lock = {
  mode: 'unlock', // unlock | setup | confirm | change-old | change-new | change-confirm
  pin: '',
  first: '',
  old: '',
  busy: false,
  waitTimer: 0,
};

function lockEl() {
  return $('#lock');
}

function showLockOverlay() {
  const el = lockEl();
  S.overlay = true;
  el.hidden = false;
  el.classList.remove('leaving');
  invoke('tab_hide_all').catch(() => {});
  requestAnimationFrame(() => el.classList.add('open'));
}

function hideLockOverlay() {
  const el = lockEl();
  el.classList.add('leaving');
  el.classList.remove('open');
  S.overlay = false;
  setTimeout(() => {
    el.hidden = true;
    el.classList.remove('leaving');
  }, 650);
  flyBubbles();
}

async function showLock() {
  showLockOverlay();
  let st = { initialized: true, wait: 0 };
  try {
    st = await invoke('vault_status');
  } catch {}
  if (!st.initialized) return onbWelcome();
  lock.mode = 'unlock';
  lock.pin = '';
  renderPad();
  if (st.wait > 0) startWait(st.wait);
}

/* ------------------------------------------------------------ PIN pad */
function padTitle() {
  return {
    unlock: ['lock.title', 'lock.sub'],
    setup: ['pin.newTitle', 'pin.newSub'],
    confirm: ['pin.confirmTitle', 'pin.confirmSub'],
    'change-old': ['pin.oldTitle', 'pin.oldSub'],
    'change-new': ['pin.newTitle', 'pin.newSub'],
    'change-confirm': ['pin.confirmTitle', 'pin.confirmSub'],
  }[lock.mode];
}

function renderPad(msg = '') {
  const [title, sub] = padTitle();
  const keys = ['1', '2', '3', '4', '5', '6', '7', '8', '9', 'ok', '0', 'del'];
  const changing = lock.mode.startsWith('change');
  $('#lock-body').innerHTML = `
    <div class="pad-wrap">
      <img class="lock-logo" src="shared/logo.svg" alt="" />
      <h1>${tr(title)}</h1>
      <p class="lock-sub" id="lock-sub">${msg ? `<span class="err">${esc(msg)}</span>` : tr(sub)}</p>
      <div class="dots" id="dots">${[0, 1, 2, 3, 4, 5].map((i) => `<i class="${i < lock.pin.length ? 'on' : ''} ${i >= 4 ? 'opt' : ''}"></i>`).join('')}</div>
      <div class="pad" id="pad">${keys
        .map((k) => {
          if (k === 'ok') return `<button class="key key-ok" data-k="ok" ${lock.pin.length < 4 ? 'disabled' : ''}>${popbroIcon('check')}</button>`;
          if (k === 'del') return `<button class="key key-fn" data-k="del">${popbroIcon('backspace')}</button>`;
          return `<button class="key" data-k="${k}">${k}</button>`;
        })
        .join('')}</div>
      ${lock.mode === 'unlock' ? `<button class="link lock-forgot" id="lock-forgot">${tr('lock.forgot')}</button>` : ''}
      ${lock.mode === 'setup' || lock.mode === 'change-new' ? `<p class="lock-hint">${tr('pin.hint')}</p>` : ''}
      ${changing ? `<button class="link lock-forgot" id="lock-cancel">${tr('lock.cancel')}</button>` : ''}
    </div>`;
}

function updateDots() {
  $$('#dots i').forEach((d, i) => d.classList.toggle('on', i < lock.pin.length));
  const ok = $('.key-ok');
  if (ok) ok.disabled = lock.pin.length < 4 || lock.busy;
}

function shake(msg) {
  const d = $('#dots');
  d.classList.remove('shake');
  void d.offsetWidth;
  d.classList.add('shake');
  if (navigator.vibrate) navigator.vibrate(60);
  $('#lock-sub').innerHTML = `<span class="err">${esc(msg)}</span>`;
}

function startWait(secs) {
  clearInterval(lock.waitTimer);
  let left = secs;
  const pad = $('#pad');
  if (pad) pad.classList.add('waiting');
  const tick = () => {
    if (left <= 0) {
      clearInterval(lock.waitTimer);
      if ($('#pad')) $('#pad').classList.remove('waiting');
      $('#lock-sub').textContent = tr('lock.sub');
      return;
    }
    $('#lock-sub').innerHTML = `<span class="err">${tr('lock.wait', { s: left })}</span>`;
    left--;
  };
  tick();
  lock.waitTimer = setInterval(tick, 1000);
}

async function submitPin() {
  if (lock.busy || lock.pin.length < 4) return;
  const pin = lock.pin;
  switch (lock.mode) {
    case 'unlock': {
      lock.busy = true;
      $('#lock-sub').textContent = tr('lock.unlocking');
      $('#pad').classList.add('busy');
      try {
        await invoke('vault_unlock', { pin });
        lock.pin = '';
        lock.busy = false;
        hideLockOverlay();
        afterUnlock();
      } catch (e) {
        lock.busy = false;
        lock.pin = '';
        $('#pad')?.classList.remove('busy');
        updateDots();
        const s = String(e);
        const m = s.match(/wait:(\d+)/);
        shake(tr('lock.wrong'));
        if (m) startWait(+m[1]);
      }
      return;
    }
    case 'setup':
    case 'change-new':
      lock.first = pin;
      lock.pin = '';
      lock.mode = lock.mode === 'setup' ? 'confirm' : 'change-confirm';
      renderPad();
      return;
    case 'change-old':
      lock.old = pin;
      lock.pin = '';
      lock.mode = 'change-new';
      renderPad();
      return;
    case 'confirm':
    case 'change-confirm': {
      if (pin !== lock.first) {
        lock.pin = '';
        lock.first = '';
        lock.mode = lock.mode === 'confirm' ? 'setup' : 'change-new';
        renderPad(tr('pin.mismatch'));
        $('#dots').classList.add('shake');
        return;
      }
      lock.busy = true;
      $('#pad').classList.add('busy');
      try {
        if (lock.mode === 'confirm') {
          await invoke('vault_setup', { pin });
          lock.busy = false;
          lock.pin = lock.first = '';
          onbDone();
        } else {
          await invoke('vault_change_pin', { oldPin: lock.old, newPin: pin });
          lock.busy = false;
          lock.pin = lock.first = lock.old = '';
          hideLockOverlay();
          toast(tr('pin.changed'));
          showActive();
        }
      } catch (e) {
        lock.busy = false;
        lock.pin = lock.first = '';
        if (lock.mode === 'change-confirm') {
          lock.mode = 'change-old';
          renderPad(tr('lock.wrong'));
        } else {
          lock.mode = 'setup';
          renderPad(String(e));
        }
      }
      return;
    }
  }
}

$('#lock').addEventListener('click', (e) => {
  const k = e.target.closest('[data-k]');
  if (k && !k.disabled && !lock.busy && !$('#pad').classList.contains('waiting')) {
    const v = k.dataset.k;
    if (v === 'del') lock.pin = lock.pin.slice(0, -1);
    else if (v === 'ok') return submitPin();
    else if (lock.pin.length < 6) lock.pin += v;
    k.classList.remove('tap');
    void k.offsetWidth;
    k.classList.add('tap');
    updateDots();
    if (lock.pin.length === 6) setTimeout(submitPin, 120);
    return;
  }
  if (e.target.closest('#lock-forgot')) return forgotPin();
  if (e.target.closest('#lock-cancel')) {
    hideLockOverlay();
    showActive();
    return;
  }
  const act = e.target.closest('[data-onb]');
  if (act) onbAction(act.dataset.onb, act);
});

function forgotPin() {
  $('#lock-body').innerHTML = `<div class="pad-wrap forgot">
      <div class="forgot-icon">${popbroIcon('warn')}</div>
      <h1>${tr('lock.forgot')}</h1>
      <p class="lock-sub">${tr('lock.forgotText')}</p>
      <button class="pill big danger" data-onb="reset">${tr('lock.reset')}</button>
      <button class="link" data-onb="cancel-reset">${tr('lock.cancel')}</button>
    </div>`;
}

function changePin() {
  closeSheet(true).then(() => {
    lock.mode = 'change-old';
    lock.pin = lock.first = lock.old = '';
    showLockOverlay();
    renderPad();
  });
}

/* ------------------------------------------------------------ onboarding */
function onbWelcome() {
  $('#lock-body').innerHTML = `<div class="onb onb-1">
      <img class="onb-logo" src="shared/logo.svg" alt="" />
      <h1>${tr('onb.welcome')}</h1>
      <p>${tr('onb.welcomeSub')}</p>
      <ul class="onb-feats">
        <li class="glass">${popbroIcon('shield')}<span>${tr('onb.feat1')}</span></li>
        <li class="glass">${popbroIcon('lock')}<span>${tr('onb.feat2')}</span></li>
        <li class="glass">${popbroIcon('spark')}<span>${tr('onb.feat3')}</span></li>
      </ul>
      <div class="onb-langs">${POPBRO_LANGS.map((l) => `<button class="chip ${l.code === currentLang() ? 'on' : ''}" data-onb="lang" data-lang="${l.code}">${l.name}</button>`).join('')}</div>
      <button class="pill big" data-onb="style">${tr('onb.start')}</button>
    </div>`;
}

function onbStyle() {
  $('#lock-body').innerHTML = `<div class="onb onb-2">
      <h1>${tr('onb.styleTitle')}</h1>
      <p>${tr('onb.styleSub')}</p>
      <div class="onb-themes">${POPBRO_THEMES.map(
        (th) => `<button class="onb-theme ${document.documentElement.dataset.theme === th.id ? 'on' : ''}" data-onb="theme" data-th="${th.id}">
          <span class="onb-swatch" style="background:${th.swatch}"></span><span>${themeName(th)}</span></button>`
      ).join('')}</div>
      <button class="pill big" data-onb="pin">${tr('onb.next')}</button>
    </div>`;
}

function onbDone() {
  $('#lock-body').innerHTML = `<div class="onb onb-3">
      <div class="onb-check">${popbroIcon('check')}</div>
      <h1>${tr('onb.doneTitle')}</h1>
      <p>${tr('onb.doneSub')}</p>
      <button class="pill big" data-onb="finish">${tr('onb.finish')}</button>
    </div>`;
}

async function onbAction(a, el) {
  switch (a) {
    case 'lang':
      setLang(el.dataset.lang);
      onbWelcome();
      break;
    case 'style':
      onbStyle();
      break;
    case 'theme':
      applyTheme(el.dataset.th);
      $$('.onb-theme').forEach((b) => b.classList.toggle('on', b === el));
      break;
    case 'pin':
      lock.mode = 'setup';
      lock.pin = lock.first = '';
      renderPad();
      break;
    case 'finish':
      hideLockOverlay();
      afterUnlock();
      break;
    case 'reset':
      await invoke('vault_reset').catch(() => {});
      onbWelcome();
      break;
    case 'cancel-reset':
      lock.mode = 'unlock';
      lock.pin = '';
      renderPad();
      break;
  }
}

/* glass bubbles fly from the lock screen onto the browser chrome */
function flyBubbles() {
  const targets = ['#island', '#address', '#btn-tabs', '#btn-ai', '#btn-menu'];
  const colors = ['var(--accent)', 'var(--accent-2)', '#a78bfa', '#fb7185', '#94ebeb'];
  targets.forEach((sel, i) => {
    const el = $(sel);
    if (!el) return;
    const r = el.getBoundingClientRect();
    const b = document.createElement('i');
    b.className = 'fly';
    const size = 54;
    b.style.cssText = `--c:${colors[i]};left:${window.innerWidth / 2 - size / 2}px;top:${window.innerHeight / 2 - size / 2}px;width:${size}px;height:${size}px`;
    document.body.appendChild(b);
    const dx = r.left + r.width / 2 - window.innerWidth / 2;
    const dy = r.top + r.height / 2 - window.innerHeight / 2;
    b.animate(
      [
        { transform: 'translate(0,0) scale(1)', opacity: 0.9 },
        { transform: `translate(${dx * 0.6}px,${dy * 0.6 - 40}px) scale(0.9)`, opacity: 0.9, offset: 0.6 },
        { transform: `translate(${dx}px,${dy}px) scale(0.2)`, opacity: 0 },
      ],
      { duration: 700 + i * 90, easing: 'cubic-bezier(.3,.7,.2,1)', delay: i * 50 }
    ).onfinish = () => {
      b.remove();
      el.classList.add('landed');
      setTimeout(() => el.classList.remove('landed'), 400);
    };
  });
}
