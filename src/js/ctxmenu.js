// PopBro right-click menu (UI side). The native WebView2 menu is taken over
// in Rust (ctxmenu.rs): every right-click in a page arrives here as
// "ctx-menu" with the target and WebView2's own items. From that this file
// builds PopBro's menu and shows it in the overlay webview (ctxmenu.html).
// Native commands (copy, paste, save image …) go back to WebView2 by id, so
// they work exactly as before; PopBro actions come back as "ctx-closed".
registerStrings('de', {
  'ctx.back': 'Zurück',
  'ctx.forward': 'Vor',
  'ctx.reload': 'Neu laden',
  'ctx.link': 'Link',
  'ctx.image': 'Bild',
  'ctx.openTab': 'Link in neuem Tab öffnen',
  'ctx.openSplit': 'Link in geteilter Ansicht öffnen',
  'ctx.openPrivate': 'Link in privatem Fenster öffnen',
  'ctx.copyLink': 'Link-Adresse kopieren',
  'ctx.copyLinkText': 'Link-Text kopieren',
  'ctx.saveLink': 'Link speichern unter …',
  'ctx.openImage': 'Bild in neuem Tab öffnen',
  'ctx.saveImage': 'Bild speichern unter …',
  'ctx.copyImage': 'Bild kopieren',
  'ctx.copyImageLink': 'Bildadresse kopieren',
  'ctx.saveMedia': 'Medium speichern unter …',
  'ctx.copyMediaLink': 'Medienadresse kopieren',
  'ctx.loop': 'Endlosschleife',
  'ctx.controls': 'Steuerelemente anzeigen',
  'ctx.pip': 'Bild im Bild',
  'ctx.undo': 'Rückgängig',
  'ctx.redo': 'Wiederholen',
  'ctx.cut': 'Ausschneiden',
  'ctx.copy': 'Kopieren',
  'ctx.paste': 'Einfügen',
  'ctx.pastePlain': 'Als reinen Text einfügen',
  'ctx.selectAll': 'Alles auswählen',
  'ctx.emoji': 'Emoji',
  'ctx.search': 'Im Web nach „{q}“ suchen',
  'ctx.ai': 'Mit KI erklären',
  'ctx.bookmark': 'Lesezeichen für diese Seite',
  'ctx.copyUrl': 'Seitenadresse kopieren',
  'ctx.saveAs': 'Seite speichern unter …',
  'ctx.print': 'Drucken …',
  'ctx.source': 'Seitenquelltext anzeigen',
  'ctx.inspect': 'Untersuchen',
  'ctx.copyHighlight': 'Link zur Markierung kopieren',
  'ctx.more': 'Weitere',
  'ctx.tab': 'Tab',
  'ctx.tabNew': 'Neuer Tab',
  'ctx.tabDuplicate': 'Tab duplizieren',
  'ctx.tabCloseOthers': 'Andere Tabs schließen',
  'ctx.tabCloseRight': 'Tabs rechts schließen',
  'ctx.close': 'Tab schließen',
  'ctx.copied': 'Kopiert',
  'ctx.bmOpen': 'Öffnen',
  'ctx.bmEdit': 'Lesezeichen bearbeiten',
  'ctx.bmDelete': 'Lesezeichen löschen',
  'ctx.bmName': 'Name',
  'ctx.bmUrl': 'Adresse',
});
registerStrings('en', {
  'ctx.back': 'Back',
  'ctx.forward': 'Forward',
  'ctx.reload': 'Reload',
  'ctx.link': 'Link',
  'ctx.image': 'Image',
  'ctx.openTab': 'Open link in new tab',
  'ctx.openSplit': 'Open link in split view',
  'ctx.openPrivate': 'Open link in private window',
  'ctx.copyLink': 'Copy link address',
  'ctx.copyLinkText': 'Copy link text',
  'ctx.saveLink': 'Save link as …',
  'ctx.openImage': 'Open image in new tab',
  'ctx.saveImage': 'Save image as …',
  'ctx.copyImage': 'Copy image',
  'ctx.copyImageLink': 'Copy image address',
  'ctx.saveMedia': 'Save media as …',
  'ctx.copyMediaLink': 'Copy media address',
  'ctx.loop': 'Loop',
  'ctx.controls': 'Show controls',
  'ctx.pip': 'Picture in picture',
  'ctx.undo': 'Undo',
  'ctx.redo': 'Redo',
  'ctx.cut': 'Cut',
  'ctx.copy': 'Copy',
  'ctx.paste': 'Paste',
  'ctx.pastePlain': 'Paste as plain text',
  'ctx.selectAll': 'Select all',
  'ctx.emoji': 'Emoji',
  'ctx.search': 'Search the web for “{q}”',
  'ctx.ai': 'Explain with AI',
  'ctx.bookmark': 'Bookmark this page',
  'ctx.copyUrl': 'Copy page address',
  'ctx.saveAs': 'Save page as …',
  'ctx.print': 'Print …',
  'ctx.source': 'View page source',
  'ctx.inspect': 'Inspect',
  'ctx.copyHighlight': 'Copy link to highlight',
  'ctx.more': 'More',
  'ctx.tab': 'Tab',
  'ctx.tabNew': 'New tab',
  'ctx.tabDuplicate': 'Duplicate tab',
  'ctx.tabCloseOthers': 'Close other tabs',
  'ctx.tabCloseRight': 'Close tabs to the right',
  'ctx.close': 'Close tab',
  'ctx.copied': 'Copied',
  'ctx.bmOpen': 'Open',
  'ctx.bmEdit': 'Edit bookmark',
  'ctx.bmDelete': 'Delete bookmark',
  'ctx.bmName': 'Name',
  'ctx.bmUrl': 'Address',
});

