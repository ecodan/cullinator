import { test } from 'node:test';
import assert from 'node:assert/strict';
import { registerAction, setContext, actionFor, findConflicts, onActionsChanged, setOverrides, setModal } from '../core/actions.js';

// actions.js keeps module-level state and has no unregister, so every test that adds a
// competing action uses its own key; only the first three share Escape on purpose.
let open = false;
setContext({ module: 'cull', view: 'single' });
registerAction({ id: 't.view.grid', scope: 'cull', keys: ['Escape'], views: ['single'], run() {} });
registerAction({ id: 't.library.close', scope: 'global', keys: ['Escape'], layer: 'overlay', when: () => open, run() {} });

test('overlay_wins_while_open', () => {
  open = true;
  assert.equal(actionFor('Escape').id, 't.library.close');
});

test('falls_through_when_closed', () => {
  open = false;
  assert.equal(actionFor('Escape').id, 't.view.grid');
});

test('overlay_is_not_a_conflict', () => {
  assert.equal(findConflicts().has('t.library.close'), false);
  assert.equal(findConflicts().has('t.view.grid'), false);
});

test('two_overlays_conflict', () => {
  registerAction({ id: 't.o1', scope: 'global', keys: ['F9'], layer: 'overlay', run() {} });
  registerAction({ id: 't.o2', scope: 'global', keys: ['F9'], layer: 'overlay', run() {} });
  assert.ok(findConflicts().get('t.o1').includes('t.o2'));
});

test('two_plain_actions_still_conflict', () => {
  registerAction({ id: 't.p1', scope: 'cull', keys: ['F8'], views: ['single'], run() {} });
  registerAction({ id: 't.p2', scope: 'cull', keys: ['F8'], views: ['single'], run() {} });
  assert.ok(findConflicts().get('t.p1').includes('t.p2'));
});

test('exclusiveWith_hides_overlay_pair', () => {
  registerAction({ id: 't.x1', scope: 'global', keys: ['F7'], layer: 'overlay', exclusiveWith: ['t.x2'], run() {} });
  registerAction({ id: 't.x2', scope: 'global', keys: ['F7'], layer: 'overlay', run() {} });
  assert.equal(findConflicts().has('t.x1'), false);
  assert.equal(findConflicts().has('t.x2'), false);
});

test('overlay_pair_without_exclusiveWith_still_conflicts', () => {
  registerAction({ id: 't.y1', scope: 'global', keys: ['F6'], layer: 'overlay', run() {} });
  registerAction({ id: 't.y2', scope: 'global', keys: ['F6'], layer: 'overlay', run() {} });
  assert.ok(findConflicts().get('t.y1').includes('t.y2'));
});

test('exclusiveWith_another_action_does_not_hide_a_third', () => {
  registerAction({ id: 't.z1', scope: 'global', keys: ['F5'], layer: 'overlay', exclusiveWith: ['t.other'], run() {} });
  registerAction({ id: 't.z2', scope: 'global', keys: ['F5'], layer: 'overlay', run() {} });
  assert.ok(findConflicts().get('t.z1').includes('t.z2'));
});

test('onActionsChanged returns an unsubscribe that stops notifications', () => {
  let calls = 0;
  const off = onActionsChanged(() => { calls += 1; });
  assert.equal(typeof off, 'function');
  setOverrides({});
  assert.equal(calls, 1);
  off();
  setOverrides({});
  assert.equal(calls, 1);
});

test('Enter and Space on a focused button are left to the button unless an overlay owns them', async () => {
  const { leavesKeyToControl } = await import('../core/actions.js');
  const button = { tagName: 'BUTTON', getAttribute: () => null };
  const body = { tagName: 'BODY', getAttribute: () => null };
  assert.equal(leavesKeyToControl('Space', button, { layer: 'module' }), true);
  assert.equal(leavesKeyToControl('Enter', button, { layer: 'overlay' }), false);
  assert.equal(leavesKeyToControl('Enter', body, { layer: 'module' }), false);
  assert.equal(leavesKeyToControl('KeyG', button, { layer: 'module' }), false);
});

test('setModal hides every action but overlays until it is removed', () => {
  registerAction({ id: 't.modal.plain', scope: 'global', keys: ['F10'], run() {} });
  registerAction({ id: 't.modal.overlay', scope: 'global', keys: ['F11'], layer: 'overlay', run() {} });
  assert.equal(actionFor('F10').id, 't.modal.plain');
  const off = setModal(() => true);
  assert.equal(actionFor('F10'), undefined);
  assert.equal(actionFor('F11').id, 't.modal.overlay');
  off();
  assert.equal(actionFor('F10').id, 't.modal.plain');
});
