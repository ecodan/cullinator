// Startup: settings, language, theme, built-in modules, plugins, then the Cull screen.
import { call, onEvent, pluginUrl, log, openUrl } from './core/backend.js';
import { loadLocale, setDateStyle, t } from './core/i18n.js';
import { applyAppearance } from './core/theme.js';
import { installKeyHandler, setOverrides, registerAction } from './core/actions.js';
import { registerModule, registerEditor, registerAutomation, listModules } from './core/registry.js';
import { flowOf, openingView } from './core/flow.js';
import { state, on, loadSettings, refreshStatus, refreshItems, handleCoreEvent, applyMark, setFilter, saveSettings } from './core/store.js';
import { initShell, showModule, toast, activeModule, libraryMode, setLibrary } from './core/shell.js';
import { configureHelp } from './core/help.js';
import { configureTour, startTourIfNew, maybeCullHint } from './core/tour.js';
import { h } from './core/dom.js';
import { registerImport } from './modules/import/index.js';
import { registerCull, automationContext } from './modules/cull/index.js';
import { registerOrganize } from './modules/organize/index.js';
import { registerSettings } from './modules/settings/index.js';

/** What a plugin's `activate(api)` receives. Built-in modules use the same registry calls. */
function pluginApi(id) {
  return {
    id,
    registerModule,
    registerAction,
    registerEditor,
    registerAutomation: (auto) => registerAutomation(auto, () => ({ ...automationContext(), ...helpers })),
    ...helpers,
  };
}
const helpers = {
  /** Send a request to the core (same API as the CLI). */
  call,
  /** Mark photos: setMark(ids, 'keep' | 'dump' | 'skip' | 'none'); setScore(ids, 0..5). */
  setMark: (ids, mark) => applyMark(ids, { mark }),
  setScore: (ids, score) => applyMark(ids, { score }),
  setFilter,
  refresh: refreshItems,
  /** Read-only view of the open shoot: state.items (Map), state.order, state.selected... */
  state,
  on,
  toast,
  h,
  t,
};

async function loadPlugins() {
  let plugins = [];
  try { plugins = (await call('list_plugins')).plugins.filter((p) => p.enabled); } catch { return; }
  for (const p of plugins) {
    try {
      // Fetched and imported from a blob so it works the same in the app and over HTTP.
      const source = await (await fetch(pluginUrl(p.id, p.main))).text();
      const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }));
      const mod = await import(url);
      URL.revokeObjectURL(url);
      if (typeof mod.activate !== 'function') throw new Error('no activate(api) export');
      await mod.activate(pluginApi(p.id));
    } catch (e) {
      console.error(`plugin ${p.id}`, e);
      log(`plugin ${p.id} failed: ${e.message}`);
      toast(t('plugins.failed', { name: p.name, error: e.message }), 'error');
    }
  }
}

function applySettings() {
  applyAppearance(state.settings);
  setOverrides(state.settings.keymap || {});
  setDateStyle(state.settings.date_format);
}

async function start() {
  await loadSettings();
  await loadLocale(state.settings.language);
  applySettings();
  on('settings', applySettings);
  registerImport();
  registerCull();
  registerOrganize();
  registerSettings();
  initShell();
  installKeyHandler();
  await loadPlugins();
  onEvent(handleCoreEvent);
  await refreshStatus();
  if (state.status.open) {
    await refreshItems();
    state.view = openingView(flowOf(state.settings), state.order.length > 0);
  }
  showModule('cull');
  configureHelp({ closeDrawer: () => { if (libraryMode() === 'floating') setLibrary({ open: false }); }, call, openUrl, toast, context: () => ({ module: activeModule(), view: state.view }) });
  configureTour({
    showModule, activeModule, toast, save: saveSettings, settings: () => state.settings,
    folderOpen: () => !!state.status.open, photosShown: () => state.order.length > 0,
  });
  startTourIfNew();
  maybeCullHint();
  log(`ready: ${state.items.size} photos, modules: ${listModules().map((m) => m.id).join(', ')}`);
}

start().catch((e) => {
  console.error(e);
  log(`could not start: ${e.message}`);
  document.getElementById('main').append(h('div', { class: 'page' }, h('div', { class: 'notice' }, `Cullinator could not start: ${e.message}`)));
});
