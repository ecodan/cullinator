# 3. Culling

**Cull** (the second stage in the left rail, key **Cmd+2**) is where you look through a folder and decide what to keep. It never decodes raw sensor data while you browse: it shows the full-size JPEG preview that the camera embeds in every raw file. That is why the grid appears at once and photos open without waiting.

It shows raw files (Canon CR3 and CR2, Nikon NEF, Sony ARW, DNG), JPEG, and HEIC/HEIF. HEIC photos (the iPhone's usual format) are decoded by macOS, which takes a moment longer per photo the first time; thumbnails are kept afterwards. A DNG whose embedded preview is small (some converters write only a thumbnail) is decoded by macOS too.

## Opening and refreshing

Open a folder with **Cmd+O** (see [chapter 1](01-getting-started.md)). The grid appears immediately with placeholders and fills in as thumbnails are prepared (the status bar shows "Preparing thumbnails"). Thumbnails are cached, so a folder you have opened before appears faster.

Files that are still being copied into the folder show as "Still copying…" and are picked up when the copy finishes.

**Refresh folder** (**Cmd+R**) looks in the folder again for photos that were added, changed or removed. Your marks are kept.

## Flows

Cull has two flows, which set how a shoot opens and where **Esc** goes. (The views the flows mention, Grid, Single, Compare and Superimpose, are described under [The four views](#the-four-views); in short, **Single** is one photo shown large.) Choose one with the flow button at the right of the top bar (it shows **Grid flow** or **Darkroom flow**), or set it in **Settings → Culling** with **Cull opens in**. Your choice is remembered.

- **Grid flow** starts on the grid, the contact sheet. **G** goes to the grid from any view, **Esc** steps back to it from Single, Compare or Superimpose, and the Library is pinned beside the photos.
- **Darkroom flow** opens a shoot in Single, with the filmstrip and the edit panel, and the Library floats over the photo when you ask for it. **Esc** from Compare or Superimpose steps back to Single, and **Esc** from Single goes to the grid. **G** still goes straight to the grid.

Both flows have the same four views and the same keys. Switching flow does not change your marks, filters or photos. Choosing a flow from the flow button takes effect at once: choosing Darkroom flow while you are on the grid jumps to Single.

## The Library

The **Library** holds the folder list and the filters (see Filters below). Show or hide it with the **Library** button on the left rail or **B**.

- **Pinned**: the Library sits beside the photos and stays open. Use the pin button in its header.
- **Floating**: the Library opens over the photo and closes with **Esc**, with its close button, or when you click the photo area. Pinned or floating is remembered separately for each flow, so Grid flow can keep it open while Darkroom flow keeps it out of the way. **Settings → Culling → Keep the Library pinned** has one tick box for each flow; it decides how the Library starts when you enter that flow.

## The four views

Choose a view with the four buttons at the top (Grid, Single, Compare, Superimpose; hover one to see its key) or the keys shown below.

| View | Use it to | How to enter |
|---|---|---|
| **Grid** | See many photos at once. Choose tile size with **Size**; choose the **Sort** (Capture time, File name, Score) and **Ascending** or **Descending**. | **G** from Single, Compare or Superimpose; **Esc** also steps back (see Flows) |
| **Single** | Look at one photo large, with a filmstrip of neighbours. | **Enter** or **Space** on a photo, or double-click it. **Enter** or **Space** again goes back to the grid. |
| **Compare** | Put two to four photos side by side with linked zoom and pan. | **C** (press **C** again to return to the grid) |
| **Superimpose** | Overlay two photos and flip between them or blend them. | **O** (press **O** again to return to the grid) |

Each tile in the grid shows the file name and, for a scored photo, a star and the score. A marked photo carries a **Keep**, **Dump** or **Skip** badge (dumped photos are dimmed), an **Edited** badge marks photos with quick edits, and a **LIVE** badge marks Live Photos. A file Cullinator cannot read shows "Cannot read this file" (the inspector gives the reason). In the grid the top bar shows "N selected" when you have selected several, and **Size** (small to large tiles) is remembered. Hover a tile to see the file name and its type: **RAW**, **JPEG**, **HEIC**, **RAW+JPEG** or **RAW+HEIF** (a pair).

### The photo controls

In Single, Compare and Superimpose the photos carry their own controls, so the mouse can do everything the keys do:

- A **floating bar** at the bottom: **previous** and **next** photo; **Keep**, **Dump** and **Skip**; zoom out, **Fit** or **100%** (click to toggle) and zoom in; and, for a Live Photo, **Play**. Hover a button to see its key.
- A **pill at the top right** shows the photo's mark and score (it is hidden in Compare, where each pane has its own).
- A **pill at the bottom right** shows where you are and the zoom: for example "12 / 240 · Fit".

### Live Photos

A Live Photo is a photo with a short movie of the same name beside it (`IMG_1234.HEIC` and `IMG_1234.MOV`, as an iPhone or **Export Unmodified Original** in Photos gives them). In the single view or a comparison, press **L** or click the **LIVE** badge to play the motion over the photo, once and without sound; the photo shows again when it ends. Press **L** again to stop early. The movie moves, and goes to the Trash, together with its photo.

### Choosing photos

- Click a tile to move the cursor to it. (**Esc** also closes the floating Library and any open menu.)
- **Cmd+click** (or Ctrl+click) adds or removes a tile from the selection; **Shift+click** selects a range. **Cmd+A** selects everything shown.
- In the grid, marks, scores and quick edits then apply to all selected photos. In Single, Compare and Superimpose they apply to the photo you are looking at (in Compare, the highlighted one).
- Arrow keys, **Page Up/Down**, **Home** and **End** move around. Up and Down move by a row in the grid.

### Compare

Select two or more photos in the grid (up to four are shown), then press **C**. If fewer than two are selected, the current photo and the next one are compared, with the next one highlighted at first, so a mark you press goes to that neighbour, not to the photo you started on.

- One photo is highlighted. The arrow keys change the photo in the highlighted pane. **F** switches which pane is highlighted. You can also click a pane, or click a filmstrip thumbnail to put that photo in the highlighted pane.
- Zoom and pan are linked across the panes.
- Marks and scores go to the highlighted photo.
- Leaving Compare (with **C**, **G** or **Esc**) keeps just one photo selected. Moving between Compare and Superimpose keeps the same photos (Superimpose uses two).
- The **Switch photo** button in the scope bar does the same as **F**: it changes which pane is highlighted. It is not the same as **Flip** in Superimpose, which swaps the two photos in one frame.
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
- **Check focus with care:** 100% means 100% of the camera's embedded preview, which on some cameras is smaller than the sensor's full resolution (some Sony files embed only about 1.6 to 1.9 megapixels' worth). A photo that looks soft at 100% here may be sharp in your editor.

## Marks and scores

Every photo has a **mark** and a **score**. They are separate.

| Mark | Key | Meaning |
|---|---|---|
| **Keep** | **A** | A photo you want to keep. |
| **Dump** | **D** | A photo you want gone. |
| **Skip** | **S** | A photo you are not sure about or want to deal with later. |
| (Unmarked) | **U** clears | No decision yet. |

- Press a mark key again on a photo that already has that mark to clear it.
- In Single view, setting **Keep**, **Dump** or **Skip** moves on to the next photo, so you can go through a shoot with one hand on the keys. Clearing a mark or giving a score stays on the photo.
- **Score** 1 to 5 with **1** to **5** (**0** clears the score). While **Write star ratings to .xmp sidecar files** is on (it is by default), the score is written to the photo's `.xmp` sidecar as a star rating (see [chapter 7](07-sidecars.md)).
- The inspector in the right panel has the same buttons: under the photo's name and camera details, **Keep**, **Dump** and **Skip**, and five stars for the score. Clicking the active score clears it. Below them are two sections: **Info** (capture time, camera, lens, exposure, file, folder) and **Quick edits**. Info starts open and Quick edits closed, in either flow; open or close either by clicking its heading, and Cullinator remembers your choice. With several photos selected, the inspector shows how many and applies marks, scores and quick edits to all of them.
- Marking changes nothing on disk beyond Cullinator's own state file. Dumped photos are not deleted until you run [Organize](05-organize.md).

The status bar always shows the counts: "Keep n · Dump n · Skip n · Unmarked n".

## Hiding photos

**H** hides the photo (or unhides it if it was hidden). A hidden photo stays in the folder and keeps its mark and score; it simply drops out of the grid until shown again. Hidden photos are counted separately. The **Hidden photos** tick box in the Library (it appears when something is hidden) shows them again, and **Shift+H** toggles it. The Assistant can hide photos too (with Undo).

## Filters

The Library narrows what the grid shows. Filters combine. Within one group the choices mean "any of these"; with nothing chosen in a group, that group does not narrow anything. The groups, top to bottom:

| Filter | What it does |
|---|---|
| **Contains** | Search by what is in the photos (below). Only shown on Macs where it works. |
| **Folders** | Click a folder to look inside it. **Include subfolders**: ticked shows the chosen folder and everything below it; unticked only the photos directly in it. |
| **Marks** | Four buttons: **Unmarked**, **Keep**, **Dump**, **Skip**, each with a count. Press one or more to show only those; with none pressed, every mark is shown. |
| **Minimum score** | Five stars. Click the Nth star to show photos scored N or more; click the active star again to go back to "any score". |
| **Last import**, **Hidden photos** | Tick boxes that appear only when they apply: the photos the most recent import brought in, and hidden photos shown again. |
| **Camera** | Tick the camera models in this folder (closed until you open it). |
| **File type** | **Raw**, **JPEG** or **HEIC** (closed until you open it). |

**Clear** next to a group removes its ticks. Keys: **Shift+E** shows all marks; **Shift+U**, **Shift+A**, **Shift+D**, **Shift+S** tick or untick Unmarked, Keep, Dump, Skip.

### The scope bar

The bar under the top bar says what you are looking at. It shows one chip for each active filter (a folder, marks, a minimum score, a camera, a file type, a Contains search, hidden photos), and "N of M" photos shown. Click a chip's **x** to remove that filter, or **Clear** to remove them all. On the right it holds the view's own controls: Size and Sort in the grid, Mix, Flip, Show differences and Switch photo in the comparison views.

## The Contains search

Type words such as `people`, `screenshot`, `cow` or `mountain` and press Enter.

- The search runs entirely on your Mac, using Apple's Vision technology. **Nothing is sent anywhere.**
- After a folder's thumbnails are ready, Cullinator looks at each photo once (about a sixth of a second each) and keeps the results in the folder's state file. Progress is shown: "Looking at photos on this Mac: n of m".
- Every word you type must match: a scene or object label, an animal, "people" or "face", or text found in the photo.
- Limits: the label set is general (about a thousand common labels), there are no place names, it cannot tell you *who* is in a photo, and the screenshot detection works best with the word `screenshot`. It needs macOS and the Vision helper built into the app.

From the command line: `cull list <folder> --about "cow"`.

## Quick edits

The inspector's **Quick edits** section (right panel) holds them. See [chapter 4](04-quick-edits.md).

## Automations

If a plugin adds automations (named commands over the selection), they appear under **Automations** in the Library and in the keyboard settings, where you can give them a key. See [chapter 11](11-extending.md).
