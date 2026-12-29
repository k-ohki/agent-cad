# AgentCAD

**English** | [日本語](README.ja.md)

A feature-based parametric 3D CAD that runs locally, from sketches to assemblies, drawings and export.

- **Built from scratch**: constraint solver, feature tree, assembly mates and geometry kernel (BRep)
- **Core**: Rust, one executable
- **Interface**: custom WebGL2 UI with no external libraries, in a browser or as a Tauri desktop application
- **File format**: OpenUSD (`.usda`)
- **AI assistant**: modelling in natural language (Claude or any OpenAI-compatible API)
- **Platforms**: Windows and macOS

**The interface and the design documents are in Japanese.** Button names below are given as they appear on screen.

> An experimental personal project, far from complete. No guarantee of updates, fixes or replies to issues and pull requests. Use at your own risk, for noncommercial purposes only.

## Contents
[Features](#features) · [Examples](#examples) · [Getting started](#getting-started) · [Controls](#controls) · [AI assistant](#ai-assistant) · [File formats](#file-formats) · [Development](#development) · [Acknowledgements](#acknowledgements) · [License](#license)

## Features

### Sketches
Lines, circles, arcs, rectangles, polygons, slots, splines, ellipses and text. Geometric and dimensional constraints, inference lines and snapping, trim, offset, mirror and patterns.

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/basic_sketch.webp"><img src="docs/images/thumbs/basic_sketch.webp" width="400" loading="lazy" alt="Smart Dimension: Click to place; type a value or an expression such as =14 * 2"></a><br><b>Smart Dimension</b><br>Click to place; type a value or an expression such as <code>=14 * 2</code></td>
<td valign="top" width="50%"><a href="docs/images/features/watch_sketch.webp"><img src="docs/images/thumbs/watch_sketch.webp" width="400" loading="lazy" alt="Constraints and degrees of freedom: List of constraints and remaining freedom (escape wheel teeth)"></a><br><b>Constraints and degrees of freedom</b><br>List of constraints and remaining freedom (escape wheel teeth)</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_sketch.webp"><img src="docs/images/thumbs/gearbox_sketch.webp" width="400" loading="lazy" alt="Sketch on a face: Drawing on a model face (involute teeth of a ring gear)"></a><br><b>Sketch on a face</b><br>Drawing on a model face (involute teeth of a ring gear)</td>
<td valign="top" width="50%"><a href="docs/images/features/jet_text.webp"><img src="docs/images/thumbs/jet_text.webp" width="400" loading="lazy" alt="Drawing over the model: Outlines of a tail number"></a><br><b>Drawing over the model</b><br>Outlines of a tail number</td>
</tr>
</table>

**Limitations**: Millimetres only. Conflicting constraints are shown but not repaired. Edge conversion for lines, circles and arcs only. Text shapes depend on the fonts of the PC.

### Part features
Extrude, cut, revolve, sweep, loft, Hole Wizard, fillet, chamfer, shell, rib, draft, intersection, reference planes, linear and circular patterns, mirror, 3D sketches, frames.

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/orrery_gear.webp"><img src="docs/images/thumbs/orrery_gear.webp" width="400" loading="lazy" alt="Extrude: Thickness from an outline (gear)"></a><br><b>Extrude</b><br>Thickness from an outline (gear)</td>
<td valign="top" width="50%"><a href="docs/images/features/orrery_revolve.webp"><img src="docs/images/thumbs/orrery_revolve.webp" width="400" loading="lazy" alt="Revolve: A turned shape from one profile (base)"></a><br><b>Revolve</b><br>A turned shape from one profile (base)</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/engine_sweep.webp"><img src="docs/images/thumbs/engine_sweep.webp" width="400" loading="lazy" alt="Sweep: A profile along a path (exhaust pipes)"></a><br><b>Sweep</b><br>A profile along a path (exhaust pipes)</td>
<td valign="top" width="50%"><a href="docs/images/features/car_loft.webp"><img src="docs/images/thumbs/car_loft.webp" width="400" loading="lazy" alt="Loft: A car body from 20 sections (rolled back to just before the loft)"></a><br><b>Loft</b><br>A car body from 20 sections (rolled back to just before the loft)</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/basic_hole.webp"><img src="docs/images/thumbs/basic_hole.webp" width="400" loading="lazy" alt="Hole Wizard: Counterbore, countersink, clearance and tap drill holes, M2–M20"></a><br><b>Hole Wizard</b><br>Counterbore, countersink, clearance and tap drill holes, M2–M20</td>
<td valign="top" width="50%"><a href="docs/images/features/basic_shell.webp"><img src="docs/images/thumbs/basic_shell.webp" width="400" loading="lazy" alt="Shell: Thin walls from the faces to open and a thickness"></a><br><b>Shell</b><br>Thin walls from the faces to open and a thickness</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_fillet.webp"><img src="docs/images/thumbs/piano_fillet.webp" width="400" loading="lazy" alt="Fillet: Edges and radius edited in the side panel"></a><br><b>Fillet</b><br>Edges and radius edited in the side panel</td>
<td valign="top" width="50%"><a href="docs/images/features/engine_pattern.webp"><img src="docs/images/thumbs/engine_pattern.webp" width="400" loading="lazy" alt="Circular pattern: Equal spacing around an axis (nine cylinder bores)"></a><br><b>Circular pattern</b><br>Equal spacing around an axis (nine cylinder bores)</td>
</tr>
</table>

**Limitations**: No variable-radius fillets, guide curves, helices, screw threads, sheet metal, weld beads or surfaces. Patterns and mirrors for extrudes, cuts and revolves only. Some shapes, such as fillets at complex corners, cannot be created ([list](docs/PLAN.md#71-自前のカーネルの弱い所宿題), in Japanese).

### Modelling from photos
Photos of a real object (JPEG, PNG) aligned to the model, for use as an underlay, for reading off dimensions and for checking the result. One photo and 2–4 points for a single plane; two or more photos and at least 8 shared points for depth. The error of every point is shown. Proportions come out right even when no dimension is known. Can be left to an AI assistant ([guide, in Japanese](docs/PHOTO.md)).

**Limitations**: No automatic outline tracing, 3D reconstruction or point matching. The underlay is correct only on the chosen plane. No HEIC. When the AI assistant looks at a photo, the image is sent to the AI service you configured.

### Aluminium frames
A section fitted to the 12 edges of a box, the edges of a solid you have modelled, or the lines of a 3D sketch, with the cut chosen joint by joint. L-shaped brackets and a CSV cut list included.

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/frame_box.webp"><img src="docs/images/thumbs/frame_box.webp" width="400" loading="lazy" alt="1. Box: Members on the 12 edges at the press of a button. Width, height and depth set by dimensions"></a><br><b>1. Box</b><br>Members on the 12 edges at the press of a button. Width, height and depth set by dimensions</td>
<td valign="top" width="50%"><a href="docs/images/features/frame_lines.webp"><img src="docs/images/thumbs/frame_lines.webp" width="400" loading="lazy" alt="2. Adding lines: Members the box lacks, drawn in the 3D sketch. A brace from partway up a post"></a><br><b>2. Adding lines</b><br>Members the box lacks, drawn in the 3D sketch. A brace from partway up a post</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/frame_joint.webp"><img src="docs/images/thumbs/frame_joint.webp" width="400" loading="lazy" alt="3. Choosing a joint: Orange runs through; blue arrows show the members that butt against it"></a><br><b>3. Choosing a joint</b><br>Orange runs through; blue arrows show the members that butt against it</td>
<td valign="top" width="50%"><a href="docs/images/features/frame_miter.webp"><img src="docs/images/thumbs/frame_miter.webp" width="400" loading="lazy" alt="45° miter: Mitered at three corners, butted at the top left"></a><br><b>45° miter</b><br>Mitered at three corners, butted at the top left</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/frame_swap.webp"><img src="docs/images/thumbs/frame_swap.webp" width="400" loading="lazy" alt="Swapping the section: The same lines with 30×30, 40×80 and 50×50 square tube"></a><br><b>Swapping the section</b><br>The same lines with 30×30, 40×80 and 50×50 square tube</td>
<td valign="top" width="50%"><a href="docs/images/features/frame_solid.webp"><img src="docs/images/thumbs/frame_solid.webp" width="400" loading="lazy" alt="Edges of a solid: An extruded solid, and members on its edges. Members follow the dimensions of the solid"></a><br><b>Edges of a solid</b><br>An extruded solid, and members on its edges. Members follow the dimensions of the solid</td>
</tr>
</table>

- **Lines**: Added to or removed from the box, sloping lines included. Dimensions take expressions and variables. Straight lines of a flat sketch also work
- **Edges of a solid**: Members on every straight edge of an extruded or otherwise modelled solid. The frame replaces the solid and follows changes to its dimensions and shape. Unwanted edges can be left out one by one
- **Joints**: Click the circle at a corner to choose the member that runs through, a butt joint or a 45° miter. Sloping members are cut to the face they meet
- **Standard sections**: Slotted aluminium 30×30 and 30×60 (slot 8), 20×20 and 20×40 (slot 6), 40×40 and 40×80 (slot 10), square tube 30×30 and 50×50, square bar 30×30; or a sketch in the same part
- **Swapping**: For the whole frame or one member. Lengths and cuts update, and mates to the frame are kept

**Limitations**: Lines are the centres of the members, so the outside is larger by the section. No curved members, panels, doors, bolts, levelling feet, casters or weld beads. One bracket type, an L shape for square joints. Curved edges of a solid get no member (a warning gives their number). No deflection or strength calculation. Sections and brackets have common dimensions, not those of a particular maker; check them against the real drawings before ordering.

### Editing
Changes through dimensions, expressions and global variables; reordering, suppression, rollback, undo and redo.

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_dims.webp"><img src="docs/images/thumbs/rocket_dims.webp" width="400" loading="lazy" alt="Dimensions in 3D: Shown by double-clicking a feature"></a><br><b>Dimensions in 3D</b><br>Shown by double-clicking a feature</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_rollback.webp"><img src="docs/images/thumbs/watch_rollback.webp" width="400" loading="lazy" alt="Rollback: The shape at any point in the history"></a><br><b>Rollback</b><br>The shape at any point in the history</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/robot_face.webp"><img src="docs/images/thumbs/robot_face.webp" width="400" loading="lazy" alt="Context menu: Sketch, reference plane, edit and appearance from a face"></a><br><b>Context menu</b><br>Sketch, reference plane, edit and appearance from a face</td>
<td valign="top" width="50%"><a href="docs/images/features/car_appearance.webp"><img src="docs/images/thumbs/car_appearance.webp" width="400" loading="lazy" alt="Appearance: Colours per feature, face or part"></a><br><b>Appearance</b><br>Colours per feature, face or part</td>
</tr>
</table>

**Limitations**: No dimension changes by dragging arrows, configurations, textures or materials.

### Assemblies
Eight mates (coincident, distance, parallel, perpendicular, angle, concentric, tangent, lock), subassemblies, component patterns, placement and motion preview.

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_mate.webp"><img src="docs/images/thumbs/piano_mate.webp" width="400" loading="lazy" alt="Mates with expressions: Piano lid angle driven by =open"></a><br><b>Mates with expressions</b><br>Piano lid angle driven by <code>=open</code></td>
<td valign="top" width="50%"><a href="docs/images/features/robot_drag.webp"><img src="docs/images/thumbs/robot_drag.webp" width="400" loading="lazy" alt="Drag: Motion only in the directions the mates allow"></a><br><b>Drag</b><br>Motion only in the directions the mates allow</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_variable.webp"><img src="docs/images/thumbs/car_variable.webp" width="400" loading="lazy" alt="Global variables: Steering angle set by steer"></a><br><b>Global variables</b><br>Steering angle set by <code>steer</code></td>
<td valign="top" width="50%"><a href="docs/images/features/engine_motion.webp"><img src="docs/images/thumbs/engine_motion.webp" width="400" loading="lazy" alt="Move it: Drag one piston to turn the crank and the other eight"></a><br><b>Move it</b><br>Drag one piston to turn the crank and the other eight</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_subassembly.webp"><img src="docs/images/thumbs/piano_subassembly.webp" width="400" loading="lazy" alt="Subassemblies: Action and keyboard inside the piano"></a><br><b>Subassemblies</b><br>Action and keyboard inside the piano</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_hide.webp"><img src="docs/images/thumbs/watch_hide.webp" width="400" loading="lazy" alt="Hiding components: Gear train with two bridges hidden"></a><br><b>Hiding components</b><br>Gear train with two bridges hidden</td>
</tr>
</table>

**Placement**: positioning without mates. Snapping to floors, walls, tabletops and neighbours, rotation in 90° or 15° steps, clearances on display.

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_before.png"><img src="docs/images/thumbs/unit_ui_layout_before.webp" width="400" loading="lazy" alt="Before: A four-bedroom flat with the near wall cut away"></a><br><b>Before</b><br>A four-bedroom flat with the near wall cut away</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_wall.png"><img src="docs/images/thumbs/unit_ui_layout_wall.webp" width="400" loading="lazy" alt="Snapping to a wall: TV stand"></a><br><b>Snapping to a wall</b><br>TV stand</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_gap.png"><img src="docs/images/thumbs/unit_ui_layout_gap.webp" width="400" loading="lazy" alt="Clearances: Distances to the surroundings in mm"></a><br><b>Clearances</b><br>Distances to the surroundings in mm</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_done.png"><img src="docs/images/thumbs/unit_ui_layout_done.webp" width="400" loading="lazy" alt="After: Eleven pieces of furniture in place"></a><br><b>After</b><br>Eleven pieces of furniture in place</td>
</tr>
</table>

Steps for `Data/Unit/Layout_asm.usda`:

1. In 「断面表示」 (Section view), choose 「正面」 (Front) and set 「距離」 (Distance) to -190 to cut away the near wall
2. Choose 「配置」 (Place) and drag the furniture
3. R for 90°, rings for 15° steps, arrows for one direction
4. Ctrl+Z to undo one move at a time

**Tape**: a thin tape threaded over reels and pulleys, selected in order by their cylindrical faces. Twists between non-parallel axes and helical wraps around a drum. The tape follows its pulleys; length, wrap angles, roll diameters and offsets from centre are shown. Running the tape turns the reels and pulleys, changes the roll diameters and shows the speed of each axis.

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/tape_twist.webp"><img src="docs/images/thumbs/tape_twist.webp" width="400" loading="lazy" alt="Twist: Axes at 90°, with the order, directions and wound lengths in the side panel"></a><br><b>Twist</b><br>Axes at 90°, with the order, directions and wound lengths in the side panel</td>
<td valign="top" width="50%"><a href="docs/images/features/tape_helix.webp"><img src="docs/images/thumbs/tape_helix.webp" width="400" loading="lazy" alt="Helical wrap: Three extra turns around a drum (simple rendering)"></a><br><b>Helical wrap</b><br>Three extra turns around a drum (simple rendering)</td>
</tr>
</table>

**Limitations**: No gear, cam or limit mates. Components inside a subassembly are fixed. No collision detection or force calculation in the motion preview. Placement of one component at a time. No tension, sag or tracking for tapes, no closed belts, and no STEP export of an assembly that contains a tape.

### Walkthrough
Export of a room or building assembly as a single exe to walk through. Windows desktop version only.

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/walk_room.webp"><img src="docs/images/thumbs/walk_room.webp" width="400" loading="lazy" alt="Inside: Seen from eye level"></a><br><b>Inside</b><br>Seen from eye level</td>
<td valign="top" width="50%"><a href="docs/images/features/walk_over.webp"><img src="docs/images/thumbs/walk_over.webp" width="400" loading="lazy" alt="Overview: Selecting and moving furniture"></a><br><b>Overview</b><br>Selecting and moving furniture</td>
</tr>
</table>

- **Export**: ▾ beside the save button → 「ウォークスルー（exe）で書き出し…」. AgentCAD not needed on the PC that runs it
- **Moving about**: W A S D to walk, drag to look around, Tab for the overview. Doors open on approach
- **Furniture**: click to select, drag to move, R for 15° and T for 90°, C to copy, Delete to put away. Up to three arrangements are remembered
- **Receiving a layout**: 「配置を保存…」 (Save layout) in the exe writes a .layout file; ▾ beside the save button → 「ウォークスルーの配置を読み込む…」 applies it to the original assembly
- **Example**: `Data/Unit/Layout_asm.usda` (a four-bedroom flat and 12 pieces of furniture)
- **Rules**: components that are not fixed are furniture; doors, glass, lamps and flooring are recognised by feature name ([details](walk/README.md), in Japanese)

**Limitations**: Lighting is computed once at export. No sunlight, no moving furniture shadows, no mirror images. Pieces of furniture may overlap. The exe is unsigned, so SmartScreen may warn on another PC. Japanese interface only.

### Evaluation and display
Section view, interference check, measurement, mass properties, display styles and drawing modes.

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/jet_section.webp"><img src="docs/images/thumbs/jet_section.webp" width="400" loading="lazy" alt="Section view: Position and direction by value or handle"></a><br><b>Section view</b><br>Position and direction by value or handle</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_section.webp"><img src="docs/images/thumbs/mansion_section.webp" width="400" loading="lazy" alt="Horizontal section: Floor plan of one storey"></a><br><b>Horizontal section</b><br>Floor plan of one storey</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_interference.webp"><img src="docs/images/thumbs/gearbox_interference.webp" width="400" loading="lazy" alt="Interference check: Overlaps between components (press fit)"></a><br><b>Interference check</b><br>Overlaps between components (press fit)</td>
<td valign="top" width="50%"><a href="docs/images/features/loco_measure.webp"><img src="docs/images/thumbs/loco_measure.webp" width="400" loading="lazy" alt="Measure: Distance, angle, length and area"></a><br><b>Measure</b><br>Distance, angle, length and area</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/orrery_mass.webp"><img src="docs/images/thumbs/orrery_mass.webp" width="400" loading="lazy" alt="Mass properties: Volume, surface area, centroid and bounding box"></a><br><b>Mass properties</b><br>Volume, surface area, centroid and bounding box</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_modes.webp"><img src="docs/images/thumbs/mansion_modes.webp" width="400" loading="lazy" alt="Drawing modes: Automatic, quality first, speed first"></a><br><b>Drawing modes</b><br>Automatic, quality first, speed first</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/robot_style.webp"><img src="docs/images/thumbs/robot_style.webp" width="400" loading="lazy" alt="Display styles: Shaded, hidden lines removed, wireframe"></a><br><b>Display styles</b><br>Shaded, hidden lines removed, wireframe</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_shortcuts.webp"><img src="docs/images/thumbs/unit_shortcuts.webp" width="400" loading="lazy" alt="Shortcut bar: Commands at the cursor with the S key"></a><br><b>Shortcut bar</b><br>Commands at the cursor with the S key</td>
</tr>
</table>

**Limitations**: No strength, thermal or flow analysis. No density setting, so no mass. Interference check for the current position only.

### Drawings
Standard three views, projected, section and detail views, dimensions, tolerances, notes, leaders and hatching. PDF and DXF output.

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_drawing.png"><img src="docs/images/thumbs/gearbox_ui_drawing.webp" width="400" loading="lazy" alt="Assembly drawing: Section and detail views, tolerances, leaders"></a><br><b>Assembly drawing</b><br>Section and detail views, tolerances, leaders</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_drawing.webp"><img src="docs/images/thumbs/unit_drawing.webp" width="400" loading="lazy" alt="Floor plan: Room dimensions and area table"></a><br><b>Floor plan</b><br>Room dimensions and area table</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_drawing.webp"><img src="docs/images/thumbs/rocket_drawing.webp" width="400" loading="lazy" alt="Outline drawing: Projected views that follow the model"></a><br><b>Outline drawing</b><br>Projected views that follow the model</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_drawing.webp"><img src="docs/images/thumbs/mansion_drawing.webp" width="400" loading="lazy" alt="General drawing: Plan, elevation and section"></a><br><b>General drawing</b><br>Plan, elevation and section</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Locomotive/screenshots/ui_drawing.png"><img src="docs/images/thumbs/locomotive_ui_drawing.webp" width="400" loading="lazy" alt="General arrangement: Three views and an isometric view"></a><br><b>General arrangement</b><br>Three views and an isometric view</td>
<td valign="top" width="50%"><a href="docs/images/drafting_ui.png"><img src="docs/images/thumbs/drafting_ui.webp" width="400" loading="lazy" alt="2D drafting: Direct drawing on a blank sheet"></a><br><b>2D drafting</b><br>Direct drawing on a blank sheet</td>
</tr>
</table>

**Limitations**: No automatic parts lists or balloons, geometric tolerances, surface finish or weld symbols, stepped, half or broken-out sections, layers or DXF import. The parts list in the example is drawn with lines and text.

### Several models and drawings at once
Several models and drawings in one window, with a shared menu, cascading and tiling, and tabs coloured by assembly.

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows.png"><img src="docs/images/thumbs/gearbox_ui_windows.webp" width="400" loading="lazy" alt="Tiled windows: Assembly, part and drawing"></a><br><b>Tiled windows</b><br>Assembly, part and drawing</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_ask.png"><img src="docs/images/thumbs/gearbox_ui_windows_ask.webp" width="400" loading="lazy" alt="Update prompt: On returning to the assembly after a part has changed"></a><br><b>Update prompt</b><br>On returning to the assembly after a part has changed</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_updated.png"><img src="docs/images/thumbs/gearbox_ui_windows_updated.webp" width="400" loading="lazy" alt="Updated: Drawing dimension from 266 to 286 after lengthening the cover"></a><br><b>Updated</b><br>Drawing dimension from 266 to 286 after lengthening the cover</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_windows.png"><img src="docs/images/thumbs/unit_ui_windows.webp" width="400" loading="lazy" alt="Plan and 3D: Placing furniture beside the floor plan"></a><br><b>Plan and 3D</b><br>Placing furniture beside the floor plan</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_windows.webp"><img src="docs/images/thumbs/rocket_windows.webp" width="400" loading="lazy" alt="Assembly and drawing: Launch pad, ship and drawing"></a><br><b>Assembly and drawing</b><br>Launch pad, ship and drawing</td>
<td valign="top" width="50%"><a href="docs/images/features/jet_compare.webp"><img src="docs/images/thumbs/jet_compare.webp" width="400" loading="lazy" alt="Comparing assemblies: On the ground and in flight"></a><br><b>Comparing assemblies</b><br>On the ground and in flight</td>
</tr>
</table>

**Limitations**: No editing of a part inside its assembly, and no simultaneous editing by several people.

### Export and rendering
Export to STEP, STL, 3MF, GLB, OBJ and USDZ. For rooms as an exe, see [Walkthrough](#walkthrough).

**Apple Vision Pro**: 「動きの設定」 (Motions) on the Assembly tab gives doors, drawers and buttons their hinge, direction, range and lamps. Exported as .cadscene, the model stands in the room at full size (or scaled) and is worked by hand. With no motions set, parts move the way their mates leave them free to (turning or sliding). Steps, free parts and force-limited motions make things like a coin-operated claw machine playable, with physics. Press buttons with a finger and grab things with your hand. The app is built with Xcode on a Mac ([details](vision/README.md), in Japanese)

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_render.webp"><img src="docs/images/thumbs/car_render.webp" width="400" loading="lazy" alt="Simple rendering: Soft light and shadows in the 3D view"></a><br><b>Simple rendering</b><br>Soft light and shadows in the 3D view</td>
<td valign="top" width="50%"><a href="docs/images/features/car_lines.webp"><img src="docs/images/thumbs/car_lines.webp" width="400" loading="lazy" alt="Outlines: Cartoon-style lines without shadows"></a><br><b>Outlines</b><br>Cartoon-style lines without shadows</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_lines.webp"><img src="docs/images/thumbs/gearbox_lines.webp" width="400" loading="lazy" alt="Outlines with shadows: Lines along silhouettes, creases and part boundaries"></a><br><b>Outlines with shadows</b><br>Lines along silhouettes, creases and part boundaries</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_render.webp"><img src="docs/images/thumbs/unit_render.webp" width="400" loading="lazy" alt="Simple rendering (flat): Refined automatically once the view is still"></a><br><b>Simple rendering (flat)</b><br>Refined automatically once the view is still</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/unit_export.webp"><img src="docs/images/thumbs/unit_export.webp" width="400" loading="lazy" alt="Export: STEP, STL, 3MF, GLB and OBJ"></a><br><b>Export</b><br>STEP, STL, 3MF, GLB and OBJ</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/g1_hero.jpg"><img src="docs/images/thumbs/gearbox_g1_hero.webp" width="400" loading="lazy" alt="Rendered in Blender: A GLB file drawn with Cycles"></a><br><b>Rendered in Blender</b><br>A GLB file drawn with Cycles</td>
</tr>
</table>

**Simple rendering**: chosen from the display style menu 「簡易レンダリング」, with or without shadows and with optional cartoon-style outlines, adjustable in 0.1-pixel steps. Saves a PNG at twice the screen resolution.

**Limitations**: Simple rendering has no bounced light, reflections of other parts or transparent materials. Photo-like pictures require [Blender](https://www.blender.org/).

## Examples
Thirteen examples in `Data/`, with models, drawings and build scripts. Pictures rendered in Blender (Cycles).

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Rocket/screenshots/r1_pad.jpg"><img src="docs/images/thumbs/rocket_r1_pad.webp" width="400" loading="lazy" alt="Reusable rocket and launch pad: Two stages, 48.5 m tall. Launch, landing and flight configurations, and a pad with a service towerCustomize: hull name &quot;TSUBAME&quot; and colour accent in build_rocket.py"></a><br><b>Reusable rocket and launch pad</b><br>Two stages, 48.5 m tall. Launch, landing and flight configurations, and a pad with a service tower<br><b>Customize</b>: hull name <code>&quot;TSUBAME&quot;</code> and colour <code>accent</code> in <code>build_rocket.py</code></td>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/c1_hero.jpg"><img src="docs/images/thumbs/sportscar_c1_hero.webp" width="400" loading="lazy" alt="Sports car: Mid-engined, 4.5 m long. Body lofted from 20 sections, steerable front wheelsCustomize: variable steer for the steering angle; see Repainting for colours"></a><br><b>Sports car</b><br>Mid-engined, 4.5 m long. Body lofted from 20 sections, steerable front wheels<br><b>Customize</b>: variable <code>steer</code> for the steering angle; see <a href="#repainting-the-sports-car">Repainting</a> for colours</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/FighterJet/screenshots/j1_flight.jpg"><img src="docs/images/thumbs/fighterjet_j1_flight.webp" width="400" loading="lazy" alt="Fighter jet: Twin-engined, 19 m long. Assemblies on the ground and in flightCustomize: skin (body colour) and DIGITS (tail number) in build_jet.py"></a><br><b>Fighter jet</b><br>Twin-engined, 19 m long. Assemblies on the ground and in flight<br><b>Customize</b>: <code>skin</code> (body colour) and <code>DIGITS</code> (tail number) in <code>build_jet.py</code></td>
<td valign="top" width="50%"><a href="Data/GrandPiano/screenshots/p1_hero.jpg"><img src="docs/images/thumbs/grandpiano_p1_hero.webp" width="400" loading="lazy" alt="Concert grand piano: 2.74 m long, 88 keys, 230 strings. Built from subassemblies such as keyboard, action and lidCustomize: variable open for the lid angle (5–34, in steps of about 10), height in Bench_asm for the bench, BLACK in build_piano.py for the finish"></a><br><b>Concert grand piano</b><br>2.74 m long, 88 keys, 230 strings. Built from subassemblies such as keyboard, action and lid<br><b>Customize</b>: variable <code>open</code> for the lid angle (5–34, in steps of about 10), <code>height</code> in <code>Bench_asm</code> for the bench, <code>BLACK</code> in <code>build_piano.py</code> for the finish</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/RadialEngine/screenshots/e1_hero.jpg"><img src="docs/images/thumbs/radialengine_e1_hero.webp" width="400" loading="lazy" alt="Nine-cylinder radial engine: Crank mechanism with master and link rods; all cylinders move togetherCustomize: CRANK (crank angle) and blade (propeller colour) in build_engine.py"></a><br><b>Nine-cylinder radial engine</b><br>Crank mechanism with master and link rods; all cylinders move together<br><b>Customize</b>: <code>CRANK</code> (crank angle) and <code>blade</code> (propeller colour) in <code>build_engine.py</code></td>
<td valign="top" width="50%"><a href="Data/PocketWatch/screenshots/w1_hero.jpg"><img src="docs/images/thumbs/pocketwatch_w1_hero.webp" width="400" loading="lazy" alt="Skeleton pocket watch: Gear train from barrel to escapement and balance. Gears not coupledCustomize: gold and case (metal colours) in build_watch.py"></a><br><b>Skeleton pocket watch</b><br>Gear train from barrel to escapement and balance. Gears not coupled<br><b>Customize</b>: <code>gold</code> and <code>case</code> (metal colours) in <code>build_watch.py</code></td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Locomotive/screenshots/l1_hero.jpg"><img src="docs/images/thumbs/locomotive_l1_hero.webp" width="400" loading="lazy" alt="4-6-2 steam locomotive: Linked driving wheels, side rods, main rods and crossheadsCustomize: green (livery) and CRANK (wheel angle) in build_locomotive.py"></a><br><b>4-6-2 steam locomotive</b><br>Linked driving wheels, side rods, main rods and crossheads<br><b>Customize</b>: <code>green</code> (livery) and <code>CRANK</code> (wheel angle) in <code>build_locomotive.py</code></td>
<td valign="top" width="50%"><a href="Data/Orrery/screenshots/o1_hero.jpg"><img src="docs/images/thumbs/orrery_o1_hero.webp" width="400" loading="lazy" alt="Orrery: Arms and gears for eight planets. Each turns on its own; gears not coupledCustomize: PLANETS (orbit, size, teeth, position) in build_orrery.py"></a><br><b>Orrery</b><br>Arms and gears for eight planets. Each turns on its own; gears not coupled<br><b>Customize</b>: <code>PLANETS</code> (orbit, size, teeth, position) in <code>build_orrery.py</code></td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Mansion/screenshots/m1_south.jpg"><img src="docs/images/thumbs/mansion_m1_south.webp" width="400" loading="lazy" alt="Five-storey apartment building: 20 homes, stacked from the two flats below, furniture includedCustomize: FLOORS (storeys) in build_mansion.py; text in the drawing's tables to be edited by hand"></a><br><b>Five-storey apartment building</b><br>20 homes, stacked from the two flats below, furniture included<br><b>Customize</b>: <code>FLOORS</code> (storeys) in <code>build_mansion.py</code>; text in the drawing's tables to be edited by hand</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/u1_isometric.jpg"><img src="docs/images/thumbs/unit_u1_isometric.webp" width="400" loading="lazy" alt="Three-bedroom flat: Middle unit with storage, bathroom, kitchen and furnitureCustomize: oak (floor), sofa (sofa), WALLS and OPENINGS (floor plan) in build_unit.py"></a><br><b>Three-bedroom flat</b><br>Middle unit with storage, bathroom, kitchen and furniture<br><b>Customize</b>: <code>oak</code> (floor), <code>sofa</code> (sofa), <code>WALLS</code> and <code>OPENINGS</code> (floor plan) in <code>build_unit.py</code></td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/c1_isometric.jpg"><img src="docs/images/thumbs/unit_c1_isometric.webp" width="400" loading="lazy" alt="Four-bedroom corner flat: End unit with side windows and a balconyCustomize: furniture moved with 「配置」 (Place) in Layout_asm"></a><br><b>Four-bedroom corner flat</b><br>End unit with side windows and a balcony<br><b>Customize</b>: furniture moved with 「配置」 (Place) in <code>Layout_asm</code></td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/g2_cutaway.jpg"><img src="docs/images/thumbs/gearbox_g2_cutaway.webp" width="400" loading="lazy" alt="Two-stage planetary gearbox: With servo motor, ratio 20. Involute teeth; gears not coupledCustomize: variable cover in RearCover for the cover length; STAGES in build_gearbox.py for tooth counts (sun + 2 × planet = 72; sun + 72 a multiple of the number of planets)"></a><br><b>Two-stage planetary gearbox</b><br>With servo motor, ratio 20. Involute teeth; gears not coupled<br><b>Customize</b>: variable <code>cover</code> in <code>RearCover</code> for the cover length; <code>STAGES</code> in <code>build_gearbox.py</code> for tooth counts (sun + 2 × planet = 72; sun + 72 a multiple of the number of planets)</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Robot/screenshots/r1_hero.jpg"><img src="docs/images/thumbs/robot_r1_hero.webp" width="400" loading="lazy" alt="Humanoid robot: About 1.6 m tall, 16 moving jointsCustomize: dragging the limbs; POSE (pose) and accent (colour) in build_robot.py"></a><br><b>Humanoid robot</b><br>About 1.6 m tall, 16 moving joints<br><b>Customize</b>: dragging the limbs; <code>POSE</code> (pose) and <code>accent</code> (colour) in <code>build_robot.py</code></td>
</tr>
</table>

All examples designed by AI. Humans only gave the orders. Dimensions and structure are for appearance only and not verified as practical designs.

### Customizing
- **On screen**: open a model and edit its variables, dimensions or colours. 「名前を付けて保存」 (Save as) keeps the original
- **In the script**: edit the colour and size tables at the top of `build_*.py` and run it again. This overwrites the `.usda` files in the folder; `git checkout -- Data/<folder>` restores them

Some values cannot produce a valid shape and result in an error.

### Repainting the sports car

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_paint.webp"><img src="docs/images/thumbs/car_paint.webp" width="400" loading="lazy" alt="One colour: Body and roof repainted, assembly updated"></a><br><b>One colour</b><br>Body and roof repainted, assembly updated</td>
<td valign="top" width="50%"><a href="docs/images/features/car_paint_face.webp"><img src="docs/images/thumbs/car_paint_face.webp" width="400" loading="lazy" alt="Colour per face: Right-click a face → 「この面の色」"></a><br><b>Colour per face</b><br>Right-click a face → 「この面の色」</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/s1_multicolor.jpg"><img src="docs/images/thumbs/sportscar_s1_multicolor.webp" width="400" loading="lazy" alt="A colour scheme gone wrong: Twelve colours assigned in turn"></a><br><b>A colour scheme gone wrong</b><br>Twelve colours assigned in turn</td>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/s2_multicolor_rear.jpg"><img src="docs/images/thumbs/sportscar_s2_multicolor_rear.webp" width="400" loading="lazy" alt="A colour scheme gone wrong (rear)"></a><br><b>A colour scheme gone wrong (rear)</b></td>
</tr>
</table>

**On screen**

1. Open `Data/SportsCar/Car_asm.usda` and `Body.usda`
2. In the tree of Body, right-click 「車体」 (body), choose 「外観: 車体 の色…」 and pick a colour. Repeat for 「屋根」 (roof)
3. For the mirrors, use 「ミラーの外装」 in `MirrorL.usda` and `MirrorR.usda`
4. Return to Car_asm and answer 「はい」 (Yes) to the update prompt

**In the script**: `COLORS` in [build_car.py](Data/SportsCar/build_car.py): `paint` (body and mirrors), `rim` (wheels), `caliper` (brakes), `leather` (interior). Gloss in Blender is set in `LOOK` in [render_pictures.py](Data/SportsCar/render_pictures.py).

**Several colours**: colours apply to whole faces. Faces are split with 2 mm grooves and then coloured one by one. The failed example is `Car_multicolor.usda`, built by [build_multicolor.py](Data/SportsCar/build_multicolor.py).

**Limitations**: No images, patterns or gradients. The added grooves increase loading time (about 20 → 40 seconds).

### Rebuilding the examples
Requires Python 3.12 and numpy.

```
cargo build --release
python Data/RadialEngine/build_engine.py       :: models
python Data/RadialEngine/build_drawing.py      :: drawing and PDF
python Data/RadialEngine/take_screenshots.py   :: screenshots (playwright)
python Data/RadialEngine/render_pictures.py    :: rendering (Blender 5)
python Data/take_feature_screenshots.py        :: feature screens (playwright, pillow)
```

The other examples have their own `build_*.py` scripts.

## Getting started

### Requirements
- [Rust](https://rustup.rs/) 1.100 or later
- A C compiler (Windows: Visual Studio C++ build tools; macOS: Xcode command line tools)
- Python 3.12 for the AI assistant, tests and example scripts; not needed by the application itself

Not tested on Linux.

### Running
Windows:

```
run.bat --demo
```

macOS:

```
cargo run --release -- --demo
```

Builds on the first run, then opens a demo part in the browser. `--demo car` for the car demo part. Ctrl+C in the console to quit.

### Desktop version
Also requires Node.js and [pnpm](https://pnpm.io/).

```
cd app
pnpm install
pnpm tauri dev      :: run for development
pnpm tauri build    :: build the executable → target\release\agentcad-desktop.exe
pnpm release        :: build and copy to dist\
```

Keep the executable inside the repository, or set the environment variable `AGENTCAD_ROOT` to the repository path.

## Controls

### View
| Action | How |
|---|---|
| Rotate / pan / zoom | Middle-drag / Ctrl+middle-drag or right-drag / wheel |
| View orientation | Ctrl+1–7 (front, back, left, right, top, bottom, isometric), Ctrl+8 (normal to the selected face), Space (menu) |
| Fit | F |
| Display style, drawing mode | Menu above the 3D view |
| Selection filter | Left end of the bar above the 3D view: faces, edges, vertices |

In a browser, Ctrl+1–8 may be taken by tab switching.

### General
| Action | How |
|---|---|
| Command bar | S (at the cursor) |
| Accept / repeat the last command | Enter |
| Cancel | Esc |
| Undo / save / open / rebuild | Ctrl+Z / Ctrl+S / Ctrl+O / Ctrl+B |
| Rename / delete | F2 / Del |
| Menu | Right-click in the tree or the 3D view |

### Sketch
| Action | How |
|---|---|
| Start | Select a face or plane → 「スケッチ」 |
| Dimension | 「スマート寸法」 (D) → click entities → place → value or expression |
| Drawing by value | A number and Enter after the first point: length for a line, diameter for a circle, "40, 25" for a rectangle |
| Constraint | Select entities (Ctrl to add) → button in the right panel |
| Snap | Automatic at endpoints, midpoints, centres and lines, with the constraint added; includes other sketches and model edges |
| Spline | Click the points. Enter to finish, click the first point to close |
| Text | Click a position and type. Font and height in the right panel |

### Feature
| Action | How |
|---|---|
| Create | Button → settings in the right panel → ✓ (Enter) / ✗ (Esc) |
| Fillet, chamfer | Select edges, or a face for all edges around it |
| Hole Wizard | Select a face → place points → finish the sketch → type and size |
| Sweep | A path sketch and a profile sketch perpendicular to its start |
| Loft | Profile sketches on separate planes → order in the right panel |
| Aluminium frame | 「フレーム」 (Frame) → double-click the width, height or depth. 「線を足す・直す」 (Edit lines) → draw lines. Click the circle at a corner → through member or miter |
| Aligning a photo | 「写真」 (Photo) on the Sketch tab → add → click points and type their coordinates → 「合わせる」 (Align) → 「3D に下絵を出す」 (Show underlay) |
| 3D sketch | 「3D スケッチ」 (3D Sketch) → keep clicking. Type a number for the length, Tab to switch the plane |
| Rib | An open line between walls → thickness |
| Draft | Faces and a neutral plane; also 「勾配」 in an extrude |
| Pattern, mirror | Select the feature → direction, axis or plane |
| Change a dimension | Double-click a feature or face → double-click the dimension |
| Reorder | Drag in the tree |

### Assembly
| Action | How |
|---|---|
| Add a component | 「部品を追加」 or 「ファイル…」 below the component list |
| Mate | 「合致」 → click two faces → type, value, alignment → ✓ |
| Place | 「配置」 → drag a component. R for 90°, Alt for no snapping |
| Move it | 「動かしてみる」 → drag a component. Alt for the other motion, Esc to return |
| Hide / show all | Tab / Shift+Tab |
| Update | Prompt on returning to the assembly after a part has changed. Settings under ▾ next to Rebuild |

### Drawings and windows
| Action | How |
|---|---|
| New drawing | Open a part or assembly, then 新規 ▾ → 図面 |
| Section / detail view | Cutting line or circle on an existing view |
| 2D drafting | 新規 ▾ → 図面（白紙） → 「作図」 tab |
| Tolerances, added text | Select a dimension → right panel |
| Switch between open files | Tabs, or Ctrl+Tab (Ctrl+F6 in a browser) |
| Tile / separate window | Buttons at the right end of the tabs / 「⧉」 |
| Hide the how-to texts | Help ▾ at the top right → clear 「操作の説明を表示」 (Show how-to texts) |

## AI assistant
Opens from 「AI」 on the toolbar. Models by writing Python and checks its work on rendered images. Each run is a single undo step.

```
pip install -r plugins\ai\requirements.txt
```

- **Providers**: Claude (default: claude-opus-5-5) and OpenAI-compatible APIs (ChatGPT, Ollama, LM Studio and others)
- **Settings**: API key, model and endpoint URL under ⚙. Stored in `~/.agentcad/agent.json`
- **Screen sharing**: while 「AI と画面を共有」 (Share the screen with AI) on the toolbar is on, the AI can see the AgentCAD window. Off at every start. Other applications and API key fields are never included. An AI outside the application can use the `screen.look` API
- **Python**: `agentcad.config.json` for a Python that is not on the PATH (example: `agentcad.config.example.json`)

**Limitations**: Requires an API key or a local model. Each time the AI looks at the shared screen, the image is sent to the AI service in use. Charges are set by the provider. No guarantee of correct results.

## File formats
| Format | Import | Export | Notes |
|---|:-:|:-:|---|
| USD (`.usda`) | ○ | ○ | Native format, with feature history |
| STEP | ○ | ○ | AP242 with surfaces, placements and colours. No history or subassembly levels |
| STL, 3MF, OBJ | ○ | ○ | Imported shapes cannot be modified, but can be displayed, measured, mated and used in drawings |
| GLB | – | ○ | For Blender; units in metres |
| USDZ | – | ○ | Opens on iPhone, iPad, Mac and Vision Pro. No motions |
| cadscene | – | ○ | For the Vision Pro app: the shape and its motions |
| PDF, DXF | – | ○ | Drawings |
| exe | – | ○ | Walkthrough. Windows desktop version only |

- **Fineness**: coarse, standard or fine triangulation of curved surfaces
- **Use in Blender**: export a GLB at 「細かい」 (fine) and import it as glTF 2.0. Components, colours and normals are kept
- **Recovery**: unsaved changes are copied to a separate place every 10 seconds and restored at the next start after a crash

**Limitations**: No native formats such as SOLIDWORKS or Parasolid, and no IGES or DWG.

## Development

### Tests
```
cargo test -p agentcad-core -p agentcad-brep -p agentcad-app -p agentcad-tape -p agentcad-frame -p agentcad-photo -p agentcad-walk
cargo build
cargo build -p agentcad-walk --example unpack
pip install numpy pytest ruff
cd core
python -m pytest                        :: API
python -m pytest -m slow                :: loading every example
python -m pytest ..\plugins\ai\tests    :: AI assistant
python -m pytest ..\walk\tests          :: walkthrough (playwright and Chrome)
ruff check .. && ruff format --check ..
```

UI test: `python scripts\ui_smoke.py <output folder>` (playwright and Chrome). Benchmark: `python scripts\bench_regen.py`.

### Documents (in Japanese)
- [Specification](docs/SPEC.md)
- [Geometry kernel design](docs/KERNEL.md)
- [How the geometry kernel works](docs/kernel-book/README.md)
- [Design decisions](docs/DECISIONS.md)
- [Plan and known issues](docs/PLAN.md)
- [Development notes](CLAUDE.md)

## Acknowledgements

### Blender
All rendered pictures here were made with Cycles in [Blender](https://www.blender.org/). We sincerely thank the Blender developers, the Blender Foundation and the community for keeping such an excellent tool free for everyone.

### Software and papers
We sincerely thank the following projects and authors, whose work informed the design and testing.

| Name | Reference for |
|---|---|
| [solidcore](https://github.com/tangency-labs/solidcore) | Geometry kernel during development, checking the in-house kernel |
| [usd-brep](https://github.com/NVIDIA-Omniverse/usd-brep) | The first geometry kernel |
| [truck](https://github.com/ricosjp/truck) | Kernel layers, surface representation, stages of booleans |
| [Open CASCADE Technology](https://github.com/Open-Cascade-SAS/OCCT) | Checking STEP output, identifying faces and edges |
| [FreeCAD](https://github.com/FreeCAD/FreeCAD) and [realthunder's branch](https://github.com/realthunder/FreeCAD) | Persistent naming of faces and edges |
| Cascaval et al., *A Lineage-Based Referencing DSL for Computer-Aided Design* (PLDI 2023) | References as conditions |
| Marcheix, *A Persistent Naming of Shells* (2006) | Comparison of naming methods |
| [Linux](https://www.kernel.org/), [Git](https://git-scm.com/), [SQLite](https://www.sqlite.org/) | Source code organization |
| [OpenUSD](https://openusd.org/) | File format |
| [Tauri](https://tauri.app/) | Desktop version |
| SOLIDWORKS | Workflow |

Product names are trademarks of their respective owners. This project is not affiliated with them.

## License
[PolyForm Noncommercial 1.0.0](LICENSE). For noncommercial purposes such as personal use, research and education. No commercial use. Dependencies are under their own licenses.
