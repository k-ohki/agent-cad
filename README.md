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

**Assembly, part and drawing side by side in one window**<br>
Every open document is a subwindow of one window. They share one menu, which switches to match the front document (part, assembly or drawing). Tabs are coloured by assembly.

<table>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows.png"><img src="docs/images/thumbs/gearbox_ui_windows.webp" width="400" loading="lazy" alt="Assembly, part and drawing side by side in one window: The gearbox assembly (section view), its rear cover and the assembly drawing. The rear cover is in front"></a><br>The gearbox assembly (section view), its rear cover and the assembly drawing. The rear cover is in front</td>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_ask.png"><img src="docs/images/thumbs/gearbox_ui_windows_ask.webp" width="400" loading="lazy" alt="Assembly, part and drawing side by side in one window: Make the cover 20 mm longer and go back to the assembly: it asks whether to update"></a><br>Make the cover 20 mm longer and go back to the assembly: it asks whether to update</td>
</tr>
<tr>
<td valign="top" width="50%"><a href="Data/Gearbox/screenshots/ui_windows_updated.png"><img src="docs/images/thumbs/gearbox_ui_windows_updated.webp" width="400" loading="lazy" alt="Assembly, part and drawing side by side in one window: “Yes” lengthens the cover in the assembly too. The dimension in the drawing has changed from 266 to 286"></a><br>“Yes” lengthens the cover in the assembly too. The dimension in the drawing has changed from 266 to 286</td>
<td valign="top" width="50%"><a href="Data/Unit/screenshots/ui_windows.png"><img src="docs/images/thumbs/unit_ui_windows.webp" width="400" loading="lazy" alt="Assembly, part and drawing side by side in one window: Placing furniture while reading the dimensions on the floor plan"></a><br>Placing furniture while reading the dimensions on the floor plan</td>
</tr>
</table>

To try it (the interface is in Japanese):

1. Open `Data/Gearbox/Gearbox_drawing.usda` (the assembly drawing) with 「開く」 (Open), then `Gearbox_asm.usda` and `RearCover.usda` from the same folder
2. Tile the subwindows side by side or top to bottom with the buttons at the right end of the tabs. Drag a title bar to move a subwindow, or an edge to resize it
3. In RearCover, change `cover` from 32 to 52 under 「グローバル変数」 (Global variables) on the left
4. Click the Gearbox_asm subwindow and press 「はい」 (Yes). The drawing follows without asking

Examples (click an image to enlarge):

**Reusable rocket and launch pad (an original design)**<br>
A two-stage rocket, 48.5 m tall and 4.2 m in diameter. The first stage returns on grid fins and four legs, the ship on heat shield tiles and flaps, and both land upright. There are assemblies for launch, landing and flight, and a launch pad with a service tower.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r1_pad.jpg"><img src="docs/images/thumbs/rocket_r1_pad.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): On the launch pad"></a><br>On the launch pad</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r2_dusk.jpg"><img src="docs/images/thumbs/rocket_r2_dusk.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): At dusk"></a><br>At dusk</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r4_touchdown.jpg"><img src="docs/images/thumbs/rocket_r4_touchdown.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): Landing burn of the first stage"></a><br>Landing burn of the first stage</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r3_landing_pads.jpg"><img src="docs/images/thumbs/rocket_r3_landing_pads.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): Both stages back on the landing pads"></a><br>Both stages back on the landing pads</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r5_entry.jpg"><img src="docs/images/thumbs/rocket_r5_entry.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): Heat shield tiles of the ship"></a><br>Heat shield tiles of the ship</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r6_table.jpg"><img src="docs/images/thumbs/rocket_r6_table.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): Launch table and flame deflector"></a><br>Launch table and flame deflector</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r7_arm.jpg"><img src="docs/images/thumbs/rocket_r7_arm.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): Crew access arm"></a><br>Crew access arm</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/r8_engines.jpg"><img src="docs/images/thumbs/rocket_r8_engines.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): Landing legs and nine engines"></a><br>Landing legs and nine engines</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/ui_assembly.png"><img src="docs/images/thumbs/rocket_ui_assembly.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): The launch site in the application"></a><br>The launch site in the application</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/ui_ship.png"><img src="docs/images/thumbs/rocket_ui_ship.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): The ship in the application"></a><br>The ship in the application</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/drawing.png"><img src="docs/images/thumbs/rocket_drawing.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): General drawing of the rocket with a parts list"></a><br>General drawing of the rocket with a parts list</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/ui_drawing.png"><img src="docs/images/thumbs/rocket_ui_drawing.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): The drawing in the application"></a><br>The drawing in the application</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/pad_drawing.png"><img src="docs/images/thumbs/rocket_pad_drawing.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): General drawing of the launch pad with a section, a detail and a parts list"></a><br>General drawing of the launch pad with a section, a detail and a parts list</td>
<td valign="top" width="25%"><a href="Data/Rocket/screenshots/ui_pad_drawing.png"><img src="docs/images/thumbs/rocket_ui_pad_drawing.webp" width="200" loading="lazy" alt="Reusable rocket and launch pad (an original design): The launch pad drawing in the application"></a><br>The launch pad drawing in the application</td>
</tr>
</table>

