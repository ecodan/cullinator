<p align="center"><img src="app/src-tauri/icons/icon.png" width="128" alt="Cullinator icon"></p>

# Cullinator

**Fast photo culling on the Mac, for camera and phone photos alike.** Copy a card in, flick
through thousands of frames, keep the few that matter, and file them away, without waiting on
previews or importing into a catalog first.

- **Instant browsing.** Cullinator shows the JPEG preview each camera embeds in its raw
  files, so moving between frames takes milliseconds. Raw data is decoded only when you zoom
  to 100% or make a tonal edit. JPEGs and iPhone HEIC photos are shown as they are.
- **Live Photos.** A photo with its motion clip beside it is marked LIVE; press **L** to watch
  the motion. The clip always travels with its photo.
- **Your files stay yours.** Photos are never modified. Marks live in a small database next
  to the shoot. Star ratings and simple edits go into standard `.xmp` sidecars, which other
  editors can read.
- **Card to archive.** Import copies a card with verified copies and consistent names. Cull
  marks each frame keep, dump or skip, with a 1–5 score. Organize files the keepers by rules
  and sends the dumps to the Trash.
- **Quick fixes for judging a frame.** Rotate, straighten, crop, exposure, highlights,
  shadows and white balance. These are not a replacement for your editor.
- **Optional Assistant.** Ask in plain words ("dump the blurry ones from the second card",
  "file keepers by month"). It only proposes; nothing changes until you press Apply, and
  you can Undo. It works with Anthropic, OpenAI or a local Ollama model, using your own key.
- **A command line too.** `cull` does everything the app does, so you can script it.

Supported in Cull: Canon CR3/CR2, Nikon NEF, Sony ARW, DNG (including iPhone ProRAW), JPEG,
and HEIC/HEIF (iPhone, and cameras that shoot HEIF). Import also copies other images and
video. CR3 has not yet been checked against a real sample file; reports are welcome.

## Install

1. Download the latest `Cullinator_x.y.z_universal.dmg` from [Releases](https://github.com/ecodan/cullinator/releases).
2. Open it and drag **Cullinator** into **Applications**.
3. On first launch macOS will refuse to open it. The app isn't signed with an Apple
   Developer ID yet, so macOS can't confirm who made it. Open **System Settings → Privacy &
   Security**, scroll down and click **Open Anyway**. Or run this once in Terminal:
   ```
   xattr -dr com.apple.quarantine /Applications/Cullinator.app
   ```

Requires macOS 13 or later, on an Apple Silicon or Intel Mac.

## Use

Open a folder of photos (or pass one on the command line: `Cullinator.app/Contents/MacOS/cullinator <folder>`).
The [user manual](docs/manual/README.md) covers every screen, shortcut and command.

## Build from source

You need Xcode Command Line Tools (for `swiftc`) and [rustup](https://rustup.rs); the Rust
version is pinned in `rust-toolchain.toml`. There is no Node or npm step.

```sh
cargo build --release                       # the app (target/release/cullinator) and the CLI (target/release/cull)
cargo test -p cullinator-core -p cullinator-cli

cargo install tauri-cli --version "^2"      # once, for packaging
cd app/src-tauri && cargo tauri build       # → target/release/bundle/{macos,dmg}/
```

`./target/release/cull serve <folder>` runs the same interface in a browser at the address it
prints, which is handy while developing the UI. Contributors and coding agents should read
[AGENTS.md](AGENTS.md) first.

## Licence

Apache License 2.0. See [LICENSE](LICENSE).