/* WebView2 item name -> PopBro label + icon. Names not listed here (and not
   blocked) are shown with WebView2's own label, e.g. spelling suggestions or
   items of installed extensions. */
const CTX_NATIVE = {
  back: ['ctx.back', 'back'],
  forward: ['ctx.forward', 'forward'],
  reload: ['ctx.reload', 'reload'],
  saveAs: ['ctx.saveAs', 'download'],
  print: ['ctx.print', 'print'],
  undo: ['ctx.undo', 'undo'],
  redo: ['ctx.redo', 'redo'],
  cut: ['ctx.cut', 'cut'],
  copy: ['ctx.copy', 'copy'],
  paste: ['ctx.paste', 'paste'],
  pasteAndMatchStyle: ['ctx.pastePlain', 'paste'],
  selectAll: ['ctx.selectAll', 'select-all'],
  emoji: ['ctx.emoji', 'emoji'],
  copyLinkLocation: ['ctx.copyLink', 'link'],
  saveLinkAs: ['ctx.saveLink', 'download'],
  copyImage: ['ctx.copyImage', 'copy'],
  copyImageLocation: ['ctx.copyImageLink', 'link'],
  saveImageAs: ['ctx.saveImage', 'download'],
  saveMediaAs: ['ctx.saveMedia', 'download'],
  copyVideoLocation: ['ctx.copyMediaLink', 'link'],
  copyAudioLocation: ['ctx.copyMediaLink', 'link'],
  copyMediaLocation: ['ctx.copyMediaLink', 'link'],
  loop: ['ctx.loop', 'reload'],
  showAllControls: ['ctx.controls', 'play'],
  pictureInPicture: ['ctx.pip', 'tabs'],
  copyLinkToHighlight: ['ctx.copyHighlight', 'link'],
};
/* Edge features / Edge-branded entries: replaced by PopBro ones or dropped. */
const CTX_BLOCKED = new Set([
  'inspectElement', 'openLinkInNewWindow', 'openImageInNewWindow', 'openMediaInNewWindow', 'openVideoInNewWindow',
  'createQrCode', 'webCapture', 'webSelect', 'share', 'readAloud', 'translate', 'smartSearch', 'searchWeb',
  'addToCollection', 'addToCollections', 'openLinkInNewWindowInPrivate', 'openLinkInInPrivateWindow',
  'viewPageSource', 'other', 'writingAssistance', 'copilot', 'askCopilot', 'visualSearch',
]);
const CTX_BRANDED = /\b(edge|bing|copilot|microsoft|inprivate|collections?)\b/i;

