// Organize: four lanes, one per mark (keep, dump, skip, unmarked), and each lane does one thing
// with its photos: move to a folder, file by rules under a folder, Trash, delete, or leave.
// The core decides everything (plan, moves); this screen shows each lane, the plan it gives, and
// asks for one confirmation before anything moves. The Assistant can set the lanes up.
import { helpButton } from '../../core/ui.js';
import { h, clear } from '../../core/dom.js';
import { t, formatBytes, formatNumber } from '../../core/i18n.js';
import { registerModule } from '../../core/registry.js';
import { call, imageUrl } from '../../core/backend.js';
import { state, on, saveSettings } from '../../core/store.js';
import { pickPath, openPath, toast, toggleTray, showModule } from '../../core/shell.js';

const LANES = ['keep', 'dump', 'skip', 'unmarked'];
const ACTIONS = ['folder', 'rules', 'trash', 'delete', 'leave'];
const defaults = () => ({
  keep: { action: 'folder', folder: '', rules: [] }, dump: { action: 'trash', folder: '', rules: [] },
  skip: { action: 'leave', folder: '', rules: [] }, unmarked: { action: 'leave', folder: '', rules: [] },
});

/** A saved or drafted setup in today's shape (older ones had one archive and rules for keepers). */
function normalize(set) {
  const out = { name: (set && set.name) || '', lanes: defaults() };
  if (set && set.lanes) {
    for (const k of LANES) if (set.lanes[k]) out.lanes[k] = { ...out.lanes[k], ...JSON.parse(JSON.stringify(set.lanes[k])) };
  } else if (set && ((set.rules || []).length || set.root)) {
    out.lanes.keep = { action: (set.rules || []).length ? 'rules' : 'folder', folder: set.root || '', rules: JSON.parse(JSON.stringify(set.rules || [])) };
  }
  return out;
}

const org = {
  loaded: false, set: normalize(null), lane: 'keep', conflict: 'skip', text: '',
  plan: null, planError: null, running: false, progress: null, outcome: null, error: null, json: false, saveName: '', templates: [],
};
let view = null;

function onOrganizeEvent(ev) {
  if (ev.type === 'organize_rules') {
    const before = JSON.stringify(org.set.lanes);
    org.set = normalize(ev.rules); org.outcome = null; org.loaded = true;
    // Show the lane the Assistant just changed.
    const was = JSON.parse(before);
    const touched = LANES.find((k) => JSON.stringify(was[k]) !== JSON.stringify(org.set.lanes[k]));
    if (touched) org.lane = touched;
    if (view) { view.drawAll(); view.replan(); } else org.plan = null;
  } else if (ev.type === 'organize_progress') {
    org.progress = ev;
    if (view) view.drawRun();
  } else if (ev.type === 'organize_done') {
    org.running = false; org.progress = null;
    if (ev.error) org.error = ev.error; else org.outcome = ev.outcome;
    if (view) { view.drawAll(); view.replan(); }
  }
}

function fill(el, ...kids) {
  el.append(...kids.flat(Infinity).filter((k) => k != null && k !== false));
  return el;
}

/** A condition in words. */
function condText(c) {
  if (!c) return t('organize.cond.always');
  switch (c.type) {
    case 'all': return c.of.map(condText).join(t('organize.cond.and'));
    case 'any': return c.of.map(condText).join(t('organize.cond.or'));
    case 'not': return t('organize.cond.not', { cond: condText(c.cond) });
    case 'when': return t(c.yearly ? 'organize.cond.yearly' : 'organize.cond.when', { from: c.from, to: c.to });
    case 'camera': return t('organize.cond.camera', { list: c.is.join(', ') });
    case 'file_type': return t('organize.cond.file_type', { list: c.is.join(', ') });
    case 'stars': return t('organize.cond.stars', { min: c.min || 0, max: c.max == null ? 5 : c.max });
    default: return JSON.stringify(c);
  }
}

/** Every time range in a condition, so its ends can be edited in place. */
function whens(c, out = []) {
  if (!c) return out;
  if (c.type === 'when') out.push(c);
  else if (c.type === 'all' || c.type === 'any') c.of.forEach((x) => whens(x, out));
  else if (c.type === 'not') whens(c.cond, out);
  return out;
}

