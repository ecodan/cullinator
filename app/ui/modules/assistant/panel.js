// The Assistant tab: chat, proposal cards with one Apply per turn, and first-run setup.
import { helpButton } from '../../core/ui.js';
import { getContext } from '../../core/actions.js';
import { h, clear } from '../../core/dom.js';
import { t } from '../../core/i18n.js';
import { call, imageUrl } from '../../core/backend.js';
import { state, on, setFilter, setView, setCursor, cursorId, refreshItems, requery } from '../../core/store.js';

// The conversation lives here (not in the DOM) so it survives switching tabs.
const chat = { messages: [], busy: false, turn: 0, status: null, loaded: false, error: null, models: [], current: '', adding: false };
let redraw = null;

const pathOf = (id) => (state.items.get(id) || {}).rel_path;
const idOf = (path) => { for (const i of state.items.values()) if (i.rel_path === path) return i.id; return null; };

/** What the user is looking at, sent with each message so "these" and "this one" work. */
function context() {
  const selected = [...state.selected].map(pathOf).filter(Boolean);
  const compare = (state.view === 'compare' || state.view === 'super') ? state.compare.map(pathOf).filter(Boolean) : [];
  return {
    module: getContext().module || 'cull', view: state.view, current: pathOf(cursorId()) || null, selected: selected.length > 1 ? selected : [], compare,
    filter: state.filter,
  };
}

function applyView(view) {
  if (view.filter) {
    const f = view.filter;
    setFilter({
      ...(f.marks ? { marks: f.marks } : {}), ...(f.about !== undefined ? { about: f.about } : {}),
      ...(f.min_score !== undefined ? { min_score: f.min_score } : {}), ...(f.folder !== undefined ? { folder: f.folder || null } : {}),
      ...(f.hidden ? { hidden: f.hidden } : {}),
    });
  }
  const goto = () => {
    if (view.open) {
      const id = idOf(view.open);
      const at = state.order.indexOf(id);
      if (at >= 0) { setCursor(at); setView('single'); }
    } else if (view.compare) {
      const ids = view.compare.map(idOf).filter((id) => id != null && state.order.includes(id));
      if (ids.length >= 2) { setView('grid'); state.selected = new Set(ids); state.cursor = state.order.indexOf(ids[0]); setView('compare'); }
    }
  };
  // The filter change re-queries first; open the photo once the list is current.
  requery().then(goto).catch(() => {});
}

function onAssistantEvent(ev) {
  const m = chat.messages;
  if (ev.type === 'assistant_text') m.push({ role: 'assistant', turn: ev.turn, text: ev.text });
  else if (ev.type === 'assistant_tool') m.push({ role: 'tool', turn: ev.turn, text: ev.summary });
  else if (ev.type === 'assistant_proposal') m.push({ role: 'proposal', turn: ev.turn, proposal: ev.proposal });
  else if (ev.type === 'assistant_remembered') m.push({ role: 'remembered', turn: ev.turn, id: ev.id, text: ev.text });
  else if (ev.type === 'assistant_view') applyView(ev.view);
  else if (ev.type === 'assistant_done') { chat.busy = false; }
  else if (ev.type === 'assistant_error') { chat.busy = false; chat.error = ev.message; }
  if (redraw) redraw();
}
on('assistant_event', onAssistantEvent);

async function loadStatus() {
  try { chat.status = await call('assistant_status'); } catch { chat.status = { configured: false, model: '' }; }
  try { const r = await call('assistant_models'); chat.models = r.models; chat.current = r.current; } catch { chat.models = []; }
}

async function send(text) {
  const clean = text.trim();
  if (!clean || chat.busy) return;
  chat.error = null;
  chat.messages.push({ role: 'user', text: clean });
  chat.busy = true;
  if (redraw) redraw();
  try {
    const r = await call('assistant_send', { text: clean, context: context() });
    chat.turn = r.turn;
  } catch (e) {
    chat.busy = false;
    chat.error = e.message;
    if (redraw) redraw();
  }
}

function turnProposals(turn) {
  return chat.messages.filter((m) => m.role === 'proposal' && m.turn === turn).map((m) => m.proposal);
}

async function applyTurn(turn) {
  try {
    const r = await call('assistant_apply', { turn });
    for (const done of r.applied) for (const m of chat.messages) if (m.proposal && m.proposal.id === done.id) m.proposal = done;
  } catch (e) { chat.error = e.message; }
  await refreshItems();
  if (redraw) redraw();
}

