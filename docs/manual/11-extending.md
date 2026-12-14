# 11. Extending Cullinator with plugins

Plugins are small JavaScript files that add things to the app. This chapter is only a short introduction; it is for people comfortable with a little JavaScript. You do not need plugins to use Cullinator.

**Security:** a plugin runs with the app's access to the open folder. It can read and mark every photo in it. Enable only plugins you trust. They are off until you turn them on in **Settings → Plugins**.

## What a plugin can add

| Kind | What it is |
|---|---|
| **Automation** | A named command over the selection or the whole folder (for example "Keep everything scored 4 or 5"). It appears in the Library of Cull, and in **Settings → Keyboard**, where you can give it a key. |
| **Module** | A new stage on the left rail next to Import, Cull and Organize. |
| **Editor** | A section in the inspector's **Quick edits** area (the right panel in Cull). |
| **Action** | A named command that can be bound to a key. |

The built-in screens use the same registration calls that plugins do.

## Installing a plugin

1. Put the plugin's folder in `~/Library/Application Support/cullinator/plugins/<id>/`. It contains a `plugin.json` and the JavaScript file it names.
2. Open **Settings → Plugins**, tick the plugin, and click **Reload to apply plugin changes**.

A plugin that fails to load shows a message naming it and the error. A plugin's id is its folder name; use only letters, digits, `-` and `_`, because folders named any other way are silently ignored. In `plugin.json`, `main` defaults to `main.js` and `name` to the folder name; `kinds` is only informational. The script must export `activate(api)` (it may be `async`); without it the plugin fails with "no activate(api) export".

To debug a plugin, run `cull serve` and open the app in a browser: its developer console shows your `console.log` output and errors.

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

### Automations

`registerAutomation` takes `id`, `title` and `run(ctx)`, and optionally `keys` (default key bindings, used on the Cull screen only). `ctx` has `ids` (the selected photos), `items` (those photos' details), `all` (every photo shown) and `order` (their order).

### Module options

`registerModule` takes `id`, `title`, `order` and `mount(host)`. `host` has the places to draw into: `left`, `main`, `details`, `status`, `toolbar`, `toolbarEnd` and `scope`. `mount` may return a function that is called to clean up when the module is closed. There are also these optional settings:

| Option | What it does |
|---|---|
| `icon` | The name of a built-in icon for the rail button. The default is `'more'` (three dots); an unknown name draws an empty icon. The names are: `grid`, `single`, `compare`, `super`, `search`, `chevron`, `chevron-r`, `chevron-l`, `folder`, `sparkle`, `gear`, `check`, `x`, `flag`, `star`, `image`, `arrow-r`, `plus`, `keyboard`, `eye`, `sidebar`, `rotate`, `crop`, `info`, `import`, `organize`, `lens`, `more`, `undo`, `zoom`, `zoom-out`, `filter`, `pin`, `library`, `skip`, `play`, `fit` and `film`. |
| `label` | The rail button's text, when it should differ from `title`. Defaults to `title`. |
| `leftPanel` | `'sidebar'` (the default) gives the module an ordinary left panel; `'library'` makes that panel the Library drawer, which floats or pins and is toggled with **B**. |
| `usesRightPanel` | `true` shows the inspector panel beside the module. Default `false`. |
| `align` | `'end'` puts the button at the bottom of the rail, with Settings. |

### Overlay actions

`registerAction` takes `id`, `title`, `keys` and `run`, and optionally `when()` and `views`. Two more options are for things that float above the screen, such as a drawer or a menu:

- `layer: 'overlay'`: while the action's `when()` passes, it wins over module and global actions on the same key (typically **Esc**), and sharing a key with an ordinary action is not reported as a conflict in **Settings → Keyboard**.
- `exclusiveWith: ['other.action.id']`: names actions that can never be active at the same time as this one, so a shared key is not a conflict. Your `when()` functions must make that true.

```js
api.registerAction({
  id: 'hello.close-panel', title: 'Close the hello panel', keys: ['Escape'],
  layer: 'overlay', when: () => panelIsOpen, run: () => closePanel(),
});
```

A plugin runs inside the app with the app's full power: it can use the same requests as the command line, including moving and deleting files and talking to the Assistant. Only install plugins you trust.
