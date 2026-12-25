---
title: "Studio in the browser"
description: "Open Tessera in a web page: address parameters, browsers, differences with the desktop application."
sidebar:
  order: 5
---

The full Studio also exists as a web page (`studio.html`), with the three modes (Viewer, Edit, Instructions) and the part editor. It needs a recent browser with WebGPU (Chrome); Safari uses WebGL2, and `backend=gl` tries it elsewhere.

The viewer alone, with no interface, is the `<tessera-viewer>` element of the [Tessera Engine](/tessera-engine/), driven by a JavaScript API.

The online demo is switched off for now, until the LDraw library has a home that can serve it (see the notes of the project). To try the web Studio, build it yourself: `make web && make serve-web`.

## Address parameters

| Parameter | Effect |
|---|---|
| `model=/path/model.mpd` | The model to open (default: an empty model to edit; "Open…" picks a local file) |
| `part=/path/part.dat` | The part editor on this part (`?part=` alone: a new part); a part only has this editor |
| `mode=viewer\|edit\|notice` | The starting mode (default `viewer`, or `edit` with no model) |
| `scene=/path/x.scene.json` | A scene saved by the Studio |
| `stage=showroom` | Start in a setting |
| `ldraw=/ldraw` | The address the library is served from |
| `index=./ldraw-parts.txt` | The list behind the search box (`./ldraw-index.txt` for a part) |
| `embed=1` | Hide the page header (the page is shown inside another one, as in the documentation demo) |
| `lang=fr\|en` | The interface language (default: the last choice of the EN / FR selector at the top of the page, else `en`) |
| `backend=gl\|webgpu` | WebGL2 or WebGPU (default WebGPU, except under WebKit — Safari, iPhone — which gets WebGL2) |

Example: `studio.html?model=/models/m.mpd&mode=notice`.

## Differences with the desktop application

- No file system: a local file is opened through the browser's dialog.
- No MCP server, no folder dialogs.
- The instruction settings are not saved.