let ctxCurrent = null; // { req, tab, target, x, y } of the open menu

function ctxShort(s, n = 28) {
  s = String(s || '').replace(/\s+/g, ' ').trim();
  return s.length > n ? s.slice(0, n - 1) + '…' : s;
}

function ctxNativeItem(it) {
  if (it.kind === 'separator') return { type: 'sep' };
  const known = CTX_NATIVE[it.name];
  const label = known ? tr(known[0]) : String(it.label || '').replace(/&(?!&)/g, '').replace(/&&/g, '&');
  if (it.kind === 'submenu') {
    const items = (it.children || []).map(ctxNativeItem).filter(Boolean);
    return items.length ? { type: 'group', label, icon: 'menu', items } : null;
  }
  return {
    type: 'item',
    label,
    icon: known ? known[1] : '',
    command: it.id,
    disabled: !it.enabled,
    checked: (it.kind === 'checkbox' || it.kind === 'radio') && it.checked,
    shortcut: it.shortcut || '',
  };
}

function ctxUsable(it) {
  if (CTX_BLOCKED.has(it.name)) return false;
  if (!CTX_NATIVE[it.name] && CTX_BRANDED.test(it.label || '')) return false;
  return true;
}

/* The PopBro menu for a right-click in a page (or a UI text field: tab == null). */
function ctxBuildModel(ev) {
  const tg = ev.target || {};
  const all = (ev.items || []).filter(ctxUsable);
  const byName = new Map();
  all.forEach((it) => { if (it.name && !byName.has(it.name)) byName.set(it.name, it); });
  const used = new Set();
  const nat = (name) => {
    const it = byName.get(name);
    if (!it) return null;
    used.add(it);
    return ctxNativeItem(it);
  };
  const out = [];
  const push = (...xs) => xs.forEach((x) => { if (x) out.push(x); });
  const sep = () => out.push({ type: 'sep' });
  const inPage = ev.tab != null;
  const link = tg.link && /^(https?|ftp):/i.test(tg.link) ? tg.link : null;
  const media = tg.kind === 'video' || tg.kind === 'audio';
  const image = tg.kind === 'image' && tg.src;

  if (tg.editable) {
    // spelling suggestions etc. come first in WebView2's list
    const firstEdit = all.findIndex((it) => ['undo', 'redo', 'cut', 'copy', 'paste'].includes(it.name));
    all.slice(0, Math.max(0, firstEdit)).forEach((it) => { if (!CTX_NATIVE[it.name] && it.kind !== 'separator') { used.add(it); push(ctxNativeItem(it)); } });
    sep();
    push(nat('undo'), nat('redo'));
    sep();
    push(nat('cut'), nat('copy'), nat('paste'), nat('pasteAndMatchStyle'), nat('selectAll'));
    sep();
    push(nat('emoji'));
  }
  if (link) {
    sep();
    push({ type: 'head', title: tr('ctx.link'), text: ctxShort(link, 48) });
    if (inPage) {
      push({ type: 'item', label: tr('ctx.openTab'), icon: 'tab-new', action: { do: 'openTab', url: link } });
      if (typeof splitCreate === 'function' && !(typeof split !== 'undefined' && split && split.active)) {
        push({ type: 'item', label: tr('ctx.openSplit'), icon: 'split-view', action: { do: 'openSplit', url: link } });
      }
      if (!IS_PRIVATE) push({ type: 'item', label: tr('ctx.openPrivate'), icon: 'mask', action: { do: 'openPrivate', url: link } });
    }
    sep();
    push(nat('copyLinkLocation') || { type: 'item', label: tr('ctx.copyLink'), icon: 'link', action: { do: 'copy', text: link } });
    if (tg.link_text) push({ type: 'item', label: tr('ctx.copyLinkText'), icon: 'copy', action: { do: 'copy', text: tg.link_text } });
    push(nat('saveLinkAs'));
  }
  if (image) {
    sep();
    if (!link) push({ type: 'head', title: tr('ctx.image'), text: ctxShort(tg.src.startsWith('data:') ? 'data:' : tg.src, 48) });
    if (inPage && /^https?:/i.test(tg.src)) push({ type: 'item', label: tr('ctx.openImage'), icon: 'image', action: { do: 'openTab', url: tg.src } });
    push(nat('saveImageAs'), nat('copyImage'), nat('copyImageLocation'));
  }
  if (media) {
    sep();
    ['loop', 'showAllControls', 'pictureInPicture', 'saveMediaAs', 'copyVideoLocation', 'copyAudioLocation', 'copyMediaLocation'].forEach((n) => push(nat(n)));
  }
  if (tg.selection && !tg.editable) {
    sep();
    push(nat('copy'));
    push(nat('copyLinkToHighlight'));
    if (inPage) {
      const q = tg.selection.trim();
      push({ type: 'item', label: tr('ctx.search', { q: ctxShort(q, 26) }), icon: 'search', action: { do: 'search', q } });
      if (!IS_PRIVATE && typeof aiAsk === 'function') push({ type: 'item', label: tr('ctx.ai'), icon: 'spark', action: { do: 'ai', text: q } });
    }
  }
  if (inPage && !tg.editable && !link && !image && !media && !tg.selection) {
    push(nat('back'), nat('forward'), nat('reload'));
    sep();
    if (!IS_PRIVATE) push({ type: 'item', label: tr('ctx.bookmark'), icon: 'bookmark', action: { do: 'bookmark' } });
    push({ type: 'item', label: tr('ctx.copyUrl'), icon: 'link', action: { do: 'copy', text: tg.page } });
    push(nat('saveAs'), nat('print'));
    sep();
    push(nat('selectAll'));
    push({ type: 'item', label: tr('ctx.source'), icon: 'code', shortcut: 'Strg+U', action: { do: 'source' } });
  }
  // whatever is left (extensions, new WebView2 features) in a "More" group
  const rest = all.filter((it) => !used.has(it) && !CTX_NATIVE[it.name] && it.kind !== 'separator').map(ctxNativeItem).filter(Boolean);
  if (rest.length) { sep(); push(rest.length > 3 ? { type: 'group', label: tr('ctx.more'), icon: 'puzzle', items: rest } : null); if (rest.length <= 3) push(...rest); }
  if (inPage) {
    sep();
    push({ type: 'item', label: tr('ctx.inspect'), icon: 'inspect', style: 'accent', shortcut: 'F12', action: { do: 'inspect' } });
  }
  // shortcut labels in the user's language
  const ctrl = tr('ctx.ctrlKey') === 'ctx.ctrlKey' ? (currentLang() === 'de' ? 'Strg' : 'Ctrl') : tr('ctx.ctrlKey');
  out.forEach((it) => { if (it.shortcut) it.shortcut = it.shortcut.replace('Strg', ctrl); });
  return out;
}