function usesText(nodes) {
  return nodes.some((n) => (n.folder || '').includes('{text}') || usesText(n.rules || []));
}

function mount(host) {
  if (!org.loaded) {
    org.loaded = true;
    org.set = normalize(state.settings.organize_draft);
  }
  const page = h('div', { class: 'page organize' });
  host.main.append(page);
  host.toolbarEnd.append(helpButton('organize'));
  let planTimer = null;

  const options = () => ({ on_conflict: org.conflict, text: org.text });
  function replanSoon() { clearTimeout(planTimer); planTimer = setTimeout(replan, 250); }
  async function replan() {
    if (org.running) return;
    if (!state.status.open) { org.plan = null; drawAll(); return; }
    try { org.plan = await call('organize_plan', { rules: org.set, options: options() }); org.planError = null; }
    catch (e) { org.plan = null; org.planError = e.message; }
    drawLeft(); drawLanePlan(); drawPlan();
  }
  const changed = () => { org.outcome = null; drawLane(); drawLeft(); replanSoon(); };
  const lanePlan = (k) => (org.plan && org.plan.lanes && org.plan.lanes[k]) || null;
  const short = (path) => path.split('/').filter(Boolean).slice(-2).join(' / ');

  /** One line saying what a lane does, for the left bar and the plan. */
  function laneSummary(k) {
    const lane = org.set.lanes[k];
    const lp = lanePlan(k);
    const moves = lane.action === 'folder' || lane.action === 'rules';
    if (moves && !lane.folder.trim()) return h('span', { class: 'conflict' }, t('organize.lane.needs_folder'));
    const where = moves ? short((lp && lp.folder) || lane.folder) : '';
    return h('span', {}, t(`organize.summary.${lane.action}`, { folder: where, count: formatNumber(lane.rules.filter((r) => !r.off).length) }));
  }

  // ---- left: the lanes, then saved setups ----
  function drawLeft() {
    const left = clear(host.left);
    const saved = state.settings.organize_saved || [];
    fill(left,
      h('div', { class: 'section' }, h('h2', {}, t('organize.lanes')),
        LANES.map((k) => {
          const lp = lanePlan(k);
          return h('button', { class: `btn source lane${org.lane === k ? ' on' : ''}`, 'aria-pressed': String(org.lane === k), onclick: () => { org.lane = k; org.json = false; drawLeft(); drawLane(); drawLanePlan(); } },
            h('span', { class: 'what' }, h('span', { class: `name mark-${k}` }, t(`organize.lane.${k}`)), h('span', { class: 'muted small' }, laneSummary(k))),
            h('span', { class: 'count' }, lp ? formatNumber(lp.photos) : ''));
        }),
        h('p', { class: 'muted small' }, t('organize.lanes_hint'))),
      h('div', { class: 'section' }, h('h2', {}, t('organize.saved')),
        saved.length ? saved.map((s) => h('div', { class: 'row' },
          h('button', { class: 'btn grow', onclick: () => { org.set = normalize(s); org.saveName = s.name; drawAll(); replan(); } }, s.name),
          h('button', { class: 'link', 'aria-label': t('organize.saved_delete', { name: s.name }), onclick: async () => { await saveSettings({ organize_saved: saved.filter((x) => x.name !== s.name) }); drawLeft(); } }, t('organize.delete'))))
          : h('p', { class: 'muted small' }, t('organize.saved_none')),
        h('div', { class: 'row' },
          h('input', { type: 'text', class: 'grow', value: org.saveName, placeholder: t('organize.save_name'), 'aria-label': t('organize.save_name'), oninput: (e) => { org.saveName = e.target.value; } }),
          h('button', { class: 'btn', onclick: async () => {
            const name = org.saveName.trim();
            if (!name) { toast(t('organize.save_need_name'), 'error'); return; }
            const entry = { ...JSON.parse(JSON.stringify(org.set)), name };
            await saveSettings({ organize_saved: [...saved.filter((x) => x.name !== name), entry] });
            org.set.name = name; toast(t('organize.saved_done', { name })); drawLeft();
          } }, t('organize.save')))));
  }

  const laneBox = h('div', { class: 'card' });
  const lanePlanBox = h('div', {});
  const planBox = h('div', { class: 'card' });
  const runBox = h('div', { class: 'card' });

  function ruleRows(list, depth) {
    return list.map((n, i) => {
      const move = (d) => { const j = i + d; if (j < 0 || j >= list.length) return; [list[i], list[j]] = [list[j], list[i]]; changed(); };
      const group = (n.rules || []).length > 0;
      const row = h('div', { class: `rule${n.off ? ' off' : ''}`, style: { marginLeft: `${depth * 22}px` } },
        h('input', { type: 'checkbox', checked: !n.off, title: t('organize.rule_on'), 'aria-label': t('organize.rule_on'), onchange: (e) => { n.off = !e.target.checked; changed(); } }),
        h('input', { type: 'text', class: 'rname', value: n.name, 'aria-label': t('organize.rule_name'), onchange: (e) => { n.name = e.target.value; changed(); } }),
        h('div', { class: 'cond' },
          h('span', { class: 'muted small' }, group ? t('organize.group_when') : t('organize.rule_when')),
          whens(n.when).length && whens(n.when).length === 1 && n.when.type === 'when'
            ? h('span', { class: 'row' },
              h('input', { type: 'text', class: 'mono', size: 14, value: n.when.from, 'aria-label': t('organize.from'), onchange: (e) => { n.when.from = e.target.value.trim(); changed(); } }),
              h('span', { class: 'muted' }, t('organize.to')),
              h('input', { type: 'text', class: 'mono', size: 14, value: n.when.to, 'aria-label': t('organize.to'), onchange: (e) => { n.when.to = e.target.value.trim(); changed(); } }),
              n.when.yearly ? h('span', { class: 'pill' }, t('organize.yearly')) : null)
            : h('span', {}, condText(n.when))),
        n.leave ? h('span', { class: 'pill' }, t('organize.leave'))
          : h('input', { type: 'text', class: 'mono grow', value: n.folder || '', placeholder: t('organize.folder_placeholder'), 'aria-label': group ? t('organize.group_folder') : t('organize.rule_folder'), onchange: (e) => { n.folder = e.target.value; changed(); } }),
        h('button', { class: 'link', disabled: i === 0, 'aria-label': t('organize.up'), onclick: () => move(-1) }, '↑'),
        h('button', { class: 'link', disabled: i === list.length - 1, 'aria-label': t('organize.down'), onclick: () => move(1) }, '↓'),
        h('button', { class: 'link', 'aria-label': t('organize.remove', { name: n.name }), onclick: () => { list.splice(i, 1); changed(); } }, '✕'));
      return [row, group ? ruleRows(n.rules, depth + 1) : null];
    });
  }


  // ---- the selected lane: its verb, and whatever that verb still needs ----
  function drawLane() {
    clear(laneBox);
    const k = org.lane;
    const lane = org.set.lanes[k];
    const moves = lane.action === 'folder' || lane.action === 'rules';
    fill(laneBox,
      h('h2', {}, t('organize.lane_title', { lane: t(`organize.lane.${k}`) })),
      h('div', { class: 'row wrap' },
        h('select', { class: 'verb', 'aria-label': t('organize.verb'), onchange: (e) => { lane.action = e.target.value; org.json = false; changed(); } },
          ACTIONS.map((a) => h('option', { value: a, selected: lane.action === a }, t(`organize.action.${a}`)))),
        moves ? [
          h('input', { type: 'text', class: 'grow mono', value: lane.folder, placeholder: t('organize.folder_none'), 'aria-label': t('organize.folder'), title: t('organize.folder_hint'),
            onchange: (e) => { lane.folder = e.target.value.trim(); changed(); } }),
          h('button', { class: `btn${lane.folder.trim() ? '' : ' primary'}`, onclick: async () => { const x = await pickPath(); if (x) { lane.folder = x; changed(); } } }, t('organize.choose'))] : null),
      moves && !lane.folder.trim() ? h('div', { class: 'notice' }, t('organize.needs_folder', { lane: t(`organize.lane.${k}`) })) : null,
      lane.action === 'delete' ? h('div', { class: 'notice' }, t('organize.delete_warning')) : null,
      h('p', { class: 'muted small' }, t(`organize.action_hint.${lane.action}`)));
    if (lane.action !== 'rules') return;
    fill(laneBox, h('div', { class: 'row' }, h('h2', { class: 'grow' }, t('organize.rules')),
      h('button', { class: 'link', onclick: () => { org.json = !org.json; drawLane(); } }, org.json ? t('organize.as_list') : t('organize.as_json'))));
    if (org.json) {
      const area = h('textarea', { class: 'mono', rows: 16, spellcheck: false, 'aria-label': t('organize.as_json') }, JSON.stringify(lane.rules, null, 2));
      fill(laneBox, area, h('div', { class: 'row' },
        h('button', { class: 'btn', onclick: () => { try { const v = JSON.parse(area.value); if (!Array.isArray(v)) throw new Error(t('organize.json_list')); lane.rules = v; org.json = false; changed(); } catch (e) { toast(e.message, 'error'); } } }, t('organize.json_apply')),
        h('span', { class: 'muted small' }, t('organize.json_hint'))));
      return;
    }
    if (!lane.rules.length) {
      fill(laneBox, h('p', { class: 'muted' }, t('organize.rules_none')),
        h('div', { class: 'row wrap' }, org.templates.map((tp) => h('button', { class: 'btn', onclick: () => { lane.rules = JSON.parse(JSON.stringify(tp.rules)); changed(); } }, t(`organize.template.${tp.id}`)))));
      return;
    }
    fill(laneBox, h('p', { class: 'muted small' }, t('organize.rules_hint')), h('div', { class: 'rules' }, ruleRows(lane.rules, 0)),
      h('div', { class: 'row wrap' },
        h('button', { class: 'btn', onclick: () => { lane.rules.push({ name: t('organize.new_rule'), folder: '{year}/{capture_date}' }); changed(); } }, t('organize.add_rule')),
        usesText(lane.rules) ? h('label', { class: 'row' }, h('span', {}, t('organize.text')), h('input', { type: 'text', value: org.text, onchange: (e) => { org.text = e.target.value; replanSoon(); } })) : null,
        h('span', { class: 'grow' }),
        h('button', { class: 'link', onclick: () => { lane.rules = []; changed(); } }, t('organize.clear_rules'))));
  }

  // ---- where the selected lane's photos would go ----
  function drawLanePlan() {
    clear(lanePlanBox);
    const p = org.plan;
    if (!p) return;
    const folders = p.folders.filter((f) => f.lane === org.lane);
    if (!folders.length) return;
    fill(lanePlanBox, h('div', { class: 'card' }, h('h2', {}, t('organize.where', { lane: t(`organize.lane.${org.lane}`) })),
      h('table', { class: 'keys folders' },
        h('thead', {}, h('tr', {}, [t('organize.col.folder'), t('organize.col.rule'), t('organize.col.photos'), t('organize.col.size'), t('organize.col.span'), t('organize.col.samples')].map((x) => h('th', {}, x)))),
        h('tbody', {}, folders.map((f) => h('tr', {},
          h('td', {}, h('div', { class: 'mono' }, f.folder || short(f.root)), h('span', { class: `pill ${f.exists ? '' : 'new'}` }, t(f.exists ? 'organize.folder_exists' : 'organize.folder_new'))),
          h('td', {}, f.rules.join(', ')),
          h('td', {}, formatNumber(f.photos)),
          h('td', {}, formatBytes(f.bytes)),
          h('td', { class: 'small' }, h('div', {}, f.first.replace('T', ' ').slice(0, 16)), h('div', {}, f.last.replace('T', ' ').slice(0, 16))),
          h('td', {}, h('div', { class: 'thumbs' }, f.samples.map((id) => h('img', { src: imageUrl('thumb', id), alt: '', loading: 'lazy' }))))))))));
  }

  /** What the plan does with one lane, in words; null when the lane has no photos. */
  function laneOutcome(k, p) {
    const lp = p.lanes[k];
    if (!lp || !lp.photos) return null;
    const name = t(`organize.lane.${k}`);
    const parts = [];
    if (lp.to_file) parts.push(t('organize.outcome.file', { count: formatNumber(lp.to_file), folder: lp.folder }));
    if (lp.remove) parts.push(t(`organize.outcome.${lp.action}`, { count: formatNumber(lp.remove) }));
    if (lp.stay) parts.push(t(lp.needs_folder ? 'organize.outcome.stay_needs' : 'organize.outcome.stay', { count: formatNumber(lp.stay) }));
    return h('li', { class: lp.action === 'delete' && lp.remove ? 'conflict' : '' }, h('b', { class: `mark-${k}` }, name), ' ', parts.join(t('organize.outcome.join')));
  }

  // ---- the whole plan ----
  function drawPlan() {
    clear(planBox);
    fill(planBox, h('h2', {}, t('organize.plan')));
    if (!state.status.open) { fill(planBox, h('p', { class: 'muted' }, t('organize.need_folder'))); drawRun(); return; }
    if (org.planError) { fill(planBox, h('div', { class: 'notice', role: 'alert' }, org.planError)); drawRun(); return; }
    const p = org.plan;
    if (!p) { fill(planBox, h('p', { class: 'muted' }, t('organize.planning'))); drawRun(); return; }
    for (const problem of p.problems) fill(planBox, h('div', { class: 'conflict', role: 'alert' }, problem));
    const list = (key, names) => names.length ? h('details', {}, h('summary', { class: 'conflict' }, t(key, { count: formatNumber(names.length) })), h('div', { class: 'mono small' }, names.slice(0, 200).join('\n'))) : null;
    fill(planBox,
      h('ul', { class: 'plain' }, LANES.map((k) => laneOutcome(k, p))),
      p.already_filed ? h('p', { class: 'muted' }, t('organize.already_filed', { count: formatNumber(p.already_filed) })) : null,
      p.conflicts ? h('p', { class: 'conflict' }, t('organize.conflicts', { count: formatNumber(p.conflicts) })) : null,
      list('organize.no_rule', p.no_rule), list('organize.no_time', p.no_time),
      p.unused_rules.length ? h('p', { class: 'muted small' }, t('organize.unused', { list: p.unused_rules.join(', ') })) : null);
    drawRun();
  }

  function confirmRun(p) {
    return new Promise((resolve) => {
      const done = (v) => { dlg.close(); dlg.remove(); resolve(v); };
      const dlg = h('dialog', { oncancel: () => done(false) },
        h('div', { class: 'section' },
          h('h2', {}, t('organize.confirm.title')),
          h('ul', { class: 'plain' },
            LANES.map((k) => laneOutcome(k, p)),
            p.same_disk || !(p.to_file + p.already_filed) ? null : h('li', {}, t('organize.confirm.cross', { size: formatBytes(p.needed) })),
            p.to_file + p.already_filed ? h('li', { class: 'muted' }, t('organize.confirm.with')) : null,
            org.conflict === 'overwrite' ? h('li', { class: 'conflict' }, t('organize.confirm.overwrite')) : null),
          h('div', { class: 'row', style: { justifyContent: 'flex-end' } },
            h('button', { class: 'btn', onclick: () => done(false) }, t('common.cancel')),
            h('button', { class: 'btn primary', onclick: () => done(true) }, t('organize.confirm.go')))));
      document.body.append(dlg);
      dlg.showModal();
    });
  }

  async function run() {
    const p = org.plan;
    if (!p || !(await confirmRun(p))) return;
    org.running = true; org.outcome = null; org.error = null; org.progress = null;
    drawRun();
    try { await call('organize_run', { rules: org.set, options: options(), to_file: p.to_file + p.already_filed, dumps: p.dumps }); }
    catch (e) { org.running = false; org.error = e.message; drawRun(); replan(); }
  }

  function drawRun() {
    clear(runBox);
    const p = org.plan;
    if (org.running) {
      const g = org.progress;
      fill(runBox, h('h2', {}, t('organize.running')),
        h('progress', { max: g ? g.total : 1, value: g ? g.done : 0 }),
        h('div', { class: 'row' }, h('span', { class: 'grow muted' }, g ? t('import.progress', { done: formatNumber(g.done), total: formatNumber(g.total), name: g.name }) : ''),
          h('button', { class: 'btn', onclick: () => call('organize_cancel') }, t('import.cancel'))));
      return;
    }
    const o = org.outcome;
    if (org.error) fill(runBox, h('div', { class: 'notice', role: 'alert' }, org.error));
    if (o) {
      fill(runBox, h('h2', {}, t(o.cancelled ? 'organize.result.stopped' : 'organize.result.title')),
        h('dl', { class: 'meta' }, [['moved', o.moved], ['already_filed', o.already_filed], ['kept_both', o.kept_both], ['overwritten', o.overwritten], ['skipped', o.skipped], ['trashed', o.trashed], ['deleted', o.deleted], ['failed', o.failed.length]]
          .filter(([, n]) => n).map(([k, n]) => [h('dt', {}, t(`organize.result.${k}`)), h('dd', {}, formatNumber(n))])),
        o.failed.length ? h('details', { open: true }, h('summary', { class: 'conflict' }, t('organize.result.failed_list')), h('div', { class: 'mono small' }, o.failed.join('\n'))) : null,
        h('div', { class: 'row wrap' },
          o.batch ? h('button', { class: 'btn', onclick: async () => { try { const r = await call('undo_move', { batch: o.batch }); toast(t('organize.undone', { count: formatNumber(r.restored || 0) })); org.outcome = null; drawRun(); replan(); } catch (e) { toast(e.message, 'error'); } } }, t('organize.undo')) : null,
          o.trashed ? h('span', { class: 'muted small' }, t('organize.trash_hint')) : null,
          h('span', { class: 'grow' }),
          o.root && (o.moved || o.already_filed) ? h('button', { class: 'btn', onclick: () => openPath(o.root) }, t('organize.open_archive')) : null,
          h('button', { class: 'btn', onclick: () => showModule('cull') }, t('organize.back_to_cull'))));
      return;
    }
    if (!p) return;
    const filing = p.to_file + p.already_filed;
    const nothing = !filing && !p.dumps;
    fill(runBox, h('div', { class: 'row wrap' },
      !filing ? null : h('label', { class: 'row' }, h('span', {}, t('organize.conflict')),
        h('select', { onchange: (e) => { org.conflict = e.target.value; replan(); } }, ['skip', 'keep_both', 'overwrite'].map((v) => h('option', { value: v, selected: org.conflict === v }, t(`organize.conflict.${v}`))))),
      h('span', { class: 'grow muted small' }, nothing ? t('organize.nothing') : !filing ? '' : p.same_disk ? t('organize.same_disk') : t('organize.other_disk', { needed: formatBytes(p.needed), free: formatBytes(p.free) })),
      h('button', { class: 'btn primary big', disabled: nothing || p.problems.length > 0, onclick: run }, t('organize.go'))));
  }

  function drawAll() { drawLeft(); drawLane(); drawLanePlan(); drawPlan(); }
  page.append(
    h('div', { class: 'row wrap' }, h('h1', { class: 'grow' }, t('organize.title')),
      h('span', { class: 'muted small' }, t('organize.assistant_hint')),
      h('button', { class: 'btn', onclick: () => toggleTray(true) }, t('organize.assistant_open'))),
    laneBox, lanePlanBox, planBox, runBox);
  view = { drawAll, drawRun, replan };
  drawAll();
  call('organize_templates').then((r) => { org.templates = r.templates; drawLane(); }).catch(() => {});
  call('organize_status').then((s) => { org.running = !!s.running; if (s.running) drawRun(); }).catch(() => {});
  replan();
  return () => { view = null; clearTimeout(planTimer); };
}

export function registerOrganize() {
  on('organize_event', onOrganizeEvent);
  registerModule({ id: 'organize', title: 'module.organize', label: 'rail.organize', icon: 'organize', order: 30, mount });
}
