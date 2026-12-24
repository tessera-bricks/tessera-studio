# Part checks

How the checks of the part editor (**Problems** and **Header** panels) were chosen and tuned, and what it does not check yet. The reference is LDPartEditor (LDPE), whose line parser is `text/DatParser.java`.

## What is checked

For users, on the site: <https://tessera-bricks.github.io/docs/logiciel/piece/verifications/>. Keep that page in step with the checks in `partedit` (core) and `modes/part` (studio).

## Not checked yet

LDPE reports these and we do not. The code is LDPE's own: `E` is an error, `W` a warning.

| LDPE | Problem |
|---|---|
| W24 | Quad slightly bent (1° to 3°): left out on purpose, 672 official files have some |
| E01 | Invisible conditional line (its two planes are the same) |
| | Flat sub-file mirrored or scaled on its flat axis (`VM23FlatSubfileTester`) |
| | Another colour than 24 on a line: left out on purpose, patterned parts use it |
| | Invalid `BFC INVERTNEXT` |
| E99 | Invalid `!TEXMAP` |
| W99 | `BFC CW` winding |
| WCC, E05 | Upper case or `/` in a sub-file name |
| W01 | Space in a file name, relic of an inlining |
| W0B, W0C, W0D | MLCad relics, unofficial meta command |
| WDC | Dithered colour |
| WFF, WFE | `TODO` and vertex declaration meta commands |

## Tuning the thresholds

Official parts are reviewed before they are released, so a check that speaks often on them is noise. Measured on the 37,515 files of the library (December 2026):

| Check | Files reported |
|---|---|
| Quad bent by more than 3° | 15 (a distance of 0.1 LDU reported 478) |
| Three corners almost in a line | 37 |
| Degenerate, concave | 4 |
| Written twice | 29 (172 before control points were compared) |
| Covering surfaces | 559 |
| T-junctions (one file in ten) | 402 of 3,752 |
| Renamed sub-file | 344 |
| Unreadable line, missing sub-file, flat matrix, surface in colour 24 | 0 |

The search for T-junctions takes 0.06 s on the largest file (17,246 lines).

### Header

LDPE also reports statements that are duplicated, misplaced or split apart (author, name, type, licence, BFC, category, keywords, help, history, comments), a history out of order, a description of a sub-part without `~`, and a name and a type that do not match.

## Test files

LDPE has no automated test of these checks: its JUnit tests cover other things (primitives, edge lines, STL, maths, trees, keys). Its `test/*.txt` files are opened and checked by hand. The useful ones for anomalies:

| File | Shows |
|---|---|
| `duplicate.txt` | the same sub-file and the same line written twice, with numbers spelled differently |
| `tjunctionfinder.txt` | T-junctions |
| `winding.txt`, `ccw.dat`, `cw.dat`, `nocertify.dat` | BFC winding |
| `non-existent-files.txt` | missing sub-files |
| `rectifierSameEdges.txt` | edges shared by two rectangles |

Ours are in `tessera-core/crates/tessera-core/tests/`: `partedit.rs`, `partedit_ops.rs`, and the LDPE files copied into `ldpe/` (see its `README.md`). `duplicate.txt` and `non-existent-files.txt` are not among them.
