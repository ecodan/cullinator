# 9. The command line (`cull`)

`cull` is a command-line tool that does the same things as the app, using the same engine. It is useful for scripts, bulk jobs, and working on a Mac you reach over SSH. It is entirely optional.

Run `cull --help` (or `cull help`, `cull -h`, or `cull <command> --help`) for a summary; asking for help never runs the command. If you built the project yourself, the tool is `./target/release/cull`.

Paths to photos are always **relative to the folder** you name, exactly as `cull list` prints them. Marks and scores set from the command line are the same marks the app shows. If the app is open on that folder and does not show a change, use **Refresh folder**.

Exit codes: `0` success; `1` the command ran but some files failed or the plan had problems (an import with failed files, an Organize with failures or blockers); `2` the command could not start or was refused (bad arguments, a missing folder, an Assistant error).

Settings and Assistant configuration are shared with the app. To experiment without touching your real settings, set `CULLINATOR_HOME=<empty folder>`.

## Command summary

| Command | What it does |
|---|---|
| `cull scan <folder>` | Count photos and marks |
| `cull list <folder>` | List photos with mark, score and path |
| `cull mark <folder> ... <path>...` | Set marks and scores |
| `cull edit <folder> <path>...` | Quick edits |
| `cull import <source> --to <folder>` | Import from a card or folder |
| `cull organize <folder> --rules <file>` | File keepers and remove dumps |
| `cull ask <folder> "<request>"` | Ask the Assistant |
| `cull apply <folder> <number>` | Apply an Assistant proposal |
| `cull assistant memory ...` | See and edit what the Assistant remembers |
| `cull docs [<page>]` | Read this manual from the terminal |
| `cull serve [folder]` | Serve the web version of the app on this computer |
| `cull mcp [folder]` | Let another AI agent use Cullinator (see [chapter 12](help:12-agents)) |

## scan

```
cull scan <folder> [--json]
```

Opens the folder (building thumbnails and reading metadata) and prints the counts.

```
$ cull scan ~/Pictures/Working
1204 photos: 312 keep, 640 dump, 20 skip, 232 unmarked
marks are saved in <folder>/.cullinator/state.sqlite
```

It also reports files that could not be read and files still being copied. `--json` prints the counts as JSON.

## list

```
cull list <folder> [--status all|unmarked|keep|dump|skip] [--min-score N]
                   [--sort captured|name|score] [--about "<words>"] [--json]
```

One line per photo: mark, score, path.

| Flag | Meaning |
|---|---|
| `--status` | Only photos with this mark (default `all`) |
| `--min-score N` | Only photos scored N (0 to 5) or more (a number above 5 counts as 5) |
| `--sort` | `captured` (default), `name` or `score` |
| `--about "<words>"` | Only photos whose recognised contents match every word, as in the **Contains** box (waits for recognition to finish) |
| `--json` | Full details of each photo as JSON |

```
$ cull list ~/Pictures/Working --status keep --min-score 4
keep 4 day1/DSC_0042.nef
keep 5 day1/DSC_0057.nef
cull list ~/Pictures/Working --about "mountain" --sort score
```

## mark

```
cull mark <folder> (--keep | --dump | --skip | --clear) [--score N] <path>...
cull mark <folder> --score N <path>...
```

Set the mark, the score (0 to 5), or both, on the listed photos. `--clear` removes the mark.

```
cull mark ~/Pictures/Working --keep --score 4 day1/DSC_0042.nef day1/DSC_0043.nef
cull mark ~/Pictures/Working --dump day1/DSC_0044.nef
cull mark ~/Pictures/Working --score 0 day1/DSC_0042.nef
```

## edit

```
cull edit <folder> <path>... [--rotate 90|-90|180] [--exposure <EV>]
                             [--crop l,t,r,b] [--angle <degrees>] [--reset]
cull edit <folder> <path> --show [--json]
```

Non-destructive quick edits (see [chapter 4](04-quick-edits.md)).

| Flag | Meaning |
|---|---|
| `--rotate` | Turn by 90, -90 or 180 degrees. **Adds** to the photo's current rotation. |
| `--exposure` | Exposure change in EV, for example `0.7` or `-1`. **Adds** to the current exposure. |
| `--crop l,t,r,b` | Crop rectangle as four fractions of the picture from 0 to 1 (left, top, right, bottom). **Replaces** the current crop. |
| `--angle` | Straighten, -45 to 45 degrees. **Replaces** the current angle. |
| `--reset` | Remove all edits from the photos |
| `--show` | Print the photo's current edit (add `--json` for JSON) |

