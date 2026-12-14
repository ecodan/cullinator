# 4. Quick edits

Quick edits are for two things: judging a photo properly while you cull (a sideways frame, or one two stops dark, is hard to judge), and saving a step later (a crop or rotation you make here need not be redone in your editor).

They are deliberately simple. There are no layers, masks, curves, sharpening or presets. Serious editing happens in your own photo editor.

## What you can do

| Edit | Range | Notes |
|---|---|---|
| **Rotate** left or right | 90 degree steps | Added on top of the camera's own orientation. |
| **Straighten** | -45 to +45 degrees | Rotates about the centre; the picture is trimmed to the largest upright rectangle that fits, so no empty corner shows. |
| **Crop** | Any rectangle | Free, or fixed proportions: **Free**, **Original**, **Square 1:1**, **4:5**, **3:2**, **16:9**; **Portrait ⇄ landscape** swaps orientation. |
| **Exposure** | -4 to +4 EV, in steps of 0.05 | One EV is one stop of brightness: +1 doubles the light. |
| **Highlights** | -100 to 0 (only pulls bright areas down) | |
| **Shadows** | -100 to +100 | |
| **Temperature** | -3000 to +3000 K from how the camera shot it | The panel shows the resulting kelvin value once the raw has been read. |
| **Tint** | -150 to +150 from how the camera shot it | |

Edits are **non-destructive**. The photo file is never changed. The edits are kept in Cullinator's state file for the folder, and some of them are also written to the photo's `.xmp` sidecar (below).

## Using them

Select a photo (the cursor in the grid, or the photo open in Single view), then use the **Quick edits** section of the inspector in the right panel (click its heading to open it if it is closed):

- **↺ Left** and **Right ↻** rotate (keys **[** and **]**).
- **Crop** enters crop mode (key **R**, Single view only). The button is hidden while several photos are selected.
- Sliders for **Exposure**, **Highlights**, **Shadows**, **Temperature** and **Tint**. Drag to see the change live; double-click a slider to set it back to 0. With several photos selected, dragging is relative but double-click sets 0 on all of them.
- **Reset all** removes every edit from the photo.
- **Copy edit** and **Paste edit** copy the edit of one photo onto others.

Edited photos show in their edited form everywhere: the grid, filmstrip, Single, Compare and Superimpose. The grid tile carries an **Edited** badge.

### Crop mode

Press **R** (or click **Crop**) in Single view. A frame with handles appears over the photo and the outside is dimmed.

- Drag the handles or the frame to set the crop.
- **Proportions** menu: Free, Original, Square 1:1, 4:5, 3:2, 16:9. **Portrait ⇄ landscape** swaps the frame's orientation.
- **Straighten** slider (shown in degrees) tilts the picture.
- **Enter** or **Apply crop** applies it. **Esc** leaves crop mode without changes.

Rotating a photo that already has a crop turns the crop with it, so the same part stays selected.

### Several photos at once

Select several photos in the grid. Rotate, the sliders and **Reset all** then apply to every one. The panel says: "Changes are added to each of the N selected photos." Slider moves are **relative**: +0.5 EV adds half a stop to each photo's own exposure (each is limited to its own range). Crop applies to the photo in view only.

### Copy and paste

**Shift+Cmd+C** copies the current photo's edit (everything except the crop). **Shift+Cmd+V** pastes it onto the selection. This is good for fixing exposure across a burst.

### Undo and redo

**Cmd+Z** undoes the last edit and **Shift+Cmd+Z** redoes it. Each change is one step, including a change made to several photos at once. The history is kept for the open folder only, in memory: it is cleared when you open another folder (and for a photo that Organize moves out of the folder). This is separate from Organize's **Undo the moves**.

**Shift+Backspace** resets the selected photos' edits.

## How edits are drawn

- Unedited photos use the camera's embedded preview, exactly as before. Browsing does not get slower.
- Rotate, straighten and crop alone are drawn on that preview. No raw decoding is needed.
- Exposure, highlights, shadows, temperature and tint are developed from the raw (or the JPEG or HEIC) by Apple's Core Image, through a small helper program that is part of the app. The first tonal change makes the photo's look jump from the camera's embedded look to the developed one. This is expected.
- If a photo cannot be developed (an unsupported camera, a damaged file, or no helper), the panel says "Exposure and colour can't be changed for this photo", with a reason. Rotate, straighten and crop still work.

Cullinator's rendering is for judging, not a prediction of how your editor will look. Each editor applies handed-off values with its own engine.

## What reaches your editor

In short: rotation, crop, straighten and exposure are handed on; highlights, shadows, temperature and tint are not, and stay in Cullinator.

When **Write star ratings to .xmp sidecar files** is on in Settings (it is on by default), the handed-on edits are written to the photo's `.xmp` sidecar (named like the photo, for example `DSC_0042.xmp`):

| Edit | Written as | Handed to editors |
|---|---|---|
| Orientation (rotate) | `tiff:Orientation` | Yes |
| Crop | `crs:CropLeft`, `crs:CropTop`, `crs:CropRight`, `crs:CropBottom`, `crs:HasCrop` | Yes |
| Straighten angle | `crs:CropAngle` | Yes |
| Exposure | `crs:Exposure2012` | Yes |
| Highlights, shadows, temperature, tint | (nothing) | **No.** They stay in Cullinator. |

These are standard XMP fields, not anything specific to one editor.

Rules Cullinator follows when writing:

- It only writes or changes its own fields, and only when you changed them. Other settings already in the sidecar (for example from another editor) are left alone.
- **Reset** removes the crop, angle and exposure fields Cullinator wrote, and puts the orientation back to the camera's own value.
- A sidecar that is not valid XMP is left untouched. The edit stays in Cullinator and the panel says it could not be handed on.
- When a photo is first scanned and has no edit in Cullinator but its sidecar already holds an orientation, crop or angle, those are read in as its starting edit. Exposure from a sidecar is not read in. After that Cullinator uses its own record; changes you later make in another editor are not picked up.
- If you turn sidecar writing off, edits stay only in Cullinator's state. Turning it on again does not back-fill; each photo is written at its next edit.

**Try it on a copy first.** It has not yet been checked which editors honour which of these fields (orientation, crop region, straighten angle, exposure) when they read the sidecar, and whether they interpret the crop in the same frame Cullinator writes it in. Test with a copy of one photo before relying on it. Until this is settled, the crop is written in Cullinator's own frame.

## Edits and Organize

Highlights, shadows, temperature and tint, and your edit history, live only in the folder's state file, so **when Organize moves a photo out of the folder, those are left behind** along with its mark, exactly as marks are. **Undo the moves** brings them back. Orientation, crop, angle and exposure travel with the photo in its sidecar.

## From the command line

```
cull edit ~/Pictures/Working DSC_0042.nef --rotate 90
cull edit ~/Pictures/Working DSC_0042.nef --exposure 0.7
cull edit ~/Pictures/Working DSC_0042.nef --crop 0.1,0.1,0.9,0.9 --angle -1.5
cull edit ~/Pictures/Working DSC_0042.nef --show
cull edit ~/Pictures/Working DSC_0042.nef --reset
```

The command line takes the folder, then the photo (a file name or path inside it). It covers rotation (`--rotate` accepts only 90, -90 or 180), exposure, crop and straighten. See [chapter 9](09-command-line.md).
