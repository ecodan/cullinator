# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is
Cullinator: a photo-culling tool for large raw shoots (Canon CR3/CR2, Nikon NEF, Sony ARW, JPEG). Stage 1 (cull viewer) is built. The Assistant is built (2026-11-30; not yet tried with a real model). Import is built (2026-11-30; tested with synthetic cards and a copy of the test folder, not a real card reader); Organize (the third tab, formerly Finish) is built (2026-12-02, as lanes; tried by Dan on the test folder, not yet on the real archive). Quick edits are built (2026-12-05; which editors honour the handed-off XMP is not yet checked).

- Design: `docs/superpowers/specs/2026-11-28-cullinator-design.md` (read before changing behaviour)
- Stage 1 plan and deviations: `docs/superpowers/plans/2026-11-28-stage1-cull-viewer.md`
- UI mocks: https://claude.ai/artifact/8Ef1EtyPR8h6cowmDdMEY3

## Commands
Rust is pinned in `rust-toolchain.toml`. There is no npm or bundler step: `app/ui` is plain ES modules.

```
cargo build --release                      # core, CLI (`cull`) and desktop app (`cullinator`)
cargo test -p cullinator-core -p cullinator-cli
cargo test -p cullinator-core --test core pending_files_are_flagged_and_recover   # one test
./target/release/cullinator [folder]       # desktop app (Tauri). UI is embedded at build time: rebuild after UI edits
./target/release/cull serve [folder]       # same UI at http://127.0.0.1:4173/?token=... (the URL is printed), served from app/ui live (no rebuild for UI edits)
./target/release/cull scan|list|mark|edit ...   # see `cull --help`
node --check app/ui/<file>.js              # the only JS check there is; no JS test suite yet
scripts/coverage.sh                        # line coverage per file (needs only rustup's llvm-tools); `scripts/coverage.sh missed core/src/x.rs` lists uncovered lines
cargo test -p cullinator-core --test ollama -- --ignored   # optional: the Assistant against a local Ollama model (CULLINATOR_OLLAMA_MODEL, else the first tools-capable model)
```

