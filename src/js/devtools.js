// PopBro DevTools: PopBro's own developer tools, docked in the window (bottom
// or right). They talk to the page through the Chrome DevTools Protocol of
// the tab webview (Rust: devtools.rs). Panels: Elements (DOM tree, styles,
// computed, box model, edit as HTML), Console (logs, errors, live JS),
// Network (requests, headers, response), Storage (cookies, local/session
// storage) and Source (page source). The Edge DevTools are disabled.
registerStrings('de', {
  'dt.title': 'DevTools',
  'dt.elements': 'Elemente',
  'dt.console': 'Konsole',
  'dt.network': 'Netzwerk',
  'dt.storage': 'Speicher',
  'dt.source': 'Quelltext',
  'dt.pick': 'Element auf der Seite auswählen (Strg+Shift+C)',
  'dt.dockBottom': 'Unten andocken',
  'dt.dockRight': 'Rechts andocken',
  'dt.close': 'DevTools schließen (F12)',
  'dt.noPage': 'Diese Seite kann nicht untersucht werden. Öffne eine Webseite, um die DevTools zu nutzen.',
  'dt.styles': 'Stile',
  'dt.computed': 'Berechnet',
  'dt.box': 'Box-Modell',
  'dt.noSelection': 'Wähle ein Element im Baum oder auf der Seite aus.',
  'dt.editHtml': 'Als HTML bearbeiten',
  'dt.deleteNode': 'Element löschen',
  'dt.copyHtml': 'HTML kopieren',
  'dt.copySelector': 'Selektor kopieren',
  'dt.scrollIntoView': 'In den sichtbaren Bereich scrollen',
  'dt.save': 'Übernehmen',
  'dt.cancel': 'Abbrechen',
  'dt.inherited': 'Geerbt von',
  'dt.inlineStyle': 'element.style',
  'dt.filter': 'Filtern',
  'dt.clear': 'Leeren',
  'dt.all': 'Alle',
  'dt.errors': 'Fehler',
  'dt.warnings': 'Warnungen',
  'dt.info': 'Info',
  'dt.logs': 'Logs',
  'dt.evalPlaceholder': 'JavaScript ausführen … (Enter, Shift+Enter für neue Zeile)',
  'dt.navigated': 'Navigiert zu {url}',
  'dt.preserve': 'Log beibehalten',
  'dt.reloadHint': 'Die Netzwerk-Aufzeichnung läuft. Lade die Seite neu, um alle Anfragen zu sehen.',
  'dt.reload': 'Neu laden',
  'dt.name': 'Name',
  'dt.status': 'Status',
  'dt.type': 'Typ',
  'dt.size': 'Größe',
  'dt.time': 'Zeit',
  'dt.waterfall': 'Wasserfall',
  'dt.requests': '{n} Anfragen',
  'dt.transferred': '{size} übertragen',
  'dt.finish': 'Fertig: {time}',
  'dt.headers': 'Header',
  'dt.response': 'Antwort',
  'dt.general': 'Allgemein',
  'dt.reqHeaders': 'Anfrage-Header',
  'dt.resHeaders': 'Antwort-Header',
  'dt.payload': 'Nutzdaten',
  'dt.noBody': 'Für diese Anfrage gibt es keine Antwortdaten.',
  'dt.blocked': 'blockiert (PopBro)',
  'dt.failed': 'Fehlgeschlagen',
  'dt.pending': 'ausstehend',
  'dt.cache': 'Cache',
  'dt.cookies': 'Cookies',
  'dt.local': 'Local Storage',
  'dt.session': 'Session Storage',
  'dt.key': 'Schlüssel',
  'dt.value': 'Wert',
  'dt.domain': 'Domain',
  'dt.path': 'Pfad',
  'dt.expires': 'Läuft ab',
  'dt.session_': 'Sitzung',
  'dt.delete': 'Löschen',
  'dt.deleteAll': 'Alle löschen',
  'dt.refresh': 'Aktualisieren',
  'dt.empty': 'Keine Einträge.',
  'dt.wrap': 'Zeilenumbruch',
  'dt.copy': 'Kopieren',
  'dt.loading': 'Lädt …',
  'dt.find': 'Suchen',
  'dt.lines': '{n} Zeilen',
  'dt.method': 'Methode',
  'dt.remote': 'Remote-Adresse',
  'dt.url': 'URL',
});
registerStrings('en', {
  'dt.title': 'DevTools',
  'dt.elements': 'Elements',
  'dt.console': 'Console',
  'dt.network': 'Network',
  'dt.storage': 'Storage',
  'dt.source': 'Source',
  'dt.pick': 'Select an element in the page (Ctrl+Shift+C)',
  'dt.dockBottom': 'Dock to bottom',
  'dt.dockRight': 'Dock to right',
  'dt.close': 'Close DevTools (F12)',
  'dt.noPage': 'This page cannot be inspected. Open a website to use the DevTools.',
  'dt.styles': 'Styles',
  'dt.computed': 'Computed',
  'dt.box': 'Box model',
  'dt.noSelection': 'Select an element in the tree or in the page.',
  'dt.editHtml': 'Edit as HTML',
  'dt.deleteNode': 'Delete element',
  'dt.copyHtml': 'Copy HTML',
  'dt.copySelector': 'Copy selector',
  'dt.scrollIntoView': 'Scroll into view',
  'dt.save': 'Apply',
  'dt.cancel': 'Cancel',
  'dt.inherited': 'Inherited from',
  'dt.inlineStyle': 'element.style',
  'dt.filter': 'Filter',
  'dt.clear': 'Clear',
  'dt.all': 'All',
  'dt.errors': 'Errors',
  'dt.warnings': 'Warnings',
  'dt.info': 'Info',
  'dt.logs': 'Logs',
  'dt.evalPlaceholder': 'Run JavaScript … (Enter, Shift+Enter for a new line)',
  'dt.navigated': 'Navigated to {url}',
  'dt.preserve': 'Preserve log',
  'dt.reloadHint': 'Network recording is on. Reload the page to see every request.',
  'dt.reload': 'Reload',
  'dt.name': 'Name',
  'dt.status': 'Status',
  'dt.type': 'Type',
  'dt.size': 'Size',
  'dt.time': 'Time',
  'dt.waterfall': 'Waterfall',
  'dt.requests': '{n} requests',
  'dt.transferred': '{size} transferred',
  'dt.finish': 'Finish: {time}',
  'dt.headers': 'Headers',
  'dt.response': 'Response',
  'dt.general': 'General',
  'dt.reqHeaders': 'Request headers',
  'dt.resHeaders': 'Response headers',
  'dt.payload': 'Payload',
  'dt.noBody': 'This request has no response data.',
  'dt.blocked': 'blocked (PopBro)',
  'dt.failed': 'Failed',
  'dt.pending': 'pending',
  'dt.cache': 'cache',
  'dt.cookies': 'Cookies',
  'dt.local': 'Local storage',
  'dt.session': 'Session storage',
  'dt.key': 'Key',
  'dt.value': 'Value',
  'dt.domain': 'Domain',
  'dt.path': 'Path',
  'dt.expires': 'Expires',
  'dt.session_': 'Session',
  'dt.delete': 'Delete',
  'dt.deleteAll': 'Delete all',
  'dt.refresh': 'Refresh',
  'dt.empty': 'No entries.',
  'dt.wrap': 'Wrap lines',
  'dt.copy': 'Copy',
  'dt.loading': 'Loading …',
  'dt.find': 'Find',
  'dt.lines': '{n} lines',
  'dt.method': 'Method',
  'dt.remote': 'Remote address',
  'dt.url': 'URL',
});

const DT_EVENTS = [
  'DOM.documentUpdated', 'DOM.setChildNodes', 'DOM.childNodeInserted', 'DOM.childNodeRemoved',
  'DOM.attributeModified', 'DOM.attributeRemoved', 'DOM.characterDataUpdated', 'DOM.childNodeCountUpdated',
  'Overlay.inspectNodeRequested', 'Overlay.inspectModeCanceled',
  'Runtime.consoleAPICalled', 'Runtime.exceptionThrown',
  'Log.entryAdded',
  'Network.requestWillBeSent', 'Network.responseReceived', 'Network.loadingFinished', 'Network.loadingFailed',
  'Network.requestServedFromCache',
  'Page.frameNavigated',
];
const DT_HL = {
  showInfo: true, showStyles: true, showAccessibilityInfo: false,
  contentColor: { r: 72, g: 185, b: 199, a: 0.35 },
  paddingColor: { r: 147, g: 196, b: 125, a: 0.45 },
  borderColor: { r: 250, g: 164, b: 26, a: 0.6 },
  marginColor: { r: 246, g: 178, b: 107, a: 0.4 },
};

const dt = {
  open: false,
  tab: null,          // tab id the tools are attached to
  panel: 'elements',
  dock: localStorage.getItem('popbro.dt.dock') || 'bottom',
  size: { bottom: Number(localStorage.getItem('popbro.dt.h')) || 320, right: Number(localStorage.getItem('popbro.dt.w')) || 460 },
  root: null,
  nodes: new Map(),
  expanded: new Set(),
  selected: null,
  sideTab: 'styles',
  picking: false,
  console: [],
  levels: 'all',
  cfilter: '',
  history: JSON.parse(localStorage.getItem('popbro.dt.history') || '[]'),
  histPos: -1,
  reqs: new Map(),
  reqOrder: [],
  netType: 'all',
  nfilter: '',
  preserve: false,
  netSel: null,
  netTab: 'headers',
  storeKind: 'cookies',
  source: null,
  wrap: false,
  els: {},
  pendingReveal: null,
};

const $dt = (sel) => dt.els.root.querySelector(sel);
function dtEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}
const dtCall = (method, params) => call('devtools_call', { id: dt.tab, method, params: params || {} });
function dtTry(method, params) { return dtCall(method, params).catch((e) => { console.warn('devtools', method, e); return null; }); }

function dtFmtSize(n) {
  if (n == null || n < 0) return '–';
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} kB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}
function dtFmtTime(s) {
  if (s == null || s < 0) return '–';
  return s < 1 ? `${Math.round(s * 1000)} ms` : `${s.toFixed(2)} s`;
}

