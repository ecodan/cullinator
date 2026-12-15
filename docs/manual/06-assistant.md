# 6. The Assistant

The Assistant is an optional chat helper. You type what you want done to the open folder in plain words and it does the clicking: "hide the screenshots", "show the cow photos", "dump everything unmarked from before 9 am", "move the photos of people to a folder called People".

It is a helper, not a judge. It does not decide which photos are good. It cannot see your pictures.

You do not need it. Everything it does you can do by hand.

## Opening it

Type in the box at the bottom: **Enter** sends, **Shift+Enter** starts a new line.

Press **Cmd+J**, or click **Assistant** on the left rail. It is available on every screen, and it knows which screen you are on, what is selected and which filters are on, so "these", "this one" and "the rest" work.

## Setting it up

The first time, the panel shows **Set up the Assistant**:

1. Pick a **Provider**: **Anthropic**, **OpenAI**, or **Ollama (on this Mac, no key)**.
2. Paste the **API key** (not needed for Ollama).
3. Check the **Model**. The suggested starting values are `claude-haiku-5-5` for Anthropic and `gpt-4.1` for OpenAI; you can type any model name your account has. For Ollama, type the model name exactly as Ollama lists it.
4. Click **Save**.

The key is stored on this computer only, in a private file (`agents.json` in `~/Library/Application Support/cullinator/`, readable only by you), and is never shown again. If you already saved a key for a provider, leave the key field empty to reuse it.

Once set up, a **Model** menu at the bottom of the panel switches between configured models, and **Add a model...** adds another. A model without a saved key is marked "(no key)".

### Anthropic and OpenAI

You need your own account and an **API key** from the provider's developer console (Anthropic: console.anthropic.com; OpenAI: platform.openai.com). A login to a chat subscription such as Claude or ChatGPT is not an API key and will not work here. **Using the Assistant with these providers is billed by the provider to you.** Cullinator does not charge anything and does not add to the cost, but each message you send is a paid request. Conversations are short and mostly text, so costs are small, but they are your responsibility.

Instead of pasting a key you can point `agents.json` at an environment variable. If `ANTHROPIC_API_KEY` is already set when Cullinator starts, the Assistant counts as set up and the setup screen may never appear. The built-in defaults read `ANTHROPIC_API_KEY` and `OPENAI_API_KEY` if they are set (the `cull` command line also uses these).

### Ollama (local, free)

Ollama runs a model on your own Mac, so nothing leaves the computer and there is no key or bill. Install Ollama, pull a model that supports tool use, start it, and choose **Ollama** in the setup. The default address is `http://localhost:11434`. If Ollama listens somewhere else, change `base_url` under that model's `provider_auth` in `agents.json`. Small local models may be less reliable at following tool instructions than the cloud models.

### Using your own agent instead

You can also send the panel's messages to an AI agent already on your Mac, with no API key; see [chapter 12](help:12-agents). Other agents can use Cullinator too.

## What it can do

| It can... | How |
|---|---|
| Find photos by mark, score, camera, file type, folder, name, capture date or time range, and by **what is in them** (the same on-Mac Contains search) | Reads only; runs at once |
| Summarise the folder: counts by mark, camera, day and folder, and list the folders | Reads only |
| Change what you see: set the filter, open a photo, compare two to four photos | Applied at once |
| Hide or unhide photos | Applied at once, with **Undo** |
| Propose marks (Keep, Dump, Skip, none) for a group of photos | A proposal: you press **Apply** |
| Propose star scores | A proposal |
| Propose moving photos to a folder (with paired JPEGs and sidecars) | A proposal |
| On the Organize screen, set the lanes and rules | Puts them on the screen only; you review the plan and run it yourself |
| Answer questions about Cullinator itself (how to do something, what a feature or shortcut does) by looking them up in this manual; if the manual has nothing on it, it says so | Reads only |
| Remember a short fact about how you like things done | Shown to you; you can delete it |

## What it cannot do

- It cannot see photos or judge sharpness, exposure or "the best shot".
- It cannot recognise who a person is. "Photos with people" works; "photos of my cousin Sam" does not.
- It cannot delete anything. On Organize it can choose Trash, a folder, rules or leave, but never **Delete for good**.
- It cannot import, run Organize, or edit photos. (This is the Assistant with an AI model. With an outside agent set in Settings, the agent can, if you turned on **Let outside agents change things**: see chapter 12.)
- It cannot change marks, scores or move files without your Apply.
- It stops after 8 steps (tool rounds) per message and says "that took too many steps; try a simpler request". You can press **Stop** at any time.

