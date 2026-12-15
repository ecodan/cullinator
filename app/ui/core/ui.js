// Small shared building blocks: disclosure, stars, keycap. Nothing here touches the
// DOM at import time, so the pure helpers can be tested under node.
import { h } from './dom.js';
import { t } from './i18n.js';
import { icon } from './icons.js';
import { openHelp } from './help.js';

const MODS = { shift: '⇧', ctrl: '⌃', control: '⌃', alt: '⌥', option: '⌥', meta: '⌘', cmd: '⌘', command: '⌘' };
const NAMED = {
  arrowright: '→', arrowleft: '←', arrowup: '↑', arrowdown: '↓', space: '␣', escape: 'Esc', esc: 'Esc',
  enter: '↩', return: '↩', backspace: '⌫', delete: '⌦', tab: '⇥',
};

/** 'Shift+A' -> '⇧A', 'Meta+O' -> '⌘O', 'ArrowRight' -> '→'. Modifiers come first, as on a Mac. */
export function formatCombo(combo) {
  const parts = String(combo).split(/\+(?=.)/).filter(Boolean);
  const key = parts.pop() ?? '';
  const mods = parts.map((m) => MODS[m.toLowerCase()] ?? m);
  const k = NAMED[key.toLowerCase()] ?? (key.length === 1 ? key.toUpperCase() : key);
  return mods.join('') + k;
}

export function keycap(combo) {
  return h('kbd', { class: 'key' }, formatCombo(combo));
}

const openKey = (id) => `cullinator.open.${id}`;
const readOpen = (id, fallback) => {
  try {
    const v = localStorage.getItem(openKey(id));
    return v == null ? fallback : v === '1';
  } catch { return fallback; }
};
const writeOpen = (id, open) => { try { localStorage.setItem(openKey(id), open ? '1' : '0'); } catch { /* not remembered */ } };

/** A collapsible section. `open` is only the first-time default; after that the saved state wins. */
export function disclosure({ id, title, aside, open, focusKey }, body) {
  const bodyId = `disclosure-${id}`;
  const content = h('div', { class: 'disclosure-body', id: bodyId }, body);
  const header = h('button', { class: 'disclosure', type: 'button', 'aria-controls': bodyId, 'data-focus': focusKey },
    icon('chevron-r', { size: 12 }), h('span', null, title),
    aside != null ? h('span', { class: 'aside' }, aside) : null);
  const set = (isOpen) => {
    header.setAttribute('aria-expanded', String(isOpen));
    content.hidden = !isOpen;
  };
  set(readOpen(id, !!open));
  header.addEventListener('click', () => {
    const next = header.getAttribute('aria-expanded') !== 'true';
    set(next);
    writeOpen(id, next);
  });
  return h('div', { class: 'disclosure-section' }, header, content);
}

/** A small round "?" that opens Help at `paneKey`'s page (a key of the core's pane table: "import", "compare", ...). */
export function helpButton(paneKey) {
  return h('button', {
    class: 'helpbtn', type: 'button', 'data-help-pane': paneKey, title: t('help.pane'), 'aria-label': t('help.pane'),
    onclick: () => openHelp(paneKey),
  }, '?');
}

/** Five star buttons. Clicking the current value clears it (onChange(0)). */
export function stars({ value, label, onChange, focusKey }) {
  const buttons = [1, 2, 3, 4, 5].map((n) => h('button', {
    class: `star${n <= value ? ' on' : ''}`, type: 'button', 'aria-pressed': String(n === value),
    'data-focus': focusKey ? `${focusKey}.${n}` : undefined,
    title: t('ui.stars.set', { score: n }), 'aria-label': t('ui.stars.set', { score: n }),
    onclick: () => onChange(n === value ? 0 : n),
  }, icon('star', { size: 14 })));
  return h('div', { class: 'stars', role: 'group', 'aria-label': label }, buttons);
}
