---
title: "FAQ and troubleshooting"
description: "The usual problems and their fixes."
sidebar:
  order: 7
---

## The model is blank or the parts are missing

The LDraw library is not found or is out of date. Open **Edit > Settings…**: the *LDraw library* block says whether the folder is valid, and offers to update or reinstall it. See [The LDraw library](/tessera-studio/getting-started/ldraw-library/). A part that is too recent for your release also shows as missing: update the library.

## The window stays black on the web

The web Studio needs WebGPU. Where the browser has none (an older Safari, for example), add `?backend=gl` to the address to use the WebGL fallback. See [Web Studio](/tessera-studio/reference/web-studio/).

## The online demo is not available

It is switched off for now. Build it yourself: `make web && make serve-web`, or use the desktop application.

## The MP4 export is greyed or fails

MP4 needs `ffmpeg`. Check the *Video (ffmpeg)* block of the [Settings](/tessera-studio/reference/preferences/); images and image sequences work without it.

## The keyboard shortcuts do nothing in the browser

On a Mac they use <kbd>Cmd</kbd> (<kbd>Ctrl</kbd> elsewhere). Click the 3D view or the panel first so the page has the focus. The full list is under **Help > Keyboard shortcuts**.

## Save does not write over my file in the browser

A browser cannot write over a file: **Save** downloads the document as a `.tsra` archive. See [Save, export and compare](/tessera-studio/reference/save-export-compare/).

## I closed the program without saving

On the desktop, a recovery copy waits for you. See [Recovering unsaved work](/tessera-studio/reference/recovery/).

## A colour is flagged as unofficial

The Rebrickable data says the part was never made in that colour. Download it in the [Settings](/tessera-studio/reference/preferences/) and use the **Official** tab of the Colour panel.

## The author of the model is missing in the instructions

It comes from the model's header (the `Author:` line). Add it in the model editor, **File**.

## Report a problem

**Help > Report a problem…** (Alt+Cmd+B) prepares a report with the recent actions and the logs, which you can read before sending. **Help > Logs…** shows the last messages of the program.
