// PopBro reader mode: toggled inside the page (tab_reader). Finds the main
// text, shows it in a calm full-screen layer (closed shadow root, so page CSS
// can't touch it). Esc or the × closes it; A− / A+ change the font size.
(() => {
  const ID = '__popbro_reader';
  const old = document.getElementById(ID);
  if (old) { old.remove(); document.documentElement.style.overflow = old.dataset.ov || ''; return; }

  const textLen = (el) => (el.innerText || '').trim().length;
  // candidate = element with the most paragraph text directly below it
  let best = document.querySelector('#mw-content-text .mw-parser-output, [itemprop="articleBody"], article, main, [role="main"]');
  if (!best || textLen(best) < 600) {
    const score = new Map();
    document.querySelectorAll('p').forEach((p) => {
      const n = textLen(p);
      if (n < 40) return;
      [p.parentElement, p.parentElement && p.parentElement.parentElement].forEach((el, i) => {
        if (el) score.set(el, (score.get(el) || 0) + (i ? n / 2 : n));
      });
    });
    let top = 0;
    score.forEach((v, el) => { if (v > top) { top = v; best = el; } });
  }
  if (!best) best = document.body;

  const clone = best.cloneNode(true);
  clone.querySelectorAll('.mw-editsection, .mw-jump-link, .navbox, .noprint, .reference, .mw-empty-elt, [role="navigation"], script, style, noscript, iframe, form, button, input, select, textarea, nav, aside, footer, header, svg, canvas, video, audio, [aria-hidden="true"], [hidden]').forEach((e) => e.remove());
  clone.querySelectorAll('*').forEach((e) => {
    [...e.attributes].forEach((a) => {
      const keep = (e.tagName === 'A' && a.name === 'href') || (e.tagName === 'IMG' && (a.name === 'src' || a.name === 'alt'));
      if (!keep) e.removeAttribute(a.name);
    });
    if (e.tagName === 'A') { e.target = '_blank'; e.rel = 'noopener'; }
    if (e.tagName === 'IMG' && !/^https?:/.test(e.getAttribute('src') || '')) e.remove();
  });
  const minutes = Math.max(1, Math.round((clone.textContent || '').trim().split(/\s+/).length / 220));

  const host = document.createElement('div');
  host.id = ID;
  host.dataset.ov = document.documentElement.style.overflow;
  host.style.cssText = 'position:fixed;inset:0;z-index:2147483647;';
  const root = host.attachShadow({ mode: 'closed' });
  const dark = matchMedia('(prefers-color-scheme: dark)').matches;
  root.innerHTML = `<style>
    :host { all: initial; }
    .wrap { position: fixed; inset: 0; overflow-y: auto; background: ${dark ? '#16181d' : '#f6f2ea'}; color: ${dark ? '#e6e3dc' : '#26231e'};
      font: 400 var(--fs, 20px)/1.7 Georgia, 'Iowan Old Style', 'Times New Roman', serif; animation: in .35s ease; }
    @keyframes in { from { opacity: 0; transform: translateY(12px); } }
    .bar { position: sticky; top: 0; display: flex; gap: 6px; justify-content: flex-end; padding: 12px 18px;
      background: linear-gradient(${dark ? '#16181d' : '#f6f2ea'} 60%, transparent); font: 600 13px system-ui, sans-serif; }
    .bar button { border: 0; border-radius: 10px; padding: 7px 12px; cursor: pointer; font: inherit;
      background: ${dark ? '#262a32' : '#e8e1d4'}; color: inherit; }
    .bar button:hover { filter: brightness(1.12); }
    article { max-width: 700px; margin: 0 auto; padding: 0 24px 120px; }
    h1.t { font: 700 1.7em/1.25 system-ui, sans-serif; margin: 10px 0 6px; }
    .meta { font: 500 13px system-ui, sans-serif; opacity: .6; margin-bottom: 28px; }
    img { max-width: 100%; height: auto; border-radius: 10px; margin: 10px 0; }
    a { color: ${dark ? '#7fc8ff' : '#1d5fa8'}; }
    h2, h3 { font-family: system-ui, sans-serif; line-height: 1.3; }
    pre, code { white-space: pre-wrap; font-size: .85em; }
    blockquote { margin: 1em 0; padding-left: 1em; border-left: 3px solid currentColor; opacity: .85; }
  </style>
  <div class="wrap"><div class="bar"><button data-a="-">A−</button><button data-a="+">A+</button><button data-a="x">✕</button></div>
  <article><h1 class="t"></h1><div class="meta"></div><div class="body"></div></article></div>`;
  root.querySelector('h1.t').textContent = document.title;
  root.querySelector('.meta').textContent = [location.hostname, `~${minutes} min`].filter(Boolean).join(" · ");
  root.querySelector('.body').appendChild(clone);
  const wrap = root.querySelector('.wrap');
  let fs = 20;
  const close = () => { host.remove(); document.documentElement.style.overflow = host.dataset.ov || ''; removeEventListener('keydown', onKey, true); };
  const onKey = (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } };
  root.querySelector('.bar').addEventListener('click', (e) => {
    const a = e.target.closest('button')?.dataset.a;
    if (a === 'x') close();
    else if (a) { fs = Math.min(30, Math.max(14, fs + (a === '+' ? 2 : -2))); wrap.style.setProperty('--fs', fs + 'px'); }
  });
  addEventListener('keydown', onKey, true);
  document.documentElement.style.overflow = 'hidden';
  document.documentElement.appendChild(host);
  wrap.focus();
})();
