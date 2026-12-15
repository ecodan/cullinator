# 2. Import

Import copies photos and video from a memory card (or any folder) into a folder on your disk. In the same pass it renames them by a pattern you choose and checks every copy against the original.

## What you can rely on

- **The source is only read.** Cullinator never writes to or erases the card. When the import has finished and every file is verified, the screen says the card is safe to erase; you do that yourself. When the source is a card Cullinator listed, a button offers to eject it.
- **A file counts as imported only after it was read back from the disk and matched.** (Cullinator computes a short fingerprint of the original and of the copy and compares them.) A damaged or interrupted copy never looks finished.
- **Nothing is replaced unless you choose Replace.** If a different file already has the new name, the default is to leave it alone.
- **Copied photos are byte-for-byte copies.** Time corrections and copyright text go into the `.xmp` sidecar, never into the photo. (A sidecar that arrives with a photo is updated when you fill those in; one Cullinator cannot read is copied unchanged.)
- **You see the plan first.** A preview table shows every new name and what would happen before a single file is copied.

## The steps

1. Open **Import** in the left rail (or press **Cmd+1**).
2. **Sources** (left): mounted cards (any volume that has a `DCIM` folder) are listed with their free space. Click one, or click **Choose a folder...** to use any folder, for example a staging folder of exported phone photos. **Refresh** looks for cards again.
3. Cullinator reads the source and reports what it found, for example "1,204 photos and videos, 6 other files, 31 GB in all". It also tells you how many files have no capture time (those are named from the file's date).
4. **Destination**: **Copy to** is the folder the photos go into (it is remembered for next time, once you have run an import). **Also copy to (optional backup)** makes a second copy in the same run. A failure on the second copy is reported separately and does not undo the first.
5. Set the **Names** (below), conflict handling, and the optional extras.
6. Check the **Preview** table.
7. Click **Import** (the button shows how many files it will copy, for example **Import 1,204**; it stays grey while there is a problem to fix or nothing new to copy). Progress is shown; **Stop** cancels cleanly.
8. Read the **Result**. When everything is verified, **Open in Cull (new photos only)** opens the destination in Cull with the "Last import" filter, and **Eject the card** ejects it.

The page is laid out as cards in this order: **Source**, **Destination**, **Names**, **Cameras**, **Copyright and description**, then the **Preview** and the **Import** button.

## When Import will not start

The plan refuses, and says why in red, when:

- a pattern has a `{variable}` Cullinator does not know, or a brace that is not closed;
- the second ("also copy to") destination is the same folder as the first;
- the destination is inside the source, or the source inside the destination;
- the destination does not have enough free space for the copy (with a little room to spare).

If every file is already in the destination there is simply nothing new to copy, and the button stays grey.

## What gets copied

- **Photos and video**: raw, JPEG, HEIC, other images, and stand-alone video. Each gets the new name.
- **Companion files** with the same name (an `.xmp` or other sidecar, a raw's JPEG, a Live Photo's movie) get the same new name and travel together with their photo.
- **Other files** (for example the card's `PRIVATE` or `AVCHD` structures, which break if renamed) are copied unrenamed into a folder called `_card files` in the destination, so that a verified import covers the whole card. Untick **Also copy files that are not photos or video** to skip them.
- System junk such as `._*` files, `.Trashes`, `.Spotlight-V100` and `.DS_Store` is ignored.

The Cull tab shows Canon CR3 and CR2, Nikon NEF, Sony ARW, DNG, JPEG and HEIC. Import also copies other raw formats (for example Fuji RAF, Olympus ORF, Panasonic RW2), but Cull does not show those yet, so open them in another program. Other images (PNG, TIFF...) and stand-alone videos get correct names and are copied, but do not appear in Cull. A Live Photo's movie stays with its photo and can be played in Cull.

## Names

**File name pattern** (default `{cam}_{date}_{time}`). The extension is kept, lower-cased.

| Variable | Meaning | Example |
|---|---|---|
| `{cam}` | A short camera code: the first three letters or digits of the make (`nik`, `can`, `son`), or of the model for Apple devices (`iph`), in lower case. It is `cam` when the camera is unknown (and `vid` for a video with no camera model). You can type your own code for a camera body in the Cameras table. | `nik` |
| `{camera}` | The camera model (`camera` when it is unknown) | `NIKON D7100` |
| `{date}` | Capture date as YYYYMMDD | `20250904` |
| `{time}` | Capture time as HHMMSS | `065401` |
| `{year}` | Capture year | `2025` |
| `{seq}` | Four-digit counter in capture order, starting at 0001, counted across everything on the source (including photos already imported), so it does not restart when you re-run | `0001` |
| `{orig}` | The original file name without its extension | `DSC_1234` |
| `{text}` | Your own words, typed in the **Text for {text}** field (a client or event name, say) | `Smith wedding` |

Characters that cannot be in a file name are replaced with `-`. The date and time used are the **shifted** capture time (see Clock shift). If several photos would get the same name (a burst within one second), they are ordered by capture time and then sub-second, and later ones get `_01`, `_02` and so on. Two runs therefore give the same names.

**Sub-folder pattern**: optional, same variables. Leave it empty to put everything straight into the destination. Example: `{year}/{date}` files each photo under its year and day.

**Saved template**: save a pattern, sub-folder pattern and `{text}` under a name (**Save**, **Update**, **Delete**) and pick it next time.

### Example

| Pattern | Result for a Nikon photo taken 4 Sep 2025 at 06:54:01 |
|---|---|
| `{cam}_{date}_{time}` | `nik_20250904_065401.nef` |
| `{date}_{time}_{orig}` | `20250904_065401_DSC_1234.nef` |
| `{text}_{seq}` with text `Smith wedding` | `Smith wedding_0001.nef` |

## Cameras and clock shift

The **Cameras** table lists every camera body found on the source (each physical camera, told apart by model and serial number, so two identical bodies are listed separately), with how many photos it took.

- **Name**: your own `{cam}` code for that body, so two identical bodies can be `nk1` and `nk2`. It is saved for next time.
- **Clock shift**: add or subtract time for a camera whose clock was wrong, written like `+01:00:00` or `-00:05:30`. It changes the new names and the capture time written to the sidecar, never the photo. It is **not remembered** for next time.

## Copyright and description

Written into the `.xmp` sidecar of each imported photo, never into the photo itself:

- **Creator** and **Copyright notice** (remembered between imports)
- **Description** and **Keywords** (separated by commas), for this import only

If a sidecar already exists and cannot be read as XMP, it is copied untouched and the row is flagged "sidecar left as it is".

## When a file with that name already exists

Choose **When a different file is already there**:

| Choice | What happens |
|---|---|
| **Skip it** (default) | The existing file stays; the new one is not copied. |
| **Keep both (add _01, _02)** | The new file gets the next free numbered name. |
| **Replace it** | The existing file is replaced, but only after the new copy has been verified. You are asked to confirm first. |

The same photo already in the destination (same size and same content) is **always** left alone, whatever you choose. That is what makes a repeat import quick and stops duplicates. This works even if the earlier copy has a different name (flagged "already there under another name").

Cullinator keeps no long-term record of what was imported. It compares with what is in the destination right now, so you can always import the same card again.

## Options

- **Read the card a second time to check it**: slower; catches a card that returns different data each time. Off by default.
- **Write a list of checksums**: adds a `.blake3` file to the destination listing every file copied and its fingerprint (hash), so you can prove later that nothing has changed.

## The preview table

Status values: **New**, **Already there**, **Different file in the way**. Flags: "named from file date", "kept both", "sidecar left as it is". Filter the table with **All**, **New**, **Already there**, **In the way**, **No capture time**, **Kept both**. The summary line above it totals each.

The table shows the first 200 rows and says "Showing 200 of N" when there are more; the summary line above it still counts everything. Planning problems are listed in [When Import will not start](#when-import-will-not-start).

## Messages you may see

When a file fails, the result lists the first 20 failures (and the first 10 notes) with the reason:

- **"the copy of … did not match the original"**: the copy was read back and differed. Try again; if it repeats, suspect the card reader or the disk.
- **"… read differently the second time; the card may be failing"**: only when **Read the card a second time** is on. Copy the card's files in another way and replace the card.
- **"the written file did not read back correctly"**: the disk returned something different from what was written. Check the destination disk.
- **"could not lock …"**: another import is already using that destination; wait for it or stop it.
- **A failed eject** shows the message macOS gave; close any program using the card and try again, or eject it in Finder.

## Interruptions

- Importing is one job per destination at a time. A lock file in the destination's `.cullinator` folder prevents two imports clashing.
- Your Mac is kept awake while it runs.
- If you pull the card or unplug the disk, the import stops cleanly. What was copied is complete and proven; run it again to finish, because finished files count as "already there".
- Half-written files use temporary names beginning `.cullinator-partial-` and are cleaned up.

## Import from the command line

```
cull import /Volumes/EOS_DIGITAL --to ~/Pictures/Working --dry-run
cull import /Volumes/EOS_DIGITAL --to ~/Pictures/Working --pattern "{cam}_{date}_{time}" \
     --creator "A. Photographer" --rights "Copyright 2026 A. Photographer"
```

See [chapter 9](09-command-line.md) for all options.