**Sports car (an original design)**<br>
A 4.5 m mid-engined car. The lines of the hood, fenders, shoulders and sills come first, and a loft through 20 sections makes the body. The windows and lamp covers are cut from the same surface with the "common" operation. All four wheels turn, and a variable steers the front ones.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c1_hero.jpg"><img src="docs/images/thumbs/sportscar_c1_hero.webp" width="200" loading="lazy" alt="Sports car (an original design): Front three-quarter view"></a><br>Front three-quarter view</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c2_rear.jpg"><img src="docs/images/thumbs/sportscar_c2_rear.webp" width="200" loading="lazy" alt="Sports car (an original design): Rear three-quarter view"></a><br>Rear three-quarter view</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c3_side.jpg"><img src="docs/images/thumbs/sportscar_c3_side.webp" width="200" loading="lazy" alt="Sports car (an original design): Side"></a><br>Side</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c4_front.jpg"><img src="docs/images/thumbs/sportscar_c4_front.webp" width="200" loading="lazy" alt="Sports car (an original design): Front"></a><br>Front</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c5_above.jpg"><img src="docs/images/thumbs/sportscar_c5_above.webp" width="200" loading="lazy" alt="Sports car (an original design): Engine under the rear window"></a><br>Engine under the rear window</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c6_wheel.jpg"><img src="docs/images/thumbs/sportscar_c6_wheel.webp" width="200" loading="lazy" alt="Sports car (an original design): Front wheel and brake"></a><br>Front wheel and brake</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c7_cockpit.jpg"><img src="docs/images/thumbs/sportscar_c7_cockpit.webp" width="200" loading="lazy" alt="Sports car (an original design): Interior, with the body removed"></a><br>Interior, with the body removed</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/c8_inside.jpg"><img src="docs/images/thumbs/sportscar_c8_inside.webp" width="200" loading="lazy" alt="Sports car (an original design): Engine, floor and suspension"></a><br>Engine, floor and suspension</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/ui_assembly.png"><img src="docs/images/thumbs/sportscar_ui_assembly.webp" width="200" loading="lazy" alt="Sports car (an original design): The assembly in the application"></a><br>The assembly in the application</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/ui_body.png"><img src="docs/images/thumbs/sportscar_ui_body.webp" width="200" loading="lazy" alt="Sports car (an original design): The body part"></a><br>The body part</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/ui_wheel.png"><img src="docs/images/thumbs/sportscar_ui_wheel.webp" width="200" loading="lazy" alt="Sports car (an original design): The wheel part"></a><br>The wheel part</td>
<td valign="top" width="25%"><a href="Data/SportsCar/screenshots/drawing.png"><img src="docs/images/thumbs/sportscar_drawing.webp" width="200" loading="lazy" alt="Sports car (an original design): Four-view drawing with a section and parts list"></a><br>Four-view drawing with a section and parts list</td>
</tr>
</table>

