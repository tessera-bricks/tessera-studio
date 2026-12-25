---
title: "Settings and preferences"
description: "The Settings window: LDraw library, language, video, Rebrickable data, recent files."
sidebar:
  order: 2.5
---

:::note
This page was written from the application's code. Check a control in the application if it matters to you.
:::

**Edit > Settings…** (Cmd+, or Ctrl+,) opens the preferences window. It is on the desktop application; in a browser there is no such window (the few choices that matter there, such as the direction of the camera rotation, sit in the [view chip](/tessera-studio/viewer/view-chip/)).

The preferences are kept in one file in the application's settings folder (see [Files and folders](/tessera-studio/reference/files/)).

## LDraw library

| Control | What it does |
|---|---|
| **Folder** | The library in use. It reads *Valid, release …* when `LDConfig.ldr`, `parts/` and `p/` are found, *Folder missing or not valid* otherwise. **Change…** picks another |
| **Update** | Shown when a newer release exists. A small update downloads only the changed files; when the installed release is too old or unknown, it downloads the complete library (about 147 MB) |
| **Check for updates at start-up** | Looks once when the application starts |
| **Reinstall the complete version** | Downloads `complete.zip` into Tessera's own folder and replaces its copy |

The library is not shipped with Tessera (it is licensed CC BY 2.0, © LDraw.org and its contributors): see [The LDraw library](/tessera-studio/getting-started/ldraw-library/).

## Language

**Language** picks English or French. The application starts in the language of the system when you have not chosen.

## Video (ffmpeg)

MP4 export needs the free `ffmpeg` program. Tessera looks for it by itself (*Detected automatically*); **Choose…** gives a path by hand, **Detect** looks again and **Automatic** forgets your choice. Without it, PNG pictures still work: see [Export pictures and video](/tessera-studio/viewer/export-video/).

## Rebrickable data

Three free CSV files from Rebrickable (about 4 MB), downloaded by Tessera or taken from a folder you choose, refreshed once a day at most. They unlock:

- the **Official** tab of the Colour panel (the colours really made for a part, and the *Fix official colours* button);
- the orange warning in the model tree;
- the *Unofficial colour* check of the [quality check](/tessera-studio/model-editor/quality-check/).

Off until downloaded. **Pool the colours of mould variants** lets a part (32123a) take the colours of its mould variants (32123b). The data is © Rebrickable, used under their terms, and never used to train an AI.

## Recent files

**Recent files** shows how many are kept (up to 200), and **Clear the list** empties them. The list itself is on the start screen and in **File > Open recent**.

## Kept elsewhere

The camera rotation direction, the clay colour, the quality level, the [MCP](/tessera-studio/reference/mcp/) port and folders, and the progress in the tutorials are kept in the same file, but are changed where they are used.
