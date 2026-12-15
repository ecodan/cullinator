// The frame every module lives in: rail, top bar, left panel, main area, right panel with
// Details and Assistant tabs, and the status bar.
import { h, clear } from './dom.js';
import { t } from './i18n.js';
import { listModules, getModule, onRegistryChanged } from './registry.js';
import { registerAction, setContext, keysFor, runAction } from './actions.js';
import { icon } from './icons.js';
import { formatCombo } from './ui.js';
import { openMenu, isMenuOpen } from './popover.js';
import { state, on, emit, saveSettings, openFolder } from './store.js';
import { call, pickFolder } from './backend.js';
import { mountAssistant } from '../modules/assistant/panel.js';
import { openHelp } from './help.js';
import { flowOf, pinnedKey, pinnedDefault, libraryModeOf } from './flow.js';

const el = (id) => document.getElementById(id);
let activeId = null;
let cleanup = null;
let trayMounted = false;
// The Library drawer (modules with leftPanel 'library'). `open` lasts for the session; whether it
// is docked (pinned) is a saved setting per flow, read live from state.settings.
const lib = { open: false, badge: 0 };
let headSig = '';
const host = { left: null, main: null, details: null, status: null, toolbar: null, toolbarEnd: null, scope: null };

export function toast(message, kind = 'info') {
  const node = h('div', { class: `toast ${kind}`, role: kind === 'error' ? 'alert' : 'status' }, message);
  el('toasts').append(node);
  setTimeout(() => node.remove(), kind === 'error' ? 8000 : 3500);
}

function railButton(m) {
  const key = keysFor(`module.${m.id}`)[0];
  return h('button', {
    class: 'railbtn', type: 'button', 'data-module': m.id, 'aria-current': m.id === activeId ? 'page' : null, title: key ? `${t(m.label ?? m.title)} (${formatCombo(key)})` : t(m.label ?? m.title), onclick: () => showModule(m.id),
  }, icon(m.icon, { size: 19 }), h('span', null, t(m.label ?? m.title)));
}

function renderRail() {
  const rail = clear(el('rail'));
  rail.setAttribute('aria-label', t('rail.label'));
  const mods = listModules();
  const active = getModule(activeId);
  rail.append(...mods.filter((m) => m.align !== 'end').map(railButton), h('span', { class: 'sep' }));
  if (active && active.leftPanel === 'library') {
    const key = keysFor('library.toggle')[0];
    rail.append(h('button', {
      class: 'railbtn', type: 'button', 'data-library-toggle': '', 'aria-expanded': String(libraryMode() !== 'closed'),
      title: key ? `${t('rail.library')} (${formatCombo(key)})` : t('rail.library'), onclick: () => runAction('library.toggle'),
    }, icon('library', { size: 19 }), h('span', null, t('rail.library')),
    h('span', { class: 'railbadge', hidden: lib.badge === 0 }, String(lib.badge))));
  }
  rail.append(
    h('span', { class: 'spacer' }),
    h('button', {
      class: 'railbtn', type: 'button', 'data-tray-toggle': '', 'aria-pressed': String(trayOpen()), title: t('assistant.toggle_hint'), onclick: toggleTray,
    }, icon('sparkle', { size: 19 }), h('span', null, t('assistant.title'))),
    h('button', {
      class: 'railbtn', type: 'button', 'data-help-open': '', onclick: () => openHelp(),
      title: keysFor('help.open')[0] ? `${t('help.rail')} (${formatCombo(keysFor('help.open')[0])})` : t('help.rail'),
    }, icon('help', { size: 19 }), h('span', null, t('help.rail'))),
    ...mods.filter((m) => m.align === 'end').map(railButton),
  );
}

const lastSegments = (path, n) => path.split('/').filter(Boolean).slice(-n).join(' / ');

let closeShoot = null;

