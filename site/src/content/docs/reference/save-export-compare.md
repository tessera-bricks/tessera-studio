---
title: "Save, export and compare"
description: "What Save does in each mode, the archive parts, the exports, and comparing a file with another or with the official library."
sidebar:
  order: 0.5
---

:::note
This page was written from the application's code. The menu entries are listed on the [Menus](/tessera-studio/reference/menus/) page.
:::

## Save

What **Save** (Cmd+S) writes depends on the mode and on where the document came from.

| Mode | Save writes |
|---|---|
| **Viewer** | Into the `.tsra` archive the composition came from; with none, into the scene file it was opened from or last saved to; with neither, it asks as **Save as** does |
| **Model editor** | The model (`.ldr`, `.mpd`, `.dat`), and into its `.tsra` archive when it was opened from one. The parts list kept beside the model is saved with it |
| **Instructions** | The settings of the instructions, beside the model (`<name>.notice.json`), and into the archive when there is one |

The files are written next to their destination, then renamed over the old one: a save that fails leaves the previous version untouched.

### In the browser

The web Studio has no file to write over, so **Save** offers a download. It is the whole document as a `.tsra` archive: the model as it is now, and what the mode works on (the composition in the Viewer, the notice in the Instructions). If you opened an archive, its other parts stay in what you download. The scene alone is still available as **Save the scene** (a `scene.json`).

## Save as: the parts of an archive

**Save as…** writes a `.tsra` archive and lets you choose what it holds:

| Part | Content |
|---|---|
| **The model** | The `.mpd` file. Without it, the archive opens on a model that is already there |
| **The staging** | Sky, ground, lights and the pictures of the backgrounds |
| **The shooting cameras** | The cameras and the output size |
| **The animation** | Keys, cuts and the assembly |
| **The instructions' settings** | What the Instructions mode saved |

A part that is not available is greyed with the reason (for example, the model is not a file on disk). Writing over an archive that holds a part you left out loses it: the application lists those parts before it writes.

## Properties

**File > Properties…** is the identity of the composition, saved in the archive's manifest: the author of the composition, a description, the licence, keywords and a link. **Animation author** is credited in the videos. It also lists what the document holds (model, cameras, animation with its length and its number of tracks, the setting). The model's own author is in its header (Model editor, **File**).

## Export

The **File > Export** submenu is in the Viewer and on the desktop.

| Entry | Writes |
|---|---|
| **Pictures and video…** | PNG pictures of the shooting cameras, or the animation as a video (MP4, with FFmpeg installed) |
| **Animation** | `animation.json` |
| **Cameras** | `cameras.json` |
| **Staging** | `stage.json` |
| **LDraw model (for submission)** | The model as `.mpd` or `.ldr` (an `.ldr` holds only one section: a model with several is exported as `.mpd`) |

**Import elements…** (Viewer) reads those same files back, from another composition. The notice has its own export, **Export the instructions…** (Cmd+E), described in [Export](/tessera-studio/instructions/export/).

## Compare

**File > Compare** reviews the open file against another. It opens a review screen with the reference and the proposal.

- **With a file…**: you choose the file to compare with.
- **With the official library**: for a part, compares it with the part of the same name in the LDraw library. For a model this is not available yet, and the application says so.

You compare two parts (`.dat`) or two models, not one of each. In the review:

| Control | Effect |
|---|---|
| **Side by side** | The two views next to each other (left and right, or top and bottom) |
| **Fade** | One view fades into the other |
| **Wipe** | A dividing line you drag across |
| **Blink** | The two alternate |
| **Colour the differences** | Parts or faces that differ are coloured |
| **Differences** | The list: added, removed, moved, turned, recoloured. **Previous** and **Next** go from one to the next and frame it |
| **Header** | The header lines that differ (description, BFC, category, history), with the old value |

A model that slid as a whole is reported once, with the distance, instead of listing every part.

### Compare with the draft

Separately, the Model editor keeps a **draft** of what you did not save. When the program was closed unexpectedly, it can show **Compare with the draft**: the saved model on the left, the draft on the right. Nothing changes until you choose **Keep the current one** or **Take the draft**; Escape goes back to the model.
