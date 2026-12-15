# 10. Troubleshooting and FAQ

## Opening the app

**macOS says Cullinator cannot be opened because the developer cannot be verified.**
The build is unsigned. Use **System Settings → Privacy & Security → Open Anyway**, or run `xattr -dr com.apple.quarantine /Applications/Cullinator.app`. See [chapter 1](01-getting-started.md).

## Photos

**"Could not open the folder".**
The folder is missing, unreadable or not a folder. Check that a disk is still mounted and that you may read the folder, then open it again.

**"<name> was moved out of this folder" or "is still being copied".**
The file is no longer where Cullinator last saw it (another program or Organize moved it), or it is still arriving. Press **Cmd+R** to refresh the folder.

**A photo shows "Cannot read this file".**
The file could not be opened or its preview could not be read. The inspector (the right panel) shows the reason under the photo's name. It may be damaged, or be from a camera whose raw format Cullinator cannot read yet. Try opening it in another program; if that works, please report the camera model.

**A photo shows "Still copying…".**
The file is empty or incomplete, usually because it is being copied into the folder. It appears when the copy finishes. The status bar shows how many are still copying. If a copy was interrupted, **Refresh folder** (Cmd+R) after it is complete.

**My files are not shown at all.**
Cull shows raw files (Canon CR3 and CR2, Nikon NEF, Sony ARW, DNG), JPEG and HEIC/HEIF files. PNG, TIFF, other raw formats and stand-alone video can be imported and renamed, but they do not appear in Cull. Folders whose names begin with a dot are skipped.

**Fuji RAF, Olympus ORF, Panasonic RW2 (and other raws) do not show.**
Import copies and renames them, but Cull does not show them yet. Open them in your raw editor, or convert them to DNG first.

**Canon CR3 files.**
Support for CR3 is written but has **not yet been verified** with real files. If CR3 previews fail to appear, that is a known gap; please report it.

**Some Sony photos look soft at 100%.**
Cullinator shows the preview the camera embeds in the raw file. Some cameras embed only a small preview (for example about 1.6 to 1.9 megapixels on some Sony bodies), so 100% is the preview's size, not the sensor's. Judge critical focus in your editor.

**A Live Photo shows no LIVE badge.**
The movie must sit in the same folder with exactly the same name (`IMG_1234.HEIC` and `IMG_1234.MOV`). Photos exported from the Photos app as edited versions lose their movie; use **File → Export → Export Unmodified Original** to keep both.

**A raw and a JPEG appear as one photo.**
That is the default: files with the same name (a raw with its JPEG or HEIF) are one photo, with one mark, moved together. To see them separately turn off **Treat a raw and its JPEG or HEIF as one photo** in Settings, then open or refresh the folder.

**Exposure, highlights and so on are greyed out.**
Tonal edits need Apple's Core Image and a camera it supports. The panel gives the reason for that photo ("Exposure and colour can't be changed for this photo: ..."). Rotate, straighten and crop still work.

**The Contains box is missing.**
(It is also hidden when the environment variable `CULLINATOR_NO_ANALYSIS=1` is set.) It appears only on a Mac where the on-device recognition helper is available. It is built into the app on macOS and runs on cached thumbnails after thumbnails are done. If it never shows, recognition is not available on this system.

**Contains finds nothing, or finds odd things.**
Recognition is general: about a thousand common labels, no place names, no individual people. Try simpler words (`people`, `dog`, `screenshot`, `building`). Wait for "Looking at photos on this Mac: n of m" to finish.

## Where marks are stored

**Read-only and network folders.**
Normally marks are saved in `<folder>/.cullinator/state.sqlite`. If the folder is read-only (a mounted disk image, or a locked card copy) or on network storage, Cullinator keeps its state under `~/Library/Application Support/cullinator` instead, keyed by the folder. **Settings → Files and safety** shows the exact path for the open folder. Because of this you can cull a read-only folder, but Organize and sidecar writing still need write access to the photos' folders.

**Sidecars cannot be written.**
Star ratings and edits are saved in Cullinator's state even if a sidecar cannot be written (for example, a read-only folder). Fix the folder's permissions, or turn off sidecar writing.

**My marks disappeared after the folder became writable.**
If a folder was once read-only, its marks were saved under `~/Library/Application Support/cullinator/states/<hash>.sqlite`, and that file keeps being used even after the folder becomes writable. Cullinator does not merge it into `<folder>/.cullinator/state.sqlite`; the Settings → Files and safety group shows which file is in use.

**Moved or renamed my folder.**
State saved inside the folder (`.cullinator`) moves with it. State kept under Application Support is keyed by the folder's location, so marks may not follow a moved folder.

