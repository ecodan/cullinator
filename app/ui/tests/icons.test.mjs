import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ICONS } from '../core/icons.js';

const uiDir = join(dirname(fileURLToPath(import.meta.url)), '..');

function jsFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) {
      if (name !== 'tests' && name !== 'node_modules') out.push(...jsFiles(p));
    } else if (name.endsWith('.js')) out.push(p);
  }
  return out;
}

const REQUIRED = ['grid', 'single', 'compare', 'super', 'search', 'chevron', 'chevron-r', 'folder', 'sparkle', 'gear',
  'check', 'x', 'flag', 'star', 'image', 'arrow-r', 'plus', 'keyboard', 'eye', 'sidebar', 'rotate', 'crop', 'info',
  'import', 'organize', 'lens', 'more', 'undo', 'zoom', 'filter', 'pin', 'library', 'film',
  'chevron-l', 'skip', 'zoom-out', 'play', 'fit'];

test('ICONS holds the full icon set with non-empty markup', () => {
  for (const name of REQUIRED) assert.ok(name in ICONS, `missing icon ${name}`);
  for (const [name, markup] of Object.entries(ICONS)) {
    assert.ok(typeof markup === 'string' && markup.trim().length > 0, `empty icon ${name}`);
  }
});

test("every icon('<name>' used in app/ui is defined", () => {
  const re = /(?<![\w$.])icon\(\s*(['"])([^'"\n]+?)\1/g;
  const missing = [];
  for (const file of jsFiles(uiDir)) {
    const src = readFileSync(file, 'utf8');
    for (const m of src.matchAll(re)) if (!(m[2] in ICONS)) missing.push(`${file}: ${m[2]}`);
  }
  assert.deepEqual(missing, []);
});
