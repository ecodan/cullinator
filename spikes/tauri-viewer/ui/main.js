// THROWAWAY SPIKE: web UI for the Tauri viewer.
const { invoke } = window.__TAURI__.core;
const TILE = 220, PRELOAD = 2;
window.addEventListener('error', e => invoke('log_timing', { label: 'JS ERROR ' + e.message + ' @' + e.lineno, ms: 0 }));
window.addEventListener('unhandledrejection', e => invoke('log_timing', { label: 'JS REJECTION ' + e.reason, ms: 0 }));
invoke('log_timing', { label: 'web UI script started (visibility=' + document.visibilityState + ')' });
const grid = document.getElementById('grid'), spacer = document.getElementById('spacer');
const viewer = document.getElementById('viewer'), statusBar = document.getElementById('status');

let names = [], marks = [], cursor = 0, cols = 1, view = 'grid';
const picked = new Set();
let zoom = 1, panX = 0, panY = 0;
const fulls = new Map();          // index -> { img, ready: Promise }
const latencies = [];
let thumbsDone = 0, firstPaintLogged = false;

const thumbUrl = i => `cull://localhost/thumb/${i}`;
const hiresUrl = i => `cull://localhost/full/${i}`;
// Ask Rust for a preview sized to the window (in device pixels), not the whole embedded preview.
const viewLong = () => Math.ceil(Math.max(window.innerWidth, window.innerHeight) * window.devicePixelRatio / 256) * 256;
const fullUrl = i => `cull://localhost/view/${i}/${viewLong()}`;

function badgeHtml(i) {
  return marks[i] ? `<div class="badge ${marks[i]}">${marks[i].toUpperCase()}</div>` : '';
}

// ---- grid: only the rows on screen exist in the page ----
const tiles = new Map();
function renderGrid() {
  cols = Math.max(1, Math.floor(grid.clientWidth / TILE));
  const rows = Math.ceil(names.length / cols);
  spacer.style.height = rows * TILE + 'px';
  const first = Math.max(0, Math.floor(grid.scrollTop / TILE) - 2);
  const last = Math.min(rows - 1, Math.ceil((grid.scrollTop + grid.clientHeight) / TILE) + 2);
  const want = new Set();
  for (let r = first; r <= last; r++) for (let c = 0; c < cols; c++) {
    const i = r * cols + c;
    if (i < names.length) want.add(i);
  }
  for (const [i, el] of tiles) if (!want.has(i)) { el.remove(); tiles.delete(i); }
  const pending = [];
  for (const i of want) {
    let el = tiles.get(i);
    if (!el) {
      el = document.createElement('div');
      el.className = 'tile';
      el.dataset.i = i;
      el.innerHTML = `<div class="box"><img draggable="false" src="${thumbUrl(i)}"></div>`;
      spacer.appendChild(el);
      tiles.set(i, el);
      if (!firstPaintLogged) pending.push(el.querySelector('img').decode().catch(() => {}));
    }
    el.style.cssText = `left:${(i % cols) * TILE}px;top:${Math.floor(i / cols) * TILE}px;width:${TILE}px;height:${TILE}px`;
    el.classList.toggle('cursor', i === cursor);
    el.classList.toggle('picked', picked.has(i));
    const box = el.firstChild, old = box.querySelector('.badge');
    if (old) old.remove();
    if (marks[i]) box.insertAdjacentHTML('afterbegin', badgeHtml(i));
  }
  if (!firstPaintLogged && pending.length) {
    firstPaintLogged = true;
    Promise.all(pending).then(() => requestAnimationFrame(() =>
      invoke('log_timing', { label: 'first grid paint (all visible thumbnails)' })));
  }
}
function scrollToCursor() {
  const top = Math.floor(cursor / cols) * TILE;
  if (top < grid.scrollTop || top + TILE > grid.scrollTop + grid.clientHeight)
    grid.scrollTop = top - grid.clientHeight / 2 + TILE / 2;
}
grid.addEventListener('scroll', renderGrid, { passive: true });
window.addEventListener('resize', () => view === 'grid' ? renderGrid() : renderViewer());
spacer.addEventListener('click', e => {
  const t = e.target.closest('.tile'); if (!t) return;
  cursor = +t.dataset.i;
  if (e.metaKey) picked.has(cursor) ? picked.delete(cursor) : picked.add(cursor);
  renderGrid(); renderStatus();
});
spacer.addEventListener('dblclick', e => {
  const t = e.target.closest('.tile'); if (!t) return;
  cursor = +t.dataset.i; setView('single');
});

