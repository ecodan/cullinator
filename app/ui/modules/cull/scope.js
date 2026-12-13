// The scope bar: what is being shown (active filters as chips, with a count) on the left, and
// the view's own controls (sort, size, compare, superimpose) on the right.
import { h, clear } from '../../core/dom.js';
import { t, formatNumber } from '../../core/i18n.js';
import { icon } from '../../core/icons.js';
import { formatCombo } from '../../core/ui.js';
import { state, setFilter, setSort, saveSettings } from '../../core/store.js';
import { setLibraryBadge } from '../../core/shell.js';
import { keysFor } from '../../core/actions.js';
import { activeFilters, chipText, clearParams, scopeCountForm, totalInShoot } from '../../core/filters.js';

/** Reset every filter, including the subfolder mode. */
export function clearFilters() {
  return setFilter(clearParams(state.filter));
}

const hint = (id) => { const k = keysFor(id)[0]; return k ? ` (${formatCombo(k)})` : ''; };

/**
 * `deps` gives the view controls access to things that live in index.js: `grid()`, `viewer()`
 * (either may be null) and `keepFocused`.
 */
export function createScope(el, deps) {
  // Kept across redraws so screen readers announce changes to the count.
  let pendingCount = '';
  const countEl = h('span', { class: 'count', 'aria-live': 'polite' });

  function chipEl(chip) {
    const text = chipText(chip, t);
    // The chip shows the folder's name; its tooltip and remove label spell out the full path.
    const full = chip.params.path ? t(chip.label, { ...chip.params, name: chip.params.path }) : text;
    return h('span', { class: 'chip', title: full },
      h('span', { class: 'chip-text' }, text),
      h('button', { class: 'chip-x', type: 'button', 'aria-label': t('scope.remove', { label: full }), onclick: () => setFilter(chip.clear) }, icon('x', { size: 10 })));
  }

  function left(chips) {
    const total = totalInShoot(state.items.size, state.counts, state.filter);
    pendingCount = scopeCountForm(state.order.length, total, chips) === 'of'
      ? t('scope.count', { shown: formatNumber(state.order.length), total: formatNumber(total) })
      : t('scope.total', { count: total });
    return h('div', { class: 'scope-left', role: 'group', 'aria-label': t('scope.label') },
      h('span', { class: 'scope-icon' }, icon('filter', { size: 14 })),
      countEl,
      chips.map(chipEl),
      chips.length ? h('button', { class: 'link', type: 'button', onclick: clearFilters }, t('scope.clear')) : null);
  }

  function right() {
    const viewer = deps.viewer();
    const out = [];
    if (state.view === 'grid') {
      out.push(
        h('label', { class: 'row' }, t('cull.size'), h('input', {
          type: 'range', min: '120', max: '420', step: '20', value: String(state.settings.thumb_size || 220),
          oninput: (e) => { state.settings.thumb_size = Number(e.target.value); const g = deps.grid(); if (g) g.render(); },
          onchange: (e) => saveSettings({ thumb_size: Number(e.target.value) }),
        })));
    }
    if (state.view === 'super' && viewer) {
      const s = viewer.superState();
      out.push(
        h('label', { class: 'row' }, t('cull.super.mix'), h('input', { type: 'range', min: '0', max: '100', value: String(Math.round(s.opacity * 100)), oninput: (e) => viewer.setSuper({ opacity: Number(e.target.value) / 100 }) })),
        h('button', { class: 'btn', onclick: () => viewer.flipSuper() }, t('cull.super.flip') + hint('super.flip')),
        h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: s.difference, onchange: (e) => viewer.setSuper({ difference: e.target.checked }) }), t('cull.super.difference')));
    }
    if ((state.view === 'compare' || state.view === 'super') && viewer) {
      out.push(
        h('button', { class: 'btn', onclick: () => viewer.switchPane(), title: t('action.compare.switch') + hint('compare.switch') }, t('cull.compare.switch')),
        h('button', { class: 'btn', onclick: deps.keepFocused }, t('cull.keep_focused') + hint('compare.keep_focused')));
    }
    if (state.view === 'grid') out.push(
      h('label', { class: 'row' }, t('cull.sort'), h('select', { onchange: (e) => setSort({ by: e.target.value }) },
        ['captured', 'name', 'score'].map((v) => h('option', { value: v, selected: state.sort.by === v }, t(`cull.sort.${v}`))))),
      h('button', { class: 'btn', 'aria-pressed': String(state.sort.descending), onclick: () => setSort({ descending: !state.sort.descending }) },
        t(state.sort.descending ? 'cull.sort.descending' : 'cull.sort.ascending')));
    return h('div', { class: 'scope-right' }, out);
  }

  /** Redraws the bar only. The grid's tiles are never touched from here. */
  function draw() {
    clear(el);
    if (!state.status.open) { setLibraryBadge(0); return; }
    const chips = activeFilters(state.filter);
    setLibraryBadge(chips.length);
    el.append(h('div', { class: 'scope-bar' }, left(chips), right()));
    // Set once the node is attached, so the live region announces the change.
    countEl.textContent = pendingCount;
  }

  return { draw, destroy: () => clear(el) };
}
