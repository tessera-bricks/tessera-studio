---
title: "Pages and steps"
description: "Lay out building instructions: pages, steps, chapters."
sidebar:
  order: 1
---

The **Instructions** mode turns a model into building instructions: pages of steps, with the parts needed at each step. It shows the number of pages and steps (*N pages · M steps*) and a strip of pages.

## Pages and steps

The **Pages and steps** panel sets how many steps go on a page and how a page is laid out (a grid layout). A chapter groups the steps of a sub-model; each chapter can end with a page that shows where the sub-model goes on its parent.

Settings apply to **This step**, to a **Chapter**, or to the whole document:

- **Step rendering**: *Yellow outline on the new parts*, *Fade what exists* (how much the earlier parts are faded), *Fit each step to the page*;
- **3D view** of a step: *Copy the previous step's view* keeps the camera, otherwise each step is framed on its own;
- edges, conditional lines and the model's style (colour, clay or ghost).

A page can be split into two (automatic, top and bottom, or side by side) when a step does not fit.

## Moving around

**←** and **→**, or **Page up** and **Page down**, change step; **Ctrl + wheel** or a pinch zooms the page; **Fit** fits it to the window; full screen is left with **Esc**.

## Saving

The settings of the instructions are saved in `<model>.notice.json`, next to the model, or in the `.tsra` archive (see [files](/tessera-studio/reference/files/)). In the browser they are not saved.
