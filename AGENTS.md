# AGENTS.md

Guidance for coding agents (and humans) working on Cullinator. Read it before changing anything;
the rules near the end are the ones that are easy to break.

## What this is
Cullinator is a macOS photo-culling app for large raw shoots and phone photos (Canon CR3/CR2,
Nikon NEF, Sony ARW, DNG, JPEG, HEIC/HEIF, Live Photos). It has three tabs: **Import** (card → folder, with verified copies), **Cull**
(grid, single, compare and superimpose views; keep/dump/skip marks and scores; quick edits)
and **Organize** (file keepers by rules, remove dumps). It also has an optional AI
**Assistant** and a `cull` CLI that exposes the same features.

The guiding constraints:
- **Speed first.** Browsing uses the camera's embedded JPEG preview and never decodes raw data.
  Only formats without one (HEIC, a DNG with just a thumbnail) are decoded, by macOS.
- **Never modify a photo file.**
- **Stay editor-agnostic.** Anything handed to other editors goes in standard XMP sidecars.

The user manual (`docs/manual/`) describes the intended behaviour; update it whenever
user-facing behaviour, a shortcut or a CLI flag changes. The maintainer's design documents and
implementation plans live in `.specs/`, which is kept out of the repository; if you have them,
read the relevant one before changing behaviour (they are the authority, and record the
decisions taken).

## Commands
Rust is pinned in `rust-toolchain.toml`. `swiftc` (Xcode Command Line Tools) builds two small
helpers. There is no npm or bundler step: `app/ui` is plain ES modules.

```sh
cargo build --release                      # core, CLI (`cull`) and desktop app (`cullinator`)
cargo test -p cullinator-core -p cullinator-cli
cargo test -p cullinator-core --test core pending_files_are_flagged_and_recover   # one test
./target/release/cullinator [folder]       # desktop app (Tauri). The UI is embedded at build time: rebuild after UI edits
./target/release/cull serve [folder]       # same UI at http://127.0.0.1:4173/?token=... (URL printed), served from app/ui live
./target/release/cull --help               # every CLI command
node --check app/ui/<file>.js              # syntax check for one file
node --test 'app/ui/tests/*.test.mjs'      # JS tests (Node 22 built-in runner, no npm); includes the locale-key check
scripts/ui-preview.sh [dir]                # serve a synthetic 60-photo shoot with an isolated home; prints the URL
python3 scripts/ui-smoke.py                 # browser smoke test of the UI (needs `pip install playwright pillow` and a release `cull`); `--headed`, `--keep-shots DIR`
scripts/coverage.sh                        # line coverage per file (needs rustup's llvm-tools); `scripts/coverage.sh missed core/src/x.rs` lists uncovered lines
cargo test -p cullinator-core --test ollama -- --ignored   # optional: the Assistant against a local Ollama model
cd app/src-tauri && cargo tauri build      # .app and .dmg (needs `cargo install tauri-cli --version "^2"`)
```

**Isolate every experiment.**
- `CULLINATOR_HOME=<dir>` redirects settings, plugins, cache and fallback state. Tests rely on
  it; use it for any manual run so a real user's settings are untouched.
- `CULLINATOR_NO_ANALYSIS=1` skips Apple Vision analysis.
- `CULLINATOR_TRASH_DIR=<dir>` stands in for the Trash.
- Work on copies of photos, never on someone's originals.
- To test UI changes, use `cull serve` and a browser (for example Playwright). The desktop
  window can't be automated from an agent.

## Architecture
The core owns all state and file access; front ends hold only a view.