/* ---------- Shell ---------- */
function dtBuild() {
  const root = dtEl('section', 'devtools');
  root.id = 'devtools';
  root.hidden = true;
  root.innerHTML = `
    <div class="dt-resizer" title=""></div>
    <header class="dt-bar">
      <span class="dt-logo"><img src="img/logo-p.svg" alt="" draggable="false" /><b data-i18n="dt.title"></b></span>
      <button class="dt-ico dt-pick" type="button" data-i18n-title="dt.pick"><span data-icon="inspect"></span></button>
      <nav class="dt-tabs" role="tablist">
        <button type="button" data-panel="elements"><span data-icon="code"></span><span data-i18n="dt.elements"></span></button>
        <button type="button" data-panel="console"><span data-icon="terminal"></span><span data-i18n="dt.console"></span><i class="dt-badge err" hidden></i><i class="dt-badge warn" hidden></i></button>
        <button type="button" data-panel="network"><span data-icon="network"></span><span data-i18n="dt.network"></span></button>
        <button type="button" data-panel="storage"><span data-icon="database"></span><span data-i18n="dt.storage"></span></button>
        <button type="button" data-panel="source"><span data-icon="doc"></span><span data-i18n="dt.source"></span></button>
      </nav>
      <span class="dt-spacer"></span>
      <span class="dt-host"></span>
      <button class="dt-ico dt-dock" type="button"><span data-icon="dock-right"></span></button>
      <button class="dt-ico dt-x" type="button" data-i18n-title="dt.close"><span data-icon="close"></span></button>
    </header>
    <div class="dt-nopage" hidden><span data-icon="inspect"></span><p data-i18n="dt.noPage"></p></div>
    <div class="dt-panels">
      <section class="dt-panel dt-elements" data-panel="elements">
        <div class="dt-split">
          <div class="dt-tree-wrap"><div class="dt-tree" tabindex="0"></div><div class="dt-crumbs"></div></div>
          <aside class="dt-side">
            <nav class="dt-subtabs">
              <button type="button" data-side="styles" data-i18n="dt.styles"></button>
              <button type="button" data-side="computed" data-i18n="dt.computed"></button>
              <button type="button" data-side="box" data-i18n="dt.box"></button>
            </nav>
            <div class="dt-side-body"></div>
          </aside>
        </div>
      </section>
      <section class="dt-panel dt-console" data-panel="console">
        <div class="dt-toolbar">
          <button class="dt-ico dt-cclear" type="button" data-i18n-title="dt.clear"><span data-icon="ban"></span></button>
          <label class="dt-search"><span data-icon="filter"></span><input class="dt-cfilter" type="text" spellcheck="false" data-i18n-placeholder="dt.filter" /></label>
          <div class="dt-chips dt-levels">
            <button type="button" data-level="all" data-i18n="dt.all"></button>
            <button type="button" data-level="error" data-i18n="dt.errors"></button>
            <button type="button" data-level="warning" data-i18n="dt.warnings"></button>
            <button type="button" data-level="info" data-i18n="dt.info"></button>
            <button type="button" data-level="log" data-i18n="dt.logs"></button>
          </div>
        </div>
        <div class="dt-log" role="log"></div>
        <div class="dt-prompt"><span class="dt-caret" data-icon="forward"></span><textarea rows="1" spellcheck="false" data-i18n-placeholder="dt.evalPlaceholder"></textarea></div>
      </section>
      <section class="dt-panel dt-network" data-panel="network">
        <div class="dt-toolbar">
          <button class="dt-ico dt-nclear" type="button" data-i18n-title="dt.clear"><span data-icon="ban"></span></button>
          <label class="dt-search"><span data-icon="filter"></span><input class="dt-nfilter" type="text" spellcheck="false" data-i18n-placeholder="dt.filter" /></label>
          <div class="dt-chips dt-ntypes">
            <button type="button" data-type="all" data-i18n="dt.all"></button>
            <button type="button" data-type="xhr">Fetch/XHR</button>
            <button type="button" data-type="doc">Doc</button>
            <button type="button" data-type="css">CSS</button>
            <button type="button" data-type="js">JS</button>
            <button type="button" data-type="img">Img</button>
            <button type="button" data-type="media">Media</button>
            <button type="button" data-type="font">Font</button>
            <button type="button" data-type="ws">WS</button>
            <button type="button" data-type="other">Other</button>
          </div>
          <label class="dt-check"><input type="checkbox" class="dt-preserve" /><span data-i18n="dt.preserve"></span></label>
        </div>
        <div class="dt-net">
          <div class="dt-net-list">
            <div class="dt-net-head"><span data-i18n="dt.name"></span><span data-i18n="dt.status"></span><span data-i18n="dt.type"></span><span data-i18n="dt.size"></span><span data-i18n="dt.time"></span><span data-i18n="dt.waterfall"></span></div>
            <div class="dt-net-rows"></div>
            <div class="dt-net-hint"><p data-i18n="dt.reloadHint"></p><button type="button" class="dt-btn dt-nreload"><span data-icon="reload"></span><span data-i18n="dt.reload"></span></button></div>
          </div>
          <aside class="dt-net-detail" hidden>
            <nav class="dt-subtabs">
              <button type="button" class="dt-ico dt-ndclose"><span data-icon="close"></span></button>
              <button type="button" data-ntab="headers" data-i18n="dt.headers"></button>
              <button type="button" data-ntab="response" data-i18n="dt.response"></button>
            </nav>
            <div class="dt-nd-body"></div>
          </aside>
        </div>
        <footer class="dt-status dt-nstatus"></footer>
      </section>
      <section class="dt-panel dt-storage" data-panel="storage">
        <nav class="dt-store-nav">
          <button type="button" data-store="cookies"><span data-icon="cookie"></span><span data-i18n="dt.cookies"></span></button>
          <button type="button" data-store="local"><span data-icon="database"></span><span data-i18n="dt.local"></span></button>
          <button type="button" data-store="session"><span data-icon="database"></span><span data-i18n="dt.session"></span></button>
        </nav>
        <div class="dt-store-main">
          <div class="dt-toolbar">
            <button class="dt-btn dt-srefresh" type="button"><span data-icon="reload"></span><span data-i18n="dt.refresh"></span></button>
            <button class="dt-btn dt-sclear" type="button"><span data-icon="trash"></span><span data-i18n="dt.deleteAll"></span></button>
            <label class="dt-search"><span data-icon="filter"></span><input class="dt-sfilter" type="text" spellcheck="false" data-i18n-placeholder="dt.filter" /></label>
          </div>
          <div class="dt-store-table"></div>
        </div>
      </section>
      <section class="dt-panel dt-sourcep" data-panel="source">
        <div class="dt-toolbar">
          <button class="dt-btn dt-srcload" type="button"><span data-icon="reload"></span><span data-i18n="dt.refresh"></span></button>
          <label class="dt-check"><input type="checkbox" class="dt-wrap" /><span data-i18n="dt.wrap"></span></label>
          <label class="dt-search"><span data-icon="search"></span><input class="dt-srcfind" type="text" spellcheck="false" data-i18n-placeholder="dt.find" /></label>
          <span class="dt-srcinfo"></span>
          <button class="dt-btn dt-srccopy" type="button"><span data-icon="copy"></span><span data-i18n="dt.copy"></span></button>
        </div>
        <div class="dt-src"></div>
      </section>
    </div>`;
  document.getElementById('stage').appendChild(root);
  dt.els.root = root;
  hydrateIcons(root);
  applyI18n(root);
  dtWire();
}

function dtApplyDock() {
  const stage = document.getElementById('stage');
  stage.classList.toggle('dt-open', dt.open);
  stage.classList.toggle('dt-bottom', dt.open && dt.dock === 'bottom');
  stage.classList.toggle('dt-right', dt.open && dt.dock === 'right');
  stage.style.setProperty('--dt-h', `${dt.size.bottom}px`);
  stage.style.setProperty('--dt-w', `${dt.size.right}px`);
  const b = $dt('.dt-dock span');
  b.dataset.icon = dt.dock === 'bottom' ? 'dock-right' : 'dock-bottom';
  b.innerHTML = popbroIcon(b.dataset.icon);
  $dt('.dt-dock').title = tr(dt.dock === 'bottom' ? 'dt.dockRight' : 'dt.dockBottom');
  dt.els.root.hidden = !dt.open;
}

function dtShowPanel(p) {
  dt.panel = p;
  dt.els.root.querySelectorAll('.dt-tabs [data-panel]').forEach((b) => b.classList.toggle('on', b.dataset.panel === p));
  dt.els.root.querySelectorAll('.dt-panel').forEach((s) => { s.hidden = s.dataset.panel !== p; });
  if (p === 'storage') dtStoreLoad();
  if (p === 'source' && dt.source == null) dtSourceLoad();
  if (p === 'console') { dtRenderConsole(); setTimeout(() => $dt('.dt-prompt textarea').focus(), 0); }
  if (p === 'network') dtRenderNet();
}

/* ---------- Open / close / attach ---------- */
function dtCanInspect(id) {
  const t = getTab(id);
  return !!(t && t.url && /^(https?|file|data|blob|about):/i.test(t.url) && !isInternalUrl(t.url));
}

async function dtOpen(tabId, panel, at) {
  if (!dt.els.root) dtBuild();
  if (tabId == null) tabId = activeId;
  dt.open = true;
  dtApplyDock();
  if (panel) dtShowPanel(panel);
  else dtShowPanel(dt.panel);
  await dtAttach(tabId);
  if (at && dt.tab === tabId) dtRevealAt(at.x, at.y);
}

function dtClose() {
  if (!dt.open) return;
  dtSetPicking(false);
  dtDetach();
  dt.open = false;
  dtApplyDock();
}

function dtToggle(panel) {
  if (dt.open && (!panel || panel === dt.panel)) dtClose();
  else dtOpen(activeId, panel);
}

