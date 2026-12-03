// Extension points. The built-in screens register here exactly as a plugin would.
import { registerAction } from './actions.js';

const modules = new Map();
const editors = new Map();
const automations = new Map();
const listeners = new Set();
const changed = () => listeners.forEach((fn) => fn());

export function onRegistryChanged(fn) { listeners.add(fn); }

/**
 * A top-level workflow step.
 * registerModule({ id, title, order, align?: 'end', usesRightPanel?: bool,
 *                  mount(host) -> optional cleanup function })
 * host = { left, main, details } (elements to fill) plus { status } for the status bar.
 */
export function registerModule(mod) {
  modules.set(mod.id, { order: 50, usesRightPanel: false, ...mod });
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
