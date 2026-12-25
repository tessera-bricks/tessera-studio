---
title: "Command line"
description: "The desktop commands: open a window, make pictures, instructions, exports, checks."
sidebar:
  order: 3
---

The desktop application is also driven from a terminal. `tessera-studio --help` lists everything; started without a command, the Studio opens on an empty model editor.

For a version built from the sources:

```sh
cargo run --release -p tessera-studio -- <command> …
```

## Open a window

| Command | Effect |
|---|---|
| `studio [model \| part.dat]` | The unified window. `--mode viewer\|edit\|notice` (default `viewer`), `--stage PRESET\|FILE`, `--scene FILE`, `--split` |
| `view <model>` | Like `studio --mode viewer` |
| `edit [model]` | The model editor |
| `part [part.dat]` | The part editor |
| `gallery <model\|folder>… [--cols N]` | A grid of models |
| `setup` | The LDraw library window |

A `.tsra` archive opens its model and applies its setting, cameras and animation.

## Without a window

| Command | Effect |
|---|---|
| `shot <model> <out.png> [--size WxH] [--yaw DEG] [--pitch DEG] [--step N]` | Makes a picture |
| `notice <model> <out.pdf\|folder> [--per-page N] [--size WxH] [--landscape] [--fade F] [--notice FILE]` | Makes the building instructions |
| `archive <model> <out.tsra> [--scene FILE] [--parts a,b,c] [--name TEXT] [--thumbnail FILE.png]` | Creates an archive |
| `export <model> <out.glb\|out.obj>` | 3D export |
| `bom <model> [out.csv]` | Parts list |
| `check <model> [out] [--format json\|csv\|text] [--rebrickable FOLDER] [--fail-on error\|warning\|never]` | Quality check; exit code 1 if a problem of that level is found |
| `thumbnail <model\|folder>… [--force]` | The Finder preview pictures |

## Common options

| Option | Effect |
|---|---|
| `--ldraw FOLDER` | The LDraw library to use |
| `--lang fr\|en` | The language (else `TESSERA_LANG`, else the system's) |
| `--perf` | Shows the performance measures (F3 shows or hides them) |
| `--mcp`, `--mcp-http` | Driving by an assistant: see [MCP](/tessera-studio/reference/mcp/) |

## Troubleshooting

`tessera-tools` is a second program that works even if the Studio does not start:

```sh
cargo run --release -p tessera-studio --bin tessera-tools -- doctor
```

Its commands: `setup`, `doctor [--deep] [--offline]`, `bench <model>`, `ldraw status | install | update`.