- **`crates/core`** (`cullinator-core`)
  - `api.rs` is the single door: `Core::handle(Request) -> JSON`, `Core::image(kind, id, long)`,
    and events via `subscribe()`.
  - `shoot.rs` is one open folder: scan, the background thumbnail/metadata worker, marks,
    queries.
  - `formats.rs` is the one table of file formats: extensions, kind (`raw`/`jpeg`/`heic`/
    `image`/`video`), whether Cull shows it, how to read a preview, Import's ranking. Scan,
    Import, Organize, moves and previews all ask it.
  - `preview.rs` gets the picture to show by trying the format's readers in order: the
    camera's embedded JPEG, the file itself for a JPEG, or `decode.rs` (the ImageIO helper
    `helper/decode.swift`, a small pool of processes) for HEIC and raws without a usable
    preview. `imaging.rs` sends it at the requested size.
  - Live Photos: `scan.rs` sets an item's `motion` when a same-named MOV/MP4 sits beside it;
    `clip.rs` serves it in byte ranges (`Core::motion`), at `/motion/<id>` (server) and
    `cull://localhost/motion/<id>` (app). WebKit video needs the ranges.
  - State is SQLite in `state.rs`, stored at `<folder>/.cullinator/state.sqlite`, or under
    Application Support when the folder is read-only or on a network volume.
  - Other modules: `xmp.rs` (sidecars), `settings.rs`, `cache.rs` (thumbnail cache, safe to
    delete), `paths.rs`, `exif.rs`, `media_time.rs` (capture time from EXIF, HEIC and
    QuickTime), `plugins.rs`.
- **`crates/cli`** (`cull`): the commands, plus `server.rs`, a small HTTP server that exposes
  the same API.
  - It only listens on this computer (loopback).
  - It handles one request per connection.
  - It checks the Host and Origin headers and needs a token that is new at each launch.
- **`app/src-tauri`**: a thin shell. It has one `api` command, the `cull://` protocol for
  images and plugins, event forwarding, and the native folder picker.
- **`app/ui`**:
  - `core/backend.js` is the only file that knows the transport (Tauri or HTTP).
  - Everything else is registered through `core/registry.js` (modules, editors, automations)
    and `core/actions.js` (named actions and the user keymap).
  - The built-in screens in `modules/` use the same registration calls as plugins (see
    `examples/plugins/hello`).
  - `core/shell.js` draws the frame and hands each module its slots:
    - the left rail (one button per registered module, using its `icon`);
    - the top bar (`toolbar`, `toolbarEnd`);
    - `scope` (the filter chips and "N of M" count under the top bar);
    - the left panel: a pinned sidebar the module owns (`#left-body`), or, with
      `leftPanel: 'library'`, the Library drawer, whose header the shell draws;
    - the inspector (right panel), and `status` (the status bar).
  - Shared helpers (each has a `node --test` file):
    - `core/icons.js`: the inline SVG icon set.
    - `core/ui.js`: `disclosure` (sections that remember if they are open), `stars`, `keycap`.
    - `core/popover.js`: menus.
    - `core/flow.js`: the Grid and Darkroom flow rules and the Library pin rule.
    - `core/filters.js`: the filter chips and counts.
  - An action with `layer: 'overlay'` (floating Library, menus) beats other actions on its
    key while its `when()` passes. Cull's `modules/cull/scope.js` and `status.js` draw the
    scope bar and the status bar.

### Feature areas