Highlights, shadows, temperature and tint are available only in the app.

```
cull edit ~/Pictures/Working day1/DSC_0042.nef --rotate 90
cull edit ~/Pictures/Working day1/DSC_0042.nef --crop 0.1,0.05,0.9,0.95 --angle 1.5
```

Orientation, crop, angle and exposure are written to the `.xmp` sidecar when sidecar writing is on.

## import

```
cull import <source> --to <folder> [--also <folder>]
            [--pattern "{cam}_{date}_{time}"] [--subfolder <pattern>] [--text <words>]
            [--on-conflict skip|keep-both|overwrite]
            [--shift "<body>=+HH:MM:SS"]...
            [--creator T] [--rights T] [--description T] [--keyword K]...
            [--no-other] [--verify-source] [--manifest] [--dry-run] [--json]
```

Copies photos and video from a card or folder into `--to`, renamed and verified. See [chapter 2](02-import.md) for the full explanation.

| Flag | Meaning |
|---|---|
| `--to <folder>` | Destination (required) |
| `--also <folder>` | A second destination for a backup copy |
| `--pattern` | File name pattern: `{cam} {camera} {date} {time} {year} {seq} {orig} {text}` |
| `--subfolder` | Sub-folder pattern, same variables |
| `--text` | The words that `{text}` stands for |
| `--on-conflict` | What to do when a different file has the name: `skip` (default), `keep-both` or `overwrite` |
| `--shift "<body>=+HH:MM:SS"` | Correct a camera's clock. `<body>` is the camera as the Cameras table shows it (its model, or `model\|serial`). May be repeated. |
| `--creator`, `--rights`, `--description` | Written to each photo's sidecar |
| `--keyword K` | A keyword for the sidecar. May be repeated. |
| `--no-other` | Do not copy files that are not photos or video |
| `--verify-source` | Read the source a second time to check it |
| `--manifest` | Write a `.blake3` checksum list to the destination |
| `--dry-run` | Print what would happen and write nothing |
| `--json` | Machine-readable output (progress goes to stderr, and is left out when stderr is not a terminal) |

The source is only read. Existing files are never replaced unless you pass `--on-conflict overwrite`. The exit code is 1 if any file failed.

```
# See what would happen
cull import /Volumes/EOS_DIGITAL --to ~/Pictures/Working --dry-run

# Do it, with a camera clock that was an hour slow, and copyright in the sidecars
cull import /Volumes/EOS_DIGITAL --to ~/Pictures/Working \
     --shift "NIKON D7100=+01:00:00" \
     --creator "A. Photographer" --rights "Copyright 2026 A. Photographer" \
     --keyword wedding --keyword smith

# Into a year/day sub-folder, with a backup copy on another disk
cull import ~/Downloads/phone --to ~/Pictures/Working --also /Volumes/Backup/Working \
     --subfolder "{year}/{date}" --pattern "{date}_{time}_{orig}"
```

## organize

```
cull organize <folder> --rules <file.json> [--root <archive>]
              [--on-conflict skip|keep-both|overwrite]
              [--dumps trash|permanent|leave|folder] [--dumps-folder <path>]
              [--text <words for {text}>] [--dry-run] [--json]
```

Files keepers by rules and removes dumps, exactly as the Organize screen does (see [chapter 5](05-organize.md)). Skipped and unmarked photos stay.

The rules file is JSON, in one of two shapes:

**Lanes** (preferred): one lane for each mark, each with an action. `--root` and `--dumps` are not used.

```json
{
  "name": "Yearly archive",
  "lanes": {
    "keep": {
      "action": "rules",
      "folder": "/Volumes/Archive/Photos",
      "rules": [
        { "name": "Best of", "when": { "type": "stars", "min": 4, "max": 5 }, "folder": "{year}/Best of" },
        { "name": "Everything else", "folder": "{year}/{capture_date}" }
      ]
    },
    "dump": { "action": "trash" },
    "skip": { "action": "leave" },
    "unmarked": { "action": "leave" }
  }
}
```

