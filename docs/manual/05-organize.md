# 5. Organize

Organize is the third step. After culling, it decides what happens to each group of photos: keepers go to their permanent folders, dumped photos go to the Trash, and everything else stays where it is. It always shows you a plan first and does nothing until you confirm.

Open the folder you have culled first (Organize works on the folder open in Cull), then go to **Organize** in the left rail (or press **Cmd+3**).

## Four lanes

There is one lane for each mark. Each lane has exactly one action.

| Lane | Default action |
|---|---|
| **Keep** | **Move to a folder** (a folder you must still choose; until then keepers stay where they are) |
| **Dump** | **Move to the Trash** |
| **Skip** | **Leave alone** |
| **Unmarked** | **Leave alone** |

The left panel lists the four lanes with a one-line summary of what each will do, and the number of photos in each. Click a lane to see and change its action.

### The five actions

| Action | What happens |
|---|---|
| **Move to a folder** | All photos in the lane move into one folder you choose, with their sidecars and paired JPEGs. A bare name (for example `Rejects`) makes that folder **beside** the open folder, not inside it. A full path works too. |
| **File into folders by rules** | Each photo is filed in a sub-folder of the folder you choose, decided by an ordered list of rules (below). |
| **Move to the Trash** | The photos go to the macOS Trash and can be put back from there in Finder. |
| **Delete for good** | The photos are removed from the disk and **cannot be brought back**. The screen warns: "Deleted photos do not go to the Trash and cannot be brought back." |
| **Leave alone** | They stay where they are. |

**Leave alone** (a lane action) means every photo in the lane stays put. The per-rule **leave in place** (below) is different: it keeps just the photos that rule matches where they are while other rules still file the rest.

