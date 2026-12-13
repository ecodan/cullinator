// A small floating menu under an anchor. One at a time. Nothing here touches the DOM at
// import time so tests can import it under node.
import { h } from './dom.js';
import { registerAction } from './actions.js';
import { icon } from './icons.js';

let current = null; // { menu, anchor, off }

export function isMenuOpen() { return current !== null; }

function closeCurrent(refocus = true) {
  if (!current) return;
  const { menu, anchor, off } = current;
  current = null;
  off();
  menu.remove();
  if (anchor && anchor.isConnected) { anchor.removeAttribute('aria-expanded'); if (refocus) anchor.focus(); }
}

// Escape goes only through this action, so it layers correctly over views that use Escape.
registerAction({
  id: 'menu.close', title: 'action.menu.close', group: 'actions.group.general', keys: ['Escape'],
  layer: 'overlay', scope: 'global', when: isMenuOpen, run: () => closeCurrent(),
});

function moveFocus(step) {
  if (!current) return;
  const items = [...current.menu.querySelectorAll('[role="menuitem"]')];
  if (!items.length) return;
  const i = items.indexOf(document.activeElement);
  items[(i < 0 ? (step > 0 ? 0 : items.length - 1) : (i + step + items.length) % items.length)].focus();
}
registerAction({
  id: 'menu.next', title: 'action.menu.next', group: 'actions.group.general', keys: ['ArrowDown'],
  layer: 'overlay', scope: 'global', when: isMenuOpen, run: () => moveFocus(1),
});
registerAction({
  id: 'menu.prev', title: 'action.menu.prev', group: 'actions.group.general', keys: ['ArrowUp'],
  layer: 'overlay', scope: 'global', when: isMenuOpen, run: () => moveFocus(-1),
});

// Enter and Space choose the focused item. The global key handler preventDefaults them, so the
// browser's own button activation never happens; this action does the click instead. With focus
// outside the menu items it does nothing (and still swallows the key, so a photo doesn't open).
registerAction({
  id: 'menu.activate', title: 'action.menu.activate', group: 'actions.group.general', keys: ['Enter', 'Space'],
  layer: 'overlay', scope: 'global', when: isMenuOpen,
  run: () => {
    const el = document.activeElement;
    if (current && el && current.menu.contains(el) && el.getAttribute('role') === 'menuitem') el.click();
  },
});

/**
 * Open a menu under `anchor`. items: [{ label, hint?, title?, checked?, run }]. Closes on outside
 * pointerdown, on choosing an item, when focus leaves it, or via the `menu.close` action.
 * opts.label names the menu for screen readers. Returns a close function.
 */
export function openMenu(anchor, items, opts = {}) {
  closeCurrent();
  const buttons = items.map((item) => h('button', {
    type: 'button', role: 'menuitem', class: 'menuitem', title: item.title || item.hint || null,
    onclick: () => { closeCurrent(); item.run(); },
  },
  h('span', { class: 'check' }, item.checked ? icon('check', { size: 14 }) : null),
  h('span', { class: 'label' }, item.label),
  item.hint ? h('span', { class: 'hint' }, item.hint) : null));
  const menu = h('div', { class: 'menu', role: 'menu', 'aria-label': opts.label || null }, ...buttons);
  document.body.append(menu);
  const a = anchor.getBoundingClientRect();
  const m = menu.getBoundingClientRect();
  const left = Math.max(8, Math.min(a.left, window.innerWidth - m.width - 8));
  const top = Math.max(8, Math.min(a.bottom + 4, window.innerHeight - m.height - 8));
  menu.style.left = `${left}px`;
  menu.style.top = `${top}px`;
  const onDown = (e) => { if (!menu.contains(e.target) && !anchor.contains(e.target)) closeCurrent(); };
  window.addEventListener('pointerdown', onDown, true);
  // Focus moving to a real element outside the menu closes it, leaving focus where the user put
  // it. A null relatedTarget (WebKit does not focus buttons on click) never closes by itself.
  const onOut = (e) => {
    const to = e.relatedTarget;
    if (to && !menu.contains(to) && !anchor.contains(to)) closeCurrent(false);
  };
  menu.addEventListener('focusout', onOut);
  anchor.setAttribute('aria-expanded', 'true');
  current = { menu, anchor, off: () => window.removeEventListener('pointerdown', onDown, true) };
  const mine = current;
  if (buttons[0]) buttons[0].focus();
  return () => { if (current === mine) closeCurrent(); };
}