async function dtAttach(id) {
  const can = dtCanInspect(id);
  $dt('.dt-nopage').hidden = can;
  $dt('.dt-panels').hidden = !can;
  $dt('.dt-pick').disabled = !can;
  const t = getTab(id);
  $dt('.dt-host').textContent = t && can ? hostOf(t.url) : '';
  if (!can) { dtSetPicking(false); dtDetach(); dt.tab = id; return; }
  if (dt.tab === id && dt.attached) return;
  if (dt.tab != null && dt.tab !== id) dtDetach();
  dt.tab = id;
  dt.attached = true;
  dtResetState();
  await invoke('devtools_listen', { id, events: DT_EVENTS });
  await Promise.all([
    dtTry('DOM.enable'), dtTry('Overlay.enable'), dtTry('Page.enable'), dtTry('Log.enable'),
    dtTry('Network.enable', { maxPostDataSize: 65536 }),
  ]);
  await dtTry('CSS.enable');
  await dtTry('Runtime.enable'); // replays the messages logged so far
  await dtLoadDocument();
  if (dt.panel === 'storage') dtStoreLoad();
  if (dt.panel === 'source') dtSourceLoad();
}

function dtDetach() {
  if (dt.tab == null || !dt.attached) { dt.attached = false; return; }
  const id = dt.tab;
  const c = (m, p) => call('devtools_call', { id, method: m, params: p || {} }).catch(() => {});
  c('Overlay.hideHighlight');
  c('Overlay.setInspectMode', { mode: 'none', highlightConfig: DT_HL });
  ['Network.disable', 'Log.disable', 'Runtime.disable', 'CSS.disable', 'Overlay.disable', 'DOM.disable', 'Page.disable'].forEach((m) => c(m));
  dt.attached = false;
}

function dtResetState() {
  dt.root = null; dt.nodes.clear(); dt.expanded.clear(); dt.selected = null;
  dt.console = []; dt.reqs.clear(); dt.reqOrder = []; dt.netSel = null; dt.source = null;
  dtRenderTree(); dtRenderSide(); dtRenderConsole(); dtRenderNet(); dtUpdateBadges();
  $dt('.dt-net-detail').hidden = true;
  $dt('.dt-src').replaceChildren();
}

/* ---------- Elements ---------- */
function dtIndex(node, parent) {
  node.parent = parent || null;
  dt.nodes.set(node.nodeId, node);
  (node.children || []).forEach((c) => dtIndex(c, node));
  if (node.contentDocument) dtIndex(node.contentDocument, node);
  (node.shadowRoots || []).forEach((c) => dtIndex(c, node));
}

async function dtLoadDocument() {
  const r = await dtTry('DOM.getDocument', { depth: -1, pierce: false });
  dt.nodes.clear();
  dt.root = r && r.root;
  if (dt.root) {
    dtIndex(dt.root, null);
    // expand <html>, <head>-less path to <body>
    const html = (dt.root.children || []).find((n) => n.nodeName === 'HTML');
    if (html) { dt.expanded.add(html.nodeId); const body = (html.children || []).find((n) => n.nodeName === 'BODY'); if (body) dt.expanded.add(body.nodeId); }
  }
  if (dt.selected && !dt.nodes.has(dt.selected)) dt.selected = null;
  dtRenderTree();
  dtRenderSide();
  if (dt.pendingReveal) { const p = dt.pendingReveal; dt.pendingReveal = null; dtRevealAt(p.x, p.y); }
}

function dtKids(n) {
  const k = (n.children || []).slice();
  if (n.contentDocument) k.push(n.contentDocument);
  return k.filter((c) => !(c.nodeType === 3 && !c.nodeValue.trim()));
}

let dtTreeRaf = 0;
function dtRenderTreeSoon() { cancelAnimationFrame(dtTreeRaf); dtTreeRaf = requestAnimationFrame(dtRenderTree); }

function dtRenderTree() {
  const box = dt.els.root && $dt('.dt-tree');
  if (!box) return;
  const scroll = box.scrollTop;
  box.replaceChildren();
  if (!dt.root) return;
  const frag = document.createDocumentFragment();
  dtKids(dt.root).forEach((n) => dtRenderNode(n, 0, frag));
  box.appendChild(frag);
  box.scrollTop = scroll;
  dtRenderCrumbs();
}

function dtAttrSpans(row, n) {
  const a = n.attributes || [];
  for (let i = 0; i < a.length; i += 2) {
    row.append(' ');
    row.append(dtEl('span', 'an', a[i]));
    if (a[i + 1] !== '') {
      row.append(dtEl('span', 'ap', '="'));
      const v = a[i + 1];
      row.append(dtEl('span', 'av', v.length > 120 ? v.slice(0, 117) + '…' : v));
      row.append(dtEl('span', 'ap', '"'));
    }
  }
}

function dtRenderNode(n, depth, out) {
  const row = dtEl('div', 'dt-node');
  row.dataset.id = n.nodeId;
  row.style.paddingInlineStart = `${depth * 14 + 18}px`;
  if (n.nodeId === dt.selected) row.classList.add('sel');
  const kids = dtKids(n);
  const hasKids = kids.length > 0 || (n.childNodeCount > 0 && !n.children);
  const open = dt.expanded.has(n.nodeId);
  if (n.nodeType === 1) {
    if (hasKids) { const tw = dtEl('span', 'tw' + (open ? ' open' : '')); row.appendChild(tw); }
    const name = n.localName || n.nodeName.toLowerCase();
    row.append(dtEl('span', 'tp', '<'), dtEl('span', 'tn', name));
    dtAttrSpans(row, n);
    row.append(dtEl('span', 'tp', '>'));
    // single short text child inline
    const only = kids.length === 1 && kids[0].nodeType === 3 && kids[0].nodeValue.length < 80 && !open;
    if (only) {
      row.append(dtEl('span', 'tx', kids[0].nodeValue.trim()));
      row.append(dtEl('span', 'tp', '</'), dtEl('span', 'tn', name), dtEl('span', 'tp', '>'));
      row.querySelector('.tw') && row.querySelector('.tw').remove();
      out.appendChild(row);
      return;
    }
    if (hasKids && !open) { row.append(dtEl('span', 'ell', '…')); row.append(dtEl('span', 'tp', '</'), dtEl('span', 'tn', name), dtEl('span', 'tp', '>')); }
    else if (!hasKids && !/^(area|base|br|col|embed|hr|img|input|link|meta|source|track|wbr)$/.test(name)) row.append(dtEl('span', 'tp', '</'), dtEl('span', 'tn', name), dtEl('span', 'tp', '>'));
    out.appendChild(row);
    if (open && hasKids) {
      kids.forEach((c) => dtRenderNode(c, depth + 1, out));
      const close = dtEl('div', 'dt-node close');
      close.dataset.id = n.nodeId;
      close.style.paddingInlineStart = `${depth * 14 + 18}px`;
      close.append(dtEl('span', 'tp', '</'), dtEl('span', 'tn', name), dtEl('span', 'tp', '>'));
      out.appendChild(close);
    }
    return;
  }
  if (n.nodeType === 3) row.append(dtEl('span', 'tx', `"${n.nodeValue.trim().slice(0, 400)}"`));
  else if (n.nodeType === 8) row.append(dtEl('span', 'cm', `<!--${n.nodeValue.slice(0, 400)}-->`));
  else if (n.nodeType === 10) row.append(dtEl('span', 'dc', `<!DOCTYPE ${n.nodeName}>`));
  else if (n.nodeType === 9) { row.append(dtEl('span', 'dc', '#document')); if (hasKids) row.prepend(dtEl('span', 'tw' + (open ? ' open' : ''))); }
  else if (n.nodeType === 11) { row.append(dtEl('span', 'dc', `#shadow-root (${n.shadowRootType || 'open'})`)); if (hasKids) row.prepend(dtEl('span', 'tw' + (open ? ' open' : ''))); }
  else row.append(dtEl('span', 'dc', n.nodeName));
  out.appendChild(row);
  if ((n.nodeType === 9 || n.nodeType === 11) && open) kids.forEach((c) => dtRenderNode(c, depth + 1, out));
}

function dtSelectorOf(n) {
  if (!n || n.nodeType !== 1) return '';
  const a = n.attributes || [];
  const get = (k) => { for (let i = 0; i < a.length; i += 2) if (a[i] === k) return a[i + 1]; return null; };
  let s = n.localName || n.nodeName.toLowerCase();
  const id = get('id');
  if (id) s += `#${id}`;
  const cls = (get('class') || '').trim().split(/\s+/).filter(Boolean).slice(0, 3);
  if (cls.length) s += '.' + cls.join('.');
  return s;
}

function dtRenderCrumbs() {
  const box = $dt('.dt-crumbs');
  box.replaceChildren();
  let n = dt.nodes.get(dt.selected);
  const path = [];
  while (n && n.nodeType === 1) { path.unshift(n); n = n.parent; }
  path.forEach((p, i) => {
    const b = dtEl('button', 'crumb' + (i === path.length - 1 ? ' on' : ''), dtSelectorOf(p));
    b.type = 'button';
    b.onclick = () => dtSelect(p.nodeId, true);
    box.appendChild(b);
  });
}

async function dtSelect(id, reveal) {
  dt.selected = id;
  if (reveal) {
    let n = dt.nodes.get(id) && dt.nodes.get(id).parent;
    while (n) { dt.expanded.add(n.nodeId); n = n.parent; }
  }
  dtRenderTree();
  const row = $dt(`.dt-node[data-id="${id}"]:not(.close)`);
  if (row && reveal) row.scrollIntoView({ block: 'center' });
  dtRenderSide();
  // $0 in the console, like in other DevTools
  const n = dt.nodes.get(id);
  if (n && n.backendNodeId) {
    const r = await dtTry('DOM.resolveNode', { nodeId: id, objectGroup: 'popbro-dt' });
    if (r && r.object) dtTry('Runtime.callFunctionOn', { objectId: r.object.objectId, functionDeclaration: 'function(){ window.$0 = this; }', silent: true });
  }
}

