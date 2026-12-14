# 8. Keyboard shortcuts

Every command in Cullinator is a named action, and every key is a setting you can change. Nothing in the app is tied to a fixed key.

In the tables, **Cmd** is the Command key. Keys shown with no modifier are plain letters, digits or symbols. Keys do nothing while you are typing in a text box (except **Esc**), and they are ignored while a dialog is open.

## General

| Key | Action |
|---|---|
| **Cmd+O** | Open a folder |
| **?** | Open Help (this manual, inside the app). **Esc** closes it. The **Help** button at the bottom of the left rail does the same. |
| **Cmd+R** | Refresh the folder (look for new or removed photos; Cull only) |
| **Cmd+J** | Show or hide the Assistant |
| **P** | Show or hide the right panel |
| **B** | Show or hide the Library (Cull) |
| **Esc** | Close the topmost thing: Help, a tour pop-up, an open menu or the floating Library (see [Esc](#esc)) |
| **Cmd+1** | Go to 1 Import |
| **Cmd+2** | Go to 2 Cull |
| **Cmd+3** | Go to 3 Organize |
| **Cmd+,** | Go to Settings (it has no number) |

If you enable plugins that add stages to the left rail, they come after Cull and Organize unless the plugin sets its own order.

In any menu, **Up** and **Down** move through the choices and **Enter** or **Space** picks one.

## Move around (Cull)

| Key | Action |
|---|---|
| **Right arrow** | Next photo |
| **Left arrow** | Previous photo |
| **Down arrow** | Down one row (grid) |
| **Up arrow** | Up one row (grid) |
| **Page Down** | Down one page (grid) |
| **Page Up** | Up one page (grid) |
| **Home** | First photo |
| **End** | Last photo |

## View

| Key | Action | Where |
|---|---|---|
| **Enter** or **Space** | Open the photo, or go back to the grid (a focused button or menu item is pressed instead) | Grid, Single, Compare, Superimpose |
| **G** | Go to the grid | Single, Compare, Superimpose |
| **Esc** | Step back: to the grid (in Darkroom flow, Compare and Superimpose step back to Single first) | Single, Compare, Superimpose |
| **C** | Compare side by side (press again to leave) | Anywhere in Cull |
| **O** | Superimpose two photos (press again to leave) | Anywhere in Cull |
| **X** | Flip between the superimposed photos | Superimpose |
| **F** | Switch which photo is highlighted | Compare, Superimpose |
| **=** or **+** | Zoom in | Single, Compare, Superimpose |
| **-** | Zoom out | Single, Compare, Superimpose |
| **Z** | Zoom to 100%, or back to fit | Single, Compare, Superimpose |
| **L** | Play a Live Photo's motion (again to stop) | Single, Compare |

## Mark and score

| Key | Action |
|---|---|
| **A** | Mark Keep |
| **D** | Mark Dump |
| **S** | Mark Skip |
| **U** | Clear the mark |
| **H** | Hide or unhide the photo |
| **1** to **5** | Score 1 to 5 |
| **0** | Clear the score |
| **Shift+Enter** | Keep the highlighted photo and dump the others (Compare, Superimpose) |

Pressing a mark key on a photo that already has that mark clears it.

## Select and filter

| Key | Action |
|---|---|
| **Cmd+A** | Select all shown photos (grid) |
| **Shift+E** | Show all marks (clear the mark filter) |
| **Shift+U** | Show or hide Unmarked |
| **Shift+A** | Show or hide Keepers |
| **Shift+D** | Show or hide Dumped |
| **Shift+S** | Show or hide Skipped |
| **Shift+H** | Show or leave out hidden photos |

## Quick edits

| Key | Action | Where |
|---|---|---|
| **[** | Rotate left | Grid and viewer |
| **]** | Rotate right | Grid and viewer |
| **R** | Crop and straighten | Single |
| **Enter** | Apply the crop | Crop mode |
| **Esc** | Leave crop mode without changes | Crop mode |
| **Shift+Backspace** | Reset edits | Grid and viewer |
| **Shift+Cmd+C** | Copy edit (without the crop) | Grid and viewer |
| **Shift+Cmd+V** | Paste edit onto the selection | Grid and viewer |
| **Cmd+Z** | Undo edit | Grid and viewer |
| **Shift+Cmd+Z** | Redo edit | Grid and viewer |

## Mouse and trackpad

| Gesture | Action |
|---|---|
| Click a tile | Move the cursor there |
| Cmd+click or Ctrl+click a tile | Add or remove it from the selection |
| Shift+click a tile | Select a range |
| Double-click a tile | Open it in Single view |
| Scroll over a photo | Zoom |
| Drag a zoomed photo | Pan |
| Double-click a photo | Toggle Fit and 100% |
| Click a pane in Compare | Make it the highlighted one |

## Changing a key

1. Open **Settings → Keyboard**.
2. Use **Search actions** to find the action (you can search by name or by key).
3. Click the key shown for it, then press the new key. **Esc** cancels. Click **Add…** to give an action a second key. Each action can have several keys.
4. **Clear** removes all keys from the action. **Reset** (per action) and **Reset all** go back to the defaults.

If a key is used by two actions that could be active at the same time, a note says "Also used by: …". Fix it by changing one of them. Changes are saved at once in your settings file.

## Esc

**Esc** closes the topmost thing first: Help, a tour pop-up, an open menu, then the floating Library; after that it steps back in Cull. In **Grid flow** it always returns to the grid. In **Darkroom flow** it goes from Compare or Superimpose to Single, and from Single to the grid. The flows are described in [chapter 3](03-culling.md); choose one in **Settings → Culling**.

Plugins can add their own actions and automations; they appear in the same list.