function ctxModel(items) {
  const L = langInfo(currentLang()) || {};
  return { theme: document.documentElement.dataset.theme || 'pop-dark', dir: L.dir || 'ltr', lang: currentLang(), items };
}

/* Tab rect (UI px): the split pane body, else the page viewport. */
function ctxTabRect(id) {
  if (typeof split !== 'undefined' && split && split.active && typeof splitLayer !== 'undefined' && splitLayer && (split.a === id || split.b === id)) {
    const body = splitLayer.querySelector(`.split-pane[data-side="${split.a === id ? 'a' : 'b'}"] .sp-body`);
    if (body) return body.getBoundingClientRect();
  }
  return $viewport.getBoundingClientRect();
}

function ctxOpen(req, x, y, items, info) {
  if (!items.some((i) => i.type === 'item' || i.type === 'group')) { if (req != null) invoke('ctxmenu_cancel', { req }); return; }
  ctxCurrent = { req, x, y, ...info };
  invoke('ctxmenu_show', { req, x, y, model: ctxModel(items) });
}

function ctxOnNative({ payload: ev }) {
  if (isLocked() || isAssembling()) { invoke('ctxmenu_cancel', { req: ev.req }); return; }
  const dpr = window.devicePixelRatio || 1;
  let x = ev.x / dpr;
  let y = ev.y / dpr;
  if (ev.tab != null) {
    const r = ctxTabRect(ev.tab);
    x += r.x;
    y += r.y;
    if (ev.tab !== activeId && getTab(ev.tab)) activateTab(ev.tab); // right-click in the other split pane
  }
  ctxOpen(ev.req, x, y, ctxBuildModel(ev), { tab: ev.tab, target: ev.target, px: ev.x / dpr, py: ev.y / dpr });
}

