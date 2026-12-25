---
title: "Export pictures and video"
description: "Render the shooting cameras as pictures, an image sequence or an MP4 video, and export the model in 3D."
sidebar:
  order: 6
---

:::note
This page was written from the application's code. Check a control in the application if it matters to you.
:::

**File > Export > Pictures and video…** (Viewer, desktop) renders your shooting cameras and compositions.

## Source and format

| Setting | Choices |
|---|---|
| **Source** | One camera or composition, or **Each camera** / **Each composition** (one file each) |
| **Format** | **Image** (PNG), **Video** (MP4) or **Image sequence** (one PNG per frame) |
| **Frames per second** | For video and sequences |
| **Duration and frames** | **Whole sequence**, or the **Work zone** of the [timeline](/tessera-studio/viewer/animation/) |
| **Quality** | **Light**, **Normal** or **High**, with the approximate size in MB. Pictures are always drawn in full quality, whatever the performance setting |

A preview of the frame is shown and refreshed on click. With no shooting camera, the dialog asks you to **add one first**.

The size of the picture is the output size of the camera: see [Shooting cameras](/tessera-studio/viewer/cameras/).

## File information

The title, the model author and the licence come from the model's header. **Editor** (your name, kept in `animation.json`) and **Decorator** (optional, kept in `scene.json`) are credited too. In an MP4, the tags are `author` and `composer`, and a *Made with Tessera* note is added as the comment.

## Video needs ffmpeg

MP4 needs the free `ffmpeg` program, found automatically or set in the [Settings](/tessera-studio/reference/preferences/). Without it, images and sequences still work. When a video is done, **Open** plays it and **Show in folder** reveals it.

## 3D export: glTF and OBJ

The model itself can be written for other programs from the command line:

```
tessera-studio export <model> <out.glb|out.obj>
```

The extension chooses the format: glTF binary (`.glb`), or Wavefront OBJ with its `.mtl` next to it. Edge lines and texture images are not exported. See [Command line](/tessera-studio/reference/command-line/).
