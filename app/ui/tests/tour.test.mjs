import { test } from 'node:test';
import assert from 'node:assert/strict';
import { tourSteps, hintRows, markSeen, seenThisSession } from '../core/tour.js';

const DEFAULTS = {
  'view.open': ['Enter', 'Space'], 'view.grid': ['G'], 'view.compare': ['C'], 'view.superimpose': ['O'],
  'mark.keep': ['A'], 'mark.dump': ['D'], 'mark.skip': ['S'], 'mark.clear': ['U'],
  'score.1': ['1'], 'score.2': ['2'], 'score.3': ['3'], 'score.4': ['4'], 'score.5': ['5'], 'score.clear': ['0'],
  'nav.prev': ['ArrowLeft'], 'nav.next': ['ArrowRight'], 'view.back': ['Escape'],
};
const keys = (over = {}) => (id) => ({ ...DEFAULTS, ...over })[id] || [];
const row = (rows, id) => rows.find((r) => r.id === id);

test('tourSteps has four steps on a first launch', () => {
  const s = tourSteps({ folderOpen: false });
  assert.deepEqual(s.map((x) => x.id), ['import', 'cull', 'organize', 'start']);
  assert.deepEqual(s.map((x) => x.target), ['[data-module="import"]', '[data-module="cull"]', '[data-module="organize"]', '[data-tour="start"]']);
});

test('tourSteps skips "start" when a folder is open', () => {
  assert.deepEqual(tourSteps({ folderOpen: true }).map((x) => x.id), ['import', 'cull', 'organize']);
});

test('hintRows follows rebinding', () => {
  const rows = hintRows(keys({ 'mark.keep': ['K'] }));
  assert.equal(row(rows, 'mark').keys[0].combo, 'K');
});

test('hintRows drops an unbound action instead of showing an empty key', () => {
  const mark = row(hintRows(keys({ 'mark.skip': [] })), 'mark');
  assert.equal(mark.keys.length, 3);
  assert.ok(mark.keys.every((k) => k.combo !== ''));
});

test('hintRows collapses the scores to 1–5 only while all five are on their digits', () => {
  assert.deepEqual(row(hintRows(keys()), 'score').keys.map((k) => k.combo), ['tour.hint.range', '0']);
  const rebound = row(hintRows(keys({ 'score.3': ['Shift+3'] })), 'score').keys.map((k) => k.combo);
  assert.deepEqual(rebound, ['1', '2', 'Shift+3', '4', '5', '0']);
});

test('markSeen keeps the flag for this session when saving fails', async () => {
  const toasts = [];
  await markSeen('tour_seen', () => Promise.reject(new Error('read-only')), (m) => toasts.push(m));
  assert.equal(seenThisSession('tour_seen'), true);
  assert.deepEqual(toasts, ['read-only']);
});

test('hintRows keeps the star number on each score entry, so a rebound key still says how many', () => {
  const rebound = row(hintRows(keys({ 'score.1': ['Q'], 'score.2': ['W'] })), 'score').keys;
  assert.deepEqual(rebound.filter((k) => k.n).map((k) => [k.combo, k.n]), [['Q', 1], ['W', 2], ['3', 3], ['4', 4], ['5', 5]]);
});

test('the last tour step ends with the Help line, with or without a folder open', async () => {
  const { t } = await import('../core/i18n.js');
  const { readFileSync } = await import('node:fs');
  const en = JSON.parse(readFileSync(new URL('../locales/en.json', import.meta.url), 'utf8'));
  assert.match(en['tour.help'], /Help/);
  for (const folderOpen of [false, true]) {
    const steps = tourSteps({ folderOpen });
    assert.ok(String(steps[steps.length - 1].body).endsWith(t('tour.help')), `folderOpen=${folderOpen}`);
  }
});
