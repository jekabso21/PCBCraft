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

## 3D view
The look follows the person's reference picture (KiCad's ray-traced render of their gimbal
power board). It is drawn in real time, not ray-traced. No 3D model files are loaded yet:
every body is generated from its footprint.
| Value | Setting | Source |
|---|---|---|
| Board faces | painted into textures at up to 48 px per mm (largest side ≤ 4096 px), mipmapped | estimated (sharpness vs. memory) |
| Layer order on a face | mask → copper under mask (fills with clearance gaps, tracks, vias) → silkscreen lines (0.15 mm) and designators → pad openings (+0.05 mm mask expansion) → part shadows → drilled holes cut through | board data; mask expansion as in the design rules |
| Designators | KiCad's own position, angle and letter height; turned to read upright; mirrored on the bottom side | KiCad file format |
| Board edge | mask 0.03 mm, copper 0.02 mm, FR-4 core; inner copper lines at the stack-up's dielectric positions | stack-up; thicknesses estimated |
| Default colours | mask rendered as dark green (22, 34, 18); white silk; ENIG gold pads (226, 184, 92); HASL silver (206, 208, 212) | tuned to the reference picture |
| Lighting | key light from above-front-left (−0.38, 1, 0.5), sky light, camera fill light, reflections of a soft sky, ACES tone mapping, sRGB output, 4× multisampling | estimated (matched to the reference picture) |
| Shadows | soft floor shadow under the board; each part's shadow painted onto the board (length 0.35 × height, 6 soft steps) | estimated |
| Camera | 30° field of view, default angle 24° to the right and 36° up, fitted to the board and its parts; flat (orthographic) option | matched to the reference picture |
| Picture export | 1920×1080, 2560×1440 or 3840×2160 PNG; rendered at 2× and scaled down when it fits in 4096 px; optional transparent background | estimated |
| Parts marked "do not fit" | pads only; shown pale when "Not fitted" is ticked | CADCraft convention |

### Generated bodies (sizes from the package named in the footprint)
| Family | Shape | Size source |
|---|---|---|
| Chip R / C / L / LED / fuse | ceramic body between tin end caps; R dark, C brown, L grey, LED white with a coloured lens | length × width from the "1608Metric" / imperial code (EIA); height: R 0.55 × width, C = width, L 0.8 × width (estimated) |
| SMD electrolytic | black square seat with + side corners cut, aluminium can, dark polarity segment on the − side | diameter × height from "CP_Elec_6.3x7.7" |
| Radial electrolytic | dark blue sleeve with a light stripe on the − side | diameter from "_D5.0mm"; height 11 mm up to 6.3 mm diameter (estimated) |
| Tantalum | yellow body, darker band at the + end | EIA case letter (A 3.2×1.6×1.6 … E 7.3×4.3×4.0) |
| SMD diodes | black body, grey cathode band at pad 1, J-bend, flat or gull-wing leads | SMA 4.3×2.6×2.1, SMB 4.3×3.6×2.2, SMC 6.9×5.9×2.2, SOD-123 2.7×1.6×1.15, SOD-123F 2.7×1.6×0.98, SOD-323 1.7×1.3×0.9 (JEDEC outlines) |
| SOT / SOIC / SSOP / TSSOP / QFP / DPAK | black body, gull-wing tin leads to each pad, pin-1 dot | SOT-23 1.3×2.9×1.05, SOT-23-5/6 1.6×2.9×1.1, SOT-223 3.5×6.5×1.65, SOT-89, TO-252, TO-263, others from "3.9x4.9mm" in the name |
| QFN / DFN / SON / LGA | flat black body, tin terminals at the edges, pin-1 dot | size from "4x4mm" or "L4.0-W4.0"; height V 0.9, W 0.75, U/X 0.55 mm |
| BGA | substrate, moulded top, solder balls | size from the name |
| Power inductors | matte black rounded block, tin terminals at the bottom | size and height from codes like XAL6060 (6.0 × 6.0, 6.0 high) or "L5.0-W5.0" + CKNR5040 (4.0 high) |
| Crystals | ceramic base with metal lid; HC-49 metal can | size from the name; heights 0.6–1.1 mm (estimated) |
| Axial | horizontal body on bent leads; resistors with colour bands from the value | "_L6.3mm_D2.5mm", DO-41, DO-35 |
| THT LEDs | coloured dome on a flange | "_D3.0mm" / "_D5.0mm" |
| DIP, TO-92, TO-220 | black body, legs into the holes, notch and pin-1 dot | pin rows; TO-220 10 × 4.5 × 9 mm with tab |
| Connectors | pin headers (gold pins, 2.5 mm housing), pin sockets, JST (beige), XT30/60/90 (yellow nylon), USB (metal), terminal blocks (green) | pitch from "_P2.54mm"; heights per series (estimated) |
| Anything else | black rounded block from the courtyard: 1 mm high (SMD) or 5 mm (through-hole) | estimated |
| No body | test points, mounting holes, fiducials, wire solder pads, net ties, solder jumpers, logos | listed in the panel |
