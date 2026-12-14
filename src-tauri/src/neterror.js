// PopBro error page + mini game "Signal Hop". Self-contained: runs either
// injected into WebView2's own error page (ExecuteScript) or as the script of
// a page shown with NavigateToString. Placeholder __CFG__ = {mode,url,kind}.
(function (cfg) {
  if (window.__pbErr) return 'ok';
  window.__pbErr = 1;
  const de = /^de\b/i.test(navigator.language || '');
  const host = (() => { try { return new URL(cfg.url).host; } catch (e) { return cfg.url || ''; } })();
  const T = de ? {
    offline: ['Keine Internetverbindung', 'Prüfe WLAN oder Netzwerkkabel. Sobald du wieder online bist, lädt PopBro die Seite von selbst neu.'],
    dns: ['Seite nicht gefunden', 'Die Adresse {h} lässt sich nicht finden. Vielleicht ein Tippfehler, oder der DNS-Server antwortet gerade nicht.'],
    timeout: ['Zeitüberschreitung', '{h} hat zu lange nicht geantwortet. Die Seite ist vielleicht überlastet.'],
    refused: ['Verbindung abgelehnt', '{h} lässt gerade keine Verbindung zu. Die Seite ist vielleicht offline.'],
    reset: ['Verbindung unterbrochen', 'Die Verbindung zu {h} ist abgebrochen. Versuch es gleich noch einmal.'],
    cert: ['Unsichere Verbindung', 'Das Sicherheitszertifikat von {h} ist ungültig. PopBro hat die Seite zu deinem Schutz nicht geöffnet.'],
    proxy: ['Proxy-Fehler', 'Der Proxy-Server antwortet nicht oder verlangt eine Anmeldung.'],
    other: ['Seite konnte nicht geladen werden', '{h} ist gerade nicht erreichbar.'],
    retry: 'Erneut versuchen', game: 'Signal Hop', start: 'Leertaste, ↑ oder Klick zum Starten',
    over: 'Verbindung verloren! Nochmal mit Leertaste', best: 'Rekord', title: 'Signal Hop · Minispiel',
    hint: 'Springen: Leertaste / ↑ / Klick · Doppelsprung möglich · Sammle WLAN-Signale',
    game2: 'Datenstrom', hint2: 'Lenken: Pfeiltasten / WASD / Wischen · Sammle Signale, meide Wände und dich selbst', start2: 'Pfeiltaste oder Klick zum Starten', over2: 'Datenstrom gerissen! Pfeiltaste zum Neustart', switch: 'Anderes Spiel',
  } : {
    offline: ['No internet connection', 'Check your Wi-Fi or network cable. PopBro reloads the page by itself as soon as you are back online.'],
    dns: ['Site not found', 'The address {h} could not be found. Maybe a typo, or the DNS server is not answering.'],
    timeout: ['Timed out', '{h} took too long to respond. The site may be overloaded.'],
    refused: ['Connection refused', '{h} is not accepting connections right now. The site may be down.'],
    reset: ['Connection interrupted', 'The connection to {h} was cut. Try again in a moment.'],
    cert: ['Insecure connection', 'The security certificate of {h} is invalid. PopBro did not open the page to protect you.'],
    proxy: ['Proxy error', 'The proxy server is not answering or wants you to sign in.'],
    other: ['Page could not be loaded', '{h} cannot be reached right now.'],
    retry: 'Try again', game: 'Signal Hop', start: 'Space, ↑ or click to start',
    over: 'Signal lost! Space to retry', best: 'Best', title: 'Signal Hop · mini game',
    hint: 'Jump: Space / ↑ / click · double jump allowed · collect Wi-Fi signals',
    game2: 'Data Stream', hint2: 'Steer: arrow keys / WASD / swipe · collect signals, avoid walls and yourself', start2: 'Arrow key or click to start', over2: 'Stream broken! Arrow key to retry', switch: 'Other game',
  };
  const game = cfg.mode === 'game';
  const msg = T[cfg.kind] || T.other;
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

  const css = `
  html,body{margin:0;height:100%;background:#16161d;color:#e8e8f0;font:15px/1.5 "Segoe UI Variable","Segoe UI",system-ui,sans-serif}
  body{display:flex;align-items:center;justify-content:center;overflow:hidden}
  body::before{content:"";position:fixed;inset:-20%;background:radial-gradient(40% 40% at 25% 30%,#2bd4c433,transparent 70%),radial-gradient(40% 40% at 75% 70%,#8b5cf633,transparent 70%),radial-gradient(30% 30% at 60% 20%,#f59e0b22,transparent 70%);filter:blur(30px);z-index:-1}
  .pb-card{width:min(680px,92vw);padding:30px 32px 24px;border-radius:28px;background:rgba(255,255,255,.06);border:1px solid rgba(255,255,255,.12);box-shadow:0 20px 60px rgba(0,0,0,.45),inset 0 1px 0 rgba(255,255,255,.12);backdrop-filter:blur(22px)}
  .pb-icon{width:54px;height:54px;border-radius:18px;display:grid;place-items:center;background:linear-gradient(135deg,#2bd4c4,#8b5cf6 55%,#ec4899 80%,#f59e0b);box-shadow:0 8px 24px #8b5cf655;margin-bottom:14px}
  .pb-icon svg{width:30px;height:30px;stroke:#fff;fill:none;stroke-width:2.2;stroke-linecap:round}
  h1{margin:0 0 6px;font-size:24px;font-weight:650;letter-spacing:-.01em}
  p{margin:0 0 4px;color:#b8b8c8}
  .pb-url{font-size:12.5px;color:#8a8aa0;word-break:break-all;margin-top:6px}
  .pb-row{display:flex;gap:10px;margin:18px 0 18px;flex-wrap:wrap}
  .pb-btn{appearance:none;border:0;border-radius:999px;padding:9px 20px;font:inherit;font-weight:600;cursor:pointer;color:#fff;background:linear-gradient(135deg,#2bd4c4,#8b5cf6);box-shadow:0 6px 18px #2bd4c444}
  .pb-btn:hover{filter:brightness(1.1)}
  .pb-game{position:relative;border-radius:18px;overflow:hidden;background:rgba(0,0,0,.25);border:1px solid rgba(255,255,255,.08)}
  .pb-game canvas{display:block;width:100%;height:170px;cursor:pointer}
  .pb-gh{display:flex;justify-content:space-between;align-items:baseline;margin:0 2px 8px}
  .pb-gh b{font-size:14px;background:linear-gradient(90deg,#2bd4c4,#ec4899,#f59e0b);-webkit-background-clip:text;background-clip:text;color:transparent}
  .pb-gh span{font-size:12px;color:#8a8aa0}`;
  const icon = game
    ? '<svg viewBox="0 0 24 24"><path d="M2 9a15 15 0 0 1 20 0M5.5 12.5a10 10 0 0 1 13 0M9 16a5 5 0 0 1 6 0"/><circle cx="12" cy="19.5" r="1" fill="#fff"/></svg>'
    : '<svg viewBox="0 0 24 24"><path d="M2 9a15 15 0 0 1 20 0M5.5 12.5a10 10 0 0 1 13 0M9 16a5 5 0 0 1 6 0M3 3l18 18"/></svg>';
  const head = game
    ? `<h1>${esc(T.title)}</h1><p>${esc(T.hint)}</p>`
    : `<h1>${esc(msg[0])}</h1><p>${esc(msg[1]).replace('{h}', '<b>' + esc(host) + '</b>')}</p><div class="pb-url">${esc(cfg.url || '')}</div>
       <div class="pb-row"><button class="pb-btn" id="pb-retry">${esc(T.retry)}</button></div>`;
  document.title = game ? T.title : msg[0];
  const root = document.documentElement;
  root.innerHTML = `<head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"></head>
    <body><div class="pb-card"><div class="pb-icon">${icon}</div>${head}
    <div class="pb-gh"${game ? ' style="margin-top:16px"' : ''}><b id="pb-gt" style="cursor:pointer" title="${esc(T.switch)}">${esc(T.game)}</b><span id="pb-best"></span></div>
    <div class="pb-game"><canvas id="pb-c"></canvas></div></div></body>`;
  document.title = game ? T.title : msg[0];
  const st = document.createElement('style');
  st.textContent = css;
  document.head.appendChild(st);
  // styles blocked (e.g. by the error page's CSP)? -> the caller falls back
  if (getComputedStyle(document.body).display !== 'flex') return 'nostyle';

  const retry = () => { if (cfg.url) location.href = cfg.url; };
  const rb = document.getElementById('pb-retry');
  if (rb) rb.onclick = retry;
  if (!game && cfg.kind !== 'cert') window.addEventListener('online', () => setTimeout(retry, 600));

  /* ---------------------------------------------------------- Signal Hop */
  const cv = document.getElementById('pb-c');
  const cx = cv.getContext('2d');
  const H = 168, GROUND = 140, COLORS = ['#2bd4c4', '#8b5cf6', '#ec4899', '#f59e0b'];
  let W = 600, dpr = 1;
  const fit = () => { dpr = window.devicePixelRatio || 1; W = cv.clientWidth || 600; cv.width = W * dpr; cv.height = H * dpr; cx.setTransform(dpr, 0, 0, dpr, 0, 0); };
  fit();
  window.addEventListener('resize', fit);
  let best = 0, mode = 0, sbest = 0; // mode 0 = Signal Hop, 1 = Data Stream
  try { best = +localStorage.getItem('pbSignalHop') || 0; sbest = +localStorage.getItem('pbDataStream') || 0; mode = Math.random() < 0.5 ? 0 : 1; } catch (e) { /* opaque origin */ }
  const bestEl = document.getElementById('pb-best');
  const gt = document.getElementById('pb-gt');
  const showBest = () => { const b = mode ? sbest : best; bestEl.textContent = b ? T.best + ': ' + b : ''; gt.textContent = mode ? T.game2 : T.game; };
  showBest();

  let state = 'idle', p, obs, bits, sparks, speed, score, t, spawnIn, last = 0;
  function reset() {
    p = { y: GROUND, vy: 0, jumps: 0, sq: 0 };
    obs = []; bits = []; sparks = []; speed = 5; score = 0; t = 0; spawnIn = 60;
  }
  reset();
  function jump() {
    if (mode) { snKey(-1); return; }
    if (state !== 'run') { reset(); state = 'run'; return; }
    if (p.jumps < 2) { p.vy = p.jumps ? -9 : -11; p.jumps++; p.sq = 1; }
  }
  const keyJump = (e) => {
    if (mode && /^(Arrow(Up|Down|Left|Right)|Key[WASD])$/.test(e.code) && !/INPUT|TEXTAREA|BUTTON/.test((e.target && e.target.tagName) || '')) { e.preventDefault(); snKey(e.code); return; }
    if (mode) return;
    if (e.code === 'Space' || e.code === 'ArrowUp' || e.code === 'KeyW') {
      if (!e.target || !/INPUT|TEXTAREA|BUTTON/.test(e.target.tagName)) { e.preventDefault(); jump(); }
    }
  };
  window.addEventListener('keydown', keyJump, true);
  let sw = null;
  cv.addEventListener('pointerdown', (e) => { e.preventDefault(); sw = { x: e.clientX, y: e.clientY }; if (!mode) jump(); });
  cv.addEventListener('pointerup', (e) => {
    if (!mode || !sw) return;
    const dx = e.clientX - sw.x, dy = e.clientY - sw.y; sw = null;
    if (Math.abs(dx) + Math.abs(dy) < 20) snKey(-1);
    else snKey(Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? 'ArrowRight' : 'ArrowLeft') : (dy > 0 ? 'ArrowDown' : 'ArrowUp'));
  });
  gt.onclick = () => { mode = 1 - mode; state = 'idle'; sn.state = 'idle'; reset(); snReset(); showBest(); const pe = document.querySelector('.pb-card > p'); if (pe && game) pe.textContent = mode ? T.hint2 : T.hint; };
  if (game && mode) { const pe = document.querySelector('.pb-card > p'); if (pe) pe.textContent = T.hint2; }
  showBest();

  /* --------------------------------------------------------- Data Stream */
  const CS = 14, ROWS = 12;
  const sn = { state: 'idle' };
  let snake, dir, nd, food, acc = 0, ssc = 0;
  function snReset() {
    const cols = Math.floor(W / CS);
    snake = [{ x: 5, y: 6 }, { x: 4, y: 6 }, { x: 3, y: 6 }]; dir = { x: 1, y: 0 }; nd = dir; ssc = 0; sn.cols = cols; placeFood();
  }
  function placeFood() {
    for (let i = 0; i < 200; i++) {
      const f = { x: Math.floor(Math.random() * sn.cols), y: Math.floor(Math.random() * ROWS) };
      if (!snake.some((s) => s.x === f.x && s.y === f.y)) { food = f; return; }
    }
  }
  const DIRS = { ArrowUp: [0, -1], KeyW: [0, -1], ArrowDown: [0, 1], KeyS: [0, 1], ArrowLeft: [-1, 0], KeyA: [-1, 0], ArrowRight: [1, 0], KeyD: [1, 0] };
  function snKey(k) {
    if (sn.state !== 'run') { snReset(); sn.state = 'run'; acc = 0; }
    const d = DIRS[k];
    if (d && !(d[0] === -dir.x && d[1] === -dir.y)) nd = { x: d[0], y: d[1] };
  }
  function snStep() {
    dir = nd;
    const h = { x: snake[0].x + dir.x, y: snake[0].y + dir.y };
    if (h.x < 0 || h.y < 0 || h.x >= sn.cols || h.y >= ROWS || snake.some((s) => s.x === h.x && s.y === h.y)) {
      sn.state = 'over'; burst(h.x * CS + 7, h.y * CS + 7, '#ec4899');
      if (ssc > sbest) { sbest = ssc; try { localStorage.setItem('pbDataStream', ssc); } catch (e) { /* ignore */ } showBest(); }
      return;
    }
    snake.unshift(h);
    if (h.x === food.x && h.y === food.y) { ssc += 10; burst(h.x * CS + 7, h.y * CS + 7, '#2bd4c4'); placeFood(); } else snake.pop();
  }
  function snDraw() {
    cx.clearRect(0, 0, W, H);
    cx.fillStyle = 'rgba(255,255,255,.05)';
    for (let x = 0; x < sn.cols; x++) for (let y = 0; y < ROWS; y++) cx.fillRect(x * CS + 6, y * CS + 6, 2, 2);
    wifi(food.x * CS + 7, food.y * CS + 5, 0.9, '#2bd4c4');
    snake.forEach((s, i) => {
      cx.fillStyle = COLORS[(Math.floor(i / 2)) % 4]; cx.globalAlpha = Math.max(1 - i * 0.02, 0.45);
      cx.beginPath(); cx.arc(s.x * CS + 7, s.y * CS + 7, i ? 5.5 : 6.8, 0, 7); cx.fill();
    });
    cx.globalAlpha = 1;
    sparks.forEach((s) => { s.x += s.vx; s.y += s.vy; s.vy += 0.25; s.life--; cx.globalAlpha = Math.max(s.life / 30, 0); cx.fillStyle = s.c; cx.fillRect(s.x, s.y, 3, 3); });
    cx.globalAlpha = 1; sparks = sparks.filter((s) => s.life > 0);
    cx.fillStyle = '#e8e8f0'; cx.font = '600 13px Segoe UI,sans-serif'; cx.textAlign = 'right';
    cx.fillText(String(ssc).padStart(5, '0'), W - 14, 22);
    if (sn.state !== 'run') { cx.textAlign = 'center'; cx.font = '600 14px Segoe UI,sans-serif'; cx.fillStyle = 'rgba(232,232,240,.9)'; cx.fillText(sn.state === 'over' ? T.over2 : T.start2, W / 2, 84); }
    cx.textAlign = 'left';
  }
  snReset();

  function spawn() {
    const r = Math.random();
    if (score > 300 && r < 0.25) obs.push({ x: W + 20, y: GROUND - 58 - Math.random() * 20, w: 34, h: 18, cloud: 1 });
    else { const n = r > 0.8 ? 2 : 1; for (let i = 0; i < n; i++) obs.push({ x: W + 20 + i * 22, y: GROUND - 26, w: 18, h: 26 }); }
    if (Math.random() < 0.55) bits.push({ x: W + 90 + Math.random() * 80, y: GROUND - 50 - Math.random() * 50 });
    spawnIn = 50 + Math.random() * 60 - Math.min(speed * 2, 25);
  }
  function burst(x, y, c) { for (let i = 0; i < 14; i++) sparks.push({ x, y, vx: (Math.random() - 0.5) * 6, vy: (Math.random() - 0.8) * 5, life: 30, c }); }

  function step() {
    t++;
    speed = Math.min(5 + t / 600, 12);
    score += speed / 10;
    p.vy += 0.6; p.y += p.vy; p.sq *= 0.85;
    if (p.y >= GROUND) { if (p.vy > 3) p.sq = -1; p.y = GROUND; p.vy = 0; p.jumps = 0; }
    if (--spawnIn <= 0) spawn();
    obs.forEach((o) => { o.x -= speed * (o.cloud ? 1.15 : 1); });
    bits.forEach((b) => { b.x -= speed; });
    obs = obs.filter((o) => o.x > -40); bits = bits.filter((b) => b.x > -20 && !b.got);
    const px = 70, py = p.y - 11, pr = 10;
    for (const o of obs) {
      const nx = Math.max(o.x, Math.min(px, o.x + o.w)), ny = Math.max(o.y, Math.min(py, o.y + o.h));
      if ((px - nx) ** 2 + (py - ny) ** 2 < (pr - 2) ** 2) {
        state = 'over'; burst(px, py, '#ec4899');
        const s = Math.floor(score);
        if (s > best) { best = s; try { localStorage.setItem('pbSignalHop', s); } catch (e) { /* ignore */ } showBest(); }
        return;
      }
    }
    for (const b of bits) if (Math.abs(b.x - px) < 18 && Math.abs(b.y - py) < 18) { b.got = 1; score += 25; burst(b.x, b.y, '#2bd4c4'); }
  }

  function wifi(x, y, s, c) {
    cx.strokeStyle = c; cx.lineWidth = 2.2 * s; cx.lineCap = 'round';
    for (let i = 1; i <= 3; i++) { cx.beginPath(); cx.arc(x, y + 4 * s, i * 4.5 * s, -Math.PI * 0.78, -Math.PI * 0.22); cx.stroke(); }
    cx.fillStyle = c; cx.beginPath(); cx.arc(x, y + 4 * s, 1.6 * s, 0, 7); cx.fill();
  }
  function draw() {
    cx.clearRect(0, 0, W, H);
    // ground: a network cable with moving packets
    cx.strokeStyle = 'rgba(255,255,255,.18)'; cx.lineWidth = 2;
    cx.beginPath(); cx.moveTo(0, GROUND + 1); cx.lineTo(W, GROUND + 1); cx.stroke();
    cx.fillStyle = 'rgba(255,255,255,.12)';
    const off = (t * speed) % 40;
    for (let x = -off; x < W; x += 40) cx.fillRect(x, GROUND + 8, 14, 2);
    // collectables
    bits.forEach((b) => wifi(b.x, b.y, 1, '#2bd4c4'));
    // obstacles: broken plugs + lag clouds
    obs.forEach((o) => {
      if (o.cloud) {
        cx.fillStyle = '#8b5cf6cc';
        cx.beginPath(); cx.ellipse(o.x + 10, o.y + 11, 10, 8, 0, 0, 7); cx.ellipse(o.x + 22, o.y + 8, 12, 9, 0, 0, 7); cx.ellipse(o.x + 30, o.y + 12, 7, 6, 0, 0, 7); cx.fill();
        cx.fillStyle = '#fff'; cx.font = 'bold 9px Segoe UI,sans-serif'; cx.fillText('LAG', o.x + 11, o.y + 14);
      } else {
        const g = cx.createLinearGradient(0, o.y, 0, o.y + o.h);
        g.addColorStop(0, '#f59e0b'); g.addColorStop(1, '#ec4899');
        cx.fillStyle = g;
        cx.beginPath(); cx.roundRect ? cx.roundRect(o.x, o.y + 6, o.w, o.h - 6, 4) : cx.rect(o.x, o.y + 6, o.w, o.h - 6); cx.fill();
        cx.fillRect(o.x + 4, o.y, 3, 7); cx.fillRect(o.x + o.w - 7, o.y, 3, 7);
        cx.strokeStyle = '#16161d'; cx.lineWidth = 2; cx.beginPath();
        cx.moveTo(o.x + 5, o.y + 13); cx.lineTo(o.x + o.w - 5, o.y + o.h - 4); cx.moveTo(o.x + o.w - 5, o.y + 13); cx.lineTo(o.x + 5, o.y + o.h - 4); cx.stroke();
      }
    });
    // player: glass bubble in logo colours (squash on jump / land)
    if (state !== 'over' || t % 10 < 6) {
      const px = 70, py = p.y - 11, sx = 1 - p.sq * 0.15, sy = 1 + p.sq * 0.15;
      cx.save(); cx.translate(px, py); cx.rotate(t * speed * 0.02); cx.scale(sx, sy);
      const g = cx.createLinearGradient(-11, -11, 11, 11);
      COLORS.forEach((c, i) => g.addColorStop(i / 3, c));
      cx.fillStyle = g; cx.beginPath(); cx.arc(0, 0, 11, 0, 7); cx.fill();
      cx.restore();
      cx.fillStyle = 'rgba(255,255,255,.55)'; cx.beginPath(); cx.ellipse(px - 4, py - 5, 4, 2.5, -0.6, 0, 7); cx.fill();
    }
    sparks.forEach((s) => { s.x += s.vx; s.y += s.vy; s.vy += 0.25; s.life--; cx.globalAlpha = Math.max(s.life / 30, 0); cx.fillStyle = s.c; cx.fillRect(s.x, s.y, 3, 3); });
    cx.globalAlpha = 1; sparks = sparks.filter((s) => s.life > 0);
    // HUD
    cx.fillStyle = '#e8e8f0'; cx.font = '600 13px Segoe UI,sans-serif'; cx.textAlign = 'right';
    cx.fillText(String(Math.floor(score)).padStart(5, '0'), W - 14, 22); cx.textAlign = 'center';
    if (state !== 'run') {
      cx.fillStyle = 'rgba(232,232,240,.85)'; cx.font = '600 14px Segoe UI,sans-serif';
      cx.fillText(state === 'over' ? T.over : T.start, W / 2, 62);
      if (state === 'idle') wifi(W / 2, 86, 1.6, COLORS[Math.floor(Date.now() / 400) % 4]);
    }
    cx.textAlign = 'left';
  }
  function loop(now) {
    if (!cv.isConnected) return;
    if (now - last > 1000) last = now - 16; // tab was hidden
    if (mode) {
      if (sn.state === 'run') { acc += now - (last || now); if (acc > 500) acc = 0; while (acc >= 110) { snStep(); acc -= 110; if (sn.state !== 'run') break; } }
      last = now; snDraw(); requestAnimationFrame(loop); return;
    }
    while (state === 'run' && now - last >= 16) { step(); last += 16.67; }
    if (state !== 'run') last = now;
    draw();
    requestAnimationFrame(loop);
  }
  requestAnimationFrame(loop);
  /* ------------------------------------------- crawling snake -> minigame */
  (function crawler() {
    const N = 9, dots = [];
    const wrap = document.createElement('div');
    wrap.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:5';
    for (let i = 0; i < N; i++) {
      const d = document.createElement('div');
      const r = i ? 8 - i * 0.4 : 11;
      d.style.cssText = `position:absolute;left:0;top:0;width:${r * 2}px;height:${r * 2}px;margin:${-r}px 0 0 ${-r}px;border-radius:50%;background:${COLORS[Math.floor(i / 2) % 4]};box-shadow:0 0 10px ${COLORS[Math.floor(i / 2) % 4]}88;will-change:transform`;
      if (!i) { d.style.pointerEvents = 'auto'; d.style.cursor = 'pointer'; d.style.padding = '8px'; d.style.margin = `${-r - 8}px 0 0 ${-r - 8}px`; d.style.backgroundClip = 'content-box'; d.title = ''; }
      wrap.appendChild(d); dots.push(d);
    }
    // eyes on the head
    dots[0].innerHTML = '<i style="position:absolute;left:16px;top:11px;width:4px;height:4px;border-radius:50%;background:#16161d"></i><i style="position:absolute;left:16px;top:20px;width:4px;height:4px;border-radius:50%;background:#16161d"></i>';
    document.body.appendChild(wrap);
    let hx = -30, ph = 0, flying = false, trail = [];
    const baseY = () => Math.max(window.innerHeight - 40, 80);
    function frame() {
      if (!wrap.isConnected) return;
      if (!flying) {
        hx += 1.6; ph += 0.07;
        if (hx > window.innerWidth + 140) hx = -30;
        const y = baseY() + Math.sin(ph * 2) * 9;
        trail.unshift({ x: hx, y }); if (trail.length > N * 9) trail.pop();
        dots.forEach((d, i) => { const q = trail[Math.min(i * 6, trail.length - 1)] || { x: hx, y }; d.style.transform = `translate(${q.x}px,${q.y}px)`; });
      }
      requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
    dots[0].addEventListener('click', () => {
      if (flying) return;
      flying = true;
      const cr = cv.getBoundingClientRect();
      const tx = cr.left + 5 * CS + 7, ty = cr.top + 6 * CS + 7; // start cell of the game
      dots.forEach((d, i) => {
        const from = trail[Math.min(i * 6, trail.length - 1)] || { x: hx, y: baseY() };
        const mx = (from.x + tx) / 2 + 80, my = Math.min(from.y, ty) - 120;
        const tgt = { x: cr.left + (5 - i) * CS + 7, y: ty };
        d.animate([
          { transform: `translate(${from.x}px,${from.y}px) scale(1)` },
          { transform: `translate(${mx}px,${my}px) scale(1.5) rotate(180deg)`, offset: 0.55 },
          { transform: `translate(${tgt.x}px,${tgt.y}px) scale(.7)` },
        ], { duration: 900, delay: i * 70, easing: 'cubic-bezier(.45,.05,.3,1)', fill: 'forwards' });
      });
      setTimeout(() => {
        wrap.remove();
        if (!mode) { mode = 1; sn.state = 'idle'; showBest(); const pe = document.querySelector('.pb-card > p'); if (pe && game) pe.textContent = T.hint2; }
        snReset(); sn.state = 'idle';
        cv.animate([{ boxShadow: '0 0 0 0 #2bd4c4' }, { boxShadow: '0 0 0 14px #2bd4c400' }], { duration: 600 });
        burst(5 * CS + 7, 6 * CS + 7, '#2bd4c4');
      }, 900 + N * 70);
    });
  })();
  return 'ok';
})(__CFG__);
