---
title: "Checks"
description: "What the part editor reports in the Problems and Header panels, and what it does not check yet."
sidebar:
  order: 3
---

The part editor reports anomalies in the **Problems** and **Header** panels. It follows LDPartEditor (LDPE). Distances are in LDU. Faces inside sub-files are never examined.

## What is checked

### While editing

Errors have a red dot and come first, warnings an orange one.

| Problem | Reported when | Fix offered |
|---|---|---|
| Unreadable line | neither a comment nor a drawable line: wrong number of values, invalid number or colour, unknown type | none: edit the text |
| Zero-length line or conditional line | both ends are less than 0.000001 apart | delete |
| Degenerate triangle | zero area | delete |
| Degenerate quadrilateral | three of its corners are aligned or coincide | replace it by a triangle, or delete if nothing is left |
| Concave or bow-tie quadrilateral | one corner turns the opposite way to the others | split it into two triangles |
| Non-planar quadrilateral | bent by more than 3° along a diagonal | split it into two triangles |
| Three nearly aligned corners | an angle under 0.025° or over 179.9° | none |
| Surface in the edge colour | triangle or quadrilateral of colour 24 | none |
| Flattened sub-file | its matrix has no volume | none |
| Unnamed sub-file | type 1 line without a file name | delete |
| Sub-file not found | missing from the library (desktop application only) | none |
| Part that cites itself | a sub-file has the name of the part | none |
| *Warning:* renamed sub-file | the library file starts with `0 ~Moved to` (desktop only) | none |
| *Warning:* identical control points | a conditional line that will never be drawn | delete |

### With "Check all"

| Problem | Reported when | Fix offered |
|---|---|---|
| T-junction | a corner lies on the edge of another surface, within 0.001 | join the corners |
| Written twice | same type and same corners within 0.0001, in any order, colour ignored (conditional lines: same control points); or the same sub-file at the same place | delete the second one |
| Overlapping surfaces | two triangles or quadrilaterals of the same plane share an area above 0.01 | none: both can be selected |

"Check all" does not run on a read-only part.

### Header

| Problem | Reported when |
|---|---|
| No description | the first line is not `0 <description>` |
| No `Name:` | the line is missing or empty |
| `Name:` differs from the file name | compared ignoring case |
| No `Author:`, `!LDRAW_ORG` or `!LICENSE` | the line is missing or empty |

## What is not checked yet

LDPE reports these points, Tessera does not:

- an invisible conditional line (its two planes are identical);
- a flat sub-file that is inverted or scaled on its flat axis;
- an invalid `BFC INVERTNEXT`, an invalid `!TEXMAP`, a `BFC CW` winding;
- capital letters or a `/` in a sub-file name, a space in a file name;
- legacy MLCad commands, unofficial commands, dithered colours, `TODO` and vertex declaration commands;
- in the header: duplicated, misplaced or split declarations (author, name, type, licence, BFC, category, keywords, help, history, comments), history out of order, the description of a sub-part without `~`, a name and a type that do not match.

Two LDPE checks are left out on purpose, because official parts trigger them: a slightly bent quadrilateral (1° to 3°), and a colour other than 24 on a line (patterned parts use it).
