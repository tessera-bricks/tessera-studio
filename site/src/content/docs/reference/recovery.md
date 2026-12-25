---
title: "Recovering unsaved work"
description: "The copy kept while you edit, and how to take it back after a crash."
sidebar:
  order: 2.6
---

:::note
This page was written from the application's code. Check a control in the application if it matters to you.
:::

While you edit a model or a part, Tessera keeps a **recovery copy** of the unsaved work. It is the only copy of that work until you save, so it is not a cache: saving or discarding removes it.

## How it works

- The copy is written **3 seconds** after your last change, whole or not at all: a crash while writing leaves the earlier copy intact.
- There is one per document, in the `recovery/` folder of the settings folder. A new model that was never saved has one too (named *untitled*).
- Saving the document, or saving it under another name, removes the copy.
- It exists on the desktop only: a browser keeps none.

## After a crash

Next time you open the document, a banner says *Unsaved work on … was found*, with its age (for example *12 min ago*). You are looking at the saved version. Choose:

| Button | Effect |
|---|---|
| **Look at the draft** | A read-only preview, with the saved file on one side and the draft on the other, sharing the camera. It lists the differences: lines added, changed, removed (parts moved, added or removed in a model). Nothing changes until you choose |
| **Recover** | Takes the draft. It is then unsaved work: save to keep it |
| **Ignore** or **Discard the draft** | Deletes the draft |

The start screen marks the files that have a draft in the **Recent** list, and the file's menu there lets you deal with it without opening it.

Compare it with your file from **File > Compare** too: see [Save, export and compare](/tessera-studio/reference/save-export-compare/).
