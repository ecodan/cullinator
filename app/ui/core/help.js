// Help: the user manual as an overlay. The text comes from the core (help_index, help_page,
// help_search), already escaped and with only help: and https:// links, so it can be shown as
// HTML. Effects (the core call, opening a browser, toasts) come in through configureHelp() so the
// pure parts can be tested without the shell or a window.
import { h, clear } from './dom.js';
import { t } from './i18n.js';
import { icon } from './icons.js';
import { registerAction, setModal } from './actions.js';
import { isCoachOpen } from './coach.js';
import { isMenuOpen } from './popover.js';

let env = {
  call: async () => { throw new Error('help is not configured'); },
  openUrl: async () => false,
  context: () => ({ module: '' }),
  toast() {},
};
export function configureHelp(patch) { env = { ...env, ...patch }; }

let session = null;
export function isHelpOpen() { return session !== null; }

/** Which manual page a screen's "?" opens. `panes` is the core's pane-to-page table. */
export function topicFor(ctx, panes) {
  const module = ctx?.module || '';
  if (module === 'cull') {
    if (ctx.view === 'compare') return panes.compare;
    if (ctx.view === 'super') return panes.superimpose;
    return panes.cull;
  }
  if (['import', 'organize', 'settings', 'assistant'].includes(module)) return panes[module];
  return panes.default;
}

/** What a link in the manual may do: show another page, open an https address, or nothing. */
export function routeLink(href) {
  if (typeof href !== 'string') return { kind: 'ignore' };
  if (href.startsWith('help:') && href.length > 5) return { kind: 'help', id: href.slice(5) };
  if (href.startsWith('https://') && href.length > 8) return { kind: 'external', url: href };
  return { kind: 'ignore' };
}

let indexCache = null;
let indexPromise = null;
async function loadIndex() {
  if (!indexPromise) indexPromise = env.call('help_index').then((i) => { indexCache = i; return i; }, (e) => { indexPromise = null; throw e; });
  return indexPromise;
}

function build(index, opener) {
  const title = h('h2', { class: 'help-title', id: 'help-title' }, t('help.title'));
  const body = h('div', { class: 'help-body', tabindex: '-1' });
  const nav = h('nav', { class: 'help-chapters', 'aria-label': t('help.chapters') });
  const pager = h('div', { class: 'help-pager' });
  const search = h('input', {
    class: 'help-search', type: 'search', placeholder: t('help.search'), 'aria-label': t('help.search'), autocomplete: 'off',
  });
  const video = h('button', {
    class: 'btn help-video', type: 'button', title: t('help.video_hint'),
    onclick: async () => { if (!(await env.openUrl(index.video_url))) env.toast(t('help.video_failed', { url: index.video_url }), 'error'); },
  }, icon('play', { size: 14 }), t('help.video'));
  const close = h('button', { class: 'btn quiet help-close', type: 'button', 'aria-label': t('help.close'), title: t('help.close'), onclick: () => closeHelp() }, icon('x', { size: 16 }));
  const main = h('div', { class: 'help-main' }, h('div', { class: 'help-head' }, title, close), body, pager);
  const win = h('div', { class: 'help-win', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'help-title' },
    h('aside', { class: 'help-side' }, search, video, nav), main);
  const root = h('div', { class: 'help', onclick: (e) => { if (e.target === root) closeHelp(); } }, win);
  return { root, win, title, body, nav, pager, search, opener };
}

function renderNav(ui, index, current) {
  clear(ui.nav);
  for (const ch of index.chapters) {
    const open = current && current.chapter === ch.slug;
    ui.nav.append(h('button', {
      class: `help-ch${open && current.id === ch.slug ? ' on' : ''}`, type: 'button', onclick: () => show(ch.slug),
    }, ch.title));
    if (open) {
      for (const s of ch.sections) {
        ui.nav.append(h('button', {
          class: `help-sec l${s.level}${current.id === s.id ? ' on' : ''}`, type: 'button', onclick: () => show(s.id),
        }, s.title));
      }
    }
  }
}

