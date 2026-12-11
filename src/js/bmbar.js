// Bookmarks bar: every bookmark is its own little glass bubble in a row under
// the address bar. Hidden while there are no bookmarks (and in private windows).
let bmbarSeq = 0;
let bmbarSig = '';

async function bmbarRefresh() {
  const bar = document.getElementById('bmbar');
  const app = document.querySelector('.app');
  if (!bar || IS_PRIVATE || isLocked()) return;
  const seq = ++bmbarSeq;
  const list = await call('bookmarks_list').catch(() => []);
  if (seq !== bmbarSeq) return;
  // Unchanged list: keep the bubbles. Rebuilding them here would swallow a
  // click: the UI regains focus on mousedown (refresh on 'focus'), and the
  // bubble under the pointer would be replaced before the click lands.
  const sig = JSON.stringify((list || []).map((b) => [b.url, b.title]));
  if (sig === bmbarSig && bar.children.length && !bar.querySelector('.bm-edit')) return;
  if (bmbarDragged || bar.querySelector('.bm-edit')) return;
  bmbarSig = sig;
  bar.innerHTML = '';
  (list || []).forEach((b) => {
    const el = document.createElement('button');
    el.type = 'button';
    el.className = 'bm-bubble';
    el.dataset.url = b.url;
    el.dataset.title = b.title || '';
    el.title = `${b.title || ''}\n${b.url}`;
    const host = hostOf(b.url);
    const fav = document.createElement('span');
    fav.className = 'bm-fav';
    const img = new Image();
    img.alt = '';
    img.src = `https://icons.duckduckgo.com/ip3/${host}.ico`;
    img.onerror = () => { fav.innerHTML = popbroIcon('globe'); };
    fav.appendChild(img);
    const title = document.createElement('span');
    title.className = 'bm-name';
    title.textContent = b.title || host;
    el.append(fav, title);
    el.addEventListener('click', () => { if (!bmbarDragged) navigate(b.url); });
    el.addEventListener('auxclick', (e) => { if (e.button === 1) { e.preventDefault(); newTab(b.url); } });
    bar.appendChild(el);
  });
  const show = bar.children.length > 0;
  bar.hidden = !show;
  app.classList.toggle('has-bm', show);
  bmbarResync();
}

/* The bar changes the page area's height. During the start-up animation the
   viewport is transformed (its rect is scaled), so measure again once it ends. */
function bmbarResync() {
  if (typeof syncViewport !== 'function') return;
  const root = document.documentElement;
  const settled = () => !root.classList.contains('assembling') && !root.classList.contains('locked');
  if (settled()) { requestAnimationFrame(syncViewport); return; }
  const mo = new MutationObserver(() => {
    if (!settled()) return;
    mo.disconnect();
    setTimeout(syncViewport, 600);
  });
  mo.observe(root, { attributes: true, attributeFilter: ['class'] });
}

/* Inline editor: the bubble turns into a small form right in the bar (the
   bar sits above the page, so nothing has to hide the page for it). */
function bmbarEdit(url) {
  const bar = document.getElementById('bmbar');
  const el = [...bar.querySelectorAll('.bm-bubble')].find((b) => b.dataset.url === url);
  if (!el) return;
  bar.querySelector('.bm-edit')?.remove();
  bar.querySelectorAll('.bm-bubble[hidden]').forEach((b) => { b.hidden = false; });
  const form = document.createElement('form');
  form.className = 'bm-edit';
  form.innerHTML = `<input class="bm-in-name" type="text" spellcheck="false" />
    <input class="bm-in-url" type="text" spellcheck="false" />
    <button type="submit" class="bm-ok"></button><button type="button" class="bm-no"></button>`;
  const [name, addr] = form.querySelectorAll('input');
  name.value = el.dataset.title; name.placeholder = tr('ctx.bmName');
  addr.value = url; addr.placeholder = tr('ctx.bmUrl');
  form.querySelector('.bm-ok').innerHTML = popbroIcon('check');
  form.querySelector('.bm-no').innerHTML = popbroIcon('close');
  const close = () => { form.remove(); el.hidden = false; };
  form.querySelector('.bm-no').onclick = close;
  form.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.key === 'Escape') close(); });
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    const target = /^https?:\/\//i.test(addr.value.trim()) ? addr.value.trim() : 'https://' + addr.value.trim();
    try {
      await call('bookmark_update', { oldUrl: url, title: name.value, url: target });
      form.remove();
      document.dispatchEvent(new Event('popbro-bookmarks-changed'));
      if (typeof syncBookmarkStar === 'function') { starUrl = null; syncBookmarkStar(); }
    } catch (err) { shake(form); return; }
  });
  el.hidden = true;
  el.after(form);
  name.focus();
  name.select();
}