**Assistant** (`crates/core/src/assistant/`)
- Files:
  - `llm.rs` is the only file that touches the `genai` crate.
  - `tools.rs` holds the tools the model can call. `read_help` is read-only: it searches and reads the compiled-in manual
    through `help::read`, and `session::system_prompt` adds `help::contents()` (the manual's table of contents) in code, so a
    prompt override still gets it.
  - `session.rs` runs the turn loop, proposals, and Apply/Undo.
  - `config.rs` reads `agents.json` and `prompts/*.toml`.
  - `memory.rs` holds what the Assistant remembers.
- Proposals change nothing until `assistant_apply` runs, and no model tool can call it.
- `moves.rs` moves photos whole-or-nothing, with Undo.
- UI: `app/ui/modules/assistant/panel.js`.
- To try it without a key, use `CULLINATOR_FAKE_MODEL=script.json` (see
  `crates/cli/tests/cli.rs`) or a local Ollama model.

**Import** (`crates/core/src/import/`)
- Files:
  - `scan.rs` reads a source once.
  - `plan.rs` decides every name and conflict without writing anything.
  - `run.rs` copies.
  - `copy.rs` does the proven copy.
  - `Jobs` in `mod.rs` runs scans and runs in the background.
- UI: `modules/import/index.js`. CLI: `cull import`.
- `CULLINATOR_TEST_CORRUPT=<file name>` flips one byte of that file's copy before it is read
  back. Tests only.

**Organize** (`crates/core/src/organize/`)
- Files:
  - `rules.rs` is the model: lanes, and, for a lane filed by rules, an ordered list of rules
    and groups where the first match wins. Conditions are
    `when`/`camera`/`file_type`/`stars`/`all`/`any`/`not`.
  - `plan.rs` decides every destination without writing anything.
  - `run.rs` moves and removes files.
  - `Jobs` in `mod.rs` runs a plan in the background.
- UI: `modules/organize/index.js`. CLI: `cull organize`.
- The Assistant drafts rules with `filing_overview` and `set_filing_rules`. The latter only
  puts rules on the screen, via the `organize_rules` event.
- `CULLINATOR_TEST_CROSS=1` forces the copy-and-prove path that moves across disks use.

**Quick edits**
- Files:
  - `edit.rs` is the model and the geometry. Edits are rotate, straighten, crop, exposure,
    highlights, shadows, and temperature/tint as offsets from the camera's own values. A
    `Partial` is a change: absolute values, or relative `_by` values.
  - `editing.rs` (`impl Shoot`) handles drafts, saving, undo, and drawing edited photos.
  - `develop.rs` talks to the long-lived Core Image helper, `helper/develop.swift`, through
    `helper_io.rs` (shared by all helpers: wire protocol, timeouts, restarts).
- How a photo is drawn:
  - Unedited photos take the plain embedded-preview path.
  - Edits that only change geometry are drawn in Rust on the embedded preview.
  - Any tonal edit goes through the helper. If Core Image can't develop the file, it falls
    back to drawing the geometry and reports why.
- Edits live in the `edits` table. Image URLs carry `&e=<edit_version>`.
- UI: `modules/cull/edits.js` and `crop.js`. CLI: `cull edit`.

**Outside agents** (`crates/core/src/agent/`)
- `tools.rs` is the one tool set, classed `read` or `change` in `defs()`; `call` checks the class once
  against `Settings::agents_may_change` (default off). Each tool maps onto a core `Request`. An agent can
  never delete for good or overwrite (refused in words), and `organize_run` needs the counts of a plan.
- `mcp.rs` is JSON-RPC for the Model Context Protocol (no transport). `link.rs` carries it: stdio for
  `cull mcp` / `cullinator mcp`, and a 0600 Unix socket (`<support>/agent.sock`) the running app and
  `cull serve` listen on, so `mcp` forwards to the app when it is open and owns a core when not.
- `acp.rs` is the Agent Client Protocol client: `Settings::outside_agent` (a command line) makes
  `assistant/outside.rs` run the panel's turns through that agent, given our tools as an MCP server. It
  offers no fs or terminal service and approves a permission request only when the title is exactly one of our tool
  names and the kind is not execute/edit/delete/move/fetch (a title that merely mentions `cullinator` is declined). It is not a
  sandbox: the agent's own permission mode governs what it does elsewhere. Tests use
  `tests/fixtures/fake_acp_agent.py`.
- "In scope" is the filter of the most recent `query` (`Core::scope`). Change a tool's class only with the
  manual (`docs/manual/12-agents.md`) and the tests that pin it.

**Help** (`crates/core/src/help.rs`, `app/ui/core/help.js`)
- The user manual is compiled into the core with `include_str!` (`CHAPTERS`), split at headings
  into sections and rendered once. Raw HTML is escaped and only `help:` and `https://` links
  survive. Requests: `help_index`, `help_page`, `help_search`; the CLI has `cull docs`.
- Keep the chapter file names (they are the page ids) and the headings the "?" buttons point at
  (`PANE_TOPICS` in `help.rs`); `manual_integrity` fails if a pane target or an internal link
  stops resolving. A new chapter file must be added to `CHAPTERS`.
- Keeping it current: `help::manual_hash` (also `cull docs --version`) fingerprints the compiled-in
  manual and `release.yml` compares it with `docs/manual/`. Tests derive facts from the code: every
  `cull --help` flag and command, every file format and (in the UI smoke test) every registered
  shortcut must appear in the manual; an action may be exempt only through the commented
  `UNDOCUMENTED` list in `scripts/ui-smoke.py`.
- The docs alarm: `scripts/check-docs.sh` (CI on pull requests, and `release.yml` against the
  previous tag) fails when user-facing code (`app/ui/modules/`, `locales/en.json`, `shell.js`, the
  CLI, settings, formats, the API) changed and `docs/manual/` did not. A change that truly needs no
  documentation says so in a commit message: `Docs: none (<reason>)`. The alarm proves the docs were
  touched, not that they are right: run an independent no-context audit of the manual against the
  code before each release.
- The overlay holds no text of its own: all of it is the manual. Pane buttons use `helpButton(key)`.

**Local recognition** (`analysis.rs`)
- An embedded Swift helper (`helper/vision.swift`) runs Apple Vision on cached thumbnails.
- Results live in the `analysis` table. They power "Contains" in the UI and `cull list --about`.

**Swift helpers**
- `crates/core/build.rs` compiles them with `swiftc`, targeting the oldest supported macOS
  (13).
- If `swiftc` is missing, it builds empty helpers and the feature reports itself unavailable.
  Guard any newer API with `#available`.

**Adding a file format**
- Add a row to `FORMATS` in `formats.rs`. If an existing `Reader` can read it (`Tiff` for most
  TIFF-based raws, `System` for anything macOS opens), that is all; set `cull: true` once it
  has been tried on real files.
- A new way of getting pixels is a new `Reader` variant and a function in `preview.rs`. It
  must return the stored pixels plus the EXIF orientation (not turned upright), and
  `Preview.width/height` must be the size `full` sends.
- Camera fields come from `exif.rs` (`read_exif` dispatches by extension).
- UI: a `grid.kind.<kind>` and `filter.kind.<kind>` string, and the kind in the filter list in
  `modules/cull/panels.js`.
- Tests: synthetic fixtures only (`crates/core/tests/fixtures/`, made by `make_heic.swift` and
  ffmpeg), never real camera or phone files.

## Conventions

**Rust**
- Annotate types on `let` bindings and in every function signature.
- Keep imports at the top of the file.
- Use `anyhow::Result` and add context to errors (`.with_context(|| ...)`).
- Write doc comments that say why, not what.
- Tests:
  - `crates/core/tests/*.rs` and `crates/cli/tests/cli.rs` are integration tests.
  - Unit tests sit in `#[cfg(test)] mod tests` next to the code.
  - Integration tests that open a shoot take the `isolated()` guard. It gives a private
    `CULLINATOR_HOME` and runs those tests one at a time.
  - Synthetic raws come from `make_raw`/`make_jpeg`. Don't commit real camera files.
  - A behaviour change or bug fix starts with a failing test.

**UI (`app/ui`)**
- Write no user-facing text in code. Use `t('key')` and add the key to `locales/en.json`.
- Write no colour values in code. Use the theme tokens in `styles.css`.
- Write no key checks such as `e.key === 'x'`. Register a named action with default keys and
  a `views` scope, so users can rebind it and conflicts are detected.
- Talk to the core only through `core/backend.js` (`call`, `imageUrl`). Other modules must
  not use `fetch` or Tauri directly.
- Register new screens and editors through `core/registry.js`, as a plugin would.
- Restyle grid tiles on cursor moves; never rebuild them (rebuilding breaks double-click).
- In compare and superimpose, stepping or switching the highlighted photo emits `cursor`,
  not `view` (`view` resets zoom).
- Every `subscribe`/`on…` function (`onActionsChanged`, `onRegistryChanged`, events) must
  return an unsubscribe function: a module's unmount calls them all, and one non-function
  breaks the whole teardown.
- Two overlay actions on one key whose `when()` can never both pass must say so with
  `exclusiveWith`, or Settings → Keyboard reports a false conflict.
- The Library header is the shell's. Only `#left-body` belongs to the module; a module that
  clears the whole panel removes the pin button.
- No `color-mix()` in new CSS (only macOS 13.0/13.1's Safari lacks it, but the oldest supported macOS must render it): add a theme token instead.
- A flow (Grid, Darkroom) changes only the start view, where Escape goes, and whether the
  Library starts pinned. Don't add other flow-specific behaviour.

**Performance**
- Read files with positioned reads, not memory mapping.
- Encode images in memory before writing them.
- Never send a whole embedded preview to the UI except for `full` (100% zoom).

Each of these was measured as a large slowdown when broken.

## Rules that are easy to break
- **Photos are never modified.**
  - Cullinator writes only its own state database, the thumbnail cache, and `.xmp` sidecars.
  - In a sidecar, it changes only its own fields, and only when its own value changed.
  - Star ratings go in sidecars when the `write_sidecars` setting is on. So do quick edits'
    orientation, crop, angle and exposure.
  - Keep, skip and dump marks, white balance, highlights and shadows never go in sidecars.
- **Stay editor-agnostic.** Use standard XMP fields only. Nothing specific to one editor
  goes in the core or the UI.
- **Import** never writes to the source. It never replaces a destination file unless the user
  chose Overwrite; otherwise it renames exclusively. It reports a file imported only after an
  uncached read-back hash matches. It takes a lock per destination.
  - There is no long-term import record. Duplicates are found by comparing with what is in
    the destination now: the same name, or the same size and hash under any name.
- **Organize** has four lanes, one per mark (keep, dump, skip, unmarked). Each lane has one
  action: `folder`, `rules`, `trash`, `delete` or `leave`.
  - Defaults: keepers move to a folder the user must choose (until then they stay), dumps go
    to the Trash, and the rest stay.
  - A lane's folder may be a bare name, meaning a folder beside the open one. It is never
    inside the open folder.
  - Nothing runs without the confirmed plan. `organize_run` is refused if the counts changed
    since.
  - It never replaces a different file unless the user chose Replace.
  - A move uses an exclusive rename, or across disks a copy that is read back and compared
    before the original goes (`import::copy::move_verified`).
  - Every file sharing a photo's name travels with it (`Shoot::files_of`).
  - A photo that leaves keeps its mark and edit in the move record, so Undo restores both.
- **The Assistant only proposes.** On the Organize screen it isn't offered `propose_move`, and
  it can't choose delete.
- **Tests never touch the real Trash, real settings or real photos.**
- `crates/spike-core` and `spikes/` are throwaway prototypes, kept for reference and not
  built by default.

## Status and known gaps
- CR3 support hasn't been verified against a real sample file.
- HEIC, DNG (iPhone ProRAW) and Live Photos have been tested with synthetic files only, not with
  files from an iPhone or a camera. Real Live Photo movies are HEVC; playback relies on
  WebKit's HEVC support.
- Which editors honour the XMP hand-off (orientation, crop, exposure) is still being checked.
  `edit::crop_to_sidecar_frame` is the identity until it is.
- Builds are ad-hoc signed (no Developer ID). Releases are one universal build (Apple Silicon and Intel), made by `.github/workflows/release.yml` when a `v*` tag is pushed; the tag must match `version` in `tauri.conf.json`. Building the Intel half needs `nasm` (`brew install nasm`).
- The repository uses SHA-256 object IDs. Tools that only understand SHA-1 repositories (and possibly `actions/checkout`) will not work with it; the workflow clones with plain `git`.
