// Tiny i18n layer. Strings live in window.POPBRO_STRINGS[lang][key], one file
// per language in js/lang/<code>.js (each calls registerStrings). Lookups fall
// back to English, then German (the source language), then the key itself.
// Static markup: data-i18n / data-i18n-html / data-i18n-title /
// data-i18n-placeholder / data-i18n-aria + applyI18n(). Switch language with
// setLang('en'); it fires "popbro-lang-change" so dynamic UI can refresh.
// The choice is kept in localStorage (not sensitive) so the lock screen is
// localized before the vault is unlocked.
window.POPBRO_STRINGS = window.POPBRO_STRINGS || {};
const LANG_KEY = 'popbro.lang';

/* Supported languages: code, native name, English name, BCP-47 locale, direction */
const POPBRO_LANGS = [
  { code: 'de', name: 'Deutsch', en: 'German', locale: 'de-DE' },
  { code: 'en', name: 'English', en: 'English', locale: 'en-US' },
  { code: 'es', name: 'Español', en: 'Spanish', locale: 'es-ES' },
  { code: 'fr', name: 'Français', en: 'French', locale: 'fr-FR' },
  { code: 'pt', name: 'Português', en: 'Portuguese', locale: 'pt-BR' },
  { code: 'it', name: 'Italiano', en: 'Italian', locale: 'it-IT' },
  { code: 'nl', name: 'Nederlands', en: 'Dutch', locale: 'nl-NL' },
  { code: 'pl', name: 'Polski', en: 'Polish', locale: 'pl-PL' },
  { code: 'tr', name: 'Türkçe', en: 'Turkish', locale: 'tr-TR' },
  { code: 'ru', name: 'Русский', en: 'Russian', locale: 'ru-RU' },
  { code: 'uk', name: 'Українська', en: 'Ukrainian', locale: 'uk-UA' },
  { code: 'ar', name: 'العربية', en: 'Arabic', locale: 'ar', dir: 'rtl' },
  { code: 'hi', name: 'हिन्दी', en: 'Hindi', locale: 'hi-IN' },
  { code: 'zh', name: '简体中文', en: 'Chinese, Simplified', locale: 'zh-CN' },
  { code: 'ja', name: '日本語', en: 'Japanese', locale: 'ja-JP' },
  { code: 'ko', name: '한국어', en: 'Korean', locale: 'ko-KR' },
  { code: 'id', name: 'Bahasa Indonesia', en: 'Indonesian', locale: 'id-ID' },
];

const langInfo = (code) => POPBRO_LANGS.find((l) => l.code === code);

/* navigator.language if we support it ("pt-BR" -> "pt", "zh-Hans-CN" -> "zh"), else English */
function detectLang() {
  const wanted = [...(navigator.languages || []), navigator.language].filter(Boolean);
  for (const w of wanted) {
    const base = String(w).toLowerCase().split(/[-_]/)[0];
    if (langInfo(base)) return base;
  }
  return 'en';
}

function currentLang() {
  const saved = localStorage.getItem(LANG_KEY);
  return langInfo(saved) ? saved : detectLang();
}

/* Locale for Intl date/time formatting */
function currentLocale() {
  return (langInfo(currentLang()) || {}).locale || 'en-US';
}

function registerStrings(lang, strings) {
  POPBRO_STRINGS[lang] = Object.assign(POPBRO_STRINGS[lang] || {}, strings);
}

function t(key, params) {
  const S = window.POPBRO_STRINGS;
  let s = (S[currentLang()] || {})[key];
  if (s == null) s = (S.en || {})[key];
  if (s == null) s = (S.de || {})[key];
  if (s == null) s = key;
  if (params) s = s.replace(/\{(\w+)\}/g, (m, k) => (params[k] != null ? params[k] : m));
  return s;
}

/* data-i18n-html is only for our own static strings (bold markup), never user data */
function applyI18n(root = document) {
  root.querySelectorAll('[data-i18n]').forEach((el) => { el.textContent = t(el.dataset.i18n); });
  root.querySelectorAll('[data-i18n-html]').forEach((el) => { el.innerHTML = t(el.dataset.i18nHtml); });
  root.querySelectorAll('[data-i18n-title]').forEach((el) => { el.title = t(el.dataset.i18nTitle); });
  root.querySelectorAll('[data-i18n-placeholder]').forEach((el) => { el.placeholder = t(el.dataset.i18nPlaceholder); });
  root.querySelectorAll('[data-i18n-aria]').forEach((el) => { el.setAttribute('aria-label', t(el.dataset.i18nAria)); });
}

function applyLangAttrs() {
  const info = langInfo(currentLang()) || langInfo('en');
  document.documentElement.lang = info.code;
  document.documentElement.dir = info.dir || 'ltr';
}

function setLang(lang) {
  if (!langInfo(lang)) lang = 'en';
  localStorage.setItem(LANG_KEY, lang);
  applyLangAttrs();
  applyI18n();
  document.dispatchEvent(new CustomEvent('popbro-lang-change', { detail: { lang } }));
}

/* Known (German) error strings from the Rust side, shown in the user's language */
function localizeError(err) {
  const s = String(err);
  if (s === 'Falsches Passwort') return t('err.wrongPw');
  if (s === 'Tresor ist gesperrt') return t('err.locked');
  if (s === 'Tresor ist bereits eingerichtet') return t('err.already');
  if (/^Mindestens \d+ Zeichen$/.test(s)) return t('lock.errLen');
  let m = /^Falsche PIN \((\d+)\)$/.exec(s);
  if (m) return t('pin.wrong', { n: m[1] });
  if (s === 'PIN gesperrt') return t('pin.locked');
  if (s.startsWith('PIN ungültig')) return t('pin.invalid');
  if (s === 'PIN muss 4 bis 8 Ziffern haben') return t('pin.errFormat');
  return s;
}

applyLangAttrs();

/* Alias for code where `t` is a local variable (app.js uses `t` for tabs) */
const tr = t;