async function bmbarRemove(url) {
  await call('bookmark_remove', { url }).catch(() => {});
  document.dispatchEvent(new Event('popbro-bookmarks-changed'));
  if (typeof syncBookmarkStar === 'function') { starUrl = null; syncBookmarkStar(); }
}

/* Drag & drop: pull a bubble sideways between others; the new order is saved. */
let bmbarDragged = false;
function bmbarDragSetup(bar) {
  bar.addEventListener('pointerdown', (e) => {
    const el = e.target.closest('.bm-bubble');
    if (!el || e.button !== 0) return;
    const x0 = e.clientX;
    let on = false;
    bmbarDragged = false;
    const move = (ev) => {
      if (!on) {
        if (Math.abs(ev.clientX - x0) < 6) return;
        on = true;
        bmbarDragged = true;
        el.setPointerCapture(e.pointerId);
        el.classList.add('bm-dragging');
        bar.classList.add('bm-sorting');
      }
      el.style.transform = `translateX(${ev.clientX - x0 - (el.offsetLeft - el._start)}px)`;
      // swap with the neighbour the pointer is over
      const others = [...bar.querySelectorAll('.bm-bubble:not(.bm-dragging):not([hidden])')];
      for (const o of others) {
        const r = o.getBoundingClientRect();
        if (ev.clientX > r.left && ev.clientX < r.right) {
          const before = ev.clientX < r.left + r.width / 2;
          const ref = before ? o : o.nextSibling;
          if (ref !== el && ref !== el.nextSibling) {
            bar.insertBefore(el, ref);
            el.style.transform = `translateX(${ev.clientX - x0 - (el.offsetLeft - el._start)}px)`;
          }
          break;
        }
      }
    };
    const up = () => {
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerup', up);
      if (!on) return;
      el.classList.remove('bm-dragging');
      bar.classList.remove('bm-sorting');
      el.style.transform = '';
      const urls = [...bar.querySelectorAll('.bm-bubble')].map((b) => b.dataset.url);
      call('bookmarks_reorder', { urls }).catch((err) => console.warn('reorder', err));
      setTimeout(() => { bmbarDragged = false; }, 0);
    };
    el._start = el.offsetLeft;
    document.addEventListener('pointermove', move);
    document.addEventListener('pointerup', up);
  });
}

function bmbarClear() {
  const bar = document.getElementById('bmbar');
  bmbarSig = '';
  bar.innerHTML = '';
  bar.hidden = true;
  document.querySelector('.app').classList.remove('has-bm');
}

(() => {
  const bar = document.getElementById('bmbar');
  bmbarDragSetup(bar);
  bar.addEventListener('wheel', (e) => {
    if (bar.scrollWidth <= bar.clientWidth) return;
    bar.scrollLeft += e.deltaY || e.deltaX;
    e.preventDefault();
  }, { passive: false });
  let wasLocked = isLocked();
  new MutationObserver(() => {
    const locked = isLocked();
    if (wasLocked && !locked) setTimeout(bmbarRefresh, 400);
    if (!wasLocked && locked) bmbarClear();
    wasLocked = locked;
  }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
  // bookmarks may change elsewhere (menu, settings page, import)
  document.getElementById('btn-menu').addEventListener('click', () => setTimeout(bmbarRefresh, 300));
  window.addEventListener('focus', () => bmbarRefresh());
  document.addEventListener('popbro-bookmarks-changed', bmbarRefresh);
  if (!isLocked()) bmbarRefresh();
})();
