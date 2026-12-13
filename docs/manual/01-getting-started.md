# 1. Getting started

## Requirements

- macOS 13 (Ventura) or newer.
- An Apple Silicon or Intel Mac (the published build runs on both).
- Some features use macOS's own image technology: the **Contains** search (Apple Vision) and the tonal quick edits (exposure, highlights, shadows, temperature, tint; Core Image). On other systems those are unavailable. Everything else works without them.

## Installing

1. Download the `.dmg` file, open it, and drag **Cullinator** into your **Applications** folder.
2. The build is not signed with an Apple developer certificate, so macOS will refuse the first launch. Do one of the following, once:
   - Open **System Settings → Privacy & Security**, scroll down to the message about Cullinator being blocked, and click **Open Anyway**. Confirm when asked.
   - Or, in Terminal, remove the quarantine flag:

     ```
     xattr -dr com.apple.quarantine /Applications/Cullinator.app
     ```
3. After that, Cullinator opens like any other app.

## Opening a folder

Cullinator works on one folder of photos at a time, and reads the photos where they are. Nothing is copied or imported just to look at them.

- Press **Cmd+O**, or click **Open folder…**. Type or paste a folder path and press **Go**, or browse: **↑ Up one level** and click a sub-folder, then **Open this folder**.
- Recently opened folders are listed on the empty Cull screen.

The folder is read including all its sub-folders. A raw file and a JPEG or HEIF with the same name are treated as one photo (one tile, one mark) unless you turn that off in Settings.

A card is only ever a source for **Import**. Cull your photos after importing them to a folder on disk.

## The first-run tour

The first time you open Cullinator, a few pop-ups point at **Import**, **Cull** and **Organize** in the rail and say what each is for, then at the empty Cull screen: bring in a card with **Import from a card**, or **Open folder…** for a folder that already holds a shoot. Press **Next** to step through, or **Skip tour** or **Esc** to close it. While a pop-up is open the rest of the screen waits.

The first time photos appear in Cull, two more pop-ups follow. The first points at the view switch and lists the keys for views, marks, stars and moving; it shows the keys you have set, not the defaults. The second points at the flow button and explains Grid flow and Darkroom flow (see [chapter 3](03-culling.md)). All of these appear once. To see them again, use **Settings → Getting started → Show the tour again**.

If you upgraded from an earlier version you are not shown them unless you ask.

## The screen

```
+------+---------------------------------------------------------+
| Rail | Top bar: [shoot]    [Grid|Single|Compare|Super]  [Flow] |
|      +-------------------------------------+-------------------+
| 1    | Scope bar: filters in force, N of M | Inspector         |
| 2    +-------------------------------------+ (marks, stars,    |
| 3    |                                     |  Info, Quick      |
|      |   Main area                         |  edits)           |
| AI   |   (grid, single, compare ...)       |                   |
| Set. |   Library drawer opens at the left  |                   |
+------+-------------------------------------+-------------------+
| Status bar: counts, thumbnails, key hints, Shortcuts           |
+----------------------------------------------------------------+
```

- **Rail** (far left): the three stages, **Import**, **Cull** and **Organize** (**Cmd+1**, **Cmd+2**, **Cmd+3**), then **Library** (in Cull only; **B**), **Assistant** (**Cmd+J**) and **Settings** (**Cmd+,**). Hover a button to see its key, where it has one.
- **Top bar**: the **shoot switcher** at the left (the open folder; click it for recent folders and **Open folder…**), and in Cull the **view switch** (Grid, Single, Compare, Superimpose) and the **flow menu** (Grid flow or Darkroom flow; see [chapter 3](03-culling.md)).
- **Scope bar** (Cull): the filters in force and how many photos are shown, with the view's own controls at the right.
- **Library** (Cull): the folder list and filters. It floats over the photos or is pinned beside them. Press **B**.
- **Inspector** (Cull, right): the selected photo's name and camera details, the **Keep**, **Dump** and **Skip** buttons, five stars, and the **Info** and **Quick edits** sections. Press **P** to hide or show it.
- **Assistant**: a panel at the far right, available on every screen. Press **Cmd+J** to show or hide it.
- **Status bar**: how many photos are Keep, Dump, Skip and Unmarked, progress of thumbnail preparation, how many files are still being copied, a few key hints for the current view, and a **Shortcuts** link that opens the keyboard settings.

