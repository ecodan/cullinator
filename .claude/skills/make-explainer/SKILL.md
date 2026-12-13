---
name: make-explainer
description: Use when asked to rebuild, refresh, change or add to Cullinator's narrated explainer video (or make a new explainer/tutorial video of the app). Covers the explainer/ pipeline: synthetic demo shoot, Playwright director, Kokoro narration, Hyperframes render, verification.
---

# Make or refresh a Cullinator explainer

The pipeline lives in `explainer/` (read `explainer/README.md` first, it is short). It records the real UI via
`cull serve` on a synthetic shoot, narrates with local Kokoro TTS, and renders captions, key caps and a window frame with
Hyperframes. Output: `explainer/out/cullinator-overview.mp4` (git-ignored). Design: `.specs/2026-12-13-explainer-video-design.md`
if you have it.

## Rebuild after a UI change (the common case)
1. `cargo build --release -p cullinator-cli` (the director drives `target/release/cull`).
2. `bash explainer/build.sh --quality draft` to iterate, `--quality high` for the final. About 4 minutes.
3. `python3 -m explainer.verify`, then **look at** `explainer/out/frames/*.png` (one per scene): captions inside the frame, no
   tour pop-ups, no real paths, key caps legible. Passing checks do not replace looking.
4. Tests: `python3 -m unittest discover -s explainer/tests -t .` (`EXPLAINER_REUSE=1` reuses the last recording; a full run re-records).

If a scene fails, the error names the scene and selector and `explainer/out/debug-<scene>.png` shows the screen. Fix the
selector in `explainer/director.py`, never add a sleep. Selectors use the app's own strings via `tr("key")` from
`app/ui/locales/en.json`, so a renamed string breaks the scene on purpose.

## Change the story
- **Narration:** edit `explainer/script.txt` (one blank-line separated paragraph per scene, order in `explainer/scenes.py`). Rebuild.
- **Add or remove a scene:** update `SCENES` in `scenes.py`, add a paragraph, add `scene_<id>` in `director.py`, add its title in
  `TITLES` in `video/build_compositions.py`. A scene's length is `max(narration, actions) + 0.8 s` (0.4 s pause plus the
  0.4 s crossfade overlap). Add a failing test in `tests/test_director_beats.py` first.
- **A different video (another topic):** copy the pattern, not the scenes: new `script.txt`, new scene functions; keep
  `director_core.py`, `build_compositions.py` and `verify.py` as they are.

## Hard-won rules (each one cost a debugging session)
- Record with Playwright's **bundled Chromium**. Installed Chrome's video loses the bottom 89 px of every frame. One-time:
  `python3 -m playwright install chromium ffmpeg`.
- The beats clock starts when the page is created (that is when the video starts). Starting it earlier makes every key cap late.
- Verify that a key or click **did something** (wait for its result), not only that its selector exists. A range input
  swallows arrow keys as navigation; drag it (`drag_slider`) and assert the value changed.
- `--only <scene>` writes to `explainer/out/only-<scene>/`, never over the full recording.
- Caption timings are cached per narration take (hash of the wav); changed audio re-transcribes automatically.
- Never show a real path or name: demo folders are `/tmp/cull-demo/...` only; `verify.py` greps for `/Users/`, the account name and `dan`.
- Isolation is non-negotiable: temp `CULLINATOR_HOME`, `CULLINATOR_TRASH_DIR`, `CULLINATOR_NO_ANALYSIS=1`, synthetic photos only.
- Run Python as modules from the repo root (`python3 -m explainer.director`).

## Do not
- Commit or push the MP4 or anything under `explainer/out/`, or media under `explainer/video/media/`.
- Upload it. Upload to YouTube (Unlisted) and the URL hand-off are the maintainer's step.
- Commit unless asked (see CLAUDE.md).
