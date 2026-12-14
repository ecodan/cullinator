// Left panel (folders, show, filters, automations) and the inspector in the right panel.
import { h, clear } from '../../core/dom.js';
import { t, formatCaptured, formatBytes, formatNumber } from '../../core/i18n.js';
import { state, on, setFilter, mark, score, targetIds, cursorItem } from '../../core/store.js';
import { listAutomations, listEditors, onRegistryChanged } from '../../core/registry.js';
import { keysFor, runAction } from '../../core/actions.js';
import { disclosure, stars, formatCombo, helpButton } from '../../core/ui.js';
import { icon } from '../../core/icons.js';
import { activeFilters, chipText } from '../../core/filters.js';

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
      class: 'trow', 'aria-current': String(current === key), style: { paddingLeft: `${8 + depth * 14}px` }, title: key || state.status.root, 'data-focus': `folder.${key}`,
      onclick: () => setFilter({ folder: key || null }),
    }, h('span', { class: 'name' }, label), h('span', { class: 'count' }, formatNumber(count)));
    return h('div', { class: 'tree' },
      row('', rootName, only ? rootCount : state.items.size, 0),
      [...counts.keys()].sort((a, b) => a.localeCompare(b)).map((key) => row(key, key.split('/').pop(), counts.get(key), key.split('/').length)),
      counts.size ? h('label', { class: 'check', title: t('filter.subfolders_hint') },
        h('input', { type: 'checkbox', checked: !only, 'data-focus': 'folder_only', onchange: (e) => setFilter({ folder_only: !e.target.checked }) }),
        h('span', { class: 'name' }, t('filter.subfolders'))) : null);
  }

  // Marks, cameras and file types: nothing picked shows everything, otherwise photos matching any picked one.
  const picked = (key) => state.filter[key];
  const togglePick = (key, value, on) => {
    const cur = picked(key);
    setFilter({ [key]: on ? [...cur.filter((v) => v !== value), value] : cur.filter((v) => v !== value) });
  };
  const clearLink = (key) => (picked(key).length
    ? h('button', { class: 'link', type: 'button', 'data-focus': `clear.${key}`, onclick: () => setFilter({ [key]: [] }) }, t('filter.clear')) : null);

  // The Marks header shows the same text as the scope bar's marks chip.
  const marksAside = () => {
    const chip = activeFilters(state.filter).find((c) => c.key === 'marks');
    return chip ? chipText(chip, t) : '';
  };

  function marksGroup() {
    const pills = ['unmarked', 'keep', 'dump', 'skip'].map((m) => h('button', {
      class: 'markpill', type: 'button', 'aria-pressed': String(picked('marks').includes(m)), 'data-focus': `mark.${m}`,
      onclick: () => togglePick('marks', m, !picked('marks').includes(m)),
    }, h('span', { class: `mark-dot ${m}` }), h('span', { class: 'name' }, t(`filter.status.${m}`)),
    h('span', { class: 'count' }, formatNumber(state.counts[m] ?? 0))));
    return disclosure({ id: 'library.marks', focusKey: 'disc.marks', title: t('filter.marks'), aside: marksAside(), open: true },
      [h('div', { class: 'markpills', role: 'group', 'aria-label': t('filter.marks') }, pills), clearLink('marks')]);
  }

  function scoreGroup() {
    const v = state.filter.min_score || 0;
    return disclosure({ id: 'library.score', focusKey: 'disc.score', title: t('filter.min_score'), open: true },
      h('div', { class: 'row score-row' },
        stars({ value: v, focusKey: 'star', label: t('filter.min_score'), onChange: (n) => setFilter({ min_score: n }) }),
        h('span', { class: 'muted small' }, v ? t('filter.score_at_least', { score: v }) : t('filter.any_score'))));
  }

  function checkGroup(id, label, key, options) {
    const body = [h('div', { role: 'group', 'aria-label': label }, options.map(([value, text, count]) => h('label', { class: 'check' },
      h('input', { type: 'checkbox', checked: picked(key).includes(value), 'data-focus': `${key}.${value}`, onchange: (e) => togglePick(key, value, e.target.checked) }),
      h('span', { class: 'name', title: text }, text), h('span', { class: 'count' }, formatNumber(count))))), clearLink(key)];
    return disclosure({ id, focusKey: `disc.${key}`, title: label, aside: String(options.length), open: false }, body);
  }

  // Built once and re-attached on every draw, so a rebuild never drops what is being typed.
  const aboutInput = h('input', { type: 'search', placeholder: t('filter.about_hint'), 'aria-label': t('filter.about'),
    onchange: (e) => setFilter({ about: e.target.value.trim() }) });
  // Only this line follows progress, so typing in the search box is never interrupted.
  const recognitionNote = h('span', { class: 'muted small' });
  function drawRecognition() {
    const r = state.recognition;
    recognitionNote.textContent = r.running ? t('filter.about_progress', { done: formatNumber(r.done), total: formatNumber(r.total) }) : t('filter.about_local');
  }

  let typing = false;
  function containsGroup() {
    // Uncommitted text survives a rebuild: only a field that was not being typed in is synced from the filter.
    if (!typing) aboutInput.value = state.filter.about || '';
    return h('div', { class: 'lib-search' }, h('label', { class: 'field' }, h('span', { class: 'lib-label' }, t('filter.about')), aboutInput), recognitionNote);
  }

  function foldersGroup() {
    return disclosure({ id: 'library.folders', focusKey: 'disc.folders', title: t('panel.folders'), open: true }, folderTree());
  }

  function filterGroups() {
    drawRecognition();
    const items = [...state.items.values()];
    const tally = (pick) => { const m = new Map(); for (const i of items) { const v = pick(i); if (v) m.set(v, (m.get(v) || 0) + 1); } return m; };
    const cameras = tally((i) => i.meta && i.meta.model);
    const kinds = tally((i) => i.kind);
    const loose = [];
    if (state.counts.last_import) {
      loose.push(h('label', { class: 'check', title: t('filter.last_import_hint') },
        h('input', { type: 'checkbox', checked: !!state.filter.last_import, 'data-focus': 'last_import', onchange: (e) => setFilter({ last_import: e.target.checked }) }),
        h('span', { class: 'name' }, t('filter.last_import')), h('span', { class: 'count' }, formatNumber(state.counts.last_import))));
    }
    if (state.counts.hidden) {
      loose.push(h('label', { class: 'check' },
        h('input', { type: 'checkbox', checked: state.filter.hidden !== 'leave_out', 'data-focus': 'hidden', onchange: (e) => setFilter({ hidden: e.target.checked ? 'include' : 'leave_out' }) }),
        h('span', { class: 'name' }, t('filter.hidden')), h('span', { class: 'count' }, formatNumber(state.counts.hidden))));
    }
    const kindOptions = ['raw', 'jpeg', 'heic'].filter((k) => kinds.has(k)).map((k) => [k, t(`filter.kind.${k}`), kinds.get(k)]);
    return [
      state.status.analysis_available ? containsGroup() : null,
      foldersGroup(),
      marksGroup(),
      scoreGroup(),
      loose.length ? h('div', { class: 'lib-group' }, loose) : null,
      cameras.size ? checkGroup('library.camera', t('filter.camera'), 'cameras', [...cameras.keys()].sort().map((c) => [c, c, cameras.get(c)])) : null,
      kindOptions.length ? checkGroup('library.kind', t('filter.kind'), 'kinds', kindOptions) : null,
    ].filter(Boolean);
  }

  function draw() {
    // A rebuild must not take keyboard focus away from a pill or checkbox the user just used.
    // Clearing detaches the focused node (which blurs it), so note focus and the caret first.
    const active = document.activeElement;
    const inPanel = !!active && container.contains(active);
    const focused = inPanel ? active.getAttribute('data-focus') : null;
    typing = inPanel && active === aboutInput;
    const caret = typing ? [aboutInput.selectionStart, aboutInput.selectionEnd] : null;
    clear(container);
    if (!state.status.open) return;
    container.append(...filterGroups().map((g) => (g.classList.contains('disclosure-section') ? h('div', { class: 'lib-group' }, g) : g)));
    const autos = listAutomations();
    if (autos.length) {
      container.append(h('div', { class: 'section' }, h('h2', {}, t('panel.automations')),
        autos.map((a) => h('button', { class: 'btn', onclick: () => runAction(`automation.${a.id}`) }, t(a.title) + keyHint(`automation.${a.id}`)))));
    }
    if (typing && aboutInput.isConnected) { aboutInput.focus(); aboutInput.setSelectionRange(caret[0], caret[1]); }
    else if (focused) {
      const all = [...container.querySelectorAll('[data-focus]')];
      let el = all.find((n) => n.getAttribute('data-focus') === focused);
      // A Clear link vanishes once its list is empty; fall back to the first control of that list.
      if (!el && focused.startsWith('clear.')) {
        const prefix = { marks: 'mark.', cameras: 'cameras.', kinds: 'kinds.' }[focused.slice(6)];
        el = all.find((n) => prefix && n.getAttribute('data-focus').startsWith(prefix));
      }
      if (el) el.focus();
    }
  }

  const off = [on('items', draw), on('order', draw), on('opened', draw), on('progress', drawRecognition), onRegistryChanged(draw)];
  draw();
  return () => off.forEach((f) => f());
}

