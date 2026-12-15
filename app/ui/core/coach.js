// Coach marks: a pop-up that points at a real control while the rest of the screen is dimmed.
// A step's `target` is a function so it is looked up when the step is shown, not when the tour
// is defined; a step whose target is missing is skipped instead of pointing at nothing.
import { h } from './dom.js';
import { t } from './i18n.js';
import { registerAction, setModal } from './actions.js';

const MARGIN = 12;
const ARROW_MIN = 16;
let session = null;

export function isCoachOpen() { return session !== null; }

const OPPOSITE = { right: 'left', left: 'right', below: 'above', above: 'below' };

/**
 * Where to put a pop-up of size `pop` next to `target` (all {x,y,w,h} / {w,h} in px), preferring
 * `place` and flipping to the opposite side when it doesn't fit. The result is clamped inside
 * `view`; `arrow` is how far along the pop-up's edge the arrow sits, aimed at the target's centre.
 */
export function placePopover(target, pop, view, place = 'right', margin = MARGIN) {
  const fits = (side) => {
    if (side === 'right') return target.x + target.w + margin + pop.w <= view.w - margin;
    if (side === 'left') return target.x - margin - pop.w >= margin;
    if (side === 'below') return target.y + target.h + margin + pop.h <= view.h - margin;
    return target.y - margin - pop.h >= margin;
  };
  const side = fits(place) ? place : OPPOSITE[place];
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(v, Math.max(lo, hi)));
  let x;
  let y;
  if (side === 'right' || side === 'left') {
    x = side === 'right' ? target.x + target.w + margin : target.x - margin - pop.w;
    y = clamp(target.y + target.h / 2 - pop.h / 2, margin, view.h - pop.h - margin);
  } else {
    y = side === 'below' ? target.y + target.h + margin : target.y - margin - pop.h;
    x = clamp(target.x + target.w / 2 - pop.w / 2, margin, view.w - pop.w - margin);
  }
  x = clamp(x, margin, view.w - pop.w - margin);
  y = clamp(y, margin, view.h - pop.h - margin);
  const along = side === 'right' || side === 'left'
    ? target.y + target.h / 2 - y
    : target.x + target.w / 2 - x;
  const len = side === 'right' || side === 'left' ? pop.h : pop.w;
  return { x, y, side, arrow: clamp(along, ARROW_MIN, len - ARROW_MIN) };
}

/** Keep only the steps whose target exists and has a size. */
export function resolveSteps(steps) {
  return steps.filter((s) => {
    const el = s.target();
    if (!el) return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  });
}

/**
 * Show steps one after another. opts.onClose(reason) runs once, with 'done' (last step's button),
 * 'skip' (Skip tour), 'escape', or 'empty' (no step had a target, so nothing was shown and the
 * caller must not remember it as seen). A step's `allow` is a selector of elements that stay
 * clickable under the dimming while that step is up; `wide` gives a step a broader pop-up. Returns a function that closes it quietly.
 */
