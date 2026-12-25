---
title: "Placing parts"
description: "Select, move and snap, duplicate and undo in the model editor."
sidebar:
  order: 1
---

In **Edit** mode a model is built part by part: select, move, duplicate. All the gestures below are also in the [keyboard shortcuts](/tessera-studio/reference/shortcuts/#edit-a-model).

## Select

- **Click** a part: it becomes the selection.
- **Cmd / Ctrl + click**: adds the part to the selection, or removes it.
- **H** hides the selection, **Shift + H** hides everything else, **Alt + H** shows everything: handy to reach a buried part.
- **F** frames the selection; **Shift + F** frames the whole model.

The **Model tree** lists the sub-models and parts, with a search box (name or reference), an eye to hide or show, **Isolate**, and **Show all**.

## Move and snap

Dragging a part moves the whole selection. It **snaps to the studs** of the neighbouring parts and falls back onto its support, so there is no need to place it to the pixel.

- **Arrows**: move the selection over the ground.
- **Page up / Page down** (or **Alt + up / down**): go up or down by one plate.
- **R**: rotate the selection.

Dragging in empty space orbits the view; the right or middle button pans it. With **Prevent overlaps** on, a part dropped on another is moved out of the way, and the panel says where.

## Duplicate and undo

- **Alt + drag** a part: moves a *copy*.
- **Ctrl + D** duplicates, **Ctrl + C / X / V** copy, cut and paste.
- **Delete** removes the selection.
- **Ctrl + Z** undoes, **Ctrl + Shift + Z** redoes, **Ctrl + S** saves.

On macOS, **Cmd** replaces **Ctrl**.
