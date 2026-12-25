---
title: "Quality check"
description: "Collisions, the report of the check command, and preparing a model for submission."
sidebar:
  order: 4
---

## While building

With **Prevent overlaps** on, the editor looks for collisions across the whole model when you drop a part, and moves it by a few LDU to clear it. If it cannot free the part in a few moves, it tells you to move it by hand.

## The report

`tessera-studio check <model>` examines a model and reports its problems as text, CSV or JSON, with an exit code that fails a script:

```sh
tessera-studio check car.mpd report.json --format json --fail-on warning
```

- `--rebrickable FOLDER` adds the checks against a Rebrickable export: the part and colour pairs that really exist.
- `--fail-on error|warning|never` chooses which level makes the command fail.

`make report MODEL=car.mpd` (from the repository) writes an HTML report with pictures.

## Prepare for submission

**Prepare for submission…** in the model editor builds a folder beside the saved file, to read over before a submission to the LDraw Parts Tracker. Tessera submits nothing. For a part, the [checks of the part editor](/tessera-studio/part-editor/checks/) apply.

## Compare two files

The **Compare** tool shows two parts or two models side by side, with a wipe or a left/right split, and lists the differences (header, BFC, history, triangles, conditional edges) one by one with **Next**.
