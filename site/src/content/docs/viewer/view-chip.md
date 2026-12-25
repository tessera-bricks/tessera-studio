---
title: "The view chip: angles, montage, thumbnail, stereo"
description: "The chip at the top left of the 3D view: free view, angles, shooting cameras, Montage, the file thumbnail, stereo 3D, and the placement aids of the model editor."
sidebar:
  order: 1.5
---

:::note
This page was written from the application's code. Check a control in the application if it matters to you.
:::

The **chip** at the top left of the 3D view says what you are looking through: *Free view*, an angle, a shooting camera, *Montage*. Click it to open a menu; the **padlock** beside it freezes the view.

## Free view, angles and reframing

At the top of the menu, three buttons: **Free** (back to the application's own camera, whichever camera you were looking through), **Montage** (see below, the Viewer only) and **Reframe** (<kbd>F</kbd>), which frames the whole model.

Below, **Angles**: *3/4*, *Front*, *Back*, *Right*, *Left*, *Top* and *Bottom*. The chip shows the angle you are on until you move the view.

## Shooting cameras

The **Shooting cameras** list (the Viewer) has one row per camera, with <kbd>Alt</kbd>+<kbd>1</kbd> to <kbd>9</kbd> for the first nine. Clicking a row looks through that camera; clicking the one you are in goes back to the free view. The gear opens that camera's settings in the [Cameras panel](/tessera-studio/viewer/cameras/), **Manage…** opens the panel, and **From this view** makes a new camera of what is on screen. A composition, if there is one, is listed the same way.

Looking through a camera fits the 3D view to the camera's output frame (16:9, for example), so what you see is what the picture will hold.

## The padlock

Closed, the mouse cannot move the view (or the camera you are looking through). An attempt makes the border of the 3D area and the padlock flash. <kbd>L</kbd> toggles it.

## Montage (final edit)

**Montage** shows the animation as the final edit: the **cuts** of the [timeline](/tessera-studio/viewer/animation/) choose the camera, wherever the playhead is, and the view always has the output frame. The mouse does not reframe it. The chip reads *Montage · camera name*.

Playing the animation with cuts already follows the cuts. Montage makes the paused view look the same as when it plays, which is why the web Studio opens in Montage when the model has cuts.

## File thumbnail

Under **File thumbnail**, **Frame…** lets you choose the picture that stands for the archive in a file manager's preview. The chip changes to *Thumbnail* and the view shows a 16:9 frame (640 × 360): place the model in it, then **Set the thumbnail** (or **Cancel**). **Back to screen** forgets the choice, and the application then draws the thumbnail itself.

The picture and the pose are kept in the `.tsra` archive (`thumbnail.png`, `thumbnail.json`): save the document to keep them. This control is not in the model editor.

## Stereo (3D)

**Stereo (3D)** draws two eyes:

| Mode | For |
|---|---|
| **Off** | Normal view |
| **Side by side** | A 3D screen or a headset, left eye on the left |
| **Crossed** | Cross-eyed viewing: right eye on the left |
| **Anaglyph** | Red and cyan glasses |

**Eye distance** (a percentage of the distance to the model, from 0.5 % to 12 %) sets how strong the relief is. Too much is tiring: start low.

## Reverse the rotation

By default, <kbd>Option</kbd> + drag (or the middle button) turns the camera one way; **Invert camera rotation** reverses it. On the desktop it is in the application's **Settings**; in a browser, which has no Settings window, it is at the bottom of this menu.

## Placement aids (model editor)

In the Model editor, the view panel has a floor block:

| Control | Effect |
|---|---|
| **Placement grid** | Draws the grid under the model |
| **Bounding box** | Draws the box around the model, with its width, length and height |
| **Dimensions unit** | **Studs** (20 LDU), **mm** (0.4 mm per LDU) or **LDU** |
