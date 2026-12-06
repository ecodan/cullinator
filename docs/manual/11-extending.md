# 11. Extending Cullinator with plugins

Plugins are small JavaScript files that add things to the app. This chapter is only a short introduction; it is for people comfortable with a little JavaScript. You do not need plugins to use Cullinator.

**Security:** a plugin runs with the app's access to the open folder. It can read and mark every photo in it. Enable only plugins you trust. They are off until you turn them on in **Settings → Plugins**.

## What a plugin can add

| Kind | What it is |
|---|---|
| **Automation** | A named command over the selection or the whole folder (for example "Keep everything scored 4 or 5"). It appears in the left panel of Cull, and in **Settings → Keyboard**, where you can give it a key. |
| **Module** | A new tab in the workflow bar next to Import, Cull and Organize. |
| **Editor** | A section in the **Quick edits** area of the Details panel. |
| **Action** | A named command that can be bound to a key. |

The built-in screens use the same registration calls that plugins do.

## Installing a plugin

1. Put the plugin's folder in `~/Library/Application Support/cullinator/plugins/<id>/`. It contains a `plugin.json` and the JavaScript file it names.
2. Open **Settings → Plugins**, tick the plugin, and click **Reload to apply plugin changes**.

A plugin that fails to load shows a message naming it and the error.

## The example plugin

The project includes one in `examples/plugins/hello`. Its `plugin.json`:

```json
{
  "name": "Hello plugin",
  "version": "0.1.0",
  "description": "Sample: one automation and one extra workflow step.",
  "main": "main.js",
  "kinds": ["automation", "module"]
}
```

And the heart of `main.js`:

```js
export function activate(api) {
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
}
```

The `api` object offers `registerModule`, `registerAction`, `registerEditor`, `registerAutomation`, `call` (core requests), `setMark`, `setScore`, `setFilter`, `refresh`, `state`, `on`, `toast`, `h` (build page elements) and `t` (translate text). The sample file shows a module as well.

Plugins cannot use the Assistant, API keys or file-moving requests.
