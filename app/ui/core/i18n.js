// Message catalogue. No user-facing text is written in code: everything goes through t().
let messages = {};
let locale = 'en';
let dateStyle = 'system';

export async function loadLocale(lang) {
  const tryLoad = async (l) => {
    const res = await fetch(`locales/${l}.json`);
    if (!res.ok) throw new Error('missing locale');
    return res.json();
  };
  const fallback = await tryLoad('en');
  let chosen = {};
  if (lang && lang !== 'en') {
    try { chosen = await tryLoad(lang); locale = lang; } catch { locale = 'en'; }
  } else {
    locale = 'en';
  }
  messages = { ...fallback, ...chosen };
  document.documentElement.lang = locale;
}

export function setDateStyle(style) { dateStyle = style || 'system'; }

/** t('grid.count', { count: 3 }): plural forms are objects { one, other }. */
export function t(key, vars = {}) {
  let msg = messages[key];
  if (msg == null) return key;
  if (typeof msg === 'object') {
    const rule = new Intl.PluralRules(locale).select(Number(vars.count) || 0);
    msg = msg[rule] ?? msg.other ?? '';
  }
  return msg.replace(/\{(\w+)\}/g, (_, name) => (vars[name] != null ? String(vars[name]) : `{${name}}`));
}

export function formatNumber(n) { return new Intl.NumberFormat(locale).format(n); }

export function formatBytes(bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let v = bytes, i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i += 1; }
  return `${new Intl.NumberFormat(locale, { maximumFractionDigits: v < 10 && i > 0 ? 1 : 0 }).format(v)} ${units[i]}`;
}

/** Capture times are camera-local "YYYY-MM-DDTHH:MM:SS"; show them without shifting zones. */
export function formatCaptured(iso) {
  if (!iso) return '';
  if (dateStyle === 'iso') return iso.replace('T', ' ');
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'medium' }).format(d);
}
