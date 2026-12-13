import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_FILTER, activeFilters, totalInShoot, chipText, freshFilter, clearParams, showNoMatch, scopeCountForm } from '../core/filters.js';

test('default filter has no chips', () => {
  assert.deepEqual(activeFilters(DEFAULT_FILTER), []);
});

test('marks chips', () => {
  assert.deepEqual(activeFilters({ ...DEFAULT_FILTER, marks: ['unmarked', 'keep', 'dump', 'skip'] }), []);
  assert.deepEqual(activeFilters({ ...DEFAULT_FILTER, marks: ['unmarked', 'keep', 'skip'] }),
    [{ key: 'marks', label: 'scope.marks_hide', params: { mark: 'dump' }, clear: { marks: [] } }]);
  assert.deepEqual(activeFilters({ ...DEFAULT_FILTER, marks: ['keep'] }),
    [{ key: 'marks', label: 'scope.marks_only', params: { marks: ['keep'] }, clear: { marks: [] } }]);
});

test('folder and score chips, in order', () => {
  const chips = activeFilters({ ...DEFAULT_FILTER, min_score: 3, folder: '100CANON/sub' });
  assert.deepEqual(chips.map((c) => c.key), ['folder', 'min_score']);
  assert.deepEqual(chips[0], { key: 'folder', label: 'scope.folder', params: { name: 'sub', path: '100CANON/sub' }, clear: { folder: null, folder_only: false } });
  assert.deepEqual(chips[1], { key: 'min_score', label: 'scope.score', params: { score: 3 }, clear: { min_score: 0 } });
});

test('other chips clear to the default', () => {
  const cases = [
    [{ about: 'cow' }, 'scope.about', { about: '' }],
    [{ hidden: 'include' }, 'scope.hidden', { hidden: 'leave_out' }],
    [{ hidden: 'only' }, 'scope.hidden_only', { hidden: 'leave_out' }],
    [{ last_import: true }, 'scope.last_import', { last_import: false }],
    [{ cameras: ['Z6'] }, 'scope.cameras', { cameras: [] }],
    [{ kinds: ['raw'] }, 'scope.kinds', { kinds: [] }],
  ];
  for (const [patch, label, clear] of cases) {
    const chips = activeFilters({ ...DEFAULT_FILTER, ...patch });
    assert.equal(chips.length, 1);
    assert.equal(chips[0].label, label);
    assert.deepEqual(chips[0].clear, clear);
  }
});

test('totalInShoot leaves out hidden photos unless included', () => {
  assert.equal(totalInShoot(100, { hidden: 4 }, DEFAULT_FILTER), 96);
  assert.equal(totalInShoot(100, { hidden: 4 }, { ...DEFAULT_FILTER, hidden: 'include' }), 100);
});

test('freshFilter returns copies so mutation cannot leak', () => {
  const f = freshFilter();
  f.marks.push('keep');
  assert.deepEqual(DEFAULT_FILTER.marks, []);
  assert.deepEqual(freshFilter().marks, []);
});

test('chipText builds display text through t', () => {
  const t = (k, p = {}) => `${k}:${JSON.stringify(p)}`;
  const [m] = activeFilters({ ...DEFAULT_FILTER, marks: ['keep', 'skip'] });
  assert.equal(chipText(m, t), 'scope.marks_only:{"marks":"filter.status.keep:{}, filter.status.skip:{}"}');
  const [f] = activeFilters({ ...DEFAULT_FILTER, folder: 'a/b' });
  assert.equal(chipText(f, t), 'scope.folder:{"name":"b","path":"a/b"}');
});

test('clearParams is a full reset, folder_only included', () => {
  const p = clearParams({ ...DEFAULT_FILTER, folder: 'a', folder_only: true, min_score: 2 });
  assert.equal(p.folder_only, false);
  assert.equal(p.folder, null);
  assert.equal(p.min_score, 0);
  assert.equal(clearParams({ ...DEFAULT_FILTER, folder: null, folder_only: true }).folder_only, false);
});

test('no-match message shows whenever a non-empty shoot shows nothing', () => {
  assert.equal(showNoMatch(0, 63), true);
  assert.equal(showNoMatch(0, 0), false);
  assert.equal(showNoMatch(5, 63), false);
});

test('count form is "of" with chips or when shown differs from total', () => {
  assert.equal(scopeCountForm(0, 63, []), 'of');
  assert.equal(scopeCountForm(63, 63, []), 'total');
  assert.equal(scopeCountForm(63, 63, [{}]), 'of');
});

test('removing the folder chip also leaves "Include subfolders" mode, so no photos vanish unexplained', () => {
  const chip = activeFilters({ ...DEFAULT_FILTER, folder: 'a/b', folder_only: true }).find((c) => c.key === 'folder');
  assert.deepEqual(chip.clear, { folder: null, folder_only: false });
});
