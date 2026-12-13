import { test } from 'node:test';
import assert from 'node:assert/strict';
import { getAction, actionFor, keysFor, setContext } from '../core/actions.js';
import { isMenuOpen } from '../core/popover.js';

setContext({ module: 'cull', view: 'grid' });

test('menu.close is an overlay action on Escape that follows isMenuOpen', () => {
  const a = getAction('menu.close');
  assert.ok(a, 'registered at import');
  assert.equal(a.layer, 'overlay');
  assert.deepEqual(keysFor('menu.close'), ['Escape']);
  assert.equal(isMenuOpen(), false);
  assert.equal(a.when(), false);
});

test('Escape does not resolve to the menu when none is open', () => {
  assert.notEqual(actionFor('Escape')?.id, 'menu.close');
});

test('menu.next and menu.prev are overlay actions on the arrow keys', () => {
  for (const [id, key] of [['menu.next', 'ArrowDown'], ['menu.prev', 'ArrowUp']]) {
    const a = getAction(id);
    assert.equal(a.layer, 'overlay');
    assert.deepEqual(keysFor(id), [key]);
    assert.equal(a.when(), false);
  }
});

test('menu.activate is an overlay action on Enter and Space that follows isMenuOpen', () => {
  const a = getAction('menu.activate');
  assert.ok(a, 'registered at import');
  assert.equal(a.layer, 'overlay');
  assert.deepEqual(keysFor('menu.activate'), ['Enter', 'Space']);
  assert.equal(a.when(), false);
  assert.notEqual(actionFor('Enter')?.id, 'menu.activate');
});
