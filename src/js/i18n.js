// Tiny i18n layer. Strings live in window.POPBRO_STRINGS[lang][key];
// every lookup falls back to German (the source language), then to the key.
// Register strings with registerStrings('de', {...}); translate static markup
// with data-i18n / data-i18n-title / data-i18n-placeholder / data-i18n-aria
// attributes and applyI18n(). Switch language: setLang('en') (fires
// "popbro-lang-change" so dynamic UI can refresh).
window.POPBRO_STRINGS = window.POPBRO_STRINGS || {};
const LANG_KEY = 'popbro.lang';

function currentLang() {
  return localStorage.getItem(LANG_KEY) || document.documentElement.lang || 'de';
}

function registerStrings(lang, strings) {
  POPBRO_STRINGS[lang] = Object.assign(POPBRO_STRINGS[lang] || {}, strings);
}

function t(key, params) {
  const S = window.POPBRO_STRINGS;
  let s = (S[currentLang()] || {})[key];
  if (s == null) s = (S.de || {})[key];
  if (s == null) s = key;
  if (params) s = s.replace(/\{(\w+)\}/g, (m, k) => (params[k] != null ? params[k] : m));
  return s;
}

function applyI18n(root = document) {
  root.querySelectorAll('[data-i18n]').forEach((el) => { el.textContent = t(el.dataset.i18n); });
  root.querySelectorAll('[data-i18n-title]').forEach((el) => { el.title = t(el.dataset.i18nTitle); });
  root.querySelectorAll('[data-i18n-placeholder]').forEach((el) => { el.placeholder = t(el.dataset.i18nPlaceholder); });
  root.querySelectorAll('[data-i18n-aria]').forEach((el) => { el.setAttribute('aria-label', t(el.dataset.i18nAria)); });
}

function setLang(lang) {
  localStorage.setItem(LANG_KEY, lang);
  document.documentElement.lang = lang;
  applyI18n();
  document.dispatchEvent(new CustomEvent('popbro-lang-change', { detail: { lang } }));
}
