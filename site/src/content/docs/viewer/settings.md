---
title: "Setting and lights"
description: "Choose a setting for the model, adjust the sky, the sun and the lights."
sidebar:
  order: 2
---

The model is shown in a **setting**: a ground, a sky, lights and sometimes a landscape around it.

## Choose a setting

The **Setting** tab starts from a preset: desert, studio, showroom, plateau, baseplate, mountain valley, arctic desert, tundra, swamp, jungle, tropical ocean, arctic ocean. A setting can also be loaded from a file (`--stage` on the command line).

## Adjust it

The setting has groups: **Sun** (elevation, direction), **Sky** (haze, zenith, a plain colour or an image), **Horizon**, **Ground surface**, and the scattered **decoration** of the preset (palms, bushes, gravel, ice blocks, dune size, edge fade…). A preset without a given group simply does not show it.

## Lights

The **Lights** tab lists the lights of the scene. Each can be switched, coloured, aimed with handles in the view (**G** shows or hides the handles; **X**, **Y** and **Z** constrain a handle to an axis).

## Position and scale

The setting is placed at the origin by default; it can be anchored to the model instead, and scaled.

## Saving

A setting is saved with the scene (a `.json` file) or in a `.tsra` archive.
