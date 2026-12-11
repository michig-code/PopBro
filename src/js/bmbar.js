// Bookmarks bar: every bookmark is its own little glass bubble in a row under
// the address bar. Hidden while there are no bookmarks (and in private windows).
let bmbarSeq = 0;

async function bmbarRefresh() {
  const bar = document.getElementById('bmbar');
  const app = document.querySelector('.app');
  if (!bar || IS_PRIVATE || isLocked()) return;
  const seq = ++bmbarSeq;
  const list = await call('bookmarks_list').catch(() => []);
  if (seq !== bmbarSeq) return;
  bar.innerHTML = '';
  (list || []).slice().sort((a, b) => a.added - b.added).forEach((b) => {
    const el = document.createElement('button');
    el.type = 'button';
    el.className = 'bm-bubble';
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
    el.addEventListener('click', () => navigate(b.url));
    el.addEventListener('auxclick', (e) => { if (e.button === 1) { e.preventDefault(); newTab(b.url); } });
    bar.appendChild(el);
  });
  const show = bar.children.length > 0;
  bar.hidden = !show;
  app.classList.toggle('has-bm', show);
  requestAnimationFrame(() => { if (typeof syncViewport === 'function') syncViewport(); });
}

function bmbarClear() {
  const bar = document.getElementById('bmbar');
  bar.innerHTML = '';
  bar.hidden = true;
  document.querySelector('.app').classList.remove('has-bm');
}

(() => {
  const bar = document.getElementById('bmbar');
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
