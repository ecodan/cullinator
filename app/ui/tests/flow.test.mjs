import { test } from 'node:test';
import assert from 'node:assert/strict';
import { flowOf, startView, escapeTarget, pinnedKey, pinnedDefault, openingView, libraryModeOf } from '../core/flow.js';

test('flowOf treats anything but darkroom as grid', () => {
  assert.equal(flowOf({}), 'grid');
  assert.equal(flowOf(undefined), 'grid');
  assert.equal(flowOf({ cull_flow: 'x' }), 'grid');
  assert.equal(flowOf({ cull_flow: 'darkroom' }), 'darkroom');
});

test('startView follows the flow', () => {
  assert.equal(startView('grid'), 'grid');
  assert.equal(startView('darkroom'), 'single');
});

test('escapeTarget', () => {
  for (const v of ['single', 'compare', 'super']) assert.equal(escapeTarget('grid', v), 'grid');
  assert.equal(escapeTarget('darkroom', 'compare'), 'single');
  assert.equal(escapeTarget('darkroom', 'super'), 'single');
  assert.equal(escapeTarget('darkroom', 'single'), 'grid');
});

test('pinnedKey', () => {
  assert.equal(pinnedKey('grid'), 'library_pinned_grid');
  assert.equal(pinnedKey('darkroom'), 'library_pinned_darkroom');
});

test('libraryModeOf: closed regardless of pin; open is pinned or floating', () => {
  assert.equal(libraryModeOf({ open: false, pinned: true }), 'closed');
  assert.equal(libraryModeOf({ open: false, pinned: false }), 'closed');
  assert.equal(libraryModeOf({ open: true, pinned: true }), 'pinned');
  assert.equal(libraryModeOf({ open: true, pinned: false }), 'floating');
});

test('pinnedDefault: a saved boolean wins, otherwise grid flow is pinned and darkroom is floating', () => {
  assert.equal(pinnedDefault({}, 'grid'), true);
  assert.equal(pinnedDefault({}, 'darkroom'), false);
  assert.equal(pinnedDefault({ library_pinned_grid: false }, 'grid'), false);
  assert.equal(pinnedDefault({ library_pinned_darkroom: true }, 'darkroom'), true);
  assert.equal(pinnedDefault({ library_pinned_grid: 'yes' }, 'grid'), true);
});

test('openingView: a flow start view, but an empty shoot shows the grid', () => {
  assert.equal(openingView('grid', true), 'grid');
  assert.equal(openingView('darkroom', true), 'single');
  assert.equal(openingView('darkroom', false), 'grid');
});