function renderShoot() {
  const root = state.status.open ? state.status.root : '';
  const shoot = clear(el('shoot'));
  shoot.title = root ? `${root}\n${t('shell.switch_shoot')}` : t('shell.switch_shoot');
  shoot.append(
    icon('folder', { size: 16 }),
    h('span', { class: 't' },
      h('b', null, root ? root.split('/').filter(Boolean).pop() : t('shell.no_folder')),
      root ? h('span', null, root) : null),
    icon('chevron', { size: 14 }),
  );
  shoot.onclick = () => {
    const recent = (state.settings.recent_folders || []).slice(0, 6).map((path) => ({ label: lastSegments(path, 2), title: path, run: () => openPath(path) }));
    const open = keysFor('shoot.open')[0];
    if (shoot.getAttribute('aria-expanded') === 'true' && closeShoot) { closeShoot(); closeShoot = null; return; }
    closeShoot = openMenu(shoot, [...recent, { label: t('shell.open_folder'), hint: open ? formatCombo(open) : undefined, run: chooseFolder }], { label: t('shell.switch_shoot') });
  };
}

function renderTopbar() {
  renderRail();
  renderShoot();
}

function renderRight() {
  const right = clear(el('right'));
  const mod = getModule(activeId);
  right.classList.toggle('hidden', !mod || !mod.usesRightPanel);
  right.classList.toggle('closed', state.settings.right_panel_open === false);
  const panel = h('div', { class: 'tabpanel insp' });
  right.append(panel);
  host.details = panel;
}

// The Assistant lives in a tray at the far right, in every module, and keeps its conversation
// while closed. It is mounted once.
const trayKey = 'cullinator.tray';
const trayOpen = () => { try { return localStorage.getItem(trayKey) === 'open'; } catch { return false; } };

function drawTray() {
  const tray = el('tray');
  const open = trayOpen();
  tray.classList.toggle('closed', !open);
  if (open && !trayMounted) {
    trayMounted = true;
    const body = h('div', { class: 'tabpanel' });
    tray.append(h('div', { class: 'traybar' }, h('h2', { class: 'grow' }, t('assistant.title')),
      h('button', { class: 'btn', onclick: toggleTray, 'aria-label': t('assistant.close') }, '×')), body);
    mountAssistant(body);
  }
  document.querySelectorAll('[data-tray-toggle]').forEach((b) => b.setAttribute('aria-pressed', String(open)));
}

export function toggleTray(force) {
  const open = force === true ? true : !trayOpen();
  try { localStorage.setItem(trayKey, open ? 'open' : 'closed'); } catch { /* not remembered */ }
  drawTray();
}

const libraryAvailable = () => { const m = getModule(activeId); return !!m && m.leftPanel === 'library'; };
const pinnedNow = () => pinnedDefault(state.settings, flowOf(state.settings));

export { libraryAvailable };
export function libraryMode() {
  return libraryAvailable() ? libraryModeOf({ open: lib.open, pinned: pinnedNow() }) : 'closed';
}

/** Open or close the drawer for this session, and/or pin it (saved for the current flow). */
export function setLibrary({ open, pinned } = {}) {
  if (typeof open === 'boolean') lib.open = open;
  if (typeof pinned === 'boolean') saveSettings({ [pinnedKey(flowOf(state.settings))]: pinned }).catch((e) => emit('error', e.message));
  else applyLibrary();
}

export function setLibraryBadge(n) {
  lib.badge = Math.max(0, Math.floor(Number(n)) || 0);
  const badge = document.querySelector('[data-library-toggle] .railbadge');
  if (badge) { badge.textContent = String(lib.badge); badge.hidden = lib.badge === 0; }
}

function applyLibrary() {
  const left = el('left');
  if (!left) return;
  const isLib = libraryAvailable();
  const mode = libraryMode();
  left.classList.toggle('library', isLib);
  left.classList.toggle('floating', mode === 'floating');
  left.classList.toggle('pinned', mode === 'pinned');
  left.classList.toggle('closed', isLib && mode === 'closed');
  const sig = `${isLib}|${mode}|${pinnedNow()}`;
  const btn0 = document.querySelector('[data-library-toggle]');
  if (btn0) btn0.setAttribute('aria-expanded', String(mode !== 'closed'));
  // Rebuilding the header would drop keyboard focus from the pin button, so only do it on a change.
  if (sig === headSig) return;
  headSig = sig;
  const head = el('left-head');
  const hadPinFocus = head.contains(document.activeElement) && document.activeElement.hasAttribute('aria-pressed');
  clear(head);
  head.hidden = !isLib;
  if (isLib) {
    const pinned = pinnedNow();
    head.append(...[
      h('h2', null, t('library.title')),
      h('button', {
        class: 'iconbtn', type: 'button', 'aria-pressed': String(pinned), title: t(pinned ? 'library.unpin' : 'library.pin'),
        'aria-label': t(pinned ? 'library.unpin' : 'library.pin'), onclick: () => setLibrary({ pinned: !pinned }),
      }, icon('pin', { size: 15 })),
      mode === 'floating' ? h('button', {
        class: 'iconbtn', type: 'button', title: t('library.close'), 'aria-label': t('library.close'), onclick: () => setLibrary({ open: false }),
      }, icon('x', { size: 15 })) : null,
    ].filter(Boolean));
    if (hadPinFocus) head.querySelector('[aria-pressed]').focus();
  }
}