## Where Cullinator keeps its data

Your photos are never used to store anything. Cullinator's own files live in these places:

| What | Where |
|---|---|
| Marks, scores, hidden flags, quick edits, the "Last import" list, Organize undo history, recognition results for one folder | `<your folder>/.cullinator/state.sqlite` |
| The same, when the folder is read-only or on a network volume | Under `~/Library/Application Support/cullinator`, keyed by the folder. The Files and safety group in Settings shows the exact path for the open folder. |
| Settings (theme, key bindings, import patterns and templates, saved Organize setups, and so on) | `~/Library/Application Support/cullinator/settings.json` (a readable text file you can back up or copy to another Mac) |
| Assistant configuration (provider, model, key) | `~/Library/Application Support/cullinator/agents.json` (owner-only permissions) |
| What the Assistant remembers | `~/Library/Application Support/cullinator/assistant/memory.json` |
| Plugins | `~/Library/Application Support/cullinator/plugins/` |
| Thumbnail cache | `~/Library/Caches/cullinator` (safe to delete at any time; Cullinator rebuilds it) |
| Sidecar files (star ratings, quick-edit hand-off, import copyright) | Beside each photo, as `<photo name>.xmp`. See [chapter 7](07-sidecars.md). |

Folders that start with a dot, such as `.cullinator`, are ignored when Cullinator scans for photos.

**Keeping experiments separate.** If you want to try the app without touching your real settings, set the `CULLINATOR_HOME` environment variable to an empty folder before starting it. Settings, plugins, the cache and fallback state files then go under that folder instead:

Start the program from Terminal so it sees the variable (`/Applications/Cullinator.app/Contents/MacOS/cullinator [folder]`; a folder given there opens straight away). The `cull` command line tool honours the same variable.

## Photos are never modified

- Cullinator never rewrites, edits or renames a photo file in place. Imported copies are byte-for-byte copies of the card.
- Marks (Keep, Dump, Skip) live only in Cullinator's state file. They are never written to a sidecar.
- Star scores and some quick-edit values are written to `.xmp` sidecar files beside the photos, not into the photos. You can turn that off in Settings.
- Culling deletes nothing. Files are only moved or removed by **Organize** (after you confirm a plan) or by an Assistant move you approved.

## Settings

Open **Settings** (the gear at the bottom of the rail, or **Cmd+,**).

| Group | What it holds |
|---|---|
| **Appearance and language** | **Theme** (Dark, Light, Match the system), **Background behind photos** (Neutral grey is recommended for judging colour; Black; White; Follow the theme), **Text size**, **Language** (English only for now), **Dates and times** (Match the system, or ISO such as 2025-09-04 06:54:01). |
| **Culling** | **Cull opens in** (Grid flow or Darkroom flow: how a shoot opens when you open it or start the app, and where **Esc** goes) and **Keep the Library pinned**, a tick box for each flow. See [chapter 3](03-culling.md). |
| **Keyboard** | Search every action, click a key to change it, **Add…** more keys, **Clear**, **Reset**, **Reset all**. See [chapter 8](08-keyboard-shortcuts.md). |
| **Files and safety** | **Write star ratings to .xmp sidecar files** (on by default), **Treat a raw and its JPEG or HEIF as one photo** (applies the next time a folder is opened or refreshed), **Thumbnail cache limit** (0.5, 1, 2, 5 or 10 GB), a **Clear thumbnails** button with current usage, and where this folder's marks are saved. |
| **Assistant** | Everything the Assistant has been told to remember, each with a **Forget** button. Provider and key are set in the Assistant panel. |
| **Plugins** | Tick to enable a plugin, then **Reload to apply plugin changes**. Plugins can read and mark everything in the open folder, so enable only ones you trust. |

Import and Organize keep their own choices (last destination, pattern, saved templates, copyright text, saved setups) in the same settings file.
