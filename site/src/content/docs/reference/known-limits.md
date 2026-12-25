---
title: "Beta: known limits"
description: "What the beta does not do yet, and how to report a problem."
sidebar:
  order: 8
---

Tessera Studio is in **beta**. It is meant to be tried and to receive your feedback: some parts are rough, and a few things are not there yet. This page lists what to expect.

## Opening the application the first time (macOS)

The disk image is signed ad hoc, not with an Apple developer certificate, so macOS asks for confirmation on the first launch:

1. Drag **Tessera Studio** into *Applications* and double-click it. macOS says it cannot verify the developer.
2. Open **System Settings ▸ Privacy & Security**, scroll to the message about Tessera Studio and choose **Open Anyway**.
3. Confirm. It opens normally from then on.

Windows may show a *SmartScreen* warning (**More info ▸ Run anyway**) and Linux needs the file to be executable (`chmod +x`): neither build is signed.

## Platforms

- **macOS (Apple silicon)** is the platform the beta is tested on.
- The **Windows** and **Linux** builds are published but have had little testing: expect rough edges, and tell us.
- The **web Studio** is not part of the beta.

## Files

- **BrickLink Studio files (`.io`) cannot be opened yet.** Export an LDraw model (`.mpd` or `.ldr`) from that application instead.
- A new version is **detected** (a message in the start screen) but **not installed for you**: download it again.

## Features marked as experimental

These work but have seen less use, and some details may still change:

- the mesh tools of the part editor (extrude, merge, split a quad along its diagonal, edge extrusion), guides, rulers and magnets, and the origin tool;
- comparing two models (**File ▸ Compare**);
- the sandbox tutorials;
- the MCP server that lets an AI assistant drive the Viewer, the model editor and the Instructions mode;
- the rendering styles (colour, clay, BFC, facets).

## Things you may notice

- Opening a large model can freeze the window for a moment while it loads.
- Several pieces of the interface are still being reworked: the Parts panel of the Viewer, some settings windows and the page settings of the Instructions mode.
- Parts that bend (hoses, cables, strings, springs) are not supported: LDraw has no such part.

## Report a problem

Use **Help ▸ Report a problem…** (⌥⌘B on a Mac). It opens a pre-filled ticket on GitHub and saves an archive (version, system, log) you can attach. Add the model if you can, and a screenshot of what you saw. After a crash, the next launch offers to report it.

Before reporting, the [FAQ](/tessera-studio/reference/faq/) and [Recovery](/tessera-studio/reference/recovery/) pages answer the usual questions.
