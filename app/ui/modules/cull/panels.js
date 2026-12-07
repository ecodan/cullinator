// Left panel (folders, show, filters, automations) and the Details tab of the right panel.
import { h, clear } from '../../core/dom.js';
import { t, formatCaptured, formatBytes, formatNumber } from '../../core/i18n.js';
import { state, on, setFilter, mark, score, targetIds, cursorItem } from '../../core/store.js';
import { listAutomations, listEditors, onRegistryChanged } from '../../core/registry.js';
import { keysFor, runAction } from '../../core/actions.js';

const keyHint = (id) => { const k = keysFor(id)[0]; return k ? ` (${k})` : ''; };

export function renderLeft(container) {
  function folderTree() {
    const only = !!state.filter.folder_only;
    const counts = new Map();
    let rootCount = 0;
    for (const item of state.items.values()) {
      const parts = item.folder ? item.folder.split('/') : [];
      if (!parts.length) rootCount += 1;
      // Each folder counts the photos below it, or only those directly in it.
      for (let i = 1; i <= parts.length; i++) {
        if (only && i !== parts.length) { const k = parts.slice(0, i).join('/'); if (!counts.has(k)) counts.set(k, 0); continue; }
        const key = parts.slice(0, i).join('/');
        counts.set(key, (counts.get(key) || 0) + 1);
      }
    }
    const current = state.filter.folder || '';
    const rootName = state.status.root ? state.status.root.split('/').filter(Boolean).pop() : '';
    const row = (key, label, count, depth) => h('button', {
      'aria-current': String(current === key), style: { paddingLeft: `${8 + depth * 14}px` }, title: key || state.status.root,
      onclick: () => setFilter({ folder: key || null }),
    }, h('span', { class: 'name' }, label), h('span', { class: 'count' }, formatNumber(count)));
    return h('div', { class: 'tree' },
      row('', rootName, only ? rootCount : state.items.size, 0),
      [...counts.keys()].sort((a, b) => a.localeCompare(b)).map((key) => row(key, key.split('/').pop(), counts.get(key), key.split('/').length)),
      counts.size ? h('label', { class: 'check', title: t('filter.subfolders_hint') },
        h('input', { type: 'checkbox', checked: !only, onchange: (e) => setFilter({ folder_only: !e.target.checked }) }),
        h('span', { class: 'name' }, t('filter.subfolders'))) : null);
  }

  // Tick boxes: nothing ticked shows everything, otherwise photos matching any ticked box.
  function checks(label, key, options) {
    const picked = state.filter[key];
    const toggle = (value, onNow) => setFilter({ [key]: onNow ? [...picked.filter((v) => v !== value), value] : picked.filter((v) => v !== value) });
    return h('div', { class: 'section' },
      h('div', { class: 'row' }, h('h2', { class: 'grow' }, label),
        picked.length ? h('button', { class: 'link', onclick: () => setFilter({ [key]: [] }) }, t('filter.clear')) : null),
      h('div', { role: 'group', 'aria-label': label }, options.map(([value, text, count]) => h('label', { class: 'check' },
        h('input', { type: 'checkbox', checked: picked.includes(value), onchange: (e) => toggle(value, e.target.checked) }),
        h('span', { class: 'name' }, text), h('span', { class: 'count' }, formatNumber(count))))),
      h('div', { class: 'muted small' }, t(picked.length ? 'filter.showing_some' : 'filter.showing_all')));
  }

  // Only this line follows progress, so typing in the search box is never interrupted.
  const recognitionNote = h('span', { class: 'muted small' });
  function drawRecognition() {
    const r = state.recognition;
    recognitionNote.textContent = r.running ? t('filter.about_progress', { done: formatNumber(r.done), total: formatNumber(r.total) }) : t('filter.about_local');
  }

  function filterGroups() {
    drawRecognition();
    const items = [...state.items.values()];
    const tally = (pick) => { const m = new Map(); for (const i of items) { const v = pick(i); if (v) m.set(v, (m.get(v) || 0) + 1); } return m; };
    const cameras = tally((i) => i.meta && i.meta.model);
    const kinds = tally((i) => i.kind);
    const out = [
      state.status.analysis_available ? h('div', { class: 'section' }, h('label', { class: 'field' }, h('h2', {}, t('filter.about')),
        h('input', { type: 'search', value: state.filter.about, placeholder: t('filter.about_hint'),
          onchange: (e) => setFilter({ about: e.target.value.trim() }) }),
        recognitionNote)) : null,
      checks(t('filter.show'), 'marks', ['unmarked', 'keep', 'dump', 'skip'].map((m) => [m, t(`filter.status.${m}`), state.counts[m] ?? 0])),
      h('div', { class: 'section' }, h('label', { class: 'field' }, h('h2', {}, t('filter.min_score')),
        h('select', { onchange: (e) => setFilter({ min_score: Number(e.target.value) }) },
          [['0', t('filter.any')], ...[1, 2, 3, 4, 5].map((n) => [String(n), t('filter.score_at_least', { score: n })])]
            .map(([v, text]) => h('option', { value: v, selected: String(state.filter.min_score) === v }, text))))),
    ];
    if (state.counts.last_import) {
      out.push(h('div', { class: 'section' }, h('label', { class: 'check', title: t('filter.last_import_hint') },
        h('input', { type: 'checkbox', checked: !!state.filter.last_import, onchange: (e) => setFilter({ last_import: e.target.checked }) }),
        h('span', { class: 'name' }, t('filter.last_import')), h('span', { class: 'count' }, formatNumber(state.counts.last_import)))));
    }
    if (state.counts.hidden) {
      out.push(h('div', { class: 'section' }, h('label', { class: 'check' },
        h('input', { type: 'checkbox', checked: state.filter.hidden !== 'leave_out', onchange: (e) => setFilter({ hidden: e.target.checked ? 'include' : 'leave_out' }) }),
        h('span', { class: 'name' }, t('filter.hidden')), h('span', { class: 'count' }, formatNumber(state.counts.hidden)))));
    }
    if (cameras.size) out.push(checks(t('filter.camera'), 'cameras', [...cameras.keys()].sort().map((c) => [c, c, cameras.get(c)])));
    out.push(checks(t('filter.kind'), 'kinds', ['raw', 'jpeg', 'heic'].filter((k) => kinds.has(k)).map((k) => [k, t(`filter.kind.${k}`), kinds.get(k)])));
    return out.filter(Boolean);
  }

  function draw() {
    clear(container);
    if (!state.status.open) return;
    container.append(
      h('div', { class: 'section' }, h('h2', {}, t('panel.folders')), folderTree()),
      ...filterGroups(),
    );
    const autos = listAutomations();
    if (autos.length) {
      container.append(h('div', { class: 'section' }, h('h2', {}, t('panel.automations')),
        autos.map((a) => h('button', { class: 'btn', onclick: () => runAction(`automation.${a.id}`) }, t(a.title) + keyHint(`automation.${a.id}`)))));
    }
  }

  const off = [on('items', draw), on('order', draw), on('opened', draw), on('progress', drawRecognition)];
  onRegistryChanged(draw);
  draw();
  return () => off.forEach((f) => f());
}