async function dtEnsureNode(backendNodeId) {
  const r = await dtTry('DOM.pushNodesByBackendIdsToFrontend', { backendNodeIds: [backendNodeId] });
  const id = r && r.nodeIds && r.nodeIds[0];
  if (id && !dt.nodes.has(id)) await dtLoadDocument();
  return id && dt.nodes.has(id) ? id : null;
}

async function dtRevealAt(x, y) {
  if (!dt.root) { dt.pendingReveal = { x, y }; return; }
  const r = await dtTry('DOM.getNodeForLocation', { x: Math.round(x), y: Math.round(y), includeUserAgentShadowDOM: false, ignorePointerEventsNone: true });
  if (!r) return;
  const id = r.nodeId && dt.nodes.has(r.nodeId) ? r.nodeId : await dtEnsureNode(r.backendNodeId);
  if (id) { dtShowPanel('elements'); dtSelect(id, true); dtHighlight(id); setTimeout(() => dtTry('Overlay.hideHighlight'), 1600); }
}

function dtHighlight(id) {
  if (id == null) dtTry('Overlay.hideHighlight');
  else dtTry('Overlay.highlightNode', { nodeId: id, highlightConfig: DT_HL });
}

function dtSetPicking(on) {
  if (!dt.attached && on) return;
  dt.picking = on;
  if (dt.els.root) $dt('.dt-pick').classList.toggle('on', on);
  if (dt.attached) dtTry('Overlay.setInspectMode', { mode: on ? 'searchForNode' : 'none', highlightConfig: DT_HL });
}