**Fighter jet (an original design)**<br>
A 19 m twin-engined jet. The fuselage is lofted along an edge line that runs from the nose into the wing roots, and the intakes change from square to round. There are two assemblies: gear down, and in flight.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j1_flight.jpg"><img src="docs/images/thumbs/fighterjet_j1_flight.webp" width="200" loading="lazy" alt="Fighter jet (an original design): Above the clouds"></a><br>Above the clouds</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j4_burner.jpg"><img src="docs/images/thumbs/fighterjet_j4_burner.webp" width="200" loading="lazy" alt="Fighter jet (an original design): Afterburners lit"></a><br>Afterburners lit</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j3_above.jpg"><img src="docs/images/thumbs/fighterjet_j3_above.webp" width="200" loading="lazy" alt="Fighter jet (an original design): From above"></a><br>From above</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j2_hangar.jpg"><img src="docs/images/thumbs/fighterjet_j2_hangar.webp" width="200" loading="lazy" alt="Fighter jet (an original design): Gear down"></a><br>Gear down</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j6_front.jpg"><img src="docs/images/thumbs/fighterjet_j6_front.webp" width="200" loading="lazy" alt="Fighter jet (an original design): Front"></a><br>Front</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j5_cockpit.jpg"><img src="docs/images/thumbs/fighterjet_j5_cockpit.webp" width="200" loading="lazy" alt="Fighter jet (an original design): Cockpit"></a><br>Cockpit</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j7_nozzle.jpg"><img src="docs/images/thumbs/fighterjet_j7_nozzle.webp" width="200" loading="lazy" alt="Fighter jet (an original design): Nozzles and tail"></a><br>Nozzles and tail</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/j8_gear.jpg"><img src="docs/images/thumbs/fighterjet_j8_gear.webp" width="200" loading="lazy" alt="Fighter jet (an original design): Intake and landing gear"></a><br>Intake and landing gear</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/ui_assembly.png"><img src="docs/images/thumbs/fighterjet_ui_assembly.webp" width="200" loading="lazy" alt="Fighter jet (an original design): The assembly in the application"></a><br>The assembly in the application</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/ui_body.png"><img src="docs/images/thumbs/fighterjet_ui_body.webp" width="200" loading="lazy" alt="Fighter jet (an original design): The body part"></a><br>The body part</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/drawing.png"><img src="docs/images/thumbs/fighterjet_drawing.webp" width="200" loading="lazy" alt="Fighter jet (an original design): Four-view drawing with a section and parts list"></a><br>Four-view drawing with a section and parts list</td>
<td valign="top" width="25%"><a href="Data/FighterJet/screenshots/ui_drawing.png"><img src="docs/images/thumbs/fighterjet_ui_drawing.webp" width="200" loading="lazy" alt="Fighter jet (an original design): The drawing in the application"></a><br>The drawing in the application</td>
</tr>
</table>

**Concert grand piano**<br>
2.74 m long, with 88 keys and 230 strings. The keyboard, action and lid are subassemblies, and the prop stick follows when the lid angle changes.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p1_hero.jpg"><img src="docs/images/thumbs/grandpiano_p1_hero.webp" width="200" loading="lazy" alt="Concert grand piano: Whole piano"></a><br>Whole piano</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p2_plate.jpg"><img src="docs/images/thumbs/grandpiano_p2_plate.webp" width="200" loading="lazy" alt="Concert grand piano: Strings and cast plate, with the lid removed"></a><br>Strings and cast plate, with the lid removed</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p4_strings.jpg"><img src="docs/images/thumbs/grandpiano_p4_strings.webp" width="200" loading="lazy" alt="Concert grand piano: Crossing strings and dampers"></a><br>Crossing strings and dampers</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p3_keys.jpg"><img src="docs/images/thumbs/grandpiano_p3_keys.webp" width="200" loading="lazy" alt="Concert grand piano: Keyboard, playing a chord"></a><br>Keyboard, playing a chord</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p5_action.jpg"><img src="docs/images/thumbs/grandpiano_p5_action.webp" width="200" loading="lazy" alt="Concert grand piano: Hammers and action"></a><br>Hammers and action</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p7_desk.jpg"><img src="docs/images/thumbs/grandpiano_p7_desk.webp" width="200" loading="lazy" alt="Concert grand piano: Openwork music desk"></a><br>Openwork music desk</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/p6_pedals.jpg"><img src="docs/images/thumbs/grandpiano_p6_pedals.webp" width="200" loading="lazy" alt="Concert grand piano: Pedals and legs"></a><br>Pedals and legs</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/ui_assembly.png"><img src="docs/images/thumbs/grandpiano_ui_assembly.webp" width="200" loading="lazy" alt="Concert grand piano: The assembly in the application"></a><br>The assembly in the application</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/ui_plate.png"><img src="docs/images/thumbs/grandpiano_ui_plate.webp" width="200" loading="lazy" alt="Concert grand piano: The plate part"></a><br>The plate part</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/ui_action.png"><img src="docs/images/thumbs/grandpiano_ui_action.webp" width="200" loading="lazy" alt="Concert grand piano: The action subassembly"></a><br>The action subassembly</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/drawing.png"><img src="docs/images/thumbs/grandpiano_drawing.webp" width="200" loading="lazy" alt="Concert grand piano: Assembly drawing with sections and an action detail"></a><br>Assembly drawing with sections and an action detail</td>
<td valign="top" width="25%"><a href="Data/GrandPiano/screenshots/ui_drawing.png"><img src="docs/images/thumbs/grandpiano_ui_drawing.webp" width="200" loading="lazy" alt="Concert grand piano: The drawing in the application"></a><br>The drawing in the application</td>
</tr>
</table>