export function renderDetails(container) {
  function draw() {
    clear(container);
    if (!state.status.open) return;
    const ids = targetIds();
    const items = ids.map((id) => state.items.get(id)).filter(Boolean);
    const item = items.length === 1 ? items[0] : cursorItem();
    const many = items.length > 1;
    const marks = new Set(items.map((i) => i.mark));
    const scores = new Set(items.map((i) => i.score));
    const markBtn = (m, action) => h('button', {
      class: `btn ${m}${marks.size === 1 && marks.has(m) ? ' on' : ''}`, 'aria-pressed': String(marks.size === 1 && marks.has(m)), onclick: () => mark(m),
    }, t(`mark.action.${m}`) + keyHint(action));
    container.append(h('div', { class: 'section' },
      h('h2', {}, many ? t('details.mark_many', { count: items.length }) : t('details.mark')),
      h('div', { class: 'markrow' }, markBtn('keep', 'mark.keep'), markBtn('dump', 'mark.dump'), markBtn('skip', 'mark.skip')),
      h('div', { class: 'row scorerow', role: 'group', 'aria-label': t('details.score') }, t('details.score'),
        [1, 2, 3, 4, 5].map((n) => h('button', {
          class: `btn${scores.size === 1 && scores.has(n) ? ' on' : ''}`, 'aria-pressed': String(scores.size === 1 && scores.has(n)), onclick: () => score(scores.size === 1 && scores.has(n) ? 0 : n),
        }, String(n))))));
    if (item && !many) {
      const m = item.meta || {};
      const rows = [
        [t('details.captured'), formatCaptured(m.captured)],
        [t('details.camera'), [m.make, m.model].filter(Boolean).join(' ').replace(/^(\S+) CORPORATION /i, '$1 ')],
        [t('details.lens'), m.lens],
        [t('details.exposure'), [m.exposure && t('details.seconds', { value: m.exposure }), m.f_number && `f/${Number(m.f_number.toFixed(1))}`, m.iso && `ISO ${m.iso}`].filter(Boolean).join(' · ')],
        [t('details.focal'), m.focal_mm && t('details.mm', { value: Number(m.focal_mm.toFixed(1)) })],
        [t('details.preview'), m.width ? `${m.width} × ${m.height}` : ''],
        [t('details.file'), `${formatBytes(item.size)}${item.paired ? ` · ${t('details.paired')}` : ''}`],
        [t('details.folder'), item.folder || '/'],
      ].filter(([, v]) => v);
      container.append(h('div', { class: 'section' },
        h('h2', {}, t('details.photo')),
        h('div', { style: { fontWeight: '600', overflowWrap: 'anywhere' } }, item.name),
        item.meta && item.meta.error ? h('div', { class: 'notice' }, t('details.unreadable', { error: item.meta.error })) : null,
        item.pending ? h('div', { class: 'notice' }, t('details.pending')) : null,
        h('dl', { class: 'meta' }, rows.map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)]))));
    }
    const editors = listEditors();
    const editSection = h('div', { class: 'section' }, h('h2', {}, t('details.edits')));
    if (editors.length) {
      for (const ed of editors) {
        const box = h('div', { class: 'section' }, h('div', { style: { fontWeight: '600' } }, t(ed.title)));
        try { ed.render(box, { ids, items }); } catch (e) { box.append(h('div', { class: 'conflict' }, e.message)); }
        editSection.append(box);
      }
    } else {
      editSection.append(h('div', { class: 'placeholder-box' }, t('details.edits_later')));
    }
    container.append(editSection);
  }

  const off = [on('cursor', draw), on('marks', draw), on('items', draw), on('order', draw), on('view', draw), on('opened', draw)];
  onRegistryChanged(draw);
  draw();
  return () => off.forEach((f) => f());
}
