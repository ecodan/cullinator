// The Cull step: registers the module and all of its actions.
import { h, clear } from '../../core/dom.js';
import { t, formatNumber } from '../../core/i18n.js';
import { registerModule } from '../../core/registry.js';
import { registerAction, setContext, keysFor } from '../../core/actions.js';
import {
  state, on, setCursor, setView, setSort, setFilter, mark, score, selectAll, rescan, saveSettings, compareIds, applyMark, cursorId, toggleHidden,
} from '../../core/store.js';
import { chooseFolder, openPath } from '../../core/shell.js';
import { createGrid } from './grid.js';
import { createViewer } from './viewer.js';
import { createFilmstrip } from './filmstrip.js';
import { renderLeft, renderDetails } from './panels.js';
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
  act('view.grid', ['Escape', 'G'], () => setView('grid'), { ...view, views: VIEWER });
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
    h('button', { class: 'btn primary big', onclick: chooseFolder }, t('shell.open_folder')),
    recent.length ? h('div', { class: 'section', style: { width: '100%' } }, h('h2', {}, t('cull.empty.recent')),
      h('div', { class: 'recent' }, recent.map((p) => h('button', { title: p, onclick: () => openPath(p) }, p)))) : null);
}

function mount(host) {
  const toolbar = h('div', { class: 'toolbar', role: 'toolbar', 'aria-label': t('cull.toolbar') });
  const stage = h('div', { style: { flex: '1', display: 'flex', flexDirection: 'column', minHeight: '0' } });
  grid = createGrid();
  viewer = createViewer();
  strip = createFilmstrip();
  const hint = (id) => { const k = keysFor(id)[0]; return k ? ` (${k})` : ''; };
  const key = (id) => keysFor(id)[0] || '';

  function drawToolbar() {
    clear(toolbar);
    if (!state.status.open) return;
    const viewBtn = (v, label, action) => h('button', { class: 'btn', 'aria-pressed': String(state.view === v), title: t(label) + hint(action), onclick: () => setView(v) }, t(label));
    toolbar.append(h('div', { class: 'seg', role: 'group', 'aria-label': t('cull.layout') },
      viewBtn('grid', 'cull.view.grid', 'view.grid'), viewBtn('single', 'cull.view.single', 'view.open'),
      viewBtn('compare', 'cull.view.compare', 'view.compare'), viewBtn('super', 'cull.view.super', 'view.superimpose')));
    if (state.view === 'grid') {
      toolbar.append(
        h('label', { class: 'row' }, t('cull.size'), h('input', {
          type: 'range', min: '120', max: '420', step: '20', value: String(state.settings.thumb_size || 220),
          oninput: (e) => { state.settings.thumb_size = Number(e.target.value); grid.render(); },
          onchange: (e) => saveSettings({ thumb_size: Number(e.target.value) }),
        })),
        h('label', { class: 'row' }, t('cull.sort'), h('select', { onchange: (e) => setSort({ by: e.target.value }) },
          ['captured', 'name', 'score'].map((v) => h('option', { value: v, selected: state.sort.by === v }, t(`cull.sort.${v}`))))),
        h('button', { class: 'btn', 'aria-pressed': String(state.sort.descending), onclick: () => setSort({ descending: !state.sort.descending }) },
          t(state.sort.descending ? 'cull.sort.descending' : 'cull.sort.ascending')),
      );
    } else {
      toolbar.append(h('div', { class: 'seg', role: 'group', 'aria-label': t('cull.zoom') },
        h('button', { class: 'btn', onclick: () => viewer.resetZoom() }, t('cull.zoom.fit')),
        h('button', { class: 'btn', onclick: () => viewer.zoomActual(), title: hint('zoom.actual').trim() }, t('cull.zoom.actual')),
        h('button', { class: 'btn', 'aria-label': t('action.zoom.out'), onclick: () => viewer.zoomOut() }, '−'),
        h('button', { class: 'btn', 'aria-label': t('action.zoom.in'), onclick: () => viewer.zoomIn() }, '+')));
      if (state.view === 'super') {
        const s = viewer.superState();
        toolbar.append(
          h('label', { class: 'row' }, t('cull.super.mix'), h('input', { type: 'range', min: '0', max: '100', value: String(Math.round(s.opacity * 100)), oninput: (e) => viewer.setSuper({ opacity: Number(e.target.value) / 100 }) })),
          h('button', { class: 'btn', onclick: () => viewer.flipSuper() }, t('cull.super.flip') + hint('super.flip')),
          h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: s.difference, onchange: (e) => viewer.setSuper({ difference: e.target.checked }) }), t('cull.super.difference')));
      }
      if (state.view !== 'single') {
        toolbar.append(h('button', { class: 'btn', onclick: () => viewer.switchPane(), title: t('action.compare.switch') + hint('compare.switch') }, t('cull.compare.switch')));
        toolbar.append(h('button', { class: 'btn', onclick: keepFocused }, t('cull.keep_focused') + hint('compare.keep_focused')));
      }
    }
    toolbar.append(h('span', { class: 'grow' }));
    if (state.view === 'grid' && state.selected.size > 1) toolbar.append(h('span', { class: 'muted' }, t('cull.selected', { count: state.selected.size })));
    toolbar.append(h('button', { class: 'btn', onclick: () => rescan(), title: t('cull.rescan.help') + hint('shoot.rescan') }, t('cull.rescan')));
  }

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
      h('span', { class: 'hint' }, t(`status.hint.${state.view === 'super' ? 'compare' : state.view}`, {
        keep: key('mark.keep'), skip: key('mark.skip'), dump: key('mark.dump'), compare: key('view.compare'), superimpose: key('view.superimpose'), switch: key('compare.switch'),
      })),
    ].filter(Boolean));
  }

  host.main.append(toolbar, stage);
  const stopLeft = renderLeft(host.left);
  const stopDetails = renderDetails(host.details);
  drawToolbar(); drawStage(); drawStatus();
  const off = [
    on('view', () => { drawToolbar(); drawStage(); drawStatus(); }),
    on('opened', () => { drawToolbar(); drawStage(); drawStatus(); }),
    on('order', () => { drawToolbar(); drawStatus(); }),
    on('cursor', drawToolbar),
    on('super', drawToolbar),
    on('progress', drawStatus),
  ];
  return () => {
    off.forEach((f) => f());
    stopLeft(); stopDetails();
    grid.destroy(); viewer.destroy(); strip.destroy();
    grid = null; viewer = null; strip = null;
  };
}

export function registerCull() {
  registerModule({ id: 'cull', title: 'module.cull', order: 20, usesRightPanel: true, mount });
  registerActions();
  registerEdits(() => viewer && viewer.startCrop(), () => (viewer ? viewer.cropping() : null));
}

/** Context handed to automations (built-in or from plugins). */
export function automationContext() {
  const ids = state.view === 'grid' && state.selected.size > 0 ? [...state.selected] : (cursorId() != null ? [cursorId()] : []);
  return { ids, items: ids.map((id) => state.items.get(id)).filter(Boolean), all: [...state.items.values()], order: [...state.order] };
}
