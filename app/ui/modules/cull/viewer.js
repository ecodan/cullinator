// Single, side-by-side and superimposed views. Photos arrive as screen-sized previews made by
// the core; the full embedded preview is fetched only when you zoom in. A Live Photo's motion
// plays over its photo on request, once, and then the photo shows again.
import { h, clear } from '../../core/dom.js';
import { t, formatNumber } from '../../core/i18n.js';
import { icon } from '../../core/icons.js';
import { formatCombo } from '../../core/ui.js';
import { call, imageUrl, motionUrl } from '../../core/backend.js';
import { setContext, runAction, keysFor } from '../../core/actions.js';
import { startCrop } from './crop.js';
import { commit } from './edits.js';
import { state, on, emit, cursorId, compareIds, targetIds, setCursor, focusPane, stepCompare } from '../../core/store.js';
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

  // The floating bar and the photo pills are built once and put back after every redraw (which
  // clears the root). Events only change their attributes, text and `hidden`, never the elements.
  const chrome = buildChrome();

  // Ask for a preview sized to this window in device pixels, in coarse steps so URLs repeat.
  const viewLong = () => Math.ceil(Math.max(root.clientWidth || window.innerWidth, root.clientHeight || window.innerHeight) * window.devicePixelRatio / 256) * 256;

  const versionOf = (id) => state.items.get(id)?.edit_version || 0;

  function load(id) {
    let f = loaded.get(id);
    if (f && f.ver !== versionOf(id) && !f.swapping) { loaded.delete(id); f = null; }
    if (!f) {
      const img = new Image();
      img.draggable = false;
      img.alt = state.items.get(id)?.name || '';
      img.src = imageUrl('view', id, viewLong(), versionOf(id));
      f = { img, done: false, hires: false, ver: versionOf(id) };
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
        big.src = imageUrl('full', id, undefined, f.ver);
        big.decode().then(() => { f.img.src = big.src; }).catch(() => {});
      }
    }
    updateChrome();
    emit('zoom', zoom);
  }

  /**
   * A shown photo's edit changed: fetch the new picture and swap it in once decoded, keeping
   * the old one on screen meanwhile. Replies that arrive after a newer one are dropped.
   */
  function refreshEdited(ids) {
    for (const id of ids) {
      const f = loaded.get(id);
      if (!f) continue;
      const ver = versionOf(id);
      if (f.ver === ver) continue;
      f.want = ver;
      f.swapping = true;
      const next = new Image();
      next.draggable = false;
      next.alt = f.img.alt;
      next.className = f.img.className;
      next.src = imageUrl('view', id, viewLong(), ver);
      next.decode().then(() => {
        if (loaded.get(id) !== f || f.want !== ver) return;
        next.style.cssText = f.img.style.cssText;
        if (f.img.isConnected) f.img.replaceWith(next);
        f.img = next;
        f.ver = ver;
        f.done = true;
        f.hires = false;
        f.swapping = false;
        if (zoom > 1.25) applyTransform();
      }).catch(() => { if (f.want === ver) f.swapping = false; });
    }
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

  // The motion clip playing now: { id, video }.
  let playing = null;
  // The photo list changed while a clip played; redraw once it ends rather than cut it off.
  let staleWhilePlaying = false;

  function stopMotion() {
    if (!playing) return;
    playing.video.pause();
    playing.video.remove();
    root.querySelectorAll('.livechip.playing').forEach((c) => c.classList.remove('playing'));
    playing = null;
    updateChrome();
  }

  /** Play the motion of the Live Photo in `pane` (or stop it if it is playing). */
  function playMotion(pane, id) {
    const item = state.items.get(id);
    if (!pane || !item || !item.motion) return;
    if (playing && playing.id === id) {
      stopMotion();
      if (staleWhilePlaying) { staleWhilePlaying = false; render(); }
      return;
    }
    stopMotion();
    const video = h('video', { class: 'motion', muted: true, playsInline: true, preload: 'auto', src: motionUrl(id) });
    video.muted = true;
    const done = () => {
      if (!playing || playing.video !== video) return;
      stopMotion();
      if (staleWhilePlaying) { staleWhilePlaying = false; render(); }
    };
    video.addEventListener('ended', done);
    video.addEventListener('error', done);
    pane.append(video);
    pane.querySelector('.livechip')?.classList.add('playing');
    playing = { id, video };
    updateChrome();
    video.play().catch(done);
  }

  /** The motion action: the single view's photo, or the highlighted one in a comparison. */
  function playFocused() {
    if (state.view !== 'single' && state.view !== 'compare') return;
    const ids = shownIds();
    const k = state.view === 'single' ? 0 : Math.min(state.focusPane, ids.length - 1);
    playMotion(root.querySelectorAll('.pane')[k], ids[k]);
  }

  /** A comparison pane's own mark and score, so the other photo's mark stays visible. Created once per pane. */
  function updatePaneMark(pane, item) {
    let box = pane.querySelector('.panemark');
    if (!box) {
      box = h('span', { class: 'vpill panemark' }, h('span', { class: 'badge' }),
        h('span', { class: 'vscore' }, icon('star', { size: 12 }), h('span')));
      pane.append(box);
    }
    const [badge, score] = box.children;
    const m = item.mark !== 'none' ? item.mark : null;
    badge.hidden = !m;
    badge.className = `badge ${m || ''}`;
    badge.textContent = m ? t(`mark.${m}`) : '';
    score.hidden = !(item.score > 0);
    score.lastChild.textContent = formatNumber(item.score);
    box.hidden = !m && score.hidden;
  }

  function decorate(pane, id, letter) {
    const item = state.items.get(id);
    pane.querySelectorAll('.label, .livechip').forEach((n) => n.remove());
    if (!item) return;
    if (letter && !pane.classList.contains('super')) updatePaneMark(pane, item);
    if (item.motion && !pane.classList.contains('super')) {
      const chip = h('button', {
        class: `livechip${playing && playing.id === id ? ' playing' : ''}`,
        title: t('viewer.live.help'),
        onmousedown: (e) => e.stopPropagation(),
        ondblclick: (e) => e.stopPropagation(),
        onclick: (e) => { e.stopPropagation(); playMotion(pane, id); },
      }, t('viewer.live'));
      pane.append(chip);
    }
    const at = state.order.indexOf(id);
    const text = t('viewer.label', { name: item.name, index: at + 1, total: state.order.length });
    pane.append(h('div', { class: 'label' }, letter ? h('span', { class: 'letter' }, letter) : null, text));
  }

  /** Build the bar and pills. Every button runs the named action, so keys and buttons agree. */
  function buildChrome() {
    const btn = (cls, action, ic, labelKey, withText) => h('button', {
      class: `vb ${cls}`, type: 'button', 'aria-label': t(labelKey), onclick: () => runAction(action),
    }, icon(ic, { size: 14 }), withText ? h('span', { class: 'label' }, t(withText)) : null);
    const prev = btn('prev', 'nav.prev', 'chevron-l', 'action.nav.prev');
    const next = btn('next', 'nav.next', 'chevron-r', 'action.nav.next');
    const marks = ['keep', 'dump', 'skip'].map((m) => btn(`mk ${m}`, `mark.${m}`, { keep: 'check', dump: 'x', skip: 'skip' }[m], `mark.action.${m}`, `mark.action.${m}`));
    const zout = btn('zout', 'zoom.out', 'zoom-out', 'action.zoom.out');
    const fitIcon = icon('fit', { size: 14 });
    const fitText = h('span', { class: 'label' });
    const fit = h('button', { class: 'vb fit', type: 'button', onclick: () => runAction('zoom.actual') }, fitIcon, fitText);
    const zin = btn('zin', 'zoom.in', 'zoom', 'action.zoom.in');
    const play = btn('play', 'motion.play', 'play', 'action.motion.play');
    const bar = h('div', { class: 'vbar', role: 'toolbar', 'aria-label': t('viewer.bar'),
      onmousedown: (e) => e.stopPropagation(), ondblclick: (e) => e.stopPropagation() },
    prev, next, h('span', { class: 'vsep' }), ...marks, h('span', { class: 'vsep' }), zout, fit, zin, h('span', { class: 'vsep play-sep' }), play);
    const badge = h('span', { class: 'badge' });
    const scoreText = h('span');
    const score = h('span', { class: 'vscore' }, icon('star', { size: 12 }), scoreText);
    const position = h('span', { class: 'vpill br' });
    const el = h('div', { class: 'vchrome' }, h('span', { class: 'vpill tr' }, badge, score), position, bar);
    return { el, bar, prev, next, marks, zout, fit, fitText, zin, play, badge, score, scoreText, position };
  }

  const keyTitle = (action, label) => {
    const k = keysFor(action)[0];
    return k ? `${label} (${formatCombo(k)})` : label;
  };

  /** Zoom as the pill shows it: Fit, or the share of the photo's own pixels on screen. */
  function zoomText() {
    if (zoom === 1) return t('cull.zoom.fit');
    const percent = Math.round((zoom / actualSizeZoom()) * 100);
    return t('viewer.zoom_percent', { percent: formatNumber(percent) });
  }

  /** Bring the bar and pills up to date with the focused photo and zoom. Attributes only. */
  function updateChrome() {
    if (!root.isConnected || state.view === 'grid') return;
    const c = chrome;
    root.dataset.view = state.view;
    const id = targetIds()[0];
    const item = id == null ? null : state.items.get(id);
    const single = state.view === 'single';
    const first = state.order.indexOf(id) <= 0;
    c.prev.disabled = single ? state.cursor <= 0 : first;
    c.next.disabled = single ? state.cursor >= state.order.length - 1 : state.order.indexOf(id) >= state.order.length - 1;
    c.prev.title = keyTitle('nav.prev', t('action.nav.prev'));
    c.next.title = keyTitle('nav.next', t('action.nav.next'));
    ['keep', 'dump', 'skip'].forEach((m, i) => {
      const b = c.marks[i];
      b.disabled = !item;
      b.setAttribute('aria-pressed', String(item?.mark === m));
      b.title = keyTitle(`mark.${m}`, t(`mark.action.${m}`));
    });
    c.zout.disabled = zoom <= 1;
    c.zout.title = keyTitle('zoom.out', t('action.zoom.out'));
    c.zin.title = keyTitle('zoom.in', t('action.zoom.in'));
    const atFit = zoom === 1;
    c.fitText.textContent = atFit ? t('cull.zoom.actual') : t('cull.zoom.fit');
    c.fit.setAttribute('aria-label', atFit ? t('viewer.zoom_actual') : t('viewer.zoom_fit'));
    c.fit.title = keyTitle('zoom.actual', t('action.zoom.actual'));
    const canPlay = !!item?.motion && state.view !== 'super';
    c.play.hidden = !canPlay;
    c.bar.querySelector('.play-sep').hidden = !canPlay;
    c.play.setAttribute('aria-pressed', String(!!playing && playing.id === id));
    c.play.title = keyTitle('motion.play', t('action.motion.play'));
    const m = item && item.mark !== 'none' ? item.mark : null;
    c.badge.hidden = !m;
    c.badge.className = `badge ${m || ''}`;
    c.badge.textContent = m ? t(`mark.${m}`) : '';
    c.score.hidden = !(item && item.score > 0);
    c.scoreText.textContent = item ? formatNumber(item.score) : '';
    c.score.title = item ? t('grid.score', { score: item.score }) : '';
    c.el.querySelector('.vpill.tr').hidden = state.view === 'compare' || (!m && c.score.hidden);
    const at = state.order.indexOf(id);
    c.position.hidden = !item || at < 0;
    c.position.textContent = t('viewer.position', { index: formatNumber(at + 1), total: formatNumber(state.order.length), zoom: zoomText() });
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

  let cropping = null;

  /** Crop mode for the photo in the single view. The core shows it turned but not cropped. */
  async function startCropMode() {
    if (state.view !== 'single' || cropping) return;
    const id = cursorId();
    if (id == null) return;
    // An empty save drops any draft left over, so what we start from is the saved edit.
    await call('edit_set', { ids: [id], change: {}, draft: false });
    const { edit } = await call('edit_get', { id });
    await call('edit_set', { ids: [id], change: { crop: null, angle: 0 }, draft: true });
    resetZoom();
    const src = imageUrl('view', id, viewLong(), `crop${Date.now()}`);
    const finish = () => { cropping = null; document.body.classList.remove('cropping'); setContext({ view: state.view }); render(); };
    setContext({ view: 'crop' });
    // The panel's own buttons would change the photo under the overlay.
    document.body.classList.add('cropping');
    cropping = startCrop(root, src, edit,
      (change) => { finish(); commit([id], change); },
      // An empty save drops the draft and changes nothing (no undo step).
      () => { finish(); commit([id], {}); });
  }

  function render() {
    if (!root.isConnected || state.view === 'grid' || cropping) return;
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
    if (playing) { playing.video.pause(); playing = null; }
    staleWhilePlaying = false;
    clear(root);
    root.append(chrome.el);
    if (!ids.length) { root.append(h('div', { class: 'empty' }, t('viewer.nothing'))); updateChrome(); return; }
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
    updateChrome();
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
    on('items', () => { if (playing) { staleWhilePlaying = true; updateChrome(); } else render(); }),
    on('edited', refreshEdited),
    on('view', () => { if (cropping) cropping.cancel(); if (state.view !== 'grid') { zoom = 1; pan = { x: 0, y: 0 }; } render(); }),
    on('marks', () => {
      const ids = shownIds();
      root.querySelectorAll('.pane').forEach((pane, k) => {
        const at = state.view === 'super' ? Math.min(state.focusPane, 1) : k;
        decorate(pane, ids[at], ids.length > 1 ? paneLetter(at) : null);
      });
      updateChrome();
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
    startCrop: startCropMode,
    playMotion: playFocused,
    cropping: () => cropping,
    destroy: () => { stopMotion(); if (cropping) cropping.cancel(); off.forEach((f) => f()); window.removeEventListener('mouseup', onUp); window.removeEventListener('mousemove', onMove); },
  };
}
