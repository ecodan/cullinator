import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatCombo } from '../core/ui.js';

test('formatCombo shows Mac-style key caps', () => {
  assert.equal(formatCombo('Shift+A'), '⇧A');
  assert.equal(formatCombo('Meta+O'), '⌘O');
  assert.equal(formatCombo('Meta+Shift+z'), '⌘⇧Z');
  assert.equal(formatCombo('ArrowRight'), '→');
  assert.equal(formatCombo('ArrowLeft'), '←');
  assert.equal(formatCombo('Space'), '␣');
  assert.equal(formatCombo('Escape'), 'Esc');
  assert.equal(formatCombo('Enter'), '↩');
  assert.equal(formatCombo('k'), 'K');
  assert.equal(formatCombo('+'), '+');
  assert.equal(formatCombo('F2'), 'F2');
});
