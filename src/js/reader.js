// Reader mode (F9, book icon in the address bar, menu): a calm text view of
// the current article, drawn inside the page by src-tauri/src/reader.js.
registerStrings('de', { 'rd.title': 'Lesemodus', 'rd.tip': 'Lesemodus (F9)', 'rd.none': 'Lesemodus geht nur auf Webseiten' });
registerStrings('en', { 'rd.title': 'Reader view', 'rd.tip': 'Reader view (F9)', 'rd.none': 'Reader view works on web pages only' });

function readerToggle() {
  const t = getTab(activeId);
  if (!t || !/^https?:/i.test(t.url || '')) { if (typeof privToast === 'function') privToast(tr('rd.none'), 'err'); return; }
  if (typeof closeMenu === 'function') closeMenu();
  invoke('tab_reader', { id: t.id });
}

(() => {
  const btn = document.getElementById('btn-reader');
  hydrateIcons(btn);
  btn.addEventListener('click', (e) => { e.stopPropagation(); readerToggle(); });
  document.getElementById('menu-reader').onclick = () => readerToggle();
  document.addEventListener('keydown', (e) => { if (e.key === 'F9') { e.preventDefault(); readerToggle(); } });
  if (TAURI) onNative('dl-key', ({ payload: { kind } }) => { if (kind === 'reader') readerToggle(); });
  applyI18n(document.getElementById('menu'));
  applyI18n(document.getElementById('island'));
  applyI18n(btn.parentElement);
})();