/* Side bar: styles / computed / box model */
async function dtRenderSide() {
  const body = dt.els.root && $dt('.dt-side-body');
  if (!body) return;
  dt.els.root.querySelectorAll('.dt-subtabs [data-side]').forEach((b) => b.classList.toggle('on', b.dataset.side === dt.sideTab));
  const id = dt.selected;
  const n = dt.nodes.get(id);
  if (!n || n.nodeType !== 1) { body.replaceChildren(dtEl('p', 'dt-muted', tr('dt.noSelection'))); return; }
  const my = (dtRenderSide.seq = (dtRenderSide.seq || 0) + 1);
  const stale = () => my !== dtRenderSide.seq;
  if (dt.sideTab === 'styles') {
    const r = await dtTry('CSS.getMatchedStylesForNode', { nodeId: id });
    if (stale()) return;
    body.replaceChildren(dtActions(n));
    // inline style (editable)
    const inl = dtEl('div', 'dt-rule inline');
    inl.append(dtEl('div', 'sel', `${tr('dt.inlineStyle')} {`));
    const ta = dtEl('textarea', 'dt-inline');
    ta.spellcheck = false;
    const a = n.attributes || [];
    let st = '';
    for (let i = 0; i < a.length; i += 2) if (a[i] === 'style') st = a[i + 1];
    ta.value = st.split(';').map((x) => x.trim()).filter(Boolean).join(';\n') + (st.trim() ? ';' : '');
    ta.rows = Math.max(1, ta.value.split('\n').length);
    ta.placeholder = 'color: red;';
    ta.addEventListener('change', () => dtTry('DOM.setAttributeValue', { nodeId: id, name: 'style', value: ta.value.replace(/\n/g, ' ') }));
    ta.addEventListener('input', () => { ta.rows = Math.max(1, ta.value.split('\n').length); });
    inl.append(ta, dtEl('div', 'sel', '}'));
    body.appendChild(inl);
    if (!r) return;
    const rules = (r.matchedCSSRules || []).slice().reverse();
    rules.forEach((m) => body.appendChild(dtRule(m.rule)));
    (r.inherited || []).forEach((inh, i) => {
      const own = (inh.matchedCSSRules || []).filter((m) => m.rule.style.cssProperties.some((p) => dtInheritable(p.name)));
      if (!own.length) return;
      let anc = n;
      for (let k = 0; k <= i && anc; k++) anc = anc.parent;
      body.appendChild(dtEl('div', 'dt-inh', `${tr('dt.inherited')} ${dtSelectorOf(anc)}`));
      own.slice().reverse().forEach((m) => body.appendChild(dtRule(m.rule, true)));
    });
  } else if (dt.sideTab === 'computed') {
    const r = await dtTry('CSS.getComputedStyleForNode', { nodeId: id });
    if (stale()) return;
    const f = dtEl('input', 'dt-side-filter');
    f.placeholder = tr('dt.filter');
    const list = dtEl('div', 'dt-computed');
    const paint = () => {
      list.replaceChildren();
      const q = f.value.trim().toLowerCase();
      (r ? r.computedStyle : []).filter((p) => !q || p.name.includes(q) || p.value.toLowerCase().includes(q)).forEach((p) => {
        const row = dtEl('div', 'cp');
        row.append(dtEl('span', 'pn', p.name), dtEl('span', 'pv', p.value));
        if (/^(#|rgb|hsl)/.test(p.value)) { const sw = dtEl('i', 'sw'); sw.style.background = p.value; row.querySelector('.pv').prepend(sw); }
        list.appendChild(row);
      });
    };
    f.addEventListener('input', paint);
    paint();
    body.replaceChildren(f, list);
  } else {
    const r = await dtTry('DOM.getBoxModel', { nodeId: id });
    if (stale()) return;
    body.replaceChildren(dtBox(r && r.model));
  }
}

function dtInheritable(p) {
  return /^(color|font|line-height|letter-spacing|text-|word-|white-space|direction|visibility|cursor|list-style|quotes|--)/.test(p);
}

function dtRule(rule, inherited) {
  const box = dtEl('div', 'dt-rule' + (inherited ? ' inh' : ''));
  const head = dtEl('div', 'sel');
  head.append(dtEl('span', '', (rule.selectorList && rule.selectorList.text) || ''), ' {');
  const origin = rule.origin === 'user-agent' ? 'user agent' : (rule.styleSheetId ? '' : rule.origin);
  if (origin) head.append(dtEl('small', '', origin));
  box.appendChild(head);
  (rule.style.cssProperties || []).filter((p) => p.text || rule.origin === 'user-agent').forEach((p) => {
    if (inherited && !dtInheritable(p.name)) return;
    const row = dtEl('div', 'pr' + (p.disabled ? ' off' : ''));
    row.append(dtEl('span', 'pn', p.name), dtEl('span', 'pc', ': '), dtEl('span', 'pv', p.value + (p.important ? ' !important' : '')), dtEl('span', 'pc', ';'));
    if (/^(#|rgb|hsl)/.test(p.value)) { const sw = dtEl('i', 'sw'); sw.style.background = p.value; row.querySelector('.pv').prepend(sw); }
    box.appendChild(row);
  });
  box.appendChild(dtEl('div', 'sel', '}'));
  return box;
}

function dtBox(m) {
  const wrap = dtEl('div', 'dt-box');
  if (!m) { wrap.append(dtEl('p', 'dt-muted', '–')); return wrap; }
  const w = (q) => Math.round(Math.abs(q[2] - q[0]) * 100) / 100;
  const h = (q) => Math.round(Math.abs(q[5] - q[1]) * 100) / 100;
  const d = (a, b, i) => Math.round(Math.abs(a[i] - b[i]) * 100) / 100;
  const layer = (cls, label, outer, inner, child) => {
    const l = dtEl('div', `bx ${cls}`);
    l.append(dtEl('span', 'bl', label));
    l.append(dtEl('span', 'bt', d(outer, inner, 1) || '–'));
    const mid = dtEl('div', 'bm');
    mid.append(dtEl('span', 'bs', d(outer, inner, 0) || '–'), child, dtEl('span', 'bs', d(outer, inner, 2) || '–'));
    l.append(mid, dtEl('span', 'bt', d(outer, inner, 5) || '–'));
    return l;
  };
  const content = dtEl('div', 'bx content', `${w(m.content)} × ${h(m.content)}`);
  const pad = layer('padding', 'padding', m.padding, m.content, content);
  const bor = layer('border', 'border', m.border, m.padding, pad);
  wrap.append(layer('margin', 'margin', m.margin, m.border, bor));
  return wrap;
}

function dtActions(n) {
  const bar = dtEl('div', 'dt-node-actions');
  const btn = (icon, key, fn) => { const b = dtEl('button', 'dt-btn'); b.type = 'button'; b.innerHTML = popbroIcon(icon); b.append(dtEl('span', '', tr(key))); b.onclick = fn; bar.appendChild(b); };
  btn('code', 'dt.editHtml', () => dtEditHtml(n.nodeId));
  btn('copy', 'dt.copySelector', () => ctxCopy(dtSelectorOf(n)));
  btn('doc', 'dt.copyHtml', async () => { const r = await dtTry('DOM.getOuterHTML', { nodeId: n.nodeId }); if (r) ctxCopy(r.outerHTML); });
  btn('forward', 'dt.scrollIntoView', () => dtTry('DOM.scrollIntoViewIfNeeded', { nodeId: n.nodeId }));
  btn('trash', 'dt.deleteNode', () => dtTry('DOM.removeNode', { nodeId: n.nodeId }));
  return bar;
}

async function dtEditHtml(id) {
  const r = await dtTry('DOM.getOuterHTML', { nodeId: id });
  if (!r) return;
  const row = $dt(`.dt-node[data-id="${id}"]:not(.close)`);
  if (!row) return;
  const ed = dtEl('div', 'dt-edit');
  const ta = dtEl('textarea');
  ta.spellcheck = false;
  ta.value = r.outerHTML;
  ta.rows = Math.min(18, Math.max(3, ta.value.split('\n').length + 1));
  const bar = dtEl('div', 'dt-edit-bar');
  const ok = dtEl('button', 'dt-btn primary', tr('dt.save'));
  const no = dtEl('button', 'dt-btn', tr('dt.cancel'));
  ok.type = no.type = 'button';
  ok.onclick = async () => { await dtTry('DOM.setOuterHTML', { nodeId: id, outerHTML: ta.value }); ed.remove(); };
  no.onclick = () => ed.remove();
  ta.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.ctrlKey) ok.click(); if (e.key === 'Escape') no.click(); e.stopPropagation(); });
  bar.append(ok, no);
  ed.append(ta, bar);
  row.after(ed);
  ta.focus();
}

/* DOM change events -> model */
function dtOnDom(method, p) {
  const N = dt.nodes;
  switch (method) {
    case 'DOM.documentUpdated': dtLoadDocument(); return;
    case 'DOM.setChildNodes': {
      const par = N.get(p.parentId);
      if (!par) return;
      par.children = p.nodes;
      p.nodes.forEach((c) => dtIndex(c, par));
      break;
    }
    case 'DOM.childNodeInserted': {
      const par = N.get(p.parentNodeId);
      if (!par) return;
      par.children = par.children || [];
      const i = p.previousNodeId ? par.children.findIndex((c) => c.nodeId === p.previousNodeId) + 1 : 0;
      par.children.splice(i, 0, p.node);
      par.childNodeCount = par.children.length;
      dtIndex(p.node, par);
      break;
    }
    case 'DOM.childNodeRemoved': {
      const par = N.get(p.parentNodeId);
      if (par && par.children) { par.children = par.children.filter((c) => c.nodeId !== p.nodeId); par.childNodeCount = par.children.length; }
      N.delete(p.nodeId);
      if (dt.selected === p.nodeId) { dt.selected = null; dtRenderSide(); }
      break;
    }
    case 'DOM.attributeModified': case 'DOM.attributeRemoved': {
      const n = N.get(p.nodeId);
      if (!n) return;
      const a = n.attributes || (n.attributes = []);
      let i = -1;
      for (let k = 0; k < a.length; k += 2) if (a[k] === p.name) i = k;
      if (method === 'DOM.attributeRemoved') { if (i >= 0) a.splice(i, 2); }
      else if (i >= 0) a[i + 1] = p.value; else a.push(p.name, p.value);
      break;
    }
    case 'DOM.characterDataUpdated': { const n = N.get(p.nodeId); if (n) n.nodeValue = p.characterData; break; }
    case 'DOM.childNodeCountUpdated': {
      const n = N.get(p.nodeId);
      if (n) { n.childNodeCount = p.childNodeCount; if (!n.children && dt.expanded.has(n.nodeId)) dtTry('DOM.requestChildNodes', { nodeId: n.nodeId, depth: -1 }); }
      break;
    }
    default: return;
  }
  dtRenderTreeSoon();
}

/* ---------- Console ---------- */
function dtLevelOf(type) {
  if (type === 'error' || type === 'assert') return 'error';
  if (type === 'warning' || type === 'warn') return 'warning';
  if (type === 'info') return 'info';
  if (type === 'debug' || type === 'verbose') return 'debug';
  return 'log';
}

function dtAddMsg(m) {
  const last = dt.console[dt.console.length - 1];
  if (last && last.key && last.key === m.key) { last.count = (last.count || 1) + 1; dtRenderConsoleSoon(); return; }
  dt.console.push(m);
  if (dt.console.length > 3000) dt.console.splice(0, 500);
  dtUpdateBadges();
  dtRenderConsoleSoon();
}

function dtOnConsole(method, p) {
  if (method === 'Runtime.consoleAPICalled') {
    if (p.type === 'clear') { dt.console = []; dtRenderConsoleSoon(); dtUpdateBadges(); return; }
    const top = p.stackTrace && p.stackTrace.callFrames && p.stackTrace.callFrames[0];
    const args = p.args || [];
    const key = `${p.type}|${args.map((a) => a.value != null ? String(a.value) : a.description || a.type).join(' ')}|${top ? top.url + top.lineNumber : ''}`;
    dtAddMsg({ level: dtLevelOf(p.type), type: p.type, args, src: top ? { url: top.url, line: top.lineNumber + 1 } : null, key, group: p.type === 'startGroup' || p.type === 'startGroupCollapsed', table: p.type === 'table' });
  } else if (method === 'Runtime.exceptionThrown') {
    const d = p.exceptionDetails || {};
    const ex = d.exception;
    dtAddMsg({ level: 'error', type: 'exception', text: (ex && ex.description) || d.text || 'Uncaught', src: d.url ? { url: d.url, line: (d.lineNumber || 0) + 1 } : null, key: `ex|${d.text}|${ex && ex.description}` });
  } else if (method === 'Log.entryAdded') {
    const e = p.entry || {};
    dtAddMsg({ level: dtLevelOf(e.level), type: e.source, text: e.text, src: e.url ? { url: e.url, line: (e.lineNumber || 0) + 1 } : null, key: `log|${e.text}|${e.url}` });
  }
}

function dtUpdateBadges() {
  if (!dt.els.root) return;
  const err = dt.console.filter((m) => m.level === 'error').length;
  const warn = dt.console.filter((m) => m.level === 'warning').length;
  const be = $dt('.dt-badge.err');
  const bw = $dt('.dt-badge.warn');
  be.hidden = !err; be.textContent = err > 99 ? '99+' : err;
  bw.hidden = !warn; bw.textContent = warn > 99 ? '99+' : warn;
}

/* RemoteObject -> DOM (expandable for objects) */
function dtValue(o, top) {
  if (!o) return dtEl('span', 'v-undef', 'undefined');
  const t = o.type;
  if (t === 'string') return dtEl('span', top ? 'v-str top' : 'v-str', top ? o.value : JSON.stringify(o.value));
  if (t === 'number' || t === 'bigint') return dtEl('span', 'v-num', o.unserializableValue || o.description || String(o.value));
  if (t === 'boolean') return dtEl('span', 'v-bool', String(o.value));
  if (t === 'undefined') return dtEl('span', 'v-undef', 'undefined');
  if (t === 'symbol') return dtEl('span', 'v-sym', o.description);
  if (t === 'function') return dtEl('span', 'v-fn', `ƒ ${(o.description || '').replace(/^function\s*/, '').split(')')[0]})`);
  if (o.subtype === 'null') return dtEl('span', 'v-undef', 'null');
  if (o.subtype === 'node') return dtEl('span', 'v-node', o.description);
  if (o.subtype === 'error') return dtEl('span', 'v-err', o.description);
  // objects / arrays: preview + lazy expansion
  const wrap = dtEl('span', 'v-obj');
  const head = dtEl('span', 'v-head');
  head.append(dtEl('span', 'tw'), dtEl('span', '', dtPreview(o)));
  wrap.appendChild(head);
  if (o.objectId) {
    let kids = null;
    head.onclick = async (e) => {
      e.stopPropagation();
      head.querySelector('.tw').classList.toggle('open');
      if (kids) { kids.hidden = !kids.hidden; return; }
      kids = dtEl('div', 'v-kids');
      wrap.appendChild(kids);
      const r = await dtTry('Runtime.getProperties', { objectId: o.objectId, ownProperties: true, generatePreview: true });
      (r ? r.result : []).filter((p) => p.enumerable || o.subtype === 'array' || !/^__/.test(p.name)).slice(0, 400).forEach((p) => {
        const line = dtEl('div', 'v-prop');
        line.append(dtEl('span', p.enumerable ? 'v-key' : 'v-key dim', p.name), dtEl('span', 'pc', ': '));
        line.append(p.value ? dtValue(p.value, false) : dtEl('span', 'v-undef', p.get ? '(…)' : 'undefined'));
        kids.appendChild(line);
      });
      if (r && r.result && r.internalProperties) r.internalProperties.forEach((p) => {
        const line = dtEl('div', 'v-prop');
        line.append(dtEl('span', 'v-key dim', `[[${p.name}]]`), dtEl('span', 'pc', ': '), dtValue(p.value, false));
        kids.appendChild(line);
      });
    };
  }
  return wrap;
}

function dtPreview(o) {
  const p = o.preview;
  if (!p) return o.description || o.className || 'Object';
  const v = (x) => (x.type === 'string' ? JSON.stringify(x.value) : x.value != null ? x.value : x.subtype || x.type);
  if (p.subtype === 'array' || o.subtype === 'array') return `${o.description} [${p.properties.map(v).join(', ')}${p.overflow ? ', …' : ''}]`;
  if (p.entries) return `${o.description} {${p.entries.map((e) => `${e.key ? v(e.key) + ' => ' : ''}${v(e.value)}`).join(', ')}}`;
  const name = o.className && o.className !== 'Object' ? o.className + ' ' : '';
  return `${name}{${p.properties.map((x) => `${x.name}: ${v(x)}`).join(', ')}${p.overflow ? ', …' : ''}}`;
}

/* console.log("%s is %d", a, b) */
function dtFormatArgs(args, box) {
  if (!args.length) return;
  let rest = args;
  if (args[0].type === 'string' && /%[sdifoOc]/.test(args[0].value)) {
    let i = 1;
    let style = '';
    const parts = args[0].value.split(/(%[sdifoOc])/);
    parts.forEach((part) => {
      const m = /^%([sdifoOc])$/.exec(part);
      if (!m) { if (part) { const s = dtEl('span', 'v-str top', part); if (style) s.style.cssText = style; box.append(s); } return; }
      const a = args[i++];
      if (!a) { box.append(part); return; }
      if (m[1] === 'c') { style = String(a.value || '').replace(/url\([^)]*\)/gi, ''); return; }
      if (m[1] === 'd' || m[1] === 'i') box.append(dtEl('span', 'v-num', String(parseInt(a.value, 10))));
      else if (m[1] === 'f') box.append(dtEl('span', 'v-num', String(parseFloat(a.value))));
      else box.append(dtValue(a, m[1] === 's'));
    });
    rest = args.slice(i);
  } else {
    box.append(dtValue(args[0], true));
    rest = args.slice(1);
  }
  rest.forEach((a) => { box.append(' '); box.append(dtValue(a, true)); });
}

let dtConsoleRaf = 0;
function dtRenderConsoleSoon() { cancelAnimationFrame(dtConsoleRaf); dtConsoleRaf = requestAnimationFrame(dtRenderConsole); }

