// The thumbnail grid. Only the rows on screen exist in the page, so 5,000 photos cost the same
// as 50.
import { h, clear } from '../../core/dom.js';
import { t } from '../../core/i18n.js';
import { imageUrl } from '../../core/backend.js';
import { icon } from '../../core/icons.js';
import { showNoMatch, totalInShoot } from '../../core/filters.js';
import { clearFilters } from './scope.js';
import { state, on, setCursor, toggleSelected, selectRange, setView } from '../../core/store.js';

// Everything in a tile that is not the picture: the caption row (30px), the tile's 5px padding
// on both sides and the card's 1px border on both sides, matching `.tile` in styles.css.
const CAPTION = 42;
const TILE_PAD = 5;

export function createGrid() {
  const spacer = h('div', { class: 'spacer' });
  const root = h('div', { id: 'grid', tabindex: '0', role: 'listbox', 'aria-label': t('grid.label'), 'aria-multiselectable': 'true' }, spacer);
  // Shown when the shoot has photos but the filters leave none; an empty folder keeps its own state.
  const noMatch = h('div', { class: 'no-match', hidden: true },
    h('p', {}, t('cull.no_match')),
    h('button', { class: 'btn', type: 'button', onclick: clearFilters }, t('cull.clear_filters')));
  root.append(noMatch);
  const tiles = new Map(); // index -> element
  let cols = 1;
  let tileW = 220;
  let tileH = 220;

  function measure() {
    const want = state.settings.thumb_size || 220;
    cols = Math.max(1, Math.floor(root.clientWidth / want));
    tileW = Math.floor(root.clientWidth / cols);
    tileH = Math.round((tileW - 2 * TILE_PAD - 2) * 0.75) + CAPTION; // the picture itself is 4:3
    spacer.style.height = `${Math.ceil(state.order.length / cols) * tileH}px`;
  }

  function fill(el, index) {
    const id = state.order[index];
    const item = state.items.get(id);
    el.dataset.index = index;
    el.dataset.id = id;
    el.style.cssText = `left:${(index % cols) * tileW}px;top:${Math.floor(index / cols) * tileH}px;width:${tileW}px;height:${tileH}px`;
    el.className = `tile${index === state.cursor ? ' cursor' : ''}${state.selected.has(id) ? ' selected' : ''}${item && item.mark === 'dump' ? ' dumped' : ''}${item && item.edited ? ' edited' : ''}`;
    el.setAttribute('aria-selected', String(state.selected.has(id)));
    const pic = el.querySelector('.pic');
    clear(pic);
    if (!item) return;
    if (item.pending) pic.append(h('div', { class: 'state' }, t('grid.pending')));
    else if (item.meta && item.meta.error) pic.append(h('div', { class: 'state error', title: item.meta.error }, t('grid.unreadable')));
    else pic.append(h('img', { src: imageUrl('thumb', id, undefined, item.edit_version), alt: item.name, draggable: false, loading: 'eager', decoding: 'async' }));
    if (item.mark !== 'none') pic.append(h('span', { class: `badge ${item.mark}` }, t(`mark.${item.mark}`)));
    if (item.edited) pic.append(h('span', { class: 'editchip', title: t('grid.edited.help') }, t('grid.edited')));
    if (item.motion) pic.append(h('span', { class: 'livechip', title: t('grid.live.help') }, t('grid.live')));
    el.querySelector('.name').textContent = item.name;
    const meta = el.querySelector('.meta');
    meta.hidden = !(item.score > 0);
    meta.querySelector('.score').textContent = String(item.score);
    const pairedHeif = item.paired && /\.(heic|heif|hif)$/i.test(item.paired);
    const kind = item.paired ? t(pairedHeif ? 'grid.kind.pair_heic' : 'grid.kind.pair') : t(`grid.kind.${item.kind}`);
    el.title = `${item.name} \u2014 ${kind}`;
  }

  function render(force = false) {
    if (!root.isConnected) return;
    measure();
    noMatch.hidden = !showNoMatch(state.order.length, totalInShoot(state.items.size, state.counts, state.filter));
    const rows = Math.ceil(state.order.length / cols);
    const first = Math.max(0, Math.floor(root.scrollTop / tileH) - 2);
    const last = Math.min(rows - 1, Math.ceil((root.scrollTop + root.clientHeight) / tileH) + 2);
    const want = new Set();
    for (let r = first; r <= last; r++) {
      for (let c = 0; c < cols; c++) {
        const i = r * cols + c;
        if (i < state.order.length) want.add(i);
      }
    }
    for (const [i, el] of tiles) {
      if (!want.has(i) || Number(el.dataset.id) !== state.order[i]) { el.remove(); tiles.delete(i); }
    }
    for (const i of want) {
      let el = tiles.get(i);
      if (!el) {
        el = h('div', { class: 'tile', role: 'option' },
          h('div', { class: 'box' }, h('div', { class: 'pic' }), h('div', { class: 'cap' }, h('span', { class: 'name' }),
            h('span', { class: 'meta', hidden: true }, icon('star', { size: 10 }), h('span', { class: 'score' }))),
          // Built once; the `selected` class shows it, so cursor moves never touch the DOM.
          h('span', { class: 'selcheck' }, icon('check', { size: 11 }))));
        spacer.append(el);
        tiles.set(i, el);
        fill(el, i);
      } else if (force) {
        fill(el, i);
      } else {
        // Cheap path while scrolling: position and highlight only.
        const id = state.order[i];
        el.style.cssText = `left:${(i % cols) * tileW}px;top:${Math.floor(i / cols) * tileH}px;width:${tileW}px;height:${tileH}px`;
        el.classList.toggle('cursor', i === state.cursor);
        el.classList.toggle('selected', state.selected.has(id));
        el.setAttribute('aria-selected', String(state.selected.has(id)));
      }
    }
  }

  function scrollToCursor() {
    measure();
    const top = Math.floor(state.cursor / cols) * tileH;
    if (top < root.scrollTop) root.scrollTop = top;
    else if (top + tileH > root.scrollTop + root.clientHeight) root.scrollTop = top + tileH - root.clientHeight;
  }

  root.addEventListener('scroll', () => render(), { passive: true });
  // Re-layout on the next frame: laying out inside the observer callback makes the browser
  // report a resize loop.
  let resizeFrame = 0;
  const resize = new ResizeObserver(() => { cancelAnimationFrame(resizeFrame); resizeFrame = requestAnimationFrame(() => render(true)); });
  resize.observe(root);

  spacer.addEventListener('click', (e) => {
    const tile = e.target.closest('.tile');
    if (!tile) return;
    const index = Number(tile.dataset.index);
    if (e.metaKey || e.ctrlKey) toggleSelected(index);
    else if (e.shiftKey) selectRange(index);
    else setCursor(index);
  });
  spacer.addEventListener('dblclick', (e) => {
    const tile = e.target.closest('.tile');
    if (!tile) return;
    setCursor(Number(tile.dataset.index));
    setView('single');
  });

  const off = [
    on('order', () => { tiles.forEach((el) => el.remove()); tiles.clear(); render(true); }),
    on('items', () => render(true)),
    // Only the tiles whose mark changed are rebuilt.
    on('marks', (ids) => {
      const changed = new Set(ids || []);
      for (const [i, el] of tiles) if (!ids || changed.has(state.order[i])) fill(el, i);
    }),
    // Moving the cursor only restyles tiles. Rebuilding them here would swap the <img> under
    // the pointer between the two clicks of a double-click, and the browser would drop it.
    on('cursor', () => { scrollToCursor(); render(); }),
    on('settings', () => render(true)),
  ];

  return {
    el: root,
    render: () => { render(true); scrollToCursor(); },
    columns: () => { measure(); return cols; },
    rowsPerPage: () => Math.max(1, Math.floor(root.clientHeight / tileH)),
    destroy: () => { off.forEach((f) => f()); resize.disconnect(); },
  };
}