## Proposals: nothing changes until you press Apply

When the Assistant wants to change marks, scores or move files, it shows a card: what will happen, how many photos, and the photos themselves.

- **Show them** displays exactly those photos in the grid.
- **Apply** (or **Apply all N** when there are several) does it. **Cancel** drops it.
- After applying, the card offers **Undo**. It then shows **Done**, **Undone**, **Cancelled**, or "Nothing was changed" if something went wrong.

The model has no way to apply a proposal itself. Only your click does.

Moves follow the same rules as Organize: a photo moves whole or not at all (raw, paired JPEG and every sidecar), nothing is ever overwritten (a name clash stops that photo and is reported), a move across disks is copied, read back and compared before the original goes, and every move is logged so Undo can put it back. A relative destination means inside the open folder; to put photos in a folder beside the open one, give the full path.

- **Undo** for a hide works only in the same turn it was made.
- Proposals you have not applied are cancelled when the folder is refreshed.

Only the Assistant's proposals need Apply. Screen-only changes such as filtering or hiding happen at once and can be undone.

## Privacy: what is sent where

With Anthropic or OpenAI, each message sends to that provider: **your messages and photo details** (file names, capture times, camera settings, marks, scores, folder names, and what was recognised in the photos on this Mac). **The photos themselves are never sent.** The panel says so under the message box, naming the model.

The key and the conversation stay on your computer except for what is sent to the provider as part of a request. The conversation is not saved between sessions; **New chat** starts afresh.

When you ask how Cullinator works, the Assistant reads this manual, which is part of the app and holds none of your photo details; the pages it reads become part of the conversation sent to the provider.

With **Ollama**, nothing leaves your Mac.

Check your provider's own terms for how it handles what you send.

## Memory

When a request could mean two things (for example, does "get rid of" mean dump or hide?), the Assistant may ask once and offer to remember your answer. Each fact is kept short (up to 300 characters). A remembered fact appears in the chat as "Remembered: ..." with **Forget**.

- Every remembered fact is listed in **Settings → Assistant → What it remembers**, each with **Forget**.
- Memory only steers how requests are understood. It never grants permission: changes still need your Apply.
- From the command line: `cull assistant memory list`, `cull assistant memory add "..."`, `cull assistant memory forget <id>`.

## Advanced: agents.json and prompts

Most people never need this section; the setup screen above is enough.

`agents.json` is in `~/Library/Application Support/cullinator/`. It has the same shape as a standard "models and agents" config:

```json
{
  "_models": {
    "claude-standard": {
      "model_provider": "anthropic",
      "model_family": "claude",
      "model_version": "claude-haiku-5-5",
      "model_parameters": { "temperature": 0.2, "max_tokens": 4096 },
      "provider_auth": { "api_key_env": "ANTHROPIC_API_KEY" }
    },
    "ollama-local": {
      "model_provider": "ollama",
      "model_family": "ollama",
      "model_version": "your-model-name",
      "model_parameters": { "temperature": 0.2 },
      "provider_auth": { "base_url": "http://localhost:11434" }
    }
  },
  "assistant": { "model_id": "claude-standard", "prompt": "assistant:latest" }
}
```

- `provider_auth` takes `api_key` (the key itself) or `api_key_env` (the name of an environment variable).
- `assistant.model_id` picks the model in use. `model_parameters` under `assistant` override the model's.
- `prompt` is `<name>:<version>`; `latest` picks the highest version.
- Prompts are versioned TOML files with keys `v1`, `v2`, and so on. A file called `assistant.toml` in `~/Library/Application Support/cullinator/prompts/` replaces the built-in one.

Edit with care: if the file is not valid JSON the Assistant cannot start.

## On the command line

```
cull ask ~/Pictures/Working "dump everything unmarked from before 9 am on 3 September"
cull apply ~/Pictures/Working 1
```

`cull ask` prints the reply and numbered proposals; nothing changes until you run `cull apply <folder> <number>` for the one you have read.

## Try it with care

The Assistant has been tested with scripted model answers, a local Ollama model, and a real Anthropic model from the command line. OpenAI has not been tried with a real key, and the in-app panel has seen less real-model use than `cull ask`. Check what it proposes before you press **Apply**.
