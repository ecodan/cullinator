import { test } from 'node:test';
import assert from 'node:assert/strict';
import { getAction, keysFor, findConflicts, setContext } from '../core/actions.js';
import { placePopover, resolveSteps, isCoachOpen, showCoach } from '../core/coach.js';

setContext({ module: 'cull', view: 'grid' });
const VIEW = { w: 1024, h: 700 };
const POP = { w: 300, h: 170 };

test('placePopover puts the pop-up right of a rail button', () => {
  const p = placePopover({ x: 5, y: 12, w: 54, h: 46 }, POP, VIEW, 'right');
  assert.equal(p.side, 'right');
  assert.equal(p.x, 5 + 54 + 12);
  assert.ok(p.y >= 12 && p.y <= 700 - 170 - 12);
});

test('placePopover flips when there is no room on that side', () => {
  const p = placePopover({ x: 900, y: 200, w: 80, h: 40 }, POP, VIEW, 'right');
  assert.equal(p.side, 'left');
  assert.ok(p.x + 300 <= 1024 - 12);
});

test('placePopover clamps to the view and keeps the arrow on the pop-up', () => {
  const p = placePopover({ x: 400, y: 680, w: 100, h: 30 }, POP, VIEW, 'below');
  assert.equal(p.side, 'above');
  assert.ok(p.y >= 12);
  assert.ok(p.arrow >= 16 && p.arrow <= 300 - 16);
});

test('resolveSteps drops a step whose target is missing or has no size', () => {
  const box = (w, h) => ({ getBoundingClientRect: () => ({ width: w, height: h }) });
  const steps = [
    { title: 'a', target: () => box(10, 10) },
    { title: 'b', target: () => null },
    { title: 'c', target: () => box(0, 0) },
    { title: 'd', target: () => box(5, 5) },
  ];
  assert.deepEqual(resolveSteps(steps).map((s) => s.title), ['a', 'd']);
});

test('coach.close is an overlay Escape action that never clashes with the menu or the Library', () => {
  const a = getAction('coach.close');
  assert.equal(a.layer, 'overlay');
  assert.deepEqual(keysFor('coach.close'), ['Escape']);
  assert.equal(isCoachOpen(), false);
  assert.equal(a.when(), false);
  assert.equal(findConflicts().has('coach.close'), false);
});

test('showCoach reports "empty" (not "done") when no step has a target, so nothing is saved as seen', () => {
  const reasons = [];
  showCoach([{ title: 'a', target: () => null }], { onClose: (r) => reasons.push(r) });
  assert.deepEqual(reasons, ['empty']);
  assert.equal(isCoachOpen(), false);
});