// ---- single / compare ----
function loadFull(i) {
  let f = fulls.get(i);
  if (!f) {
    const img = new Image();
    img.draggable = false;
    img.src = fullUrl(i);
    f = { img, done: false };
    const t0 = performance.now();
    img.addEventListener('load', () => { f.loadMs = performance.now() - t0; });
    f.ready = img.decode().catch(e => { f.err = String(e); }).then(() => {
      f.done = true;
      if (window.DEBUG_LOAD) invoke('log_timing', { label: `image ${i}: fetched in ${(f.loadMs || -1).toFixed(0)} ms, ${f.err || 'ok'}, ready in`, ms: performance.now() - t0 });
    });
    fulls.set(i, f);
  }
  return f;
}
function comparePair() {
  const p = [...picked].sort((a, b) => a - b);
  return p.length >= 2 ? [p[0], p[1]] : [cursor, Math.min(cursor + 1, names.length - 1)];
}
// Once zoomed in, swap the screen-sized preview for the full embedded one.
function wantHires() {
  if (zoom < 1.3 || view === 'grid') return;
  const shown = view === 'compare' ? comparePair() : [cursor];
  for (const i of shown) {
    const f = fulls.get(i);
    if (!f || f.hires) continue;
    f.hires = true;
    const big = new Image();
    big.src = hiresUrl(i);
    big.decode().then(() => { f.img.src = big.src; }).catch(() => {});
  }
}
function applyTransform() {
  wantHires();
  for (const img of viewer.querySelectorAll('.pane img'))
    img.style.transform = `translate(${panX}px, ${panY}px) scale(${zoom})`;
}
function renderViewer(navStart) {
  const shown = view === 'compare' ? comparePair() : [cursor];
  const keep = new Set();
  for (const c of shown) for (let d = -PRELOAD; d <= PRELOAD; d++) {
    const j = c + d; if (j >= 0 && j < names.length) keep.add(j);
  }
  for (const i of fulls.keys()) if (!keep.has(i)) fulls.delete(i);
  const current = shown.map(loadFull);
  for (const j of keep) loadFull(j);
  const token = renderViewer.token = (renderViewer.token || 0) + 1;
  // Draw the panes straight away: the full preview if it is already decoded, otherwise the
  // cached thumbnail as a stand-in, so a stale picture from an earlier visit is never left up.
  viewer.innerHTML = '';
  shown.forEach((i, k) => {
    const pane = document.createElement('div');
    pane.className = 'pane';
    pane.style.left = (k * 100 / shown.length) + '%';
    pane.style.width = (100 / shown.length) + '%';
    pane.innerHTML = badgeHtml(i) + `<div class="name">${names[i]}  (${i + 1}/${names.length})</div>`;
    const f = current[k];
    if (f.done) pane.prepend(f.img);
    else {
      const ph = new Image();
      ph.draggable = false; ph.className = 'placeholder'; ph.src = thumbUrl(i);
      pane.prepend(ph);
      f.ready.then(() => {
        if (token !== renderViewer.token) return;
        ph.replaceWith(f.img);
        applyTransform();
      });
    }
    viewer.appendChild(pane);
  });
  applyTransform();
  if (navStart !== undefined) Promise.all(current.map(f => f.ready)).then(() => {
    // Measured to 'decoded and placed in the page'; the paint itself lands on the next frame.
    if (token === renderViewer.token) latencies.push(performance.now() - navStart);
  });
}
viewer.addEventListener('wheel', e => {
  e.preventDefault();
  zoom = Math.min(16, Math.max(1, zoom * (1 - e.deltaY * 0.003)));
  if (zoom === 1) { panX = 0; panY = 0; }
  applyTransform();
}, { passive: false });
let dragging = false;
viewer.addEventListener('mousedown', () => dragging = true);
window.addEventListener('mouseup', () => dragging = false);
window.addEventListener('mousemove', e => {
  if (!dragging || view === 'grid') return;
  panX += e.movementX; panY += e.movementY; applyTransform();
});

