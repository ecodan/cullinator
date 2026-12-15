# 12. Other AI agents

Other AI agents, such as Claude Desktop, Claude Code or a script you wrote, can use Cullinator for you. They can see which photos you are looking at, read marks and stars, set marks and stars, set up and run Organize plans, and run an Import. This chapter covers how to connect one, what it may do, and how to use an agent of your own inside the Assistant panel.

You do not need any of this. Everything an agent does you can do by hand.

## Letting agents change things

Looking is always allowed. Anything that **changes** something is switched off until you turn it on:

1. Open **Settings**, then **Outside agents**.
2. Tick **Let outside agents change things**.

While it is off, an agent that tries to change something is told how to ask you to turn it on. Turn it off again whenever you like.

With the switch on, an agent can still never:

- delete photos for good (dumps go to the Trash),
- overwrite a file during an Import or an Organize run,
- edit a photo file (Cullinator never does).

An Organize run also needs the counts from a plan the agent has just looked at, so a folder that changed since is refused, exactly as for you.

## Connecting an agent

Agents connect with the `mcp` command, which speaks the Model Context Protocol on standard input and output. The app itself includes it:

```
/Applications/Cullinator.app/Contents/MacOS/cullinator mcp
```

If you installed the `cull` command, `cull mcp` does the same.

**Claude Desktop:** add this to its configuration file (Settings, Developer, Edit Config), then restart it:

```json
{
  "mcpServers": {
    "cullinator": {
      "command": "/Applications/Cullinator.app/Contents/MacOS/cullinator",
      "args": ["mcp"]
    }
  }
}
```

**Claude Code:**

```
claude mcp add cullinator -- /Applications/Cullinator.app/Contents/MacOS/cullinator mcp
```

### The running app, or its own copy

If the Cullinator app is open (or `cull serve` is running), `mcp` talks to it through a private channel that only you can use. The agent then sees the folder you have open and the photos in scope, the ones the grid is showing, and marks it sets appear on your screen at once.

If the app is not running, `mcp` works on its own. Give it a folder: `cull mcp ~/Pictures/Shoot`. Without a folder, the agent can open one itself, once you have allowed changes.

## What an agent can do

| Tool | What it does | Needs the switch |
|---|---|---|
| `get_status`, `get_scope` | Which folder is open, and the photos in scope: the filter on screen, with counts | No |
| `list_photos`, `get_photo` | Photos with path, mark, stars, camera and capture time, and what local recognition found | No |
| `read_help` | Look up this manual | No |
| `organize_templates`, `organize_try`, `organize_plan`, `organize_status` | Example rules, where rules would file one made-up photo, the plan for the open folder (nothing moves), and progress | No |
| `import_sources`, `import_scan`, `import_plan`, `import_status` | Cards that are plugged in, read a source, preview an import (nothing is written), and progress | No |
| `open_folder` | Open a folder | Yes |
| `set_marks`, `set_stars` | Set Keep, Dump, Skip or none, and stars 0 to 5. Stars go to `.xmp` sidecars when that setting is on | Yes |
| `organize_set_rules` | Put a rule set on the Organize screen for you to review | Yes |
| `organize_run`, `organize_cancel` | Run or stop a filing plan | Yes |
| `import_run`, `import_cancel` | Run or stop an Import, with the naming pattern, folders and verified copies of [chapter 2](help:02-import) | Yes |

Lists come in pages of at most 200 photos, and say how many more there are.

## Using an agent inside the Assistant panel

Instead of an API key, the Assistant panel can send your messages to an agent on your Mac that speaks the Agent Client Protocol. In **Settings**, then **Outside agents**, type the command that starts it under **Outside agent for the Assistant**. Leave it empty to use the provider and key from [chapter 6](help:06-assistant).

The panel, the transcript and **Stop** work as before. The agent uses Cullinator's tools above, so changes still need the switch, and it gets no access to your files or Terminal through Cullinator. If it asks permission for anything other than Cullinator's tools, Cullinator says no and shows a **Declined** step. Press **New chat** to start the agent over.

## If it does not work

- **The agent says changing is switched off.** Turn on **Let outside agents change things**.
- **The agent cannot see my folder.** Open the Cullinator app first, or give `mcp` the folder.
- **The outside agent in the panel does not answer.** Run its command in the Terminal to check that it starts. An agent that stops mid-turn is started again at your next message.
