# PCBCraft

A modern desktop PCB design studio for beginners and professionals. Draw a schematic, lay out
the board, check it, see it in 3D and export the factory files, all in one app.

![3D view](docs/screenshots/3d-view.png)

## Features

- **Schematic**: drag parts from the library, wires that join automatically, net labels, power
  symbols, child sheets, automatic numbering and an electrical rule check (ERC).
- **Board layout**: placement and alignment, 45° routing, vias, copper pours, layers and stackup,
  net classes, length targets, an impedance calculator and a design rule check (DRC) that runs
  as you edit.
- **3D view**: a lit, realistic board: solder mask with copper showing through, gold pads,
  silkscreen, drilled holes, the layer stack on the edge and a generated body for every part
  (chips, electrolytics, diodes, ICs, inductors, connectors…). Change mask, silkscreen and
  finish colours, use an exploded view, and save a PNG picture or export STEP or OBJ.
- **Manufacturing**: a readiness checklist, fab profiles, Gerber/drill preview and export, BOM,
  pick-and-place and assembly drawings.
- **Library**: searchable parts with symbol and footprint previews, part numbers, supplier info and
  a custom part creator.
- **KiCad import**: opens KiCad 6–10 projects (schematics, boards, rules and net classes).
- **Easy to learn**: command search (`Ctrl+K`), tooltips on every tool, a step-by-step tutorial,
  Beginner/Pro modes, rebindable keys, and light and dark themes.

## Screenshots

| Schematic | Board layout |
| --- | --- |
| ![Schematic](docs/screenshots/schematic.png) | ![Board layout](docs/screenshots/board.png) |

![Manufacturing checklist](docs/screenshots/manufacture.png)

## Getting started

You need [Rust](https://rustup.rs/) installed.

```sh
git clone https://github.com/jekabso21/PCBCraft.git
cd PCBCraft
cargo run --release
```

Projects are saved to `Documents\CADCraft Projects`.

### Command-line options

| Option | What it does |
| --- | --- |
| `--open <path>` | Open a KiCad project (file or folder) or a `.cadcraft.json` project at start-up |
| `--screenshot <file.png> [--view sch\|pcb\|3d\|mfg\|home] [--camera top\|bottom\|front] [--theme light]` | Save a screenshot and exit |
| `--self-test <file.json>` | Run the scripted self-test and write the results |

## Importing from KiCad

Go to **Home → Import KiCad / file…**, press `Ctrl+O`, or drop a `.kicad_pro`, `.kicad_sch`,
`.kicad_pcb` file or a project folder onto the window. KiCad files are only read, never changed.
The result is saved as a new project, along with a report of anything that could not be carried
over (for example teardrops, keep-out zones and boards with more than 6 copper layers).

## Built with

[Rust](https://www.rust-lang.org/), [macroquad](https://macroquad.rs/) and
[serde](https://serde.rs/). See [CREDITS.md](CREDITS.md).
