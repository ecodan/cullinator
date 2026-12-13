// A strip of thumbnails under the photo views. It shows where you are in the shoot and, in a
// comparison, exactly which photos are on screen (lettered to match the panes).
import { h, clear } from '../../core/dom.js';
import { t } from '../../core/i18n.js';
import { imageUrl } from '../../core/backend.js';
import { state, on, setCursor, compareIds, setComparePhoto } from '../../core/store.js';

const CELL = 110; // width of one thumbnail (104px) plus the 6px gap, matching styles.css

export const paneLetter = (k) => String.fromCharCode(65 + k);

export function createFilmstrip() {
  const root = h('div', { id: 'filmstrip', role: 'listbox', 'aria-label': t('filmstrip.label') });
  let queued = false;

  function render() {
    queued = false;
    if (!root.isConnected) return;
    clear(root);
    const comparing = state.view === 'compare' || state.view === 'super';
    const shown = comparing ? compareIds() : [state.order[state.cursor]];
    const focusedId = comparing ? shown[Math.min(state.focusPane, shown.length - 1)] : shown[0];
    const total = state.order.length;
    const room = Math.max(3, Math.floor(root.clientWidth / CELL));
    const first = Math.max(0, Math.min(state.cursor - Math.floor(room / 2), total - room));
    for (let i = first; i < Math.min(total, first + room); i++) {
      const id = state.order[i];
      const item = state.items.get(id);
      if (!item) continue;
      const pane = shown.indexOf(id);
      const cell = h('button', {
        class: `frame${pane >= 0 ? ' shown' : ''}${comparing && id === focusedId ? ' focused' : ''}${item.mark === 'dump' ? ' dumped' : ''}`,
        role: 'option', 'aria-selected': String(pane >= 0), title: item.name,
        onclick: () => (comparing ? setComparePhoto(id) : setCursor(i)),
      });
      if (!item.pending && !(item.meta && item.meta.error)) cell.append(h('img', { src: imageUrl('thumb', id, undefined, item.edit_version), alt: item.name, draggable: false }));
      if (item.mark !== 'none') cell.append(h('span', { class: `dot ${item.mark}`, title: t(`mark.${item.mark}`) }));
      if (comparing && pane >= 0) cell.append(h('span', { class: 'letter' }, paneLetter(pane)));
      root.append(cell);
    }
  }

  const soon = () => { if (!queued) { queued = true; requestAnimationFrame(render); } };
  const resize = new ResizeObserver(soon);
  resize.observe(root);
  const off = ['cursor', 'order', 'items', 'view', 'marks'].map((name) => on(name, soon));

  return { el: root, render, destroy: () => { off.forEach((f) => f()); resize.disconnect(); } };
}
