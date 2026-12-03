// Every command in the app is a named action. Keys are a user-editable map from key to action;
// nothing else in the UI looks at a literal key. The CLI, Assistant and plugins use the same ids.
const actions = new Map();
let overrides = {};
let context = { module: null, view: null };
const listeners = new Set();

/**
 * registerAction({ id, title, group, keys: ['K'], scope: 'global' | <module id>, views?, when?, run })
 * `views` limits an action to some views of its module (e.g. ['grid']).
 * `title` and `group` are message keys or plain text (plugins may pass plain text).
 */
export function registerAction(action) {
  actions.set(action.id, { keys: [], scope: 'global', group: 'actions.group.general', ...action });
  listeners.forEach((fn) => fn());
}

export function listActions() { return [...actions.values()]; }
export function getAction(id) { return actions.get(id); }
export function onActionsChanged(fn) { listeners.add(fn); }

export function setOverrides(map) { overrides = map || {}; listeners.forEach((fn) => fn()); }
export function getOverrides() { return overrides; }
export function setContext(patch) { context = { ...context, ...patch }; }
export function getContext() { return context; }

/** The keys currently bound to an action (overrides win over defaults). */
export function keysFor(id) {
  const a = actions.get(id);
  if (!a) return [];
  return Array.isArray(overrides[id]) ? overrides[id] : a.keys;
}

/** Canonical name for a key press, e.g. "Shift+K", "Meta+O", "ArrowRight", "Space". */
export function comboFromEvent(e) {
  let key;
  if (/^Key[A-Z]$/.test(e.code)) key = e.code.slice(3);
  else if (/^Digit[0-9]$/.test(e.code)) key = e.code.slice(5);
  else if (/^Numpad[0-9]$/.test(e.code)) key = e.code.slice(6);
  else if (e.key === ' ') key = 'Space';
  else if (e.key.length === 1) key = e.key.toUpperCase();
  else key = e.key;
  if (['Shift', 'Control', 'Alt', 'Meta'].includes(key)) return null;
  const mods = [];
  if (e.ctrlKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Meta');
  return [...mods, key].join('+');
}

function inScope(a) {
  return a.scope === 'global' || a.scope === context.module;
}

/** Actions that would respond to this combo right now, most specific scope first. */
function candidates(combo) {
  return listActions()
    .filter((a) => inScope(a) && keysFor(a.id).includes(combo) && (!a.views || a.views.includes(context.view)) && (!a.when || a.when()))
    .sort((a, b) => (a.scope === 'global') - (b.scope === 'global'));
}

export function runAction(id, args) {
  const a = actions.get(id);
  if (!a) return false;
  a.run(args);
  return true;
}

function isTyping(target) {
  if (!target || !target.tagName) return false;
  const tag = target.tagName;
  if (target.isContentEditable || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  return tag === 'INPUT' && !['checkbox', 'radio', 'range', 'button'].includes(target.type);
}

let capture = null;
/** Settings uses this to grab the next key press for rebinding. Pass null to stop. */
export function captureNextKey(fn) { capture = fn; }

export function installKeyHandler() {
  window.addEventListener('keydown', (e) => {
    const combo = comboFromEvent(e);
    if (!combo) return;
    if (capture) {
      e.preventDefault();
      e.stopPropagation();
      const fn = capture;
      capture = null;
      fn(combo);
      return;
    }
    if (document.querySelector('dialog[open]')) return;
    if (isTyping(e.target) && combo !== 'Escape') return;
    const hit = candidates(combo)[0];
    if (!hit) return;
    e.preventDefault();
    hit.run();
  }, true);
}

/**
 * Keys bound to more than one action that can be active at the same time: overlapping scope
 * (same module, or one of them global) and overlapping views.
 * Returns Map(actionId -> [other action ids sharing a key]).
 */
export function findConflicts() {
  const byCombo = new Map();
  for (const a of listActions()) {
    for (const k of keysFor(a.id)) {
      if (!byCombo.has(k)) byCombo.set(k, []);
      byCombo.get(k).push(a);
    }
  }
  const scopesOverlap = (a, b) => a.scope === b.scope || a.scope === 'global' || b.scope === 'global';
  const viewsOverlap = (a, b) => !a.views || !b.views || a.views.some((v) => b.views.includes(v));
  const out = new Map();
  for (const list of byCombo.values()) {
    for (const a of list) {
      const clash = list.filter((b) => b !== a && scopesOverlap(a, b) && viewsOverlap(a, b));
      if (clash.length) out.set(a.id, clash.map((b) => b.id));
    }
  }
  return out;
}