`CULLINATOR_HOME=<dir>` redirects settings, plugins, cache and fallback state (tests rely on it; use it when experimenting so the user's real settings are untouched). Use `cull serve` plus a browser to test UI changes: the desktop window cannot be screenshotted from here.

## Architecture
The core owns all state and file access; front ends hold only a view.

- `crates/core`: `api.rs` is the single door (`Core::handle(Request) -> JSON`, `Core::image(kind, id, long)`, events via `subscribe()`). `shoot.rs` is one open folder: scan, background thumbnail/metadata worker, marks, queries. Browsing never decodes raw data; `preview.rs` extracts the camera's embedded JPEG and `imaging.rs` sends it at the requested size. State is SQLite at `<folder>/.cullinator/state.sqlite`, or under Application Support when the folder is read-only or on a network volume.
- `crates/cli`: `cull` commands plus `server.rs`, a small loopback-only HTTP server (one request per connection; checks Host and Origin and needs a per-launch token) exposing the same API.
- `app/src-tauri`: thin shell: one `api` command, the `cull://` image/plugin protocol, event forwarding, native folder picker.
- `app/ui`: `core/backend.js` is the only file that knows the transport (Tauri or HTTP). Everything else is registered through `core/registry.js` (modules, editors, automations) and `core/actions.js` (named actions + user keymap). Built-in screens in `modules/` use the same registration calls as plugins (`examples/plugins/hello`).

Assistant: `crates/core/src/assistant/` (`llm.rs` is the only place that touches `genai`; `tools.rs` the tools; `session.rs` the turn loop, proposals, Apply/Undo; `config.rs` reads `agents.json` and `prompts/*.toml`; `memory.rs`). `moves.rs` moves photos whole-or-nothing with Undo; hidden photos have their own table. UI: `app/ui/modules/assistant/panel.js`. Try it without a key: `CULLINATOR_FAKE_MODEL=script.json` (see `crates/cli/tests/cli.rs`), or choose Ollama in the setup (no key; `provider_auth.base_url` in `agents.json` changes the address). Proposals only change anything through `assistant_apply`, which no model tool can call. `cull serve` needs the `?token=` URL it prints.

Import: `crates/core/src/import/` (`scan.rs` reads a source once; `plan.rs` decides every name and conflict without writing; `run.rs` copies; `copy.rs` does the proven copy; `Jobs` in `mod.rs` runs scan/run in the background). Design `docs/superpowers/specs/2026-11-30-import-design.md`, plan `docs/superpowers/plans/2026-11-30-import.md`. UI `app/ui/modules/import/index.js`; CLI `cull import`. `media_time.rs` reads capture time (EXIF, HEIC, QuickTime). `CULLINATOR_TEST_CORRUPT=<file name>` flips a byte of that file's copy before read-back (tests only).

Organize: `crates/core/src/organize/` (`rules.rs` is the model: lanes, and for a lane filed by rules an ordered list, first match wins, of rules and groups with conditions `when`/`camera`/`file_type`/`stars`/`all`/`any`/`not`; `plan.rs` decides every destination without writing; `run.rs` moves keepers and removes dumps; `Jobs` in `mod.rs` runs it in the background). Plan and decisions: `docs/superpowers/plans/2026-11-30-organize.md`. UI `app/ui/modules/organize/index.js`; CLI `cull organize <folder> --rules file.json [--dry-run]`. The Assistant drafts rules with `filing_overview` and `set_filing_rules` (which only puts rules on the screen via the `organize_rules` event). Rules being edited live in `settings.organize_draft`; named reusable sets in `settings.organize_saved`. Tests use `CULLINATOR_TRASH_DIR` (never the real Trash) and `CULLINATOR_TEST_CROSS=1` (forces the copy-and-prove path).

Quick edits: design `docs/superpowers/specs/2026-12-04-quick-edits-design.md`, plan and rulings `docs/superpowers/plans/2026-12-04-quick-edits.md`. `edit.rs` is the model (rotate, straighten, crop, exposure, highlights, shadows, temperature/tint as offsets from as-shot; `Partial` = absolute or `_by` relative change) and geometry; `editing.rs` (impl `Shoot`) handles drafts, saving, undo, and drawing edited photos; `develop.rs` talks to the long-lived Core Image helper `helper/develop.swift` (embedded by `build.rs` like the Vision helper). Unedited photos use the plain embedded-preview path; geometry-only edits are drawn in Rust on the embedded preview; any tonal edit goes through the helper (falls back to geometry with a reason when Core Image cannot develop the file). Edits live in the `edits` table; orientation, crop, angle and exposure are also written to the sidecar (`xmp::write_handoff`, only when `write_sidecars` is on) and only Cullinator's own fields are ever changed or removed. Image URLs carry `&e=<edit_version>`. UI `app/ui/modules/cull/edits.js` (registered with `registerEditor`) and `crop.js`; CLI `cull edit`.

Local recognition: `crates/core/src/analysis.rs` embeds a Swift helper (`crates/core/helper/vision.swift`, compiled by `build.rs` with `swiftc`; empty if unavailable) that runs Apple Vision on cached thumbnails after the thumbnail pass. Results live in the `analysis` table; `Filter.about` and `cull list --about` search them. Set `CULLINATOR_NO_ANALYSIS=1` to skip it in tests.

## Rules that are easy to break
- Import never writes to the source, never replaces a destination file unless the user chose Overwrite (exclusive rename otherwise), reports a file imported only after an uncached read-back hash matched, and takes a per-destination lock. There is no long-term import record: duplicates are found by comparing with what is in the destination now (same name, or same size and hash under any name); only the latest import's file list is kept (for the "Last import" filter).
- Organize is four lanes, one per mark (keep, dump, skip, unmarked; decided 2026-12-02), each with one action: `folder` (all move to one folder), `rules` (filed under a folder by rules), `trash`, `delete`, `leave` (`rules::Lanes`, in `RuleSet.lanes`). Defaults: keep moves to a folder that must be chosen (until then keepers stay; `Plan.needs`), dump goes to the Trash, the rest stay. There is no global archive folder; a lane's folder may be a bare name, meaning a peer of the open folder, and never inside it. A rule set without `lanes` is the older shape (`root` + `rules` for keepers, dumps by `Options.dumps`), still used by `cull organize`; `plan::lanes_of` converts it. On the Organize screen the Assistant is not offered `propose_move` (`tools::defs_for`); it sets lanes through `set_filing_rules` and cannot choose delete. A photo that leaves the folder loses its mark row, but the mark is kept with the move so Undo restores it. It never replaces a different file unless the user chose Replace; a file is moved by exclusive rename, or across disks copied, read back and compared before the original goes (`import::copy::move_verified`, also used by the Assistant's moves). Every file sharing a photo's name travels with it (`Shoot::files_of`). Nothing runs without the confirmed plan (`organize_run` is refused if the counts changed).
- No photo file is ever modified, and stage 1 deletes nothing. Star ratings are written to `.xmp` sidecars by default (`write_sidecars`, on since 2026-11-29; still unverified against any editor). Keep/skip/dump never go in sidecars.
- Stay editor-agnostic: standard XMP fields by default, nothing ON1-specific in the core or UI (see "Editor hand-off" in the design).
- In compare/superimpose, stepping or switching the highlighted photo must emit `cursor`, not `view` (`view` resets zoom).
- UI code must not contain literal user-facing strings (use `t()` and `locales/en.json`), literal colours (theme tokens in `styles.css`), or literal key checks (register an action).
- Read files with positioned reads, not memory mapping; encode images in memory before writing (both measured as large slowdowns otherwise).
- Never send a whole embedded preview to the UI except for `full` (100% zoom).
- Grid tiles must not be rebuilt on cursor moves (it breaks double-click); only restyle them.
- CR3 support is unverified (no sample file yet).
- `crates/spike-core` and `spikes/` are the throwaway prototypes, kept for reference; not built by default.
- Do not commit unless Dan asks.
