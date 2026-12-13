import { test } from 'node:test';
import assert from 'node:assert/strict';
import { statusHints, pickKey } from '../modules/cull/status.js';

const keys = { 'view.open': ['Enter'], 'view.compare': ['C'], 'library.toggle': ['B'], 'mark.keep': ['A'], 'mark.dump': ['X'], 'mark.skip': [], 'compare.switch': ['F'], 'compare.keep_focused': ['Shift+Enter'] };
const keysFor = (id) => keys[id] || [];

test('pickKey prefers the first combo that is not Escape', () => {
  assert.equal(pickKey(['Escape', 'G']), 'G');
  assert.equal(pickKey(['Escape']), 'Escape');
  assert.equal(pickKey([]), '');
});

test('grid hints', () => {
  assert.deepEqual(statusHints('grid', keysFor).map((x) => [x.action, x.key, x.label]),
    [['view.open', 'Enter', 'status.key.open'], ['view.compare', 'C', 'status.key.compare'], ['library.toggle', 'B', 'status.key.library']]);
});

test('single hints leave out unbound actions', () => {
  assert.deepEqual(statusHints('single', keysFor).map((x) => x.action), ['mark.keep', 'mark.dump', 'library.toggle']);
});

test('compare and super share hints', () => {
  const ids = ['compare.switch', 'compare.keep_focused', 'mark.keep', 'mark.dump'];
  assert.deepEqual(statusHints('compare', keysFor).map((x) => x.action), ids);
  assert.deepEqual(statusHints('super', keysFor).map((x) => x.action), ids);
});