async function ctxCopy(text) {
  try { await call('ctx_copy_text', { text }); } catch { try { await navigator.clipboard.writeText(text); } catch (e) { console.warn('copy', e); } }
}

function ctxRun(action) {
  const c = ctxCurrent || {};
  ctxCurrent = null;
  if (!action) return;
  const tabId = c.tab != null ? c.tab : activeId;
  const t = getTab(tabId);
  switch (action.do) {
    case 'openTab': {
      // open next to the current tab, stay on the page (like a middle click)
      const keep = activeId;
      newTab(action.url);
      const nt = tabs[tabs.length - 1];
      const at = tabs.findIndex((x) => x.id === tabId);
      if (nt && at >= 0 && at < tabs.length - 2) { tabs.splice(tabs.length - 1, 1); tabs.splice(at + 1, 0, nt); }
      if (getTab(keep)) activateTab(keep);
      break;
    }
    case 'openSplit': {
      const from = tabId;
      newTab(action.url);
      const nt = tabs[tabs.length - 1];
      if (typeof splitCreate === 'function' && nt && getTab(from)) { activateTab(from); splitCreate(nt.id, 'right'); }
      break;
    }
    case 'openPrivate': ctxOpenPrivate(action.url); break;
    case 'copy': ctxCopy(action.text || ''); break;
    case 'search': newTab(normalizeInput(action.q)); break;
    case 'ai': if (typeof aiAsk === 'function') aiAsk(`${tr('ctx.ai')}:\n\n"${action.text}"`); break;
    case 'bookmark': if (tabId !== activeId) activateTab(tabId); toggleBookmark(); break;
    case 'source': if (typeof dtOpen === 'function') dtOpen(tabId, 'source'); break;
    case 'inspect': if (typeof dtOpen === 'function') dtOpen(tabId, 'elements', { x: c.px, y: c.py }); break;
    // tab strip menu
    case 'bmOpen': navigate(action.url); break;
    case 'bmEdit': if (typeof bmbarEdit === 'function') bmbarEdit(action.url); break;
    case 'bmDelete': if (typeof bmbarRemove === 'function') bmbarRemove(action.url); break;
    case 'tabNew': newTab(); break;
    case 'tabReload': if (t) { if (tabId !== activeId) activateTab(tabId); reload(); } break;
    case 'tabDuplicate': if (t && t.url) newTab(t.url); break;
    case 'tabCopyUrl': if (t && t.url) ctxCopy(t.url); break;
    case 'tabClose': closeTab(tabId); break;
    case 'tabCloseOthers': tabs.filter((x) => x.id !== tabId).map((x) => x.id).forEach(closeTab); activateTab(tabId); break;
    case 'tabCloseRight': {
      const i = tabs.findIndex((x) => x.id === tabId);
      tabs.slice(i + 1).map((x) => x.id).forEach(closeTab);
      break;
    }
    default: break;
  }
}

async function ctxOpenPrivate(url) {
  // the private window opens its start page; the link is handed over once it is up
  try {
    localStorage.setItem('popbro.privateOpenUrl', JSON.stringify({ url, at: Date.now() }));
    await TAURI.core.invoke('private_open');
  } catch (e) { reportError('private_open', e); }
}

