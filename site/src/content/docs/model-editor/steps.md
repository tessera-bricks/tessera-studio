---
title: "Build steps"
description: "Organise the model into sub-models and steps."
sidebar:
  order: 3
---

A model is a main model and sub-models, and its parts are given in **steps**: the order in which they are added. The steps drive the Viewer (previous and next step), the assembly animation and the [instructions](/tessera-studio/instructions/pages/).

## Model tree

The **Model tree** shows the sub-models (*No sub-models* for a flat model) with their part counts. **Other files (this level)** in the breadcrumb leads to the other models of the same file.

## Build steps

The **Build steps** tab lists the steps of the open (sub-)model with their parts. In the Viewer, **←** and **→** go to the previous and next step, **Home** to the first, **End** to the whole model.

An assistant can set the steps through the `edit_step` tool of the [MCP server](/tessera-studio/reference/mcp/).

## Assembly animation

Steps also give the order in which parts arrive in the **Assembly** animation of the Viewer (see [Animation](/tessera-studio/viewer/animation/)).
