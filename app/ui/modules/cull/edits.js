// Quick edits: the built-in editor in the right panel and its actions. Registered the same way
// a plugin's editor is. The core does the work (`edit_*` requests); this only sends changes.
import { h } from '../../core/dom.js';
import { t } from '../../core/i18n.js';
import { call } from '../../core/backend.js';
import { registerEditor } from '../../core/registry.js';
import { registerAction, runAction, keysFor } from '../../core/actions.js';
import { emit, targetIds, refreshItems } from '../../core/store.js';

const ALL_VIEWS = ['grid', 'single', 'compare', 'super'];

/** The tone sliders. Highlights only pull down (Core Image cannot brighten highlights). */
const SLIDERS = [
  { key: 'exposure', min: -4, max: 4, step: 0.05, show: (v) => t('edit.ev', { value: signed(v, 2) }) },
  { key: 'highlights', min: -100, max: 0, step: 1, show: (v) => signed(v, 0) },
  { key: 'shadows', min: -100, max: 100, step: 1, show: (v) => signed(v, 0) },
  { key: 'temperature', min: -3000, max: 3000, step: 50, show: (v, asShot) => (asShot ? t('edit.kelvin', { value: Math.round(asShot.temperature + v), change: signed(v, 0) }) : signed(v, 0)) },
  { key: 'tint', min: -150, max: 150, step: 1, show: (v) => signed(v, 0) },
];

function signed(v, digits) {
  const n = Number(v).toFixed(digits);
  return v > 0 ? `+${n}` : n;
}

const hint = (id) => { const k = keysFor(id)[0]; return k ? ` (${k})` : ''; };

let copied = null;

async function send(op, args) {
  try {
    const res = await call(op, args);
    if (res && res.warnings && res.warnings.length) emit('warning', res.warnings);
    await refreshItems();
    return res;
  } catch (e) {
    emit('error', e.message);
    return null;
  }
}

/** Save a change for these photos (one undo step). */
export function commit(ids, change) {
  if (!ids.length) return null;
  return send('edit_set', { ids, change, draft: false });
}

/**
 * Show a change without saving it, at most once per frame. `settle()` drops a draft not yet
 * sent and resolves once one already sent is answered, so a save never lands before a draft.
 */
function drafter(ids) {
  let pending = null;
  let queued = false;
  let inflight = Promise.resolve();
  const send = (change) => {
    pending = change;
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => {
      queued = false;
      if (!pending) return;
      const change = pending;
      pending = null;
      inflight = call('edit_set', { ids, change, draft: true }).catch((e) => emit('error', e.message));
    });
  };
  send.settle = () => { pending = null; return inflight; };
  return send;
}

function render(container, { ids }) {
  if (!ids.length) return;
  const many = ids.length > 1;
  const body = h('div', { class: 'edits' }, h('div', { class: 'muted' }, t('edit.loading')));
  container.append(body);
  call('edit_get', { id: ids[0] }).then((info) => {
    if (!body.isConnected) return;
    body.replaceChildren(...controls(ids, many, info));
  }).catch((e) => { if (body.isConnected) body.replaceChildren(h('div', { class: 'conflict' }, e.message)); });
}

function controls(ids, many, info) {
  const e = info.edit || {};
  const out = [];
  out.push(h('div', { class: 'row editrow' },
    h('button', { class: 'btn', title: t('action.edit.rotate_left') + hint('edit.rotate_left'), 'aria-label': t('action.edit.rotate_left'), onclick: () => commit(ids, { rotate_by: -1 }) }, t('edit.rotate_left')),
    h('button', { class: 'btn', title: t('action.edit.rotate_right') + hint('edit.rotate_right'), 'aria-label': t('action.edit.rotate_right'), onclick: () => commit(ids, { rotate_by: 1 }) }, t('edit.rotate_right')),
    many ? null : h('button', { class: 'btn', title: t('action.edit.crop') + hint('edit.crop'), onclick: () => runAction('edit.crop') }, t('edit.crop'))));
  if (!info.tone.ok) out.push(h('div', { class: 'notice' }, t('edit.tone_unavailable', { reason: info.tone.reason || '' })));
  if (many) out.push(h('div', { class: 'muted' }, t('edit.many', { count: ids.length })));
  for (const s of SLIDERS) {
    const start = many ? 0 : Number(e[s.key] || 0);
    const value = h('span', { class: 'editvalue' }, s.show(start, info.as_shot));
    const draft = drafter(ids);
    const key = (v) => (many ? { [`${s.key}_by`]: v } : { [s.key]: v });
    const input = h('input', {
      type: 'range', min: String(s.min), max: String(s.max), step: String(s.step), value: String(start),
      disabled: !info.tone.ok, 'aria-label': t(`edit.${s.key}`),
      oninput: (ev) => { const v = Number(ev.target.value); value.textContent = s.show(v, info.as_shot); draft(key(v)); },
      onchange: (ev) => {
        const v = Number(ev.target.value);
        draft.settle().then(() => commit(ids, key(v)));
        if (many) { ev.target.value = '0'; value.textContent = s.show(0, info.as_shot); }
      },
      ondblclick: () => commit(ids, { [s.key]: 0 }),
    });
    out.push(h('label', { class: 'editslider' }, h('span', { class: 'editlabel' }, t(`edit.${s.key}`)), value, input));
  }
  out.push(h('div', { class: 'row editrow' },
    h('button', { class: 'btn', title: t('action.edit.reset') + hint('edit.reset'), onclick: () => runAction('edit.reset') }, t('edit.reset')),
    h('button', { class: 'btn', title: t('action.edit.copy') + hint('edit.copy'), onclick: () => runAction('edit.copy') }, t('edit.copy')),
    h('button', { class: 'btn', title: t('action.edit.paste') + hint('edit.paste'), disabled: !copied, onclick: () => runAction('edit.paste') }, t('edit.paste'))));
  return out;
}

async function copyEdit() {
  const id = targetIds()[0];
  if (id == null) return;
  const { edit } = await call('edit_get', { id });
  const { crop, aspect, ...rest } = edit;
  copied = rest;
  emit('items');
}

/**
 * Register the editor and its actions. `startCrop` opens crop mode for the current photo;
 * `cropping` returns the open crop mode ({ apply, cancel }) or null.
 */
export function registerEdits(startCrop, cropping) {
  registerEditor({ id: 'core.quick', title: 'edit.title', render });
  const act = (id, keys, run, views = ALL_VIEWS) => registerAction({ id, title: `action.${id}`, group: 'actions.group.edit', scope: 'cull', keys, views, run });
  act('edit.rotate_left', ['['], () => commit(targetIds(), { rotate_by: -1 }));
  act('edit.rotate_right', [']'], () => commit(targetIds(), { rotate_by: 1 }));
  act('edit.crop', ['R'], () => startCrop(), ['single']);
  act('edit.reset', ['Shift+Backspace'], () => { const ids = targetIds(); if (ids.length) send('edit_reset', { ids }); });
  act('edit.copy', ['Shift+Meta+C'], copyEdit);
  act('edit.paste', ['Shift+Meta+V'], () => { if (copied) commit(targetIds(), copied); });
  act('edit.crop_apply', ['Enter'], () => cropping()?.apply(), ['crop']);
  act('edit.crop_cancel', ['Escape'], () => cropping()?.cancel(), ['crop']);
  act('edit.undo', ['Meta+Z'], () => send('edit_undo', {}));
  act('edit.redo', ['Shift+Meta+Z'], () => send('edit_redo', {}));
}