## Cache and reset

**Thumbnails look wrong or the cache is large.**
**Settings → Files and safety → Clear thumbnails**, or quit Cullinator and delete `~/Library/Caches/cullinator`. The cache is always safe to delete; thumbnails are rebuilt as needed. You can also lower **Thumbnail cache limit**.

**Reset all settings.**
Quit Cullinator and move `~/Library/Application Support/cullinator/settings.json` somewhere else. A fresh one is created next time. This clears key bindings, import templates and saved Organize setups. It does not touch your photos or the Assistant's `agents.json`.

**Forget all marks in one folder.**
Quit Cullinator and delete that folder's `.cullinator` folder (or its entry under Application Support). This also removes the folder's hidden flags, quick edits and recognition results. Photos and sidecars are untouched.

**Try things without touching real settings.**
Set `CULLINATOR_HOME` to an empty folder before starting Cullinator or `cull`.

## Import

**"Do not erase the card yet."**
Not every file was copied and verified (something failed, or was skipped as a conflict). Fix the cause (free space, a flaky card reader) and run the import again; files already copied count as "already there".

**The preview shows "Different file in the way".**
A different file with the new name already exists in the destination. Choose **Skip it**, **Keep both**, or **Replace it** (see [chapter 2](02-import.md)).

**Another import is running into that destination.**
Only one import can run into a destination at a time. Wait, or if a previous import crashed, run again: a lock left by a program that no longer exists is taken over automatically.

**The card does not appear in Sources.**
Cards are listed when the volume has a `DCIM` folder. For anything else, click **Choose a folder...**.

**"the copy ... did not match the original", "read differently the second time", "the written file did not read back correctly", "could not lock ...".**
These are Import's integrity checks. Try the import again; if it repeats, suspect the card reader, the card or the destination disk. "could not lock" means another import is using that destination. See [chapter 2](02-import.md).

**The Eject the card button is missing.**
It appears only when every file was verified and the source is a card Cullinator listed. Eject it in Finder otherwise; if a failed eject names a program using the card, close it first.

**Names come out wrong by an hour.**
Use **Clock shift** for the camera.

## Organize

**Keepers did not move.**
The Keep lane needs a folder. Until one is chosen the plan says "needs a folder" and keepers stay where they are.

**"Nothing to do yet."**
The plan found no photos for the lanes' actions as they are set. Check that photos are marked in Cull and that each lane's action and folder are what you intend.

**The run was refused.**
The counts changed since you looked at the plan (for example, you marked more photos). Review the plan and confirm again.

**"The folder changed since the plan was shown" or "<file> changed since the plan was made".**
Something moved or changed files after you reviewed the plan. Review the plan again and confirm.

**I want my dumped photos back.**
If they went to the Trash, restore them from the Trash in Finder, or use **Undo the moves** if they were moved to a folder. Photos deleted for good cannot be recovered.

**Organized to a network disk is slow.**
Across disks each file is copied, read back, and compared before the original is removed. It is slower, and it is how Cullinator makes sure nothing is lost.

## Assistant

**"The Assistant could not answer".**
Check the key and model (Assistant panel, **Add a model...**), your network, and your provider account's limits or credit. With Ollama, make sure Ollama is running and the model name is exactly as Ollama lists it.

**"The Assistant is not set up yet".**
Add a provider and key in the Assistant panel (see [chapter 6](06-assistant.md)).

**"Still working on your last message", "nothing waiting to apply", "nothing to undo".**
The Assistant answers one message at a time; **Apply** and **Undo** only work on a proposal that is still waiting or has just been applied.

**Nothing changed after the Assistant said "I'll do it".**
Marks, scores and moves need you to press **Apply**.

## Frequently asked questions

**Does Cullinator change my photos?**
No. See [chapter 1](01-getting-started.md).

**Does it work with Lightroom, darktable, ON1 and so on?**
Cullinator writes standard `.xmp` files and does not depend on any editor. Which editors honour which fields has not been verified. See [chapter 7](07-sidecars.md).

**Does it work on Windows or Intel Macs?**
The published build runs on Apple Silicon and Intel Macs with macOS 13 or newer.

**Is anything sent over the internet?**
Only if you use the Assistant with Anthropic or OpenAI, and then only your messages and photo details, never the photos. See [chapter 6](06-assistant.md). The Contains search, import, culling and Organize are entirely local.

**Why does the Dump lane go to the Trash and not delete?**
Because it is the safe default. You can choose **Delete for good** for the lane yourself, after reading the warning.

**Can I import the same card twice?**
Yes. Files already in the destination are recognised and left alone.

**Where do I report problems?**
Use the project's issue tracker on GitHub.