**Nine-cylinder radial aircraft engine**<br>
Mates link the master and articulated rods, so turning the crank moves all nine pistons.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/e1_hero.jpg"><img src="docs/images/thumbs/radialengine_e1_hero.webp" width="200" loading="lazy" alt="Nine-cylinder radial aircraft engine: Whole engine"></a><br>Whole engine</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/e2_closeup.jpg"><img src="docs/images/thumbs/radialengine_e2_closeup.webp" width="200" loading="lazy" alt="Nine-cylinder radial aircraft engine: Cylinders and pushrods"></a><br>Cylinders and pushrods</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/e3_rear.jpg"><img src="docs/images/thumbs/radialengine_e3_rear.webp" width="200" loading="lazy" alt="Nine-cylinder radial aircraft engine: Rear"></a><br>Rear</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/e4_cutaway.jpg"><img src="docs/images/thumbs/radialengine_e4_cutaway.webp" width="200" loading="lazy" alt="Nine-cylinder radial aircraft engine: Cutaway"></a><br>Cutaway</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/ui_section.png"><img src="docs/images/thumbs/radialengine_ui_section.webp" width="200" loading="lazy" alt="Nine-cylinder radial aircraft engine: Section view in the application"></a><br>Section view in the application</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/ui_cylinder.png"><img src="docs/images/thumbs/radialengine_ui_cylinder.webp" width="200" loading="lazy" alt="Nine-cylinder radial aircraft engine: The cylinder part"></a><br>The cylinder part</td>
<td valign="top" width="25%"><a href="Data/RadialEngine/screenshots/drawing.png"><img src="docs/images/thumbs/radialengine_drawing.webp" width="200" loading="lazy" alt="Nine-cylinder radial aircraft engine: Assembly drawing, sectioned through the crankshaft"></a><br>Assembly drawing, sectioned through the crankshaft</td>
</tr>
</table>

**Skeleton pocket watch**<br>
The whole gear train, from the mainspring barrel to the escapement and balance.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/w1_hero.jpg"><img src="docs/images/thumbs/pocketwatch_w1_hero.webp" width="200" loading="lazy" alt="Skeleton pocket watch: Whole watch"></a><br>Whole watch</td>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/w2_movement.jpg"><img src="docs/images/thumbs/pocketwatch_w2_movement.webp" width="200" loading="lazy" alt="Skeleton pocket watch: Movement"></a><br>Movement</td>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/w3_balance.jpg"><img src="docs/images/thumbs/pocketwatch_w3_balance.webp" width="200" loading="lazy" alt="Skeleton pocket watch: Balance wheel, hairspring and cock"></a><br>Balance wheel, hairspring and cock</td>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/ui_movement.png"><img src="docs/images/thumbs/pocketwatch_ui_movement.webp" width="200" loading="lazy" alt="Skeleton pocket watch: The movement in the application"></a><br>The movement in the application</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/ui_balance.png"><img src="docs/images/thumbs/pocketwatch_ui_balance.webp" width="200" loading="lazy" alt="Skeleton pocket watch: The balance part"></a><br>The balance part</td>
<td valign="top" width="25%"><a href="Data/PocketWatch/screenshots/drawing.png"><img src="docs/images/thumbs/pocketwatch_drawing.webp" width="200" loading="lazy" alt="Skeleton pocket watch: Assembly drawing with sections and an escapement detail"></a><br>Assembly drawing with sections and an escapement detail</td>
</tr>
</table>

