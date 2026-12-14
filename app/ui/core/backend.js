// The only file that knows how the UI reaches the core. Two transports with one interface:
// in-process (Tauri) and HTTP (the `cull serve` localhost server, and later the remote UI).
const tauri = window.__TAURI__;
export const isTauri = !!tauri;

let generation = 0;
/** Call when a different folder opens, so cached image URLs from the old one are not reused. */
export function bumpGeneration() { generation += 1; }

/** Send one request to the core. Resolves with its value; rejects with an Error on failure. */
export async function call(op, args = {}) {
  const request = { op, ...args };
  if (isTauri) {
    try {
      return await tauri.core.invoke('api', { request });
    } catch (e) {
      throw new Error(typeof e === 'string' ? e : (e && e.message) || String(e));
    }
  }
  const res = await fetch('/api', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(request) });
  const body = await res.json();
  if (!body.ok) throw new Error(body.error || 'request failed');
  return body.value;
}

/**
 * URL of a photo image. kind: 'thumb' | 'view' (with long = pixels on the long side) | 'full'.
 * `edit` is the photo's edit_version, so an edited photo never shows a stale picture.
 */
export function imageUrl(kind, id, long, edit) {
  const tail = long ? `/${long}` : '';
  const base = isTauri ? 'cull://localhost' : '';
  return `${base}/img/${kind}/${id}${tail}?g=${generation}${edit ? `&e=${edit}` : ''}`;
}

/** URL of a Live Photo's motion clip (served in byte ranges, as video players need). */
export function motionUrl(id) {
  return `${isTauri ? 'cull://localhost' : ''}/motion/${id}?g=${generation}`;
}

export function pluginUrl(id, file) {
  return `${isTauri ? 'cull://localhost' : ''}/plugin/${id}/${file}`;
}

/** Subscribe to core events ({type: 'progress' | 'items_changed' | 'marks_changed' | ...}). */
export function onEvent(fn) {
  if (isTauri) {
    tauri.event.listen('core-event', (e) => fn(e.payload));
    return;
  }
  let since = 0;
  (async function poll() {
    for (;;) {
      try {
        const res = await fetch(`/events?since=${since}`);
        const body = await res.json();
        since = body.seq;
        for (const ev of body.events) fn(ev);
      } catch {
        await new Promise((r) => setTimeout(r, 2000));
      }
    }
  })();
}

/** Report something to the terminal the desktop app was started from (no-op in a browser). */
export function log(message) {
  if (isTauri) tauri.core.invoke('ui_log', { message: String(message) }).catch(() => {});
}
if (isTauri) {
  window.addEventListener('error', (e) => log(`error: ${e.message} (${(e.filename || '').split('/').pop()}:${e.lineno})`));
  window.addEventListener('unhandledrejection', (e) => log(`unhandled: ${e.reason && e.reason.message ? e.reason.message : e.reason}`));
}

/** Native folder chooser where there is one; null means "ask inside the page instead". */
export async function pickFolder() {
  if (!isTauri) return null;
  try {
    return (await tauri.core.invoke('pick_folder')) || undefined;
  } catch {
    return null;
  }
}

/** Open an https address in the browser. Returns false when it could not be opened. */
export async function openUrl(url) {
  try {
    if (isTauri) {
      await tauri.core.invoke('open_url', { url });
      return true;
    }
    // `noopener` would make open() return null even on success, so sever the opener by hand.
    const w = window.open(url, '_blank');
    if (!w) return false;
    w.opener = null;
    return true;
  } catch {
    return false;
  }
}