function dtRenderConsole() {
  const log = dt.els.root && $dt('.dt-log');
  if (!log) return;
  dt.els.root.querySelectorAll('.dt-levels [data-level]').forEach((b) => b.classList.toggle('on', b.dataset.level === dt.levels));
  const atEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 30;
  log.replaceChildren();
  const q = dt.cfilter.toLowerCase();
  const frag = document.createDocumentFragment();
  dt.console.forEach((m) => {
    if (dt.levels !== 'all' && m.level !== dt.levels && !(dt.levels === 'log' && m.level === 'debug') && m.level !== 'nav') return;
    const text = m.text || (m.args || []).map((a) => (a.value != null ? String(a.value) : a.description || '')).join(' ');
    if (q && !text.toLowerCase().includes(q) && m.level !== 'nav') return;
    const row = dtEl('div', `dt-msg ${m.level}${m.kind ? ' ' + m.kind : ''}`);
    const ic = dtEl('span', 'mi');
    ic.innerHTML = popbroIcon(m.kind === 'in' ? 'forward' : m.kind === 'out' ? 'back' : m.level === 'error' ? 'close' : m.level === 'warning' ? 'warn' : m.level === 'nav' ? 'globe' : '');
    row.appendChild(ic);
    const body = dtEl('div', 'mb');
    if (m.args) dtFormatArgs(m.args, body); else if (m.value) body.append(dtValue(m.value, m.value.type === 'string' ? false : true)); else body.textContent = m.text;
    row.appendChild(body);
    if (m.count > 1) row.appendChild(dtEl('span', 'mc', m.count));
    if (m.src && m.src.url) {
      const s = dtEl('span', 'ms', `${m.src.url.split('/').pop().split('?')[0] || hostOf(m.src.url)}:${m.src.line}`);
      s.title = m.src.url;
      row.appendChild(s);
    }
    frag.appendChild(row);
  });
  log.appendChild(frag);
  if (atEnd) log.scrollTop = log.scrollHeight;
}

async function dtEval(code) {
  if (!code.trim() || !dt.attached) return;
  dt.history = [...dt.history.filter((h) => h !== code), code].slice(-60);
  localStorage.setItem('popbro.dt.history', JSON.stringify(dt.history));
  dt.histPos = -1;
  dt.console.push({ level: 'log', kind: 'in', text: code });
  dtRenderConsoleSoon();
  const r = await dtCall('Runtime.evaluate', { expression: code, includeCommandLineAPI: true, replMode: true, generatePreview: true, userGesture: true, objectGroup: 'console' })
    .catch((e) => ({ exceptionDetails: { text: String(e) } }));
  if (r.exceptionDetails) {
    const ex = r.exceptionDetails.exception;
    dt.console.push({ level: 'error', kind: 'out', text: (ex && ex.description) || r.exceptionDetails.text });
  } else {
    dt.console.push({ level: 'log', kind: 'out', value: r.result });
  }
  dtUpdateBadges();
  dtRenderConsoleSoon();
}

/* ---------- Network ---------- */
function dtNetType(r) {
  const t = (r.type || '').toLowerCase();
  if (t === 'xhr' || t === 'fetch') return 'xhr';
  if (t === 'document') return 'doc';
  if (t === 'stylesheet') return 'css';
  if (t === 'script') return 'js';
  if (t === 'image') return 'img';
  if (t === 'media') return 'media';
  if (t === 'font') return 'font';
  if (t === 'websocket') return 'ws';
  return 'other';
}

function dtOnNet(method, p) {
  if (method === 'Page.frameNavigated') {
    if (p.frame && !p.frame.parentId) {
      if (!dt.preserve) { dt.reqs.clear(); dt.reqOrder = []; dt.netSel = null; if (dt.els.root) $dt('.dt-net-detail').hidden = true; }
      dt.console = dt.preserve ? dt.console : [];
      dt.console.push({ level: 'nav', text: tr('dt.navigated', { url: p.frame.url }) });
      dt.source = null;
      if (dt.panel === 'source') dtSourceLoad();
      const t = getTab(dt.tab);
      if (t && dt.els.root) $dt('.dt-host').textContent = hostOf(p.frame.url);
      dtUpdateBadges();
      dtRenderConsoleSoon();
      dtRenderNetSoon();
    }
    return;
  }
  let r = dt.reqs.get(p.requestId);
  if (method === 'Network.requestWillBeSent') {
    if (r && p.redirectResponse) {
      // the old hop becomes its own row
      const hop = { ...r, status: p.redirectResponse.status, statusText: p.redirectResponse.statusText, end: p.timestamp, responseHeaders: p.redirectResponse.headers, done: true, key: `${p.requestId}:${r.hops || 0}` };
      dt.reqs.set(hop.key, hop);
      dt.reqOrder.splice(dt.reqOrder.indexOf(p.requestId), 0, hop.key);
      r.hops = (r.hops || 0) + 1;
    }
    r = { key: p.requestId, hops: r ? r.hops : 0, url: p.request.url, method: p.request.method, requestHeaders: p.request.headers, postData: p.request.postData, type: p.type, start: p.timestamp, initiator: p.initiator && p.initiator.type };
    if (!dt.reqs.has(p.requestId)) dt.reqOrder.push(p.requestId);
    dt.reqs.set(p.requestId, r);
    if (dt.reqOrder.length > 3000) { const old = dt.reqOrder.splice(0, 500); old.forEach((k) => dt.reqs.delete(k)); }
  } else if (!r) {
    return;
  } else if (method === 'Network.responseReceived') {
    const s = p.response;
    Object.assign(r, { status: s.status, statusText: s.statusText, mimeType: s.mimeType, responseHeaders: s.headers, remote: s.remoteIPAddress ? `${s.remoteIPAddress}:${s.remotePort}` : '', protocol: s.protocol, fromCache: s.fromDiskCache || s.fromPrefetchCache || s.fromServiceWorker, type: p.type || r.type });
    if (s.requestHeaders) r.requestHeaders = s.requestHeaders;
  } else if (method === 'Network.loadingFinished') {
    Object.assign(r, { end: p.timestamp, size: p.encodedDataLength, done: true });
  } else if (method === 'Network.loadingFailed') {
    Object.assign(r, { end: p.timestamp, failed: true, errorText: p.blockedReason || p.errorText, canceled: p.canceled, done: true });
  } else if (method === 'Network.requestServedFromCache') {
    r.fromCache = true;
  }
  if (dt.netSel === r.key && method !== 'Network.requestWillBeSent') dtRenderNetDetailSoon();
  dtRenderNetSoon();
}

let dtNetRaf = 0;
function dtRenderNetSoon() { if (dt.panel !== 'network' || !dt.open) return; cancelAnimationFrame(dtNetRaf); dtNetRaf = requestAnimationFrame(dtRenderNet); }
let dtNdRaf = 0;
function dtRenderNetDetailSoon() { cancelAnimationFrame(dtNdRaf); dtNdRaf = requestAnimationFrame(dtRenderNetDetail); }

function dtRenderNet() {
  const rows = dt.els.root && $dt('.dt-net-rows');
  if (!rows) return;
  dt.els.root.querySelectorAll('.dt-ntypes [data-type]').forEach((b) => b.classList.toggle('on', b.dataset.type === dt.netType));
  const q = dt.nfilter.toLowerCase();
  const list = dt.reqOrder.map((k) => dt.reqs.get(k)).filter(Boolean);
  const shown = list.filter((r) => (dt.netType === 'all' || dtNetType(r) === dt.netType) && (!q || r.url.toLowerCase().includes(q)));
  const t0 = list.length ? Math.min(...list.map((r) => r.start)) : 0;
  const t1 = list.length ? Math.max(...list.map((r) => r.end || r.start)) : 0;
  const span = Math.max(0.05, t1 - t0);
  const atEnd = rows.scrollHeight - rows.scrollTop - rows.clientHeight < 30;
  rows.replaceChildren();
  const frag = document.createDocumentFragment();
  shown.forEach((r) => {
    const row = dtEl('div', 'dt-req');
    row.dataset.key = r.key;
    const blocked = r.status === 403 && /^Blocked|Insecure/.test(r.statusText || '');
    if (r.failed || blocked || r.status >= 400) row.classList.add('bad');
    if (r.key === dt.netSel) row.classList.add('sel');
    let name = r.url;
    try { const u = new URL(r.url); name = (u.pathname.split('/').filter(Boolean).pop() || u.host) + (u.search ? u.search.slice(0, 40) : ''); } catch { /* data: etc. */ }
    if (r.url.startsWith('data:')) name = r.url.slice(0, 40);
    const n = dtEl('span', 'rn', name);
    n.title = r.url;
    const st = blocked ? tr('dt.blocked') : r.failed ? (r.canceled ? '(canceled)' : r.errorText || tr('dt.failed')) : r.status ? String(r.status) : tr('dt.pending');
    const sz = r.fromCache && !r.size ? tr('dt.cache') : dtFmtSize(r.size);
    const wf = dtEl('span', 'rw');
    const bar = dtEl('i');
    bar.style.left = `${((r.start - t0) / span) * 100}%`;
    bar.style.width = `${Math.max(0.6, (((r.end || t1) - r.start) / span) * 100)}%`;
    bar.className = dtNetType(r);
    wf.appendChild(bar);
    row.append(n, dtEl('span', 'rs', st), dtEl('span', 'rt', (r.type || '').toLowerCase()), dtEl('span', 'rz', sz), dtEl('span', 'rm', r.end ? dtFmtTime(r.end - r.start) : '…'), wf);
    frag.appendChild(row);
  });
  rows.appendChild(frag);
  if (atEnd) rows.scrollTop = rows.scrollHeight;
  $dt('.dt-net-hint').hidden = list.length > 0;
  const bytes = list.reduce((s, r) => s + (r.size || 0), 0);
  $dt('.dt-nstatus').textContent = [
    tr('dt.requests', { n: shown.length === list.length ? list.length : `${shown.length} / ${list.length}` }),
    tr('dt.transferred', { size: dtFmtSize(bytes) }),
    list.length ? tr('dt.finish', { time: dtFmtTime(span) }) : '',
  ].filter(Boolean).join('  ·  ');
}