**4-6-2 steam locomotive with tender**<br>
Drivers, side rods, main rods and crossheads move together.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/l1_hero.jpg"><img src="docs/images/thumbs/locomotive_l1_hero.webp" width="200" loading="lazy" alt="4-6-2 steam locomotive with tender: Whole locomotive"></a><br>Whole locomotive</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/l2_running_gear.jpg"><img src="docs/images/thumbs/locomotive_l2_running_gear.webp" width="200" loading="lazy" alt="4-6-2 steam locomotive with tender: Driving wheels and valve gear"></a><br>Driving wheels and valve gear</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/l3_front.jpg"><img src="docs/images/thumbs/locomotive_l3_front.webp" width="200" loading="lazy" alt="4-6-2 steam locomotive with tender: Front"></a><br>Front</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/l4_cab.jpg"><img src="docs/images/thumbs/locomotive_l4_cab.webp" width="200" loading="lazy" alt="4-6-2 steam locomotive with tender: Cab and tender"></a><br>Cab and tender</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/ui_assembly.png"><img src="docs/images/thumbs/locomotive_ui_assembly.webp" width="200" loading="lazy" alt="4-6-2 steam locomotive with tender: The assembly in the application"></a><br>The assembly in the application</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/ui_boiler.png"><img src="docs/images/thumbs/locomotive_ui_boiler.webp" width="200" loading="lazy" alt="4-6-2 steam locomotive with tender: The boiler part"></a><br>The boiler part</td>
<td valign="top" width="25%"><a href="Data/Locomotive/screenshots/drawing.png"><img src="docs/images/thumbs/locomotive_drawing.webp" width="200" loading="lazy" alt="4-6-2 steam locomotive with tender: General drawing with parts list and wheelbase"></a><br>General drawing with parts list and wheelbase</td>
</tr>
</table>

**Orrery**<br>
A gear pair for each planet sets how fast it orbits.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/o1_hero.jpg"><img src="docs/images/thumbs/orrery_o1_hero.webp" width="200" loading="lazy" alt="Orrery: Whole orrery"></a><br>Whole orrery</td>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/o2_gears.jpg"><img src="docs/images/thumbs/orrery_o2_gears.webp" width="200" loading="lazy" alt="Orrery: The gear tower that drives the planets"></a><br>The gear tower that drives the planets</td>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/o3_planets.jpg"><img src="docs/images/thumbs/orrery_o3_planets.webp" width="200" loading="lazy" alt="Orrery: The sun and planets"></a><br>The sun and planets</td>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/ui_assembly.png"><img src="docs/images/thumbs/orrery_ui_assembly.webp" width="200" loading="lazy" alt="Orrery: The assembly in the application"></a><br>The assembly in the application</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/ui_saturn.png"><img src="docs/images/thumbs/orrery_ui_saturn.webp" width="200" loading="lazy" alt="Orrery: The Saturn part"></a><br>The Saturn part</td>
<td valign="top" width="25%"><a href="Data/Orrery/screenshots/drawing.png"><img src="docs/images/thumbs/orrery_drawing.webp" width="200" loading="lazy" alt="Orrery: Assembly drawing with the orbits and a gear tower detail"></a><br>Assembly drawing with the orbits and a gear tower detail</td>
</tr>
</table>

