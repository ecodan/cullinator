import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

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

test('every literal t() key exists in locales/en.json', () => {
  const en = JSON.parse(readFileSync(join(uiDir, 'locales', 'en.json'), 'utf8'));
  // Literal keys only: a backtick-quoted (template) key is skipped.
  const re = /(?<![\w$.])t\(\s*(['"])([^'"\n]+?)\1/g;
  const missing = new Map();
  for (const file of jsFiles(uiDir)) {
    // Comments may show example calls; only real code counts.
    const src = readFileSync(file, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '');
    for (const m of src.matchAll(re)) {
      const key = m[2];
      if (!(key in en)) {
        if (!missing.has(key)) missing.set(key, new Set());
        missing.get(key).add(relative(uiDir, file));
      }
    }
  }
  const lines = [...missing].map(([k, f]) => `${k}  (${[...f].join(', ')})`);
  assert.equal(lines.length, 0, `Keys missing from en.json:\n${lines.join('\n')}`);
});