async function undoTurn(turn) {
  try {
    await call('assistant_undo', { turn });
    for (const m of chat.messages) if (m.proposal && m.proposal.turn === turn && m.proposal.status === 'applied') m.proposal.status = 'undone';
  } catch (e) { chat.error = e.message; }
  await refreshItems();
  if (redraw) redraw();
}

async function dismissTurn(turn) {
  await call('assistant_dismiss', { turn }).catch(() => {});
  for (const m of chat.messages) if (m.proposal && m.proposal.turn === turn && m.proposal.status === 'pending') m.proposal.status = 'cancelled';
  if (redraw) redraw();
}

function proposalCard(p) {
  const ids = p.paths.map(idOf).filter((id) => id != null);
  const showThem = () => { state.selected = new Set(ids); if (ids.length) setCursor(Math.max(0, state.order.indexOf(ids[0])), { select: false }); setView('grid'); };
  return h('div', { class: `proposal ${p.status}` },
    h('div', { class: 'summary' }, p.summary),
    h('div', { class: 'thumbs', 'aria-hidden': 'true' }, ids.slice(0, 8).map((id) => h('img', { src: imageUrl('thumb', id), alt: '' }))),
    h('div', { class: 'row' },
      h('span', { class: 'muted small grow' }, p.status === 'pending' ? t('assistant.proposal.photos', { count: p.paths.length }) : t(`assistant.proposal.${p.status}`)),
      h('button', { class: 'link', onclick: showThem }, t('assistant.proposal.show'))));
}

function drawMessages(list) {
  clear(list);
  if (!chat.messages.length) list.append(h('p', { class: 'muted' }, t('assistant.empty')));
  chat.messages.forEach((m, i) => {
    if (m.role === 'user') list.append(h('div', { class: 'msg user' }, m.text));
    else if (m.role === 'assistant') list.append(h('div', { class: 'msg bot' }, m.text));
    else if (m.role === 'tool') list.append(h('div', { class: 'toolline muted small' }, m.text));
    else if (m.role === 'remembered') {
      list.append(h('div', { class: 'toolline small' }, t('assistant.remembered', { text: m.text }), ' ',
        h('button', { class: 'link', onclick: async () => { await call('assistant_memory', { action: 'forget', id: m.id }); m.role = 'tool'; m.text = t('assistant.forget') + ': ' + m.text; redraw(); } }, t('assistant.forget'))));
    } else if (m.role === 'proposal') {
      list.append(proposalCard(m.proposal));
      // One Apply for the whole turn, after its last card.
      const lastOfTurn = chat.messages.map((x, k) => (x.role === 'proposal' && x.turn === m.turn ? k : -1)).reduce((a, b) => Math.max(a, b), -1);
      if (i === lastOfTurn) {
        const all = turnProposals(m.turn);
        const pending = all.filter((p) => p.status === 'pending');
        const applied = all.filter((p) => p.status === 'applied');
        if (pending.length) {
          list.append(h('div', { class: 'row actions' },
            h('button', { class: 'btn primary', onclick: () => applyTurn(m.turn) }, pending.length > 1 ? t('assistant.proposal.apply_n', { count: pending.length }) : t('assistant.proposal.apply')),
            h('button', { class: 'btn', onclick: () => dismissTurn(m.turn) }, t('assistant.proposal.cancel'))));
        } else if (applied.length) {
          list.append(h('div', { class: 'row actions' }, h('button', { class: 'btn', onclick: () => undoTurn(m.turn) }, t('assistant.proposal.undo'))));
        }
      }
    }
  });
  if (chat.busy) list.append(h('div', { class: 'toolline muted small' }, t('assistant.working')));
  if (chat.error) list.append(h('div', { class: 'notice', role: 'alert' }, t('assistant.error', { message: chat.error })));
  list.scrollTop = list.scrollHeight;
}

