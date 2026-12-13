// Pure rules for the two Cull flows and the Library drawer. No DOM, so tests import it under node.

/** The Rust setting is unvalidated, so anything but 'darkroom' means 'grid'. */
export function flowOf(settings) {
  return settings && settings.cull_flow === 'darkroom' ? 'darkroom' : 'grid';
}

export const startView = (flow) => (flow === 'darkroom' ? 'single' : 'grid');

/** The view a freshly opened shoot starts in; a shoot with no photos has nothing to show large. */
export const openingView = (flow, hasPhotos) => (hasPhotos ? startView(flow) : 'grid');

/** Where Escape leads from a view: the darkroom flow steps compare/superimpose back to single. */
export function escapeTarget(flow, view) {
  if (flow === 'darkroom' && (view === 'compare' || view === 'super')) return 'single';
  return 'grid';
}

export const pinnedKey = (flow) => (flow === 'darkroom' ? 'library_pinned_darkroom' : 'library_pinned_grid');

/** Whether the Library starts pinned for a flow: a saved boolean wins, else grid flow pins and darkroom floats. */
export function pinnedDefault(settings, flow) {
  const v = settings ? settings[pinnedKey(flow)] : undefined;
  return typeof v === 'boolean' ? v : flow === 'grid';
}

/**
 * The Library drawer's state table:
 *   open=false              -> 'closed'   (whatever the pin)
 *   open=true,  pinned=true -> 'pinned'   (docked beside the photos)
 *   open=true,  pinned=false-> 'floating' (an overlay, closed by Escape or a click outside)
 * `open` lasts for the session and starts equal to the flow's pinned setting on entering the module.
 */
export function libraryModeOf({ open, pinned }) {
  if (!open) return 'closed';
  return pinned ? 'pinned' : 'floating';
}