// Keyboard focus survives a rebuild: note the focused control's data-focus key before clearing,
// and focus the control carrying the same key afterwards.
function captureFocus(container) {
  const active = document.activeElement;
  const key = active && container.contains(active) ? active.getAttribute('data-focus') : null;
  return () => {
    if (!key) return;
    const el = [...container.querySelectorAll('[data-focus]')].find((n) => n.getAttribute('data-focus') === key);
    if (el) el.focus();
  };
}

const MARK_ICONS = { keep: 'check', dump: 'x', skip: 'skip' };

export function renderDetails(container) {
  const hint = (id) => { const k = keysFor(id)[0]; return k ? ` (${formatCombo(k)})` : ''; };

  function header(items, item) {
    if (items.length > 1) {
      const names = items.slice(0, 3).map((i) => i.name.replace(/\.[^.]*$/, '')).join(', ') + (items.length > 3 ? ', …' : '');
      return h('div', { class: 'insp-head' }, h('b', { class: 'insp-name' }, t('inspector.selected', { n: items.length })),
        h('span', { class: 'insp-sub', title: names }, names));
    }
    if (!item) return h('div', { class: 'insp-head' }, h('span', { class: 'insp-sub' }, t('viewer.nothing')));
    const m = item.meta || {};
    const camera = [m.make, m.model].filter(Boolean).join(' ').replace(/^(\S+) CORPORATION /i, '$1 ');
    const sub = [camera, m.lens, m.exposure && t('details.seconds', { value: m.exposure }), m.f_number && `f/${Number(m.f_number.toFixed(1))}`, m.iso && `ISO ${m.iso}`]
      .filter(Boolean).join(' · ');
    return h('div', { class: 'insp-head' }, h('b', { class: 'insp-name', title: item.name }, item.name),
      sub ? h('span', { class: 'insp-sub', title: sub }, sub) : null,
      item.meta && item.meta.error ? h('div', { class: 'notice' }, t('details.unreadable', { error: item.meta.error })) : null,
      item.pending ? h('div', { class: 'notice' }, t('details.pending')) : null);
  }

  function infoRows(item) {
    const m = item.meta || {};
    return [
      [t('details.captured'), formatCaptured(m.captured)],
      [t('details.camera'), [m.make, m.model].filter(Boolean).join(' ').replace(/^(\S+) CORPORATION /i, '$1 ')],
      [t('details.lens'), m.lens],
      [t('details.exposure'), [m.exposure && t('details.seconds', { value: m.exposure }), m.f_number && `f/${Number(m.f_number.toFixed(1))}`, m.iso && `ISO ${m.iso}`].filter(Boolean).join(' · ')],
      [t('details.focal'), m.focal_mm && t('details.mm', { value: Number(m.focal_mm.toFixed(1)) })],
      [t('details.preview'), m.width ? `${m.width} × ${m.height}` : ''],
      [t('details.file'), `${formatBytes(item.size)}${item.paired ? ` · ${t('details.paired')}` : ''}`],
      [t('details.folder'), item.folder || '/'],
    ].filter(([, v]) => v);
  }

  function draw() {
    const restore = captureFocus(container);
    clear(container);
    if (!state.status.open) return;
    const ids = targetIds();
    const items = ids.map((id) => state.items.get(id)).filter(Boolean);
    const item = items.length === 1 ? items[0] : cursorItem();
    const many = items.length > 1;
    container.append(header(items, many ? null : item));
    if (!items.length && !item) return;

    const pressed = (m) => items.length > 0 && items.every((i) => i.mark === m);
    const markBtn = (m) => {
      const action = `mark.${m}`;
      const k = keysFor(action)[0];
      return h('button', {
        class: `btn mk ${m}${pressed(m) ? ' on' : ''}`, type: 'button', 'aria-pressed': String(pressed(m)), 'data-focus': `insp.mark.${m}`,
        title: t(`mark.action.${m}`) + (k ? ` (${formatCombo(k)})` : ''), onclick: () => mark(m),
      }, icon(MARK_ICONS[m], { size: 14 }), h('span', null, t(`mark.action.${m}`)));
    };
    const shared = items.length && items.every((i) => i.score === items[0].score) ? items[0].score : 0;
    container.append(h('div', { class: 'insp-sec' },
      h('div', { class: 'markbtns', role: 'group', 'aria-label': t('inspector.mark') }, markBtn('keep'), markBtn('dump'), markBtn('skip')),
      h('div', { class: 'insp-score' }, h('span', { class: 'muted small' }, t('details.score')),
        stars({ value: shared, focusKey: 'insp.star', label: t('details.score'), onChange: (n) => score(n) }))));

    if (item && !many) {
      const rows = infoRows(item);
      container.append(h('div', { class: 'insp-sec' }, disclosure({ id: 'inspector.info', focusKey: 'insp.disc.info', title: t('inspector.info'), open: true },
        h('dl', { class: 'meta' }, rows.map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)])))));
    }

    const editors = listEditors();
    const body = [];
    if (editors.length) {
      for (const ed of editors) {
        // A lone editor's title would repeat the disclosure's.
        const box = h('div', { class: 'insp-editor' }, editors.length > 1 ? h('div', { class: 'insp-editor-title' }, t(ed.title)) : null);
        try { ed.render(box, { ids, items }); } catch (e) { box.append(h('div', { class: 'conflict' }, e.message)); }
        body.push(box);
      }
    } else {
      body.push(h('div', { class: 'placeholder-box' }, t('details.edits_later')));
    }
    // The "?" sits beside the closed header (a button can't hold another button), so it shows without expanding.
    container.append(h('div', { class: 'insp-sec insp-sec-help' },
      disclosure({ id: 'inspector.edits', focusKey: 'insp.disc.edits', title: t('inspector.edits'), open: false }, body),
      h('div', { class: 'insp-sec-helpbtn' }, helpButton('edits'))));
    restore();
  }

  const off = [on('cursor', draw), on('marks', draw), on('items', draw), on('order', draw), on('view', draw), on('opened', draw), onRegistryChanged(draw)];
  draw();
  return () => off.forEach((f) => f());
}