function setupForm(root) {
  const provider = h('select', {}, [['anthropic', 'Anthropic'], ['openai', 'OpenAI'], ['ollama', t('assistant.setup.ollama')]].map(([v, n]) => h('option', { value: v }, n)));
  const model = h('input', { type: 'text', value: 'claude-haiku-5-5', placeholder: t('assistant.setup.model_hint') });
  const defaults = { anthropic: 'claude-haiku-5-5', openai: 'gpt-4.1', ollama: '' };
  provider.onchange = () => { model.value = defaults[provider.value] ?? ''; };
  const key = h('input', { type: 'password', autocomplete: 'off' });
  const keyLabel = h('span', {});
  const keyField = h('label', { class: 'field' }, keyLabel, key);
  const hasKey = () => chat.models.some((m) => m.provider === provider.value && m.has_key);
  // A local model (Ollama) needs no key.
  const drawKeyLabel = () => { keyField.hidden = provider.value === 'ollama'; keyLabel.textContent = hasKey() ? t('assistant.setup.key_optional') : t('assistant.setup.key'); };
  provider.addEventListener('change', drawKeyLabel);
  drawKeyLabel();
  root.append(h('div', { class: 'section' },
    h('h2', {}, t('assistant.setup.title')), h('p', { class: 'muted' }, t('assistant.setup.note')),
    h('label', { class: 'field' }, t('assistant.setup.provider'), provider),
    h('label', { class: 'field' }, t('assistant.setup.model'), model),
    keyField,
    h('button', { class: 'btn primary', onclick: async () => {
      try {
        await call('assistant_configure', { provider: provider.value, api_key: key.value, model: model.value });
        key.value = '';
        await loadStatus();
        chat.error = null;
        chat.adding = false;
      } catch (e) { chat.error = e.message; }
      chat.full();
    } }, t('assistant.setup.save')),
    chat.adding || (chat.status && chat.status.configured) ? h('button', { class: 'btn', onclick: () => { chat.adding = false; chat.error = null; chat.full(); } }, t('assistant.setup.cancel')) : null));
}

export function mountAssistant(root) {
  const draw = () => {
    clear(root);
    root.append(h('h2', { class: 'visually-hidden' }, t('assistant.title')), h('div', { class: 'assistant-help' }, helpButton('assistant')));
    if (!state.status.open) { root.append(h('p', { class: 'muted' }, t('status.no_folder'))); return; }
    if (!chat.status) { loadStatus().then(draw); return; }
    if (!chat.status.configured || chat.adding) {
      setupForm(root);
      if (chat.error) root.append(h('div', { class: 'notice', role: 'alert' }, chat.error));
      return;
    }
    const list = h('div', { class: 'chat' });
    const input = h('textarea', { rows: 2, placeholder: t('assistant.placeholder'), 'aria-label': t('assistant.placeholder') });
    input.addEventListener('keydown', (e) => {
      e.stopPropagation(); // typing must not trigger cull shortcuts
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); const v = input.value; input.value = ''; send(v); }
    });
    const picker = h('select', { 'aria-label': t('assistant.model'), disabled: chat.busy, onchange: async (e) => {
      if (e.target.value === '__add') { chat.adding = true; draw(); return; }
      try { await call('assistant_set_model', { id: e.target.value }); chat.error = null; await loadStatus(); } catch (err) { chat.error = err.message; }
      draw();
    } },
    chat.models.map((m) => h('option', { value: m.id, selected: m.id === chat.current }, m.has_key ? `${m.provider}: ${m.model}` : t('assistant.model.no_key', { name: `${m.provider}: ${m.model}` }))),
    h('option', { value: '__add' }, t('assistant.model.add')));
    root.append(list,
      h('div', { class: 'compose' }, input,
        h('label', { class: 'field' }, h('span', { class: 'muted small' }, t('assistant.model')), picker),
        h('div', { class: 'row' },
          chat.busy ? h('button', { class: 'btn', onclick: () => call('assistant_cancel') }, t('assistant.stop'))
            : h('button', { class: 'btn primary', onclick: () => { const v = input.value; input.value = ''; send(v); } }, t('assistant.send')),
          h('span', { class: 'grow' }),
          chat.messages.length ? h('button', { class: 'link', onclick: async () => { await call('assistant_reset'); chat.messages = []; chat.error = null; draw(); } }, t('assistant.new')) : null),
        h('div', { class: 'muted small' }, t('assistant.sends', { model: chat.status.model || '?' }))));
    drawMessages(list);
    redraw = () => drawMessages(list);
  };
  redraw = draw;
  chat.full = draw;
  draw();
  // The panel can be mounted before a folder is open (it is remembered open across launches):
  // draw it again when a folder opens or closes, and load that folder's conversation.
  let wasOpen = !!state.status.open;
  on('status', () => {
    if (!!state.status.open === wasOpen) return;
    wasOpen = !!state.status.open;
    draw();
    if (wasOpen) loadTranscript();
  });
  loadTranscript();
}

function loadTranscript() {
  if (!chat.loaded && state.status.open) {
    chat.loaded = true;
    call('assistant_transcript').then((r) => {
      if (chat.messages.length || !r.transcript.length) return;
      const byId = new Map(r.proposals.map((p) => [p.id, p]));
      chat.messages = r.transcript.map((m) => (m.role === 'proposal' ? { ...m, proposal: byId.get(m.proposal.id) || m.proposal } : m));
      if (redraw) redraw();
    }).catch(() => {});
  }
}
