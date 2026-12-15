// The first-run tour and the one-time culling hint, built on coach.js. Both are remembered in
// settings (tour_seen, cull_hint_seen). Effects (switching module, saving, toasting) come in
// through configureTour() so the pure parts below can be tested without the shell.
import { h } from './dom.js';
import { t } from './i18n.js';
import { keysFor } from './actions.js';
import { keycap } from './ui.js';
import { showCoach, isCoachOpen } from './coach.js';

let env = {
  showModule() {}, activeModule: () => null, toast() {}, save: async () => {},
  settings: () => ({}), folderOpen: () => false, photosShown: () => false,
};
export function configureTour(patch) { env = { ...env, ...patch }; }

const seen = new Set();
export const seenThisSession = (key) => seen.has(key);

/** Remember a flag for this session at once, then save it; a failed save is reported, not fatal. */
export async function markSeen(key, save = (patch) => env.save(patch), toast = (m) => env.toast(m, 'error')) {
  seen.add(key);
  try { await save({ [key]: true }); } catch (e) { toast(e.message); }
}

/** The tour's steps, in order. "start" points at the empty Cull page, so it needs no open folder. */
export function tourSteps({ folderOpen }) {
  const steps = [
    { id: 'import', target: '[data-module="import"]', title: t('tour.import.title'), body: t('tour.import.body') },
    { id: 'cull', target: '[data-module="cull"]', title: t('tour.cull.title'), body: t('tour.cull.body') },
    { id: 'organize', target: '[data-module="organize"]', title: t('tour.organize.title'), body: t('tour.organize.body') },
  ];
  if (!folderOpen) steps.push({ id: 'start', target: '[data-tour="start"]', title: t('tour.start.title'), body: t('tour.start.body') });
  // The last step says where the manual is, whichever step that is.
  const last = steps[steps.length - 1];
  last.body = `${last.body} ${t('tour.help')}`;
  return steps;
}

const SCORES = ['score.1', 'score.2', 'score.3', 'score.4', 'score.5'];

/**
 * The rows of keys the hint lists. Each entry shows the user's current first binding, so a
 * rebound key is shown as rebound; an action with no key is left out, and so is an empty row.
 */
export function hintRows(keys = keysFor) {
  const first = (id) => keys(id)[0];
  const entry = (id, what) => (first(id) ? { combo: first(id), what: t(what) } : null);
  const scores = SCORES.every((id, i) => first(id) === String(i + 1))
    ? [{ combo: t('tour.hint.range'), what: t('tour.hint.what.stars') }]
    : SCORES.map((id, i) => (first(id) ? { combo: first(id), what: t('tour.hint.what.star', { count: i + 1 }), n: i + 1 } : null));
  const rows = [
    { id: 'views', label: t('tour.hint.views'), keys: [entry('view.open', 'cull.view.single'), entry('view.grid', 'cull.view.grid'), entry('view.compare', 'cull.view.compare'), entry('view.superimpose', 'cull.view.super')] },
    { id: 'mark', label: t('tour.hint.mark'), keys: [entry('mark.keep', 'tour.hint.what.keep'), entry('mark.dump', 'tour.hint.what.dump'), entry('mark.skip', 'tour.hint.what.skip'), entry('mark.clear', 'tour.hint.what.clear')] },
    { id: 'score', label: t('tour.hint.score'), keys: [...scores, entry('score.clear', 'tour.hint.what.no_stars')] },
    { id: 'move', label: t('tour.hint.move'), keys: [entry('nav.prev', 'tour.hint.what.prev'), entry('nav.next', 'tour.hint.what.next'), entry('view.back', 'tour.hint.what.back')] },
  ];
  return rows.map((r) => ({ ...r, keys: r.keys.filter(Boolean) })).filter((r) => r.keys.length);
}

function hintBody() {
  return [
    h('p', { style: { margin: '0 0 6px' } }, t('tour.hint.body')),
    ...hintRows().map((r) => h('div', { class: 'coach-keys' }, h('span', { class: 'coach-keys-label' }, r.label),
      r.keys.map((k) => h('span', { class: 'coach-key' }, keycap(k.combo), ' ', k.what)))),
  ];
}

function flowBody() {
  return [
    h('p', { style: { margin: '0 0 6px' } }, t('tour.flow.body')),
    h('div', { style: { fontWeight: '600', color: 'var(--text)' } }, t('flow.grid')),
    h('p', { style: { margin: '0 0 6px' } }, t('tour.flow.grid')),
    h('div', { style: { fontWeight: '600', color: 'var(--text)' } }, t('flow.darkroom')),
    h('p', { style: { margin: 0 } }, t('tour.flow.darkroom')),
  ];
}

const pick = (selector) => () => document.querySelector(selector);

export function startTour() {
  // The last step points at the empty Cull page and the hint that follows needs the Cull
  // toolbar, so be on Cull (a replay starts from Settings).
  const folderOpen = env.folderOpen();
  if (env.activeModule() !== 'cull') env.showModule('cull');
  const steps = tourSteps({ folderOpen }).map((s) => ({
    target: pick(s.target), title: s.title, body: s.body, place: s.id === 'start' ? 'below' : 'right',
    // Only the last step lets the empty-state buttons through; earlier steps hold the page still.
    allow: s.id === 'start' ? '[data-tour="start"] button' : null,
  }));
  showCoach(steps, {
    onClose: (reason) => { if (reason === 'empty') return; markSeen('tour_seen'); maybeCullHint(); },
  });
}

export function startTourIfNew() {
  if (env.settings().tour_seen === false && !seen.has('tour_seen') && !isCoachOpen()) startTour();
}

export function maybeCullHint() {
  if (env.settings().cull_hint_seen !== false || seen.has('cull_hint_seen') || isCoachOpen()) return;
  if (env.activeModule() !== 'cull' || !env.photosShown() || !document.querySelector('[data-tour="views"]')) return;
  showCoach([
    { target: pick('[data-tour="views"]'), title: t('tour.hint.title'), body: hintBody(), place: 'below', wide: true },
    { target: pick('[data-tour="flow"]'), title: t('tour.flow.title'), body: flowBody(), place: 'below', next: t('tour.hint.ok') },
  ], { onClose: (reason) => { if (reason !== 'empty') markSeen('cull_hint_seen'); } });
}

/** Settings → Getting started: forget both flags and start over now. */
export async function resetTour() {
  seen.clear();
  try { await env.save({ tour_seen: false, cull_hint_seen: false }); } catch (e) { env.toast(e.message, 'error'); return; }
  startTour();
}
