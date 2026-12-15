# 7. Sidecars and other editors

A **sidecar** is a small text file that sits beside a photo and carries information about it. Cullinator uses `.xmp` sidecars, a standard format that most photo editors read. The sidecar for `DSC_0042.nef` is `DSC_0042.xmp` in the same folder. Cullinator reads and writes only that name; an editor that names its sidecars differently (such as `DSC_0042.nef.xmp`) will not share ratings or edits with Cullinator, though Cullinator moves such files along with the photo.

Cullinator is **editor-agnostic**. It writes only standard XMP fields, nothing specific to one editor. It is meant to work with any editor that reads `<name>.xmp` sidecars (see the sidecar name above); how far each editor honours the fields is still being checked.

**Try it on copies first.** Cullinator's sidecars have been checked against sample files, but not yet round-tripped through real editors. Test with a few copies before relying on them. In particular, whether an editor that has already indexed a photo notices a changed sidecar, or needs a rescan, is unknown.

## What goes into a sidecar

| Information | Field | Written when |
|---|---|---|
| Star score 1 to 5 | `xmp:Rating` | You change a score (and **Write star ratings to .xmp sidecar files** is on) |
| Rotation | `tiff:Orientation` | You rotate a photo |
| Crop | `crs:CropLeft`, `crs:CropTop`, `crs:CropRight`, `crs:CropBottom`, `crs:HasCrop` | You crop |
| Straighten angle | `crs:CropAngle` | You straighten |
| Exposure | `crs:Exposure2012` | You change exposure |
| Capture time (after a clock shift) | `exif:DateTimeOriginal`, `photoshop:DateCreated` | Import, when you set a clock shift |
| Creator, copyright, description, keywords | `dc:creator`, `dc:rights`, `dc:description`, `dc:subject` | Import, when you filled them in |

## What never goes into a sidecar

- **Keep, Dump and Skip marks.** These are a temporary setting for the cull step and live only in Cullinator's own state file. Editors never see them.
- **Highlights, shadows, temperature and tint** quick edits. They stay inside Cullinator.
- Anything inside the photo file. Photo files are never changed.

## How Cullinator treats existing sidecars

When it writes, it merges into an existing `.xmp` file:

- Every other field in the sidecar is kept exactly as it was. Another editor's settings are not disturbed.
- Only Cullinator's own fields are added, changed, or (on **Reset**) removed.
- Writes are atomic: a crash cannot leave a half-written file.
- If an existing sidecar is not valid XMP, Cullinator leaves it alone and tells you (for an edit, the edit stays in Cullinator; for an import, the row is flagged "sidecar left as it is").
- When a photo is scanned and its sidecar already has a rating above 0, that rating becomes the photo's score, but only if the photo has no score yet and no mark.
- If an editor has corrected the capture time in the sidecar (`exif:DateTimeOriginal`), Cullinator uses that time instead of the camera's, which also affects dates in Import names and Organize date rules.
- The first crop or rotation of a photo with no sidecar creates one that also contains `xmp:Rating="0"`; setting a score to 0 writes a rating of 0.
- When pairing is off (**Treat a raw and its JPEG or HEIF as one photo**), a raw and a JPEG with the same name share one `.xmp` file.

JPEGs get sidecars too. No photo file is ever modified.

## Turning sidecars off

**Settings → Files and safety → Write star ratings to .xmp sidecar files.** The setting name mentions ratings but it governs the quick-edit hand-off too. When off:

- scores and edits are kept only in Cullinator's state file,
- turning it on later does not back-fill; each photo's sidecar is written at its next change.

Import's time shift and copyright text are written to sidecars as part of the import, because that is where they are meant to go.

## Sidecars follow the photo

Organize and the Assistant's moves carry every file that shares a photo's name with the photo: `.xmp`, and also other editors' sidecars such as `.on1`, `.dop` or `.pp3` (these travel with the photo but Cullinator does not read them). Import gives companions the same new name as their photo.

Whether an editor still recognises a renamed photo's own sidecar after an import rename has not been verified for every editor. If you rely on an editor's sidecars from before the import, test with one photo first.
