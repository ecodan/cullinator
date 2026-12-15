// The Cull step: registers the module and all of its actions.
import { h, clear } from '../../core/dom.js';
import { t, formatNumber } from '../../core/i18n.js';
import { registerModule } from '../../core/registry.js';
import { registerAction, setContext, keysFor, onActionsChanged } from '../../core/actions.js';
import { icon } from '../../core/icons.js';
import { formatCombo, keycap, helpButton } from '../../core/ui.js';
import { statusHints, pickKey } from './status.js';
import { openMenu } from '../../core/popover.js';
import { flowOf, startView, escapeTarget, pinnedDefault } from '../../core/flow.js';
import {
  state, on, emit, setCursor, setView, setFilter, saveSettings, mark, score, selectAll, rescan, compareIds, applyMark, cursorId, toggleHidden,
} from '../../core/store.js';
import { chooseFolder, openPath, setLibrary, setLibraryBadge, showModule } from '../../core/shell.js';
import { createGrid } from './grid.js';
import { createViewer } from './viewer.js';
import { createFilmstrip } from './filmstrip.js';
import { renderLeft, renderDetails } from './panels.js';
import { createScope } from './scope.js';
import { maybeCullHint } from '../../core/tour.js';
import { registerEdits } from './edits.js';

let grid = null;
let viewer = null;
let strip = null;

const VIEWER = ['single', 'compare', 'super'];

function registerActions() {
  const act = (id, keys, run, extra = {}) => registerAction({ id, title: `action.${id}`, scope: 'cull', keys, run, ...extra });
  const nav = { group: 'actions.group.navigate' };
  const step = (delta) => () => (state.view === 'grid' ? setCursor(state.cursor + delta) : viewer && viewer.step(delta));
  act('nav.next', ['ArrowRight'], step(1), nav);
  act('nav.prev', ['ArrowLeft'], step(-1), nav);
  act('nav.down', ['ArrowDown'], () => setCursor(state.cursor + (grid ? grid.columns() : 1)), { ...nav, views: ['grid'] });
  act('nav.up', ['ArrowUp'], () => setCursor(state.cursor - (grid ? grid.columns() : 1)), { ...nav, views: ['grid'] });
  act('nav.page_down', ['PageDown'], () => setCursor(state.cursor + (grid ? grid.columns() * grid.rowsPerPage() : 10)), { ...nav, views: ['grid'] });
  act('nav.page_up', ['PageUp'], () => setCursor(state.cursor - (grid ? grid.columns() * grid.rowsPerPage() : 10)), { ...nav, views: ['grid'] });
  act('nav.first', ['Home'], () => setCursor(0), nav);
  act('nav.last', ['End'], () => setCursor(state.order.length - 1), nav);

  const view = { group: 'actions.group.view' };
  // Not in crop mode, where Enter applies the crop.
  act('view.open', ['Enter', 'Space'], () => setView(state.view === 'grid' ? 'single' : 'grid'), { ...view, views: ['grid', ...VIEWER] });
  act('view.grid', ['G'], () => setView('grid'), { ...view, views: VIEWER });
  // Escape steps back; in the darkroom flow that is Compare or Superimpose to Single, then the grid.
  act('view.back', ['Escape'], () => setView(escapeTarget(flowOf(state.settings), state.view)), { ...view, views: VIEWER });
  act('view.compare', ['C'], () => setView(state.view === 'compare' ? 'grid' : 'compare'), view);
  act('view.superimpose', ['O'], () => setView(state.view === 'super' ? 'grid' : 'super'), view);
  act('super.flip', ['X'], () => viewer && viewer.flipSuper(), { ...view, views: ['super'] });
  act('zoom.in', ['=', '+'], () => viewer && viewer.zoomIn(), { ...view, views: VIEWER });
  act('zoom.out', ['-'], () => viewer && viewer.zoomOut(), { ...view, views: VIEWER });
  act('motion.play', ['L'], () => viewer && viewer.playMotion(), { ...view, views: ['single', 'compare'] });
  act('zoom.actual', ['Z'], () => viewer && (viewer.zoom() === 1 ? viewer.zoomActual() : viewer.resetZoom()), { ...view, views: VIEWER });

  const marks = { group: 'actions.group.mark' };
  act('mark.keep', ['A'], () => mark('keep'), marks);
  act('mark.dump', ['D'], () => mark('dump'), marks);
  act('mark.skip', ['S'], () => mark('skip'), marks);
  act('mark.clear', ['U'], () => mark('none'), marks);
  act('mark.hide', ['H'], () => toggleHidden(), marks);
  for (const n of [1, 2, 3, 4, 5]) act(`score.${n}`, [String(n)], () => score(n), marks);
  act('score.clear', ['0'], () => score(0), marks);
  act('compare.switch', ['F'], () => viewer && viewer.switchPane(), { ...view, views: ['compare', 'super'] });
  act('compare.keep_focused', ['Shift+Enter'], keepFocused, { ...marks, views: ['compare', 'super'] });

  const filter = { group: 'actions.group.filter' };
  act('select.all', ['Meta+A'], selectAll, { ...filter, views: ['grid'] });
  // Shift plus a mark's key ticks or unticks that mark in the Show list.
  const toggleMark = (m) => () => setFilter({ marks: state.filter.marks.includes(m) ? state.filter.marks.filter((v) => v !== m) : [...state.filter.marks, m] });
  act('filter.all', ['Shift+E'], () => setFilter({ marks: [] }), filter);
  for (const [m, key] of [['unmarked', 'Shift+U'], ['keep', 'Shift+A'], ['dump', 'Shift+D'], ['skip', 'Shift+S']]) {
    act(`filter.${m}`, [key], toggleMark(m), filter);
  }
  act('filter.hidden', ['Shift+H'], () => setFilter({ hidden: state.filter.hidden === 'leave_out' ? 'include' : 'leave_out' }), filter);
  act('shoot.rescan', ['Meta+R'], () => rescan(), { group: 'actions.group.general' });
}

