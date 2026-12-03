// Single, side-by-side and superimposed views. Photos arrive as screen-sized previews made by
// the core; the full embedded preview is fetched only when you zoom in.
import { h, clear } from '../../core/dom.js';
import { t } from '../../core/i18n.js';
import { imageUrl } from '../../core/backend.js';
import { state, on, emit, cursorId, compareIds, setCursor, focusPane, stepCompare } from '../../core/store.js';
import { paneLetter } from './filmstrip.js';

const PRELOAD = 2;

export function createViewer() {
  const root = h('div', { id: 'viewer' });
  const loaded = new Map(); // id -> { img, done, ready, hires }
  let zoom = 1;
  let pan = { x: 0, y: 0 };
  let token = 0;
  let superOpacity = 0.5;
  let superDifference = false;

  // Ask for a preview sized to this window in device pixels, in coarse steps so URLs repeat.
  const viewLong = () => Math.ceil(Math.max(root.clientWidth || window.innerWidth, root.clientHeight || window.innerHeight) * window.devicePixelRatio / 256) * 256;

  function load(id) {
    let f = loaded.get(id);
    if (!f) {
      const img = new Image();
      img.draggable = false;
      img.alt = state.items.get(id)?.name || '';
      img.src = imageUrl('view', id, viewLong());
      f = { img, done: false, hires: false };
      f.ready = img.decode().catch(() => {}).then(() => { f.done = true; });
      loaded.set(id, f);
    }
    return f;
  }

  function shownIds() {
    if (state.view === 'single') { const id = cursorId(); return id == null ? [] : [id]; }
    return compareIds();
  }

  function applyTransform() {
    for (const img of root.querySelectorAll('.pane img')) img.style.transform = `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`;
    if (zoom > 1.25) {
      for (const id of shownIds()) {
        const f = loaded.get(id);
        if (!f || f.hires) continue;
        f.hires = true;
        const big = new Image();
        big.src = imageUrl('full', id);
        big.decode().then(() => { f.img.src = big.src; }).catch(() => {});
      }
    }
    emit('zoom', zoom);
  }

  function resetZoom() { zoom = 1; pan = { x: 0, y: 0 }; applyTransform(); }

  /** Scale at which one photo pixel equals one screen pixel. */
  function actualSizeZoom() {
    const id = shownIds()[0];
    const meta = state.items.get(id)?.meta;
    const img = root.querySelector('.pane img');
    if (!meta || !img || !img.clientWidth) return 2;
    const turned = meta.orientation === 6 || meta.orientation === 8;
    const fullW = turned ? meta.height : meta.width;
    return Math.max(1, fullW / (img.clientWidth * window.devicePixelRatio));
  }

  function setZoom(next, at) {
    const clamped = Math.min(32, Math.max(1, next));
    if (clamped === 1) { resetZoom(); return; }
    if (at) {
      // Keep the point under the pointer still while zooming.
      const k = clamped / zoom;
      pan.x -= (at.x - pan.x) * (k - 1);
      pan.y -= (at.y - pan.y) * (k - 1);
    }
    zoom = clamped;
    applyTransform();
  }

  function decorate(pane, id, letter) {
    const item = state.items.get(id);
    pane.querySelectorAll('.badge, .scorechip, .label').forEach((n) => n.remove());
    if (!item) return;
    if (item.mark !== 'none') pane.append(h('span', { class: `badge ${item.mark}` }, t(`mark.${item.mark}`)));
    if (item.score > 0) pane.append(h('span', { class: 'scorechip' }, t('grid.score', { score: item.score })));
    const at = state.order.indexOf(id);
    const text = t('viewer.label', { name: item.name, index: at + 1, total: state.order.length });
    pane.append(h('div', { class: 'label' }, letter ? h('span', { class: 'letter' }, letter) : null, text));
  }

  function place(pane, id, mine, style) {
    const f = load(id);
    const put = (img) => { if (style) Object.assign(img.style, style); return img; };
    if (f.done) { pane.prepend(put(f.img)); return; }
    // Until the sized preview is decoded, stand in with the cached thumbnail so nothing stale
    // or blank is ever shown.
    const ph = put(h('img', { class: 'placeholder', src: imageUrl('thumb', id), alt: '', draggable: false }));
    pane.prepend(ph);
    f.ready.then(() => {
      if (mine !== token) return;
      ph.replaceWith(put(f.img));
      applyTransform();
    });
  }

  function render() {
    if (!root.isConnected || state.view === 'grid') return;
    const ids = shownIds();
    const keep = new Set();
    const centers = state.view === 'single' ? ids : [];
    for (const id of ids) keep.add(id);
    for (const c of centers) {
      const at = state.order.indexOf(c);
      for (let d = -PRELOAD; d <= PRELOAD; d++) {
        const id = state.order[at + d];
        if (id != null) keep.add(id);
      }
    }
    for (const id of loaded.keys()) if (!keep.has(id)) loaded.delete(id);
    keep.forEach(load);
    const mine = ++token;
    clear(root);
    if (!ids.length) { root.append(h('div', { class: 'empty' }, t('viewer.nothing'))); return; }
    if (state.view === 'super' && ids.length >= 2) {
      const pane = h('div', { class: 'pane super focused' });
      place(pane, ids[1], mine, { opacity: String(superOpacity), mixBlendMode: superDifference ? 'difference' : 'normal', zIndex: '1' });
      place(pane, ids[0], mine, { zIndex: '0' });
      const top = Math.min(state.focusPane, 1);
      decorate(pane, ids[top], paneLetter(top));
      root.append(pane);
    } else {
      ids.forEach((id, k) => {
        const pane = h('div', { class: `pane${ids.length > 1 && k === state.focusPane ? ' focused' : ''}`, dataset: { pane: k } });
        place(pane, id, mine);
        decorate(pane, id, ids.length > 1 ? paneLetter(k) : null);
        if (ids.length > 1) pane.addEventListener('mousedown', () => { if (state.focusPane !== k) focusPane(k); });
        root.append(pane);
      });
    }
    applyTransform();
  }

  root.addEventListener('wheel', (e) => {
    e.preventDefault();
    const pane = e.target.closest('.pane');
    let at = null;
    if (pane) {
      const r = pane.getBoundingClientRect();
      at = { x: e.clientX - (r.left + r.width / 2), y: e.clientY - (r.top + r.height / 2) };
    }
    setZoom(zoom * (1 - e.deltaY * 0.0035), at);
  }, { passive: false });
  let dragging = false;
  root.addEventListener('mousedown', (e) => { if (e.button === 0) dragging = true; });
  const onUp = () => { dragging = false; };
  const onMove = (e) => {
    if (!dragging || zoom === 1) return;
    pan.x += e.movementX; pan.y += e.movementY;
    applyTransform();
  };
  window.addEventListener('mouseup', onUp);
  window.addEventListener('mousemove', onMove);
  root.addEventListener('dblclick', () => (zoom === 1 ? setZoom(actualSizeZoom()) : resetZoom()));

  const off = [
    on('cursor', render),
    on('order', render),
    on('items', render),
    on('view', () => { if (state.view !== 'grid') { zoom = 1; pan = { x: 0, y: 0 }; } render(); }),
    on('marks', () => {
      const ids = shownIds();
      root.querySelectorAll('.pane').forEach((pane, k) => {
        const at = state.view === 'super' ? Math.min(state.focusPane, 1) : k;
        decorate(pane, ids[at], ids.length > 1 ? paneLetter(at) : null);
      });
    }),
  ];

  return {
    el: root,
    render,
    resetZoom,
    zoomIn: () => setZoom(zoom * 1.5),
    zoomOut: () => setZoom(zoom / 1.5),
    zoomActual: () => setZoom(actualSizeZoom()),
    zoom: () => zoom,
    superState: () => ({ opacity: superOpacity, difference: superDifference }),
    setSuper: (patch) => {
      if (patch.opacity !== undefined) superOpacity = patch.opacity;
      if (patch.difference !== undefined) superDifference = patch.difference;
      render();
    },
    flipSuper: () => { superOpacity = superOpacity > 0.5 ? 0 : 1; render(); emit('super'); },
    /** Single view: move through the shoot. Comparison: change the highlighted photo; the others stay. */
    step: (delta) => (state.view === 'single' ? setCursor(state.cursor + delta) : stepCompare(delta)),
    switchPane: () => focusPane(state.focusPane + 1),
    destroy: () => { off.forEach((f) => f()); window.removeEventListener('mouseup', onUp); window.removeEventListener('mousemove', onMove); },
  };
}
