// Settings: keyboard, appearance and language, files and safety, plugins.
import { helpButton } from '../../core/ui.js';
import { h, clear } from '../../core/dom.js';
import { t, formatBytes } from '../../core/i18n.js';
import { registerModule } from '../../core/registry.js';
import { listActions, keysFor, getOverrides, setOverrides, findConflicts, captureNextKey, getAction } from '../../core/actions.js';
import { state, saveSettings } from '../../core/store.js';
import { call } from '../../core/backend.js';
import { flowOf, pinnedKey, pinnedDefault } from '../../core/flow.js';
import { resetTour } from '../../core/tour.js';

function mount(host) {
  const page = h('div', { class: 'page' });
  host.main.append(page);
  host.toolbarEnd.append(helpButton('settings'));
  let search = '';
  let listening = null; // { id, index }

  async function setKeys(id, keys) {
    const next = { ...getOverrides() };
    const defaults = getAction(id).keys;
    if (JSON.stringify(keys) === JSON.stringify(defaults)) delete next[id]; else next[id] = keys;
    setOverrides(next);
    await saveSettings({ keymap: next });
    draw();
  }

  function keyboardCard() {
    const conflicts = findConflicts();
    const groups = new Map();
    for (const a of listActions()) {
      const title = t(a.title);
      if (search && !title.toLowerCase().includes(search.toLowerCase()) && !keysFor(a.id).join(' ').toLowerCase().includes(search.toLowerCase())) continue;
      if (!groups.has(a.group)) groups.set(a.group, []);
      groups.get(a.group).push(a);
    }
    const body = h('tbody');
    for (const [group, list] of groups) {
      body.append(h('tr', { class: 'group' }, h('td', { colspan: '4' }, t(group))));
      for (const a of list) {
        const keys = keysFor(a.id);
        const cap = (label, index) => {
          const on = listening && listening.id === a.id && listening.index === index;
          return h('button', {
            class: `btn keycap${on ? ' listening' : ''}`,
            'aria-label': t('settings.keys.change', { action: t(a.title) }),
            onclick: () => {
              listening = { id: a.id, index };
              draw();
              captureNextKey((combo) => {
                listening = null;
                if (combo === 'Escape') { draw(); return; }
                const next = [...keys];
                if (index >= next.length) next.push(combo); else next[index] = combo;
                setKeys(a.id, [...new Set(next)]);
              });
            },
          }, on ? t('settings.keys.press') : label);
        };
        const overridden = Array.isArray(getOverrides()[a.id]);
        const clash = conflicts.get(a.id);
        body.append(h('tr', {},
          h('td', {}, t(a.title)),
          h('td', {}, h('div', { class: 'row wrap' }, keys.map((k, i) => cap(k, i)), cap(t('settings.keys.add'), keys.length))),
          h('td', {}, h('div', { class: 'row' },
            keys.length ? h('button', { class: 'btn', onclick: () => setKeys(a.id, []) }, t('settings.keys.clear')) : null,
            overridden ? h('button', { class: 'btn', onclick: () => setKeys(a.id, getAction(a.id).keys) }, t('settings.keys.reset')) : null)),
          h('td', { class: 'conflict' }, clash ? t('settings.keys.conflict', { other: clash.map((id) => t(getAction(id).title)).join(', ') }) : '')));
      }
    }
    return h('div', { class: 'section group', id: 'settings-keyboard' },
      h('div', { class: 'row wrap' },
        h('h2', { style: { flex: '1' } }, t('settings.keys.title')),
        h('input', { type: 'search', placeholder: t('settings.keys.search'), 'aria-label': t('settings.keys.search'), value: search, oninput: (e) => { search = e.target.value; const pos = e.target.selectionStart; draw(); const again = page.querySelector('input[type=search]'); again.focus(); again.setSelectionRange(pos, pos); } }),
        h('button', { class: 'btn', onclick: async () => { setOverrides({}); await saveSettings({ keymap: {} }); draw(); } }, t('settings.keys.reset_all'))),
      h('p', { class: 'muted' }, t('settings.keys.help')),
      h('table', { class: 'keys' },
        h('thead', {}, h('tr', {}, h('th', {}, t('settings.keys.action')), h('th', {}, t('settings.keys.keys')), h('th', {}), h('th', {}))),
        body));
  }

  function appearanceCard() {
    const s = state.settings;
    const radio = (value) => h('label', { class: 'check' },
      h('input', { type: 'radio', name: 'theme', checked: s.theme === value, onchange: () => saveSettings({ theme: value }) }), t(`settings.theme.${value}`));
    const select = (label, value, options, onchange) => h('label', { class: 'field' }, label,
      h('select', { onchange: (e) => onchange(e.target.value) }, options.map(([v, text]) => h('option', { value: v, selected: value === v }, text))));
    return h('div', { class: 'section group' },
      h('h2', {}, t('settings.appearance.title')),
      h('div', { class: 'row wrap', role: 'radiogroup', 'aria-label': t('settings.theme') }, h('span', { class: 'muted' }, t('settings.theme')), radio('dark'), radio('light'), radio('system')),
      select(t('settings.photo_bg'), s.photo_background, ['neutral', 'black', 'white', 'theme'].map((v) => [v, t(`settings.photo_bg.${v}`)]), (v) => saveSettings({ photo_background: v })),
      h('label', { class: 'field' }, t('settings.text_size'), h('input', { type: 'range', min: '0.85', max: '1.4', step: '0.05', value: String(s.text_scale || 1), onchange: (e) => saveSettings({ text_scale: Number(e.target.value) }) })),
      select(t('settings.language'), s.language, [['en', 'English']], (v) => saveSettings({ language: v })),
      h('p', { class: 'muted' }, t('settings.language.note')),
      select(t('settings.dates'), s.date_format, [['system', t('settings.dates.system')], ['iso', t('settings.dates.iso')]], (v) => saveSettings({ date_format: v })));
  }

  function cullingCard() {
    const s = state.settings;
    const flow = flowOf(s);
    const pin = (f) => h('label', { class: 'check' },
      h('input', { type: 'checkbox', checked: pinnedDefault(s, f), onchange: (e) => saveSettings({ [pinnedKey(f)]: e.target.checked }) }),
      t(`settings.library_pinned.${f}`));
    return h('div', { class: 'section group', id: 'settings-culling' },
      h('h2', {}, t('settings.culling')),
      h('label', { class: 'field' }, t('settings.cull_flow'),
        h('select', { onchange: (e) => saveSettings({ cull_flow: e.target.value }) },
          ['grid', 'darkroom'].map((f) => h('option', { value: f, selected: flow === f }, t(`settings.cull_flow.${f}`))))),
      h('p', { class: 'muted' }, t('settings.cull_flow.note')),
      h('div', { class: 'field', role: 'group', 'aria-label': t('settings.library_pinned') },
        t('settings.library_pinned'), pin('grid'), pin('darkroom')),
      h('p', { class: 'muted' }, t('settings.library_pinned.note')));
  }

  function gettingStartedCard() {
    return h('div', { class: 'section group', id: 'settings-getting-started' },
      h('h2', {}, t('settings.getting_started')),
      h('p', { class: 'muted' }, t('settings.getting_started.note')),
      h('button', { class: 'btn', type: 'button', onclick: resetTour }, t('settings.getting_started.replay')));
  }

  function filesCard() {
    const s = state.settings;
    const usage = h('span', { class: 'muted' }, t('settings.cache.measuring'));
    call('cache_info').then((r) => { usage.textContent = t('settings.cache.using', { size: formatBytes(r.bytes) }); }).catch(() => { usage.textContent = ''; });
    const toggle = (key, label) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: !!s[key], onchange: (e) => saveSettings({ [key]: e.target.checked }) }), label);
    return h('div', { class: 'section group' },
      h('h2', {}, t('settings.files.title')),
      toggle('write_sidecars', t('settings.sidecars')),
      h('div', { class: 'notice' }, t('settings.sidecars.note')),
      toggle('pair_raw_jpeg', t('settings.pair')),
      h('p', { class: 'muted' }, t('settings.pair.note')),
      h('label', { class: 'field' }, t('settings.cache.limit'),
        h('select', { onchange: (e) => saveSettings({ thumb_cache_limit_mb: Number(e.target.value) }) },
          [512, 1024, 2048, 5120, 10240].map((mb) => h('option', { value: String(mb), selected: s.thumb_cache_limit_mb === mb }, formatBytes(mb * 1024 * 1024))))),
      h('div', { class: 'row wrap' }, usage, h('button', { class: 'btn', onclick: async () => { await call('clear_cache'); draw(); } }, t('settings.cache.clear'))),
      state.status.open ? h('p', { class: 'muted', style: { overflowWrap: 'anywhere' } }, t('settings.state_location', { path: state.status.state_location })) : null,
      h('p', { class: 'muted' }, t('settings.safety')));
  }

  function assistantCard() {
    const list = h('div', { class: 'section sub' }, h('span', { class: 'muted' }, t('settings.cache.measuring')));
    const drawList = (memory) => {
      clear(list);
      if (!memory.length) list.append(h('p', { class: 'muted' }, t('settings.assistant.none')));
      for (const e of memory) {
        list.append(h('div', { class: 'row' }, h('span', { class: 'grow' }, e.text, ' ', h('span', { class: 'muted small' }, e.saved)),
          h('button', { class: 'link', onclick: async () => { await call('assistant_memory', { action: 'forget', id: e.id }); load(); } }, t('assistant.forget'))));
      }
    };
    const load = () => call('assistant_memory', { action: 'list' }).then((r) => drawList(r.memory)).catch(() => drawList([]));
    load();
    return h('div', { class: 'section group' },
      h('h2', {}, t('settings.assistant.title')),
      h('p', { class: 'muted' }, t('settings.assistant.note')),
      h('h3', {}, t('settings.assistant.memory')), list);
  }

  function agentsCard() {
    const s = state.settings;
    return h('div', { class: 'section group', id: 'settings-agents' },
      h('h2', {}, t('settings.agents.title')),
      h('p', { class: 'muted' }, t('settings.agents.note')),
      h('label', { class: 'check' },
        h('input', { type: 'checkbox', checked: !!s.agents_may_change, onchange: (e) => saveSettings({ agents_may_change: e.target.checked }) }),
        t('settings.agents.change')),
      h('div', { class: 'notice' }, t('settings.agents.change.note')),
      h('label', { class: 'field' }, t('settings.agents.outside'),
        h('input', { type: 'text', value: s.outside_agent || '', placeholder: t('settings.agents.outside.hint'), onchange: (e) => saveSettings({ outside_agent: e.target.value.trim() }) })),
      h('p', { class: 'muted' }, t('settings.agents.outside.note')));
  }

  function pluginsCard() {
    const list = h('div', { class: 'section sub' }, h('span', { class: 'muted' }, t('settings.cache.measuring')));
    call('list_plugins').then(({ plugins, folder }) => {
      clear(list);
      if (!plugins.length) list.append(h('p', { class: 'muted' }, t('settings.plugins.none')));
      for (const p of plugins) {
        list.append(h('label', { class: 'check' },
          h('input', {
            type: 'checkbox', checked: p.enabled,
            onchange: async (e) => {
              const enabled = new Set(state.settings.enabled_plugins || []);
              if (e.target.checked) enabled.add(p.id); else enabled.delete(p.id);
              await saveSettings({ enabled_plugins: [...enabled] });
            },
          }),
          h('span', {}, h('strong', {}, p.name), ` ${p.version} `, h('span', { class: 'muted' }, `${p.kinds.join(', ')}${p.description ? ` · ${p.description}` : ''}`))));
      }
      list.append(h('p', { class: 'muted', style: { overflowWrap: 'anywhere' } }, t('settings.plugins.folder', { path: folder })));
    }).catch((e) => { clear(list).append(h('p', { class: 'conflict' }, e.message)); });
    return h('div', { class: 'section group' },
      h('h2', {}, t('settings.plugins.title')),
      h('div', { class: 'notice' }, t('settings.plugins.warning')),
      list,
      h('div', { class: 'row' }, h('button', { class: 'btn', onclick: () => window.location.reload() }, t('settings.plugins.reload'))));
  }

  function draw() {
    clear(page).append(
      h('h1', {}, t('module.settings')),
      appearanceCard(), cullingCard(), gettingStartedCard(), keyboardCard(), filesCard(), assistantCard(), agentsCard(), pluginsCard());
  }
  draw();
  return () => captureNextKey(null);
}

export function registerSettings() {
  registerModule({ id: 'settings', title: 'module.settings', icon: 'gear', order: 100, align: 'end', mount });
}
