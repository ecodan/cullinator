// What the UI knows about the open shoot. The core owns the truth; this is a view of it.
import { call, bumpGeneration } from './backend.js';
import { freshFilter } from './filters.js';
import { flowOf, openingView } from './flow.js';

const listeners = new Map();
export function on(name, fn) {
  if (!listeners.has(name)) listeners.set(name, new Set());
  listeners.get(name).add(fn);
  return () => listeners.get(name).delete(fn);
}
export function emit(name, payload) {
  (listeners.get(name) || []).forEach((fn) => fn(payload));
}

export const state = {
  settings: {},
  status: { open: false },
  items: new Map(),     // id -> item
  order: [],            // ids in display order, after filter and sort
  counts: { all: 0, unmarked: 0, keep: 0, dump: 0, skip: 0, hidden: 0 },
  filter: freshFilter(), // empty list = show all
  sort: { by: 'captured', descending: false },
  cursor: 0,            // index into order
  selected: new Set(),  // ids
  anchor: 0,            // index where a shift-selection started
  view: 'grid',         // grid | single | compare | super
  compare: [],          // ids shown in compare / superimpose, in pane order
  focusPane: 0,         // which compare pane takes marks and arrow keys
  progress: { done: 0, total: 0, pending: 0 },
  recognition: { done: 0, total: 0, running: false }, // local image recognition
};

let ownMarkEchoes = 0;

export const cursorId = () => state.order[state.cursor];
export const cursorItem = () => state.items.get(cursorId());

/** Photos a mark applies to: the multi-selection in the grid, otherwise the focused photo. */
export function targetIds() {
  if (state.view === 'compare' || state.view === 'super') {
    const ids = compareIds();
    return ids.length ? [ids[Math.min(state.focusPane, ids.length - 1)]] : [];
  }
  if (state.view === 'grid' && state.selected.size > 1) return [...state.selected];
  const id = cursorId();
  return id == null ? [] : [id];
}

/** Photos shown side by side or superimposed (two when superimposed, up to four otherwise). */
export function compareIds() {
  return state.compare.filter((id) => state.order.includes(id)).slice(0, state.view === 'super' ? 2 : 4);
}

/**
 * Choose what a comparison shows. Starts from the grid selection when two or more photos are
 * selected, otherwise from the current photo and the one after it. Photos that have left the
 * list (filtered out) are replaced by the ones following the last pane.
 */
function fillCompare(fresh) {
  let ids = fresh ? [] : state.compare.filter((id) => state.order.includes(id));
  if (fresh) {
    const picked = state.order.filter((id) => state.selected.has(id));
    ids = picked.length >= 2 ? picked.slice(0, 4) : (cursorId() == null ? [] : [cursorId()]);
    state.focusPane = picked.length >= 2 ? 0 : 1;
  }
  let at = ids.length ? state.order.indexOf(ids[ids.length - 1]) : state.cursor;
  while (ids.length < 2 && state.order.length > ids.length) {
    at = (at + 1) % state.order.length;
    if (!ids.includes(state.order[at])) ids.push(state.order[at]);
  }
  state.compare = ids;
  state.focusPane = Math.max(0, Math.min(state.focusPane, ids.length - 1));
}

/** Make one compare pane the focused one; marks, scores and arrow keys go to it. */
export function focusPane(k) {
  const ids = compareIds();
  if (!ids.length) return;
  state.focusPane = ((k % ids.length) + ids.length) % ids.length;
  state.cursor = Math.max(0, state.order.indexOf(ids[state.focusPane]));
  emit('cursor');
}

/** Put a photo in the focused compare pane. If another pane already shows it, focus that pane. */
export function setComparePhoto(id) {
  const ids = compareIds();
  const other = ids.indexOf(id);
  if (other >= 0) { focusPane(other); return; }
  if (!state.order.includes(id)) return;
  state.compare = [...ids];
  state.compare[state.focusPane] = id;
  state.cursor = state.order.indexOf(id);
  emit('cursor');
}

