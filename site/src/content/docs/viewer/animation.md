---
title: "Animation"
description: "The timeline, keys, cuts, formulas and the assembly animation."
sidebar:
  order: 4
---

## Timeline

The **Timeline** tab animates the scene over time: play, pause, rewind, loop, length and frames per second. A **work zone** limits what plays and loops.

- **Keys** hold a value at a time, with an easing; add one on the selection with *Key the selection*.
- **Cuts** switch from one shooting camera to another. *Look through the camera of the cuts while playing* follows them.
- A parameter can be driven by a **formula**: an expression of the time `t` and of other parameters, for instance `35 + 10 * sin(t)`. The help lists the functions (`sin`, `cos`, `abs`, `min`, `max`, `clamp`, `lerp`, `smoothstep`, `noise`, `get("path")`, `if(…)`).

## Assembly

The **Assembly** tab sets how the parts come together or fly apart:

| Setting | Does |
|---|---|
| **progress** | how far the model is built (0 apart, 1 assembled) |
| **How parts are pushed apart** | by sub-model, or radially |
| **Where parts start** | exploded, **sky** (a loose cloud above the model), or around |
| **Order of arrival** | by steps, by height (bottom first), or outside first |
| **start distance**, **stagger**, **spin** | how far they start, how much their arrivals overlap, how much they turn |

*Assemble* and *Disassemble* play it, and *duration* sets its length. Every setting can be keyed in the timeline.

## Compositions

A **composition** shows several cameras in one frame: layers with a mask (frame, four corners, ellipse), opacity, border and transitions, and presets (stacked, stripes, grid).

## Exchanging parts

An animation, the cameras or the setting can be exported and imported separately (**Import elements**): the dialog says what will be merged, replaced or lost.
