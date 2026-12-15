// Icon set: name -> inner SVG markup for a 24x24 viewBox, stroke only.
// Shapes with class="fill" are drawn solid (see `.ic .fill` in styles.css).
// Nothing here touches the DOM until icon() is called, so tests can import ICONS.
export const ICONS = {
  grid: '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
  single: '<rect x="3" y="4" width="18" height="16" rx="2"/>',
  compare: '<rect x="3" y="5" width="8" height="14" rx="1.5"/><rect x="13" y="5" width="8" height="14" rx="1.5"/>',
  super: '<rect x="3" y="3" width="12" height="12" rx="2"/><rect x="9" y="9" width="12" height="12" rx="2"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="m16 16 5 5"/>',
  chevron: '<path d="m8 10 4 4 4-4"/>',
  'chevron-r': '<path d="m10 8 4 4-4 4"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  sparkle: '<path class="fill" d="M12 3.2l1.7 4.9 4.9 1.7-4.9 1.7L12 16.4l-1.7-4.9L5.4 9.8l4.9-1.7z"/>',
  gear: '<circle cx="12" cy="12" r="3.2"/><path d="M12 2.8v3M12 18.2v3M2.8 12h3M18.2 12h3M5.4 5.4l2.1 2.1M16.5 16.5l2.1 2.1M18.6 5.4l-2.1 2.1M7.5 16.5l-2.1 2.1"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>',
  flag: '<path d="M6 21V4M6 4.5h11l-2.2 3.5L17 11.5H6"/>',
  star: '<path class="fill" d="M12 3.4l2.6 5.3 5.9.9-4.3 4.1 1 5.8-5.2-2.7-5.2 2.7 1-5.8L3.5 9.6l5.9-.9z"/>',
  image: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="m4 17 5-4 4 3 3-2 4 4"/>',
  'arrow-r': '<path d="M4 12h15m-5-5 5 5-5 5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  keyboard: '<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.01M11 10h.01M15 10h.01M7 14h10"/>',
  eye: '<path d="M2.5 12S6 6.5 12 6.5 21.5 12 21.5 12 18 17.5 12 17.5 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.4"/>',
  sidebar: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9.5 4v16"/>',
  rotate: '<path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3M4.5 4v4.5H9"/>',
  crop: '<path d="M7 3v13.5a.5.5 0 0 0 .5.5H21M3 7h13.5a.5.5 0 0 1 .5.5V21"/>',
  help: '<circle cx="12" cy="12" r="9"/><path d="M9.6 9.4a2.5 2.5 0 1 1 3.6 2.2c-.8.4-1.2.9-1.2 1.8M12 16.6v.1"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
  import: '<path d="M4 14.5V19a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-4.5M12 3.5V14m-4-4 4 4 4-4"/>',
  organize: '<path d="M3 7a2 2 0 0 1 2-2h3.5l2 2H14a2 2 0 0 1 2 2v1M3 7v10a2 2 0 0 0 2 2h9"/><path d="M14 13h6m-2.5-2.5L20 13l-2.5 2.5"/>',
  lens: '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="3"/>',
  more: '<circle class="fill" cx="5" cy="12" r="1.6"/><circle class="fill" cx="12" cy="12" r="1.6"/><circle class="fill" cx="19" cy="12" r="1.6"/>',
  undo: '<path d="M8 5 4 9l4 4M4 9h10a6 6 0 0 1 0 12h-3"/>',
  zoom: '<circle cx="11" cy="11" r="6"/><path d="m16 16 5 5M11 8.5v5M8.5 11h5"/>',
  filter: '<path d="M4 6h16M7 12h10M10 18h4"/>',
  pin: '<path d="M9 4h6l-1 6 3 3H7l3-3zM12 13v7"/>',
  library: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M9 5v14"/><path d="M5.5 9h1.5M5.5 12h1.5"/>',
  'chevron-l': '<path d="m14 8-4 4 4 4"/>',
  skip: '<path d="M5 6l8 6-8 6zM17 6v12"/>',
  'zoom-out': '<circle cx="11" cy="11" r="6"/><path d="m16 16 5 5M8.5 11h5"/>',
  play: '<path class="fill" d="M8 5.5v13l10.5-6.5z"/>',
  fit: '<path d="M4 9V5h4M20 9V5h-4M4 15v4h4M20 15v4h-4"/>',
  film: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 15h18M7 15v4M12 15v4M17 15v4"/>',
};

const NS = 'http://www.w3.org/2000/svg';

/** Build an <svg class="ic">; hidden from assistive tech unless a label is given. */
export function icon(name, { size = 16, label = '' } = {}) {
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('class', 'ic');
  svg.setAttribute('width', String(size));
  svg.setAttribute('height', String(size));
  if (label) {
    svg.setAttribute('role', 'img');
    svg.setAttribute('aria-label', label);
  } else {
    svg.setAttribute('aria-hidden', 'true');
  }
  svg.innerHTML = ICONS[name] || '';
  return svg;
}
