# UI direction mockups

Static HTML drawings of the redesign ideas in the UI review. They are **not** the app:
no core calls, no modules, no build step. They exist so the directions can be compared
side by side before any of `app/ui` is changed.

Open the contact sheet:

```sh
open docs/design/mockups/index.html
```

- `index.html` — all four drawings side by side (current + three directions).
- `current.html` — the shipping UI, redrawn at the same 1280×800 size.
- `option-a.html` — **Quiet**: one toolbar, one filter row, photographs fill the window.
- `option-b.html` — **Native**: a calm three-pane macOS window.
- `option-c.html` — **Darkroom**: icon rail, large single/compare canvas, filmstrip.
- `shared.css` / `shared.js` — the app's theme tokens, small component primitives,
  CSS stand-ins for photos, an SVG icon sprite, and the light/dark toggle.

Each option page also draws its Import and Organize treatment below the main window.
The theme button (bottom right of every page) switches light/dark; the choice is
remembered in `localStorage`.

Nothing here is wired to `crates/`, `app/ui` or the CLI. When a direction is chosen,
implement it in `app/ui` against the existing core API and delete or archive these
drawings.