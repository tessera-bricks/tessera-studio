---
title: "Menus"
description: "The five menus of the menu bar, what each entry does and where it applies."
sidebar:
  order: 0
---

The menu bar has the same five menus in every mode: **File**, **Edit**, **View**, **Tools** and **Help**. An entry the mode on screen has no use for is left out; one that cannot be used right now is greyed. On the start screen, before a document is open, only what opens one, the settings and the help are active.

:::note
This page was written from the application's code. Check an entry in the application if it matters to you; the keyboard shortcuts are Cmd on a Mac and Ctrl elsewhere.
:::

## File

| Entry | Shortcut | Modes | What it does |
|---|---|---|---|
| **Open…** | Cmd+O | all | Opens a model (`.ldr`, `.mpd`, `.dat`) or a `.tsra` archive |
| **New part** | | all | The part editor on an empty part (desktop only) |
| **Open recent** | | all | The models opened last (desktop only) |
| **Close** | Cmd+W | all | Leaves the document and goes back to the start screen (desktop only) |
| **Save** | Cmd+S | all | See [Save, export and compare](/tessera-studio/reference/save-export-compare/) |
| **Save as…** | Shift+Cmd+S | all | Same page: the parts of an archive to include |
| **Properties…** | | all | The author, description, licence and keywords of the composition, saved in the archive |
| **Open a scene…** | | Viewer | Reads a scene file (setting, cameras, animation) |
| **Import elements…** | | Viewer | Takes an animation, cameras or a setting from another file |
| **Import a part list (stock)…** | | Model editor | The parts to build with, from a CSV |
| **Export** | | Viewer | Pictures and video, animation, cameras, setting, LDraw model (desktop only) |
| **Compare** | | Model editor, Viewer | With a file, or with the official library |
| **Export the instructions…** | Cmd+E | Instructions | The PDF and the pictures of the instructions |

## Edit

| Entry | Shortcut | Modes | What it does |
|---|---|---|---|
| **Undo, Redo** | Cmd+Z, Shift+Cmd+Z | Model editor | Steps back and forward in the history |
| **Rotate** | R | Model editor | Turns the selection |
| **Duplicate** | Cmd+D | Model editor | Copies the selection |
| **Delete** | Del | Model editor | Removes the selection |
| **Placement** | | Model editor | Recentre the model on 0/0/0, straighten at the origin, drop to the floor, set the group origin here, clean up coordinates |
| **Take reference** | K | Model editor | Takes the part under the cursor as the reference for the next ones |
| **Settings…** | Cmd+, | all | The window of the preferences: LDraw library, language, folders |

## View

| Entry | Shortcut | Modes | What it does |
|---|---|---|---|
| **Frame** | F | all | Frames the model in the view |
| **Gizmos** | G | Viewer | Shows or hides the handles of lights, cameras and points |
| **Axes** | | Model editor | Shows or hides the axes |
| **Panels** | | Viewer, Model editor, Part editor | Opens or closes a docked panel |
| **Layout** | | all | The default layout, set the current one as the default, and named profiles to save, apply and delete |
| **Performance…** | | all | The window of the frame rate and the memory |

## Tools

In the Viewer the menu opens the **Shooting cameras** and **Timeline** panels. In the part editor it holds the tools of the part: the primitive generator, the edge generator, the repair tools (rectifier, unrectifier, merge, unificator, T-junctions, make faces agree), the origin, the cuts (split quads, split edges), the shapes (extrude, shell, round, symmetrize), the read-only mode and the debugger. They are described in [the part editor](/tessera-studio/part-editor/drawing/).

## Help

| Entry | Shortcut | What it does |
|---|---|---|
| **Tutorial…** | | The guided tutorials, with a model to build |
| **Keyboard shortcuts** | | The list for the mode on screen |
| **MCP server…** | | Lets an assistant drive the Studio: see [Driving by MCP](/tessera-studio/reference/mcp/) |
| **Logs…** | | The last messages of the program |
| **Report a problem…** | Alt+Cmd+B | Prepares a report with the recent actions, to send |
| **About Tessera** | | The version, the licences and the credits |