**Five-storey apartment building with 20 units**<br>
The two furnished units below are actually stacked in it: four-bedroom units at both ends, three-bedroom units in the middle, symmetric left to right. <a href="Data/Mansion/check_walk.py">check_walk.py</a> checks that people can walk through the stairs, corridors and rooms.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m1_south.jpg"><img src="docs/images/thumbs/mansion_m1_south.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: South side"></a><br>South side</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m2_north.jpg"><img src="docs/images/thumbs/mansion_m2_north.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: North side, with corridors and parking"></a><br>North side, with corridors and parking</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m3_floor.jpg"><img src="docs/images/thumbs/mansion_m3_floor.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: Cut open at the third floor"></a><br>Cut open at the third floor</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m4_dusk.jpg"><img src="docs/images/thumbs/mansion_m4_dusk.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: At dusk"></a><br>At dusk</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m5_stair.jpg"><img src="docs/images/thumbs/mansion_m5_stair.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: Section through the staircase"></a><br>Section through the staircase</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m6_entrance.jpg"><img src="docs/images/thumbs/mansion_m6_entrance.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: Entrance"></a><br>Entrance</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m7_parking.jpg"><img src="docs/images/thumbs/mansion_m7_parking.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: The jet and the sports car in the parking lot, just for fun"></a><br>The jet and the sports car in the parking lot, just for fun</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m8_neighbors.jpg"><img src="docs/images/thumbs/mansion_m8_neighbors.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: A neighbor that takes eight spaces"></a><br>A neighbor that takes eight spaces</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m9_launch_pad.jpg"><img src="docs/images/thumbs/mansion_m9_launch_pad.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: A launch pad next door, just for fun"></a><br>A launch pad next door, just for fun</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m10_launch_dusk.jpg"><img src="docs/images/thumbs/mansion_m10_launch_dusk.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: At dusk, with the launch pad"></a><br>At dusk, with the launch pad</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/ui_assembly.png"><img src="docs/images/thumbs/mansion_ui_assembly.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: The assembly in the application"></a><br>The assembly in the application</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/drawing.png"><img src="docs/images/thumbs/mansion_drawing.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: General drawing: plan with grid lines, stair section, elevations"></a><br>General drawing: plan with grid lines, stair section, elevations</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m11_plan.jpg"><img src="docs/images/thumbs/mansion_m11_plan.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: Rooms of one floor, from above"></a><br>Rooms of one floor, from above</td>
<td valign="top" width="25%"><a href="Data/Mansion/screenshots/m12_isometric.jpg"><img src="docs/images/thumbs/mansion_m12_isometric.webp" width="200" loading="lazy" alt="Five-storey apartment building with 20 units: All rooms of one floor"></a><br>All rooms of one floor</td>
</tr>
</table>

**Middle apartment unit (three bedrooms)**<br>
With storage, bathroom, kitchen and furniture.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u1_isometric.jpg"><img src="docs/images/thumbs/unit_u1_isometric.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): Cutaway"></a><br>Cutaway</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u7_plan.jpg"><img src="docs/images/thumbs/unit_u7_plan.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): From above"></a><br>From above</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u2_living.jpg"><img src="docs/images/thumbs/unit_u2_living.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): Living and dining area"></a><br>Living and dining area</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u3_north.jpg"><img src="docs/images/thumbs/unit_u3_north.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): Bedrooms and bathroom"></a><br>Bedrooms and bathroom</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u4_living_room.jpg"><img src="docs/images/thumbs/unit_u4_living_room.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): Living room, looking to the balcony"></a><br>Living room, looking to the balcony</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u5_kitchen.jpg"><img src="docs/images/thumbs/unit_u5_kitchen.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): Kitchen and hallway"></a><br>Kitchen and hallway</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/u6_bedroom.jpg"><img src="docs/images/thumbs/unit_u6_bedroom.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): Bedroom"></a><br>Bedroom</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_shell.png"><img src="docs/images/thumbs/unit_ui_shell.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): The shell part"></a><br>The shell part</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/drawing.png"><img src="docs/images/thumbs/unit_drawing.webp" width="200" loading="lazy" alt="Middle apartment unit (three bedrooms): Floor plan with room sizes and areas"></a><br>Floor plan with room sizes and areas</td>
</tr>
</table>