function setView(v) {
  view = v; zoom = 1; panX = 0; panY = 0;
  grid.style.display = v === 'grid' ? 'block' : 'none';
  viewer.style.display = v === 'grid' ? 'none' : 'block';
  if (v === 'grid') { renderGrid(); scrollToCursor(); renderGrid(); } else renderViewer();
  renderStatus();
}
function move(delta) {
  const next = Math.min(names.length - 1, Math.max(0, cursor + delta));
  if (next === cursor) return;
  cursor = next;
  if (view === 'grid') { scrollToCursor(); renderGrid(); }
  else renderViewer(view === 'single' ? performance.now() : undefined);
  renderStatus();
}
function mark(m) {
  marks[cursor] = marks[cursor] === m ? null : m;
  if (view === 'single') { if (cursor < names.length - 1) move(1); else renderViewer(); }
  else if (view === 'grid') renderGrid(); else renderViewer();
  renderStatus();
}
function reportLatency() {
  if (!latencies.length) return;
  const l = [...latencies].sort((a, b) => a - b);
  invoke('log_timing', { label: `next-image latency over ${l.length} moves: median ${l[l.length >> 1].toFixed(0)} ms, p95 ${l[Math.min(l.length - 1, Math.floor(l.length * 0.95))].toFixed(0)} ms, worst`, ms: l[l.length - 1] });
}
window.addEventListener('keydown', e => {
  const k = e.key;
  if (k === 'ArrowLeft') move(-1);
  else if (k === 'ArrowRight') move(1);
  else if (k === 'ArrowUp' && view === 'grid') move(-cols);
  else if (k === 'ArrowDown' && view === 'grid') move(cols);
  else if (k === 'Enter' || k === ' ') setView(view === 'grid' ? 'single' : 'grid');
  else if (k === 'Escape') { reportLatency(); setView('grid'); }
  else if (k === 'c') setView(view === 'compare' ? 'grid' : 'compare');
  else if (k === '0') { zoom = 1; panX = 0; panY = 0; applyTransform(); }
  else if (k === 'k') mark('keep');
  else if (k === 'd') mark('dump');
  else if (k === 's') mark('skip');
  else return;
  e.preventDefault();
});

function renderStatus() {
  const count = m => marks.filter(x => x === m).length;
  statusBar.textContent = `${names.length} photos | thumbnails ${Math.min(thumbsDone, names.length)}/${names.length} | keep ${count('keep')}  dump ${count('dump')}  skip ${count('skip')} | arrows move, Enter/Space open, K/D/S mark, Cmd-click pick two, C compare, scroll zoom, 0 reset, Esc grid (prints latency)`;
}

(async () => {
  names = (await invoke('list_photos')).names;
  marks = new Array(names.length).fill(null);
  renderGrid(); renderStatus();
  const auto = await invoke('autopilot_ms');
  window.DEBUG_LOAD = auto !== null;
  if (auto !== null) setTimeout(() => {
    setView('single');
    let steps = 0;
    const t = setInterval(() => {
      if (steps++ < 40) return move(1);
      clearInterval(t);
      reportLatency();
      setTimeout(() => invoke('quit'), 300);
    }, auto);
  }, 1500);
  const poll = setInterval(async () => {
    thumbsDone = await invoke('thumbs_done');
    renderStatus();
    if (thumbsDone >= names.length) clearInterval(poll);
  }, 500);
})();