function wireLinks(ui) {
  ui.body.querySelectorAll('a').forEach((a) => {
    a.addEventListener('click', (e) => {
      e.preventDefault();
      const r = routeLink(a.getAttribute('href'));
      if (r.kind === 'help') show(r.id);
      else if (r.kind === 'external') env.openUrl(r.url).then((ok) => { if (!ok) env.toast(t('help.video_failed', { url: r.url }), 'error'); });
    });
  });
}

async function show(id) {
  if (!session) return;
  const ui = session.ui;
  try {
    const page = await env.call('help_page', { id });
    if (session?.ui !== ui) return;
    ui.search.value = '';
    ui.title.textContent = page.title;
    ui.body.innerHTML = page.html; // the core escaped raw HTML and kept only help: and https:// links
    ui.body.scrollTop = 0;
    wireLinks(ui);
    renderNav(ui, await loadIndex(), page);
    clear(ui.pager);
    if (page.prev) ui.pager.append(h('button', { class: 'btn', type: 'button', onclick: () => show(page.prev.id) }, `← ${t('help.prev')}: ${page.prev.title}`));
    if (page.next) ui.pager.append(h('button', { class: 'btn', type: 'button', onclick: () => show(page.next.id) }, `${t('help.next')}: ${page.next.title} →`));
    session.page = page;
  } catch (e) {
    ui.body.textContent = t('help.load_failed', { error: e.message });
  }
}

let timer = null;
async function runSearch(ui, text) {
  const q = text.trim();
  if (!q) { if (session?.page) show(session.page.id); return; }
  try {
    const hits = await env.call('help_search', { query: q });
    if (session?.ui !== ui || ui.search.value.trim() !== q) return;
    ui.title.textContent = t('help.results', { q });
    clear(ui.body);
    if (!hits.length) ui.body.append(h('p', { class: 'muted' }, t('help.search_empty', { q })));
    for (const hit of hits) {
      ui.body.append(h('button', { class: 'help-hit', type: 'button', onclick: () => show(hit.id) },
        h('strong', null, hit.title), h('span', { class: 'muted' }, ` · ${hit.chapter_title}`), h('div', { class: 'muted' }, hit.snippet)));
    }
    clear(ui.pager);
  } catch (e) {
    ui.body.textContent = t('help.load_failed', { error: e.message });
  }
}

/** Open Help at `target`: a pane key ("compare"), a page id ("03-culling#compare"), or, with none, the current screen's page. */
export async function openHelp(target) {
  if (session) { if (target) await show(resolve(target)); return; }
  let index;
  try { index = await loadIndex(); } catch (e) { env.toast(t('help.load_failed', { error: e.message }), 'error'); return; }
  if (session) { if (target) await show(resolve(target)); return; } // another call finished first
  const ui = build(index, document.activeElement);
  const inerted = [...document.body.children].filter((n) => !n.inert && n.id !== 'toasts');
  const removeGate = setModal(isHelpOpen);
  session = { ui, page: null, inerted, removeGate };
  ui.search.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(() => runSearch(ui, ui.search.value), 150); });
  inerted.forEach((n) => { n.inert = true; });
  document.body.append(ui.root);
  await show(resolve(target));
  ui.search.focus({ preventScroll: true });
}

function resolve(target) {
  const panes = indexCache.panes;
  if (target && panes[target]) return panes[target];
  if (target) return target;
  return topicFor(env.context(), panes);
}

export function closeHelp() {
  if (!session) return;
  const { ui, inerted, removeGate } = session;
  session = null;
  clearTimeout(timer);
  inerted.forEach((n) => { n.inert = false; });
  removeGate();
  ui.root.remove();
  ui.opener?.focus?.({ preventScroll: true });
}

registerAction({
  id: 'help.open', title: 'action.help.open', group: 'actions.group.general', keys: ['Shift+?'],
  scope: 'global', when: () => !isHelpOpen() && !isCoachOpen() && !isMenuOpen(),
  // A floating Library would also claim Escape, so it steps aside first.
  run: () => { env.closeDrawer?.(); openHelp(); },
});
// Escape layers like every other overlay; the menu, Library and tour pop-up can't be open with it.
registerAction({
  id: 'help.close', title: 'action.help.close', group: 'actions.group.general', keys: ['Escape'],
  layer: 'overlay', scope: 'global', exclusiveWith: ['menu.close', 'library.close', 'coach.close'],
  when: isHelpOpen, run: closeHelp,
});
