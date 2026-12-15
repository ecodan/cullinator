// Every command in the app is a named action. Keys are a user-editable map from key to action;
// nothing else in the UI looks at a literal key. The CLI, Assistant and plugins use the same ids.
const actions = new Map();
let overrides = {};
let context = { module: null, view: null };
const listeners = new Set();

/**
 * registerAction({ id, title, group, keys: ['K'], scope: 'global' | <module id>, views?, when?, run })
 * `views` limits an action to some views of its module (e.g. ['grid']).
 * `layer: 'overlay'` marks something floating above the screen (a drawer, a menu): while its
 * `when()` passes it beats module and global actions on the same key (e.g. Escape), and sharing
 * a key with a non-overlay action is not reported as a conflict.
 * `exclusiveWith: [ids]` declares that this action can never be active at the same time as those,
 * so a shared key is not a conflict; the actions' when() must guarantee it.
 * `title` and `group` are message keys or plain text (plugins may pass plain text).
 */
export function registerAction(action) {
  actions.set(action.id, { keys: [], scope: 'global', group: 'actions.group.general', ...action });
  listeners.forEach((fn) => fn());
}

export function listActions() { return [...actions.values()]; }
export function getAction(id) { return actions.get(id); }
export function onActionsChanged(fn) { listeners.add(fn); return () => listeners.delete(fn); }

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

// While any gate returns true (a tour pop-up is up), only overlay actions respond: keys must not
// reach the photos underneath.
const modalGates = new Set();
/** setModal(() => open) makes the keymap overlay-only while it returns true; returns its remover. */
export function setModal(fn) { modalGates.add(fn); return () => modalGates.delete(fn); }
const isModal = () => [...modalGates].some((fn) => fn());

/** Actions that would respond to this combo right now: overlays, then module scope, then global. */
function candidates(combo) {
  const modal = isModal();
  return listActions()
    .filter((a) => (!modal || a.layer === 'overlay') && inScope(a) && keysFor(a.id).includes(combo) && (!a.views || a.views.includes(context.view)) && (!a.when || a.when()))
    .sort((a, b) => (b.layer === 'overlay') - (a.layer === 'overlay') || (a.scope === 'global') - (b.scope === 'global'));
}

/** The action that would run for this combo right now, if any. */
export function actionFor(combo) {
  return candidates(combo)[0];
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

/**
 * Enter and Space on a focused button, link or menu item press that control. A plain action
 * bound to them (Cull's "open photo") must not steal the key; an overlay action (a menu's
 * "activate") may, because it exists to handle exactly that.
 */
export function leavesKeyToControl(combo, target, hit) {
  if (combo !== 'Enter' && combo !== 'Space') return false;
  if (!target || !target.tagName || hit?.layer === 'overlay') return false;
  const role = target.getAttribute ? target.getAttribute('role') : null;
  return ['BUTTON', 'A', 'SUMMARY'].includes(target.tagName) || role === 'button' || role === 'menuitem';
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
    const hit = actionFor(combo);
    if (!hit || leavesKeyToControl(combo, e.target, hit)) return;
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
  const exclusive = (a, b) => (a.exclusiveWith || []).includes(b.id) || (b.exclusiveWith || []).includes(a.id);
  const out = new Map();
  for (const list of byCombo.values()) {
    for (const a of list) {
      const clash = list.filter((b) => b !== a && (a.layer === 'overlay') === (b.layer === 'overlay') && !exclusive(a, b) && scopesOverlap(a, b) && viewsOverlap(a, b));
      if (clash.length) out.set(a.id, clash.map((b) => b.id));
    }
  }
  return out;
}
