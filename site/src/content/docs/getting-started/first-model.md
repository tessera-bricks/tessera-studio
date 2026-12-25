---
title: "First model"
description: "Open a model, change mode, save."
sidebar:
  order: 4
---

## Open a model

- **From the Finder** (macOS): double-click a `.tsra`, `.mpd` or `.ldr` file.
- **From the start screen** or the top bar: **Open…**.
- **From a terminal**: `tessera-studio studio car.mpd --mode viewer` (see the [command line](/tessera-studio/reference/command-line/)).

The start screen offers **New empty model**, **Open…**, **New part** and the **Recent** files. A `.dat` file is a part: it opens the [part editor](/tessera-studio/part-editor/drawing/) directly.

The first time, the [LDraw library](/tessera-studio/getting-started/ldraw-library/) is needed: a window offers to download it.

## Change mode

One window, four modes, chosen in the top bar:

| Mode | For |
|---|---|
| **Viewer** | looking at the model: setting, lights, cameras, timeline, assembly animation |
| **Edit** | building the model |
| **Instructions** | laying out the building instructions |
| **Part** | editing a `.dat` part (opened by a `.dat` file) |

The shortcuts of each mode are in the [reference](/tessera-studio/reference/shortcuts/).

## Save

- **Ctrl / Cmd + S** saves the model, or the scene in the Viewer, or the open `.tsra` archive (**Save** in the top bar).
- A file is written next to its destination, then renamed over the old one: a save that fails leaves the previous version untouched (see [files](/tessera-studio/reference/files/)).
- If the Studio is closed with unsaved changes, it can offer to recover them at the next start.
