// The filter model, kept pure (no DOM) so the store and the scope bar can share it.

/** What "no filters" looks like. Never mutate: use freshFilter() for a copy. */
export const DEFAULT_FILTER = Object.freeze({
  marks: Object.freeze([]), min_score: 0, cameras: Object.freeze([]), kinds: Object.freeze([]),
  folder: null, folder_only: false, about: '', hidden: 'leave_out', last_import: false,
});

const ALL_MARKS = ['unmarked', 'keep', 'dump', 'skip'];

/** A mutable copy of the default filter, with its own arrays. */
export function freshFilter() {
  return { ...DEFAULT_FILTER, marks: [], cameras: [], kinds: [] };
}

const copy = (v) => (Array.isArray(v) ? [...v] : v);
const reset = (key) => ({ [key]: copy(DEFAULT_FILTER[key]) });

/** One chip per filter that narrows the shoot. `folder_only` is a mode of the folder filter, not a chip. */
export function activeFilters(filter) {
  const chips = [];
  if (filter.folder) {
    const name = filter.folder.split('/').filter(Boolean).pop() || filter.folder;
    chips.push({ key: 'folder', label: 'scope.folder', params: { name, path: filter.folder }, clear: { ...reset('folder'), folder_only: DEFAULT_FILTER.folder_only } });
  }
  const marks = ALL_MARKS.filter((m) => (filter.marks || []).includes(m));
  if (marks.length > 0 && marks.length < ALL_MARKS.length) {
    if (marks.length === ALL_MARKS.length - 1) {
      chips.push({ key: 'marks', label: 'scope.marks_hide', params: { mark: ALL_MARKS.find((m) => !marks.includes(m)) }, clear: reset('marks') });
    } else {
      chips.push({ key: 'marks', label: 'scope.marks_only', params: { marks }, clear: reset('marks') });
    }
  }
  if (filter.min_score > 0) chips.push({ key: 'min_score', label: 'scope.score', params: { score: filter.min_score }, clear: reset('min_score') });
  if ((filter.cameras || []).length) chips.push({ key: 'cameras', label: 'scope.cameras', params: { cameras: [...filter.cameras] }, clear: reset('cameras') });
  if ((filter.kinds || []).length) chips.push({ key: 'kinds', label: 'scope.kinds', params: { kinds: [...filter.kinds] }, clear: reset('kinds') });
  if (filter.about) chips.push({ key: 'about', label: 'scope.about', params: { about: filter.about }, clear: reset('about') });
  if (filter.hidden === 'include') chips.push({ key: 'hidden', label: 'scope.hidden', params: {}, clear: reset('hidden') });
  if (filter.hidden === 'only') chips.push({ key: 'hidden', label: 'scope.hidden_only', params: {}, clear: reset('hidden') });
  if (filter.last_import) chips.push({ key: 'last_import', label: 'scope.last_import', params: {}, clear: reset('last_import') });
  return chips;
}

/** Photos in the shoot as the count line should show them: hidden ones only count when included. */
export function totalInShoot(itemCount, counts, filter) {
  return itemCount - (filter.hidden === 'leave_out' ? (counts.hidden || 0) : 0);
}

/** Display text of a chip. `t` is passed in so this stays testable without the DOM. */
export function chipText(chip, t) {
  const p = { ...chip.params };
  if (p.mark) p.mark = t(`filter.status.${p.mark}`);
  if (p.marks) p.marks = p.marks.map((m) => t(`filter.status.${m}`)).join(', ');
  if (p.kinds) p.kinds = p.kinds.map((k) => t(`filter.kind.${k}`)).join(', ');
  if (p.cameras) p.cameras = p.cameras.join(', ');
  return t(chip.label, p);
}

/** What "Clear" applies: everything back to default. It removes the folder, so a surviving `folder_only` would leave a root-only empty grid. */
export function clearParams(_filter) {
  return freshFilter();
}

/** A shoot with photos that shows none needs a message, whether or not a chip explains it. */
export function showNoMatch(shown, total) {
  return shown === 0 && total > 0;
}

/** "of" reads "N of M"; "total" reads "M photos". */
export function scopeCountForm(shown, total, chips) {
  return chips.length > 0 || shown !== total ? 'of' : 'total';
}
