# 3. Culling

The **2 Cull** tab is where you look through a folder and decide what to keep. It never decodes raw sensor data while you browse: it shows the full-size JPEG preview that the camera embeds in every raw file. That is why the grid appears at once and photos open without waiting.

It shows raw files (Canon CR3 and CR2, Nikon NEF, Sony ARW, DNG), JPEG, and HEIC/HEIF. HEIC photos (the iPhone's usual format) are decoded by macOS, which takes a moment longer per photo the first time; thumbnails are kept afterwards. A DNG whose embedded preview is small (some converters write only a thumbnail) is decoded by macOS too.

## Opening and refreshing

Open a folder with **Cmd+O** (see [chapter 1](01-getting-started.md)). The grid appears immediately with placeholders and fills in as thumbnails are prepared (the status bar shows "Preparing thumbnails"). Thumbnails are cached, so a folder you have opened before appears faster.

Files that are still being copied into the folder show as "Still copying…" and are picked up when the copy finishes.

**Refresh folder** (**Cmd+R**) looks in the folder again for photos that were added, changed or removed. Your marks are kept.

## The four views

Choose a view with the buttons at the top or the keys shown below.

| View | Use it to | How to enter |
|---|---|---|
| **Grid** | See many photos at once. Choose tile size with **Size**; choose the **Sort** (Capture time, File name, Score) and **Ascending** or **Descending**. | **Esc** or **G** from another view |
| **Single** | Look at one photo large, with a filmstrip of neighbours. | **Enter** or **Space** on a photo, or double-click it |
| **Compare** | Put two to four photos side by side with linked zoom and pan. | **C** |
| **Superimpose** | Overlay two photos and flip between them or blend them. | **O** |

In the grid, a small label shows **RAW**, **JPEG**, **HEIC**, **RAW+JPEG** or **RAW+HEIF** (a pair), the score, the mark, an **Edited** badge for photos with quick edits, and a **LIVE** badge for Live Photos.

### Live Photos

A Live Photo is a photo with a short movie of the same name beside it (`IMG_1234.HEIC` and `IMG_1234.MOV`, as an iPhone or **Export Unmodified Original** in Photos gives them). In the single view or a comparison, press **L** or click the **LIVE** badge to play the motion over the photo, once and without sound; the photo shows again when it ends. Press **L** again to stop early. The movie moves, and goes to the Trash, together with its photo.

### Choosing photos

- Click a tile to move the cursor to it.
- **Cmd+click** (or Ctrl+click) adds or removes a tile from the selection; **Shift+click** selects a range. **Cmd+A** selects everything shown.
- Marks, scores and quick edits then apply to all selected photos.
- Arrow keys, **Page Up/Down**, **Home** and **End** move around. Up and Down move by a row in the grid.

### Compare

Select two or more photos in the grid (up to four are shown), then press **C**. If fewer than two are selected, the current photo and the next one are compared.

- One photo is highlighted. The arrow keys change the photo in the highlighted pane. **F** switches which pane is highlighted. You can also click a pane, or click a filmstrip thumbnail to put that photo in the highlighted pane.
- Zoom and pan are linked across the panes.
- Marks and scores go to the highlighted photo.
- **Shift+Enter** (or the button "Keep this one, dump the others") keeps the highlighted photo and dumps the others shown. Handy for choosing the best of a burst.

### Superimpose

Two photos are laid on top of each other.

- **Mix** slider: how much of the top photo shows.
- **Flip** (key **X**): switches between the two instantly, which makes small differences in focus or position easy to see.
- **Show differences**: highlights what differs between the two photos.

## Zoom

In Single, Compare and Superimpose:

- **Fit** shows the whole photo. **100%** shows the photo at actual size (**Z** toggles between them; double-click also toggles).
- Scroll or press **=** / **+** and **-** to zoom. Drag to pan when zoomed in.
- 100% means 100% of the camera's embedded preview. Some cameras embed a smaller preview than the sensor's full resolution, so check focus on those cameras with that in mind (some Sony files embed only about 1.6 to 1.9 megapixels' worth).

## Marks and scores

Every photo has a **mark** and a **score**. They are separate.

| Mark | Key | Meaning |
|---|---|---|
| **Keep** | **A** | A photo you want to keep. |
| **Dump** | **D** | A photo you want gone. |
| **Skip** | **S** | A photo you are not sure about or want to deal with later. |
| (Unmarked) | **U** clears | No decision yet. |

- Press a mark key again on a photo that already has that mark to clear it.
- In Single view, marking a photo moves on to the next one, so you can go through a shoot with one hand on the keys.
- **Score** 1 to 5 with **1** to **5** (**0** clears the score). The score is written to the photo's `.xmp` sidecar as a star rating (see [chapter 7](07-sidecars.md)).
- The **Details** tab in the right panel has the same buttons: **Keep**, **Dump**, **Skip**, and 1 to 5. Clicking the active score clears it.
- Marking changes nothing on disk beyond Cullinator's own state file. Dumped photos are not deleted until you run [Organize](05-organize.md).

The status bar always shows the counts: "Keep n · Dump n · Skip n · Unmarked n".

## Hiding photos

**H** hides the photo (or unhides it if it was hidden). A hidden photo stays in the folder and keeps its mark and score; it simply drops out of the grid until shown again. Hidden photos are counted separately. The **Hidden photos** tick box in the left panel (it appears when something is hidden) shows them again, and **Shift+H** toggles it. The Assistant can hide photos too (with Undo).

## Filters

The left panel narrows what the grid shows. Filters combine. Boxes within one group mean "any of these"; with nothing ticked, everything is shown ("Nothing ticked: showing all").

| Filter | What it does |
|---|---|
| **Folders** | Click a folder to look inside it. **Include subfolders**: ticked shows the chosen folder and everything below it; unticked only the photos directly in it. |
| **Contains** | Search by what is in the photos (below). Only shown on Macs where it works. |
| **Show** | Tick **Unmarked**, **Keep**, **Dump**, **Skip**. Each has a count. |
| **Minimum score** | **Any**, or 1 to 5 "or more". |
| **Last import** | Only the photos the most recent import brought in (appears when there was one). |
| **Hidden photos** | Include hidden photos again. |
| **Camera** | Tick the camera models in this folder. |
| **File type** | **Raw**, **JPEG** or **HEIC**. |

**Clear** next to a group removes its ticks. Keys: **Shift+E** shows all marks; **Shift+U**, **Shift+A**, **Shift+D**, **Shift+S** tick or untick Unmarked, Keep, Dump, Skip.

## The Contains search

Type words such as `people`, `screenshot`, `cow` or `mountain` and press Enter.

- The search runs entirely on your Mac, using Apple's Vision technology. **Nothing is sent anywhere.**
- After a folder's thumbnails are ready, Cullinator looks at each photo once (about a sixth of a second each) and keeps the results in the folder's state file. Progress is shown: "Looking at photos on this Mac: n of m".
- Every word you type must match: a scene or object label, an animal, "people" or "face", or text found in the photo.
- Limits: the label set is general (about a thousand common labels), there are no place names, it cannot tell you *who* is in a photo, and the screenshot detection works best with the word `screenshot`. It needs macOS and the Vision helper built into the app.

From the command line: `cull list <folder> --about "cow"`.

## Quick edits

The right panel's **Details** tab has a **Quick edits** section. See [chapter 4](04-quick-edits.md).

## Automations

If a plugin adds automations (named commands over the selection), they appear under **Automations** in the left panel and in the keyboard settings, where you can give them a key. See [chapter 11](11-extending.md).
