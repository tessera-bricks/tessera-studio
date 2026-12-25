---
title: "Export"
description: "Export the instructions as PDF or PNG."
sidebar:
  order: 4
---

**Export…** in the Instructions mode writes the pages as a **PDF** or as **PNG** images.

| Setting | Choices |
|---|---|
| **Pages** | *All pages*, *The page on screen*, *The selection* (Ctrl / Cmd + click on the pages of the strip picks them, Shift + click picks a run), or a *Range* |
| **Landscape** | pages in landscape |
| **Languages** | one run for several languages (the count shows *N pages × M languages*) |

Pages are drawn first, then exported; a progress message says so. The files are written where you choose (the `tessera-shots/` folder by default).

## From a terminal

```sh
tessera-studio notice car.mpd car.pdf --per-page 4 --landscape
tessera-studio notice car.mpd pages/ --size 620x877
```

`--notice FILE` reads the settings of a `.notice.json`; the other options are in the [command line](/tessera-studio/reference/command-line/).
