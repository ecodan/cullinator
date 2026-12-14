import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { topicFor, routeLink } from '../core/help.js';

const PANES = {
  import: '02-import', cull: '03-culling', compare: '03-culling#compare', superimpose: '03-culling#superimpose',
  edits: '04-quick-edits', organize: '05-organize', assistant: '06-assistant', settings: '01-getting-started#settings',
  shortcuts: '08-keyboard-shortcuts', default: '01-getting-started',
};

test('topic_for_maps_screens', () => {
  assert.equal(topicFor({ module: 'cull', view: 'compare' }, PANES), '03-culling#compare');
  assert.equal(topicFor({ module: 'cull', view: 'super' }, PANES), '03-culling#superimpose');
  assert.equal(topicFor({ module: 'cull', view: 'grid' }, PANES), '03-culling');
  assert.equal(topicFor({ module: 'cull' }, PANES), '03-culling');
  assert.equal(topicFor({ module: 'import' }, PANES), '02-import');
  assert.equal(topicFor({ module: 'organize' }, PANES), '05-organize');
  assert.equal(topicFor({ module: 'settings' }, PANES), '01-getting-started#settings');
  assert.equal(topicFor({ module: 'assistant' }, PANES), '06-assistant');
  assert.equal(topicFor({ module: 'some-plugin' }, PANES), '01-getting-started');
  assert.equal(topicFor({ module: '' }, PANES), '01-getting-started');
});

test('route_link_allows_only_help_and_https', () => {
  assert.deepEqual(routeLink('help:03-culling#compare'), { kind: 'help', id: '03-culling#compare' });
  assert.deepEqual(routeLink('help:02-import'), { kind: 'help', id: '02-import' });
  assert.deepEqual(routeLink('https://youtu.be/x'), { kind: 'external', url: 'https://youtu.be/x' });
  for (const bad of ['http://x', 'javascript:alert(1)', 'file:///x', '03-culling.md', '', 'help:', 'mailto:a@b.c']) {
    assert.deepEqual(routeLink(bad), { kind: 'ignore' }, bad);
  }
  assert.deepEqual(routeLink(null), { kind: 'ignore' });
});

test('help locale keys exist', () => {
  const dir = dirname(fileURLToPath(import.meta.url));
  const en = JSON.parse(readFileSync(join(dir, '..', 'locales', 'en.json'), 'utf8'));
  for (const k of ['help.title', 'help.search', 'help.search_empty', 'help.results', 'help.video', 'help.video_hint', 'help.video_failed',
    'help.close', 'help.rail', 'help.prev', 'help.next', 'action.help.open', 'action.help.close']) {
    assert.ok(k in en, k);
  }
});
