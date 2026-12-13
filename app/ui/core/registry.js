// Extension points. The built-in screens register here exactly as a plugin would.
import { registerAction } from './actions.js';

const modules = new Map();
const editors = new Map();
const automations = new Map();
const listeners = new Set();
const changed = () => listeners.forEach((fn) => fn());

export function onRegistryChanged(fn) { listeners.add(fn); return () => listeners.delete(fn); }

/**
 * A top-level workflow step.
 * registerModule({ id, title, order, align?: 'end', usesRightPanel?: bool,
 *                  icon?: string, label?: string, leftPanel?: 'sidebar' | 'library',
 *                  mount(host) -> optional cleanup function })
 * `icon` is a name from core/icons.js shown on the rail (default 'more').
 * `label` is the (shorter) rail label, a message key or text; it falls back to `title`.
 * `leftPanel` is 'sidebar' (default: the module fills a pinned `host.left`) or 'library' (the
 * module uses the floating Library; the rail then shows a Library button).
 * host = { left, main, details } (elements to fill) plus { status } for the status bar and the
 * top bar slots { toolbar, toolbarEnd, scope }, all emptied each time the module is mounted.
 */
export function registerModule(mod) {
  modules.set(mod.id, { order: 50, usesRightPanel: false, icon: 'more', leftPanel: 'sidebar', ...mod });
  changed();
}
export function listModules() { return [...modules.values()].sort((a, b) => a.order - b.order); }
export function getModule(id) { return modules.get(id); }

/**
 * A tool shown in the right panel's edit section and on the detail view.
 * registerEditor({ id, title, render(container, ctx) })  ctx = { ids, items }
 */
export function registerEditor(editor) { editors.set(editor.id, editor); changed(); }
export function listEditors() { return [...editors.values()]; }

/**
 * A named command over the current selection or shoot. It also becomes an action, so it can be
 * bound to a key and called by the CLI or Assistant.
 * registerAutomation({ id, title, keys?, run(ctx) })  ctx = { ids, items, call, refresh }
 */
export function registerAutomation(auto, makeContext) {
  automations.set(auto.id, auto);
  registerAction({
    id: `automation.${auto.id}`,
    title: auto.title,
    group: 'actions.group.automations',
    keys: auto.keys || [],
    scope: 'cull',
    run: () => auto.run(makeContext()),
  });
  changed();
}
export function listAutomations() { return [...automations.values()]; }
