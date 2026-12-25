---
title: "Drawing a part"
description: "The part editor: tools, lines, mesh operations."
sidebar:
  order: 1
---

The part editor works on a `.dat` file, line by line. Open it with a `.dat` file, with `tessera-studio part brick.dat`, or from the start screen with **New part**.

## Tools

| Tool | Does |
|---|---|
| **Select** | picks a vertex, a line or a face; **Filter** limits what a click can pick |
| **Add a line** | adds a line to the part |
| **Move** (**G**) | moves the selection; with several vertices selected, they move together |
| **Scale** | scales the selection |

Drag a vertex in the plane facing the camera: it snaps to the grid. The [shortcuts](/tessera-studio/reference/shortcuts/#edit-a-part) list the mouse and keys.

## The line list

The **Part contents** tab lists the lines of the file in groups, with their count; the **LDraw text** tab shows the file as text. A line can be selected from the list, deleted, or changed there. **Replace with** and **Replace all** change a colour or a sub-file in the selection or everywhere.

## Mesh operations

| Operation | Does |
|---|---|
| **Edger** | adds the edges and the conditional lines of a mesh automatically |
| **Merge** | brings close vertices together |
| **Unificator** | welds close vertices |
| **Orient** | makes the faces wind the same way |
| **Split** / **To a triangle** | repairs a quadrilateral that is not flat or is not convex |

Every operation can be undone with **Ctrl / Cmd + Z**.

## Header

The header (`0 Name:`, `Author:`, `!LDRAW_ORG`, `!LICENSE`, keywords, history) has its own tab (**File**). See [Checks](/tessera-studio/part-editor/checks/) for what is verified.

## Library parts and your own

A part from the library opens read-only: save a copy to change it. A part you made is marked **A file of the user**.