async function dtRenderNetDetail() {
  const pane = $dt('.dt-net-detail');
  const r = dt.reqs.get(dt.netSel);
  pane.hidden = !r;
  if (!r) return;
  pane.querySelectorAll('[data-ntab]').forEach((b) => b.classList.toggle('on', b.dataset.ntab === dt.netTab));
  const body = $dt('.dt-nd-body');
  const my = (dtRenderNetDetail.seq = (dtRenderNetDetail.seq || 0) + 1);
  if (dt.netTab === 'headers') {
    body.replaceChildren();
    const sec = (title, obj) => {
      const s = dtEl('details', 'dt-hsec');
      s.open = true;
      s.appendChild(dtEl('summary', '', title));
      Object.entries(obj || {}).forEach(([k, v]) => {
        const row = dtEl('div', 'hr');
        row.append(dtEl('span', 'hk', k), dtEl('span', 'hv', String(v)));
        s.appendChild(row);
      });
      body.appendChild(s);
    };
    sec(tr('dt.general'), {
      [tr('dt.url')]: r.url,
      [tr('dt.method')]: r.method,
      [tr('dt.status')]: r.failed ? r.errorText || tr('dt.failed') : `${r.status || ''} ${r.statusText || ''}`.trim() || tr('dt.pending'),
      ...(r.remote ? { [tr('dt.remote')]: r.remote } : {}),
      ...(r.protocol ? { Protocol: r.protocol } : {}),
    });
    if (r.responseHeaders) sec(tr('dt.resHeaders'), r.responseHeaders);
    if (r.requestHeaders) sec(tr('dt.reqHeaders'), r.requestHeaders);
    if (r.postData) sec(tr('dt.payload'), { body: r.postData });
    return;
  }
  body.replaceChildren(dtEl('p', 'dt-muted', tr('dt.loading')));
  const res = r.done && !r.failed && !r.key.includes(':') ? await dtTry('Network.getResponseBody', { requestId: r.key }) : null;
  if (my !== dtRenderNetDetail.seq) return;
  if (!res) { body.replaceChildren(dtEl('p', 'dt-muted', tr('dt.noBody'))); return; }
  if (/^image\//.test(r.mimeType || '')) {
    const img = dtEl('img', 'dt-nimg');
    img.src = res.base64Encoded ? `data:${r.mimeType};base64,${res.body}` : `data:${r.mimeType};charset=utf-8,${encodeURIComponent(res.body)}`;
    body.replaceChildren(img);
    return;
  }
  let text = res.base64Encoded ? (() => { try { return atob(res.body); } catch { return res.body; } })() : res.body;
  if (/json/.test(r.mimeType || '')) { try { text = JSON.stringify(JSON.parse(text), null, 2); } catch { /* keep */ } }
  const pre = dtEl('pre', 'dt-npre', text.length > 400000 ? text.slice(0, 400000) + '\n…' : text);
  body.replaceChildren(pre);
}

/* ---------- Storage ---------- */
async function dtStoreLoad() {
  if (!dt.attached) return;
  dt.els.root.querySelectorAll('.dt-store-nav [data-store]').forEach((b) => b.classList.toggle('on', b.dataset.store === dt.storeKind));
  const box = $dt('.dt-store-table');
  const q = ($dt('.dt-sfilter').value || '').toLowerCase();
  const t = getTab(dt.tab);
  let rows = [];
  let cols = [];
  if (dt.storeKind === 'cookies') {
    const r = await dtTry('Network.getCookies', { urls: t && t.url ? [t.url] : [] });
    cols = [tr('dt.name'), tr('dt.value'), tr('dt.domain'), tr('dt.path'), tr('dt.expires'), tr('dt.size'), 'HttpOnly', 'Secure', 'SameSite'];
    rows = (r ? r.cookies : []).map((c) => ({
      cells: [c.name, c.value, c.domain, c.path, c.session || c.expires < 0 ? tr('dt.session_') : new Date(c.expires * 1000).toLocaleString(currentLocale()), String(c.size), c.httpOnly ? '✓' : '', c.secure ? '✓' : '', c.sameSite || ''],
      del: () => dtTry('Network.deleteCookies', { name: c.name, domain: c.domain, path: c.path }),
    }));
  } else {
    const which = dt.storeKind === 'local' ? 'localStorage' : 'sessionStorage';
    const r = await dtTry('Runtime.evaluate', { expression: `(() => { try { return JSON.stringify(Object.entries(${which})); } catch (e) { return '[]'; } })()`, returnByValue: true });
    let entries = [];
    try { entries = JSON.parse((r && r.result && r.result.value) || '[]'); } catch { /* none */ }
    cols = [tr('dt.key'), tr('dt.value')];
    rows = entries.map(([k, v]) => ({ cells: [k, v], del: () => dtTry('Runtime.evaluate', { expression: `${which}.removeItem(${JSON.stringify(k)})` }) }));
  }
  rows = rows.filter((r) => !q || r.cells.some((c) => String(c).toLowerCase().includes(q)));
  const table = dtEl('table', 'dt-table');
  const head = dtEl('tr');
  cols.forEach((c) => head.appendChild(dtEl('th', '', c)));
  head.appendChild(dtEl('th', ''));
  table.appendChild(head);
  rows.forEach((r) => {
    const tr_ = dtEl('tr');
    r.cells.forEach((c) => { const td = dtEl('td', '', String(c).length > 300 ? String(c).slice(0, 300) + '…' : c); td.title = c; tr_.appendChild(td); });
    const td = dtEl('td', 'act');
    const b = dtEl('button', 'dt-ico');
    b.type = 'button';
    b.title = tr('dt.delete');
    b.innerHTML = popbroIcon('trash');
    b.onclick = async () => { await r.del(); dtStoreLoad(); };
    td.appendChild(b);
    tr_.appendChild(td);
    table.appendChild(tr_);
  });
  box.replaceChildren(rows.length ? table : dtEl('p', 'dt-muted', tr('dt.empty')));
  dt.storeRows = rows;
}

async function dtStoreClear() {
  if (!dt.attached) return;
  if (dt.storeKind === 'cookies') { for (const r of dt.storeRows || []) await r.del(); }
  else await dtTry('Runtime.evaluate', { expression: `${dt.storeKind === 'local' ? 'localStorage' : 'sessionStorage'}.clear()` });
  dtStoreLoad();
}

/* ---------- Source ---------- */
function dtHighlightHtml(line) {
  // tiny tokenizer: comments, tags, attribute names, strings
  const out = document.createDocumentFragment();
  const re = /(<!--.*?(?:-->|$))|(<\/?[a-zA-Z][\w:-]*)|("[^"]*"|'[^']*')|([\w:-]+)(?==)|(\/?>)/g;
  let last = 0;
  let m;
  while ((m = re.exec(line))) {
    if (m.index > last) out.append(line.slice(last, m.index));
    const cls = m[1] ? 'cm' : m[2] ? 'tn' : m[3] ? 'av' : m[4] ? 'an' : 'tp';
    out.append(dtEl('span', cls, m[0]));
    last = re.lastIndex;
  }
  if (last < line.length) out.append(line.slice(last));
  return out;
}

async function dtSourceLoad() {
  if (!dt.attached) return;
  const box = $dt('.dt-src');
  box.replaceChildren(dtEl('p', 'dt-muted', tr('dt.loading')));
  const r = await dtTry('Runtime.evaluate', {
    expression: 'fetch(location.href, { cache: "force-cache", credentials: "include" }).then(r => r.text())',
    awaitPromise: true, returnByValue: true,
  });
  let text = r && r.result && typeof r.result.value === 'string' ? r.result.value : null;
  if (text == null && dt.root) {
    const h = await dtTry('DOM.getOuterHTML', { nodeId: dt.root.nodeId });
    text = h ? h.outerHTML : '';
  }
  dt.source = text || '';
  dtRenderSource();
}

function dtRenderSource() {
  const box = $dt('.dt-src');
  box.classList.toggle('wrap', dt.wrap);
  const lines = (dt.source || '').split('\n');
  const q = ($dt('.dt-srcfind').value || '').toLowerCase();
  $dt('.dt-srcinfo').textContent = tr('dt.lines', { n: lines.length });
  const frag = document.createDocumentFragment();
  let firstHit = null;
  lines.slice(0, 40000).forEach((l, i) => {
    const row = dtEl('div', 'sl');
    row.appendChild(dtEl('span', 'ln', i + 1));
    const code = dtEl('span', 'lc');
    code.appendChild(l.length > 5000 ? document.createTextNode(l) : dtHighlightHtml(l));
    row.appendChild(code);
    if (q && l.toLowerCase().includes(q)) { row.classList.add('hit'); if (!firstHit) firstHit = row; }
    frag.appendChild(row);
  });
  box.replaceChildren(frag);
  if (firstHit) firstHit.scrollIntoView({ block: 'center' });
}

