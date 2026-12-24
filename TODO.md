# TODO

## Learning and examples

- **Technic sandbox tutorial**: a model shipped with Tessera that gathers the Technic parts by family, with a target to assemble in a few steps. It exists as a model; it still has to be offered among the examples of the first launch. The same idea for animation and instructions.
- **Interactive tutorial**: walk the user through the tools step by step (placement, snapping, animation, instructions), with a data-only pack format (a model, steps, highlighted interface elements, validation conditions), an online catalogue and a recorder to author packs.
- **Start screen examples** (first launch): a large set and the Technic sandbox.

## Files and formats

- **Opening BrickLink Studio files (`.io`)**: an `.io` is a password-less zip holding an LDraw MPD model (with a bill of materials at the top), an LXFML model, custom parts with their connection and colour files, and a thumbnail. Opening it should work like opening a `.tsra` archive: extract into a working folder, open the model, remove the bill of materials. To check first: whether the custom parts are read (copied next to the model, rendering unchanged) and where to put them; Studio colours that do not exist in LDraw (empty name in the bill of materials); encrypted files.
- **Part revision diff**: compare two versions of a part (file against file, a source-control revision, the official library version) on the comparison screen (two views sharing one camera, additions in green, removals in red, list of lines). To plan: choice of the two versions, preview of moved subfiles (today a plain circle at the origin). Mock up first.

## Part editor

