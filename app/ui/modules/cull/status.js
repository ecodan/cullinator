// Which key hints the status bar shows for each view. No DOM here, so it can be tested under node.

const BY_VIEW = {
  grid: [['view.open', 'open'], ['view.compare', 'compare'], ['library.toggle', 'library']],
  single: [['mark.keep', 'keep'], ['mark.dump', 'dump'], ['mark.skip', 'skip'], ['library.toggle', 'library']],
  compare: [['compare.switch', 'switch'], ['compare.keep_focused', 'keep_focused'], ['mark.keep', 'keep'], ['mark.dump', 'dump']],
};
BY_VIEW.super = BY_VIEW.compare;

/** A letter reads better than Escape in a hint: the first combo that is not Escape. */
export function pickKey(keys) {
  return keys.find((c) => c !== 'Escape') || keys[0] || '';
}

/** [{ action, key, label }] for a view; an action the user has unbound is left out. */
export function statusHints(view, keysFor) {
  return (BY_VIEW[view] || []).map(([action, name]) => ({ action, key: pickKey(keysFor(action)), label: `status.key.${name}` })).filter((x) => x.key);
}
