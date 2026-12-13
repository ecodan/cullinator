// Sample Cullinator plugin. Copy this folder to
//   ~/Library/Application Support/cullinator/plugins/hello/
// then enable it in Settings > Plugins and reload.
//
// A plugin is one JS file exporting activate(api). The api object offers:
//   registerModule, registerAction, registerEditor, registerAutomation,
//   call (core requests), setMark, setScore, setFilter, refresh, state, on, toast, h, t
export function activate(api) {
  // An automation: a named command over the selection or the whole shoot. It shows up in the
  // Cull Library and in Settings > Keyboard, where it can be given a key.
  api.registerAutomation({
    id: 'keep-top-scores',
    title: 'Keep everything scored 4 or 5',
    async run(ctx) {
      const ids = ctx.all.filter((item) => item.score >= 4 && item.mark !== 'keep').map((item) => item.id);
      if (!ids.length) { api.toast('Nothing new to keep.'); return; }
      await api.setMark(ids, 'keep');
      api.toast(`Marked ${ids.length} photo(s) as keep.`);
    },
  });

  // A module: a stage in the left rail.
  api.registerModule({
    id: 'hello-stats',
    title: 'Stats',
    icon: 'info', // optional: a built-in icon for the rail button
    order: 40,
    mount(host) {
      const byCamera = new Map();
      for (const item of api.state.items.values()) {
        const camera = (item.meta && item.meta.model) || 'Unknown camera';
        const row = byCamera.get(camera) || { total: 0, keep: 0 };
        row.total += 1;
        if (item.mark === 'keep') row.keep += 1;
        byCamera.set(camera, row);
      }
      const h = api.h;
      host.main.append(h('div', { class: 'page' },
        h('h1', {}, 'Stats by camera'),
        h('div', { class: 'card' },
          byCamera.size
            ? h('dl', { class: 'meta' }, [...byCamera].map(([camera, row]) => [h('dt', {}, camera), h('dd', {}, `${row.keep} kept of ${row.total}`)]))
            : h('p', { class: 'muted' }, 'Open a folder first.'))));
    },
  });
}