- **Line thickness** (feedback from a user of another LDraw editor): separate settings for the thickness of edge lines and of conditional lines, independent of the conditional-line selection mode (today they only get thicker in that mode). The graphics API only draws 1 px lines, so they must be widened into quads in the shader.
- **Conditional line generator with preview**: add the missing conditional lines on a selection or a group of faces, without adding extra ones. Settings: angle threshold, skip edges that already have a line, skip colour boundaries. Preview before applying, one undo step. A "minifigure head" preset that only handles the faces of the head segment, rather than a trigger based on the part's name. The control points must stay consistent with the neighbouring faces.
- **Collision check for hair and headwear against a head**: load a reference head as a ghost (selectable, several geometries exist), compute triangle-triangle intersections (BVH; heads are not watertight) with an adjustable tolerance (a hair part's cavity intentionally hugs the head), and show only the offending polygons. Later, with caution: offer to push the offending vertices out along their normal, undoable.

## Deformable parts

Hoses, cables, strings, arches, springs, belts and chains do not exist in LDraw as one rigid part. To define: representation in the model (curve or path with control points, length, radius), geometry generation (segments or extrusion along the curve, with a minimum bend radius), attachment of the ends to parts of the model, rendering, glTF export, bill of materials (length) and instructions. First look at how other LDraw tools handle flexible parts. Mock up before any interface.

## Model editor

- **Unsaved changes**: confirm before closing the window or opening another file with changes (Esc already no longer quits).
- **Selection**: rectangle selection (Shift + drag, today Shift + click focuses the camera); hover pre-highlight with the part name; select by colour, by reference, connected parts.
- **Display**: temporary spread-apart (editor only, never written into the model); front, top and side views and orthographic projection; section plane; saved visibility sets; context menu with the shortcuts shown.
- **Placement**: ghost preview under the cursor when placing a part from the palette; replace a part; correct snapping (the drop is still computed on bounding boxes); world / part axes and centre / origin / active pivot choice.
- **Panels**: steps (reorder, drag a part or a step), issues (collisions, missing or floating parts), tree (rename on the line, drag to a group, ungroup, replace, eyedropper in the view), palette (sort and display, tab row), stock (categories as badges, library list or grid, "in hand" banner), history (undo line by line, compare in 3D, before / after side by side, include the history in the `.tsra` export), toolbars (grid and angle as menus, copy by dragging, align, narrow window, tooltips), file panel (obsolete text preview), colour and part panels (old tabs to align).
- **Painting**: options (nearest official colour, part or group hover, Shift for the whole group); eyedropper and painting by dragging, to try with the mouse.
- **Isolation**: isolating a part of a sub-model does nothing (only the active file's parts are hidden).
- **Later**: mirror, repetition, measurement, flexible parts.

### Snapping

- Part-by-part corrections for parts the connection detection gets wrong (gears and others); stops and collars (how far to push in).
- Slide a part placed on a pin with the arrow keys (only works for the pin today); named detents (stop, centred, through), sliding by dragging, collars.
- Thread a female part (gear, bushing) onto an axle; placement help from the palette; hide the rings of holes covered by another part.
- The same mechanism for studs, clips, bars and ball joints.

## Part editor

- **Tools**: dockable panels instead of the fixed column; vertex / edge / face / subfile modes; multiple selection and move gizmo; select a subfile by clicking its geometry; point-by-point drawing; snapping to vertices and edges; extrude, subdivide, merge vertices; primitive palette (a rotating preview is done, the remainder is polish); BFC display and conditional lines; reference image or part in the background (drag or paste an image).
- **Contents and text**: list of lines as a tree with multiple selection and hiding (lock, open the subfile, see in the text); per-line diff in the text with line-by-line undo; clicking an "unreadable line" issue does not go to the line.
- **Issues and header**: "Ignore", "See the text" and unfolded line in the issues; the "n entries" counter and adding a history entry in the header; the grid and angle icon menus and the Scale tool step list in the bars.
- **Properties and subfiles**: "all linked points / this point only"; favourites, thumbnail drawing and right click for subfiles; settings windows for the operations; clickable label for the footprint unit.
- **Views**: multiple views (1|2, 2×2) with a choice of Back / Right / Left / Bottom by clicking the view name; blink the "Subfile" button when dragging from a subfile handle.
- **Help**: help or tutorial for the mesh tools (merge, rectify), including how to merge two triangles.
- **Defects to check**: a selected face in amber gives no preview of "split into triangles"; edges badly drawn when another shape passes in front; the origin marker moves after an extrusion; the primitive generator is not movable in a small window; the operation and generator buttons in the toolbar look duplicated; selection with Shift + click then drag only selects the dragged point; "the last part loaded" when opening a part from a model may be the recovery draft of an unsaved new part.
- **To settle**: footprint order "2 × 4" (as parts are named) or "4 × 2"; "Language" or "View: 1" on the right of the part bar.

## Viewer

- Remove the obsolete Parts panel (replace it with the model tree); the coloured selection square of the Scene panel is hard to read.
- Camera: the "Target" setting has no effect while looking through a camera; animation formula: the axis concerned is unclear.
- Performance mode: the drawing must stay correct when the model or the camera moves.
- Frame the camera of a composition from its frame (mock up: keyboard modifier or pictogram on the box).
- "Create the rotation" writes orbit keys without changing mode (to reproduce).
- The quality chip is hidden in Quality mode (the mockup shows it permanently).

## Instructions (notice)

- Page settings: "whole instructions / this page" tabs, paper format choice, parts list as grid or table thumbnails, "fade the existing".
- Step inspector: step previous / next buttons, draggable cube preview, part thumbnails with quantity, highlight styles (outline, arrows, dotted, inset), sub-assembly counter, cut here / join.
- Cover and strip: the cover style, the strip and the export are still behind the mockups; the list of pages and steps is squashed at the bottom of the page settings.
- PDF: try the bookmarks, the clickable breadcrumb and the table of contents in a PDF reader.
- Unsaved settings are shown in the header, but they are still also written next to the model at every change.

## Export, save and comparison

- Image and video export: transparent background and clipboard, image folder, photo buttons of the shot panel, preview in the model editor. To settle: background of the preview at a given time (blue like the render, or the view's grey gradient).
- Save as: format as buttons, content cards with detail, estimated size.
- Comparison: choice of the files at the head of the views; "copy the link" (needs a web "compare two files" page).
- Issues in the viewer: search in a folder, Replace…, model / group / step scope, file drop on the web, sub-model locations.

## Start screen and windows

- Check on screen: the GitHub button (the repository is private), the Esc behaviour, the movable windows (MCP, Quality, Logs), the margins of the popins.
- Settings: missing from the start screen menu in one case; an empty settings window, small menus, section buttons too plain; orange dot in the menu, date of the Rebrickable files with "Reread", window always separate.
- Opening a document still blocks the interface while it loads: profile it.
- Interface layers: finish the pass on the order of the layers (background and its card in a single layer; the start screen hides what belongs to the model).

## After the first release

- MCP from the local network.
- Finder icon with the model thumbnail (thumbnail extension).