**Older shape**: a plain list of rules (or `{ "root": ..., "rules": [...] }`) for the keepers. Give the archive with `--root`. Dumps follow `--dumps`.

```json
[
  { "name": "Everything", "folder": "{year}/{capture_date}" }
]
```

| Flag | Meaning |
|---|---|
| `--rules <file>` | The rules file (required) |
| `--root <archive>` | The archive folder, for the older shape |
| `--on-conflict` | If a different file has the name: `skip` (default), `keep-both`, `overwrite` |
| `--dumps` | Older shape only: `trash` (default), `permanent`, `leave` or `folder` (with `--dumps-folder`) |
| `--text` | The words that `{text}` stands for |
| `--dry-run` | Print the plan and stop |
| `--json` | Machine-readable output |

Always start with `--dry-run`:

```
$ cull organize ~/Pictures/Working --rules archive.json --dry-run
   212  2025/20250904  (new folder)
    97  2025/Best of
312 to file, 0 already in the archive, 0 clash, 640 dumps, 252 left (skip or unmarked), 0 with no rule, 0 with no capture time
```

Then run it by removing `--dry-run`. If the rules have mistakes, or a lane has no folder yet, the command prints the problems and exits with 1 without moving anything. The printed summary reports what was filed, trashed or deleted, and lists any failures.

## docs

```
cull docs                          # the chapters and their sections
cull docs 03-culling               # a whole chapter, as plain text
cull docs 03-culling#compare       # one section
cull docs --search "sidecar"       # sections matching every word
cull docs ... --json               # the same, as JSON
cull docs --version                # a fingerprint (SHA-256) of the manual in this build
```

The manual inside the app and this command read the same text, which is compiled into `cull`, so it always matches the version you have. An unknown page name exits with code 2. `--version` is for release checks: it must equal the fingerprint of the files in `docs/manual/`, which proves the build carries the current manual.

## ask and apply

```
cull ask <folder> "<request>"
cull apply <folder> <number>
```

`cull ask` talks to the Assistant (set it up first in the app, or export `ANTHROPIC_API_KEY` or `OPENAI_API_KEY`). It prints the reply and any numbered proposals. **Nothing changes until you run `cull apply`** for a proposal you have read. There is no option that applies a proposal unseen.

```
cull ask ~/Pictures/Working "show me the photos from before 9 am that are still unmarked"
cull ask ~/Pictures/Working "dump everything unmarked from before 9 am"
  . 41 photos found
proposal 1: Mark 41 photos as dump
cull apply ~/Pictures/Working 1
```

Screen-only changes (filtering, opening photos) do nothing from the command line.

## assistant memory

```
cull assistant memory list
cull assistant memory add "<text>"
cull assistant memory forget <id>
```

What the Assistant remembers about how you like things done. The same list is in Settings → Assistant.

## serve

```
cull serve [folder] [--port 4173] [--ui <dir>]
```

Serves the same user interface in a web browser on this computer at `http://127.0.0.1:<port>/?token=...`. The exact URL, with its one-time token, is printed when it starts; open that URL. The server listens on this Mac only (127.0.0.1), checks where each request comes from, and needs the token, so other computers and other web pages cannot use it.

`--ui <dir>` serves the interface files from a folder you name instead of the built-in location. If you move the `cull` binary away from the source folder it was built in, give `--ui` or set `CULLINATOR_UI`, because it finds the interface files relative to the source tree.

## mcp

```
cull mcp [folder]
```

Lets another AI agent (Claude Desktop, Claude Code, a script) use Cullinator over the Model Context Protocol on standard input and output. It is started by the agent, not typed by hand. If the Cullinator app (or `cull serve`) is running, it talks to that one and the agent sees the folder you have open; otherwise it opens `[folder]` itself. Looking is always allowed; changing marks, stars, Organize and Import needs **Let outside agents change things** in Settings. Nothing is deleted for good and no file is overwritten. If the app is already running, it uses the folder the app has open and ignores `[folder]`. See [chapter 12](help:12-agents) for connecting an agent and what it can do.

## Not on the command line

These are available only in the app: highlights, shadows, temperature and tint edits, Compare and Superimpose, and Undo of Organize moves (use the app's **Undo the moves** button right after a run).