function ctxBookmarkMenu(e, el) {
  const url = el.dataset.url;
  const items = [
    { type: 'head', title: el.dataset.title || hostOf(url), text: ctxShort(url, 48) },
    { type: 'item', label: tr('ctx.bmOpen'), icon: 'globe', action: { do: 'bmOpen', url } },
    { type: 'item', label: tr('ctx.openTab'), icon: 'tab-new', action: { do: 'openTab', url } },
    { type: 'item', label: tr('ctx.openPrivate'), icon: 'mask', action: { do: 'openPrivate', url } },
    { type: 'sep' },
    { type: 'item', label: tr('ctx.bmEdit'), icon: 'bookmark', action: { do: 'bmEdit', url } },
    { type: 'item', label: tr('ctx.copyLink'), icon: 'link', action: { do: 'copy', text: url } },
    { type: 'sep' },
    { type: 'item', label: tr('ctx.bmDelete'), icon: 'trash', style: 'danger', action: { do: 'bmDelete', url } },
  ];
  ctxOpen(null, e.clientX, e.clientY, items, { tab: activeId });
}

function ctxTabMenu(e, id) {
  const t = getTab(id);
  const i = tabs.findIndex((x) => x.id === id);
  const items = [
    { type: 'item', label: tr('ctx.tabNew'), icon: 'plus', shortcut: 'Strg+T', action: { do: 'tabNew' } },
    { type: 'sep' },
    { type: 'item', label: tr('ctx.reload'), icon: 'reload', disabled: !t || !t.url, action: { do: 'tabReload' } },
    { type: 'item', label: tr('ctx.tabDuplicate'), icon: 'duplicate', disabled: !t || !t.url, action: { do: 'tabDuplicate' } },
    { type: 'item', label: tr('ctx.copyUrl'), icon: 'link', disabled: !t || !t.url, action: { do: 'tabCopyUrl' } },
    { type: 'sep' },
    { type: 'item', label: tr('ctx.tabCloseOthers'), icon: 'close', disabled: tabs.length < 2, action: { do: 'tabCloseOthers' } },
    { type: 'item', label: tr('ctx.tabCloseRight'), icon: 'close', disabled: i < 0 || i >= tabs.length - 1, action: { do: 'tabCloseRight' } },
    { type: 'item', label: tr('ctx.close'), icon: 'close', style: 'danger', shortcut: 'Strg+W', action: { do: 'tabClose' } },
  ];
  const ctrl = currentLang() === 'de' ? 'Strg' : 'Ctrl';
  items.forEach((it) => { if (it.shortcut) it.shortcut = it.shortcut.replace('Strg', ctrl); });
  ctxOpen(null, e.clientX, e.clientY, items, { tab: id });
}

function setupContextMenu() {
  // UI webview: own menus for tabs; text fields get the native-backed PopBro
  // menu (via Rust); everywhere else no browser menu at all.
  document.addEventListener('contextmenu', (e) => {
    const field = e.target.closest('input, textarea, [contenteditable=""], [contenteditable="true"]');
    if (field && !field.disabled && !/^(checkbox|radio|range|color|button|submit)$/i.test(field.type || '')) return;
    e.preventDefault();
    if (!TAURI || isLocked()) return;
    const tabEl = e.target.closest('.tab[data-id]');
    if (tabEl) ctxTabMenu(e, Number(tabEl.dataset.id));
    const bmEl = e.target.closest('.bm-bubble[data-url]');
    if (bmEl) ctxBookmarkMenu(e, bmEl);
  });
  // any click in the UI closes an open menu (the overlay also closes itself on blur)
  document.addEventListener('mousedown', () => { if (ctxCurrent) invoke('ctxmenu_cancel', { req: null }); }, true);
  if (!TAURI) return;
  onNative('ctx-menu', ctxOnNative);
  onNative('ctx-closed', ({ payload }) => ctxRun(payload && payload.action));
  // a private window started from "Open link in private window"
  if (IS_PRIVATE) {
    try {
      const o = JSON.parse(localStorage.getItem('popbro.privateOpenUrl') || 'null');
      localStorage.removeItem('popbro.privateOpenUrl');
      if (o && o.url && Date.now() - o.at < 15000) {
        let tries = 0;
        const go = () => {
          if (tabs.length && activeId != null && !isLocked()) { if (!tabs.some((x) => x.url)) navigate(o.url); return; }
          if (++tries < 40) setTimeout(go, 250);
        };
        setTimeout(go, 300);
      }
    } catch { /* ignore */ }
  }
}

setupContextMenu();