A lane's destination folder is never inside the open folder. Every file that shares a photo's name (its `.xmp` sidecar, other sidecars, a paired JPEG, a Live Photo's movie) travels with it.

## Rules

For a lane set to **File into folders by rules**, you choose a folder (the base, for example your archive) and build a list of rules. The list is read from top to bottom and **the first rule a photo matches decides where it goes**. A rule has:

- a **name**,
- optionally a **condition** (**when**); a rule with no condition matches every photo, so it is a good last rule ("Everything else"),
- a **folder pattern**, relative to the base folder,
- or **leave in place**, to keep matching photos where they are,
- an on/off switch (**Rule is on**).

A **group** is a rule that contains rules of its own. Its folder is put in front of the folders of the rules inside it. If nothing inside a group matches, the photo moves on to the next rule below the group.

The list editor on the screen edits a rule's **name**, its on/off switch, a **From/To** date range and the **folder pattern**. Conditions on camera, file type or stars, **all/any/not** combinations, **groups**, yearly ranges and **leave in place** can only be set with **Edit as JSON** (below) or by asking the Assistant.

Use the up and down arrows to reorder, **Add a rule**, **Remove rule**, and **Remove all rules**. Mistakes show up in the **Plan** card in plain words (and **Review and organize…** stays off until they are fixed) ("can never be reached, because ... above it catches every photo", "unknown variable"). If you run a plan with an unknown `{variable}` anyway, it is simply left out of the folder name; the plan warns you first.

### Conditions

| Condition | Matches |
|---|---|
| **when** (a time range) | A date range (`2025-09-01` to `2025-09-15`, or with times `2025-06-14T13:30`), a range that repeats **every year** (`03-21` to `06-20`, which may wrap the new year such as `12-20` to `01-05`), or a time of day (`13:00` to `15:00`, which may wrap midnight). Both ends are inclusive. |
| **camera** | Any listed word appears in the camera's make, model or short code (case ignored). |
| **file type** | Extensions (`nef`, `dng`, `jpg`, `heic`) or kinds (`raw`, `jpeg`, `heic`). |
| **stars** | A score range, for example 4 to 5. |
| **all** / **any** / **not** | Combine other conditions. |

### Folder pattern variables

| Variable | Gives |
|---|---|
| `{year}` | Capture year, e.g. `2025` |
| `{month}` | Capture month, e.g. `09` |
| `{date}` | The rule's start date, as YYYYMMDD. For a one-off date range, the start of the range; for a yearly range, that year plus the range's start (a spring rule from `03-21` gives `20250321`); otherwise the photo's own capture date. |
| `{capture_date}` | The photo's own capture date, YYYYMMDD |
| `{name}` | The rule's name |
| `{cam}` | The camera's short code, such as `nik` or `iph` (as in Import) |
| `{text}` | Your own words, typed in the **Text for {text}** box |

A `/` inside a value (a rule's name, your `{text}`) becomes `-`, so values cannot create extra folders by accident. Folder patterns themselves may use `/` to make nested folders, for example `{year}/{date} - {name}`. A photo with no capture time cannot be matched by a date rule and stays where it is (the plan counts them: "N photos have no capture time and stay here").

### Starting points

With an empty rule list, three one-click starts are offered:

- **Everything in one folder per day**: `{year}/{capture_date}`
- **Best of (4 to 5 stars) and the rest**: 4 and 5 star photos go to `Best of {year}`, everything else to `{year}`
- **Seasons, by year**: winter, spring, summer, fall, each as `{year}/{date} - {name}` (winter from 1 Jan, spring from 21 Mar, summer from 21 Jun, fall from 21 Sep)

### Editing rules as JSON

**Edit as JSON** shows the rules as a list you can paste or edit, and **Use these rules** applies it. **Back to the list** returns to the form. Nothing moves until you confirm the plan.

Example rules for the Keep lane: a trip that overrides the season for its dates, then the seasons, which are repeated every year:

```json
[
  {
    "name": "Iceland trip",
    "when": { "type": "when", "from": "2025-06-02", "to": "2025-06-12" },
    "folder": "{year}/{date} - {name}"
  },
  {
    "name": "winter",
    "when": { "type": "when", "from": "01-01", "to": "03-20", "yearly": true },
    "folder": "{year}/{date} - {name}"
  },
  {
    "name": "spring",
    "when": { "type": "when", "from": "03-21", "to": "06-20", "yearly": true },
    "folder": "{year}/{date} - {name}"
  },
  {
    "name": "summer",
    "when": { "type": "when", "from": "06-21", "to": "09-20", "yearly": true },
    "folder": "{year}/{date} - {name}"
  },
  {
    "name": "fall",
    "when": { "type": "when", "from": "09-21", "to": "12-31", "yearly": true },
    "folder": "{year}/{date} - {name}"
  }
]
```

A photo taken on 5 June 2025 goes to `2025/20250602 - Iceland trip`; one taken on 4 July 2025 goes to `2025/20250621 - summer`.

Examples of other conditions:

```json
{ "name": "Best of", "when": { "type": "stars", "min": 4, "max": 5 }, "folder": "Best of {year}" }

{ "name": "Phone JPEGs",
  "when": { "type": "all", "of": [
    { "type": "file_type", "is": ["jpeg"] },
    { "type": "not", "cond": { "type": "camera", "is": ["nikon"] } } ] },
  "folder": "phone/{month}" }

{ "name": "Leave the night shots", "when": { "type": "when", "from": "22:00", "to": "04:00" }, "leave": true }
```

A group (here a wedding day, with the ceremony in its own sub-folder):

```json
{
  "name": "Wedding",
  "when": { "type": "when", "from": "2025-06-14", "to": "2025-06-14" },
  "folder": "{date} - {text}",
  "rules": [
    { "name": "ceremony", "when": { "type": "when", "from": "13:00", "to": "15:00" }, "folder": "ceremony" },
    { "name": "rest of the day", "folder": "party" }
  ]
}
```

With **Text for {text}** set to `Smith` the ceremony photos go to `20250614 - Smith/ceremony`.

### A complete setup file (for the command line)

The command line reads a "lanes" file. It is the same thing the screen builds:

```json
{
  "name": "Yearly archive",
  "lanes": {
    "keep":     { "action": "rules", "folder": "/Volumes/Archive/Photos", "rules": [
                    { "name": "Everything", "folder": "{year}/{capture_date}" } ] },
    "dump":     { "action": "trash" },
    "skip":     { "action": "leave" },
    "unmarked": { "action": "leave" }
  }
}
```

Lane actions are `folder`, `rules`, `trash`, `delete` and `leave`. A `folder` or `rules` lane needs `"folder"`. The command line also accepts an older plain rules file (an object with `root` and `rules`). A lane with `"action": "folder"` may use a bare name such as `"Rejects"` for a folder beside the open one. See [chapter 9](09-command-line.md) for `cull organize`.

## Saved setups

Your lane choices and rules last only for this session unless you save them. Under **Saved setups**, type a **Name to save as** and click **Save**. Click a saved setup to load it, or **Delete** to remove it. Saved setups are kept in your settings file.

## The plan

The **Plan** shows exactly what will happen, before anything does:

- one lane at a time: the table shows only the lane selected in the left panel, and the counts cover every lane;
- how many photos will be filed or moved, how many dumps go to the Trash or are deleted, how many stay,
- a table of destination folders: **Folder**, **Rule**, **Photos**, **Size**, and the **From first to last** capture times (for the lane you are looking at), with "folder exists" or "new folder",
- photos already in the destination with identical content ("nothing to copy, the copy here is removed once compared again"),
- photos where a different file with the same name is in the way,
- photos that match no rule, photos with no capture time, and rules that caught nothing,
- whether the move is on the **same disk** (files are simply renamed into place) or **another disk** (space needed and free space shown; each file is copied and read back before the original is removed).

If a lane still **needs a folder**, the plan tells you and those photos stay put.

### If a different file has the same name

Choose **If a different file has the name**:

| Choice | Result |
|---|---|
| **Skip it (leave here)** | The photo stays in the open folder. |
| **Keep both (add _01)** | The photo is filed under a new name. |
| **Replace it** | The existing file is replaced. The confirmation says so. |

A photo that is already there with identical content is never copied again.

## Confirming and running

1. Click **Review and organize…**
2. Read the confirmation: how many photos move into how many folders; how much is copied across disks; how many dumps go to the Trash ("You can put them back from the Trash in Finder") or are deleted for good ("This cannot be undone"); how many stay where they are. Sidecars and paired JPEGs travel with each photo.
3. Click **Organize**. Progress is shown. You can stop it; what was already moved is complete, and running it again finishes the rest.

Nothing runs unless the plan you confirmed still matches reality. If the counts have changed since you looked (for example, you marked more photos), Cullinator refuses and asks you to review again.

## Safety of moves

- A photo moves **whole or not at all**: the raw, its paired JPEG and its sidecars all move, or none do.
- Moves on the same disk are renames. Moves to another disk are copied, **read back and compared**, and only then is the original removed.
- Cullinator never replaces a different file unless you chose **Replace it**.
- A photo that leaves the open folder loses its mark in that folder, but the mark is remembered with the move so that Undo restores it.

## The result and Undo

When it finishes, **Organized** shows counts: **Filed**, **Already there**, **Filed under a new name**, **Replaced**, **Skipped (name taken)**, **Moved to the Trash**, **Deleted**, and **Failed** (with a **What failed** list).

- **Undo the moves** puts filed photos back where they were, with their marks. It reports "N photos put back".
- **Trash**: dumped photos are restored from the Trash in Finder ("Dumps are restored from the Trash in Finder").
- **Delete for good** cannot be undone.
- **Open the folder** opens the destination in Cull. **Back to Cull** returns to your folder.

## Trash or delete?

Use **Move to the Trash** unless you are certain. It is the default for the Dump lane, it keeps your safety net, and emptying the Trash is then your own decision. The Assistant can set lanes to anything except **Delete for good**.

## Asking the Assistant to set it up

For anything involved, describe it to the Assistant ("file the keepers by season, with the trip from 2 to 12 June as its own folder") and it fills in the lanes and rules on screen. It never runs them. You still review the plan and press **Organize**. See [chapter 6](06-assistant.md).
