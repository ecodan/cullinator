// The frame every module lives in: workflow bar, left panel, main area, right panel with
// Details and Assistant tabs, and the status bar.
import { h, clear } from './dom.js';
import { t } from './i18n.js';
import { listModules, getModule, onRegistryChanged } from './registry.js';
import { registerAction, setContext } from './actions.js';
import { state, on, saveSettings, openFolder } from './store.js';
import { call, pickFolder } from './backend.js';
import { mountAssistant } from '../modules/assistant/panel.js';

const el = (id) => document.getElementById(id);
let activeId = null;
let cleanup = null;
let trayMounted = false;
const host = { left: null, main: null, details: null, status: null };

export function toast(message, kind = 'info') {
  const node = h('div', { class: `toast ${kind}`, role: kind === 'error' ? 'alert' : 'status' }, message);
  el('toasts').append(node);
  setTimeout(() => node.remove(), kind === 'error' ? 8000 : 3500);
}

function renderTopbar() {
  const bar = clear(el('topbar'));
  const nav = h('nav', { 'aria-label': t('shell.workflow') });
  let spaced = false;
  for (const m of listModules()) {
    if (m.align === 'end' && !spaced) { nav.append(h('span', { class: 'spacer' })); spaced = true; }
    nav.append(h('button', {
      class: 'navbtn', 'aria-current': m.id === activeId ? 'page' : null, onclick: () => showModule(m.id),
    }, t(m.title)));
  }
  const label = state.status.open ? state.status.root.split('/').filter(Boolean).slice(-2).join(' / ') : '';
  bar.append(
    h('div', { class: 'brand' }, t('app.name')),
    nav,
    h('div', { class: 'shoot', title: state.status.root || '' }, label),
    h('button', { class: 'btn', onclick: chooseFolder }, t('shell.open_folder')),
    h('button', { class: 'btn', 'data-tray-toggle': '', 'aria-pressed': String(trayOpen()), onclick: toggleTray, title: t('assistant.toggle_hint') }, t('assistant.title')),
  );
}

function renderRight() {
  const right = clear(el('right'));
  const mod = getModule(activeId);
  right.classList.toggle('hidden', !mod || !mod.usesRightPanel);
  right.classList.toggle('closed', state.settings.right_panel_open === false);
  right.append(h('div', { class: 'tabs' }, h('h2', { class: 'grow' }, t('shell.tab.details'))));
  const panel = h('div', { class: 'tabpanel' });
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

function remount() {
  if (cleanup) { try { cleanup(); } catch (e) { console.error(e); } cleanup = null; }
  const mod = getModule(activeId);
  host.left = clear(el('left'));
  host.main = clear(el('main'));
  host.status = clear(el('status'));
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
  renderTopbar();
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
  on('status', renderTopbar);
  on('settings', () => el('right').classList.toggle('closed', state.settings.right_panel_open === false));
  on('error', (m) => toast(m, 'error'));
  on('warning', (list) => toast(list.join('\n'), 'error'));
  onRegistryChanged(renderTopbar);
  drawTray();
}
