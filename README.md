# AgentCAD

**English** | [日本語](README.ja.md)

> **Note:** This is a personal project, made for my own use, and it is far from complete. Please do not expect updates,
> bug fixes, or responses to issues and pull requests. You are free to fork it, though I don't particularly recommend it.
> The author accepts no liability for any use of the code or for anything else related to this project.

A parametric 3D CAD, developed by one person as an experimental project.
The sketch constraint solver, the feature tree, the assembly mates and the geometry kernel (BRep) are all implemented
from scratch ([kernel design](docs/KERNEL.md), [how it works](docs/kernel-book/README.md), both in Japanese). The whole application is written in Rust and
builds into one executable. The UI is a hand-written WebGL2 front end with no external libraries, and the desktop version
uses Tauri. The AI assistant is a plugin in Python; everything else runs without Python. Files are saved as OpenUSD (`.usda`).

**The UI and the design documents are in Japanese.** This README uses the Japanese labels where it refers to buttons.

Main features: sketches (constraints, Smart Dimension, inference and snapping), splines and text, extrude / cut, revolve, sweep, loft, rib, draft, common (intersection),
Hole Wizard, fillet, chamfer, shell, patterns, mirror, equations and variables, appearance (colors), section view,
assemblies (subassemblies, mates with equations, interference check, "move it" preview), 2D drawings with section and detail views (PDF, DXF; you can also draft directly on a blank sheet, as in a 2D CAD), STEP import and export, and an AI assistant that builds
and edits models from natural language (Claude or any OpenAI-compatible API).