/** Move the focused compare pane to the next or previous photo not already shown. */
export function stepCompare(delta) {
  const ids = compareIds();
  if (!ids.length) return;
  let at = state.order.indexOf(ids[state.focusPane]);
  do { at += delta; } while (at >= 0 && at < state.order.length && ids.includes(state.order[at]));
  if (at >= 0 && at < state.order.length) setComparePhoto(state.order[at]);
}

export async function loadSettings() {
  state.settings = (await call('get_settings')).settings;
  emit('settings');
}

export async function saveSettings(patch) {
  state.settings = { ...state.settings, ...patch };
  emit('settings');
  await call('save_settings', { settings: state.settings });
}

export async function refreshStatus() {
  state.status = await call('status');
  if (state.status.open) state.recognition = { done: state.status.analysis_done || 0, total: state.status.analysis_total || 0, running: !!state.status.analyzing };
  if (state.status.open) state.progress = { done: state.status.done, total: state.status.total, pending: state.status.pending };
  emit('status');
}

export async function openFolder(path) {
  await call('open_folder', { path });
  bumpGeneration();
  state.cursor = 0;
  state.selected.clear();
  state.view = 'grid';
  state.filter = freshFilter();
  state.compare = [];
  await refreshStatus();
  await refreshItems();
  await loadSettings();
  // The flow decides the first view; deciding it here covers every way a folder is opened.
  state.view = openingView(flowOf(state.settings), state.order.length > 0);
  emit('opened');
}

export async function rescan() {
  const keep = cursorId();
  await call('rescan');
  bumpGeneration();
  await refreshStatus();
  await refreshItems();
  const at = state.order.indexOf(keep);
  if (at >= 0) state.cursor = at;
  emit('opened', { rescan: true });
}

/** Re-read all items, then re-apply the filter. Keeps the cursor on the same photo if it can. */
export async function refreshItems() {
  if (!state.status.open) return;
  const keep = cursorId();
  const { items } = await call('list');
  state.items = new Map(items.filter((i) => !i.gone).map((i) => [i.id, i]));
  await requery(keep);
  emit('items');
}

/** Ask the core which photos match the filter, in order. */
export async function requery(keepId) {
  if (!state.status.open) return;
  const keep = keepId !== undefined ? keepId : cursorId();
  const { ids, counts } = await call('query', { filter: state.filter, sort: state.sort });
  const oldCursor = state.cursor;
  state.order = ids;
  state.counts = counts;
  const at = ids.indexOf(keep);
  // If the photo left the view (e.g. marked while showing "unmarked"), stay at the same slot,
  // which now holds the next photo.
  state.cursor = Math.max(0, Math.min(at >= 0 ? at : oldCursor, ids.length - 1));
  for (const id of [...state.selected]) if (!ids.includes(id)) state.selected.delete(id);
  if (state.view === 'compare' || state.view === 'super') fillCompare(false);
  emit('order');
}

export async function setFilter(patch) {
  state.filter = { ...state.filter, ...patch };
  await requery();
}

export async function setSort(patch) {
  state.sort = { ...state.sort, ...patch };
  await requery();
}

export function setCursor(index, { select = true } = {}) {
  if (!state.order.length) return;
  state.cursor = Math.max(0, Math.min(index, state.order.length - 1));
  if (select) {
    state.selected = new Set([cursorId()]);
    state.anchor = state.cursor;
  }
  emit('cursor');
}

export function toggleSelected(index) {
  const id = state.order[index];
  if (id == null) return;
  if (state.selected.has(id)) state.selected.delete(id); else state.selected.add(id);
  state.cursor = index;
  state.anchor = index;
  emit('cursor');
}

export function selectRange(index) {
  const [a, b] = [Math.min(state.anchor, index), Math.max(state.anchor, index)];
  state.selected = new Set(state.order.slice(a, b + 1));
  state.cursor = index;
  emit('cursor');
}

export function selectAll() {
  state.selected = new Set(state.order);
  emit('cursor');
}

