# CADCraft — the numbers that shape how it works

This is a design tool, not a game, so "mechanics" means the default rules, units,
grids, shortcuts and limits. The original program's editor code is downloaded from
the vendor's servers at run time and is not stored on this computer, so most numbers
could not be read from it. Values marked **estimated** are common industry defaults
(IPC classes, typical prototype fab capabilities), chosen after looking for them in
the original's local files.

## Units and coordinates
| Value | Setting | Source |
|---|---|---|
| Schematic grid | 10 units (1 unit = 10 mil, as in the original's schematic format) | original's file-format notes (capture), unit; grid size estimated |
| Board grid | 0.5 mm (switchable to mil) | estimated |
| Rotation | quarter turns, counter-clockwise positive | original's file-format notes (capture) |
| Board units | mm internally; mil display option | estimated |

## Default design rules (board)
| Rule | Value | Source |
|---|---|---|
| Clearance | 0.20 mm | estimated |
| Track width | 0.25 mm | estimated |
| Minimum track | 0.15 mm | estimated |
| Via diameter / hole | 0.60 / 0.30 mm | estimated |
| Minimum drill | 0.30 mm | estimated |
| Minimum annular ring | 0.13 mm | estimated |
| Copper to board edge | 0.30 mm | estimated |
| Hole to hole | 0.25 mm | estimated |
| Solder mask expansion | 0.05 mm | estimated |
| Power net class (GND, VCC, +*, VBUS, VIN) | 0.50 mm track, 0.25 mm clearance | estimated |

## Fabrication profiles
| Profile | Track / space | Drill | Annular | Layers | Max size |
|---|---|---|---|---|---|
| Standard prototype | 0.152 / 0.152 mm (6/6 mil) | 0.30 mm | 0.13 mm | 6 | 500 × 400 mm |
| Advanced | 0.10 / 0.10 mm (4/4 mil) | 0.20 mm | 0.10 mm | 6 | 500 × 400 mm |
| Hobby / home etching | 0.254 / 0.254 mm (10/10 mil) | 0.60 mm | 0.30 mm | 2 | 160 × 100 mm |
All estimated.

## Editing behaviour
| Value | Setting | Source |
|---|---|---|
| Undo history | 300 steps | estimated |
| Autosave interval | 30 s (recovery file next to the project) | estimated |
| Routing angles | 45° by default, orthogonal for schematic wires | estimated |
| Live checks | on by default (connectivity, ERC, DRC update after each edit) | estimated |
| Closing the window | saves unsaved changes first | estimated |
| Impedance calculator | IPC-2141 outer-layer microstrip using the board's own stackup; default target 50 Ω | estimated |

## Default keys (all can be rebound in Settings)
Ctrl+K command search · W wire · N net label · T track · V via · Z copper pour ·
O board outline · M measure · R rotate · Alt+1..4 schematic / board / 3D / manufacture ·
Shift+E electrical check · Shift+D design rule check · Ctrl+U update board ·
Ctrl+E export · Ctrl+Z / Ctrl+Y undo / redo · Ctrl+S save · F1 tutorial. All estimated.

## KiCad import (conversion rules)
These come from KiCad's own file format (versions 6–10), checked against KiCad's bundled demo
projects and the person's own KiCad projects on this computer, not from the original program.
| Value | Setting | Source |
|---|---|---|
| Schematic length | 1 CADCraft unit = 0.254 mm (KiCad schematic mm ÷ 0.254) | KiCad file format |
| Symbol library y-axis | KiCad symbol libraries are y-up; flipped to y-down | KiCad file format |
| Symbol orientation | KiCad rotates, then mirrors; converted to quarter turns + mirror | KiCad file format, unit test |
| Pad angle | absolute in the file; footprint angle subtracted, residual kept (any angle) | KiCad demos (verified) |
| Arcs | start/mid/end, drawn as segments every ~5° | estimated (smoothness) |
| Board origin | outline's lowest corner moved to (0, 0) | CADCraft convention |
| Inner copper layers | up to 4 (6-layer boards); more are reported | CADCraft limit |
| Zones | larger than the board → trimmed to the board edge, as KiCad does when filling | KiCad behaviour |
| Unnumbered pads | joined to the numbered pad they overlap with the nearest centre | KiCad behaviour |
| Net names | KiCad's names kept; local/hierarchical labels on sub-sheets prefixed with the sheet path | KiCad behaviour |
| Clearance check | pads of one part are not checked against each other (only shorts); 0.002 mm rounding allowance; one finding per pair of items per 2 mm spot | KiCad behaviour / estimated |
| Rounded pads | KiCad `roundrect` pads keep their corner radius (fraction of the shorter side, default 0.25) for drawing, checks and Gerbers | KiCad file format |
| Curved tracks | split so each straight piece stays within 0.5 µm of the arc (1°–5° steps) | estimated (accuracy) |
| Field text | KiCad's letter height kept (1 unit = 0.254 mm; drawn at 1.3 px per unit of height per zoom step); turned upright when the field angle and symbol angle differ by a quarter turn | KiCad file format |
| Local labels | drawn as plain text on the wire; global and hierarchical labels and sheet pins as tags facing their saved direction | KiCad file format |
| Smallest drawn text | 3.5 px on the schematic (pin texts 5 px); 6 px on the board — smaller text is left out instead of enlarged | estimated (legibility) |
