# Explainer video

Builds a ~90 second narrated, captioned overview of Cullinator from recordings of the real UI on a synthetic shoot.
Design: `.specs/2026-12-13-explainer-video-design.md`. Run everything from the repository root.

## Prerequisites
- macOS with Node 22 (for `npx hyperframes`), FFmpeg (`brew install ffmpeg`) and Rust (see `rust-toolchain.toml`).
- Python 3 with `playwright` and `pillow`, then once: `python3 -m playwright install chromium ffmpeg`.
  The recording uses Playwright's own Chromium; video taken from an installed Chrome loses the bottom 89 px of each frame.
- The first run downloads the Kokoro voice model and creates a private venv at `explainer/out/.venv-tts`.

## Build
    bash explainer/build.sh                    # high quality, a few minutes
    bash explainer/build.sh --quality draft    # fast, for iterating

Output: `explainer/out/cullinator-overview.mp4`. Everything under `explainer/out/` is git-ignored.
The stages are: release `cull` → narration (`tts.sh`) → `director.py` (drives `cull serve` in a browser and writes
`recording.webm` and `beats.json`) → `video/build_compositions.py` → `hyperframes render`.
Nothing touches your settings or photos: the recording uses a throwaway `CULLINATOR_HOME`, a stand-in Trash, and
synthetic photos under `/tmp/cull-demo/`, so no real path or name appears on screen.

## Change the narration
Edit `explainer/script.txt` (one blank-line separated paragraph per scene, in the order of `explainer/scenes.py`) and
rebuild. Each scene is as long as its narration or its on-screen actions, whichever is longer, plus 0.4 s.

## Refresh after the UI changes
Rebuild. The director finds controls by the app's own English strings in `app/ui/locales/en.json`; if one moves it stops
with the scene name and the selector instead of recording a wrong frame. Fix the selector in `explainer/director.py`.
Quick checks without a full render: `python3 -m explainer.director --only grid --headed` and
`cd explainer/video && npx hyperframes check`.

## Published
Current version: https://youtu.be/1miKDW8XsaU (Unlisted).

## Upload
Upload `cullinator-overview.mp4` to YouTube as **Unlisted**, then give the URL to whoever is building the in-app help
(plan 3): the Help window opens it in the default browser.

## Verify a render
    python3 -m explainer.verify
Checks size, frame rate, duration, audio and that no personal string is in any text, and writes one frame per scene to
`explainer/out/frames/` to look at.

## Tests
    python3 -m unittest discover -s explainer/tests -t .
The director tests run the real director (about two minutes). `EXPLAINER_REUSE=1` checks the last recording instead.
