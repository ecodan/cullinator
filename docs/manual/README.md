# Cullinator User Manual

Cullinator is a fast photo culler for macOS. It handles large raw shoots (Canon CR3 and CR2, Nikon NEF, Sony ARW, DNG) as well as JPEG and iPhone photos (HEIC, Live Photos, ProRAW). You bring photos in from a card, decide which to keep at speed, make quick fixes, and file the keepers away. It never modifies your photo files.

This manual is for photographers. You do not need to know how to program. A few chapters show command-line examples for people who like the Terminal; they are optional.

## Contents

1. [Getting started](01-getting-started.md): installing, the screen layout, where Cullinator keeps its data, and Settings.
2. [Import](02-import.md): copy photos from a card or folder, renamed and verified.
3. [Culling](03-culling.md): grid, single, compare and superimpose views; marks, scores, filters, and the Contains search.
4. [Quick edits](04-quick-edits.md): rotate, straighten, crop, exposure, highlights, shadows, temperature and tint.
5. [Organize](05-organize.md): file keepers into folders, send the rest to the Trash, with a plan you confirm first.
6. [The Assistant](06-assistant.md): an optional chat helper (Anthropic, OpenAI, or a local Ollama model).
7. [Sidecars and other editors](07-sidecars.md): what is written to `.xmp` files and what is not.
8. [Keyboard shortcuts](08-keyboard-shortcuts.md): every default key, and how to change them.
9. [The command line (`cull`)](09-command-line.md): every command, with examples.
10. [Troubleshooting and FAQ](10-troubleshooting.md)
11. [Extending Cullinator with plugins](11-extending.md)
12. [Other AI agents](12-agents.md): let Claude Desktop, Claude Code or a script look at your photos and, if you allow it, mark them, file them and import.

## The workflow in one minute

The three stages on the left rail follow a shoot from card to archive:

| Stage | What you do there |
|---|---|
| **1 Import** | Copy photos from a card or folder into a working folder, renamed by a pattern. Every copy is read back and checked. |
| **2 Cull** | Look at the photos, mark each one Keep, Dump or Skip, give scores of 1 to 5, and make quick fixes. |
| **3 Organize** | Say what happens to each group of marked photos: move to a folder, file by rules, send to the Trash, or leave alone. Review the plan, then confirm. |

## Safety promises

- Cullinator never changes the contents of a photo file.
- Importing only reads the card. It never erases or writes to it.
- Nothing is moved or deleted until you review a plan and confirm it, unless you have allowed outside agents to change things (see below).
- Dumped photos go to the Trash by default.
- The Assistant, if you use it with an AI model, can only propose changes. Nothing happens until you press Apply. (If you point it at an outside agent, that agent's own rules apply: see chapter 12.)
- Other AI agents can only look unless you turn on **Let outside agents change things**, and even then they cannot delete photos for good or overwrite files.

## Status of this manual

This manual describes what the app and the `cull` command do today. A few things have not yet been checked against real equipment, and the chapters say so where they come up:

- Canon CR3 files (no sample file has been tested yet).
- Which photo editors honour the quick-edit values and star ratings that Cullinator writes into `.xmp` files.
- The Assistant with a real cloud model (it has been tested with scripted answers and, optionally, with a local Ollama model).
- Importing from a real card reader (it has been tested with synthetic cards and copies of a folder).
- HEIC, iPhone ProRAW DNG and Live Photos (tested with synthetic files only, not files from a phone or camera).
- Outside agents: `cull mcp` and the Assistant's outside-agent link have been tested with scripted clients and a stand-in agent, not a real one (chapter 12).