**Corner apartment unit (four bedrooms)**<br>
At both ends of each floor, with windows and small balconies on the side as well.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c1_isometric.jpg"><img src="docs/images/thumbs/unit_c1_isometric.webp" width="200" loading="lazy" alt="Corner apartment unit (four bedrooms): Cutaway"></a><br>Cutaway</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c4_plan.jpg"><img src="docs/images/thumbs/unit_c4_plan.webp" width="200" loading="lazy" alt="Corner apartment unit (four bedrooms): From above"></a><br>From above</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c2_living.jpg"><img src="docs/images/thumbs/unit_c2_living.webp" width="200" loading="lazy" alt="Corner apartment unit (four bedrooms): Living and dining area, and kitchen"></a><br>Living and dining area, and kitchen</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c3_bedrooms.jpg"><img src="docs/images/thumbs/unit_c3_bedrooms.webp" width="200" loading="lazy" alt="Corner apartment unit (four bedrooms): Bedrooms along the side"></a><br>Bedrooms along the side</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c5_living_room.jpg"><img src="docs/images/thumbs/unit_c5_living_room.webp" width="200" loading="lazy" alt="Corner apartment unit (four bedrooms): Living and dining area"></a><br>Living and dining area</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/c6_kitchen.jpg"><img src="docs/images/thumbs/unit_c6_kitchen.webp" width="200" loading="lazy" alt="Corner apartment unit (four bedrooms): Kitchen counter"></a><br>Kitchen counter</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/corner_drawing.png"><img src="docs/images/thumbs/unit_corner_drawing.webp" width="200" loading="lazy" alt="Corner apartment unit (four bedrooms): Floor plan with room sizes and areas"></a><br>Floor plan with room sizes and areas</td>
</tr>
</table>

**Furnishing the four-bedroom unit (“Place”)**<br>
Furniture and equipment can be laid out without any mates. Here eleven pieces, including a TV stand, a sofa, a dining table and chairs, were placed in the corner unit's living-dining room with just the mouse and the R key.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_layout_before.png"><img src="docs/images/thumbs/unit_ui_layout_before.webp" width="200" loading="lazy" alt="Furnishing the four-bedroom unit (“Place”): Just moved in. The near wall is cut away with the section view"></a><br>Just moved in. The near wall is cut away with the section view</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_layout_wall.png"><img src="docs/images/thumbs/unit_ui_layout_wall.webp" width="200" loading="lazy" alt="Furnishing the four-bedroom unit (“Place”): The TV stand goes to the wall and snaps flush when it gets close"></a><br>The TV stand goes to the wall and snaps flush when it gets close</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_layout_gap.png"><img src="docs/images/thumbs/unit_ui_layout_gap.webp" width="200" loading="lazy" alt="Furnishing the four-bedroom unit (“Place”): The dining table goes to the kitchen counter, with clearances shown in mm"></a><br>The dining table goes to the kitchen counter, with clearances shown in mm</td>
<td valign="top" width="25%"><a href="Data/Unit/screenshots/ui_layout_done.png"><img src="docs/images/thumbs/unit_ui_layout_done.webp" width="200" loading="lazy" alt="Furnishing the four-bedroom unit (“Place”): Finished. The TV sits on its stand and the vase on the table"></a><br>Finished. The TV sits on its stand and the vase on the table</td>
</tr>
</table>

To try it (the interface is in Japanese):

1. Open `Data/Unit/Layout_asm.usda` with 「開く」 (Open). In 「断面表示」 (Section view), choose 「正面」 (Front), set 「距離」 (Distance) to -190 and press ✓ OK to cut away the near wall
2. Press 「配置」 (Place) on the assembly tab and drag a piece of furniture. It follows the floor and the rug, sits on top of a stand or table, and snaps to walls and neighbouring furniture when close
3. R turns a piece by 90°, and the rings turn it in 15° steps. The arrows move it along one axis. You can also type the position in the right-hand panel
4. The brown numbers are the clearances to walls and neighbouring furniture, so you can check the width of a walkway as you go. Ctrl+Z undoes one move at a time

Items resting on a piece do not follow it when it moves (join them with a 「ロック」 (Lock) mate and they move together). Use 「干渉チェック」 (Interference check) to find furniture that overlaps.