export function setView(view) {
  const comparing = (v) => v === 'compare' || v === 'super';
  const wasComparing = comparing(state.view);
  state.view = view;
  // Going between side by side and superimposed keeps the same photos.
  if (comparing(view)) {
    fillCompare(!wasComparing);
    if (view === 'super') state.focusPane = Math.min(state.focusPane, 1);
  } else if (wasComparing) {
    state.selected = new Set(cursorId() == null ? [] : [cursorId()]);
  }
  emit('view');
}

/** Set a mark ({ mark }) or score ({ score }) on specific photos. */
export async function applyMark(ids, change) {
  if (!ids.length) return;
  // Show it at once; the core call and re-query follow.
  for (const id of ids) {
    const item = state.items.get(id);
    if (item) Object.assign(item, change);
  }
  emit('marks', ids);
  ownMarkEchoes += 1;
  try {
    const res = change.mark !== undefined
      ? await call('set_mark', { ids, mark: change.mark })
      : await call('set_score', { ids, score: change.score });
    if (res.warnings && res.warnings.length) emit('warning', res.warnings);
  } catch (e) {
    ownMarkEchoes = Math.max(0, ownMarkEchoes - 1);
    emit('error', e.message);
    await refreshItems();
    return;
  }
  const before = cursorId();
  await requery();
  // In the single view, marking moves on to the next photo unless the list already shifted.
  if (change.mark !== undefined && change.mark !== 'none' && state.view === 'single' && cursorId() === before) {
    setCursor(state.cursor + 1);
  }
}

/** Hide the targeted photos (or bring them back when they are all hidden already). */
export async function toggleHidden() {
  const ids = targetIds();
  if (!ids.length) return;
  const hide = !ids.every((id) => state.items.get(id)?.hidden);
  await call('set_hidden', { ids, hidden: hide });
  await refreshItems();
}

/** Toggle: marking a photo with the mark it already has clears it. */
export function mark(mark) {
  const ids = targetIds();
  if (!ids.length) return;
  const allSame = ids.every((id) => state.items.get(id)?.mark === mark);
  return applyMark(ids, { mark: allSame ? 'none' : mark });
}

export function score(value) {
  return applyMark(targetIds(), { score: value });
}

let refreshTimer = null;
function refreshSoon() {
  clearTimeout(refreshTimer);
  refreshTimer = setTimeout(() => refreshItems().catch(() => {}), 350);
}

/** Feed core events in here. */
export function handleCoreEvent(ev) {
  if (ev.type === 'progress') {
    state.progress = { done: ev.done, total: ev.total, pending: ev.pending };
    emit('progress');
  } else if (ev.type === 'analysis') {
    state.recognition = { done: ev.done, total: ev.total, running: ev.done < ev.total };
    emit('progress');
    // New results can change what a "contains" search shows.
    if (state.filter.about) refreshSoon();
  } else if (ev.type === 'items_changed') {
    refreshSoon();
  } else if (ev.type === 'edited') {
    // Quick edits (or drafts): new pictures now, the saved edit with the next re-read.
    for (const id of ev.ids) {
      const item = state.items.get(id);
      if (item) { item.edit_version = ev.version; item.edited = true; }
    }
    emit('edited', ev.ids);
    // A draft changes only pictures; re-reading would redraw the panel under a moving slider.
    if (!ev.draft) refreshSoon();
  } else if (ev.type === 'marks_changed') {
    // Our own change comes back as an event too; only someone else's (CLI, another window)
    // needs a re-read.
    if (ownMarkEchoes > 0) ownMarkEchoes -= 1; else refreshSoon();
  } else if (ev.type.startsWith('import_')) {
    emit('import_event', ev);
  } else if (ev.type.startsWith('organize_')) {
    emit('organize_event', ev);
  } else if (ev.type.startsWith('assistant_')) {
    emit('assistant_event', ev);
  } else if (ev.type === 'settings_changed') {
    // Another front end saved settings.
  }
}
