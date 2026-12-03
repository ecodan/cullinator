// Applies appearance settings as attributes/variables on <html>; styles.css does the rest.
const media = window.matchMedia('(prefers-color-scheme: dark)');
let current = { theme: 'system' };

function resolve(theme) {
  if (theme === 'dark' || theme === 'light') return theme;
  return media.matches ? 'dark' : 'light';
}

export function applyAppearance(settings) {
  current = settings;
  const root = document.documentElement;
  root.dataset.theme = resolve(settings.theme);
  root.dataset.photoBg = settings.photo_background || 'neutral';
  root.style.setProperty('--text-scale', String(settings.text_scale || 1));
}

media.addEventListener('change', () => applyAppearance(current));