**Two-stage planetary gear reducer with a servo motor**<br>
Ratio 20, with involute teeth. The bearings and the inside of the motor are modeled too.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g1_hero.jpg"><img src="docs/images/thumbs/gearbox_g1_hero.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: Whole reducer"></a><br>Whole reducer</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g2_cutaway.jpg"><img src="docs/images/thumbs/gearbox_g2_cutaway.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: Cutaway"></a><br>Cutaway</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g3_gears.jpg"><img src="docs/images/thumbs/gearbox_g3_gears.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: Gears and bearings"></a><br>Gears and bearings</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g4_motor.jpg"><img src="docs/images/thumbs/gearbox_g4_motor.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: Inside the motor"></a><br>Inside the motor</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g5_stage1.jpg"><img src="docs/images/thumbs/gearbox_g5_stage1.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: First gear stage"></a><br>First gear stage</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/g6_exploded.jpg"><img src="docs/images/thumbs/gearbox_g6_exploded.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: Exploded view"></a><br>Exploded view</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/ui_section.png"><img src="docs/images/thumbs/gearbox_ui_section.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: Section view in the application"></a><br>Section view in the application</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/ui_carrier.png"><img src="docs/images/thumbs/gearbox_ui_carrier.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: The planet carrier part"></a><br>The planet carrier part</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/drawing.png"><img src="docs/images/thumbs/gearbox_drawing.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: Assembly drawing with tolerances, part balloons and a detail"></a><br>Assembly drawing with tolerances, part balloons and a detail</td>
<td valign="top" width="25%"><a href="Data/Gearbox/screenshots/ui_drawing.png"><img src="docs/images/thumbs/gearbox_ui_drawing.webp" width="200" loading="lazy" alt="Two-stage planetary gear reducer with a servo motor: The drawing in the application"></a><br>The drawing in the application</td>
</tr>
</table>

**Life-size humanoid robot**<br>
About 1.6 m tall. Mates let its 16 joints move.

<table>
<tr>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r1_hero.jpg"><img src="docs/images/thumbs/robot_r1_hero.webp" width="200" loading="lazy" alt="Life-size humanoid robot: Whole robot"></a><br>Whole robot</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r3_back.jpg"><img src="docs/images/thumbs/robot_r3_back.webp" width="200" loading="lazy" alt="Life-size humanoid robot: Back"></a><br>Back</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r2_portrait.jpg"><img src="docs/images/thumbs/robot_r2_portrait.webp" width="200" loading="lazy" alt="Life-size humanoid robot: Head and chest"></a><br>Head and chest</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r4_hand.jpg"><img src="docs/images/thumbs/robot_r4_hand.webp" width="200" loading="lazy" alt="Life-size humanoid robot: Hand"></a><br>Hand</td>
</tr>
<tr>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/r5_leg.jpg"><img src="docs/images/thumbs/robot_r5_leg.webp" width="200" loading="lazy" alt="Life-size humanoid robot: Knees and ankles"></a><br>Knees and ankles</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/ui_assembly.png"><img src="docs/images/thumbs/robot_ui_assembly.webp" width="200" loading="lazy" alt="Life-size humanoid robot: The assembly in the application"></a><br>The assembly in the application</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/ui_torso.png"><img src="docs/images/thumbs/robot_ui_torso.webp" width="200" loading="lazy" alt="Life-size humanoid robot: The torso part"></a><br>The torso part</td>
<td valign="top" width="25%"><a href="Data/Robot/screenshots/drawing.png"><img src="docs/images/thumbs/robot_drawing.webp" width="200" loading="lazy" alt="Life-size humanoid robot: Outline drawing with a joint table and hand detail"></a><br>Outline drawing with a joint table and hand detail</td>
</tr>
</table>

The photo-like pictures were rendered in Blender (Cycles) from the GLB files this application exports.

Note: all of these examples were generated by an AI agent through this application's API, and **they are not
practical designs**. Dimensions, structure and part breakdown are placeholders chosen for appearance; strength,
range of motion, constructability and the like were not considered.
**2D drafting on a blank sheet**<br>
<a href="docs/images/drafting_ui.png"><img src="docs/images/thumbs/drafting_ui.webp" width="400" loading="lazy" alt="2D drawing of a flange"></a>

The models (`.usda`), drawings, build scripts and screenshots are in [Data/](Data/) as samples
(`RadialEngine`, `PocketWatch`, `Locomotive`, `Orrery`, `Mansion`, `Unit`, `Robot`, `Gearbox`, `GrandPiano`, `SportsCar`, `FighterJet`, `Rocket`). After building the application (`cargo build --release`), run these
from the repository root to rebuild any of them from scratch (they need Python with numpy; shared helpers are in
[Data/sample_kit.py](Data/sample_kit.py); screenshots need playwright):
```
python Data/RadialEngine/build_engine.py       :: models
python Data/RadialEngine/build_drawing.py      :: drawing and PDF
python Data/RadialEngine/take_screenshots.py   :: screenshots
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
