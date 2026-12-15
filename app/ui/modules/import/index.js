// Import: copy photos from a card or folder into a working folder, renamed and verified.
// The core does everything (scan, plan, copy, prove); this screen collects the choices, shows
// the plan before anything is written, and reports what happened.
import { helpButton } from '../../core/ui.js';
import { h, clear } from '../../core/dom.js';
import { t, formatBytes, formatNumber } from '../../core/i18n.js';
import { registerModule } from '../../core/registry.js';
import { call } from '../../core/backend.js';
import { state, on, saveSettings, setFilter } from '../../core/store.js';
import { pickPath, openPath, toast } from '../../core/shell.js';

const DEFAULT_PATTERN = '{cam}_{date}_{time}';
const imp = {
  loaded: false, sources: [], source: null, scanning: false, scanned: 0, summary: null, scanError: null,
  dest: '', also: '', pattern: DEFAULT_PATTERN, subfolder: '', text: '', template: '', conflict: 'skip',
  codes: {}, shifts: {}, creator: '', rights: '', description: '', keywords: '',
  copyOther: true, verifySource: false, manifest: false,
  plan: null, planning: false, only: '', running: false, progress: null, outcome: null, error: null,
};

function loadFromSettings() {
  if (imp.loaded) return;
  const s = state.settings;
  imp.loaded = true;
  imp.dest = s.import_dest || '';
  imp.also = s.import_also || '';
  imp.pattern = s.import_pattern || DEFAULT_PATTERN;
  imp.subfolder = s.import_subfolder || '';
  imp.text = s.import_text || '';
  imp.codes = { ...(s.camera_codes || {}) };
  imp.creator = s.copyright_creator || '';
  imp.rights = s.copyright_rights || '';
  imp.copyOther = s.import_copy_other !== false;
  imp.verifySource = !!s.import_verify_source;
  imp.manifest = !!s.import_manifest;
}

/** "+00:05:00", "-1:00:00", "90" to seconds; null when it is not a time. */
export function parseShift(text) {
  const m = /^\s*([+-]?)(\d+(?::\d+){0,2})\s*$/.exec(text || '');
  if (!m) return null;
  const secs = m[2].split(':').reduce((a, p) => a * 60 + Number(p), 0);
  return (m[1] === '-' ? -1 : 1) * secs;
}

function options() {
  const shifts = {};
  for (const [k, v] of Object.entries(imp.shifts)) { const n = parseShift(v); if (n) shifts[k] = n; }
  const codes = {};
  for (const [k, v] of Object.entries(imp.codes)) if (v && v.trim()) codes[k] = v.trim();
  return {
    dest: imp.dest, also: imp.also || null, pattern: imp.pattern, subfolder: imp.subfolder, text: imp.text, on_conflict: imp.conflict,
    shifts, codes, creator: imp.creator, rights: imp.rights, description: imp.description,
    keywords: imp.keywords.split(',').map((k) => k.trim()).filter(Boolean),
    copy_other: imp.copyOther, verify_source: imp.verifySource, manifest: imp.manifest,
  };
}

let view = null; // the mounted screen, when there is one

function onImportEvent(ev) {
  if (ev.type === 'import_scan') {
    imp.scanned = ev.done;
    if (view) view.drawSummary();
  } else if (ev.type === 'import_scan_done') {
    imp.scanning = false;
    if (ev.error) imp.scanError = ev.error; else { imp.summary = ev.summary; imp.plan = null; }
    if (view) { view.drawAll(); if (imp.summary) view.replan(); }
  } else if (ev.type === 'import_progress') {
    imp.progress = ev;
    if (view) view.drawRun();
  } else if (ev.type === 'import_done') {
    imp.running = false;
    if (ev.error) imp.error = ev.error; else imp.outcome = ev.outcome;
    if (view) { view.drawAll(); view.replan(); }
  }
}

/** Append children, skipping the nulls (append(null) would print "null"). */
function fill(el, ...kids) {
  el.append(...kids.flat(Infinity).filter((k) => k != null && k !== false));
  return el;
}