function remount() {
  if (cleanup) { try { cleanup(); } catch (e) { console.error(e); } cleanup = null; }
  const mod = getModule(activeId);
  host.left = clear(el('left-body'));
  host.main = clear(el('main'));
  host.status = clear(el('status'));
  host.toolbar = clear(el('toolbar'));
  host.toolbarEnd = clear(el('toolbar-end'));
  host.scope = clear(el('scope'));
  if (!mod) return;
  try {
    cleanup = mod.mount(host) || null;
  } catch (e) {
    console.error(e);
    host.main.append(h('div', { class: 'page' }, h('div', { class: 'notice' }, t('shell.module_failed', { name: t(mod.title), error: e.message }))));
  }
}

export function showModule(id) {
  if (!getModule(id)) return;
  activeId = id;
  setContext({ module: id });
  lib.open = libraryAvailable() && pinnedNow();
  renderTopbar();
  applyLibrary();
  renderRight();
  remount();
}

export const activeModule = () => activeId;

// ---- folder choosing ----

async function browseDialog() {
  return new Promise((resolve) => {
    const pathInput = h('input', { type: 'text', 'aria-label': t('open.path'), style: { flex: '1' } });
    const list = h('div', { class: 'dirlist' });
    const error = h('div', { class: 'conflict' });
    const done = (value) => { dlg.close(); dlg.remove(); resolve(value); };
    async function load(path) {
      try {
        const res = await call('list_dir', { path });
        error.textContent = '';
        pathInput.value = res.path;
        clear(list);
        if (res.parent) list.append(h('button', { onclick: () => load(res.parent) }, t('open.up')));
        for (const d of res.dirs) list.append(h('button', { onclick: () => load(`${res.path.replace(/\/$/, '')}/${d}`) }, d));
        if (!res.dirs.length) list.append(h('div', { class: 'muted', style: { padding: '8px 10px' } }, t('open.no_subfolders')));
      } catch (e) {
        error.textContent = e.message;
      }
    }
    const dlg = h('dialog', { oncancel: () => done(null) },
      h('form', { method: 'dialog', class: 'section', onsubmit: (e) => { e.preventDefault(); done(pathInput.value.trim() || null); } },
        h('h2', {}, t('open.title')),
        h('div', { class: 'row' }, pathInput, h('button', { type: 'button', class: 'btn', onclick: () => load(pathInput.value.trim()) }, t('open.go'))),
        list, error,
        h('div', { class: 'row', style: { justifyContent: 'flex-end' } },
          h('button', { type: 'button', class: 'btn', onclick: () => done(null) }, t('common.cancel')),
          h('button', { type: 'submit', class: 'btn primary' }, t('open.open_this')))));
    document.body.append(dlg);
    dlg.showModal();
    load(state.status.open ? state.status.root : (state.settings.recent_folders || [])[0] || '');
  });
}

/** A folder path from the native picker, or the built-in browser when there is none. */
export async function pickPath() {
  const path = await pickFolder();
  return path === null ? browseDialog() : path;
}

export async function chooseFolder() {
  let path = await pickFolder();
  if (path === null) path = await browseDialog();
  if (path) await openPath(path);
}

export async function openPath(path) {
  try {
    await openFolder(path);
    showModule('cull');
  } catch (e) {
    toast(t('open.failed', { error: e.message }), 'error');
  }
}