export function showCoach(steps, opts = {}) {
  if (session) session.close(null);
  const list = resolveSteps(steps);
  if (!list.length) { opts.onClose?.('empty'); return () => {}; }

  const ring = h('div', { class: 'coach-ring', 'aria-hidden': 'true' });
  const arrow = h('div', { class: 'coach-arrow', 'aria-hidden': 'true' });
  const title = h('div', { class: 'coach-title', id: 'coach-title' });
  const body = h('div', { class: 'coach-body' });
  const dots = h('div', { class: 'coach-dots' });
  const count = h('span', { class: 'sr-only' });
  const skip = h('button', { class: 'btn quiet', type: 'button', onclick: () => finish('skip') }, t('coach.skip'));
  const next = h('button', { class: 'btn primary', type: 'button', onclick: () => advance() });
  const pop = h('div', { class: 'coach-pop', role: 'dialog', 'aria-labelledby': 'coach-title' },
    arrow, title, body, h('div', { class: 'coach-foot' }, dots, count, skip, next));
  // The scrim takes every click. A click that lands on an allowed element underneath is passed
  // on to it, and ends the tour (the person has chosen what to do next).
  const scrim = h('div', { class: 'coach', onclick: (e) => {
    if (e.target !== scrim) return;
    const allow = list[index]?.allow;
    if (!allow) return;
    setInert(false); // inert elements are invisible to hit testing
    const under = document.elementsFromPoint(e.clientX, e.clientY).find((el) => el !== scrim && el.matches?.(allow));
    if (under) { finish('done'); under.click(); } else setInert(true);
  } }, ring, pop);
  let index = -1;
  let closed = false;

  const place = () => {
    const step = list[index];
    const el = step.target();
    if (!el) { advance(); return; } // the control went away (the screen was redrawn): move on
    const r = el.getBoundingClientRect();
    ring.style.left = `${r.left - 4}px`; ring.style.top = `${r.top - 4}px`;
    ring.style.width = `${r.width + 8}px`; ring.style.height = `${r.height + 8}px`;
    pop.classList.toggle('wide', !!step.wide); // size it before measuring it
    const pr = pop.getBoundingClientRect();
    const p = placePopover({ x: r.left, y: r.top, w: r.width, h: r.height }, { w: pr.width, h: pr.height },
      { w: window.innerWidth, h: window.innerHeight }, step.place || 'right');
    pop.style.left = `${p.x}px`; pop.style.top = `${p.y}px`;
    pop.dataset.side = p.side;
    arrow.style.left = p.side === 'right' || p.side === 'left' ? '' : `${p.arrow - 6}px`;
    arrow.style.top = p.side === 'right' || p.side === 'left' ? `${p.arrow - 6}px` : '';
  };

  const show = (i) => {
    index = i;
    const step = list[i];
    const last = i === list.length - 1;
    title.textContent = step.title;
    body.replaceChildren(...[].concat(step.body));
    dots.replaceChildren(...list.map((_, n) => h('span', { class: n === i ? 'on' : '' })));
    count.textContent = t('coach.step', { n: i + 1, total: list.length });
    next.textContent = step.next || (last ? t('coach.done') : t('coach.next'));
    skip.hidden = last;
    place();
    next.focus({ preventScroll: true });
  };
  const advance = () => (index >= list.length - 1 ? finish('done') : show(index + 1));

  const onResize = () => place();
  const onFocusOut = (e) => { if (e.relatedTarget && !pop.contains(e.relatedTarget)) next.focus(); };

  // The page under the pop-up is inert: Tab cannot leave the pop-up, and a focused control there
  // cannot take Enter or Space.
  const inerted = [...document.body.children].filter((n) => n !== scrim && !n.inert);
  function setInert(on) { inerted.forEach((n) => { n.inert = on; }); }
  const removeGate = setModal(isCoachOpen);
  const detach = () => {
    setInert(false);
    window.removeEventListener('resize', onResize);
    pop.removeEventListener('focusout', onFocusOut);
    removeGate();
    scrim.remove();
    session = null;
  };
  function finish(reason) {
    if (closed) return;
    closed = true;
    detach();
    opts.onClose?.(reason);
  }

  session = { close: (reason) => { if (reason === null) { closed = true; detach(); } else finish(reason); } };
  window.addEventListener('resize', onResize);
  pop.addEventListener('focusout', onFocusOut);
  document.body.append(scrim);
  setInert(true);
  show(0);
  return () => session?.close(null);
}

// Escape goes only through this action so it layers like every other overlay. menu.close and
// library.close can't be active at once with it: the scrim swallows the clicks and the modal gate
// the keys that would open them.
registerAction({
  id: 'coach.close', title: 'action.coach.close', group: 'actions.group.general', keys: ['Escape'],
  layer: 'overlay', scope: 'global', exclusiveWith: ['menu.close', 'library.close'],
  when: isCoachOpen, run: () => session?.close('escape'),
});