## From sketch to drawing
The features, in the order you use them. The screens show the examples below opened in the application. Click an image to enlarge.
To run it yourself, see [Running](#running-windows).

### 1. Sketch

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/basic_sketch.webp"><img src="docs/images/thumbs/basic_sketch.webp" width="400" loading="lazy" alt="Sketch and Smart Dimension: click an entity, place the dimension, type a value or an equation such as =14 * 2"></a><br><b>Sketch and Smart Dimension</b>: click an entity, place the dimension, type a value or an equation such as <code>=14 * 2</code></td>
<td valign="top" width="50%"><a href="docs/images/features/watch_sketch.webp"><img src="docs/images/thumbs/watch_sketch.webp" width="400" loading="lazy" alt="Constraints: the escape wheel's teeth, with constraints and degrees of freedom on the right"></a><br><b>Constraints</b>: the escape wheel's teeth, with constraints and degrees of freedom on the right</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_sketch.webp"><img src="docs/images/thumbs/gearbox_sketch.webp" width="400" loading="lazy" alt="Sketch on a model: the involute teeth of a ring gear"></a><br><b>Sketch on a model</b>: the involute teeth of a ring gear</td>
<td valign="top" width="50%"><a href="docs/images/features/jet_text.webp"><img src="docs/images/thumbs/jet_text.webp" width="400" loading="lazy" alt="Draw over the model: the outline of a tail number"></a><br><b>Draw over the model</b>: the outline of a tail number</td>
</tr>
</table>

### 2. Make it solid

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/orrery_gear.webp"><img src="docs/images/thumbs/orrery_gear.webp" width="400" loading="lazy" alt="Extrude: give the outline of a gear its thickness"></a><br><b>Extrude</b>: give the outline of a gear its thickness</td>
<td valign="top" width="50%"><a href="docs/images/features/orrery_revolve.webp"><img src="docs/images/thumbs/orrery_revolve.webp" width="400" loading="lazy" alt="Revolve: the turned base from a single profile"></a><br><b>Revolve</b>: the turned base from a single profile</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/engine_sweep.webp"><img src="docs/images/thumbs/engine_sweep.webp" width="400" loading="lazy" alt="Sweep: a profile along a path makes the exhaust pipe"></a><br><b>Sweep</b>: a profile along a path makes the exhaust pipe</td>
<td valign="top" width="50%"><a href="docs/images/features/car_loft.webp"><img src="docs/images/thumbs/car_loft.webp" width="400" loading="lazy" alt="Loft: 20 sections become the body (history rolled back to just before the loft)"></a><br><b>Loft</b>: 20 sections become the body (history rolled back to just before the loft)</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/basic_hole.webp"><img src="docs/images/thumbs/basic_hole.webp" width="400" loading="lazy" alt="Hole Wizard: put points on a face, then choose the type and size (M2 to M20)"></a><br><b>Hole Wizard</b>: put points on a face, then choose the type and size (M2 to M20)</td>
<td valign="top" width="50%"><a href="docs/images/features/basic_shell.webp"><img src="docs/images/thumbs/basic_shell.webp" width="400" loading="lazy" alt="Shell: pick the face to open and set the thickness"></a><br><b>Shell</b>: pick the face to open and set the thickness</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_fillet.webp"><img src="docs/images/thumbs/piano_fillet.webp" width="400" loading="lazy" alt="Fillet: the ribs of the plate. Edit the edges and the radius in the right-hand panel"></a><br><b>Fillet</b>: the ribs of the plate. Edit the edges and the radius in the right-hand panel</td>
<td valign="top" width="50%"><a href="docs/images/features/engine_pattern.webp"><img src="docs/images/thumbs/engine_pattern.webp" width="400" loading="lazy" alt="Circular pattern: nine cylinder bores"></a><br><b>Circular pattern</b>: nine cylinder bores</td>
</tr>
</table>

### 3. Edit the part

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_dims.webp"><img src="docs/images/thumbs/rocket_dims.webp" width="400" loading="lazy" alt="Edit dimensions in 3D: double-click an extrude of the grid fin and its dimension appears on the model"></a><br><b>Edit dimensions in 3D</b>: double-click an extrude of the grid fin and its dimension appears on the model</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_rollback.webp"><img src="docs/images/thumbs/watch_rollback.webp" width="400" loading="lazy" alt="Rollback: step back through the history of the main plate"></a><br><b>Rollback</b>: step back through the history of the main plate</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/robot_face.webp"><img src="docs/images/thumbs/robot_face.webp" width="400" loading="lazy" alt="Context menu: from a face to a sketch, a reference plane, its feature or its colour"></a><br><b>Context menu</b>: from a face to a sketch, a reference plane, its feature or its colour</td>
<td valign="top" width="50%"><a href="docs/images/features/car_appearance.webp"><img src="docs/images/thumbs/car_appearance.webp" width="400" loading="lazy" alt="Appearance: colour a feature, a face or the whole part"></a><br><b>Appearance</b>: colour a feature, a face or the whole part</td>
</tr>
</table>

### 4. Assemble

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_mate.webp"><img src="docs/images/thumbs/piano_mate.webp" width="400" loading="lazy" alt="Mates with equations: the lid angle is =open, so one variable opens it"></a><br><b>Mates with equations</b>: the lid angle is <code>=open</code>, so one variable opens it</td>
<td valign="top" width="50%"><a href="docs/images/features/robot_drag.webp"><img src="docs/images/thumbs/robot_drag.webp" width="400" loading="lazy" alt="Mates and dragging: grab a hand and the arm moves only as the joints allow"></a><br><b>Mates and dragging</b>: grab a hand and the arm moves only as the joints allow</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/car_variable.webp"><img src="docs/images/thumbs/car_variable.webp" width="400" loading="lazy" alt="Variables: set the car's steer to 30 and the mate angles turn the front wheels"></a><br><b>Variables</b>: set the car's <code>steer</code> to 30 and the mate angles turn the front wheels</td>
<td valign="top" width="50%"><a href="docs/images/features/engine_motion.webp"><img src="docs/images/thumbs/engine_motion.webp" width="400" loading="lazy" alt="“Move it” preview: pull one piston and the crank and the other eight follow (section view)"></a><br><b>“Move it” preview</b>: pull one piston and the crank and the other eight follow (section view)</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/piano_subassembly.webp"><img src="docs/images/thumbs/piano_subassembly.webp" width="400" loading="lazy" alt="Subassemblies: the action and the keyboard are built separately and placed in the piano"></a><br><b>Subassemblies</b>: the action and the keyboard are built separately and placed in the piano</td>
<td valign="top" width="50%"><a href="docs/images/features/watch_hide.webp"><img src="docs/images/thumbs/watch_hide.webp" width="400" loading="lazy" alt="Hide components: two bridges hidden to show the gear train"></a><br><b>Hide components</b>: two bridges hidden to show the gear train</td>
</tr>
</table>

**Placing parts without mates (“Place”)**<br>
Furniture and equipment can be laid out without any mates. Here eleven pieces, including a TV stand, a sofa, a dining table and chairs, were placed in the corner unit's living-dining room with just the mouse and the R key.

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_before.png"><img src="docs/images/thumbs/unit_ui_layout_before.webp" width="400" loading="lazy" alt="Just moved in. The near wall is cut away with the section view"></a><br>Just moved in. The near wall is cut away with the section view</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_wall.png"><img src="docs/images/thumbs/unit_ui_layout_wall.webp" width="400" loading="lazy" alt="The TV stand goes to the wall and snaps flush when it gets close"></a><br>The TV stand goes to the wall and snaps flush when it gets close</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_gap.png"><img src="docs/images/thumbs/unit_ui_layout_gap.webp" width="400" loading="lazy" alt="The dining table goes to the kitchen counter, with clearances shown in mm"></a><br>The dining table goes to the kitchen counter, with clearances shown in mm</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_layout_done.png"><img src="docs/images/thumbs/unit_ui_layout_done.webp" width="400" loading="lazy" alt="Finished. The TV sits on its stand and the vase on the table"></a><br>Finished. The TV sits on its stand and the vase on the table</td>
</tr>
</table>

To try it (the interface is in Japanese):

1. Open `Data/Unit/Layout_asm.usda` with 「開く」 (Open). In 「断面表示」 (Section view), choose 「正面」 (Front), set 「距離」 (Distance) to -190 and press ✓ OK to cut away the near wall
2. Press 「配置」 (Place) on the assembly tab and drag a piece of furniture. It follows the floor and the rug, sits on top of a stand or table, and snaps to walls and neighbouring furniture when close
3. R turns a piece by 90°, and the rings turn it in 15° steps. The arrows move it along one axis. You can also type the position in the right-hand panel
4. The brown numbers are the clearances to walls and neighbouring furniture, so you can check the width of a walkway as you go. Ctrl+Z undoes one move at a time

Items resting on a piece do not follow it when it moves (join them with a 「ロック」 (Lock) mate and they move together). Use 「干渉チェック」 (Interference check) to find furniture that overlaps.

### 5. Inspect

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/jet_section.webp"><img src="docs/images/thumbs/jet_section.webp" width="400" loading="lazy" alt="Section view: a jet's fuselage. Move and tilt the cut with a value or the handles"></a><br><b>Section view</b>: a jet's fuselage. Move and tilt the cut with a value or the handles</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_section.webp"><img src="docs/images/thumbs/mansion_section.webp" width="400" loading="lazy" alt="Section view (horizontal): one floor of an apartment building, showing its four homes"></a><br><b>Section view (horizontal)</b>: one floor of an apartment building, showing its four homes</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/gearbox_interference.webp"><img src="docs/images/thumbs/gearbox_interference.webp" width="400" loading="lazy" alt="Interference check: finds the press-fit overlap of the front housing and the oil seal"></a><br><b>Interference check</b>: finds the press-fit overlap of the front housing and the oil seal</td>
<td valign="top" width="50%"><a href="docs/images/features/loco_measure.webp"><img src="docs/images/thumbs/loco_measure.webp" width="400" loading="lazy" alt="Measure: click the rims of the crank pin and the axle for the centre distance"></a><br><b>Measure</b>: click the rims of the crank pin and the axle for the centre distance</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/orrery_mass.webp"><img src="docs/images/thumbs/orrery_mass.webp" width="400" loading="lazy" alt="Mass properties: volume, surface area, centre of gravity and overall size"></a><br><b>Mass properties</b>: volume, surface area, centre of gravity and overall size</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_modes.webp"><img src="docs/images/thumbs/mansion_modes.webp" width="400" loading="lazy" alt="Display styles and drawing modes: automatic, quality or speed, to suit the PC"></a><br><b>Display styles and drawing modes</b>: automatic, quality or speed, to suit the PC</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/robot_style.webp"><img src="docs/images/thumbs/robot_style.webp" width="400" loading="lazy" alt="Hidden lines removed: a line drawing of the model"></a><br><b>Hidden lines removed</b>: a line drawing of the model</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_shortcuts.webp"><img src="docs/images/thumbs/unit_shortcuts.webp" width="400" loading="lazy" alt="S key: common commands next to the cursor"></a><br><b>S key</b>: common commands next to the cursor</td>
</tr>
</table>

### 6. Draw

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_drawing.png"><img src="docs/images/thumbs/gearbox_ui_drawing.webp" width="400" loading="lazy" alt="Assembly drawing: hatched sections, a detail view, tolerances, balloons and a parts list"></a><br><b>Assembly drawing</b>: hatched sections, a detail view, tolerances, balloons and a parts list</td>
<td valign="top" width="50%"><a href="docs/images/features/unit_drawing.webp"><img src="docs/images/thumbs/unit_drawing.webp" width="400" loading="lazy" alt="Floor plan: a horizontal cut of a home, with room sizes and an area table"></a><br><b>Floor plan</b>: a horizontal cut of a home, with room sizes and an area table</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_drawing.webp"><img src="docs/images/thumbs/rocket_drawing.webp" width="400" loading="lazy" alt="Outline drawing: views from several sides, all following the model"></a><br><b>Outline drawing</b>: views from several sides, all following the model</td>
<td valign="top" width="50%"><a href="docs/images/features/mansion_drawing.webp"><img src="docs/images/thumbs/mansion_drawing.webp" width="400" loading="lazy" alt="General drawing: plan, elevations and section on one sheet"></a><br><b>General drawing</b>: plan, elevations and section on one sheet</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Locomotive/screenshots/ui_drawing.png"><img src="docs/images/thumbs/locomotive_ui_drawing.webp" width="400" loading="lazy" alt="General arrangement: three views and an isometric view"></a><br><b>General arrangement</b>: three views and an isometric view</td>
<td valign="top" width="50%"><a href="docs/images/drafting_ui.png"><img src="docs/images/thumbs/drafting_ui.webp" width="400" loading="lazy" alt="2D drafting: draw directly on a blank sheet with the sketch tools"></a><br><b>2D drafting</b>: draw directly on a blank sheet with the sketch tools</td>
</tr>
</table>

### 7. Edit part, assembly and drawing side by side
Every open document is a subwindow of one window. They share one menu, which switches to match the front document (part, assembly or drawing). Tabs are coloured by assembly.

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows.png"><img src="docs/images/thumbs/gearbox_ui_windows.webp" width="400" loading="lazy" alt="The gearbox assembly (section view), its rear cover and the assembly drawing. The rear cover is in front"></a><br>The gearbox assembly (section view), its rear cover and the assembly drawing. The rear cover is in front</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_ask.png"><img src="docs/images/thumbs/gearbox_ui_windows_ask.webp" width="400" loading="lazy" alt="Make the cover 20 mm longer and go back to the assembly: it asks whether to update"></a><br>Make the cover 20 mm longer and go back to the assembly: it asks whether to update</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_updated.png"><img src="docs/images/thumbs/gearbox_ui_windows_updated.webp" width="400" loading="lazy" alt="“Yes” lengthens the cover in the assembly too. The dimension in the drawing has changed from 266 to 286"></a><br>“Yes” lengthens the cover in the assembly too. The dimension in the drawing has changed from 266 to 286</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_windows.png"><img src="docs/images/thumbs/unit_ui_windows.webp" width="400" loading="lazy" alt="Placing furniture while reading the dimensions on the floor plan"></a><br>Placing furniture while reading the dimensions on the floor plan</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/rocket_windows.webp"><img src="docs/images/thumbs/rocket_windows.webp" width="400" loading="lazy" alt="Compare assembly and drawing: the launch pad, the ship and the pad drawing"></a><br><b>Compare assembly and drawing</b>: the launch pad, the ship and the pad drawing</td>
<td valign="top" width="50%"><a href="docs/images/features/jet_compare.webp"><img src="docs/images/thumbs/jet_compare.webp" width="400" loading="lazy" alt="Compare two assemblies: gear down and in flight, with separate tab colours"></a><br><b>Compare two assemblies</b>: gear down and in flight, with separate tab colours</td>
</tr>
</table>

To try it (the interface is in Japanese):

1. Open `Data/Gearbox/Gearbox_drawing.usda` (the assembly drawing) with 「開く」 (Open), then `Gearbox_asm.usda` and `RearCover.usda` from the same folder
2. Tile the subwindows side by side or top to bottom with the buttons at the right end of the tabs. Drag a title bar to move a subwindow, or an edge to resize it
3. In RearCover, change `cover` from 32 to 52 under 「グローバル変数」 (Global variables) on the left
4. Click the Gearbox_asm subwindow and press 「はい」 (Yes). The drawing follows without asking

### 8. Export

<table>
<tr>
<td valign="top" width="50%"><a href="docs/images/features/unit_export.webp"><img src="docs/images/thumbs/unit_export.webp" width="400" loading="lazy" alt="Export: STEP, STL, 3MF, GLB and OBJ"></a><br><b>Export</b>: STEP, STL, 3MF, GLB and OBJ</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/g1_hero.jpg"><img src="docs/images/thumbs/gearbox_g1_hero.webp" width="400" loading="lazy" alt="Photo-like pictures: an exported GLB rendered in Blender (Cycles)"></a><br><b>Photo-like pictures</b>: an exported GLB rendered in Blender (Cycles)</td>
</tr>
</table>

## Examples

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Rocket/screenshots/r1_pad.jpg"><img src="docs/images/thumbs/rocket_r1_pad.webp" width="400" loading="lazy" alt="Reusable rocket and launch pad (an original design)A two-stage rocket, 48.5 m tall and 4.2 m in diameter. The first stage returns on grid fins and four legs, the ship on heat shield tiles and flaps, and both land upright. There are assemblies for launch, landing and flight, and a launch pad with a service tower."></a><br><b>Reusable rocket and launch pad (an original design)</b><br>A two-stage rocket, 48.5 m tall and 4.2 m in diameter. The first stage returns on grid fins and four legs, the ship on heat shield tiles and flaps, and both land upright. There are assemblies for launch, landing and flight, and a launch pad with a service tower.</td>
<td valign="top" width="50%"><a href="Data/SportsCar/screenshots/c1_hero.jpg"><img src="docs/images/thumbs/sportscar_c1_hero.webp" width="400" loading="lazy" alt="Sports car (an original design)A 4.5 m mid-engined car. The lines of the hood, fenders, shoulders and sills come first, and a loft through 20 sections makes the body. The windows and lamp covers are cut from the same surface with the "common" operation. All four wheels turn, and a variable steers the front ones."></a><br><b>Sports car (an original design)</b><br>A 4.5 m mid-engined car. The lines of the hood, fenders, shoulders and sills come first, and a loft through 20 sections makes the body. The windows and lamp covers are cut from the same surface with the "common" operation. All four wheels turn, and a variable steers the front ones.</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/FighterJet/screenshots/j1_flight.jpg"><img src="docs/images/thumbs/fighterjet_j1_flight.webp" width="400" loading="lazy" alt="Fighter jet (an original design)A 19 m twin-engined jet. The fuselage is lofted along an edge line that runs from the nose into the wing roots, and the intakes change from square to round. There are two assemblies: gear down, and in flight."></a><br><b>Fighter jet (an original design)</b><br>A 19 m twin-engined jet. The fuselage is lofted along an edge line that runs from the nose into the wing roots, and the intakes change from square to round. There are two assemblies: gear down, and in flight.</td>
<td valign="top" width="50%"><a href="Data/GrandPiano/screenshots/p1_hero.jpg"><img src="docs/images/thumbs/grandpiano_p1_hero.webp" width="400" loading="lazy" alt="Concert grand piano2.74 m long, with 88 keys and 230 strings. The keyboard, action and lid are subassemblies, and the prop stick follows when the lid angle changes."></a><br><b>Concert grand piano</b><br>2.74 m long, with 88 keys and 230 strings. The keyboard, action and lid are subassemblies, and the prop stick follows when the lid angle changes.</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/RadialEngine/screenshots/e1_hero.jpg"><img src="docs/images/thumbs/radialengine_e1_hero.webp" width="400" loading="lazy" alt="Nine-cylinder radial aircraft engineMates link the master and articulated rods, so turning the crank moves all nine pistons."></a><br><b>Nine-cylinder radial aircraft engine</b><br>Mates link the master and articulated rods, so turning the crank moves all nine pistons.</td>
<td valign="top" width="50%"><a href="Data/PocketWatch/screenshots/w1_hero.jpg"><img src="docs/images/thumbs/pocketwatch_w1_hero.webp" width="400" loading="lazy" alt="Skeleton pocket watchThe whole gear train, from the mainspring barrel to the escapement and balance."></a><br><b>Skeleton pocket watch</b><br>The whole gear train, from the mainspring barrel to the escapement and balance.</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Locomotive/screenshots/l1_hero.jpg"><img src="docs/images/thumbs/locomotive_l1_hero.webp" width="400" loading="lazy" alt="4-6-2 steam locomotive with tenderDrivers, side rods, main rods and crossheads move together."></a><br><b>4-6-2 steam locomotive with tender</b><br>Drivers, side rods, main rods and crossheads move together.</td>
<td valign="top" width="50%"><a href="Data/Orrery/screenshots/o1_hero.jpg"><img src="docs/images/thumbs/orrery_o1_hero.webp" width="400" loading="lazy" alt="OrreryA gear pair for each planet sets how fast it orbits."></a><br><b>Orrery</b><br>A gear pair for each planet sets how fast it orbits.</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Mansion/screenshots/m1_south.jpg"><img src="docs/images/thumbs/mansion_m1_south.webp" width="400" loading="lazy" alt="Five-storey apartment building with 20 unitsThe two furnished units below are actually stacked in it: four-bedroom units at both ends, three-bedroom units in the middle, symmetric left to right. check_walk.py checks that people can walk through the stairs, corridors and rooms."></a><br><b>Five-storey apartment building with 20 units</b><br>The two furnished units below are actually stacked in it: four-bedroom units at both ends, three-bedroom units in the middle, symmetric left to right. <a href="Data/Mansion/check_walk.py">check_walk.py</a> checks that people can walk through the stairs, corridors and rooms.</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/u1_isometric.jpg"><img src="docs/images/thumbs/unit_u1_isometric.webp" width="400" loading="lazy" alt="Middle apartment unit (three bedrooms)With storage, bathroom, kitchen and furniture."></a><br><b>Middle apartment unit (three bedrooms)</b><br>With storage, bathroom, kitchen and furniture.</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/c1_isometric.jpg"><img src="docs/images/thumbs/unit_c1_isometric.webp" width="400" loading="lazy" alt="Corner apartment unit (four bedrooms)At both ends of each floor, with windows and small balconies on the side as well."></a><br><b>Corner apartment unit (four bedrooms)</b><br>At both ends of each floor, with windows and small balconies on the side as well.</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/g2_cutaway.jpg"><img src="docs/images/thumbs/gearbox_g2_cutaway.webp" width="400" loading="lazy" alt="Two-stage planetary gear reducer with a servo motorRatio 20, with involute teeth. The bearings and the inside of the motor are modeled too."></a><br><b>Two-stage planetary gear reducer with a servo motor</b><br>Ratio 20, with involute teeth. The bearings and the inside of the motor are modeled too.</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Robot/screenshots/r1_hero.jpg"><img src="docs/images/thumbs/robot_r1_hero.webp" width="400" loading="lazy" alt="Life-size humanoid robotAbout 1.6 m tall. Mates let its 16 joints move."></a><br><b>Life-size humanoid robot</b><br>About 1.6 m tall. Mates let its 16 joints move.</td>
</tr>
</table>

The photo-like pictures were rendered in Blender (Cycles) from the GLB files this application exports. More of them, and the drawings, are in each example's `screenshots` folder.

Note: all of these examples were generated by an AI agent through this application's API, and **they are not
practical designs**. Dimensions, structure and part breakdown are placeholders chosen for appearance; strength,
range of motion, constructability and the like were not considered.

The models (`.usda`), drawings, build scripts and screenshots are in [Data/](Data/) as samples
(`RadialEngine`, `PocketWatch`, `Locomotive`, `Orrery`, `Mansion`, `Unit`, `Robot`, `Gearbox`, `GrandPiano`, `SportsCar`, `FighterJet`, `Rocket`). After building the application (`cargo build --release`), run these
from the repository root to rebuild any of them from scratch (they need Python with numpy; shared helpers are in
[Data/sample_kit.py](Data/sample_kit.py); screenshots need playwright):
```
python Data/RadialEngine/build_engine.py       :: models
python Data/RadialEngine/build_drawing.py      :: drawing and PDF
python Data/RadialEngine/take_screenshots.py   :: screenshots
python Data/take_feature_screenshots.py        :: the feature screens in this README (also needs pillow)
python Data/RadialEngine/render_pictures.py    :: photo-like pictures (needs Blender 5)
```
The other samples have their own `build_*.py` in each folder.

- Plan: [docs/PLAN.md](docs/PLAN.md) (Japanese)
- Specification: [docs/SPEC.md](docs/SPEC.md) (Japanese)
- Design decisions: [docs/DECISIONS.md](docs/DECISIONS.md) (Japanese)
- Developer handover notes: [CLAUDE.md](CLAUDE.md) (Japanese)

## Requirements
- [Rust](https://rustup.rs/) 1.100 or later (update with `rustup update stable`), and a C compiler (Visual Studio C++ build tools on Windows, Xcode command line tools on macOS)
- Python 3.12 only for the AI assistant, the tests and the scripts that build the samples
- Developed on Windows and macOS. Not checked on Linux, but the same steps should work there

## Running (Windows)
From the repository root:
```
run.bat --demo
```
This builds the application the first time (and after the code changes) and opens a browser with a demo part (plate, boss,
holes, fillets). `run.bat --demo car` shows the car demo part (also available from 新規 ▾ → 「デモ（車）」).
Press Ctrl+C in the console to quit. It is the same as `cargo run --release -- --demo`, which also works on macOS and Linux.

## AI assistant
Click 「AI」 on the standard toolbar (or 新規 ▾ → 「AI で作成…」) to open the panel on the right. The first time, enter
your API key under ⚙ (for Claude, an Anthropic API key; the default model is claude-opus-5-5). Set the provider to
「OpenAI 互換」 to use ChatGPT or local models such as Ollama and LM Studio (set the endpoint URL). Settings are
stored in `~/.agentcad/agent.json`.

The assistant writes shapes in Python with the same toolkit as the bundled examples ([modeling.py](plugins/ai/agent/modeling.py))
and checks its work on rendered images. One run of its code is one step of undo.

The assistant is a plugin ([plugins/ai](plugins/ai)) that runs in Python 3.12 as a separate process:
```
pip install -r plugins\ai\requirements.txt
```
If `python` on the PATH is not the one to use, create `agentcad.config.json` in the repository root (example:
`agentcad.config.example.json`):
```json
{ "python": "C:\\path\\to\\venv\\Scripts\\python.exe" }
```
Without Python the rest of the application works as usual.

## Tests
From the repository root:
```
cargo test -p agentcad-core -p agentcad-brep -p agentcad-app  :: solver, sketches, mates, kernels, drawings
cargo build                             :: the executable that the Python tests talk to
pip install numpy pytest ruff
cd core
python -m pytest                        :: the API over HTTP
python -m pytest -m slow                :: open every bundled example
python -m pytest ..\plugins\ai\tests    :: the AI assistant (with a fake model)
ruff check .. && ruff format --check ..
```
The UI check `python scripts\ui_smoke.py <output folder>` also needs playwright and Chrome.

Regeneration benchmark: `cargo build --release`, then `python scripts\bench_regen.py`

## Controls
| Action | How |
|---|---|
| Toolbars | Row 1: new, open, save, undo. Row 2: tabs (フィーチャー features / スケッチ sketch / アセンブリ assembly). Display controls are at the top center of the 3D view |
| Rotate / pan / zoom | Middle-drag / Ctrl+middle-drag (or right-drag) / wheel (Shift+middle-drag) |
| View orientation | Ctrl+1–7 (front, back, left, right, top, bottom, isometric), Ctrl+8 = normal to the selected face or plane, F = fit |
| Drawing mode | Bottom of the display style menu: 自動 (automatic), 品質優先 (quality first), 速度優先 (speed first). Choose what suits your PC |
| Handy keys | S = command bar next to the cursor, Enter = accept / repeat the last command, Space = view orientation menu, Esc = cancel |
| Start a sketch | Select a face or a plane in the tree, then 「スケッチ」 |
| Create a feature | Click its button → change values in the right panel → ✓ (Enter) to accept / ✗ (Esc) to cancel |
| Choosing what to work on | Select first and then press the button, or press the button and then select. For extrudes and the like, picking a plane or flat face starts with a new sketch. For fillets and chamfers, picking a face takes all the edges around it |
| Edit dimensions in 3D | Double-click a face, or a feature in the tree → its dimensions appear in 3D → double-click one and type a value or an expression. Esc hides them |
| Pattern / mirror | Select the seed extrude or cut in the tree, then click the button. Direction, axis and plane are chosen in the right panel |
| Sketch constraints | Click entities (Ctrl to add; the red origin point is selectable too) → the right panel shows the constraints that can be added |
| Sketch dimensions | 「スマート寸法」 (D) on the sketch tab → click entities → click where to place it → enter the value. Example: origin and a rectangle edge → place → 20 |
| Type sizes while drawing | Place the first point, type a number and press Enter (line = length, circle = diameter, rectangle = "40, 25"). The dimension is added too |
| Snapping | While drawing, the cursor snaps to midpoints, circle centers and endpoints (of this sketch, other sketches and model edges) and adds the constraint. Blue dotted inference lines appear when aligned with an existing point |
| Dimension targets | Smart Dimension can also pick points and edges of other sketches and of the model (corners, midpoints, circle centers, straight edges). They follow when the model changes |
| Selection filter | Left end of the bar above the 3D view: faces only / edges only / vertices only |
| Loops and "select other" | Right-click an edge → select loop / select tangency chain. Right-click a face → select other (pick a face behind) |
| Measure / mass properties | The 評価 (evaluate) tab. For measuring, click faces, edges or vertices (two items give distance and angle); Esc to finish |
| Place | 「配置」 on the assembly tab: drag a component and it follows floors and tabletops and snaps to walls and neighbours. Arrows move, rings rotate, R turns 90°. Clearances to the surroundings are shown in mm. Meant for laying out furniture and equipment |
| Assembly tools | Assembly tab: linear / circular component pattern, interference check. ⧉ in the component list copies a component; click a name in the mate list to edit the mate. Tab hides the component under the cursor, Shift+Tab shows all hidden ones |
| Subassemblies and files | Below the component list, choose an open part or assembly → 「部品を追加」, or 「ファイル…」 to pick a saved file. An assembly placed this way moves as one rigid component; mates can use the faces inside it |
| Move it | Assembly tab 「動かしてみる」: drag a component to turn it around its axis or slide it in the direction its mates leave free (Alt for the other motion). Collisions are ignored; Esc puts everything back |
| Sweep | Draw a path sketch (connected lines and arcs) and a profile sketch (closed) perpendicular to the start of the path → select the profile sketch → 「スイープ」 → ✓. For a cut, change the operation in the right panel |
| Loft | Draw the shapes to join (one closed outline each) on separate reference planes → 「ロフト」 (Loft) → fix the order in the right panel → ✓ |
| Rib | Draw an open line between walls → 「リブ」 (Rib) → set the thickness → ✓. Both ends of the line extend to the walls automatically |
| Draft | Set 「勾配」 in the right panel of an extrusion, or use 「抜き勾配」 (Draft) and pick the faces and the neutral plane (where the size stays the same) |
| Spline and text | Spline: click the points to pass through (Enter to finish, click the first point to close). Text: click where to place it and type; font and height are in the right panel. Extrude it to emboss, cut it to engrave |
| Drawings | Open a part or an assembly, then 新規 ▾ → 図面 (with the standard three views). Drawing tab: model view, projected view, section view (with hatching), detail view, Smart Dimension, notes, PDF, DXF (as on the sheet / full scale 1:1). For a section or detail view, click on an existing view to draw the cutting line or the circle. Scale, sheet size, center lines and parts to leave uncut are in the right panel. Drag a view to move it; wheel to zoom |
| 2D drafting | 新規 ▾ → 図面（白紙） gives a blank sheet. The 作図 tab has the same tools as a sketch (lines, circles, rectangles, trim, offset, patterns and so on); draw in real millimetres and set the scale on the sheet. Editing a Smart Dimension (D) changes the shape. Line types (visible, thin, hidden, center, phantom), hatching (click inside a closed area), notes and leaders. Select a dimension to add text such as "4×" or "H7" and tolerances in the right panel. You can also draw on top of a drawing made from a model |
| Hole Wizard | Select a face → 「穴ウィザード」 → place points for the holes → finish the sketch → choose the type (counterbore, countersink, drill, tap drill) and size (M2–M20) in the right panel → ✓ |
| Other sketches | Unused sketches are shown; a sketch selected in the tree is always shown. Right-click to show / hide. While sketching you can snap to their points and lines (the reference follows) |
| Mates | In an assembly, 「📎 合致」 → click two faces → the component moves → choose type, value and alignment in the popup → ✓ (continue with the next) / ✗. Click ✓ on the right when done. A distance or angle can be an equation such as `=gap * 2`, using the global variables of the assembly |
| Document windows and tabs | Every open document gets its own window inside the main window (also 「開く」 on a component). The menu at the top is shared and follows the document in front. Switch with the tabs; the buttons at the right end cascade, tile (stacked / side by side) or restore the windows. Ctrl+Tab (Ctrl+F6 in a browser) goes to the next one. Right-click a tab, or press 「⧉」, to move the document to a separate window |
| Updating an assembly | When you change a part and come back to the assembly, it asks whether to update. Answer 「いいえ」 (No) to keep the old shape until you press Rebuild (Ctrl+B). The ▾ next to Rebuild lets you always update without asking |
| Reorder features | Drag a feature in the tree (the sketches it uses move along). Open ▸ on a feature to see its sketches |
| Menus | Right-click in the tree or the 3D view (edit, rename, suppress, delete, sketch on this face, …) |
| Rename / delete | F2 / Del |

When running in a browser, Ctrl+1–8 may be taken by the browser's tab switching (they work in the desktop version,
and the same views are available from 「表示方向」 on the toolbar).

## Desktop version (Tauri)
Runs in its own window instead of a browser. Requirements: Node.js, [pnpm](https://pnpm.io/), [Rust](https://rustup.rs/) 1.100 or later, and the Visual
Studio C++ build tools.

```
cd app
pnpm install
pnpm tauri dev      :: run for development
pnpm tauri build    :: build the executable → target\release\agentcad-desktop.exe
pnpm release        :: build and copy the executable to dist\ in the repository root
```

Keep the executable inside the repository (it looks for `app/web` and `plugins`).
To put it elsewhere, set the environment variable `AGENTCAD_ROOT` to the repository location.

## macOS
From the repository root:
```
cargo run --release -- --demo
```
The desktop version follows the same steps as "Desktop version (Tauri)" above.

## Exchanging data with other software (STEP, STL, 3MF, GLB, OBJ)
- **Other CAD systems (STEP)**: ▾ next to the save button → 「STEP で書き出し…」 writes AP242 with exact surfaces, component
  placements and colors. Opening a `.step` / `.stp` file with 「開く」 gives a part, or an assembly if the file holds
  several components. Imported shapes are ordinary solids, so they can be cut, filleted and so on (the original
  feature history is not in the file, and nested subassemblies are flattened)
- **Export**: ▾ next to the save button → 「STL / 3MF / GLB / OBJ で書き出し…」. Both parts and assemblies can be exported
  (units: mm; GLB is in meters as glTF requires). Use 3MF (per component, with colors) or STL for 3D printing, and GLB
  for rendering in Blender (see below). OBJ is for other software (colors go in the `.mtl` file of the same name). 「細かさ」 in the same menu sets how finely curved surfaces are triangulated
  (coarse / standard / fine)
- **Photorealistic rendering (Blender)**: export GLB with 細かさ: 細かい (fine), then in Blender File → Import →
  glTF 2.0. Components come in as separate objects with their colors as materials, and the normals keep curved
  surfaces smooth and edges sharp, so no clean-up is needed. Add lights, a camera and materials there and render
  with Cycles
- **Import**: choose a `.stl` / `.3mf` / `.obj` file with 「開く」 (open) to get a new part holding the imported shape.
  It can be displayed, measured, sketched on, used as an assembly component with mates, and used in drawings, but
  it cannot be modified (no added extrudes, cuts, fillets and so on)

## File format

Unsaved changes are copied to a separate place every 10 seconds. If the application crashes, it offers to restore them the next time it starts (your files are not touched).
USD text files (`.usda`). A part stores its feature definitions and display mesh (no BRep: opening a part
rebuilds it from its features); an assembly references its parts (details: [docs/SPEC.md](docs/SPEC.md), chapter 8, in
Japanese). The older `.ucpart` / `.ucasm` files can still be opened.

## License
[PolyForm Noncommercial 1.0.0](LICENSE). Noncommercial purposes only, such as personal use, research and education. **Commercial use is not permitted.**
Dependencies are under their own licenses.