// Drag a divider to resize the pane beside it (width remembered per pane; arrow keys work too).
function initGrips() {
  const limits = { left: [180, 520], right: [220, 640], tray: [280, 720] };
  const saved = (id) => { try { return Number(localStorage.getItem(`cullinator.width.${id}`)) || 0; } catch { return 0; } };
  document.querySelectorAll('.grip').forEach((grip) => {
    const id = grip.dataset.pane, pane = el(id), after = grip.dataset.side === 'after', [min, max] = limits[id];
    const setWidth = (w, keep) => {
      w = Math.max(min, Math.min(max, Math.round(w)));
      pane.style.width = `${w}px`;
      if (keep) { try { localStorage.setItem(`cullinator.width.${id}`, String(w)); } catch { /* not remembered */ } }
    };
    if (saved(id)) setWidth(saved(id), false);
    grip.tabIndex = 0;
    grip.setAttribute('aria-label', t('shell.resize'));
    const show = () => { grip.style.display = getComputedStyle(pane).display === 'none' ? 'none' : ''; };
    new ResizeObserver(show).observe(pane);
    show();
    grip.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      grip.setPointerCapture(e.pointerId);
      const x0 = e.clientX, w0 = pane.getBoundingClientRect().width;
      const move = (m) => setWidth(w0 + (after ? m.clientX - x0 : x0 - m.clientX), false);
      const up = () => { grip.removeEventListener('pointermove', move); grip.removeEventListener('pointerup', up); setWidth(pane.getBoundingClientRect().width, true); };
      grip.addEventListener('pointermove', move);
      grip.addEventListener('pointerup', up);
    });
    grip.addEventListener('keydown', (e) => {
      if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
      e.preventDefault();
      const dir = (e.key === 'ArrowRight' ? 1 : -1) * (after ? 1 : -1);
      setWidth(pane.getBoundingClientRect().width + dir * 20, true);
    });
  });
}

export function initShell() {
  initGrips();
  registerAction({ id: 'shoot.open', title: 'action.shoot.open', group: 'actions.group.general', keys: ['Meta+O'], run: chooseFolder });
  registerAction({ id: 'assistant.toggle', title: 'action.assistant.toggle', group: 'actions.group.general', keys: ['Meta+J'], run: toggleTray });
  registerAction({
    id: 'panel.toggle_right', title: 'action.panel.toggle_right', group: 'actions.group.general', keys: ['P'],
    run: () => saveSettings({ right_panel_open: state.settings.right_panel_open === false }),
  });
  listModules().forEach((m, i) => {
    if (m.align === 'end') return;
    registerAction({ id: `module.${m.id}`, title: m.title, group: 'actions.group.workflow', keys: [`Meta+${i + 1}`], run: () => showModule(m.id) });
  });
  registerAction({ id: 'module.settings', title: 'module.settings', group: 'actions.group.workflow', keys: ['Meta+,'], run: () => showModule('settings') });
  registerAction({
    id: 'library.toggle', title: 'action.library.toggle', group: 'actions.group.general', keys: ['B'], scope: 'global',
    when: libraryAvailable, run: () => setLibrary({ open: libraryMode() === 'closed' }),
  });
  // Mutually exclusive with menu.close (both are overlay actions on Escape): a menu open over the
  // floating drawer gets the first Escape.
  registerAction({
    id: 'library.close', title: 'action.library.close', group: 'actions.group.general', keys: ['Escape'], layer: 'overlay', scope: 'global', exclusiveWith: ['menu.close'],
    when: () => libraryMode() === 'floating' && !isMenuOpen(), run: () => setLibrary({ open: false }),
  });
  // A click on the photos dismisses a floating drawer.
  window.addEventListener('pointerdown', (e) => {
    if (libraryMode() === 'floating' && el('main').contains(e.target)) setLibrary({ open: false });
  }, true);
  on('status', renderTopbar);
  on('settings', () => { el('right').classList.toggle('closed', state.settings.right_panel_open === false); applyLibrary(); });
  on('error', (m) => toast(m, 'error'));
  on('warning', (list) => toast(list.join('\n'), 'error'));
  onRegistryChanged(renderTopbar);
  drawTray();
}