function mount(host) {
  loadFromSettings();
  const page = h('div', { class: 'page import' });
  host.main.append(page);
  host.toolbarEnd.append(helpButton('import'));
  let planTimer = null;
  let runConfirmed = false;

  async function loadSources() {
    try { imp.sources = (await call('import_sources')).sources; } catch { imp.sources = []; }
  }

  async function startScan(path) {
    imp.source = path; imp.summary = null; imp.plan = null; imp.outcome = null; imp.error = null; imp.scanError = null;
    imp.scanning = true; imp.scanned = 0; imp.shifts = {};
    drawAll();
    try { await call('import_scan', { source: path }); } catch (e) { imp.scanning = false; imp.scanError = e.message; drawAll(); }
  }

  function replanSoon() {
    clearTimeout(planTimer);
    planTimer = setTimeout(replan, 250);
  }

  async function replan() {
    if (!imp.summary || imp.running) return;
    if (!imp.dest) { imp.plan = { problems: [], counts: null, rows: [], bytes: 0, need_dest: true }; drawPlan(); return; }
    imp.planning = true;
    try {
      imp.plan = await call('import_plan', { options: options(), limit: 200, only: imp.only || null });
    } catch (e) { imp.plan = { problems: [e.message], counts: null, rows: [], bytes: 0 }; }
    imp.planning = false;
    drawPlan();
  }

  async function chooseDest(which) {
    const p = await pickPath();
    if (!p) return;
    imp[which] = p;
    drawAll();
    replan();
  }

  async function run() {
    const o = options();
    const conflicts = imp.plan && imp.plan.counts ? imp.plan.counts.conflicts : 0;
    if (imp.conflict === 'overwrite' && conflicts && !runConfirmed) {
      if (!(await confirmOverwrite(conflicts))) return;
    }
    imp.running = true; imp.outcome = null; imp.error = null; imp.progress = null;
    drawAll();
    try { await call('import_run', { options: o }); } catch (e) { imp.running = false; imp.error = e.message; drawAll(); }
  }

  function confirmOverwrite(count) {
    return new Promise((resolve) => {
      const done = (v) => { dlg.close(); dlg.remove(); resolve(v); };
      const dlg = h('dialog', { oncancel: () => done(false) },
        h('div', { class: 'section' },
          h('h2', {}, t('import.overwrite.title')),
          h('p', {}, t('import.overwrite.body', { count: formatNumber(count) })),
          h('div', { class: 'row', style: { justifyContent: 'flex-end' } },
            h('button', { class: 'btn', onclick: () => done(false) }, t('common.cancel')),
            h('button', { class: 'btn primary', onclick: () => done(true) }, t('import.overwrite.confirm')))));
      document.body.append(dlg);
      dlg.showModal();
    });
  }

  // ---- left: sources ----
  function drawSources() {
    const left = clear(host.left);
    fill(left, h('div', { class: 'section' },
      h('div', { class: 'row' }, h('h2', { class: 'grow' }, t('import.sources')),
        h('button', { class: 'link', onclick: async () => { await loadSources(); drawSources(); } }, t('import.refresh'))),
      imp.sources.length ? imp.sources.map((s) => h('button', {
        class: 'btn source', 'aria-pressed': String(imp.source === s.path), onclick: () => startScan(s.path), title: s.path,
      }, h('span', { class: 'name' }, s.name), h('span', { class: 'muted small' }, t('import.card_free', { free: formatBytes(s.free) }))))
        : h('p', { class: 'muted small' }, t('import.no_cards')),
      h('button', { class: 'btn', onclick: async () => { const p = await pickPath(); if (p) startScan(p); } }, t('import.choose_folder')),
      imp.source && !imp.sources.some((s) => s.path === imp.source) ? h('p', { class: 'muted small', title: imp.source }, imp.source) : null));
  }

  // ---- main ----
  const summaryBox = h('div', { class: 'card' });
  const destBox = h('div', { class: 'card' });
  const namesBox = h('div', { class: 'card' });
  const camerasBox = h('div', { class: 'card' });
  const metaBox = h('div', { class: 'card' });
  const planBox = h('div', { class: 'card' });
  const runBox = h('div', { class: 'card' });

  function drawSummary() {
    clear(summaryBox);
    fill(summaryBox, h('h2', {}, t('import.source')));
    if (!imp.source) { fill(summaryBox, h('p', { class: 'muted' }, t('import.pick_source'))); return; }
    if (imp.scanning) { fill(summaryBox, h('p', {}, t('import.scanning', { count: formatNumber(imp.scanned) }))); return; }
    if (imp.scanError) { fill(summaryBox, h('div', { class: 'notice', role: 'alert' }, imp.scanError)); return; }
    const s = imp.summary;
    if (!s) return;
    const kinds = Object.entries(s.kinds).map(([k, n]) => `${formatNumber(n)} ${t(`import.kind.${k}`)}`).join(' · ');
    fill(summaryBox, 
      h('div', { class: 'muted small', title: s.source }, s.source),
      h('p', {}, t('import.found', { photos: formatNumber(s.groups), other: formatNumber(s.other), size: formatBytes(s.bytes) })),
      kinds ? h('p', { class: 'muted' }, kinds) : null,
      s.no_capture_time ? h('p', { class: 'notice' }, t('import.no_time', { count: formatNumber(s.no_capture_time) })) : null);
  }

  function pathRow(label, which, optional) {
    return h('div', { class: 'field' }, h('span', {}, label),
      h('div', { class: 'row' },
        h('input', { type: 'text', class: 'grow', value: imp[which], placeholder: optional ? t('import.also_none') : t('import.dest_none'), 'aria-label': label,
          onchange: (e) => { imp[which] = e.target.value.trim(); replanSoon(); } }),
        h('button', { class: 'btn', onclick: () => chooseDest(which) }, t('import.choose')),
        optional && imp[which] ? h('button', { class: 'btn', onclick: () => { imp.also = ''; drawAll(); replan(); } }, t('import.clear')) : null));
  }

  function drawDest() {
    clear(destBox);
    fill(destBox, h('h2', {}, t('import.destination')), pathRow(t('import.dest'), 'dest', false), pathRow(t('import.also'), 'also', true));
  }

  function drawNames() {
    clear(namesBox);
    const text = (label, key, hint) => h('label', { class: 'field' }, h('span', {}, label),
      h('input', { type: 'text', value: imp[key], class: 'mono', onchange: (e) => { imp[key] = e.target.value; replanSoon(); } }),
      hint ? h('span', { class: 'muted small' }, hint) : null);
    const templates = state.settings.import_templates || [];
    const chosen = templates.find((x) => x.name === imp.template);
    const apply = (name) => {
      imp.template = name;
      const x = templates.find((y) => y.name === name);
      if (x) { imp.pattern = x.pattern; imp.subfolder = x.subfolder; imp.text = x.text; }
      drawNames(); replanSoon();
    };
    const saveTemplate = () => {
      const name = (imp.template || '').trim();
      if (!name) return;
      const entry = { name, pattern: imp.pattern, subfolder: imp.subfolder, text: imp.text };
      saveSettings({ import_templates: [...templates.filter((x) => x.name !== name), entry] });
      imp.template = name; drawNames();
    };
    const dirty = chosen && (chosen.pattern !== imp.pattern || chosen.subfolder !== imp.subfolder || chosen.text !== imp.text);
    fill(namesBox, h('h2', {}, t('import.names')),
      h('div', { class: 'field' }, h('span', {}, t('import.template')),
        h('div', { class: 'row' },
          h('select', { class: 'grow', 'aria-label': t('import.template'), onchange: (e) => apply(e.target.value) },
            h('option', { value: '' }, t('import.template_none')),
            templates.map((x) => h('option', { value: x.name, selected: x.name === imp.template }, x.name))),
          h('input', { type: 'text', value: imp.template, placeholder: t('import.template_name'), 'aria-label': t('import.template_name'), oninput: (e) => { imp.template = e.target.value; } }),
          h('button', { class: 'btn', onclick: saveTemplate }, dirty ? t('import.template_update') : t('import.template_save')),
          chosen ? h('button', { class: 'btn', onclick: () => { saveSettings({ import_templates: templates.filter((x) => x.name !== chosen.name) }); imp.template = ''; drawNames(); } }, t('import.template_delete')) : null)),
      text(t('import.pattern'), 'pattern', t('import.pattern_hint')),
      text(t('import.subfolder'), 'subfolder', t('import.subfolder_hint')),
      text(t('import.text'), 'text', t('import.text_hint')),
      h('label', { class: 'field' }, h('span', {}, t('import.conflict')),
        h('select', { onchange: (e) => { imp.conflict = e.target.value; replanSoon(); } },
          ['skip', 'keep-both', 'overwrite'].map((v) => h('option', { value: v, selected: imp.conflict === v }, t(`import.conflict.${v}`)))),
        h('span', { class: 'muted small' }, t('import.conflict_hint'))));
  }

  function drawCameras() {
    clear(camerasBox);
    const bodies = imp.summary ? imp.summary.bodies : [];
    if (!bodies.length) return;
    fill(camerasBox, h('h2', {}, t('import.cameras')),
      h('table', { class: 'keys' },
        h('thead', {}, h('tr', {}, h('th', {}, t('import.camera')), h('th', {}, t('import.count')), h('th', {}, t('import.code')), h('th', {}, t('import.shift')))),
        h('tbody', {}, bodies.map((b) => {
          const shiftText = imp.shifts[b.key] || '';
          const bad = shiftText && parseShift(shiftText) === null;
          return h('tr', {},
            h('td', {}, [b.model || t('import.unknown_camera'), b.serial ? ` · ${b.serial}` : ''].join('')),
            h('td', {}, formatNumber(b.count)),
            h('td', {}, h('input', { type: 'text', value: imp.codes[b.key] || '', placeholder: t('import.code_auto'), size: 6, 'aria-label': t('import.code'),
              onchange: (e) => { imp.codes[b.key] = e.target.value; saveSettings({ camera_codes: { ...state.settings.camera_codes, [b.key]: e.target.value.trim() } }); replanSoon(); } })),
            h('td', {}, h('input', { type: 'text', value: shiftText, placeholder: '+00:00:00', size: 10, 'aria-label': t('import.shift'), 'aria-invalid': bad ? 'true' : null,
              onchange: (e) => { imp.shifts[b.key] = e.target.value; drawCameras(); replanSoon(); } })));
        }))),
      h('p', { class: 'muted small' }, t('import.shift_hint')));
  }

  function drawMeta() {
    clear(metaBox);
    const text = (label, key) => h('label', { class: 'field' }, h('span', {}, label),
      h('input', { type: 'text', value: imp[key], onchange: (e) => { imp[key] = e.target.value; } }));
    const check = (label, key, hint) => h('label', { class: 'check', title: hint }, h('input', { type: 'checkbox', checked: imp[key], onchange: (e) => { imp[key] = e.target.checked; replanSoon(); } }), h('span', { class: 'name' }, label));
    fill(metaBox, h('h2', {}, t('import.metadata')), h('p', { class: 'muted small' }, t('import.metadata_hint')),
      text(t('import.creator'), 'creator'), text(t('import.rights'), 'rights'), text(t('import.description'), 'description'), text(t('import.keywords'), 'keywords'),
      h('h2', {}, t('import.options')),
      check(t('import.copy_other'), 'copyOther', t('import.copy_other_hint')),
      check(t('import.verify_source'), 'verifySource', t('import.verify_source_hint')),
      check(t('import.manifest'), 'manifest', t('import.manifest_hint')));
  }

  function drawPlan() {
    clear(planBox);
    if (!imp.summary) return;
    fill(planBox, h('h2', {}, t('import.preview')));
    const p = imp.plan;
    if (!p) { fill(planBox, h('p', { class: 'muted' }, t('import.planning'))); drawRun(); return; }
    if (p.need_dest) { fill(planBox, h('p', { class: 'muted' }, t('import.need_dest'))); drawRun(); return; }
    for (const problem of p.problems || []) fill(planBox, h('div', { class: 'conflict', role: 'alert' }, problem));
    const c = p.counts;
    if (c) {
      fill(planBox, h('p', {}, t('import.plan_counts', { total: formatNumber(c.groups), new: formatNumber(c.new), there: formatNumber(c.already_there), conflicts: formatNumber(c.conflicts), other: formatNumber(c.other_files), size: formatBytes(p.bytes) })));
      fill(planBox, h('div', { class: 'row' },
        h('label', { class: 'row' }, h('span', { class: 'muted' }, t('import.show')),
          h('select', { onchange: (e) => { imp.only = e.target.value; replan(); } },
            ['', 'new', 'already_there', 'conflict', 'no_capture_time', 'kept_both'].map((v) => h('option', { value: v, selected: imp.only === v }, t(`import.filter.${v || 'all'}`))))),
        h('span', { class: 'muted small' }, t('import.shown', { shown: formatNumber(p.shown), total: formatNumber(c.groups) }))));
      fill(planBox, h('table', { class: 'keys plan' },
        h('tbody', {}, p.rows.map((r) => h('tr', { class: `st-${r.status}` },
          h('td', { class: 'mono name', title: r.from }, r.from.split('/').pop()),
          h('td', { class: 'mono name', title: r.to }, r.to),
          h('td', {}, [t(`import.status.${r.status}`), ...r.flags.map((f) => t(`import.flag.${f}`)), r.sidecar_conflict ? t('import.flag.sidecar_exists') : null].filter(Boolean).join(' · ')))))));
    }
    drawRun();
  }

  function drawRun() {
    clear(runBox);
    if (!imp.summary) return;
    const p = imp.plan;
    const c = p && p.counts;
    const nothing = !c || (c.new === 0 && !(imp.conflict === 'overwrite' && c.conflicts) && !c.other_files);
    if (imp.running) {
      const pr = imp.progress;
      fill(runBox, h('h2', {}, t('import.copying')),
        h('progress', { max: pr ? pr.bytes_total || pr.total : 1, value: pr ? (pr.bytes_total ? pr.bytes_done : pr.done) : 0 }),
        h('div', { class: 'muted small' }, pr ? t('import.progress', { done: formatNumber(pr.done), total: formatNumber(pr.total), name: pr.name.split('/').pop() }) : t('import.starting')),
        h('button', { class: 'btn', onclick: () => call('import_cancel') }, t('import.cancel')));
      return;
    }
    fill(runBox, h('div', { class: 'row' },
      h('button', { class: 'btn primary big', disabled: !c || (p.problems || []).length > 0 || !imp.dest || nothing, onclick: run },
        c ? t('import.run', { count: formatNumber(c.new + (imp.conflict === 'overwrite' ? c.conflicts : 0)) }) : t('import.run_plain')),
      h('span', { class: 'muted small' }, t('import.never_erases'))));
    if (imp.error) fill(runBox, h('div', { class: 'conflict', role: 'alert' }, imp.error));
    if (imp.outcome) {
      const o = imp.outcome, m = o.main;
      const card = imp.sources.find((s) => s.path === imp.source);
      fill(runBox, h('h2', {}, t('import.result')),
        h('p', {}, t('import.result_counts', { imported: formatNumber(m.imported), there: formatNumber(m.already_there), skipped: formatNumber(m.skipped), both: formatNumber(m.kept_both), over: formatNumber(m.overwritten), failed: formatNumber(m.failed.length) })),
        o.also ? h('p', { class: 'muted' }, t('import.result_also', { imported: formatNumber(o.also.imported), failed: formatNumber(o.also.failed.length) })) : null,
        o.cancelled ? h('div', { class: 'notice' }, t('import.cancelled')) : null,
        o.stopped ? h('div', { class: 'conflict', role: 'alert' }, o.stopped) : null,
        ...m.failed.slice(0, 20).map(([from, why]) => h('div', { class: 'conflict' }, `${from}: ${why}`)),
        ...o.notes.slice(0, 10).map((n) => h('div', { class: 'notice' }, n)),
        o.complete ? h('div', { class: 'ok', role: 'status' }, t('import.complete')) : h('div', { class: 'notice' }, t('import.incomplete')),
        o.manifest ? h('div', { class: 'muted small' }, t('import.manifest_written', { name: o.manifest })) : null,
        h('div', { class: 'row' },
          h('button', { class: 'btn primary', onclick: async () => { await openPath(imp.dest); await setFilter({ last_import: true }); } }, t('import.open_in_cull')),
          o.complete && card ? h('button', { class: 'btn', onclick: async () => { try { await call('eject', { path: card.path }); toast(t('import.ejected')); await loadSources(); drawAll(); } catch (e) { toast(e.message, 'error'); } } }, t('import.eject')) : null));
    }
  }

  function drawAll() {
    drawSources(); drawSummary(); drawDest(); drawNames(); drawCameras(); drawMeta(); drawPlan();
  }

  page.append(h('h1', {}, t('import.title')), summaryBox, h('div', { class: 'cards' }, destBox, namesBox), camerasBox, metaBox, planBox, runBox);

  view = { drawAll, drawSummary, drawRun, replan };
  loadSources().then(() => { drawSources(); });
  drawAll();
  return () => { view = null; clearTimeout(planTimer); };
}

export function registerImport() {
  on('import_event', onImportEvent);
  registerModule({ id: 'import', title: 'module.import', label: 'rail.import', icon: 'import', order: 10, mount });
}