/* ---------- Wiring ---------- */
function dtWire() {
  const root = dt.els.root;
  root.querySelectorAll('.dt-tabs [data-panel]').forEach((b) => { b.onclick = () => dtShowPanel(b.dataset.panel); });
  $dt('.dt-x').onclick = dtClose;
  $dt('.dt-pick').onclick = () => dtSetPicking(!dt.picking);
  $dt('.dt-dock').onclick = () => {
    dt.dock = dt.dock === 'bottom' ? 'right' : 'bottom';
    localStorage.setItem('popbro.dt.dock', dt.dock);
    dtApplyDock();
  };
  // resize by dragging the edge
  $dt('.dt-resizer').addEventListener('pointerdown', (e) => {
    e.preventDefault();
    e.target.setPointerCapture(e.pointerId);
    const stage = document.getElementById('stage').getBoundingClientRect();
    const move = (ev) => {
      if (dt.dock === 'bottom') dt.size.bottom = Math.round(Math.min(stage.height - 120, Math.max(140, stage.bottom - ev.clientY)));
      else dt.size.right = Math.round(Math.min(stage.width - 260, Math.max(300, stage.right - ev.clientX)));
      dtApplyDock();
    };
    const up = () => {
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerup', up);
      document.documentElement.classList.remove('dt-resizing');
      localStorage.setItem('popbro.dt.h', dt.size.bottom);
      localStorage.setItem('popbro.dt.w', dt.size.right);
    };
    document.documentElement.classList.add('dt-resizing');
    document.addEventListener('pointermove', move);
    document.addEventListener('pointerup', up);
  });
  // elements tree
  const tree = $dt('.dt-tree');
  tree.addEventListener('click', (e) => {
    const row = e.target.closest('.dt-node');
    if (!row) return;
    const id = Number(row.dataset.id);
    const n = dt.nodes.get(id);
    if (e.target.classList.contains('tw') || e.target.classList.contains('ell')) {
      if (dt.expanded.has(id)) dt.expanded.delete(id);
      else { dt.expanded.add(id); if (n && !n.children && n.childNodeCount) dtTry('DOM.requestChildNodes', { nodeId: id, depth: -1 }); }
      dtRenderTree();
      return;
    }
    dtSelect(id, false);
  });
  tree.addEventListener('dblclick', (e) => { const row = e.target.closest('.dt-node:not(.close)'); if (row) dtEditHtml(Number(row.dataset.id)); });
  tree.addEventListener('mouseover', (e) => { const row = e.target.closest('.dt-node'); if (row && row.dataset.id !== tree.dataset.hl) { tree.dataset.hl = row.dataset.id; dtHighlight(Number(row.dataset.id)); } });
  tree.addEventListener('mouseleave', () => { tree.dataset.hl = ''; dtHighlight(null); });
  tree.addEventListener('keydown', (e) => {
    const n = dt.nodes.get(dt.selected);
    if (!n) return;
    const rows = [...tree.querySelectorAll('.dt-node:not(.close)')];
    const i = rows.findIndex((r) => Number(r.dataset.id) === dt.selected);
    if (e.key === 'ArrowDown' && rows[i + 1]) { e.preventDefault(); dtSelect(Number(rows[i + 1].dataset.id), true); }
    else if (e.key === 'ArrowUp' && rows[i - 1]) { e.preventDefault(); dtSelect(Number(rows[i - 1].dataset.id), true); }
    else if (e.key === 'ArrowRight') { e.preventDefault(); dt.expanded.add(n.nodeId); dtRenderTree(); }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); if (dt.expanded.has(n.nodeId)) { dt.expanded.delete(n.nodeId); dtRenderTree(); } else if (n.parent && n.parent.nodeType === 1) dtSelect(n.parent.nodeId, true); }
    else if (e.key === 'Delete') { e.preventDefault(); dtTry('DOM.removeNode', { nodeId: n.nodeId }); }
    else if (e.key === 'F2' || e.key === 'Enter') { e.preventDefault(); dtEditHtml(n.nodeId); }
  });
  root.querySelectorAll('.dt-subtabs [data-side]').forEach((b) => { b.onclick = () => { dt.sideTab = b.dataset.side; dtRenderSide(); }; });
  // console
  $dt('.dt-cclear').onclick = () => { dt.console = []; dtTry('Runtime.discardConsoleEntries'); dtUpdateBadges(); dtRenderConsole(); };
  $dt('.dt-cfilter').addEventListener('input', (e) => { dt.cfilter = e.target.value; dtRenderConsoleSoon(); });
  root.querySelectorAll('.dt-levels [data-level]').forEach((b) => { b.onclick = () => { dt.levels = b.dataset.level; dtRenderConsole(); }; });
  const ta = $dt('.dt-prompt textarea');
  const grow = () => { ta.style.height = 'auto'; ta.style.height = `${Math.min(160, ta.scrollHeight)}px`; };
  ta.addEventListener('input', grow);
  ta.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); const c = ta.value; ta.value = ''; grow(); dtEval(c); }
    else if (e.key === 'ArrowUp' && !ta.value.includes('\n') && dt.history.length) {
      e.preventDefault();
      dt.histPos = dt.histPos < 0 ? dt.history.length - 1 : Math.max(0, dt.histPos - 1);
      ta.value = dt.history[dt.histPos]; grow();
    } else if (e.key === 'ArrowDown' && dt.histPos >= 0) {
      e.preventDefault();
      dt.histPos += 1;
      if (dt.histPos >= dt.history.length) { dt.histPos = -1; ta.value = ''; } else ta.value = dt.history[dt.histPos];
      grow();
    } else if (e.key === 'l' && e.ctrlKey) { e.preventDefault(); $dt('.dt-cclear').click(); }
  });
  $dt('.dt-log').addEventListener('click', (e) => { if (!e.target.closest('.v-obj') && !getSelection().toString()) ta.focus(); });
  // network
  $dt('.dt-nclear').onclick = () => { dt.reqs.clear(); dt.reqOrder = []; dt.netSel = null; $dt('.dt-net-detail').hidden = true; dtRenderNet(); };
  $dt('.dt-nfilter').addEventListener('input', (e) => { dt.nfilter = e.target.value; dtRenderNet(); });
  root.querySelectorAll('.dt-ntypes [data-type]').forEach((b) => { b.onclick = () => { dt.netType = b.dataset.type; dtRenderNet(); }; });
  $dt('.dt-preserve').onchange = (e) => { dt.preserve = e.target.checked; };
  $dt('.dt-nreload').onclick = () => { if (dt.tab != null) invoke('tab_reload', { id: dt.tab }); };
  $dt('.dt-net-rows').addEventListener('click', (e) => {
    const row = e.target.closest('.dt-req');
    if (!row) return;
    dt.netSel = row.dataset.key;
    $dt('.dt-net-rows').querySelectorAll('.sel').forEach((r) => r.classList.remove('sel'));
    row.classList.add('sel');
    dtRenderNetDetail();
  });
  root.querySelectorAll('[data-ntab]').forEach((b) => { b.onclick = () => { dt.netTab = b.dataset.ntab; dtRenderNetDetail(); }; });
  $dt('.dt-ndclose').onclick = () => { dt.netSel = null; $dt('.dt-net-detail').hidden = true; dtRenderNet(); };
  // storage
  root.querySelectorAll('.dt-store-nav [data-store]').forEach((b) => { b.onclick = () => { dt.storeKind = b.dataset.store; dtStoreLoad(); }; });
  $dt('.dt-srefresh').onclick = dtStoreLoad;
  $dt('.dt-sclear').onclick = dtStoreClear;
  $dt('.dt-sfilter').addEventListener('input', () => { clearTimeout(dtStoreLoad.t); dtStoreLoad.t = setTimeout(dtStoreLoad, 200); });
  // source
  $dt('.dt-srcload').onclick = dtSourceLoad;
  $dt('.dt-wrap').onchange = (e) => { dt.wrap = e.target.checked; $dt('.dt-src').classList.toggle('wrap', dt.wrap); };
  $dt('.dt-srcfind').addEventListener('input', () => { clearTimeout(dtRenderSource.t); dtRenderSource.t = setTimeout(dtRenderSource, 200); });
  $dt('.dt-srccopy').onclick = () => ctxCopy(dt.source || '');
  // keys inside the tools must not reach the browser shortcuts (Ctrl+W …)
  root.addEventListener('keydown', (e) => { if (e.target.matches('input, textarea')) e.stopPropagation(); });
}

function dtOnEvent({ payload }) {
  if (!payload || payload.id !== dt.tab || !dt.attached) return;
  const { method, params } = payload;
  if (method.startsWith('DOM.')) dtOnDom(method, params);
  else if (method === 'Overlay.inspectNodeRequested') {
    dtSetPicking(false);
    dtEnsureNode(params.backendNodeId).then((id) => { if (id) { dtShowPanel('elements'); dtSelect(id, true); } });
  } else if (method === 'Overlay.inspectModeCanceled') dtSetPicking(false);
  else if (method.startsWith('Runtime.') || method.startsWith('Log.')) dtOnConsole(method, params);
  else dtOnNet(method, params);
}

/* follow the active tab */
function dtFollow() {
  if (!dt.open) return;
  const id = activeId;
  const can = dtCanInspect(id);
  if (id !== dt.tab || can !== !!dt.attached) dtAttach(id);
}

function setupDevtools() {
  document.addEventListener('keydown', (e) => {
    if (isLocked() || !TAURI) return;
    const k = e.key.toLowerCase();
    if (e.key === 'F12' && !e.ctrlKey && !e.altKey) { e.preventDefault(); e.stopImmediatePropagation(); dtToggle(); }
    else if (e.ctrlKey && e.shiftKey && !e.altKey && k === 'i') { e.preventDefault(); e.stopImmediatePropagation(); dtToggle(); }
    else if (e.ctrlKey && e.shiftKey && !e.altKey && k === 'j') { e.preventDefault(); e.stopImmediatePropagation(); dtOpen(activeId, 'console'); }
    else if (e.ctrlKey && e.shiftKey && !e.altKey && k === 'c' && !e.target.matches('input, textarea')) { e.preventDefault(); e.stopImmediatePropagation(); dtOpen(activeId, 'elements').then(() => dtSetPicking(true)); }
    else if (e.ctrlKey && !e.shiftKey && !e.altKey && k === 'u') { e.preventDefault(); dtOpen(activeId, 'source'); }
    // the browser UI's own WebView2 tools stay reachable for PopBro debugging
    else if (e.ctrlKey && e.shiftKey && e.altKey && k === 'i') { e.preventDefault(); e.stopImmediatePropagation(); TAURI.core.invoke('ui_devtools'); }
  }, true);
  if (!TAURI) return;
  onNative('devtools-event', dtOnEvent);
  onNative('devtools-key', ({ payload: { id, panel } }) => {
    if (id !== activeId && getTab(id)) activateTab(id);
    if (panel === 'toggle') dtToggle();
    else if (panel === 'console') dtOpen(id, 'console');
    else if (panel === 'inspect') dtOpen(id, 'elements').then(() => dtSetPicking(true));
  });
  // re-attach when the active tab or its page changes
  setInterval(dtFollow, 400);
  document.addEventListener('popbro-lang-change', () => { if (dt.els.root) { applyI18n(dt.els.root); dtApplyDock(); } });
}

setupDevtools();
