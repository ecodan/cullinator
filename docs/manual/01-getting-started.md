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

- Press **Cmd+O**, or click **Open folder…**. The usual macOS folder picker opens. (When Cullinator runs in a web browser through `cull serve`, there is no picker, so a built-in browser appears instead: type or paste a path and press **Go**, or use **↑ Up one level**, click a sub-folder and choose **Open this folder**. Import's **Choose…** buttons work the same way.)
- The last ten folders you opened are remembered; the empty Cull screen and the shoot switcher show the six most recent.

The folder is read including all its sub-folders. A raw file and a JPEG or HEIF with the same name are treated as one photo (one tile, one mark) unless you turn that off in Settings.

A card is only ever a source for **Import**. Cull your photos after importing them to a folder on disk.

## Getting help

This manual is built into the app. Press **?** (or click **Help** at the bottom of the rail) to open it on the page for the screen you are on; the small **?** at the top right of each screen does the same for that screen. Type in the search box to find a phrase, or follow the chapter list on the left. **Esc** closes Help. There is also a short narrated overview video: the **Watch the 90-second overview** button in Help opens it in your browser. From Terminal, `cull docs` reads the same manual (see [chapter 9](09-command-line.md)).

## Words used in this manual

- **Shoot**: the folder of photos you have open.
- **Mark**: Keep, Dump or Skip, your decision about a photo. A **score** is the one to five stars.
- **Rail**: the column of buttons at the far left of the window. **Inspector**: the panel at the right with the open photo's details. **Library**: the folder list and filters you can slide in at the left. **Scope bar**: the strip above the photos that shows which filters are on.
- **Grid flow** and **Darkroom flow**: two ways of working in Cull. Grid flow opens a shoot on a sheet of thumbnails; Darkroom flow opens it on one big photo with a filmstrip. See [chapter 3](03-culling.md).
- **Sidecar**: a small `.xmp` text file kept beside a photo that carries its star rating and some edits, so other programs can read them. See [chapter 7](07-sidecars.md).
- **State file**: Cullinator's own database file for a folder, where marks and edits are kept (see below).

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

- **Rail** (far left): the three stages, **Import**, **Cull** and **Organize** (**Cmd+1**, **Cmd+2**, **Cmd+3**), then **Library** (in Cull only; **B**), **Assistant** (**Cmd+J**), **Help** (**?**) and **Settings** (**Cmd+,**). Hover a button to see its key, where it has one.
- **Top bar**: the **shoot switcher** at the left (the open folder; click it for recent folders and **Open folder…**), and in Cull the **view switch** (Grid, Single, Compare, Superimpose) and the **flow menu** (Grid flow or Darkroom flow; see [chapter 3](03-culling.md)).
- **Scope bar** (Cull): the filters in force and how many photos are shown, with the view's own controls at the right.
- **Library** (Cull): the folder list and filters. It floats over the photos or is pinned beside them. Press **B**. Its rail button shows a small number when filters are in force.
- **Inspector** (Cull, right): the selected photo's name and camera details, the **Keep**, **Dump** and **Skip** buttons, five stars, and the **Info** and **Quick edits** sections. Press **P** to hide or show it.
- **Assistant**: a panel at the far right, available on every screen. Press **Cmd+J** to show or hide it.
- You can resize the Library, the Inspector and the Assistant by dragging the thin divider beside each (or focus a divider and use the arrow keys); Cullinator remembers the widths.
- **Status bar**: how many photos are Keep, Dump, Skip and Unmarked, progress of thumbnail preparation, how many files are still being copied, a few key hints for the current view, and a **Shortcuts** link that opens the keyboard settings.

## File types

| Kind | Extensions | In Cull | In Import |
|---|---|---|---|
| Raw, shown in Cull | CR3, CR2 (Canon), NEF (Nikon), ARW (Sony), DNG | Yes | Yes |
| Other raw | CRW, NRW, SRF, SR2, RAF, ORF, RW2, PEF, SRW, 3FR, IIQ | Not yet | Copied and renamed |
| HEIC and HEIF (iPhone) | HEIC, HEIF, HIF | Yes | Yes |
| JPEG | JPG, JPEG | Yes | Yes |
| Other images | PNG, TIF, TIFF, GIF, WEBP | No | Copied and renamed |
| Video | MOV, MP4, M4V, MTS, M2TS, AVI | No (except a Live Photo's movie, which plays with its photo) | Copied and renamed |

Extensions are matched in any capitalisation. Formats marked "Not yet" or "No" in Cull are copied by Import but do not appear in the grid, so open them in another program.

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
| Outside-agent socket | `~/Library/Application Support/cullinator/agent.sock` (only you can use it) |
| Thumbnail cache | `~/Library/Caches/cullinator` (safe to delete at any time; Cullinator rebuilds it) |
| Sidecar files (star ratings, quick-edit hand-off, import copyright) | Beside each photo, named like the photo with `.xmp` in place of its extension (`DSC_0042.nef` gets `DSC_0042.xmp`). See [chapter 7](07-sidecars.md). |

Folders that start with a dot, such as `.cullinator`, are ignored when Cullinator scans for photos.

**Trying the app without touching your real settings.** Set the `CULLINATOR_HOME` environment variable to an empty folder and start the app from Terminal so it sees the variable: `CULLINATOR_HOME=/tmp/cull-try /Applications/Cullinator.app/Contents/MacOS/cullinator [folder]` (a folder given there opens straight away). Settings, plugins and fallback state files then go in `/tmp/cull-try/support` and the thumbnail cache in `/tmp/cull-try/cache`, and your real ones are not read or changed. The `cull` command line tool honours the same variable.

## Photos are never modified

- Cullinator never rewrites, edits or renames a photo file in place. Imported photos are byte-for-byte copies of what is on the card.
- Marks (Keep, Dump, Skip) live only in Cullinator's state file. They are never written to a sidecar.
- Star scores and some quick-edit values are written to `.xmp` sidecar files beside the photos, not into the photos. You can turn that off in Settings.
- Culling deletes nothing. Files are only moved or removed by **Organize** (after you confirm a plan) by an Assistant move you approved, or by an outside agent you allowed to change things (chapter 12).

## Settings

Open **Settings** (the gear at the bottom of the rail, or **Cmd+,**).

| Group | What it holds |
|---|---|
| **Appearance and language** | **Theme** (Dark, Light, or Match the system, which is the default), **Background behind photos** (Neutral grey is recommended for judging colour; Black; White; Follow the theme), **Text size**, **Language** (English only for now), **Dates and times** (Match the system, or ISO such as 2025-09-04 06:54:01). |
| **Culling** | **Cull opens in** (Grid flow or Darkroom flow: how a shoot opens when you open it or start the app, and where **Esc** goes) and **Keep the Library pinned**, a tick box for each flow. See [chapter 3](03-culling.md). |
| **Keyboard** | Search every action, click a key to change it, **Add…** more keys, **Clear**, **Reset**, **Reset all**. See [chapter 8](08-keyboard-shortcuts.md). |
| **Files and safety** | **Write star ratings to .xmp sidecar files** (on by default), **Treat a raw and its JPEG or HEIF as one photo** (applies the next time a folder is opened or refreshed), **Thumbnail cache limit** (0.5, 1, 2, 5 or 10 GB; 2 GB by default), a **Clear thumbnails** button with current usage, and where this folder's marks are saved. |
| **Getting started** | **Show the tour again**: replays the first-run pop-ups. |
| **Assistant** | Everything the Assistant has been told to remember, each with a **Forget** button. Provider and key are set in the Assistant panel. |
| **Outside agents** | Off by default. **Let outside agents change things** lets other AI agents mark, rate, file and import; they still cannot delete for good or overwrite. **Outside agent for the Assistant** is a command that runs the Assistant's chat through that agent. See chapter 12. |
| **Plugins** | Tick to enable a plugin, then **Reload to apply plugin changes**. Plugins can read and mark everything in the open folder, so enable only ones you trust. |

Import and Organize keep their own choices (last destination, pattern, saved templates, copyright text, saved setups) in the same settings file.