/** In a comparison: keep the focused photo and dump the others shown. */
async function keepFocused() {
  const ids = compareIds();
  if (ids.length < 2) return;
  const winner = ids[Math.min(state.focusPane, ids.length - 1)];
  await applyMark(ids.filter((id) => id !== winner), { mark: 'dump' });
  await applyMark([winner], { mark: 'keep' });
}

function emptyState() {
  const recent = (state.settings.recent_folders || []).slice(0, 6);
  return h('div', { class: 'empty' },
    h('h1', {}, t('cull.empty.title')),
    h('p', { class: 'muted' }, t('cull.empty.body')),
    h('div', { 'data-tour': 'start', style: { display: 'flex', gap: '10px', justifyContent: 'center' } },
      h('button', { class: 'btn primary big', onclick: chooseFolder }, t('shell.open_folder')),
      h('button', { class: 'btn big', onclick: () => showModule('import') }, t('cull.empty.import'))),
    recent.length ? h('div', { class: 'section', style: { width: '100%' } }, h('h2', {}, t('cull.empty.recent')),
      h('div', { class: 'recent' }, recent.map((p) => h('button', { title: p, onclick: () => openPath(p) }, p)))) : null);
}

function mount(host) {
  const stage = h('div', { style: { flex: '1', display: 'flex', flexDirection: 'column', minHeight: '0' } });
  grid = createGrid();
  viewer = createViewer();
  strip = createFilmstrip();
  const hint = (id) => { const k = keysFor(id)[0]; return k ? ` (${k})` : ''; };
  // The label shows the first key that is not Escape (pickKey), which reads better in a tooltip.
  const keyLabel = (id) => { const keys = keysFor(id); const k = pickKey(keys); return k ? ` (${formatCombo(k)})` : ''; };

  function drawToolbar() {
    clear(host.toolbar);
    clear(host.toolbarEnd);
    if (!state.status.open) { host.toolbarEnd.append(helpButton('cull')); return; }
    const viewBtn = (v, label, action, ic) => h('button', {
      class: 'btn', type: 'button', 'aria-pressed': String(state.view === v), title: t(label) + keyLabel(action), onclick: () => setView(v),
    }, icon(ic, { size: 15 }), h('span', { class: 'label' }, t(label)));
    host.toolbar.append(h('div', { class: 'seg', role: 'group', 'data-tour': 'views', 'aria-label': t('cull.layout') },
      viewBtn('grid', 'cull.view.grid', 'view.grid', 'grid'), viewBtn('single', 'cull.view.single', 'view.open', 'single'),
      viewBtn('compare', 'cull.view.compare', 'view.compare', 'compare'), viewBtn('super', 'cull.view.super', 'view.superimpose', 'super')));
    if (state.view === 'grid' && state.selected.size > 1) host.toolbarEnd.append(h('span', { class: 'muted' }, t('cull.selected', { count: state.selected.size })));
    host.toolbarEnd.append(h('button', { class: 'btn', onclick: () => rescan(), title: t('cull.rescan.help') + hint('shoot.rescan') }, t('cull.rescan')));
    const flow = flowOf(state.settings);
    const flowBtn = h('button', {
      class: 'btn flowbtn', type: 'button', 'data-tour': 'flow', 'aria-haspopup': 'menu', title: t('cull.flow'), 'aria-label': `${t('cull.flow')}: ${t(`flow.${flow}`)}`,
      onclick: () => openMenu(flowBtn, ['grid', 'darkroom'].map((f) => ({ label: t(`flow.${f}`), checked: f === flow, run: () => chooseFlow(f) })), { label: t('cull.flow') }),
    }, icon(flow === 'darkroom' ? 'film' : 'grid', { size: 15 }), h('span', { class: 'label' }, t(`flow.${flow}`)), icon('chevron', { size: 12 }));
    host.toolbarEnd.append(flowBtn, helpButton({ compare: 'compare', super: 'superimpose' }[state.view] || 'cull'));
  }

  async function chooseFlow(flow) {
    if (flow === flowOf(state.settings)) return;
    try { await saveSettings({ cull_flow: flow }); } catch (e) { emit('error', e.message); return; }
    setLibrary({ open: pinnedDefault(state.settings, flow) });
    if (startView(flow) === 'single' && state.view === 'grid' && state.order.length) setView('single');
  }

  const scope = createScope(host.scope, { grid: () => grid, viewer: () => viewer, keepFocused });

  function drawStage() {
    clear(stage);
    setContext({ view: state.view });
    if (!state.status.open) { stage.append(emptyState()); return; }
    if (state.view === 'grid') {
      stage.append(grid.el);
      grid.render();
      grid.el.focus({ preventScroll: true });
    } else {
      stage.append(viewer.el, strip.el);
      viewer.render();
      strip.render();
    }
  }

  // Settings renders on show, so the keyboard card exists by the next frame.
  function openShortcuts() {
    showModule('settings');
    requestAnimationFrame(() => document.getElementById('settings-keyboard')?.scrollIntoView({ block: 'start' }));
  }

  function drawStatus() {
    clear(host.status);
    if (!state.status.open) { host.status.append(h('span', {}, t('status.no_folder'))); return; }
    const c = state.counts;
    const p = state.progress;
    host.status.append(...[
      h('span', {}, t('status.counts', { keep: formatNumber(c.keep), dump: formatNumber(c.dump), skip: formatNumber(c.skip), unmarked: formatNumber(c.unmarked) })),
      h('span', {}, p.done < p.total ? t('status.thumbs', { done: formatNumber(p.done), total: formatNumber(p.total) }) : t('status.photos', { count: p.total })),
      p.pending ? h('span', { class: 'conflict' }, t('status.pending', { count: p.pending })) : null,
      h('span', { class: 'grow' }),
      h('span', { class: 'keyhints' }, statusHints(state.view, keysFor).map((x) => h('span', { class: 'keyhint' }, keycap(x.key), t(x.label)))),
      h('button', { class: 'btn quiet', type: 'button', title: t('status.shortcuts.help'), onclick: openShortcuts }, t('status.shortcuts')),
    ].filter(Boolean));
  }

  host.main.append(stage);
  const stopLeft = renderLeft(host.left);
  const stopDetails = renderDetails(host.details);
  drawToolbar(); scope.draw(); drawStage(); drawStatus();
  const off = [
    on('view', () => { drawToolbar(); scope.draw(); drawStage(); drawStatus(); }),
    on('opened', () => {
      drawToolbar(); scope.draw(); drawStage(); drawStatus(); maybeCullHint();
    }),
    on('settings', drawToolbar),
    on('order', () => { drawToolbar(); scope.draw(); drawStatus(); maybeCullHint(); }),
    on('items', scope.draw),
    on('cursor', () => { drawToolbar(); if (state.view === 'compare' || state.view === 'super') scope.draw(); }),
    on('super', () => { drawToolbar(); scope.draw(); }),
    on('progress', drawStatus),
    onActionsChanged(drawStatus),
  ];
  return () => {
    off.forEach((f) => f());
    stopLeft(); stopDetails(); scope.destroy(); setLibraryBadge(0);
    grid.destroy(); viewer.destroy(); strip.destroy();
    grid = null; viewer = null; strip = null;
  };
}

export function registerCull() {
  registerModule({ id: 'cull', title: 'module.cull', label: 'rail.cull', icon: 'image', order: 20, usesRightPanel: true, leftPanel: 'library', mount });
  registerActions();
  registerEdits(() => viewer && viewer.startCrop(), () => (viewer ? viewer.cropping() : null));
}

/** Context handed to automations (built-in or from plugins). */
export function automationContext() {
  const ids = state.view === 'grid' && state.selected.size > 0 ? [...state.selected] : (cursorId() != null ? [cursorId()] : []);
  return { ids, items: ids.map((id) => state.items.get(id)).filter(Boolean), all: [...state.items.values()], order: [...state.order] };
}
