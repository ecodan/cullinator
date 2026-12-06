// Crop and straighten, drawn over the viewer. While dragging, the browser only moves what it
// already has (CSS); the core draws the result once, when the crop is applied.
import { h } from '../../core/dom.js';
import { t } from '../../core/i18n.js';
import { keysFor } from '../../core/actions.js';

const ASPECTS = ['free', 'original', '1:1', '4:5', '3:2', '16:9'];
const MIN = 0.03;

/** The largest centred rectangle with the image's proportions inside it turned by `deg` (see edit.rs). */
export function maxUpright(w, h, deg) {
  const r = Math.abs(deg) * Math.PI / 180;
  const s = Math.min(1, w / (w * Math.cos(r) + h * Math.sin(r)), h / (w * Math.sin(r) + h * Math.cos(r)));
  return [w * s, h * s];
}

const hint = (id) => { const k = keysFor(id)[0]; return k ? ` (${k})` : ''; };

/**
 * Show crop mode in `host` for an image at `src` (rotated, not straightened or cropped).
 * `edit` is the photo's current edit. Returns { apply, cancel, el }.
 * onApply({ crop, angle, aspect }) and onCancel() are called once.
 */
export function startCrop(host, src, edit, onApply, onCancel) {
  let crop = edit.crop ? { ...edit.crop } : { left: 0, top: 0, right: 1, bottom: 1 };
  let angle = edit.angle || 0;
  let aspect = edit.aspect || 'free';
  let portrait = false;
  let done = false;

  const img = h('img', { class: 'cropimg', src, alt: '', draggable: false });
  const box = h('div', { class: 'cropbox' }, ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'].map((d) => h('div', { class: `crophandle ${d}`, dataset: { d } })));
  const stage = h('div', { class: 'cropstage' }, img, box);
  const angleValue = h('span', { class: 'editvalue' }, '');
  const angleInput = h('input', { type: 'range', min: '-45', max: '45', step: '0.1', value: String(angle), 'aria-label': t('crop.straighten'),
    oninput: (e) => { angle = Number(e.target.value); layout(); }, ondblclick: () => { angle = 0; angleInput.value = '0'; layout(); } });
  const aspectSelect = h('select', { 'aria-label': t('crop.aspect'), onchange: (e) => { aspect = e.target.value; fitAspect(); } },
    ASPECTS.map((a) => h('option', { value: a, selected: a === aspect }, t(`crop.aspect.${a}`))));
  const bar = h('div', { class: 'cropbar' },
    h('label', { class: 'row' }, t('crop.aspect'), aspectSelect),
    h('button', { class: 'btn', onclick: () => { portrait = !portrait; fitAspect(); } }, t('crop.swap')),
    h('label', { class: 'row' }, t('crop.straighten'), angleInput, angleValue),
    h('span', { class: 'grow' }),
    h('button', { class: 'btn', onclick: () => api.cancel() }, t('common.cancel') + hint('edit.crop_cancel')),
    h('button', { class: 'btn primary', onclick: () => api.apply() }, t('crop.apply') + hint('edit.crop_apply')));
  const el = h('div', { class: 'cropmode' }, stage, bar);
  host.append(el);

  // Displayed image size (W×H) and the straightened frame inside it (iw×ih), in CSS pixels.
  let W = 0, H = 0, iw = 0, ih = 0;

  function ratio() {
    if (aspect === 'free') return null;
    let r = aspect === 'original' ? W / H : (([a, b]) => a / b)(aspect.split(':').map(Number));
    if (aspect !== 'original' && aspect !== '1:1') r = portrait ? Math.min(r, 1 / r) : Math.max(r, 1 / r);
    else if (aspect === 'original' && portrait) r = 1 / r;
    return r;
  }

  function layout() {
    const room = stage.getBoundingClientRect();
    const nw = img.naturalWidth || 1, nh = img.naturalHeight || 1;
    const s = Math.min(room.width / nw, room.height / nh);
    W = nw * s; H = nh * s;
    Object.assign(img.style, { width: `${W}px`, height: `${H}px`, transform: `translate(-50%, -50%) rotate(${angle}deg)` });
    [iw, ih] = maxUpright(W, H, angle);
    const x0 = (room.width - iw) / 2, y0 = (room.height - ih) / 2;
    Object.assign(box.style, {
      left: `${x0 + crop.left * iw}px`, top: `${y0 + crop.top * ih}px`,
      width: `${(crop.right - crop.left) * iw}px`, height: `${(crop.bottom - crop.top) * ih}px`,
    });
    angleValue.textContent = t('crop.degrees', { value: angle.toFixed(1) });
  }

  /** Largest crop of the chosen proportions, centred where the crop is now. */
  function fitAspect() {
    const r = ratio();
    if (r) {
      const cx = (crop.left + crop.right) / 2, cy = (crop.top + crop.bottom) / 2;
      // In frame fractions: width fraction / height fraction = r * ih / iw.
      const k = r * ih / iw;
      let fw = 1, fh = 1 / k;
      if (fh > 1) { fh = 1; fw = k; }
      const l = Math.min(Math.max(cx - fw / 2, 0), 1 - fw), tp = Math.min(Math.max(cy - fh / 2, 0), 1 - fh);
      crop = { left: l, top: tp, right: l + fw, bottom: tp + fh };
    }
    layout();
  }

  // Dragging: a handle resizes, the box itself moves.
  let drag = null;
  box.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    e.stopPropagation();
    box.setPointerCapture(e.pointerId);
    drag = { d: e.target.dataset.d || 'move', x: e.clientX, y: e.clientY, start: { ...crop } };
  });
  box.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const dx = (e.clientX - drag.x) / iw, dy = (e.clientY - drag.y) / ih;
    const s = drag.start;
    let c = { ...s };
    if (drag.d === 'move') {
      const w = s.right - s.left, hh = s.bottom - s.top;
      c.left = Math.min(Math.max(s.left + dx, 0), 1 - w); c.top = Math.min(Math.max(s.top + dy, 0), 1 - hh);
      c.right = c.left + w; c.bottom = c.top + hh;
    } else {
      if (drag.d.includes('w')) c.left = Math.min(Math.max(s.left + dx, 0), s.right - MIN);
      if (drag.d.includes('e')) c.right = Math.max(Math.min(s.right + dx, 1), s.left + MIN);
      if (drag.d.includes('n')) c.top = Math.min(Math.max(s.top + dy, 0), s.bottom - MIN);
      if (drag.d.includes('s')) c.bottom = Math.max(Math.min(s.bottom + dy, 1), s.top + MIN);
      const r = ratio();
      if (r) c = keepRatio(c, r * ih / iw, drag.d);
    }
    crop = c;
    layout();
  });
  const end = () => { drag = null; };
  box.addEventListener('pointerup', end);
  box.addEventListener('pointercancel', end);

  /** Make width/height (as frame fractions) equal `k`, moving the edge the handle doesn't hold. */
  function keepRatio(c, k, d) {
    let w = c.right - c.left, hh = c.bottom - c.top;
    if (d === 'n' || d === 's') w = hh * k; else hh = w / k;
    // Shrink to fit inside the frame.
    const limitW = d.includes('w') ? c.right : d.includes('e') ? 1 - c.left : 1;
    const limitH = d.includes('n') ? c.bottom : d.includes('s') ? 1 - c.top : 1;
    const shrink = Math.min(1, limitW / w, limitH / hh);
    w *= shrink; hh *= shrink;
    const cx = (c.left + c.right) / 2, cy = (c.top + c.bottom) / 2;
    const left = d.includes('w') ? c.right - w : d.includes('e') ? c.left : Math.min(Math.max(cx - w / 2, 0), 1 - w);
    const top = d.includes('n') ? c.bottom - hh : d.includes('s') ? c.top : Math.min(Math.max(cy - hh / 2, 0), 1 - hh);
    return { left, top, right: left + w, bottom: top + hh };
  }

  const resize = new ResizeObserver(() => layout());
  resize.observe(stage);
  // Start the proportions the way the photo is turned.
  img.addEventListener('load', () => { if (!edit.aspect) portrait = img.naturalHeight > img.naturalWidth; layout(); });
  layout();

  const finish = () => { done = true; resize.disconnect(); el.remove(); };
  const api = {
    el,
    apply() {
      if (done) return;
      finish();
      const whole = crop.left <= 0.0005 && crop.top <= 0.0005 && crop.right >= 0.9995 && crop.bottom >= 0.9995;
      onApply({ crop: whole ? null : crop, angle, aspect: aspect === 'free' ? '' : aspect });
    },
    cancel() {
      if (done) return;
      finish();
      onCancel();
    },
  };
  return api;
}
